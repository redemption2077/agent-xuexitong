use super::*;
use crate::{Core, net::Wire};
use std::sync::atomic::Ordering::SeqCst;

const TEXT: &str = "图书馆的晚霞\n以橙色窗光衬托蓝灰色墙面。";
fn call(c: &Core, name: &str, args: Value) -> Value {
    let result = c.call(name, args);
    assert_eq!(result["ok"], true, "{name}: {result}");
    result["data"].clone()
}
fn info(c: &Core) -> Value {
    call(
        c,
        "group_task",
        json!({"course":"11:21","activity_id":"68"}),
    )
}
fn args(d: &Value) -> Value {
    json!({"course":"11:21","activity_id":"68","revision":d["revision"],"text":TEXT})
}
fn confirm(c: &Core, p: &Value) -> Value {
    c.call(
        "confirm",
        json!({"ticket":p["ticket"],"target":p["target"]}),
    )
}
fn payload(d: &Value) -> Value {
    json!({"course":"11:21","activity":"68","revision":d["revision"],"grouped":true,"group_name":"蓝调组",
        "group_id":"78","title":d["title"],"is_leader":true,"new_editor":true,"answer_page":true,"op":"submit","text":TEXT,"deadline":now()+60})
}

#[test]
fn official_task_urls_are_finite_and_scoped() {
    let mut paths = BTreeSet::new();
    for grouped in [true, false] {
        for new_editor in [true, false] {
            for answer_page in [true, false] {
                let d =
                    json!({"grouped":grouped,"new_editor":new_editor,"answer_page":answer_page});
                let page = task_url(&d, "11", "21", "68", "102").unwrap();
                assert_eq!(page.origin().ascii_serialization(), MOBILE);
                assert_eq!(
                    page.query(),
                    Some("activeId=68&courseId=11&classId=21&fid=102&returnType=3")
                );
                assert!(paths.insert(page.path().to_owned()));
                assert!(task_url(&d, "11", "21&activeId=90", "68", "102").is_err());
            }
        }
    }
    assert!(paths.contains("/page/renwuNew/stu/taskDetailStuForAnswer_new"));
    assert!(paths.contains("/page/renwu/notGroup/taskDetailStuAndAnsDetailNotGroup"));
    assert!(task_url(&json!({"grouped":true}), "11", "21", "68", "102").is_err());
}

#[test]
fn open_fill_and_confirm_once_are_distinct() {
    let (core, wire) = Core::simulated().unwrap();
    let d = info(&core);
    assert_eq!(d["can_edit"], true);
    let mut open = args(&d);
    open.as_object_mut().unwrap().remove("text");
    let p = call(&core, "prepare_group_open", open);
    let opened = confirm(&core, &p);
    assert_eq!(opened["data"]["state"], "opened", "{opened}");
    assert_eq!(opened["data"]["verified"], false);
    let p = call(&core, "prepare_group_fill", args(&d));
    let filled = confirm(&core, &p);
    assert_eq!(filled["data"]["state"], "opened", "{filled}");
    assert_eq!(filled["data"]["phase"], "filled");
    assert_eq!(filled["data"]["verified"], false);
    assert_eq!(info(&core)["revision"], d["revision"]);
    let p = call(&core, "prepare_group_submit", args(&d));
    assert_eq!(p["preview"]["text"], TEXT);
    assert_eq!(p["preview"]["group_name"], "蓝调组");
    assert!(string(&p["preview"]["effect"]).contains(TEXT));
    assert_eq!(wire.writes.load(SeqCst), 0);
    assert_eq!(
        core.call("confirm", json!({"ticket":p["ticket"],"target":"其他小组"}))["error"]["code"],
        "TARGET_CHANGED"
    );
    assert_eq!(
        core.call(
            "confirm",
            json!({"account_id":"demo2","ticket":p["ticket"],"target":p["target"]})
        )["ok"],
        false
    );
    let done = confirm(&core, &p);
    assert_eq!(done["data"]["state"], "verified", "{done}");
    assert_eq!(confirm(&core, &p)["error"]["code"], "NOT_PENDING");
    assert_eq!(wire.writes.load(SeqCst), 1);
    let after = info(&core);
    for key in ["my_submission", "team_submission", "participated"] {
        assert_eq!(after[key], true);
    }
    assert_eq!(after["can_edit"], false);
    assert_eq!(core.call("prepare_group_submit", args(&after))["ok"], false);
    assert_ne!(after["revision"], d["revision"]);
    for result in [&after, &done, &call(&core, "actions", json!({}))] {
        let encoded = result.to_string();
        assert!(
            !encoded.contains("图书馆的晚霞")
                && !encoded.contains("leaderPuid")
                && !encoded.contains("taskGroupInfo")
        );
    }
}

#[test]
fn membership_class_approval_and_task_revision_gate_each_confirmation() {
    for changed in ["leader", "wrong_class", "new_prompt", "ended", "account"] {
        let (core, wire) = Core::simulated().unwrap();
        let d = info(&core);
        let p = call(&core, "prepare_group_submit", args(&d));
        match changed {
            "leader" => wire.classroom.other_user.store(true, SeqCst),
            "wrong_class" => wire.classroom.tamper.store(true, SeqCst),
            "new_prompt" => wire.change.store(true, SeqCst),
            "ended" => wire.classroom.close.store(true, SeqCst),
            "account" => wire.wrong_id.store(true, SeqCst),
            _ => unreachable!(),
        }
        assert_eq!(confirm(&core, &p)["ok"], false, "{changed}");
        if changed == "leader" {
            let updated = info(&core);
            assert_eq!(updated["can_edit"], false);
            assert_eq!(
                core.call("prepare_group_submit", args(&updated))["error"]["code"],
                "LEADER_ONLY"
            );
        }
        assert_eq!(wire.writes.load(SeqCst), 0);
    }
}

#[test]
fn submitted_text_checked_even_when_click_timed_out() {
    for (missing, mismatch, expected) in [
        (false, false, "verified"),
        (true, false, "uncertain"),
        (false, true, "uncertain"),
    ] {
        let (core, wire) = Core::simulated().unwrap();
        let d = info(&core);
        wire.timeout.store(true, SeqCst);
        wire.unconfirmed.store(missing, SeqCst);
        wire.classroom.mismatch.store(mismatch, SeqCst);
        let p = call(&core, "prepare_group_submit", args(&d));
        let done = confirm(&core, &p);
        assert_eq!(done["data"]["state"], expected, "{done}");
        assert_eq!(wire.writes.load(SeqCst), 1);
        assert_eq!(confirm(&core, &p)["ok"], false);
        if missing {
            assert_eq!(
                core.call("prepare_group_submit", args(&d))["error"]["code"],
                "CHECK_PREVIOUS"
            );
            let inspection = call(
                &core,
                "prepare_group_open",
                json!({"course":"11:21","activity_id":"68","revision":d["revision"]}),
            );
            assert_eq!(confirm(&core, &inspection)["data"]["state"], "opened");
            assert_eq!(wire.writes.load(SeqCst), 1);
            assert_eq!(
                core.call("prepare_group_fill", args(&d))["error"]["code"],
                "CHECK_PREVIOUS"
            );
        }
    }
}

#[test]
fn revalidate_after_fill_and_do_not_replace_team_drafts() {
    let (core, wire) = Core::simulated().unwrap();
    let d = info(&core);
    let b = payload(&d);
    let client = Client::connect(&core, true).unwrap();
    let url = client.group_url(&b).unwrap();
    let mut steps = vec![];
    let observed = controller::run(&client, &b, &url, |input| {
        steps.push(string(&input["op"]));
        if input["op"] == "check" {
            wire.classroom.other_user.store(true, SeqCst);
        }
        wire.demo_group_button(&input)
    })
    .unwrap();
    assert_eq!(observed["state"], "stale");
    assert_eq!(steps, ["inspect", "fill", "check"]);
    assert_eq!(wire.writes.load(SeqCst), 0);
    let row = json!({"status_code":1});
    let n = Value::Null;
    let mut member = d.clone();
    member["is_leader"] = json!(false);
    member["leader_only"] = json!(false);
    assert!(editable(&row, &member, "78", [&n, &n]).is_ok());
    member["leader_only"] = Value::Null;
    assert!(editable(&row, &member, "78", [&n, &n]).is_err());
    member["grouped"] = json!(false);
    assert!(editable(&row, &member, "", [&n, &n]).is_ok());
    member["participated"] = Value::Null;
    assert!(editable(&row, &member, "", [&n, &n]).is_err());
    for value in [
        json!({"draft":"他人的草稿"}),
        json!({"attachments":[{"id":1}]}),
        json!({"answer":"他人已经填写"}),
    ] {
        let mut group = value;
        group["id"] = json!(78);
        group["submitStatus"] = json!(0);
        let occupied = json!({"taskGroupInfo":group});
        assert!(editable(&row, &d, "78", [&n, &occupied]).is_err());
    }
    let prior = json!({"commitLogCount":1});
    assert!(editable(&row, &d, "78", [&n, &prior]).is_err());
    assert!(
        leader_only(&[
            &json!({"onlyLeaderSubmit":1}),
            &json!({"onlyLeaderSubmit":0})
        ])
        .is_none()
    );
    assert!(same_id(&json!({"id":78,"groupId":79}), &["id", "groupId"]).is_none());
    assert_eq!(marked(&[&json!(0), &json!(1)]), Some(true));
    assert_eq!(marked(&[&json!(0), &json!("未知")]), None);
}

#[test]
fn team_status_without_the_same_personal_body_is_not_proof() {
    let core = Core::demo().unwrap();
    let client = Client::connect(&core, true).unwrap();
    let course = client.course("11:21").unwrap();
    let mut s = client.group_snapshot(&course, "68").unwrap();
    let b = payload(&s.data);
    s.data["participated"] = json!(true);
    s.data["my_submission"] = json!(true);
    s.team["answer"] = json!(TEXT);
    for record in [
        json!({"status":3,"uid":101}),
        json!({"status":3,"uid":909,"answer":TEXT}),
        json!({"status":1,"uid":101,"answer":TEXT}),
        json!({"status":3,"uid":101,"answer":"其他人的答案"}),
    ] {
        s.personal = record;
        assert!(!s.matches_receipt(&client, &b));
    }
    s.personal = json!({"status":3,"uid":101,"answer":TEXT});
    assert!(s.matches_receipt(&client, &b));
    s.team["answer"] = json!("来自同组成员的另一个版本");
    assert!(!s.matches_receipt(&client, &b));
}

#[test]
fn validate_preview_and_bound_worker_input() {
    let (core, wire) = Core::simulated().unwrap();
    let d = info(&core);
    for text in ["", "  ", "<b>x</b>", "password=foo", &"作".repeat(3001)] {
        let mut input = args(&d);
        input["text"] = json!(text);
        assert_eq!(core.call("prepare_group_submit", input)["ok"], false);
    }
    let mut cross = args(&d);
    cross["account_id"] = json!("demo2");
    assert_eq!(
        core.call("prepare_group_submit", cross)["error"]["code"],
        "STALE"
    );
    let mut b = payload(&d);
    let client = Client::connect(&core, true).unwrap();
    b["deadline"] = json!(now() - 1);
    assert!(client.group_url(&b).is_err());
    assert_eq!(wire.writes.load(SeqCst), 0);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let signature = json!(fingerprint(&b).unwrap());
        assert_eq!(
            desktop::receive(b.to_string().as_bytes(), &signature).unwrap(),
            b
        );
        b["text"] = json!("替换正文");
        assert!(desktop::receive(b.to_string().as_bytes(), &signature).is_err());
        let incomplete = json!({"status":"waiting_user","group_result":{"state":"opened"}});
        assert_eq!(
            desktop::outcome(&incomplete, "any", &b["op"])["state"],
            "uncertain"
        );
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "Requires private Chromium. Synthetic about:blank documents only, no account or platform requests."]
fn group_visible_editor_in_private_browser() {
    use crate::browser::Browser;
    let (core, wire) = Core::simulated().unwrap();
    let d = info(&core);
    let mut b = payload(&d);
    let client = Client::connect(&core, true).unwrap();
    let url = client.group_url(&b).unwrap();
    let driver = format!(
        "arg=>((location)=>({})(arg))(new URL({}))",
        controller::DRIVER,
        json!(url.as_str())
    );
    let mut browser = Browser::launch(false).unwrap();
    let fixture = |browser: &mut Browser, edit: &str| {
        let html = format!(
            r#"<h1>校园一角 · 合作海报</h1>
        <form action="https://mobilelearn.chaoxing.com/"><input type="hidden" name="uid" value="101">
        <input type="hidden" name="activeId" value="68"><input type="hidden" name="classId" value="21">
        <input type="hidden" name="groupId" value="78"><h2>蓝调组</h2>
        {edit}<button type="button" onclick="window.clickCount++">提交任务</button></form>"#
        );
        browser
            .eval(
                "html=>{document.body.innerHTML=html;window.clickCount=0;return true}",
                json!(html),
            )
            .unwrap();
    };
    let area = r#"<textarea name="answer" placeholder="填写任务答案"></textarea>"#;
    let mut input = json!({"op":"inspect","uid":"101","group_id":"78","group_name":"蓝调组",
        "url":url.as_str(),"title":d["title"],"deadline":now()+90});
    for (case, reason) in [
        (
            "<textarea name='answer'>组员编辑中</textarea>".to_string(),
            "occupied",
        ),
        (format!("{area}{area}"), "manual"),
        (format!("{area}<p>请输入验证码</p>"), "blocked"),
        (
            format!("{area}<input type=hidden name=classId value=22>"),
            "wrong_page",
        ),
        (
            format!("{area}<input type=hidden name=groupId value=80>"),
            "wrong_page",
        ),
        (
            format!("{area}<input type=hidden name=puid value=909>"),
            "wrong_page",
        ),
        (
            format!("{area}<input type=hidden name=attachments value=photo>"),
            "occupied",
        ),
        (
            "<textarea name='comment' placeholder='回复讨论'></textarea>".to_owned(),
            "manual",
        ),
        (
            "<textarea name='answer' readonly></textarea>".to_owned(),
            "manual",
        ),
    ] {
        fixture(&mut browser, &case);
        let result = browser.eval(&driver, input.clone()).unwrap();
        assert_eq!(result["result"], reason, "{case}: {result}");
    }
    fixture(&mut browser, area);
    let mut wrong = input.clone();
    wrong["url"] = json!(format!("{}&other=1", url.as_str()));
    assert_eq!(
        browser.eval(&driver, wrong).unwrap()["result"],
        "wrong_page"
    );

    // A second candidate or a changed answer must preclude the click.
    for mutation in [
        "()=>{document.querySelector('textarea').value='有人修改了内容'}",
        "()=>{document.querySelector('button').disabled=true}",
        "()=>{document.querySelector('form').insertAdjacentHTML('beforeend','<button>提交</button>')}",
        "()=>{document.querySelector('form').action='https://other.invalid/'}",
    ] {
        fixture(&mut browser, area);
        input["op"] = json!("fill");
        input["text"] = json!(TEXT);
        assert_eq!(
            browser.eval(&driver, input.clone()).unwrap()["result"],
            "filled"
        );
        browser.eval(mutation, Value::Null).unwrap();
        input["op"] = json!("click");
        assert_ne!(
            browser.eval(&driver, input.clone()).unwrap()["result"],
            "clicked"
        );
        assert_eq!(
            browser.eval("()=>window.clickCount", Value::Null).unwrap(),
            0
        );
    }
    fixture(
        &mut browser,
        "<div contenteditable='true' aria-label='任务正文'></div>",
    );
    b["op"] = json!("fill");
    let filled = controller::run(&client, &b, &url, |v| browser.eval(&driver, v)).unwrap();
    assert_eq!(filled["phase"], "filled", "{filled}");
    assert_eq!(
        browser.eval("()=>window.clickCount", Value::Null).unwrap(),
        0
    );

    fixture(&mut browser, area);
    b["op"] = json!("submit");
    let submitted = controller::run(&client, &b, &url, |v| {
        let result = browser.eval(&driver, v.clone())?;
        let expected = wire.demo_group_button(&v)?;
        assert_eq!(result, expected, "{}", v["op"]);
        Ok(result)
    })
    .unwrap();
    assert_eq!(submitted["state"], "verified", "{submitted}");
    assert_eq!(
        browser.eval("()=>window.clickCount", Value::Null).unwrap(),
        1
    );
    assert_eq!(
        browser
            .eval("()=>document.querySelector('textarea').value", Value::Null)
            .unwrap(),
        TEXT
    );
    assert_eq!(wire.writes.load(SeqCst), 1);
}
