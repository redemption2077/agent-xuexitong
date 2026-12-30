//! A private Chromium child. No debugging port, no persistent user profile, no page-provided code in Rust.
use crate::{
    Core,
    auth::Client,
    common::*,
    net::{self, Http, SavedCookie},
};
use command_fds::{CommandFdExt, FdMapping};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
use url::Url;

pub(crate) fn chromium() -> Result<PathBuf> {
    let bin = std::env::var_os("AXXT_CHROME").map(PathBuf::from);
    bin.into_iter()
        .chain(
            [
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                "/Applications/Chromium.app/Contents/MacOS/Chromium",
                "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
                "/usr/bin/chromium",
                "/usr/bin/chromium-browser",
                "/usr/bin/google-chrome",
                "/usr/bin/google-chrome-stable",
                "/usr/bin/microsoft-edge",
            ]
            .into_iter()
            .map(PathBuf::from),
        )
        .find(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            err(
                "BROWSER_REQUIRED",
                "需要本地 Chrome、Edge 或 Chromium。可用 AXXT_CHROME 指定路径。",
            )
        })
}
fn browser_error() -> Problem {
    err("BROWSER_ERROR", "浏览器窗口已关闭或页面结构无法识别。")
}
pub(crate) struct Browser {
    _profile: tempfile::TempDir,
    child: Child,
    writer: io::PipeWriter,
    replies: Receiver<Value>,
    counter: u64,
    session: String,
}
impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self
            .writer
            .write_all(b"{\"id\":0,\"method\":\"Browser.close\"}\0");
        for _ in 0..25 {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(40));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Browser {
    pub fn launch(visible: bool) -> Result<Self> {
        let bin = chromium()?;
        let profile = tempfile::Builder::new().prefix("axxt-").tempdir()?;
        let (read_end, writer) = io::pipe()?;
        let (reader, write_end) = io::pipe()?;
        let mut cmd = Command::new(bin);
        cmd.arg(format!("--user-data-dir={}", profile.path().display()))
            .args([
                "--remote-debugging-pipe",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--disable-sync",
                "--disable-extensions",
                "--disable-component-update",
                "--lang=zh-CN",
                // On macOS --lang alone leaves Accept-Language in English,
                // while the HTTP client and the official control labels use Chinese.
                "--accept-lang=zh-CN,zh",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if !visible {
            cmd.arg("--headless=new");
        }
        #[cfg(test)]
        cmd.arg("--host-resolver-rules=MAP * ~NOTFOUND");
        // Synthetic browser tests use disposable profiles. An isolated HOME
        // can have no login keychain, which otherwise prompts once per launch.
        // Never change credential storage in the actual browser client.
        #[cfg(all(test, target_os = "macos"))]
        cmd.arg("--use-mock-keychain");
        cmd.arg("about:blank")
            .fd_mappings(vec![
                FdMapping {
                    parent_fd: read_end.into(),
                    child_fd: 3,
                },
                FdMapping {
                    parent_fd: write_end.into(),
                    child_fd: 4,
                },
            ])
            .map_err(|_| browser_error())?;
        let child = cmd.spawn().map_err(|_| browser_error())?;
        drop(cmd);
        let (tx, rx) = mpsc::sync_channel(16);
        thread::spawn(move || {
            let mut r = BufReader::new(reader);
            loop {
                let mut bytes = vec![];
                if r.by_ref()
                    .take(16 * 1024 * 1024)
                    .read_until(0, &mut bytes)
                    .is_err()
                    || bytes.pop() != Some(0)
                {
                    break;
                }
                if let Ok(packet) = serde_json::from_slice::<Value>(&bytes)
                    && packet["id"].is_number()
                    && tx.send(packet).is_err()
                {
                    break;
                }
            }
        });
        let mut this = Self {
            _profile: profile,
            child,
            writer,
            replies: rx,
            counter: 0,
            session: String::new(),
        };
        this.cdp("Browser.setDownloadBehavior", json!({"behavior":"deny"}))?;
        let targets = this.cdp("Target.getTargets", json!({}))?;
        let target = targets["targetInfos"]
            .as_array()
            .and_then(|a| a.iter().find(|r| r["type"] == "page"))
            .ok_or_else(browser_error)?;
        let reply = this.cdp(
            "Target.attachToTarget",
            json!({"targetId":target["targetId"],"flatten":true}),
        )?;
        this.session = reply["sessionId"]
            .as_str()
            .ok_or_else(browser_error)?
            .to_owned();
        this.cdp("Network.setBypassServiceWorker", json!({"bypass":true}))?;
        this.cdp(
            "Emulation.setTimezoneOverride",
            json!({"timezoneId":"Asia/Shanghai"}),
        )?;
        Ok(this)
    }
    fn cdp(&mut self, method: &str, params: Value) -> Result {
        self.counter += 1;
        let mut request = json!({"id":self.counter,"method":method,"params":params});
        if !self.session.is_empty() {
            request["sessionId"] = json!(self.session);
        }
        let mut bytes = request.to_string().into_bytes();
        bytes.push(0);
        self.writer.write_all(&bytes).map_err(|_| browser_error())?;
        let response = self
            .replies
            .recv_timeout(Duration::from_secs(35))
            .map_err(|_| browser_error())?;
        require(
            response["id"] == self.counter
                && response["error"].is_null()
                && response["result"].is_object(),
            "BROWSER_ERROR",
            "浏览器拒绝请求或窗口已关闭。",
        )?;
        Ok(response["result"].clone())
    }
    pub fn eval(&mut self, script: &str, arg: Value) -> Result {
        let expr = format!("({script})({arg})");
        let reply = self.cdp(
            "Runtime.evaluate",
            json!({"expression":expr,"awaitPromise":true,"returnByValue":true,"timeout":25000}),
        )?;
        if !reply["exceptionDetails"].is_null() {
            return Err(browser_error());
        }
        Ok(reply["result"]["value"].clone())
    }
    pub fn goto(&mut self, target: &str) -> Result<()> {
        let url = net::safe(target, false)?;
        self.goto_validated(&url, false)
    }
    // Only the canonical student classroom and player paths. Keep this out of
    // the HTTP client, download hosts and general browser navigation.
    pub(crate) fn goto_shared_lesson(&mut self, url: &Url) -> Result<()> {
        crate::liveclass::shared_url(url.as_str())
            .filter(|(_, canonical)| canonical == url)
            .ok_or_else(net::invalid_url)?;
        self.goto_validated(url, true)
    }
    fn goto_validated(&mut self, url: &Url, exact: bool) -> Result<()> {
        let reply = self.cdp("Page.navigate", json!({"url":url.as_str()}))?;
        if reply["errorText"].is_string() {
            return Err(browser_error());
        }
        let limit = Instant::now() + Duration::from_secs(32);
        while Instant::now() < limit {
            thread::sleep(Duration::from_millis(180));
            if let Ok(v) = self.eval(
                "()=>({url:location.href,ready:document.readyState!=='loading'})",
                Value::Null,
            ) && v["ready"] == true
                && v["url"] != "about:blank"
            {
                let landed = Url::parse(&string(&v["url"])).map_err(|_| browser_error())?;
                if landed.scheme() != "https" || landed.port().is_some() {
                    return Err(browser_error());
                }
                if exact && &landed != url {
                    return Err(net::invalid_url());
                }
                if landed.host_str() == url.host_str()
                    || (url.host_str() == Some("mooc1.chaoxing.com")
                        && landed.host_str() == Some("mooc2-ans.chaoxing.com"))
                {
                    return Ok(());
                }
            }
        }
        Err(browser_error())
    }
    pub(crate) fn exited(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_some()
    }
    pub(crate) fn no_exam_pages(&mut self) -> bool {
        let session = std::mem::take(&mut self.session);
        let tabs = self.cdp("Target.getTargets", json!({}));
        self.session = session;
        tabs.is_ok_and(|t| {
            t["targetInfos"].as_array().is_some_and(|rows| {
                rows.iter()
                    .filter(|t| t["type"] == "page")
                    .all(|t| t["url"].as_str().is_some_and(inactive_exam_page))
            })
        })
    }
    /// Only follow an exam tab opened in this isolated browser. Never attach to an external profile.
    pub(crate) fn exam_tab(&mut self) -> Result<bool> {
        let session = std::mem::take(&mut self.session);
        let result = self.cdp("Target.getTargets", json!({}));
        self.session = session;
        let targets = result?;
        let mut candidates = targets["targetInfos"]
            .as_array()
            .ok_or_else(browser_error)?
            .iter()
            .filter(|t| {
                t["type"] == "page"
                    && t["url"].as_str().is_some_and(|s| {
                        crate::exam::desktop::official_exam(s)
                            && s.split(['?', '#']).next() != Some(crate::exam::LIST)
                    })
            });
        let Some(tab) = candidates.next() else {
            return Ok(false);
        };
        require(
            candidates.next().is_none(),
            "EXAM_AMBIGUOUS",
            "存在多个考试页面，请保留单一官方窗口。",
        )?;
        if tab["attached"] != true {
            let prior = std::mem::take(&mut self.session);
            let new = self.cdp(
                "Target.attachToTarget",
                json!({"targetId":tab["targetId"],"flatten":true}),
            );
            self.session = prior;
            self.session = new?["sessionId"]
                .as_str()
                .ok_or_else(browser_error)?
                .to_owned();
        }
        Ok(true)
    }
    pub fn authorized(c: &Client<'_>, visible: bool) -> Result<Self> {
        require(
            !c.app.is_demo(),
            "DEMO_ONLY",
            "演示模式不连接真实课程窗口。",
        )?;
        let mut browser = Self::launch(visible)?;
        let cookies=c.http.cookies().iter().map(|r|{
            let mut obj=json!({"name":r.name,"value":r.value,"url":format!("https://{}/",r.domain.trim_start_matches('.')),"path":r.path,"secure":true,"httpOnly":r.http_only});
            if !r.host_only {obj["domain"]=json!(format!(".{}",r.domain.trim_start_matches('.')));}
            if let Some(exp)=r.expires {obj["expires"]=json!(exp);}
            obj
        }).collect::<Vec<_>>();
        browser.cdp("Network.setCookies", json!({"cookies":cookies}))?;
        browser.goto("https://passport2.chaoxing.com/mooc/accountManage")?;
        let who=browser.eval("()=>location.origin==='https://passport2.chaoxing.com' && document.querySelector('#uid')?.textContent.trim()",Value::Null)?;
        require(
            who == c.who.uid,
            "ACCOUNT_CHANGED",
            "无法核实学习窗口中的本人身份。",
        )?;
        Ok(browser)
    }
}
// Closing the final exam tab on macOS can leave the private Chrome
// process on a new tab. Do not keep a stale worker lock indefinitely.
// An unfamiliar document or dialog is never a reason to tear it down.
fn inactive_exam_page(s: &str) -> bool {
    matches!(
        s,
        "chrome://newtab/" | "chrome://new-tab-page/" | "about:blank"
    ) || s.split(['?', '#']).next() == Some(crate::exam::LIST)
}
impl Core {
    pub fn browser_login(&self) -> Result {
        self.browser_sign_in(false)
    }
    pub fn browser_sign_in(&self, renew: bool) -> Result {
        if self.account_id().is_empty() {
            return self.account_core("")?.browser_sign_in(renew);
        }
        let _guard = self.lock_account()?;
        let replacing = self.login_scope(renew)?;
        self.paths.check_credential_write()?;
        require(!self.is_demo(), "DEMO_ONLY", "演示模式不连接真实登录页。")?;
        let mut browser = Browser::launch(true)?;
        browser.goto("https://passport2.chaoxing.com/login?refer=https%3A%2F%2Fi.chaoxing.com")?;
        let deadline = Instant::now() + Duration::from_secs(300);
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1500));
            let page = browser.eval("()=>location.origin", Value::Null)?;
            if net::safe(&string(&page), false).is_err() {
                continue;
            }
            let res=browser.cdp("Network.getCookies",json!({"urls":["https://passport2.chaoxing.com/","https://i.chaoxing.com/","https://mooc1.chaoxing.com/","https://mooc2-ans.chaoxing.com/"]}))?;
            let mut rows = vec![];
            for item in res["cookies"].as_array().ok_or_else(browser_error)? {
                let domain = string(&item["domain"]);
                rows.push(SavedCookie {
                    name: string(&item["name"]),
                    value: string(&item["value"]),
                    path: string(&item["path"]),
                    host_only: !domain.starts_with('.'),
                    domain,
                    http_only: item["httpOnly"] == true,
                    expires: item["expires"]
                        .as_f64()
                        .filter(|v| *v > 0.)
                        .map(|v| v as i64),
                });
            }
            if !rows.iter().any(|r| r.name == "_uid") {
                continue;
            }
            let user_agent = string(&browser.eval("()=>navigator.userAgent", Value::Null)?);
            let http = Http::new(&rows, &user_agent, None)?;
            match self.finish_login(&http, None, &user_agent, replacing.as_deref()) {
                Err(e) if matches!(e.code, "LOGIN_REQUIRED" | "ACCOUNT_UNVERIFIED") => continue,
                other => return other,
            }
        }
        Err(err("LOGIN_TIMEOUT", "登录窗口已超时。"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_idle_or_list_pages_release_the_exam_worker() {
        assert!(inactive_exam_page("chrome://newtab/"));
        assert!(inactive_exam_page(&format!("{}?page=1", crate::exam::LIST)));
        for s in [
            "https://mooc1-api.chaoxing.com/exam-ans/mooc2/exam/preview",
            "https://example.invalid/",
            "chrome://settings/",
            "",
        ] {
            assert!(!inactive_exam_page(s));
        }
    }
    #[test]
    #[ignore = "Requires local Chromium; synthetic about:blank document only"]
    fn private_pipe() {
        let mut b = Browser::launch(false).unwrap();
        let v = b
            .eval(
                "s=>{document.body.textContent=s;return document.body.textContent}",
                json!("local test"),
            )
            .unwrap();
        assert_eq!(v, "local test");
    }
}
