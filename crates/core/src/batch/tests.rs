//! End-to-end through the real registry, synthetic wires and private journals.
use super::*;
use std::sync::{Arc, Barrier, atomic::Ordering::SeqCst};

fn call(c: &Core, tool: &str, args: Value) -> Value {
    let r = c.call(tool, args);
    assert_eq!(r["ok"], true, "{tool}: {r}");
    r["data"].clone()
}

fn item(account: &str, tool: &str, args: Value) -> Value {
    json!({"account_id":account, "tool":tool, "args":args})
}

fn activity(id: &str) -> Value {
    json!({"course":"11:21","activity_id":id})
}

fn sign(id: &str) -> Value {
    item("primary", "prepare_checkin", activity(id))
}

fn plan(c: &Core, items: Value) -> Value {
    let p = call(c, "batch_prepare", json!({"items":items}));
    assert_eq!(p["status"], "pending");
    assert!(p["target"].is_string());
    p
}

fn confirm(p: &Value) -> Value {
    json!({"batch_id":p["batch_id"],"target":p["target"]})
}

fn lookup(p: &Value) -> Value {
    json!({"batch_id":p["batch_id"]})
}

fn load(c: &Core) -> Vec<Batch> {
    c.paths.get(LOG).unwrap().unwrap()
}

fn work(c: &Core) -> Value {
    item(
        "primary",
        "prepare_homework",
        json!({"course":"11:21","work_id":"81","mode":"submit","revision":call(c,"assignment",json!({"course":"11:21","work_id":"81","open_form":true}))["revision"],
        "answers":{"41":"B","42":"仅在预览展示的正文。"}}),
    )
}

#[test]
fn never_implicit_or_recursive_and_validate_the_entire_request_first() {
    let (c, w) = Core::simulated().unwrap();
    for args in [
        json!({}),
        json!({"items":[]}),
        json!({"items":[{"tool":"profile","args":{}}]}),
        json!({"items":[{"tool":"profile","account_id":"primary"}]}),
        json!({"items":[item("", "profile", json!({}))]}),
        json!({"items":[item("*", "profile", json!({}))]}),
        json!({"items":[item("primary", "profile", json!({"account_id":"demo2"}))]}),
        json!({"items":[item("primary", "profile", json!(null))]}),
        json!({"items":[item("primary", "notices", json!({"limit":0}))]}),
        json!({"items":vec![item("primary","profile",json!({}));21]}),
        json!({"items":[item("primary", "profile", json!({}))],"account_id":"demo2"}),
    ] {
        assert_eq!(c.call("batch_read", args)["error"]["code"], "INVALID_INPUT");
    }
    for tool in [
        "confirm",
        "cancel",
        "batch_read",
        "batch_prepare",
        "batch_confirm",
        "batch_status",
        "account_switch",
        "login_qr",
        "logout",
        "set_term",
        "prepare_exam_start",
        "assignment",
        "quiz",
        "download",
        "not_a_tool",
    ] {
        for root in ["batch_read", "batch_prepare"] {
            let r = c.call(root, json!({"items":[item("primary",tool,json!({}))]}));
            assert_eq!(r["error"]["code"], "BATCH_TOOL", "{root} {tool} {r}");
        }
    }
    for other in [
        item("primary", "prepare_checkin", json!({"unexpected":true})),
        item("primary", "profile", json!({})),
        item("primary", "confirm", json!({})),
    ] {
        let error = c.call("batch_prepare", json!({"items":[sign("50"),other]}));
        assert_eq!(error["error"]["details"]["index"], 1);
    }
    assert!(
        call(&c, "actions", json!({}))
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn explicit_reads_preserve_selection_and_incomplete_pages() {
    let c = Core::demo().unwrap();
    call(&c, "account_switch", json!({"account_id":"demo2"}));
    let r = call(
        &c,
        "batch_read",
        json!({"items":[
            item("primary","profile",json!({})),
            item("demo2","profile",json!({})),
            item("primary","classroom",json!({"limit":1})),
            item("a_000000000000000000000000","courses",json!({}))
        ]}),
    );
    assert_eq!(r["status"], "partial");
    assert_eq!(r["complete"], false);
    assert_eq!(r["items"][0]["result"]["name"], "林澈");
    assert_eq!(r["items"][1]["result"]["name"], "沈遥");
    assert_eq!(r["items"][2]["status"], "partial");
    assert_eq!(r["items"][2]["result"]["next_offset"], 1);
    assert_eq!(r["items"][3]["error"]["code"], "ACCOUNT_NOT_FOUND");
    let r = call(
        &c,
        "batch_read",
        json!({"items":[item("primary","classroom",json!({"limit":1}))]}),
    );
    assert_eq!(r["complete"], false);
    assert_eq!(call(&c, "accounts", json!({}))["active_id"], "demo2");
    assert!(!c.paths.root().join(LOG).exists());
}

#[test]
fn filtered_message_pages_and_forum_continuations_remain_partial() {
    let (c, wire) = Core::simulated().unwrap();
    let result = call(
        &c,
        "batch_read",
        json!({"items":[
            item("primary","course_forum",json!({"course":"11:21","limit":1})),
            item("primary","messages",json!({"chat_id":"701","limit":1,"query":"未命中"})),
            item("primary","message_search",json!({"chat_ids":["701"],"limit":1,"query":"未命中"})),
            item("demo2","messages",json!({"chat_id":"701","limit":50})),
            item("demo2","message_search",json!({"chat_ids":["701"],"limit":50,"query":"未命中"})),
            item("demo2","exams",json!({})),
        ]}),
    );
    assert_eq!(result["status"], "partial");
    assert_eq!(result["complete"], false);
    let items = result["items"].as_array().unwrap();
    assert_eq!(items[0]["result"]["next_offset"], 1);
    assert_eq!(items[1]["result"]["page_full"], true);
    assert_eq!(items[1]["result"]["items"], json!([]));
    assert_eq!(items[2]["result"]["full_pages"], 1);
    assert_eq!(items[2]["result"]["items"], json!([]));
    assert!(items[3]["result"]["next_before"].is_number());
    assert_eq!(items[3]["result"]["page_full"], false);
    assert_eq!(items[4]["result"]["full_pages"], 0);
    assert!(items[..3].iter().all(|r| r["status"] == "partial"));
    assert!(items[3..].iter().all(|r| r["status"] == "ok"));
    assert_eq!(wire.writes.load(SeqCst), 0);
}

#[test]
fn malformed_exam_row_and_missed_course_are_visible_to_aggregators() {
    use crate::{
        demo::Campus,
        net::{Stream, Wire},
    };
    struct IncompleteExam(Arc<Campus>);
    impl Wire for IncompleteExam {
        fn exchange(&self, req: reqwest::blocking::Request) -> Result<Stream> {
            let exam = req.url().as_str() == crate::exam::LIST;
            let mut reply = self.0.exchange(req)?;
            if exam {
                use std::io::{Cursor, Read};
                let mut html = String::new();
                reply.body.read_to_string(&mut html)?;
                html.push_str("<table><tr class='dataTr'><td>未能解析的考试行</td></tr></table>");
                reply.body = Box::new(Cursor::new(html));
            }
            Ok(reply)
        }
    }
    let (mut c, wire) = Core::simulated().unwrap();
    c.fixture = Some(Arc::new(IncompleteExam(wire.clone())));
    wire.classroom.partial.store(true, SeqCst);
    let result = call(
        &c,
        "batch_read",
        json!({"items":[item("primary","exams",json!({})),item("primary","classroom",json!({}))]}),
    );
    let items = &result["items"];
    assert_eq!(items[0]["status"], "partial");
    assert_eq!(items[0]["result"]["unparsed"], 1);
    assert!(!items[0]["result"]["items"].as_array().unwrap().is_empty());
    assert_eq!(items[1]["status"], "partial");
    assert_eq!(items[1]["result"]["errors"][0]["course"], "12:22");
    assert_eq!(result["complete"], false);
    let search = call(&c, "search", json!({"sources":["exams"],"query":"色彩"}));
    assert_eq!(search["complete"], false);
    assert_eq!(search["more"][0]["unparsed"], 1);
    assert_eq!(wire.writes.load(SeqCst), 0);
}

#[test]
fn two_accounts_same_activity_use_independent_wires_and_survive_a_switch() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(
        &c,
        json!([sign("50"), item("demo2", "prepare_checkin", activity("50"))]),
    );
    for (i, name) in ["林澈", "沈遥"].iter().enumerate() {
        let row = &p["items"][i];
        assert_eq!(row["index"], i);
        assert_eq!(row["preview"]["account"], *name);
        assert_eq!(row["preview"]["action"], "checkin");
        assert!(row["preview"]["target"].as_str().unwrap().contains("11:21"));
        assert!(row["preview"]["ticket"].is_null());
    }
    call(&c, "account_switch", json!({"account_id":"demo2"}));
    assert_eq!(w.writes.load(SeqCst), 0);
    let done = call(&c, "batch_confirm", confirm(&p));
    assert_eq!(done["status"], "completed");
    for (i, id) in ["primary", "demo2"].iter().enumerate() {
        assert_eq!(done["items"][i]["account_id"], *id);
        assert_eq!(done["items"][i]["status"], "verified");
        let mut check = activity("50");
        check["account_id"] = json!(id);
        assert_eq!(call(&c, "checkin_info", check)["participated"], true);
    }
    assert_eq!(w.writes.load(SeqCst), 1);
    assert_eq!(
        c.call("batch_confirm", confirm(&p))["error"]["code"],
        "NOT_PENDING"
    );
    assert_eq!(call(&c, "accounts", json!({}))["active_id"], "demo2");
}

#[test]
fn mixed_actions_keep_original_previews_and_receipts() {
    let (c, w) = Core::simulated().unwrap();
    let quiz = call(&c, "class_quiz", activity("62"));
    let thread = call(&c, "discussion", activity("66"));
    let p = plan(
        &c,
        json!([
            sign("50"),
            sign("56"),
            item(
                "primary",
                "prepare_poll",
                json!({"course":"11:21","activity_id":"60","answers":{"12":"B"}})
            ),
            item(
                "primary",
                "prepare_class_quiz",
                json!({"course":"11:21","activity_id":"62","revision":quiz["revision"],
            "answers":{"31":"B","32":["B","A"],"33":"F","34":["明度","纯度"],"35":"加大背景和标题的明度差。"}})
            ),
            item(
                "primary",
                "prepare_rating",
                json!({"course":"11:21","activity_id":"64","scores":[50,36],"comment":"构图清晰。"})
            ),
            item("primary", "prepare_buzz", activity("65")),
            item(
                "primary",
                "prepare_discussion",
                json!({"course":"11:21","activity_id":"66","revision":thread["revision"],"message":"夕阳映照着远处的天空。"})
            ),
            item(
                "primary",
                "prepare_quiz",
                json!({"course":"11:21","chapter_id":"101","job_id":"task2","revision":call(&c,"quiz",json!({"course":"11:21","chapter_id":"101","job_id":"task2"}))["revision"],"answers":{"41":"B","42":"画面左侧为暖色。"}})
            ),
            work(&c)
        ]),
    );
    assert_eq!(p["items"][4]["preview"]["preview"]["total"], 86);
    assert_eq!(
        p["items"][6]["preview"]["preview"]["message"],
        "夕阳映照着远处的天空。"
    );
    assert!(p["expires_at"].as_i64().unwrap() <= now() + 20);
    assert_eq!(w.writes.load(SeqCst), 0);
    let done = call(&c, "batch_confirm", confirm(&p));
    assert_eq!(done["status"], "completed");
    assert_eq!(w.writes.load(SeqCst), 9);
    for row in done["items"].as_array().unwrap() {
        assert_eq!(row["status"], "verified");
        assert_eq!(row["result"]["verified"], true);
    }
}

#[test]
fn no_preview_body_or_credential_in_batch_log_and_no_child_confirm() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(
        &c,
        json!([
            work(&c),
            item(
                "primary",
                "prepare_checkin",
                json!({
        "course":"11:21","activity_id":"53","qr_link":"SIGNIN:aid=53&enc=testvalue"})
            )
        ]),
    );
    let state = call(&c, "batch_status", lookup(&p));
    assert!(state["target"].is_null());
    let log = std::fs::read_to_string(c.paths.root().join(LOG)).unwrap();
    for secret in [
        "仅在预览展示的正文",
        "testvalue",
        "林澈",
        "色彩与构成",
        "demo-opaque",
        "cookies",
        "generation",
        "answers",
        "qr_link",
        "target",
    ] {
        assert!(!log.contains(secret));
        assert!(!state.to_string().contains(secret));
    }
    assert!(!p.to_string().contains("testvalue"));
    let a = call(&c, "actions", json!({}));
    let bypass = c.call(
        "confirm",
        json!({"ticket":a[0]["ticket"],"target":a[0]["label"]}),
    );
    assert_eq!(bypass["error"]["code"], "UNKNOWN_TICKET");
    let mut altered = confirm(&p);
    altered["target"] = json!("更改了目标");
    assert_eq!(
        c.call("batch_confirm", altered)["error"]["code"],
        "TARGET_CHANGED"
    );
    let cancelled = call(&c, "batch_cancel", lookup(&p));
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(
        c.call("batch_confirm", confirm(&p))["error"]["code"],
        "NOT_PENDING"
    );
    assert_eq!(w.writes.load(SeqCst), 0);
    let log = std::fs::read_to_string(c.paths.root().join(LOG)).unwrap();
    assert!(!log.contains("ticket") && !log.contains("seal"));
    assert!(
        call(&c, "actions", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["state"] == "cancelled")
    );
}

#[test]
fn duplicate_targets_and_failed_previews_invalidate_every_child() {
    let (c, w) = Core::simulated().unwrap();
    for (other, expected) in [
        (
            item(
                "primary",
                "prepare_checkin",
                json!({"course":"色彩","activity_id":"50"}),
            ),
            Some("DUPLICATE"),
        ),
        (sign("58"), None),
    ] {
        let r = c.call("batch_prepare", json!({"items":[sign("50"),other]}));
        assert_eq!(r["error"]["code"], "BATCH_FAILED", "{r}");
        let data = &r["data"];
        assert!(data["target"].is_null());
        assert_eq!(data["items"][0]["status"], "cancelled");
        assert_eq!(data["items"][1]["status"], "failed");
        if let Some(code) = expected {
            assert_eq!(data["items"][1]["error"]["code"], code);
        }
        let a = call(&c, "actions", json!({}));
        assert!(
            a.as_array()
                .unwrap()
                .iter()
                .all(|row| row["state"] != "pending")
        );
    }
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn reject_modified_batches_or_child_content_before_any_send() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(&c, json!([sign("50"), work(&c)]));
    let mut log = load(&c);
    log[0].items.swap(0, 1);
    c.paths.put(LOG, &log).unwrap();
    assert_eq!(
        c.call("batch_confirm", confirm(&p))["error"]["code"],
        "TARGET_CHANGED"
    );
    log[0].items.swap(0, 1);
    c.paths.put(LOG, &log).unwrap();

    // Simulate a changed staged action body. Even a later item's mutation
    // must stop dispatch of the first one.
    let db = rusqlite::Connection::open(c.paths.root().join("rust-actions.sqlite3")).unwrap();
    db.execute("UPDATE actions SET body='{}' WHERE kind='submit'", [])
        .unwrap();
    let r = c.call("batch_confirm", confirm(&p));
    assert_eq!(r["error"]["code"], "BATCH_FAILED", "{r}");
    assert_eq!(r["data"]["items"][0]["status"], "skipped");
    assert_eq!(r["data"]["items"][1]["error"]["code"], "TARGET_CHANGED");
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn relogin_or_alias_change_invalidates_a_preview() {
    for rename in [false, true] {
        let (c, w) = Core::simulated().unwrap();
        let p = plan(
            &c,
            json!([sign("50"), item("demo2", "prepare_checkin", activity("56"))]),
        );
        if rename {
            call(
                &c,
                "account_rename",
                json!({"account_id":"demo2","name":"演示中的新名字"}),
            );
        } else {
            let second = c.account_core("demo2").unwrap();
            let mut session = second.session().unwrap();
            session.generation = random_id().unwrap();
            second.paths.put(crate::auth::SESSION, &session).unwrap();
        }
        let r = c.call("batch_confirm", confirm(&p));
        assert_eq!(r["error"]["code"], "BATCH_FAILED", "{r}");
        assert_eq!(r["data"]["items"][0]["status"], "skipped");
        assert_eq!(r["data"]["items"][1]["status"], "failed");
        assert_eq!(w.writes.load(SeqCst), 0);
        assert_eq!(
            c.call("batch_confirm", confirm(&p))["error"]["code"],
            "NOT_PENDING"
        );
    }
}

#[test]
fn stale_child_does_not_cancel_the_replacing_standalone_action() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(&c, json!([sign("50"), sign("56")]));
    let new = call(&c, "prepare_checkin", activity("56"));
    assert_eq!(
        c.call("batch_confirm", confirm(&p))["error"]["code"],
        "BATCH_FAILED"
    );
    assert_eq!(w.writes.load(SeqCst), 0);
    let r = call(
        &c,
        "confirm",
        json!({"ticket":new["ticket"],"target":new["target"]}),
    );
    for data in [&new, &r] {
        assert_eq!(data["account_id"], "primary");
        assert_eq!(data["account_name"], "林澈");
        assert_eq!(data["account"], "林澈");
    }
    assert_eq!(r["state"], "verified");
}

#[test]
fn known_rejection_preserves_successful_receipts_without_retry() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(
        &c,
        json!([
            item(
                "primary",
                "prepare_checkin",
                json!({"course":"11:21","activity_id":"51","code":"0000"})
            ),
            sign("56")
        ]),
    );
    let result = c.call("batch_confirm", confirm(&p));
    assert_eq!(result["error"]["code"], "BATCH_PARTIAL", "{result}");
    assert_eq!(result["data"]["items"][0]["status"], "rejected");
    assert_eq!(result["data"]["items"][1]["status"], "verified");
    let state = call(&c, "batch_status", lookup(&p));
    assert_eq!(state["status"], "partial");
    assert_eq!(state["items"][0]["status"], "rejected");
    assert_eq!(state["items"][1]["status"], "verified");
    assert_eq!(
        c.call("batch_confirm", confirm(&p))["error"]["code"],
        "NOT_PENDING"
    );
    assert_eq!(w.writes.load(SeqCst), 2);
}

#[test]
fn timeout_stops_unsent_items_and_blocks_replay() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(&c, json!([work(&c), sign("56")]));
    w.unconfirmed.store(true, SeqCst);
    w.timeout.store(true, SeqCst);
    let result = c.call("batch_confirm", confirm(&p));
    assert_eq!(result["error"]["code"], "BATCH_UNCERTAIN", "{result}");
    assert_eq!(result["data"]["items"][0]["status"], "uncertain");
    assert_eq!(result["data"]["items"][1]["status"], "skipped");
    assert_eq!(
        c.call("batch_confirm", confirm(&p))["error"]["code"],
        "NOT_PENDING"
    );
    let retry = c.call("batch_prepare", json!({"items":[work(&c)]}));
    assert_eq!(retry["data"]["items"][0]["error"]["code"], "CHECK_PREVIOUS");
    assert_eq!(w.writes.load(SeqCst), 1);
}

#[test]
fn oldest_expiry_and_clock_rollback_disable_execution() {
    for rollback in [false, true] {
        let (c, w) = Core::simulated().unwrap();
        let p = plan(&c, json!([sign("50"), sign("56")]));
        let mut log = load(&c);
        if rollback {
            log[0].issued_at = now() + 600;
        } else {
            log[0].expires_at = now() - 1;
        }
        c.paths.put(LOG, &log).unwrap();
        let before = std::fs::read(c.paths.root().join(LOG)).unwrap();
        let r = call(&c, "batch_status", lookup(&p));
        assert_eq!(r["status"], "expired");
        assert_eq!(std::fs::read(c.paths.root().join(LOG)).unwrap(), before);
        assert_eq!(
            c.call("batch_confirm", confirm(&p))["error"]["code"],
            "NOT_PENDING"
        );
        assert_eq!(w.writes.load(SeqCst), 0);
    }
}

#[test]
fn interrupted_claim_is_never_resumed() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(&c, json!([sign("50"), sign("56")]));
    let mut log = load(&c);
    log[0].status = Running;
    log[0].items[0].status = Running;
    c.paths.put(LOG, &log).unwrap();
    {
        let _lock = c.paths.lock(LOCK).unwrap();
        assert_eq!(call(&c, "batch_status", lookup(&p))["status"], "running");
        assert_eq!(c.call("batch_cancel", lookup(&p))["error"]["code"], "BUSY");
    }
    let r = call(&c, "batch_status", lookup(&p));
    assert_eq!(r["status"], "uncertain");
    assert_eq!(r["items"][0]["status"], "uncertain");
    assert_eq!(r["items"][1]["status"], "skipped");
    assert_eq!(
        c.call("batch_confirm", confirm(&p))["error"]["code"],
        "NOT_PENDING"
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn concurrent_confirmers_can_claim_only_once() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(&c, json!([sign("50"), sign("56")]));
    let barrier = Arc::new(Barrier::new(6));
    let threads = (0..6)
        .map(|_| {
            let c = c.clone();
            let b = barrier.clone();
            let args = confirm(&p);
            std::thread::spawn(move || {
                b.wait();
                c.call("batch_confirm", args)
            })
        })
        .collect::<Vec<_>>();
    let replies = threads
        .into_iter()
        .map(|t| t.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(replies.iter().filter(|r| r["ok"] == true).count(), 1);
    assert!(
        replies
            .iter()
            .filter(|r| r["ok"] == false)
            .all(|r| matches!(r["error"]["code"].as_str(), Some("BUSY" | "NOT_PENDING")))
    );
    assert_eq!(w.writes.load(SeqCst), 2);
}

#[test]
fn location_request_uses_the_original_login_scope_only_once() {
    let (c, w) = Core::simulated().unwrap();
    let request = call(&c, "request_location", activity("55"));
    let id = request["request_id"].as_str().unwrap();
    let point = json!({"system":"wgs84","longitude":116.40123,"latitude":39.91673,"address":"演示点位",
        "source":"device","measured_at":now(),"accuracy_m":28.0});
    c.fulfill_location(None, id, point.to_string().as_bytes())
        .unwrap();
    let p = plan(
        &c,
        json!([item(
            "primary",
            "prepare_checkin",
            json!({
                "course":"11:21","activity_id":"55","location_request":id
            })
        )]),
    );
    assert!(!p.to_string().contains("116.40123"));
    assert_eq!(
        call(&c, "batch_confirm", confirm(&p))["items"][0]["status"],
        "verified"
    );
    assert_eq!(
        call(&c, "transfer_status", json!({"request_id":id}))["state"],
        "used"
    );
    assert_eq!(w.writes.load(SeqCst), 1);
}

#[test]
fn group_preview_preserves_revision_and_deduplicates_shared_submission() {
    let (c, w) = Core::simulated().unwrap();
    let group = |id: &str| {
        let mut args = activity("68");
        args["account_id"] = json!(id);
        let r = call(&c, "group_task", args);
        item(
            id,
            "prepare_group_submit",
            json!({"course":"11:21","activity_id":"68",
            "revision":r["revision"],"text":"我们以蓝色为主色，保留暖色对比。"}),
        )
    };
    let first = group("primary");
    let second = group("demo2");
    let duplicate = c.call("batch_prepare", json!({"items":[first,second]}));
    assert_eq!(
        duplicate["data"]["items"][1]["error"]["code"], "DUPLICATE",
        "{duplicate}"
    );
    let p = plan(&c, json!([first]));
    let r = call(&c, "batch_confirm", confirm(&p));
    assert_eq!(r["items"][0]["status"], "verified");
    assert_eq!(w.writes.load(SeqCst), 1);
}

#[test]
fn deadline_checked_again_immediately_before_writing() {
    let (c, w) = Core::simulated().unwrap();
    let p = plan(&c, json!([sign("50")]));
    let profile = c.account_core("primary").unwrap();
    let log = load(&c);
    let entry = &log[0].items[0];
    let mut client = entry
        .client(&profile, p["batch_id"].as_str().unwrap(), 0, true)
        .unwrap();
    let label = entry.check(&client).unwrap();
    client.action_validity = Some(now() - 2..now() - 1);
    let receipt = client.confirm(&entry.ticket, &label).unwrap();
    assert_eq!(receipt["state"], "stale");
    assert_eq!(receipt["code"], "EXPIRED");
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn separate_process_cannot_claim_a_locked_batch() {
    const ENV: &str = "AXXT_OFFLINE_BATCH_LOCK_TEST";
    if let Some(path) = std::env::var_os(ENV) {
        let lock = File::open(path).unwrap();
        assert!(matches!(
            lock.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        return;
    }
    let c = Core::demo().unwrap();
    let _guard = c.paths.lock(LOCK).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "batch::tests::separate_process_cannot_claim_a_locked_batch",
        ])
        .env(ENV, c.paths.root().join(LOCK))
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
}

#[test]
fn all_read_failures_report_an_error_and_retain_each_receipt() {
    let c = Core::demo().unwrap();
    let r = c.call(
        "batch_read",
        json!({"items":[item("primary","class_quiz",activity("60")),
        item("demo2","poll",activity("62"))]}),
    );
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["error"]["code"], "BATCH_FAILED");
    assert_eq!(r["data"]["status"], "failed");
    assert_eq!(r["data"]["complete"], false);
    assert_eq!(r["data"]["items"][0]["status"], "failed");
    assert_eq!(r["data"]["items"][1]["account_id"], "demo2");
}

#[test]
fn published_schema_matches_runtime_allowlists() {
    for (name, allowed, access) in [
        ("batch_read", READS, Access::Read),
        ("batch_prepare", WRITES, Access::Preview),
    ] {
        let spec = crate::tools().iter().find(|t| t.name == name).unwrap();
        let array = &spec.schema["properties"]["items"];
        assert_eq!(array["minItems"], 1);
        assert_eq!(array["maxItems"], MAX_ITEMS);
        assert_eq!(array["items"]["properties"]["tool"]["enum"], json!(allowed));
        assert!(spec.schema["properties"].get("account_id").is_none());
        for child in allowed {
            let sub = crate::tools().iter().find(|t| t.name == *child).unwrap();
            assert_eq!(sub.access, access);
            assert!(crate::account_scoped(child));
        }
    }
}

#[test]
fn final_log_failure_preserves_receipts_and_disables_remaining_sends() {
    struct BrokenLog(Arc<crate::demo::Campus>, std::path::PathBuf);
    impl crate::net::Wire for BrokenLog {
        fn exchange(&self, req: reqwest::blocking::Request) -> Result<crate::net::Stream> {
            let applied = req.url().path() == "/pptSign/stuSignajax";
            let result = self.0.exchange(req)?;
            if applied {
                std::fs::rename(self.1.join(LOG), self.1.join("durable-claim"))?;
                std::fs::create_dir(self.1.join(LOG))?;
            }
            Ok(result)
        }
    }
    let (mut c, w) = Core::simulated().unwrap();
    let root = c.paths.root().to_owned();
    c.fixture = Some(Arc::new(BrokenLog(w.clone(), root.clone())));
    let p = plan(&c, json!([sign("50"), sign("56")]));
    let r = c.call("batch_confirm", confirm(&p));
    assert_eq!(r["error"]["code"], "BATCH_UNCERTAIN", "{r}");
    assert_eq!(r["data"]["items"][0]["status"], "verified");
    assert_eq!(r["data"]["items"][1]["status"], "failed");
    assert_eq!(r["data"]["record_error"]["code"], "IO_ERROR");
    std::fs::remove_dir(root.join(LOG)).unwrap();
    std::fs::rename(root.join("durable-claim"), root.join(LOG)).unwrap();
    assert_eq!(
        c.call("batch_confirm", confirm(&p))["error"]["code"],
        "NOT_PENDING"
    );
    assert_eq!(w.writes.load(SeqCst), 1);
}
