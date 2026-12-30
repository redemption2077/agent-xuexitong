//! Exercise the real read → preview → claim → readback path over synthetic responses only.
use super::*;
use crate::{
    Core,
    demo::Campus,
    net::{Stream, Wire},
};
use std::{
    io::{Cursor, Read},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};

struct Fixture {
    campus: Arc<Campus>,
    change: AtomicUsize,
}
impl Wire for Fixture {
    fn exchange(&self, req: reqwest::blocking::Request) -> Result<Stream> {
        let path = req.url().path().to_owned();
        let flag = self.change.load(SeqCst);
        let mut response = self.campus.exchange(req)?;
        if flag == 22 && path.starts_with("/upload-ans/ueditorupload/") {
            self.change.store(1, SeqCst);
        }
        if flag == 0
            || !matches!(
                path.as_str(),
                "/mooc2/work/dowork"
                    | "/mooc-ans/work/doHomeWorkNew"
                    | "/mooc2/work/view"
                    | "/mooc-ans/work/view"
                    | "/mooc2/work/task"
                    | "/mooc2/work/list"
            )
        {
            return Ok(response);
        }
        if flag == 21 && self.campus.writes.load(SeqCst) > 0 && path.ends_with("/list") {
            return Err(err("NETWORK", "模拟回查超时"));
        }
        let mut body = String::new();
        response.body.read_to_string(&mut body).unwrap();
        let changed = if path.ends_with("/view") {
            match flag {
                11 => "<div>尚未公布逐题记录</div>".to_owned(),
                12 => body.replace(">B</span>", ">A</span>"),
                13 => body.replace("属于冷色", "属于暖色"),
                14 => body.replace(
                    "class=\"stuAnswerContent\">B",
                    "class=\"stuAnswerContent\">",
                ),
                15 => body.replace("蓝色", "红色"),
                16 => body.replace("axxt-colors.png", "swapped.png"),
                17 => body.replace("data=\"42\"", "data=\"41\""),
                18 => body.replace(r#"<a download="配色提示.txt" href="https://d0.cldisk.com/download/work-notes">配色提示</a>"#, ""),
                _ => body,
            }
        } else if path.ends_with("/task") {
            match flag {
                31 => "<p class='mark_info'>截止时间：不限</p>".to_string(),
                32 => "<p class='mark_info'>截止时间：待公布</p>".to_string(),
                33 => "<p hidden>截止时间：不限</p><span>截止时间：2026-12-31 19:25:41</span><div class='questionLi'>截止时间：不要相信</div>".to_string(),
                _ => body,
            }
        } else if path.ends_with("/dowork") || path.ends_with("/doHomeWorkNew") {
            match flag {
                1 => body.replace("属于冷色", "属于暖色"),
                2 => body.replace("蓝色", "红色"),
                3 => {
                    let first = body.find("<div class=\"questionLi\" data=\"41\"").unwrap();
                    let second = body.find("<div class=\"questionLi\" data=\"42\"").unwrap();
                    let end = body.find("<button").unwrap();
                    format!(
                        "{}{}{}{}",
                        &body[..first],
                        &body[second..end],
                        &body[first..second],
                        &body[end..]
                    )
                }
                4 => body.replace("download/work-notes", "download/work-notes?file=another"),
                5 => body.replace("demo-opaque", "other-attempt"),
                6 => body.replace(
                    "addStudentWorkNewWeb",
                    "addStudentWorkNewWeb?version=42&extra=1",
                ),
                7 => body.replace("upload?t=demo", "upload?t=other"),
                8 => body.replace("axxt-colors.png", "another.png"),
                9 => body.replace("value=\"two\"", "value=\"different\""),
                10 => body.replace("id=\"answer41\" value=\"\"", "id=\"answer41\" value=\"A\""),
                23 => body.replace("<textarea id=\"answer42\"></textarea>",
                    "<textarea id=\"answer42\">&lt;p&gt;第一行&lt;br&gt;原有  空格&lt;/p&gt;</textarea>"),
                24 => body.replace("<textarea id=\"answer42\"></textarea>",
                    "<textarea id=\"answer42\">&lt;p&gt;&lt;strong&gt;重点&lt;/strong&gt;&lt;/p&gt;</textarea>"),
                25 => body.replace("</form>", "<input type='hidden' name='answer99' value='未显示的旧答案'></form>"),
                26 => body.replace("<form id=", "<form method='get' id="),
                27 => body.replace("id=\"answer42\"", "disabled id=\"answer42\""),
                _ => body,
            }
        } else {
            body
        };
        response.body = Box::new(Cursor::new(changed));
        Ok(response)
    }
}

fn fixture() -> (Core, Arc<Fixture>) {
    let (mut c, campus) = Core::simulated().unwrap();
    let f = Arc::new(Fixture {
        campus,
        change: 0.into(),
    });
    c.fixture = Some(f.clone());
    (c, f)
}
fn get(c: &Core, name: &str, args: Value) -> Value {
    let r = c.call(name, args);
    assert_eq!(r["ok"], true, "{name} {r}");
    r["data"].clone()
}
fn paper_args(c: &Core, quiz: bool) -> (&'static str, Value) {
    let (read, prepare, mut args) = if quiz {
        (
            "quiz",
            "prepare_quiz",
            json!({"course":"11:21","chapter_id":"101","job_id":"task2"}),
        )
    } else {
        (
            "assignment",
            "prepare_homework",
            json!({"course":"11:21","work_id":"81","open_form":true}),
        )
    };
    let form = get(c, read, args.clone());
    args.as_object_mut().unwrap().remove("open_form");
    args["revision"] = form["revision"].clone();
    args["mode"] = json!("submit");
    args["answers"] = json!({"41":"B","42":"用色观察。"});
    (prepare, args)
}
fn claim(p: &Value) -> Value {
    json!({"ticket":p["ticket"], "target":p["target"]})
}

#[test]
fn audit_ordinary_papers_require_a_version_before_any_preview() {
    for quiz in [false, true] {
        let (c, f) = fixture();
        let (prepare, mut args) = paper_args(&c, quiz);
        for mode in ["submit", "draft"] {
            args["mode"] = json!(mode);
            args.as_object_mut().unwrap().remove("revision");
            assert_eq!(
                c.call(prepare, args.clone())["error"]["code"],
                "INVALID_INPUT"
            );
            args["revision"] = json!("");
            assert_eq!(c.call(prepare, args.clone())["error"]["code"], "STALE");
        }
        assert_eq!(get(&c, "actions", json!({})), json!([]));
        assert_eq!(f.campus.writes.load(SeqCst), 0);
    }
}
#[test]
fn audit_full_form_bound_before_preview_and_confirmation() {
    for quiz in [false, true] {
        let (c, f) = fixture();
        let (prepare, args) = paper_args(&c, quiz);
        for change in (1..=10).chain([26, 27]) {
            f.change.store(change, SeqCst);
            assert_eq!(
                c.call(prepare, args.clone())["error"]["code"],
                "STALE",
                "preview {prepare} change {change}"
            );
            f.change.store(0, SeqCst);
            let p = get(&c, prepare, args.clone());
            f.change.store(change, SeqCst);
            let result = c.call("confirm", claim(&p));
            assert_eq!(
                result["error"]["code"], "STALE",
                "confirm {prepare} change {change}: {result}"
            );
            assert_eq!(c.call("confirm", claim(&p))["error"]["code"], "NOT_PENDING");
            assert_eq!(f.campus.writes.load(SeqCst), 0);
        }
    }
}
#[test]
fn audit_partially_filled_draft_never_blanks_another_slot() {
    let (c, _) = fixture();
    let args = json!({"course":"12:22","work_id":"82","open_form":true});
    for (changes, expected) in [
        (
            json!({"72":["旧答案",""],"71.1":"A","73":"未编辑的内容"}),
            json!(["旧答案", ""]),
        ),
        (
            json!({"72":["","新答案"],"71.2":"true"}),
            json!(["旧答案", "新答案"]),
        ),
    ] {
        let form = get(&c, "assignment", args.clone());
        let p = get(
            &c,
            "prepare_homework",
            json!({"course":"12:22","work_id":"82","mode":"draft","partial":true,
           "revision":form["revision"],"answers":changes}),
        );
        assert_eq!(p["preview"]["answers"]["72"], expected);
        assert_eq!(
            p["preview"]["unanswered"],
            if expected[1] == "" { 2 } else { 0 }
        );
        let result = get(&c, "confirm", claim(&p));
        assert_eq!(result["answers_matched"], true);
        let after = get(&c, "assignment", args.clone());
        assert_eq!(after["questions"][0]["my_answer"], "A");
        assert_eq!(after["questions"][2]["my_answer"], expected);
        assert_eq!(after["questions"][3]["my_answer"], "未编辑的内容");
    }
}
#[test]
fn audit_receipts_distinguish_recorded_unavailable_mismatch_and_exact() {
    for (flag, verification, matched) in [
        (11, "recorded", None),
        (12, "mismatch", Some(false)),
        (13, "mismatch", Some(false)),
        (14, "recorded", None),
        (15, "mismatch", Some(false)),
        (16, "mismatch", Some(false)),
        (17, "recorded", None),
        (18, "recorded", None),
        (21, "accepted", None),
        (0, "matched", Some(true)),
    ] {
        let (c, f) = fixture();
        let (prepare, args) = paper_args(&c, false);
        let p = get(&c, prepare, args);
        f.change.store(flag, SeqCst);
        let r = c.call("confirm", claim(&p));
        let data = &r["data"];
        assert_eq!(data["verification"], verification, "case {flag}: {r}");
        assert_eq!(data["verified"], matched == Some(true));
        assert_eq!(data["answers_matched"], json!(matched));
        assert_eq!(data["response"], "accepted");
        assert_eq!(
            data["submission_recorded"],
            json!((flag != 21).then_some(true))
        );
        let record = &get(&c, "actions", json!({"ticket":p["ticket"]}))[0]["result"];
        for key in [
            "verification",
            "verified",
            "response",
            "submission_recorded",
            "answers_matched",
        ] {
            assert_eq!(record[key], data[key], "{key}");
        }
        assert!(!record.to_string().contains("用色观察"));
        assert_eq!(c.call("confirm", claim(&p))["error"]["code"], "NOT_PENDING");
        assert_eq!(f.campus.writes.load(SeqCst), 1);
    }
}
#[test]
fn audit_timeout_without_a_record_remains_unverified() {
    let (c, f) = fixture();
    let (prepare, args) = paper_args(&c, false);
    let p = get(&c, prepare, args);
    f.campus.unconfirmed.store(true, SeqCst);
    f.campus.timeout.store(true, SeqCst);
    let r = c.call("confirm", claim(&p));
    assert_eq!(r["error"]["code"], "UNCERTAIN");
    assert_eq!(r["data"]["verification"], "unverified");
    assert_eq!(r["data"]["response"], "uncertain");
    assert_eq!(r["data"]["submission_recorded"], false);
    assert!(r["data"]["answers_matched"].is_null());
}

#[test]
fn audit_batch_history_keeps_the_evidence_without_answer_text() {
    for (flag, status, code) in [
        (11, "recorded", None),
        (12, "uncertain", Some("ANSWER_MISMATCH")),
        (21, "uncertain", Some("ACK_ONLY")),
    ] {
        let (c, f) = fixture();
        let (tool, args) = paper_args(&c, false);
        let plan = get(
            &c,
            "batch_prepare",
            json!({"items":[{"account_id":"primary","tool":tool,"args":args}]}),
        );
        f.change.store(flag, SeqCst);
        let response = c.call(
            "batch_confirm",
            json!({"batch_id":plan["batch_id"],"target":plan["target"]}),
        );
        let item = &response["data"]["items"][0];
        assert_eq!(item["status"], status, "{response}");
        assert_eq!(item["result"]["verified"], false);
        let stored = get(&c, "batch_status", json!({"batch_id":plan["batch_id"]}));
        assert_eq!(stored["items"][0]["status"], status);
        assert_eq!(stored["items"][0]["error"]["code"], json!(code));
        assert!(!stored.to_string().contains("用色观察"));
        assert_eq!(f.campus.writes.load(SeqCst), 1);
    }
}
#[test]
fn audit_version_is_rechecked_after_a_slow_attachment_upload() {
    let (c, f) = fixture();
    let (prepare, mut args) = paper_args(&c, false);
    let file = c.stage_bytes("演示.txt", b"demo").unwrap();
    args["files"] = json!({"42":file["name"]});
    let plan = get(&c, prepare, args);
    f.change.store(22, SeqCst);
    let result = c.call("confirm", claim(&plan));
    assert_eq!(result["data"]["code"], "STALE_AFTER_UPLOAD", "{result}");
    assert_eq!(result["data"]["verified"], false);
    assert_eq!(f.campus.writes.load(SeqCst), 0);
    assert_eq!(
        c.call("confirm", claim(&plan))["error"]["code"],
        "NOT_PENDING"
    );
}
#[test]
fn audit_partial_draft_preserves_original_spacing_and_rejects_lossy_roundtrips() {
    for flag in [23, 24, 25] {
        let (c, f) = fixture();
        f.change.store(flag, SeqCst);
        let (prepare, mut args) = paper_args(&c, false);
        args["mode"] = json!("draft");
        args["partial"] = json!(true);
        args["answers"] = json!({"41":"A"});
        let plan = c.call(prepare, args);
        if flag == 23 {
            assert_eq!(
                plan["data"]["preview"]["answers"]["42"], "第一行\n原有  空格",
                "{plan}"
            );
            let result = get(&c, "confirm", claim(&plan["data"]));
            assert_eq!(result["answers_matched"], true);
        } else {
            assert_eq!(
                plan["ok"], false,
                "unsafe omitted fields were discarded: {flag}"
            );
            assert_eq!(f.campus.writes.load(SeqCst), 0);
        }
    }
}
#[test]
fn audit_deadlines_report_gaps_without_hiding_homework() {
    let (c, f) = fixture();
    for (flag, status, complete) in [
        (31, "none", true),
        (32, "unknown", false),
        (33, "known", true),
    ] {
        f.change.store(flag, SeqCst);
        let d = get(&c, "deadlines", json!({"course":"12:22"}));
        let row = &d["items"][0];
        assert_eq!(row["deadline_status"], status, "case {flag}: {d}");
        assert_eq!(d["complete"], complete);
        if flag == 32 {
            assert_eq!(d["errors"][0]["reason"], "TIME_UNKNOWN");
        }
        if flag == 33 {
            assert_eq!(row["deadline"], "2026-12-31T19:25:41");
        }
    }
}
