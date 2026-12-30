use super::*;
use crate::Core;
use std::sync::{Arc, Barrier, atomic::Ordering::SeqCst};
const CODE: &str = "24681357";

fn ok(app: &Core, name: &str, args: Value) -> Value {
    let result = app.call(name, args);
    assert_eq!(result["ok"], true, "{name} {result}");
    result["data"].clone()
}
fn failure(app: &Core, name: &str, args: Value) -> String {
    let result = app.call(name, args);
    assert_eq!(result["ok"], false, "{name} {result}");
    string(&result["error"]["code"])
}
fn receipt(plan: &Value) -> Value {
    json!({"ticket":plan["ticket"],"target":plan["target"]})
}
fn confirm(app: &Core, plan: &Value) -> Value {
    let out = ok(app, "confirm", receipt(plan));
    assert_eq!(out["state"], "verified", "{out}");
    out
}
fn info(app: &Core, course: &str) -> Value {
    ok(app, "course_info", json!({"course":course}))
}
fn leave_args(app: &Core, course: &str) -> Value {
    json!({"course":course,"revision":info(app,course)["revision"],"acknowledge_loss":true})
}
fn channel() -> Value {
    json!({"cataid":"100000002","cfid":-1,"cpi":30,"topsign":0,"content":{
        "id":2,"cpi":30,"roletype":3,"name":"一班","isretire":1,"state":0,
        "course":{"data":[{"id":1,"name":"测试课程","coursestate":0}]}}})
}
#[test]
fn students_only_and_unambiguous_class_relations() {
    let mut teacher = channel();
    teacher["content"]["roletype"] = json!(1);
    let d = Directory::parse(&json!({"result":1,"channelList":[teacher,channel()]})).unwrap();
    assert!(d.complete && d.rows.len() == 1);
    assert_eq!(d.rows[0].course.key, "1:2");
    let mut wrong = channel();
    wrong["cpi"] = json!(33);
    assert!(
        matches!(Directory::parse(&json!({"result":1,"channelList":[wrong]})),Err(e) if e.code=="COURSE_AMBIGUOUS")
    );
    assert!(Directory::parse(&json!({"result":1,"channelList":[channel(),channel()]})).is_err());
    let mut broken = channel();
    broken["content"]["course"]["data"][0]["id"] = json!("../1");
    let partial = Directory::parse(&json!({"result":1,"channelList":[broken]})).unwrap();
    assert!(partial.rows.is_empty() && partial.writable().is_err());
    assert!(Directory::parse(&json!({"result":0,"channelList":[]})).is_err());
    assert!(Directory::parse(&json!({"result":1})).is_err());
    assert!(
        !Directory::parse(&json!({"result":1,"channelList":[],"hasMore":true}))
            .unwrap()
            .complete
    );
    assert_eq!(ack(&json!({"success":true,"result":0})), None);
    assert_eq!(ack(&json!({"result":1})), Some(true));
}
#[test]
fn course_info_and_filtering_never_expose_membership_secrets() {
    let app = Core::demo().unwrap();
    let all = ok(&app, "course_library", json!({}));
    assert_eq!(all["complete"], true);
    assert_eq!(all["items"].as_array().unwrap().len(), 6);
    let row = info(&app, "11:21");
    assert_eq!(row["name"], "色彩与构成");
    assert_eq!(row["class_name"], "教学班 21");
    assert_eq!(row["folder"], "未分类");
    assert_eq!(row["can_leave"], true);
    assert_eq!(row["student_count"], 32);
    assert_eq!(row["school"], "示例学院");
    assert_eq!(row["in_term"], true);
    assert_eq!(
        ok(
            &app,
            "course_library",
            json!({"query":"张老师","folder_id":"7"})
        )["items"][0]["key"],
        "16:26"
    );
    assert_eq!(
        failure(&app, "course_info", json!({"course":"色彩"})),
        "INVALID_INPUT"
    );
    assert_eq!(
        failure(&app, "course_library", json!({"folder_id":"999"})),
        "FOLDER_MISSING"
    );
    for private in ["cpi", "channelList", "chatid", "cookies", "grant"] {
        assert!(!all.to_string().contains(private));
    }
}
#[test]
fn invitation_requires_matching_fields_and_never_follows_a_redirect() {
    let html = r#"<div class="course-name">手工设计</div><p class="name">陈老师</p>
        <input id="courseId" value="450"><input id="clazzId" value="233">
        <input id="inviteCode" value="Ab1234"><input id="addclzenc" value="opaque">
        <input id="addclztimeStamp" value="100"><a href="https://not-platform.invalid/">外部内容</a>"#;
    assert_eq!(invite::parse(html, "Ab1234").unwrap().key, "450:233");
    for page in [
        html.replace("Ab1234", "XZ1234"),
        html.replace("value=\"233\"", "value=\"0\""),
        html.replace("手工设计", "Ab1234"),
        format!("{html}<input name=classId value=3>"),
        format!("{html}<p>请完成验证码</p>"),
        "<script>location='https://not-platform.invalid/'</script>".to_owned(),
    ] {
        assert!(invite::parse(&page, "Ab1234").is_err());
    }
    for code in [
        "123",
        "１２３４５６",
        "ab&x=1",
        "https://example.invalid/",
        "alpha beta",
    ] {
        assert!(invite::check_code(code).is_err());
    }
}
#[test]
fn invitation_joins_once_only_after_confirmation_and_hides_the_code() {
    let (app, wire) = Core::simulated().unwrap();
    let read = ok(&app, "course_invitation", json!({"code":CODE}));
    assert_eq!(read["already_joined"], false);
    let args = json!({"code":CODE,"revision":read["revision"]});
    let plan = ok(&app, "prepare_course_join", args.clone());
    assert_eq!(plan["preview"]["key"], "17:27");
    assert_eq!(wire.writes.load(SeqCst), 0);
    let done = confirm(&app, &plan);
    assert_eq!(info(&app, "17:27")["teacher"], "郝老师");
    assert_eq!(done["scope"], "platform");
    assert_eq!(failure(&app, "confirm", receipt(&plan)), "NOT_PENDING");
    assert_eq!(
        failure(&app, "prepare_course_join", args),
        "ALREADY_ENROLLED"
    );
    assert_eq!(wire.writes.load(SeqCst), 1);
    for public in [read, plan, done, ok(&app, "actions", json!({}))] {
        for secret in [
            CODE,
            "demo-enrollment-opaque",
            "addclzenc",
            "inviteCode",
            "timeStamp",
        ] {
            assert!(!public.to_string().contains(secret));
        }
    }
}
#[test]
fn a_reassigned_invite_or_changed_permissions_stop_before_a_write() {
    let (app, wire) = Core::simulated().unwrap();
    let plan = ok(&app, "prepare_course_join", json!({"code":CODE}));
    wire.enrollment.lock().unwrap().changed_invite = true;
    assert_eq!(failure(&app, "confirm", receipt(&plan)), "STALE");
    let plan = ok(&app, "prepare_course_leave", leave_args(&app, "11:21"));
    wire.enrollment.lock().unwrap().disallow = true;
    assert_eq!(failure(&app, "confirm", receipt(&plan)), "STALE");
    assert_eq!(
        failure(&app, "prepare_course_leave", leave_args(&app, "11:21")),
        "LEAVE_UNAVAILABLE"
    );
    assert_eq!(
        failure(&app, "course_invitation", json!({"code":"00000000"})),
        "INVITATION_INVALID"
    );
    assert_eq!(wire.writes.load(SeqCst), 0);
}
#[test]
fn withdrawal_requires_acknowledgement_a_revision_and_a_student_class() {
    let (app, wire) = Core::simulated().unwrap();
    let mut args = leave_args(&app, "11:21");
    args["acknowledge_loss"] = json!(false);
    assert_eq!(
        failure(&app, "prepare_course_leave", args.clone()),
        "ACKNOWLEDGEMENT_REQUIRED"
    );
    args["acknowledge_loss"] = json!(true);
    args["revision"] = json!("unrelated");
    assert_eq!(failure(&app, "prepare_course_leave", args), "STALE");
    assert_eq!(
        failure(&app, "prepare_course_leave", leave_args(&app, "13:23")),
        "LEAVE_UNAVAILABLE"
    );
    let plan = ok(&app, "prepare_course_leave", leave_args(&app, "16:26"));
    assert!(plan["target"].as_str().unwrap().contains("成绩"));
    assert_eq!(wire.writes.load(SeqCst), 0);
    assert_eq!(
        failure(
            &app,
            "confirm",
            json!({"ticket":plan["ticket"],"target":"其他班级"})
        ),
        "TARGET_CHANGED"
    );
    confirm(&app, &plan);
    assert_eq!(
        failure(&app, "course_info", json!({"course":"16:26"})),
        "COURSE_MISSING"
    );
    assert_eq!(wire.writes.load(SeqCst), 1);
}
#[test]
fn personal_archive_changes_only_the_local_course_view_and_is_reset_on_logout() {
    let (app, wire) = Core::simulated().unwrap();
    let old = ok(&app, "term", json!({}));
    for archived in [true, false, true] {
        let plan = ok(
            &app,
            "prepare_course_archive",
            json!({"course":"11:21","archived":archived}),
        );
        assert_eq!(plan["preview"]["scope"], "local");
        assert_eq!(confirm(&app, &plan)["scope"], "local");
        assert_eq!(info(&app, "11:21")["archived"], archived);
        assert_eq!(
            ok(&app, "courses", json!({"query":"色彩"}))[0]["archived"],
            archived
        );
        assert_eq!(ok(&app, "term", json!({})), old);
        assert_eq!(
            info(&app.account_core("demo2").unwrap(), "11:21")["archived"],
            false
        );
    }
    assert_eq!(wire.writes.load(SeqCst), 0);
    assert!(app.paths.root().join(ARCHIVE).exists());
    ok(&app, "logout", json!({}));
    assert!(!app.paths.root().join(ARCHIVE).exists());
}
#[test]
fn create_rename_move_and_pin_are_remote_and_isolated_between_students() {
    let (app, wire) = Core::simulated().unwrap();
    let peer = app.account_core("demo2").unwrap();
    let plan = ok(&app, "prepare_course_folder", json!({"name":"设计课"}));
    confirm(&app, &plan);
    let folders = ok(&app, "course_library", json!({}))["folders"].clone();
    let id = &folders
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "设计课")
        .unwrap()["id"];
    let plan = ok(
        &app,
        "prepare_course_move",
        json!({"course":"12:22","folder_id":id}),
    );
    confirm(&app, &plan);
    let plan = ok(
        &app,
        "prepare_course_folder",
        json!({"name":"人文艺术","folder_id":id}),
    );
    confirm(&app, &plan);
    assert_eq!(info(&app, "12:22")["folder"], "人文艺术");
    let plan = ok(
        &app,
        "prepare_course_pin",
        json!({"course":"12:22","pinned":true}),
    );
    assert_eq!(failure(&peer, "confirm", receipt(&plan)), "UNKNOWN_TICKET");
    confirm(&app, &plan);
    assert_eq!(ok(&app, "courses", json!({}))[0]["key"], "12:22");
    assert_eq!(info(&peer, "12:22")["pinned"], false);
    assert_eq!(info(&peer, "12:22")["folder"], "未分类");
    let plan = ok(
        &app,
        "prepare_course_pin",
        json!({"course":"12:22","pinned":false}),
    );
    confirm(&app, &plan);
    let plan = ok(
        &app,
        "prepare_course_move",
        json!({"course":"12:22","folder_id":"-1"}),
    );
    confirm(&app, &plan);
    assert_eq!(info(&app, "12:22")["folder"], "未分类");
    assert_eq!(wire.writes.load(SeqCst), 6);
}
#[test]
fn unsupported_or_stale_targets_cannot_be_committed() {
    let (app, wire) = Core::simulated().unwrap();
    for name in ["", "../x", "a\nb", "password=secret", &"字".repeat(33)] {
        assert_eq!(
            failure(&app, "prepare_course_folder", json!({"name":name})),
            "INVALID_INPUT"
        );
    }
    assert_eq!(
        failure(&app, "prepare_course_folder", json!({"name":"语言课程"})),
        "DUPLICATE_NAME"
    );
    assert_eq!(
        failure(
            &app,
            "prepare_course_move",
            json!({"course":"11:21","folder_id":"-1"})
        ),
        "NO_CHANGE"
    );
    assert_eq!(
        failure(
            &app,
            "prepare_course_move",
            json!({"course":"11:21","folder_id":"404"})
        ),
        "FOLDER_MISSING"
    );
    let moving = ok(
        &app,
        "prepare_course_move",
        json!({"course":"11:21","folder_id":"7"}),
    );
    let rename = ok(
        &app,
        "prepare_course_folder",
        json!({"folder_id":"7","name":"更名"}),
    );
    confirm(&app, &rename);
    assert_eq!(failure(&app, "confirm", receipt(&moving)), "STALE");
    wire.enrollment.lock().unwrap().partial = true;
    let partial = ok(&app, "course_library", json!({}));
    assert_eq!(partial["complete"], false);
    assert_eq!(partial["items"][0]["can_leave"], false);
    assert_eq!(
        failure(&app, "prepare_course_join", json!({"code":CODE})),
        "COURSE_INCOMPLETE"
    );
    assert_eq!(wire.writes.load(SeqCst), 1);
}
#[test]
fn lost_receipt_does_not_turn_a_missing_class_into_confirmed_withdrawal() {
    let (app, wire) = Core::simulated().unwrap();
    let pin = ok(
        &app,
        "prepare_course_pin",
        json!({"course":"11:21","pinned":true}),
    );
    wire.timeout.store(true, SeqCst);
    confirm(&app, &pin);
    let leave = ok(&app, "prepare_course_leave", leave_args(&app, "11:21"));
    assert_eq!(failure(&app, "confirm", receipt(&leave)), "UNCERTAIN");
    assert_eq!(wire.writes.load(SeqCst), 2);
    assert_eq!(failure(&app, "confirm", receipt(&leave)), "NOT_PENDING");
}
#[test]
fn a_success_response_without_readback_blocks_resubmission() {
    let (app, wire) = Core::simulated().unwrap();
    let input = json!({"course":"11:21","pinned":true});
    let pin = ok(&app, "prepare_course_pin", input.clone());
    wire.unconfirmed.store(true, SeqCst);
    assert_eq!(failure(&app, "confirm", receipt(&pin)), "UNCERTAIN");
    assert_eq!(failure(&app, "prepare_course_pin", input), "CHECK_PREVIOUS");
    wire.enrollment.lock().unwrap().deny = true;
    let create = ok(&app, "prepare_course_folder", json!({"name":"临时课程"}));
    assert_eq!(failure(&app, "confirm", receipt(&create)), "REJECTED");
    assert_eq!(wire.writes.load(SeqCst), 2);
}
#[test]
fn cancellation_and_concurrent_confirmation_neither_replay_nor_switch_the_target() {
    let (app, wire) = Core::simulated().unwrap();
    let invite = json!({"code":CODE});
    let cancelled = ok(&app, "prepare_course_join", invite.clone());
    ok(&app, "cancel", json!({"ticket":cancelled["ticket"]}));
    assert_eq!(failure(&app, "confirm", receipt(&cancelled)), "NOT_PENDING");
    let plan = ok(&app, "prepare_course_join", invite);
    let barrier = Arc::new(Barrier::new(2));
    let confirm_once = || {
        let app = app.clone();
        let barrier = barrier.clone();
        let args = receipt(&plan);
        std::thread::spawn(move || {
            barrier.wait();
            app.call("confirm", args)
        })
    };
    let (a, b) = (confirm_once(), confirm_once());
    let results = [a.join().unwrap(), b.join().unwrap()];
    assert_eq!(results.iter().filter(|v| v["ok"] == true).count(), 1);
    assert_eq!(wire.writes.load(SeqCst), 1);
}

#[test]
fn missing_or_foreign_progress_stays_unknown_and_disabled_actions_do_not_authorize() {
    let dir = Directory::parse(&json!({"result":1,"channelList":[channel()]})).unwrap();
    let c = &dir.rows[0].course;
    let good = json!({"status":true,"jobArray":[{"clazzId":2,"jobFinishCount":0,"jobCount":12}]});
    assert_eq!(directory::progress(&good, c).unwrap()["finished"], 0);
    for response in [
        json!({"status":false,"jobArray":[{"clazzId":2,"jobFinishCount":0,"jobCount":12}]}),
        json!({"status":true,"jobArray":[{"clazzId":3,"jobFinishCount":0,"jobCount":12}]}),
        json!({"status":true,"jobArray":[{"clazzId":2,"jobFinishCount":13,"jobCount":12}]}),
        json!({"status":true,"jobArray":[{"clazzId":2,"cpi":777,"jobFinishCount":1,"jobCount":12}]}),
        json!({"status":true,"jobArray":[]}),
    ] {
        assert!(directory::progress(&response, c).is_none());
    }
    let html = r#"<li class="learnCourse" courseid="1" clazzid="2"><a href="/visit/stucoursemiddle?courseid=1&clazzid=2&cpi=30"><span class="course-name">测试课程</span></a><button class="quitCourseBtn">退课</button></li>"#;
    assert!(directory::withdrawal_control(html, c));
    for page in [
        html.replace("<button ", "<button disabled "),
        html.replace("quitCourseBtn", "anotherButton"),
        html.replace("cpi=30", "cpi=31"),
        html.replace("clazzid=\"2\"", "clazzid=\"9\""),
        html.replace("退课", "结课"),
        format!("{html}{html}"),
    ] {
        assert!(!directory::withdrawal_control(&page, c));
    }
}
