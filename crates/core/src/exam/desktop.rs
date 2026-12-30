//! One foreground browser per session. Communication stays inside the private data
//! directory. There is no externally supplied JavaScript, page address or debugging port.
use super::controller::{Call, ENTRY, Engine, ExamTab};
use super::*;
#[cfg(test)]
use super::{controller::DRIVER, paper::Page};
use crate::{browser::Browser, windows};
use std::{
    fs,
    io::{Read, Write},
    net::Shutdown,
    os::unix::{
        ffi::OsStrExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
use url::Url;

const LIMIT: u64 = 2 * 1024 * 1024;
// Only a command may contain a base64-encoded 5 MiB photo. Replies retain the smaller cap.
const COMMAND_LIMIT: u64 = 8 * 1024 * 1024;
impl Engine for &mut Browser {
    fn run_page(&mut self, input: Value) -> Result {
        self.eval(super::controller::DRIVER, input)
    }
    fn sync_tab(&mut self) -> Result<()> {
        self.exam_tab().map(|_| ())
    }
}
pub(crate) fn official_exam(s: &str) -> bool {
    Url::parse(s).is_ok_and(|u| {
        u.scheme() == "https"
            && matches!(
                u.host_str(),
                Some("mooc1-api.chaoxing.com" | "mooc1.chaoxing.com")
            )
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.path().starts_with("/exam-ans/")
    })
}
fn socket_path(c: &Client<'_>, id: &str) -> Result<PathBuf> {
    windows::name(id)?;
    let p = c
        .app
        .paths
        .root()
        .join(format!("ex-{}.sock", &digest(id)[..20]));
    require(
        p.as_os_str().as_bytes().len() <= 102,
        "BAD_HOME",
        "私有目录路径过长，无法开启考试窗口。",
    )?;
    Ok(p)
}
pub(crate) fn preflight(c: &Client<'_>) -> Result<()> {
    socket_path(c, &random_id()?)?;
    Ok(())
}
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn prepare_peer(socket: &UnixStream) -> Result<()> {
    // Darwin inherits O_NONBLOCK from the listening socket. A timeout alone
    // does not restore blocking I/O. Both halves need to transfer a whole
    // bounded message, even if the peer's first buffer fills up.
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    socket.set_write_timeout(Some(Duration::from_secs(3)))?;
    Ok(())
}
fn read_json<T: serde::de::DeserializeOwned>(socket: &UnixStream, limit: u64) -> Result<T> {
    let mut bytes = vec![];
    socket.take(limit + 1).read_to_end(&mut bytes)?;
    require(
        bytes.len() as u64 <= limit,
        "TOO_LARGE",
        "试卷内容过大，请直接核对官方窗口。",
    )?;
    serde_json::from_slice(&bytes).map_err(|e| {
        err("EXAM_IO", "未能取得完整的考试窗口响应。")
            .with(json!({"received_bytes": bytes.len(),"truncated": e.is_eof()}))
    })
}
fn send(socket: &mut UnixStream, data: &impl Serialize, limit: u64) -> Result<()> {
    let body = serde_json::to_vec(data).map_err(|_| bad())?;
    require(
        body.len() as u64 <= limit,
        "TOO_LARGE",
        "试卷或答案超出大小限制。",
    )?;
    socket.write_all(&body)?;
    socket.shutdown(Shutdown::Write)?;
    Ok(())
}
fn no_window() -> Problem {
    err(
        "NO_WINDOW",
        "未找到本次登录的独立考试窗口。请在原主机查看或核实平台记录。",
    )
}
fn rpc(c: &Client<'_>, key: &str, cmd: &Call) -> Result {
    let data = c.window(key)?;
    require(
        data["mode"] == "exam" && data["status"] == "waiting_user",
        "NO_WINDOW",
        "考试窗口尚未就绪或已关闭，请先核对原窗口。",
    )?;
    let mut stream = UnixStream::connect(socket_path(c, key)?).map_err(|_| no_window())?;
    stream.set_read_timeout(Some(Duration::from_secs(160)))?;
    stream.set_write_timeout(Some(Duration::from_secs(4)))?;
    send(&mut stream, cmd, COMMAND_LIMIT)?;
    let mut reply: Value = read_json(&stream, LIMIT)?;
    if reply["ok"] != true {
        return Err(match reply["code"].as_str() {
            Some("STALE") => err("STALE", "考试页面已变化。"),
            Some("EXAM_BUSY") => err("EXAM_BUSY", "请等待官方页面完成保存或切页。"),
            Some("OFFICIAL_REQUIRED") => {
                err("OFFICIAL_REQUIRED", "请先在官方窗口完成必要的本人操作。")
            }
            Some("EXAM_STRUCTURE") => super::controller::structure_error(&reply["details"]),
            Some("UNKNOWN_PAGE") => err(
                "UNKNOWN_PAGE",
                "无法读取考试页面字段，请核对页面是否已加载。",
            ),
            Some("BROWSER_ERROR") => err("BROWSER_ERROR", "考试浏览器未能读完页面，请检查原窗口。"),
            Some("TOO_LARGE") => err("TOO_LARGE", "考试页面内容过大，请查看原窗口。"),
            Some("EXAM_AMBIGUOUS") => err("EXAM_AMBIGUOUS", "当前考试窗口无法唯一定位。"),
            Some("TARGET_CHANGED") => {
                err("TARGET_CHANGED", "官方窗口中的账号、试卷或作答记录已变化。")
            }
            _ => err("EXAM_IO", "无法读取考试窗口。请在页面中核实当前状态。"),
        });
    }
    Ok(reply["value"].take())
}
pub(super) fn inspect(c: &Client<'_>, id: &str) -> Result<Screen> {
    let mut key = id.to_string();
    if key.is_empty() {
        for candidate in c.app.windows()? {
            if let Ok(v) = c.window(&candidate)
                && v["mode"] == "exam"
                && v["status"] == "waiting_user"
            {
                require(
                    key.is_empty(),
                    "EXAM_AMBIGUOUS",
                    "发现多个考试窗口，需要精确编号。",
                )?;
                key = candidate;
            }
        }
    }
    if key.is_empty() {
        return Err(no_window());
    }
    let state: Screen =
        serde_json::from_value(rpc(c, &key, &Call::Inspect)?).map_err(|_| unknown())?;
    require(state.window_id == key, "TARGET_CHANGED", "窗口标识已变化。")?;
    state.verify()?;
    Ok(state)
}
pub(super) fn execute(c: &Client<'_>, current: &Screen, op: &Operation) -> Result {
    rpc(
        c,
        &current.window_id,
        &Call::Change {
            revision: current.revision(&c.scope)?,
            operation: op.clone(),
        },
    )
}

pub(crate) fn serve(
    c: &Client<'_>,
    id: &str,
    entry: &Value,
    data: &mut Value,
    b: &mut Browser,
) -> Result<()> {
    let path = windows::name(id)?;
    let bind = socket_path(c, id)?;
    let listener = UnixListener::bind(&bind)?;
    let _cleanup = Cleanup(bind);
    listener.set_nonblocking(true)?;
    b.goto(LIST)?;
    c.verify_generation()?;
    if entry["review_only"] == true || entry["can_open"] == true {
        let search = |mode: &str| json!({"name":entry["name"],"_search":mode});
        let first = b.eval(ENTRY, search("apply"));
        if !first.as_ref().is_ok_and(|reply| reply["ready"] == true) {
            require(
                first.as_ref().is_err() || first.as_ref().is_ok_and(|r| r["searching"] == true),
                "EXAM_LIST",
                "无法确认考试筛选入口。",
            )?;
            let mut ready = false;
            for _ in 0..32 {
                c.pause(200);
                if b.eval(ENTRY, search("check"))
                    .is_ok_and(|v| v["ready"] == true)
                {
                    ready = true;
                    break;
                }
            }
            require(ready, "EXAM_LIST", "未核对到筛选结果，未进入考试。")?;
        }
        c.verify_generation()?;
    }
    let click = b.eval(ENTRY, entry.clone());
    // Selection may navigate the top frame before CDP can return.
    if let Ok(v) = click
        && v["clicked"] != true
    {
        return Err(err("EXAM_UNAVAILABLE", "没有唯一的可用考试入口。"));
    }
    let mut tab = ExamTab {
        browser: b,
        name: string(&entry["name"]),
        key: string(&entry["exam_key"]),
        id: id.into(),
        owner: c.who.uid.clone(),
        review_only: entry["review_only"] == true,
        target: json!({"course":entry["course_key"],"exam":entry["_exam_id"]}),
        bound: None,
    };
    let mut heartbeat = Instant::now();
    let mut unavailable = 0;
    data["status"] = json!("waiting_user");
    data["exam_key"] = entry["exam_key"].clone();
    data["updated"] = json!(now());
    c.app.paths.put(&path, data)?;
    loop {
        if heartbeat.elapsed() >= Duration::from_secs(3) {
            c.verify_generation()?;
            if c.app.paths.root().join(format!("{path}.stop")).exists() {
                return Err(err("STOPPED", "考试窗口已停止。"));
            }
            let loaded = tab.browser.exam_tab();
            let exists = loaded.as_ref().is_ok_and(|v| *v)
                || loaded.is_ok()
                    && tab
                        .browser
                        .eval("()=>location.pathname", Value::Null)
                        .is_ok_and(|v| {
                            v.as_str().is_some_and(|p| {
                                p.starts_with("/exam-ans/") && !p.ends_with("/examlist")
                            })
                        });
            // Do not kill a user's active exam on an unfamiliar page or a temporary dialog.
            if !exists && tab.browser.exited() {
                break;
            }
            if exists {
                unavailable = 0;
            } else {
                unavailable += 1;
            }
            if unavailable >= 3 && tab.browser.no_exam_pages() {
                break;
            }
            data["updated"] = json!(now());
            c.app.paths.put(&path, data)?;
            heartbeat = Instant::now();
        }
        match listener.accept() {
            Ok((mut socket, _)) => {
                prepare_peer(&socket)?;
                let reply = match read_json::<Call>(&socket, COMMAND_LIMIT).and_then(|op| {
                    c.verify_generation()?;
                    tab.handle(&c.scope, op)
                }) {
                    Ok(value) => json!({"ok":true,"value":value}),
                    Err(e) if e.code == "EXAM_STRUCTURE" => {
                        json!({"ok":false,"code":e.code,"details":super::controller::structure_error(&e.details).details})
                    }
                    Err(e) => json!({"ok":false,"code":e.code}),
                };
                if let Err(e) = send(&mut socket, &reply, LIMIT)
                    && e.code == "TOO_LARGE"
                {
                    // The size check happens before write_all. A failed write
                    // may be partial, and must never trigger another response.
                    let _ = send(&mut socket, &json!({"ok":false,"code":"TOO_LARGE"}), LIMIT);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(65))
            }
            Err(e) => return Err(e.into()),
        }
    }
    data["status"] = json!("stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_paper_and_large_command_cross_a_nonblocking_listener() {
        // REAL_REDACTED transport symptom: on macOS the reply was truncated
        // at 8192 bytes. The payload below is entirely SYNTHETIC.
        let dir = tempfile::tempdir().unwrap();
        let addr = dir.path().join("paper.sock");
        let server = UnixListener::bind(&addr).unwrap();
        server.set_nonblocking(true).unwrap();
        let mut client = UnixStream::connect(&addr).unwrap();
        let (mut peer, _) = server.accept().unwrap();
        // Linux does not inherit this flag. Exercise the same condition on both OSes.
        #[cfg(not(target_os = "macos"))]
        peer.set_nonblocking(true).unwrap();
        send(&mut client, &json!({"inspect":true}), COMMAND_LIMIT).unwrap();
        prepare_peer(&peer).unwrap();
        let sender = thread::spawn(move || {
            let input: Value = read_json(&peer, COMMAND_LIMIT).unwrap();
            assert_eq!(input["inspect"], true);
            send(&mut peer, &json!({"paper":"example".repeat(50000)}), LIMIT)
        });
        thread::sleep(Duration::from_millis(35));
        let response = read_json::<Value>(&client, LIMIT);
        let result = sender.join().unwrap();
        assert!(response.is_ok(), "{result:?}: {:?}", response.err());
        assert_eq!(response.unwrap()["paper"].as_str().unwrap().len(), 350000);
        result.unwrap();
    }
    #[test]
    fn peer_waits_for_delayed_and_fragmented_input() {
        // SYNTHETIC: a client can connect before it has encoded its command.
        let (mut client, peer) = UnixStream::pair().unwrap();
        peer.set_nonblocking(true).unwrap();
        prepare_peer(&peer).unwrap();
        client.write_all(br#"{"input":""#).unwrap();
        let worker = thread::spawn(move || read_json::<Value>(&peer, COMMAND_LIMIT));
        thread::sleep(Duration::from_millis(25));
        client.write_all(&vec![b'x'; 32000]).unwrap();
        client.write_all(br#""}"#).unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        assert_eq!(
            worker.join().unwrap().unwrap()["input"]
                .as_str()
                .unwrap()
                .len(),
            32000
        );
    }

    #[test]
    fn truncated_reply_contains_only_counts() {
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(br#"{"private":"must-not-leak"#).unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        let error = read_json::<Value>(&reader, LIMIT).unwrap_err();
        assert_eq!(error.code, "EXAM_IO");
        assert_eq!(error.details["truncated"], true);
        assert!(!error.response().to_string().contains("must-not-leak"));
    }
    fn local(script: &str, path: &str) -> String {
        format!(
            "a=>((location)=>({script})(a))(new URL('https://mooc1-api.chaoxing.com/exam-ans/{path}'))"
        )
    }
    fn fixture(b: &mut Browser) {
        b.eval(
            "html=>{document.open();document.write(html);document.close();return true}",
            json!(include_str!("fixture.html")),
        )
        .unwrap();
    }
    #[test]
    fn scoped_domains() {
        for url in [
            "http://mooc1-api.chaoxing.com/exam-ans/a",
            "https://mooc1-api.chaoxing.com.evil.invalid/exam-ans/test",
            "https://mooc1.chaoxing.com/other/",
            "https://user@mooc1.chaoxing.com/exam-ans/test",
            "https://mooc1.chaoxing.com:8081/exam-ans/test",
        ] {
            assert!(!official_exam(url));
        }
        assert!(official_exam(
            "https://mooc1-api.chaoxing.com/exam-ans/my-test"
        ));
    }
    #[test]
    #[ignore = "Private Chrome and a synthetic exam; no account or external requests"]
    fn exam_visible_form() {
        let mut b = Browser::launch(false).unwrap();
        fixture(&mut b);
        let script = local(DRIVER, "mooc2/exam/preview");
        let inspect = |b: &mut Browser| {
            b.eval(&script, json!({"op":"inspect","exam":"模拟课","uid":"101"}))
                .unwrap()
        };
        let data = inspect(&mut b);
        let mut p: Page = serde_json::from_value(data["page"].clone()).unwrap();
        assert_eq!(p.phase, Phase::Answering);
        assert_eq!(p.questions.len(), 5);
        assert_eq!(p.questions[0].options[0].text, "蓝色");
        let answers = json!({"41":"A","42":["A","C"],"43":"true","44":["明度","纯度"],"45":"<b>不应当成标签</b>"});
        let write = |p: &Page| json!({"op":"perform","exam":"模拟课","uid":"101","identity":data["identity"],"expected":p,"operation":{"op":"save","input":answers}});
        let v = b.eval(&script, write(&p)).unwrap();
        assert_eq!(v["result"], "saved", "{v}");
        assert_eq!(
            b.eval("()=>document.querySelector('#answer41').value", Value::Null)
                .unwrap(),
            "D"
        );
        assert_eq!(
            b.eval(
                "()=>[window.saves,!!window.fake,!!window.submits,!!document.querySelector('b')]",
                Value::Null
            )
            .unwrap(),
            json!([1, false, false, false])
        );
        assert_eq!(b.eval(&script, write(&p)).unwrap()["result"], "stale");
        let after = inspect(&mut b);
        p = serde_json::from_value(after["page"].clone()).unwrap();
        for q in &p.questions {
            assert_eq!(json!(q.answer), answers[&q.id]);
        }
        assert!(p.can_submit);
        let submit = json!({"op":"perform","exam":"模拟课","uid":"101","identity":data["identity"],"expected":p,"operation":{"op":"submit","input":{"allow_incomplete":false}}});
        assert_eq!(
            b.eval(&script, submit.clone()).unwrap()["result"],
            "clicked"
        );
        assert_eq!(b.eval(&script, submit).unwrap()["result"], "stale");
        assert_eq!(
            b.eval("()=>[window.submits,!!window.fake]", Value::Null)
                .unwrap(),
            json!([1, false])
        );
        assert_eq!(inspect(&mut b)["page"]["phase"], "submitted");
    }
    #[test]
    #[ignore = "Private Chrome and a synthetic exam; no account or external requests"]
    fn exam_entry_and_interlocks() {
        let mut b = Browser::launch(false).unwrap();
        let html = r#"<table><tr class="dataTr"><td>1</td><td>模拟课</td><td>2026-09-02 8:00 至 2026-09-03 18:00</td><td>60</td><td>进行中</td><td>未答</td><td>-</td><td>在线</td><td><button onclick="window.entered=(window.entered||0)+1">开始考试</button></td></tr></table>"#;
        let row = json!({"name":"模拟课","start":"2026-09-02T08:00:00","end":"2026-09-03T18:00:00","durationMin":"60","status":"进行中","answer":"未答","mode":"在线"});
        let entry = local(ENTRY, "exam/test/examcode/examlist");
        b.eval("s=>document.body.innerHTML=s", json!(html)).unwrap();
        assert_eq!(b.eval(ENTRY, row.clone()).unwrap()["clicked"], false);
        assert_eq!(b.eval(&entry, row.clone()).unwrap()["clicked"], true);
        b.eval("s=>document.body.innerHTML+=s", json!(html))
            .unwrap();
        assert_eq!(b.eval(&entry, row).unwrap()["clicked"], false);
        assert_eq!(b.eval("()=>window.entered", Value::Null).unwrap(), 1);
        fixture(&mut b);
        let apply = |b: &mut Browser, s: &str| {
            b.eval(
                "s=>document.body.insertAdjacentHTML('afterbegin',s)",
                json!(s),
            )
            .unwrap()
        };
        let script = local(DRIVER, "exam/test/reVersionTestStartNew");
        let args = json!({"op":"inspect","uid":"101","exam":"模拟课"});
        assert_eq!(
            b.eval(DRIVER, args.clone()).unwrap()["code"],
            "OFFICIAL_REQUIRED"
        );
        apply(&mut b, "<div class='verify-mask'>本人验证</div>");
        assert_eq!(
            b.eval(&script, args.clone()).unwrap()["page"]["phase"],
            "needs_user"
        );
        apply(&mut b, "<input type=hidden name=userId value=222>");
        assert_eq!(
            b.eval(&script, args.clone()).unwrap()["code"],
            "TARGET_CHANGED"
        );
        fixture(&mut b);
        b.eval(
            "()=>document.querySelector('.countdown').textContent='00:00'",
            Value::Null,
        )
        .unwrap();
        assert_eq!(b.eval(&script, args).unwrap()["page"]["phase"], "closed");
    }
}
#[cfg(test)]
#[path = "review_browser_tests.rs"]
mod review_browser_tests;
