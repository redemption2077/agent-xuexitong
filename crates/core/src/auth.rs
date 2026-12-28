//! Account verification and the QR flow (see yjp-jdp and DanMo661 in THIRD_PARTY.md).
use crate::{
    Core, VERSION,
    common::*,
    dom,
    net::*,
    storage::{MIB, Paths, read_private},
};
use scraper::Html;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{cell::Cell, path::Path};

const SESSION: &str = "rust-session.json";
const QR: &str = "rust-qr-session.json";
const LIFETIME: i64 = 260;

#[derive(Serialize, Deserialize)]
pub(crate) struct Session {
    pub identity: Identity,
    pub cookies: Vec<SavedCookie>,
    pub agent: String,
    pub generation: String,
    saved: i64,
}
#[derive(Serialize, Deserialize)]
struct Qr {
    at: i64,
    uuid: String,
    enc: String,
    cookies: Vec<SavedCookie>,
    approved: bool,
    ext: String,
}
impl Qr {
    fn path(&self) -> Result<&'static str> {
        match self.ext.as_str() {
            "png" => Ok("login-qr.png"),
            "jpg" => Ok("login-qr.jpg"),
            _ => Err(bad()),
        }
    }
    fn active(&self) -> bool {
        (0..LIFETIME).contains(&now().saturating_sub(self.at))
    }
}

fn identify(h: &Http) -> Result<Identity> {
    let uid = h.cookie("_uid");
    let fid = h.cookie("fid");
    if let (Some(uid), Some(fid)) = (&uid, &fid) {
        let account = h
            .get(format!("{AUTH}/mooc/accountManage"))
            .single()
            .send()?;
        if account.status == 200 {
            let doc = Html::parse_document(account.text()?);
            let id = dom::one(&doc, "#uid");
            if !id.is_empty() {
                require(
                    &id == uid && is_id(uid) && uid != "0" && is_id(fid),
                    "ACCOUNT_UNVERIFIED",
                    "会话与个人资料不一致。",
                )?;
                let schools = doc.select(&dom::sel("#messageFid li")).collect::<Vec<_>>();
                let school = if schools.len() == 1 {
                    schools[0]
                        .children()
                        .find_map(|n| {
                            n.value()
                                .as_text()
                                .map(|s| s.text.trim().to_owned())
                                .filter(|s| !s.is_empty())
                        })
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                return Ok(Identity {
                    uid: id,
                    fid: fid.clone(),
                    name: dom::one(&doc, "#messageName"),
                    school,
                });
            }
        }
    }
    let page = h.get(BASE).text()?;
    let vars = dom::js_vars(&page);
    let Some(id) = vars.get("uid") else {
        return Err(login_required());
    };
    let Some(school_id) = vars.get("fid") else {
        return Err(login_required());
    };
    require(
        is_id(id)
            && id != "0"
            && is_id(school_id)
            && uid.as_ref().is_none_or(|v| v == id)
            && fid.as_ref().is_none_or(|v| v == school_id),
        "ACCOUNT_UNVERIFIED",
        "无法从个人空间确认账号和机构。",
    )?;
    let doc = Html::parse_document(&page);
    let name = doc
        .select(&dom::sel("[aria-label^='账号：']"))
        .next()
        .and_then(|n| n.attr("aria-label"))
        .unwrap_or("")
        .trim_start_matches("账号：")
        .trim()
        .to_owned();
    let school = doc
        .select(&dom::sel("#siteName"))
        .next()
        .map(|n| {
            n.attr("title")
                .map(str::to_owned)
                .unwrap_or_else(|| dom::text(n))
        })
        .unwrap_or_default();
    Ok(Identity {
        uid: id.clone(),
        fid: school_id.clone(),
        name,
        school,
    })
}
fn assert_same(previous: &Identity, current: &Identity) -> Result<()> {
    require(
        previous.uid == current.uid && previous.fid == current.fid,
        "ACCOUNT_CHANGED",
        "登录身份或学校已变化，操作已停止。",
    )
}

pub(crate) struct Client<'a> {
    pub app: &'a Core,
    pub http: Http,
    pub who: Identity,
    pub owner: String,
    pub scope: String,
    pub started: Cell<bool>,
    generation: String,
}
impl<'a> Client<'a> {
    pub fn connect(app: &'a Core, verify: bool) -> Result<Self> {
        let s = app.session()?;
        let http = Http::new(&s.cookies, &s.agent, app.fixture.clone())?;
        let who = if verify {
            let user = identify(&http)?;
            assert_same(&s.identity, &user)?;
            user
        } else {
            s.identity
        };
        let owner = who.owner()?;
        let scope = fingerprint(&[&owner, &s.generation])?;
        Ok(Self {
            app,
            http,
            who,
            owner,
            scope,
            started: Cell::new(false),
            generation: s.generation,
        })
    }
    pub fn verify_generation(&self) -> Result<()> {
        let current = self.app.session()?;
        assert_same(&self.who, &current.identity)?;
        require(
            current.generation == self.generation,
            "ACCOUNT_CHANGED",
            "已重新登录，请再次核对操作。",
        )
    }
    pub fn begin_write(&self) -> Result<()> {
        self.verify_generation()?;
        require(
            !self.started.replace(true),
            "DUPLICATE",
            "同一操作不能重复执行。",
        )
    }
    pub fn term_file(&self) -> String {
        format!("term-{}.json", self.owner)
    }
}
impl Core {
    pub(crate) fn session(&self) -> Result<Session> {
        self.paths.get(SESSION)?.ok_or_else(login_required)
    }
    pub(crate) fn save_login(&self, h: &Http, previous: Option<&Identity>, agent: &str) -> Result {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.check_windows(false)?;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        crate::exam::native::preflight()?;
        let who = identify(h)?;
        if let Some(old) = previous {
            assert_same(old, &who)?;
        }
        let cookies = h.cookies();
        require(!cookies.is_empty(), "NO_COOKIES", "尚未建立登录会话。")?;
        let s = Session {
            identity: who,
            cookies,
            agent: agent.to_string(),
            generation: random_id()?,
            saved: now(),
        };
        if let Some(old) = self.paths.get::<Session>(SESSION)?
            && old.identity.owner()? != s.identity.owner()?
        {
            self.clear_links()?;
        }
        self.paths.put(SESSION, &s)?;
        clear_qr(&self.paths)?;
        Ok(json!({"status":"verified","account":s.identity}))
    }
    /// CLI-only migration. The previously installed client and its data are never modified.
    pub fn import_session(&self, path: &Path) -> Result {
        let _guard = self.paths.lock("account.lock")?;
        require(
            !self.paths.root.join(SESSION).try_exists()?,
            "ALREADY_LOGGED_IN",
            "请先核实并退出已有的 Rust 会话。",
        )?;
        let raw = read_private(path, 2 * MIB)?;
        let s: Session =
            serde_json::from_slice(&raw).map_err(|_| err("BAD_SESSION", "旧版会话格式不匹配。"))?;
        let h = Http::new(&s.cookies, &s.agent, self.fixture.clone())?;
        self.save_login(&h, Some(&s.identity), &s.agent)
    }
    pub(crate) fn status(&self, doctor: bool) -> Result {
        let state = self.paths.get::<Session>(SESSION)?;
        let qr = self.paths.get::<Qr>(QR)?;
        // Check again under the account lock so expiration cannot delete a replacement challenge.
        if qr.as_ref().is_some_and(|q| !q.active())
            && let Ok(_guard) = self.paths.lock("account.lock")
            && self.paths.get::<Qr>(QR)?.is_some_and(|q| !q.active())
        {
            clear_qr(&self.paths)?;
        }
        let mut out = json!({"version":VERSION,"stored_session":state.is_some(),"verification":"not_checked",
            "account":state.as_ref().map(|s|s.identity.short()),"qr_pending":qr.is_some_and(|q|q.active()),
            "login_hint":if state.is_some() {"axxt profile"}else{"axxt login"}});
        if doctor {
            out["system"] = json!(std::env::consts::OS);
            out["arch"] = json!(std::env::consts::ARCH);
            out["data"] = json!(self.paths.root);
            out["runtime"] = json!("rust");
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            {
                out["system_chromium_detected"] = json!(crate::browser::chromium().is_ok());
            }
            out["tool_count"] = json!(crate::tools().len());
        }
        Ok(out)
    }
    pub(crate) fn start_qr(&self) -> Result {
        let h = Http::new(&[], AGENT, self.fixture.clone())?;
        let login = format!("{AUTH}/login");
        h.get(&login)
            .query(&[("fid", "-1"), ("refer", BASE)])
            .login()
            .send()?;
        let challenge = h
            .post(format!("{AUTH}/refreshQRCode"))
            .header("Referer", &login)
            .header("X-Requested-With", "XMLHttpRequest")
            .form(&[] as &[(&str, &str); 0])
            .login()
            .json()?;
        let uuid = string(&challenge["uuid"]);
        let enc = string(&challenge["enc"]);
        require(
            !uuid.is_empty() && !enc.is_empty(),
            "NO_QR",
            "登录服务未返回二维码。",
        )?;
        let bytes = h
            .get(format!("{AUTH}/createqr"))
            .query(&[("uuid", uuid.as_str()), ("fid", "-1")])
            .header("Referer", &login)
            .header("X-Requested-With", "XMLHttpRequest")
            .login()
            .limit(MIB)
            .send()?
            .bytes;
        let ext = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            "jpg"
        } else {
            return Err(err("NO_QR", "无效的二维码图像。"));
        };
        let state = Qr {
            at: now(),
            uuid,
            enc,
            cookies: h.cookies(),
            approved: false,
            ext: ext.into(),
        };
        clear_qr(&self.paths)?;
        self.paths.write(state.path()?, &bytes)?;
        if let Err(e) = self.paths.put(QR, &state) {
            clear_qr(&self.paths)?;
            return Err(e);
        }
        Ok(
            json!({"status":"waiting","path":self.paths.root.join(state.path()?),"expires_in":LIFETIME,
            "instruction":"用本人设备扫码。请勿上传或转发二维码。"}),
        )
    }
    pub fn qr_image(&self) -> Result<Vec<u8>> {
        let state = self
            .paths
            .get::<Qr>(QR)?
            .filter(Qr::active)
            .ok_or_else(|| err("NO_QR", "没有有效的登录二维码。"))?;
        read_private(&self.paths.root.join(state.path()?), MIB)
    }
    pub(crate) fn poll_qr(&self) -> Result {
        let mut state = self
            .paths
            .get::<Qr>(QR)?
            .ok_or_else(|| err("NO_QR", "没有正在等待的二维码。"))?;
        if !state.active() {
            clear_qr(&self.paths)?;
            return Err(err("EXPIRED", "二维码已过期。"));
        }
        let h = Http::new(&state.cookies, AGENT, self.fixture.clone())?;
        if !state.approved {
            let result = h
                .post(format!("{AUTH}/getauthstatus/v2"))
                .header("Referer", &format!("{AUTH}/login"))
                .header("X-Requested-With", "XMLHttpRequest")
                .form(&[
                    ("uuid", state.uuid.as_str()),
                    ("enc", &state.enc),
                    ("doubleFactorLogin", "0"),
                ])
                .login()
                .json()?;
            state.cookies = h.cookies();
            state.approved = truth(&result["status"]);
            self.paths.put(QR, &state)?;
            if !state.approved {
                return match string(&result["type"]).as_str() {
                    "2" => {
                        clear_qr(&self.paths)?;
                        Err(err("EXPIRED", "二维码已失效。"))
                    }
                    "4" => Ok(json!({"status":"confirm_on_phone"})),
                    _ => Ok(json!({"status":"waiting"})),
                };
            }
        }
        self.save_login(&h, None, AGENT)
    }
    pub fn cancel_login(&self) -> Result<()> {
        let _guard = self.paths.lock("account.lock")?;
        clear_qr(&self.paths)
    }
    pub(crate) fn logout(&self) -> Result {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.check_windows(true)?;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        crate::exam::native::preflight()?;
        self.clear_history()?;
        self.clear_links()?;
        clear_qr(&self.paths)?;
        self.paths.remove(SESSION)?;
        for item in std::fs::read_dir(self.paths.root())? {
            let name = item?.file_name().to_string_lossy().into_owned();
            if let Some(k) = name
                .strip_prefix("term-")
                .and_then(|s| s.strip_suffix(".json"))
                && k.len() == 64
                && k.bytes().all(|b| b.is_ascii_hexdigit())
            {
                self.paths.remove(&name)?;
            }
        }
        Ok(json!({"local_session":"removed","note":"已退出本机 Rust 会话，保留待交文件与下载。"}))
    }
}
fn clear_qr(paths: &Paths) -> Result<()> {
    for n in [QR, "login-qr.png", "login-qr.jpg"] {
        paths.remove(n)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::{
        blocking::Request,
        header::{HeaderMap, SET_COOKIE},
    };
    use std::{
        io::Cursor,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    struct QrService(AtomicUsize);
    impl Wire for QrService {
        fn exchange(&self, r: Request) -> Result<Stream> {
            let mut headers = HeaderMap::new();
            let bytes = match r.url().path() {
                "/login" => b"start".to_vec(),
                "/refreshQRCode" => json!({"uuid":"untrusted-id","enc":"private"})
                    .to_string()
                    .into_bytes(),
                "/createqr" => b"\x89PNG\r\n\x1a\nfake".to_vec(),
                "/getauthstatus/v2" => {
                    if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                        json!({"status":0,"type":"4"}).to_string().into_bytes()
                    } else {
                        headers.append(
                            SET_COOKIE,
                            "_uid=123; Domain=chaoxing.com; Path=/; Secure; HttpOnly"
                                .parse()
                                .unwrap(),
                        );
                        headers.append(
                            SET_COOKIE,
                            "fid=42; Domain=chaoxing.com; Path=/; Secure"
                                .parse()
                                .unwrap(),
                        );
                        json!({"status":true,"url":"https://not-a-service.invalid/collect"})
                            .to_string()
                            .into_bytes()
                    }
                }
                "/mooc/accountManage" => {
                    b"<span id='uid'>123</span><span id='messageName'>User</span>".to_vec()
                }
                _ => panic!("unexpected route"),
            };
            Ok(Stream {
                status: 200,
                headers,
                body: Box::new(Cursor::new(bytes)),
            })
        }
    }
    #[test]
    fn qr_flow_uses_only_fixed_account_endpoint() {
        let tmp = tempfile::tempdir().unwrap();
        let app = Core {
            paths: Paths::new(tmp.path().join("app"), tmp.path().join("out")).unwrap(),
            fixture: Some(Arc::new(QrService(AtomicUsize::new(0)))),
        };
        let qr = app.call("login_qr", json!({}));
        assert_eq!(qr["ok"], true, "{qr}");
        assert!(!qr.to_string().contains("untrusted-id"));
        assert!(app.qr_image().is_ok());
        assert_eq!(
            app.call("login_poll", json!({}))["data"]["status"],
            "confirm_on_phone"
        );
        assert!(app.session().is_err());
        let done = app.call("login_poll", json!({}));
        assert_eq!(done["data"]["status"], "verified", "{done}");
        assert!(app.qr_image().is_err());
        assert_eq!(app.session().unwrap().identity.fid, "42");
        assert_eq!(app.call("logout", json!({}))["ok"], true);
        assert!(app.session().is_err());
    }
    #[test]
    fn expired_qr_removed_on_status() {
        let app = Core::demo().unwrap();
        let qr = Qr {
            at: now() - 300,
            uuid: "unused".into(),
            enc: "unused".into(),
            approved: false,
            ext: "png".into(),
            cookies: vec![],
        };
        app.paths.put(QR, &qr).unwrap();
        app.paths.write(qr.path().unwrap(), b"dummy").unwrap();
        assert_eq!(app.call("status", json!({}))["data"]["qr_pending"], false);
        assert!(!app.paths.root().join(QR).exists());
        assert!(!app.paths.root().join(qr.path().unwrap()).exists());
    }
}
