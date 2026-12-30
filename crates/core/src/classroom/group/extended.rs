use super::*;
use crate::Core;
use std::sync::atomic::Ordering::SeqCst;

fn ok(app: &Core, name: &str, args: Value) -> Value {
    let mut r = app.call(name, args);
    assert_eq!(r["ok"], true, "{name}: {r}");
    r["data"].take()
}
fn info(app: &Core, id: &str) -> Value {
    ok(
        app,
        "group_task",
        json!({"course":"11:21","activity_id":id}),
    )
}
fn args(d: &Value) -> Value {
    json!({"course":d["course"],"activity_id":d["activity"],"revision":d["revision"]})
}
fn ticket(p: &Value) -> Value {
    json!({"ticket":p["ticket"],"target":p["target"]})
}
fn stage(app: &Core, content: &[u8]) {
    crate::storage::store(
        &app.paths().inbox().unwrap(),
        "讲义.txt",
        content,
        8 * 1024 * 1024,
        None,
    )
    .unwrap();
}

#[test]
fn personal_draft_can_be_updated_then_submitted_but_team_content_is_protected() {
    let (core, wire) = Core::simulated().unwrap();
    let first = info(&core, "68");
    let mut req = args(&first);
    req["text"] = json!("蓝色块");
    let p = ok(&core, "prepare_group_draft", req.clone());
    assert_eq!(wire.writes.load(SeqCst), 0);
    let saved = ok(&core, "confirm", ticket(&p));
    assert_eq!(saved["phase"], "draft_saved");
    assert_eq!(core.call("confirm", ticket(&p))["ok"], false);
    let next = info(&core, "68");
    assert_eq!(next["my_draft"], "蓝色块");
    assert_eq!(next["my_submission"], false);
    assert_eq!(next["team_submission"], false);
    assert_ne!(first["revision"], next["revision"]);
    assert_eq!(
        core.call("prepare_group_draft", req.clone())["error"]["code"],
        "STALE"
    );
    req["revision"] = next["revision"].clone();
    assert_eq!(
        core.call("prepare_group_draft", req.clone())["error"]["code"],
        "UNCHANGED"
    );
    req["text"] = json!("蓝色块和橙色圆点");
    let p = ok(&core, "prepare_group_draft", req.clone());
    assert!(string(&p["preview"]["effect"]).contains("本人原草稿"));
    assert_eq!(ok(&core, "confirm", ticket(&p))["phase"], "draft_saved");
    req["revision"] = info(&core, "68")["revision"].clone();
    let submit = ok(&core, "prepare_group_submit", req);
    assert_eq!(ok(&core, "confirm", ticket(&submit))["phase"], "submitted");
    assert!(info(&core, "68").get("my_draft").is_none());
    for input in [
        json!({"pptUserAttend":{"uid":"909","draft":"其他成员","status":0}}),
        json!({"pptUserAttend":{"uid":"101","draft":"非文本","status":3}}),
        json!({"pptUserAttend":{"uid":"101","draft":"<p>富文本</p>","status":0}}),
        json!({"pptUserAttend":{"uid":"101","draft":"甲","draftContent":"乙","status":0}}),
        json!({"taskGroupInfo":{"draft":"共同内容"}}),
    ] {
        assert!(draft::own("101", &Value::Null, &input).is_none());
    }
}

#[test]
fn files_are_local_until_confirmation_and_bytes_must_still_match() {
    let (app, wire) = Core::simulated().unwrap();
    stage(&app, b"blue");
    let d = info(&app, "68");
    let mut q = args(&d);
    q["text"] = json!("配色说明");
    q["file"] = json!("讲义.txt");
    for file in ["../讲义.txt", "/tmp/讲义.txt", "not-here.txt"] {
        let mut bad = q.clone();
        bad["file"] = json!(file);
        assert_eq!(app.call("prepare_group_submit", bad)["ok"], false);
    }
    let plan = ok(&app, "prepare_group_submit", q.clone());
    assert_eq!(plan["preview"]["file"]["bytes"], 4);
    assert!(!plan.to_string().contains("Ymx1ZQ=="));
    assert!(!plan.to_string().contains("inbox/"));
    assert_eq!(wire.writes.load(SeqCst), 0);
    std::fs::write(app.paths().inbox().unwrap().join("讲义.txt"), b"pink").unwrap();
    let result = app.call("confirm", ticket(&plan));
    assert_eq!(result["data"]["state"], "stale");
    assert_eq!(wire.writes.load(SeqCst), 0);
    let plan = ok(&app, "prepare_group_fill", q.clone());
    assert_eq!(ok(&app, "confirm", ticket(&plan))["phase"], "filled");
    assert_eq!(info(&app, "68")["team_submission"], false);
    let plan = ok(&app, "prepare_group_submit", q);
    let done = ok(&app, "confirm", ticket(&plan));
    assert_eq!(done["phase"], "submitted");
    assert_eq!(wire.writes.load(SeqCst), 1);
    let expected = &plan["preview"]["file"];
    for receipt in [
        json!({}),
        json!({"files":[{"name":"讲义.txt","bytes":4}]}),
        json!({"attachments":[expected,expected]}),
        json!({"files":[expected],"attachment":expected}),
        json!({"files":[{"name":"讲义.txt","bytes":4,"sha256":digest(b"blue")}]}),
    ] {
        assert!(!attachment::receipt(&receipt, expected));
    }
}
#[test]
fn student_can_join_or_create_only_when_unassigned() {
    for (op, name, phase) in [
        ("join", "水彩组", "joined"),
        ("create", "晨曦组", "created"),
    ] {
        let (app, wire) = Core::simulated().unwrap();
        let d = info(&app, "72");
        assert_eq!(d["unassigned"], true);
        assert_eq!(d["can_edit"], false);
        assert_eq!(d["group_choices"][1]["available"], false);
        assert!(!d.to_string().contains("_key"));
        let mut q = args(&d);
        q["group_name"] = json!("素描组");
        assert_eq!(
            app.call("prepare_group_join", q.clone())["error"]["code"],
            "GROUP_FULL"
        );
        assert_eq!(
            app.call("prepare_group_create", q.clone())["error"]["code"],
            "GROUP_EXISTS"
        );
        q["group_name"] = json!(name);
        let plan = ok(&app, &format!("prepare_group_{op}"), q.clone());
        assert!(string(&plan["preview"]["effect"]).contains(name));
        assert_eq!(wire.writes.load(SeqCst), 0);
        let done = ok(&app, "confirm", ticket(&plan));
        assert_eq!(done["phase"], phase);
        let updated = info(&app, "72");
        assert_eq!(updated["group_name"], name);
        assert_eq!(updated["is_leader"], op == "create");
        assert_eq!(updated["team_submission"], false);
        q["revision"] = updated["revision"].clone();
        assert_eq!(app.call("prepare_group_join", q)["ok"], false);
        assert_eq!(app.call("confirm", ticket(&plan))["ok"], false);
        assert_eq!(wire.writes.load(SeqCst), 1);
    }
}
#[test]
fn timeouts_do_not_dispatch_a_second_member_action() {
    let (app, wire) = Core::simulated().unwrap();
    let mut q = args(&info(&app, "72"));
    q["group_name"] = json!("水彩组");
    let plan = ok(&app, "prepare_group_join", q);
    wire.timeout.store(true, SeqCst);
    wire.unconfirmed.store(true, SeqCst);
    let result = app.call("confirm", ticket(&plan));
    assert_eq!(result["data"]["state"], "uncertain");
    assert_eq!(wire.writes.load(SeqCst), 1);
    assert_eq!(info(&app, "72")["unassigned"], true);
    assert_eq!(app.call("confirm", ticket(&plan))["ok"], false);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "Private Chromium with synthetic controls only. No network or platform data."]
fn group_browser_checks_drafts_uploaded_bytes_and_student_only_controls() {
    use crate::browser::Browser;
    let app = Core::demo().unwrap();
    let c = Client::connect(&app, false).unwrap();
    let course = c.course("11:21").unwrap();
    let d = info(&app, "68");
    let url = task_page(&d, &course, "68", &c.who.fid).unwrap();
    let driver = format!(
        "arg=>((location)=>({})(arg))(new URL({}))",
        controller::DRIVER,
        json!(url.as_str())
    );
    let mut browser = Browser::launch(false).unwrap();
    let mut b = json!({"text":"新正文","previous":"旧草稿","group_id":"78","title":d["title"],
        "is_leader":true,"group_name":"蓝调组","deadline":now()+90});
    let page = |x: &mut Browser, html: &str| {
        x.eval(
            "args=>{document.body.innerHTML=args;window.clicked=[];return true}",
            json!(format!(
                r#"<h1>校园一角 · 合作海报</h1><input type="hidden" name="uid" value="101">{html}"#
            )),
        )
        .unwrap()
    };
    let run = |browser: &mut Browser, b: &Value, op: &str| -> Value {
        browser
            .eval(&driver, controller::input(&c, b, &url, op))
            .unwrap()["result"]
            .clone()
    };
    let clicks = |browser: &mut Browser| browser.eval("()=>window.clicked", Value::Null).unwrap();
    let form = r#"<form action="https://mobilelearn.chaoxing.com/" method="post" enctype="multipart/form-data">
        <input type="hidden" name="groupId" value="78"><textarea name="answer">旧草稿</textarea>
        <input type="file" name="attachment" accept="text/plain" onchange="window.clicked.push('file')">
        <button type="button" onclick="window.clicked.push('draft')">保存草稿</button>
        <button type="button" onclick="window.clicked.push('submit')">提交任务</button></form>"#;
    page(&mut browser, form);
    b["previous"] = json!("非本人内容");
    assert_eq!(run(&mut browser, &b, "inspect"), "occupied");
    b["previous"] = json!("旧草稿");
    for (op, result) in [
        ("inspect", "ready"),
        ("fill", "filled"),
        ("check", "filled"),
        ("draft", "clicked"),
    ] {
        assert_eq!(run(&mut browser, &b, op), result, "{op}");
    }
    assert_eq!(clicks(&mut browser), json!(["draft"]));
    stage(&app, b"blue");
    b["op"] = json!("submit");
    b["file"] = attachment::describe(&c, "讲义.txt").unwrap();
    b = attachment::materialize(&c, &b).unwrap();
    for swap in [true, false] {
        page(&mut browser, form);
        for (op, result) in [
            ("inspect", "ready"),
            ("fill", "filled"),
            ("check", "filled"),
            ("attach", "attached"),
            ("file_check", "attached"),
        ] {
            assert_eq!(run(&mut browser, &b, op), result, "{op}");
        }
        if swap {
            // Same name, MIME and length; the content has changed.
            browser.eval("()=>{const t=new DataTransfer();t.items.add(new File(['pink'],'讲义.txt',{type:'text/plain'}));document.querySelector('input[type=file]').files=t.files;return true}",Value::Null).unwrap();
            assert_eq!(run(&mut browser, &b, "click"), "changed");
            assert_eq!(clicks(&mut browser), json!(["file"]));
        } else {
            assert_eq!(run(&mut browser, &b, "click"), "clicked");
            assert_eq!(clicks(&mut browser), json!(["file", "submit"]));
        }
    }
    page(
        &mut browser,
        &form.replace("name=\"attachment\"", "name=\"comment\""),
    );
    assert_eq!(run(&mut browser, &b, "inspect"), "manual");
    page(&mut browser, form);
    assert_eq!(run(&mut browser, &b, "fill"), "filled");
    assert_eq!(run(&mut browser, &b, "attach"), "attached");
    browser.eval(r#"()=>{
        const f=document.querySelector('[name=attachment]').files[0]
        const read=f.arrayBuffer.bind(f)
        f.arrayBuffer=async()=>{const bytes=await read();document.querySelector('[name=uid]').value='909';return bytes}
        return true
    }"#,Value::Null).unwrap();
    assert_eq!(run(&mut browser, &b, "click"), "changed");
    assert_eq!(clicks(&mut browser), json!(["file"]));
    let mut team = json!({"team":{"name":"水彩组","id":"79"},"group_id":"","title":d["title"],"deadline":now()+90});
    let row = r#"<li data-group-id="79" data-group-name="水彩组">水彩组<button type="button" onclick="window.clicked.push('join')">加入</button></li>"#;
    page(&mut browser, &format!("{row}{row}"));
    assert_eq!(run(&mut browser, &team, "join"), "manual");
    assert_eq!(clicks(&mut browser), json!([]));
    page(&mut browser, row);
    assert_eq!(run(&mut browser, &team, "join_inspect"), "ready");
    assert_eq!(run(&mut browser, &team, "join"), "clicked");
    assert_eq!(clicks(&mut browser), json!(["join"]));
    team["team"] = json!({"name":"晨曦组"});
    let editor = r#"<div class="group-editor"><input name="groupName"><button type="button"
        onclick="window.clicked.push('created')">确认创建</button></div>"#;
    page(
        &mut browser,
        &editor.replace(
            "<input name=",
            r#"<input type=checkbox checked><input name="#,
        ),
    );
    assert_eq!(run(&mut browser, &team, "create_fill"), "blocked");
    assert_eq!(clicks(&mut browser), json!([]));
    page(&mut browser, editor);
    for (op, result) in [
        ("create_inspect", "ready"),
        ("create_begin", "opened"),
        ("create_fill", "filled"),
        ("create", "clicked"),
    ] {
        assert_eq!(run(&mut browser, &team, op), result, "{op}");
    }
    assert_eq!(clicks(&mut browser), json!(["created"]));
}

#[test]
fn eight_mib_file_stays_out_of_the_preview_and_requires_every_ordered_piece() {
    use crate::storage::MIB;
    let (app, wire) = Core::simulated().unwrap();
    let bytes = vec![b'z'; (8 * MIB) as usize];
    stage(&app, &bytes);
    let initial = info(&app, "68");
    let mut q = args(&initial);
    q["text"] = json!("课程附件");
    q["file"] = json!("讲义.txt");
    let plan = ok(&app, "prepare_group_submit", q.clone());
    assert_eq!(plan["preview"]["file"]["bytes"], 8 * MIB);
    assert!(plan.to_string().len() < 4096);
    assert!(plan["preview"].get("_parts").is_none());
    assert_eq!(wire.writes.load(SeqCst), 0);
    let done = ok(&app, "confirm", ticket(&plan));
    assert_eq!(done["phase"], "submitted");
    assert_eq!(done["verified"], true);
    assert_eq!(wire.writes.load(SeqCst), 1);
    assert!(ok(&app, "actions", json!({})).to_string().len() < 4096);
    let c = Client::connect(&app, false).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(app.paths().inbox().unwrap().join("讲义.txt"))
        .unwrap()
        .set_len(8 * MIB + 1)
        .unwrap();
    assert!(attachment::describe(&c, "讲义.txt").is_err());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "Private Chromium. In-memory 8 MiB fixture only; no request or navigation."]
fn segmented_group_file_reassembles_once_on_the_reviewed_picker() {
    let app = Core::demo().unwrap();
    let c = Client::connect(&app, false).unwrap();
    let mut data = info(&app, "68");
    data["group_id"] = json!("78");
    data["op"] = json!("submit");
    data["text"] = json!("合成数据");
    data["deadline"] = json!(now() + 90);
    stage(&app, &vec![b't'; 8 * 1024 * 1024]);
    data["file"] = attachment::describe(&c, "讲义.txt").unwrap();
    let ready = attachment::materialize(&c, &data).unwrap();
    let parts = attachment::parts(&ready);
    assert_eq!(parts.len(), 32);
    assert!(ready.get("_encoded").is_none());
    let url = c.group_url(&ready).unwrap();
    let mut browser = crate::browser::Browser::launch(false).unwrap();
    let driver = format!(
        "s=>((location)=>({})(s))(new URL({}))",
        controller::DRIVER,
        json!(url.as_str())
    );
    let fixture = r#"()=>{
        window.changeCount=0;window.submits=0;
        document.body.innerHTML='<h1>校园一角 · 合作海报</h1><form method="post" enctype="multipart/form-data" action="https://mobilelearn.chaoxing.com/"><input type="hidden" name="uid" value="101"><input type="hidden" name="groupId" value="78"><textarea name="answer">合成数据</textarea><input id="upload" type="file" name="attachment" onchange="window.changeCount++"><button type="button" onclick="window.submits++">提交任务</button></form>';
        return true
    }"#;
    browser.eval(fixture, Value::Null).unwrap();
    let part = |index: usize| controller::part(&c, &ready, &url, &parts[index]);
    let action = |s: &str| controller::input(&c, &ready, &url, s);
    for (i, status) in [(1, "changed"), (0, "staged"), (0, "changed")] {
        assert_eq!(browser.eval(&driver, part(i)).unwrap()["result"], status);
    }
    assert_eq!(
        browser.eval(&driver, action("attach")).unwrap()["result"],
        "changed"
    );
    assert_eq!(
        browser.eval("()=>window.changeCount", Value::Null).unwrap(),
        0
    );
    browser.eval(fixture, Value::Null).unwrap();
    for i in 0..parts.len() {
        let packet = part(i);
        assert!(
            (driver.encode_utf16().count() + packet.to_string().encode_utf16().count()) * 2
                < 820_000
        );
        assert_eq!(browser.eval(&driver, packet).unwrap()["result"], "staged");
    }
    assert_eq!(
        browser.eval("()=>window.changeCount", Value::Null).unwrap(),
        0
    );
    for (name, result) in [
        ("attach", "attached"),
        ("file_check", "attached"),
        ("click", "clicked"),
    ] {
        let packet = action(name);
        assert!(packet.to_string().len() < 4096);
        assert_eq!(browser.eval(&driver, packet).unwrap()["result"], result);
    }
    assert_eq!(browser.eval("()=>[window.changeCount,window.submits,document.getElementById('upload').files[0].size]",Value::Null).unwrap(),
        json!([1,1,8*1024*1024]));
}
