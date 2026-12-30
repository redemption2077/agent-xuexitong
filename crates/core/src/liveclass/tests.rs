use super::*;
use crate::Core;
use std::sync::atomic::Ordering::SeqCst;

fn call(app: &Core, tool: &str, args: Value) -> Value {
    let result = app.call(tool, args);
    assert_eq!(result["ok"], true, "{tool} {result}");
    let data = result["data"].clone();
    for secret in [
        "private-demo",
        "chaoxing.com",
        "invalid.example",
        "1010000000000099",
        "80000001",
        "AXLQZ",
        "demo-micro-1",
        "demo-lesson",
        "cpi=",
    ] {
        assert!(
            !data.to_string().contains(secret),
            "{tool} included private metadata"
        );
    }
    data
}

fn replay() -> Value {
    json!({"course":"11:21","chapter_id":"102","page":1,"card_index":0})
}
fn preview(app: &Core, mut args: Value) -> Value {
    let detail = call(app, "live_class", args.clone());
    args["revision"] = detail["revision"].clone();
    let p = call(app, "prepare_live_class", args);
    assert_eq!(p["state"], "preview");
    assert_eq!(p["preview"]["session"]["title"], detail["title"]);
    json!({"ticket":p["ticket"],"target":p["target"]})
}

#[test]
fn list_combines_both_student_sources_and_isolates_accounts() {
    let (app, wire) = Core::simulated().unwrap();
    let page1 = call(&app, "live_classes", json!({"course":"11:21","limit":1}));
    assert_eq!(page1["next_offset"], 1);
    assert_eq!(page1["activities_read"], true);
    assert_eq!(page1["complete"], false);
    let find = |id: &str| {
        page1["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["locator"]["activity_id"] == id)
            .unwrap()
    };
    assert_eq!(find("8701")["route"], "room");
    assert_eq!(find("8702")["route"], "activity_list");
    assert_eq!(find("8703")["can_open"], false);
    assert_eq!(find("8704")["route"], "activity_list");
    assert_eq!(find("8705")["route"], "sync");
    let page2 = call(
        &app,
        "live_classes",
        json!({"course":"11:21","limit":1,"offset":1}),
    );
    assert_eq!(page2["activities_read"], false);
    let card = &page2["items"][0];
    assert_eq!(
        card["locator"],
        json!({"chapter_id":"102","page":1,"card_index":0})
    );
    assert_eq!(card["phase"], "replay", "{page2}");
    assert_eq!(card["percent"], 30.0);
    let detail = call(&app, "live_class", replay());
    assert_eq!(detail["revision"], card["revision"]);
    assert_eq!(detail["duration_seconds"], 2700);
    assert_eq!(detail["watched_seconds"], 810);
    assert_eq!(detail["task_state"], "pending");
    assert_eq!(detail["same_page_materials"].as_array().unwrap().len(), 2);
    assert_eq!(
        detail["same_page_materials"][0]["title"],
        "水彩练习讲义.pdf"
    );
    let mut second = replay();
    second["account_id"] = json!("demo2");
    let other = call(&app, "live_class", second.clone());
    assert_eq!(other["watched_seconds"], 0);
    assert_ne!(detail["revision"], other["revision"]);
    second["revision"] = detail["revision"].clone();
    assert_eq!(
        app.call("prepare_live_class", second)["error"]["code"],
        "STALE"
    );
    assert_eq!(wire.writes.load(SeqCst), 0);
}

#[test]
fn previews_bind_the_room_and_replay_permission_and_cannot_be_reused() {
    for target in [replay(), json!({"course":"11:21","activity_id":"8701"})] {
        let (app, wire) = Core::simulated().unwrap();
        let args = preview(&app, target.clone());
        wire.change.store(true, SeqCst);
        assert_eq!(app.call("confirm", args)["error"]["code"], "STALE");
        let detail = call(&app, "live_class", replay());
        assert_eq!(detail["phase"], "no_replay");
        assert_eq!(detail["replay_allowed"], false);
        let mut blocked = replay();
        blocked["revision"] = detail["revision"].clone();
        assert_eq!(
            app.call("prepare_live_class", blocked)["error"]["code"],
            "NOT_AVAILABLE"
        );
        wire.change.store(false, SeqCst);
        let args = preview(&app, target);
        let ack = call(&app, "confirm", args.clone());
        assert_eq!(ack["simulation"], true);
        assert_eq!(ack["verified"], false);
        assert_eq!(app.call("confirm", args)["error"]["code"], "NOT_PENDING");
        assert_eq!(wire.writes.load(SeqCst), 0);
    }
}

#[test]
fn partial_activity_failure_keeps_the_missing_scope_explicit() {
    let (app, wire) = Core::simulated().unwrap();
    wire.classroom.partial.store(true, SeqCst);
    let out = call(&app, "live_classes", json!({"course":"12:22"}));
    assert_eq!(out["activities_read"], false);
    assert_eq!(out["errors"][0]["source"], "activities");
    assert_eq!(out["complete"], false);
    assert_eq!(out["checked_chapters"], 1);
    let local = call(
        &app,
        "live_classes",
        json!({"course":"11:21","chapter_id":"102"}),
    );
    assert_eq!(local["chapter_only"], true);
    assert_eq!(local["complete"], true);
    assert_eq!(local["items"].as_array().unwrap().len(), 3);
}

#[test]
fn reject_foreign_ambiguous_missing_and_non_live_targets() {
    let app = Core::demo().unwrap();
    for bad in [
        json!({"course":"12:22","activity_id":"8701"}),
        json!({"course":"11:21","activity_id":"50"}),
        json!({"course":"11:21","activity_id":"8701","page":0}),
        json!({"course":"11:21","chapter_id":"102","page":1}),
        json!({"course":"11:21","chapter_id":"102","page":1,"card_index":1}),
        json!({"course":"11:21","chapter_id":"102","page":0,"card_index":0}),
        json!({"course":"11:21","chapter_id":"102","page":1,"card_index":0,"activity_id":"8701"}),
        json!({"course":"11:21","activity_id":"8701","url":"https://zhibo.chaoxing.com/1"}),
    ] {
        assert_eq!(app.call("live_class", bad)["ok"], false);
    }
    assert_eq!(
        app.call("live_classes", json!({"course":"11:21","limit":0}))["ok"],
        false
    );
    let list = call(&app, "activities", json!({"course":"11:21"}));
    for n in ["8701", "8702", "8703"] {
        assert_eq!(
            list.as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == n)
                .unwrap()["detail_tool"],
            "ax_live_class"
        );
    }
}

#[test]
fn only_a_canonical_query_free_room_can_be_opened_directly() {
    assert_eq!(room_number("https://zhibo.chaoxing.com/123"), Some("123"));
    for raw in [
        "https://zhibo.chaoxing.com/0",
        "http://zhibo.chaoxing.com/1",
        "https://zhibo.chaoxing.com/1?next=x",
        "https://zhibo.chaoxing.com/1#x",
        "https://zhibo.chaoxing.com/x/../1",
        "https://zhibo.chaoxing.com/%31",
        "https://zhibo.chaoxing.com:443/1",
        "https://zhibo.chaoxing.com.invalid/1",
        "https://evil@zhibo.chaoxing.com/1",
        "https://zhibo.chaoxing.com/1\n",
        "https://zhibo.chaoxing.com/１２３",
    ] {
        assert!(room_number(raw).is_none());
    }
    assert!(crate::net::safe("https://zhibo.chaoxing.com/123", false).is_err());
}

#[test]
fn mobile_opens_only_the_approved_page_without_automating_join_or_play() {
    use crate::native::{TEST_LOCK, Window, deliver, next_command};
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let _lock = TEST_LOCK.lock().unwrap();
    let app = Core::demo().unwrap();
    for location in [
        Locator::Activity {
            activity_id: "8701".into(),
        },
        Locator::Activity {
            activity_id: "8702".into(),
        },
        Locator::Chapter {
            chapter_id: "102".into(),
            page: 1,
            card_index: 0,
        },
    ] {
        let c = Client::connect(&app, true).unwrap();
        let course = c.course("11:21").unwrap();
        let target = c.live_target(&course, &location).unwrap();
        let pane = Window::new().unwrap();
        let invalid = Url::parse(&format!("{}#bad", target.entry)).unwrap();
        assert!(pane.launch_live(&c, &invalid, now() + 45).is_err());
        assert!(!c.started.get());
        let expected = target.entry.clone();
        let worker = thread::spawn(move || {
            let limit = Instant::now() + Duration::from_secs(3);
            loop {
                if let Some(command) = next_command() {
                    let v: Value = serde_json::from_str(&command).unwrap();
                    assert_eq!(v["purpose"], "live");
                    assert_eq!(v["url"], expected.as_str());
                    assert!(v["script"].is_null());
                    assert!(next_command().is_none());
                    deliver(
                        &json!({"window":v["window"],"id":v["id"],"result":{"opened":true}})
                            .to_string(),
                    );
                    break;
                }
                assert!(Instant::now() < limit);
                thread::sleep(Duration::from_millis(5));
            }
        });
        let reply = pane.launch_live(&c, &target.entry, now() + 60).unwrap();
        worker.join().unwrap();
        assert_eq!(reply["opened"], true);
        assert!(c.started.get());
        assert!(pane.evaluate(json!({"action":"play"})).is_err());
        deliver(&json!({"window":pane.id,"event":"closed"}).to_string());
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn a_desktop_window_can_be_found_again_only_for_the_same_item_and_revision() {
    let app = Core::demo().unwrap();
    let c = Client::connect(&app, true).unwrap();
    let detail = call(&app, "live_class", replay());
    let key = random_id().unwrap();
    let file = crate::windows::name(&key).unwrap();
    let mut record = json!({"mode":"liveclass","status":"waiting_user","updated":now(),
        "scope":c.scope,"current":{"course":detail["course"],"revision":detail["revision"],"locator":detail["locator"]},
        "progress":{"state":"paused","captions":[{"language":"zh","showing":true}]},
        "body":{"private":"private-demo"}});
    c.app.paths.put(&file, &record).unwrap();
    assert_eq!(call(&app, "live_class", replay())["active_window_id"], key);
    let status = call(&app, "window_status", json!({"window_id":key}));
    assert_eq!(status["progress"]["state"], "paused");
    assert!(status["body"].is_null() && status["scope"].is_null());
    let other = call(
        &app,
        "live_class",
        json!({"course":"11:21","activity_id":"8702"}),
    );
    assert!(other["active_window_id"].is_null());
    record["current"]["revision"] = json!("changed");
    c.app.paths.put(&file, &record).unwrap();
    assert!(call(&app, "live_class", replay())["active_window_id"].is_null());
}

#[test]
fn legacy_numbers_are_resolved_read_only_and_never_become_player_links() {
    use crate::net::{Stream, Wire};
    use std::{
        io::Cursor,
        sync::{Arc, atomic::AtomicUsize},
    };
    struct OldRoom(AtomicUsize);
    impl Wire for OldRoom {
        fn exchange(&self, req: reqwest::blocking::Request) -> Result<Stream> {
            assert_eq!(req.method(), "GET");
            let data = match self.0.fetch_add(1, SeqCst) {
                0 => {
                    assert_eq!(req.url().path(), "/ananas/live/getnewliveid");
                    assert_eq!(req.url().query(), Some("oliveid=42"));
                    json!({"newLiveId":"2000000000000001"})
                }
                1 => {
                    assert_eq!(req.url().path(), "/ananas/live/liveinfo");
                    let args = req
                        .url()
                        .query_pairs()
                        .into_owned()
                        .collect::<std::collections::BTreeMap<_, _>>();
                    assert_eq!(args["liveid"], "2000000000000001");
                    assert_eq!(args["userid"], "101");
                    json!({"status":true,"temp":{"data":{"liveId":"2000000000000001","liveStatus":1}}})
                }
                _ => panic!("unexpected extra request"),
            };
            Ok(Stream {
                status: 200,
                headers: Default::default(),
                body: Box::new(Cursor::new(data.to_string().into_bytes())),
            })
        }
    }
    let mut app = Core::demo().unwrap();
    let original = app.fixture.clone();
    let course = Client::connect(&app, true)
        .unwrap()
        .course("11:21")
        .unwrap();
    let wire = Arc::new(OldRoom(AtomicUsize::new(0)));
    app.fixture = Some(wire.clone());
    let c = Client::connect(&app, false).unwrap();
    let card = json!({"kind":"live","name":"课堂直播","job_id":"live-42","page":1,"card_index":0});
    let target = c.chapter_live(&course, "102", &[], &card, true).unwrap();
    assert_eq!(wire.0.load(SeqCst), 2);
    assert_eq!(target.view["phase"], "live");
    assert_eq!(target.entry.host_str(), Some("mooc1.chaoxing.com"));
    assert_eq!(target.entry.path(), "/mooc-ans/knowledge/cards");
    assert!(!target.entry.as_str().contains("2000000000000001"));
    drop(original);
}

#[test]
fn redirects_with_json_bodies_do_not_grant_access_or_show_progress() {
    use crate::{
        demo::Campus,
        net::{Stream, Wire},
    };
    use std::sync::Arc;
    struct Moved(Arc<Campus>);
    impl Wire for Moved {
        fn exchange(&self, request: reqwest::blocking::Request) -> Result<Stream> {
            let redirect = matches!(
                request.url().path(),
                "/ananas/live/liveinfo" | "/mooc2-ans/coursemanagev3/stu-base-info"
            );
            let mut reply = self.0.exchange(request)?;
            if redirect {
                reply.status = 302;
            }
            Ok(reply)
        }
    }
    let (mut app, campus) = Core::simulated().unwrap();
    app.fixture = Some(Arc::new(Moved(campus)));
    let detail = call(&app, "live_class", replay());
    assert_eq!(detail["phase"], "unknown");
    assert_eq!(detail["metadata_error"], "NO_LIVE_INFO");
    assert!(detail["percent"].is_null());
    assert_eq!(
        app.call("course_forum", json!({"course":"11:21"}))["error"]["code"],
        "FORUM_UNAVAILABLE"
    );
}

#[test]
fn chapter_slides_and_voice_lessons_stay_inside_the_selected_page() {
    let (app, campus) = Core::simulated().unwrap();
    let c = Client::connect(&app, true).unwrap();
    let course = c.course("11:21").unwrap();
    for (index, phase, label) in [(2, "micro", "速课"), (3, "slides", "PPT 课件")] {
        let mut args = replay();
        args["card_index"] = json!(index);
        let detail = call(&app, "live_class", args.clone());
        assert_eq!(detail["phase"], phase);
        assert_eq!(detail["type"], label);
        assert_eq!(detail["route"], "chapter");
        assert!(detail["percent"].is_null() && detail["replay_allowed"].is_null());
        let location: Locator = serde_json::from_value(detail["locator"].clone()).unwrap();
        let target = c.live_target(&course, &location).unwrap();
        assert_eq!(target.entry, cards_page(&course, "102", 1).unwrap());
        assert!(
            !detail["same_page_materials"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["card_index"] == index)
        );
        let plan = preview(&app, args);
        assert_eq!(call(&app, "confirm", plan)["verified"], false);
    }
    assert_eq!(campus.writes.load(SeqCst), 0);
}

#[test]
fn student_share_previews_are_one_use_and_do_not_echo_the_location() {
    let (app, campus) = Core::simulated().unwrap();
    for (input, tag) in [
        ("AXLQZ", "sync"),
        ("x.chaoxing.com/AXLQZ", "sync"),
        ("https://x.chaoxing.com/AXLQZ", "sync"),
        (
            "https://x.chaoxing.com/course/begin?connectCode=AXLQZ",
            "sync",
        ),
        (
            "https://appswh.chaoxing.com/vclass/page/view/demo-lesson",
            "micro",
        ),
        (
            "https://appswh.chaoxing.com/screen/vclass/view/demo-lesson",
            "micro",
        ),
        ("https://zhibo.chaoxing.com/80000001", "room"),
    ] {
        let p = call(&app, "prepare_shared_lesson", json!({"entry":input}));
        assert_eq!(p["preview"]["session"]["route"], tag);
        let args = json!({"ticket":p["ticket"],"target":p["target"]});
        let result = call(&app, "confirm", args.clone());
        assert_eq!(result["simulation"], true);
        assert_eq!(result["verified"], false);
        assert_eq!(app.call("confirm", args)["error"]["code"], "NOT_PENDING");
    }
    call(&app, "actions", json!({}));
    assert_eq!(campus.writes.load(SeqCst), 0);
}

#[test]
fn only_exact_receiving_paths_and_explicit_message_cards_are_allowed() {
    let app = Core::demo().unwrap();
    for entry in [
        "AB",
        "213456",
        "ABCD/",
        "ＡＢＣＤ",
        "http://x.chaoxing.com/ABCD",
        "https://x.chaoxing.com/ABCD?more=1",
        "https://x.chaoxing.com/course/begin?connectCode=ABCD&connectCode=ZYXX",
        "https://x.chaoxing.com/course/begin?connectCode=ABCD#more",
        "https://x.chaoxing.com/../ABCD",
        "https://x.chaoxing.com.evil.invalid/ABCD",
        "https://evil@x.chaoxing.com/ABCD",
        "https://x.chaoxing.com:443/ABCD",
        "https://x.chaoxing.com/%41BCD",
        "https://appswh.chaoxing.com/screen/vclass/view/demo?token=abc",
        "https://appswh.chaoxing.com/vclass/page/view/demo/../other",
        "https://appswh.chaoxing.com/vclass/page/view/demo#section",
        "https://appswh.chaoxing.com/vclass/page/update/demo",
        "https://pan-yz.chaoxing.com/external/m/file/12",
    ] {
        assert!(shared_url(entry).is_none());
        assert_eq!(
            app.call("prepare_shared_lesson", json!({"entry":entry}))["error"]["code"],
            "INVALID_LESSON"
        );
    }
    assert_eq!(
        app.call(
            "prepare_shared_lesson",
            json!({"entry":"AXLQZ","chat_id":"701"})
        )["error"]["code"],
        "INVALID_INPUT"
    );
    assert_eq!(
        app.call(
            "prepare_shared_lesson",
            json!({"entry":"AXLQZ","url":"https://x.chaoxing.com/AXLQZ"})
        )["error"]["code"],
        "INVALID_INPUT"
    );
}

#[test]
fn a_shared_lesson_card_requires_the_original_account_conversation_and_message() {
    let (app, campus) = Core::simulated().unwrap();
    let page = call(
        &app,
        "messages",
        json!({"chat_id":"701","query":"水彩方法速课"}),
    );
    let message = &page["items"][0];
    let card = &message["cards"][1];
    assert_eq!(card["lesson_type"], "速课");
    assert!(card["_lesson_entry"].is_null());
    let args = json!({"chat_id":"701","message_id":message["id"],"ref":card["lesson_ref"]});
    for (field, value) in [
        ("chat_id", "702"),
        ("message_id", "1001"),
        ("account_id", "demo2"),
        ("ref", "invalid"),
    ] {
        let mut bad = args.clone();
        bad[field] = json!(value);
        assert_eq!(app.call("prepare_shared_lesson", bad)["ok"], false);
    }
    let p = call(&app, "prepare_shared_lesson", args);
    assert_eq!(p["preview"]["session"]["source"], "message");
    assert_eq!(p["preview"]["session"]["title"], "水彩方法速课");
    let proof = json!({"ticket":p["ticket"],"target":p["target"]});
    assert_eq!(call(&app, "confirm", proof)["simulation"], true);
    assert_eq!(campus.writes.load(SeqCst), 0);
}
