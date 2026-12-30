use super::*;
use crate::native::{TEST_LOCK, Window, deliver, managed_window, next_command, preflight};
use std::{
    sync::atomic::Ordering::SeqCst,
    thread,
    time::{Duration, Instant},
};
fn ok(app: &Core, op: &str, input: Value) -> Value {
    let mut result = app.call(op, input);
    assert_eq!(result["ok"], true, "{op}: {result}");
    result["data"].take()
}
fn confirmation(preview: &Value) -> Value {
    json!({"ticket":preview["ticket"],"target":preview["target"]})
}
#[test]
fn numbered_pages_keep_materials_and_stop_before_an_interaction() {
    let app = Core::demo().unwrap();
    let base = json!({"course":"11:21","chapter_id":"102"});
    let data = ok(&app, "tasks", base.clone());
    assert_eq!(data["pages"], 2);
    assert_eq!(data["items"][0]["kind"], "audio");
    assert_eq!(data["items"][1]["kind"], "book");
    assert_eq!(data["items"][3]["kind"], "live");
    assert_eq!(data["items"][4]["card_index"], 1);
    assert_eq!(data["items"][4]["page"], 1);
    assert!(!data.to_string().contains("_resource"));
    let preview = ok(&app, "prepare_study", base.clone());
    assert_eq!(preview["preview"]["sequence"].as_array().unwrap().len(), 3);
    ok(&app, "cancel", json!({"ticket":preview["ticket"]}));
    for bad in [
        json!({"page":1}),
        json!({"card_index":1}),
        json!({"page":1,"card_index":0}),
        json!({"page":0,"card_index":0,"job_id":"book"}),
        json!({"url":"https://example.invalid/"}),
    ] {
        let mut input = base.clone();
        input
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        assert_eq!(app.call("prepare_study", input)["ok"], false);
    }
    let preview = ok(
        &app,
        "prepare_study",
        json!({"course":"11:21","chapter_id":"102","page":1,"card_index":1}),
    );
    assert_eq!(preview["preview"]["sequence"][0]["initial"], "optional");
    let id = ok(&app, "confirm", confirmation(&preview))["window_id"].clone();
    let args = json!({"window_id":id});
    assert_eq!(
        ok(&app, "study_check", args.clone())["items"][0]["state"],
        "optional"
    );
    assert_eq!(ok(&app, "stop_window", args)["status"], "stopped");
}
#[test]
fn one_time_authorization_scoped_records_and_independent_readback() {
    let (app, wire) = Core::simulated().unwrap();
    let base = json!({"course":"11:21","chapter_id":"101","job_id":"task1"});
    let changed = ok(&app, "prepare_study", base.clone());
    wire.change.store(true, SeqCst);
    assert_eq!(
        app.call("confirm", confirmation(&changed))["data"]["state"],
        "stale"
    );
    wire.change.store(false, SeqCst);
    let p = ok(&app, "prepare_study", base);
    let receipt = ok(&app, "confirm", confirmation(&p));
    assert_eq!(receipt["state"], "opened");
    assert_eq!(app.call("confirm", confirmation(&p))["ok"], false);
    let key = &receipt["window_id"];
    let args = json!({"window_id":key});
    let second = json!({"account_id":"demo2","window_id":key});
    let list = ok(&app, "window_list", json!({}));
    assert_eq!(list["items"][0]["window_id"], *key);
    assert_eq!(
        ok(&app, "window_list", json!({"account_id":"demo2"}))["total"],
        0
    );
    for name in ["window_status", "study_check", "stop_window"] {
        assert_eq!(app.call(name, second.clone())["error"]["code"], "NO_WINDOW");
    }
    let status = ok(&app, "window_status", args.clone());
    for field in ["scope", "body", "url", "cookies", "script"] {
        assert!(status.get(field).is_none());
    }
    assert_eq!(ok(&app, "study_check", args.clone())["verified"], json!([]));
    ok(&app, "stop_window", args.clone());
    wire.study_passed.store(true, SeqCst);
    assert_eq!(
        ok(&app, "study_check", args.clone())["verified"],
        json!(["task1"])
    );
    wire.change.store(true, SeqCst);
    let changed = ok(&app, "study_check", args);
    assert_eq!(changed["items"][0]["state"], "changed");
    assert_eq!(changed["verified"], json!([]));
    assert_eq!(wire.writes.load(SeqCst), 0);
    let p = ok(
        &app,
        "prepare_window",
        json!({"course":"11:21","activity_id":"68"}),
    );
    let opened = ok(&app, "confirm", confirmation(&p));
    let args = json!({"window_id":opened["window_id"]});
    assert_eq!(
        app.call("study_check", args.clone())["error"]["code"],
        "NOT_STUDY"
    );
    ok(&app, "stop_window", args);
}
fn fetch() -> Value {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(raw) = next_command() {
            return serde_json::from_str(&raw).unwrap();
        }
        assert!(Instant::now() < until, "mobile command did not arrive");
        thread::sleep(Duration::from_millis(10));
    }
}
fn reply(job: &Value, result: Value) {
    deliver(&json!({"window":job["window"],"id":job["id"],"result":result}).to_string());
}
fn mobile_input(c: &Client<'_>, course: &Course) -> Value {
    let sequence = selected(&c.jobs(course, "101", true).unwrap(), "task1", None).unwrap();
    json!({"course":course.key,"course_name":course.name,"_enrollment":digest(&course.cpi),"job":"task1","chapter":"101","sequence":sequence,"deadline":now()+60})
}
#[test]
fn mobile_worker_accepts_evidence_only_from_the_same_scoped_task() {
    let _guard = TEST_LOCK.lock().unwrap();
    let (app, wire) = Core::simulated().unwrap();
    let client = Client::connect(&app, false).unwrap();
    let course = client.course("11:21").unwrap();
    let input = mobile_input(&client, &course);
    let worker = thread::spawn(move || {
        let job = fetch();
        assert_eq!(job["purpose"], "study");
        assert_eq!(job["kind"], "launch");
        assert!(!job["url"].as_str().unwrap().contains("example.invalid"));
        assert!(job.get("script").is_none());
        reply(&job, json!({"opened":true}));
        let inspect = fetch();
        assert_eq!(inspect["window"], job["window"]);
        assert!(inspect["script"].as_str().unwrap().contains(player::DRIVER));
        wire.study_passed.store(true, SeqCst);
        reply(
            &inspect,
            json!({"found":true,"ended":true,"seconds":380,"duration":380,"secret":"untrusted"}),
        );
    });
    let receipt = mobile::open(&client, "study", &input).unwrap();
    let id = string(&receipt["window_id"]);
    worker.join().unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let status = client.window(&id).unwrap();
        if status["status"] == "finished" {
            assert_eq!(status["verified"], json!(["task1"]));
            assert!(!status.to_string().contains("untrusted"));
            break;
        }
        assert!(Instant::now() < until, "{}", status["status"]);
        thread::sleep(Duration::from_millis(10));
    }
    let other = app.account_core("demo2").unwrap();
    assert!(
        managed_window(&Client::connect(&other, false).unwrap(), &id)
            .unwrap()
            .is_none()
    );
    let window = managed_window(&client, &id).unwrap().unwrap();
    assert!(window.navigate("https://example.invalid").is_err());
    assert!(window.evaluate(json!({"script":"fake"})).is_err());
    assert!(next_command().is_none());
    let worker = thread::spawn(|| {
        let request = fetch();
        assert_eq!(request["kind"], "close");
        deliver(&json!({"event":"closed","window":request["window"]}).to_string());
    });
    window.close().unwrap();
    worker.join().unwrap();
    preflight().unwrap();
    app.clear_mobile_windows(true).unwrap();
    assert!(mobile::save(&app, &name(&id).unwrap(), &json!({})).is_err());
    assert!(app.windows().unwrap().is_empty());
}
#[test]
fn mobile_course_origin_cannot_run_any_action() {
    let _guard = TEST_LOCK.lock().unwrap();
    let app = Core::demo().unwrap();
    let client = Client::connect(&app, false).unwrap();
    let course = client.course("11:21").unwrap();
    let window = Window::new().unwrap();
    let target = mobile::Target::new(
        &course,
        "window",
        &json!({"deadline":now()+60}),
        Some(course_url(&course).unwrap()),
    )
    .unwrap();
    let handler = thread::spawn(|| {
        let command = fetch();
        assert_eq!(command["purpose"], "course");
        reply(&command, json!({"opened":true}));
    });
    assert_eq!(
        window.launch_study(&client, target).unwrap()["opened"],
        true
    );
    handler.join().unwrap();
    assert!(window.evaluate(json!({"op":"inspect"})).is_err());
    assert!(
        window
            .navigate(cards_page(&course, "101", 0).unwrap().as_str())
            .is_err()
    );
    deliver(&json!({"event":"closed","window":window.id}).to_string());
    preflight().unwrap();
}

#[test]
#[ignore = "Private Chromium and in-memory documents only. No site request or actual playback."]
fn visible_player_reads_foreground_controls_without_manufacturing_progress() {
    let mut browser = crate::browser::Browser::launch(false).unwrap();
    let core = Core::demo().unwrap();
    let client = Client::connect(&core, false).unwrap();
    let course = client.course("11:21").unwrap();
    let url = cards_page(&course, "101", 0).unwrap();
    let row = client.jobs(&course, "101", true).unwrap().remove(0);
    let mut input = player::input(&url, &row, true);
    let driver = format!(
        "arg=>(location=>({})(arg))(new URL({}))",
        player::DRIVER,
        json!(url.as_str())
    );
    let fixture = r#"() => {
      document.body.innerHTML='<iframe jobid="task1"></iframe>';
      const child=document.querySelector('iframe').contentDocument;
      child.body.innerHTML='<video controls></video>';
      const video=child.querySelector('video');
      window.starts=0;
      video.play=()=>{window.starts++;return Promise.resolve()};
      return true
    }"#;
    browser.eval(fixture, Value::Null).unwrap();
    let status = browser.eval(&driver, input.clone()).unwrap();
    assert_eq!(status["found"], true);
    assert_eq!(status["reason"], "tap_play");
    assert!(status.get("verified").is_none());
    input["start"] = json!(false);
    browser.eval(&driver, input.clone()).unwrap();
    assert_eq!(browser.eval("()=>window.starts", Value::Null).unwrap(), 1);
    input["start"] = json!(true);
    input["personal"] = json!(true);
    assert_eq!(
        browser.eval(&driver, input.clone()).unwrap()["reason"],
        "verification"
    );
    browser.eval("()=>document.querySelector('iframe').contentDocument.body.insertAdjacentHTML('beforeend','<div class=ans-videoquiz>题目</div>')",Value::Null).unwrap();
    assert_eq!(
        browser.eval(&driver, input.clone()).unwrap()["reason"],
        "interaction"
    );
    assert_eq!(browser.eval("()=>window.starts", Value::Null).unwrap(), 1);
    browser.eval(fixture, Value::Null).unwrap();
    for kind in ["document", "book"] {
        input["kind"] = json!(kind);
        assert_eq!(browser.eval(&driver, input.clone()).unwrap()["found"], true);
    }
    browser.eval("()=>{document.querySelector('iframe').contentDocument.body.innerHTML='<audio controls></audio>';return true}",Value::Null).unwrap();
    input["kind"] = json!("audio");
    input["start"] = json!(false);
    assert_eq!(browser.eval(&driver, input.clone()).unwrap()["found"], true);
    input["address"] = json!("https://example.invalid/");
    assert_eq!(
        browser.eval(&driver, input).unwrap()["reason"],
        "page_changed"
    );
    assert_eq!(
        browser
            .eval("()=>[window.starts,location.href]", Value::Null)
            .unwrap(),
        json!([0, "about:blank"])
    );
}

#[test]
fn course_window_binds_the_two_official_practice_pages_without_exposing_the_relation() {
    let app = Core::demo().unwrap();
    let client = Client::connect(&app, false).unwrap();
    let c = client.course("11:21").unwrap();
    for (aid, suffix) in [
        ("771", "/ai-evaluate/v2/answer"),
        ("772", "/situationalDialogue"),
    ] {
        let (_, address, practice) = client.course_destination(&c, aid).unwrap();
        assert!(practice && address.path().ends_with(suffix));
        let preview = ok(
            &app,
            "prepare_window",
            json!({"course":c.key,"activity_id":aid}),
        );
        assert_eq!(preview["preview"]["practice"], true);
        assert!(!preview.to_string().contains("publishRelationUuid"));
        let receipt = ok(&app, "confirm", confirmation(&preview));
        let args = json!({"window_id":receipt["window_id"]});
        let shown = ok(&app, "window_status", args.clone()).to_string();
        assert!(!shown.contains("publishRelationUuid") && !shown.contains("00000000-1111"));
        ok(&app, "stop_window", args);
    }
}
#[test]
fn a_reading_receipt_does_not_skip_the_actual_reader() {
    let app = Core::demo().unwrap();
    let request = json!({"course":"11:21","chapter_id":"102","job_id":"book"});
    let preview = ok(&app, "prepare_study", request.clone());
    let run = ok(&app, "confirm", confirmation(&preview));
    let args = json!({"window_id":run["window_id"]});
    let status = ok(&app, "window_status", args.clone());
    assert_eq!(status["verified"], json!(["book"]));
    assert_eq!(status["status"], "awaiting_reader");
    let mut next = args.clone();
    next["job_id"] = json!("notes");
    assert_eq!(app.call("study_next", next.clone())["ok"], false);
    next["job_id"] = json!("book");
    assert_eq!(ok(&app, "study_next", next.clone())["status"], "finished");
    assert_eq!(app.call("study_next", next)["ok"], false);
    assert_eq!(ok(&app, "window_status", args)["status"], "finished");
    let review = ok(&app, "prepare_study", request);
    assert_eq!(review["preview"]["sequence"][0]["initial"], "passed");
    let reopened = ok(&app, "confirm", confirmation(&review));
    let args = json!({"window_id":reopened["window_id"]});
    assert_eq!(ok(&app, "study_check", args.clone())["verified"], json!([]));
    ok(&app, "stop_window", args);
}

#[test]
fn profile_window_stops_at_verified_identity_and_has_no_page_adapter() {
    let _guard = TEST_LOCK.lock().unwrap();
    let app = Core::demo().unwrap();
    let client = Client::connect(&app, false).unwrap();
    let shell = thread::spawn(|| {
        let launch = fetch();
        assert_eq!(launch["purpose"], "profile");
        assert_eq!(
            launch["url"],
            "https://passport2.chaoxing.com/mooc/accountManage"
        );
        assert!(launch.get("script").is_none());
        reply(&launch, json!({"opened":true}));
        let close = fetch();
        assert_eq!(close["window"], launch["window"]);
        assert_eq!(close["kind"], "close");
        deliver(&json!({"window":close["window"],"event":"closed"}).to_string());
    });
    let receipt = mobile::profile(&client, now() + 60).unwrap();
    let id = string(&receipt["window_id"]);
    let window = managed_window(&client, &id).unwrap().unwrap();
    assert!(window.evaluate(json!({"script":"read"})).is_err());
    assert!(
        window
            .navigate("https://passport2.chaoxing.com/login")
            .is_err()
    );
    assert_eq!(client.window_list().unwrap()["total"], 0);
    window.close().unwrap();
    shell.join().unwrap();
    preflight().unwrap();
}

#[test]
fn reading_worker_waits_for_the_bound_job_and_consumes_one_local_signal() {
    let app = Core::demo().unwrap();
    let client = Client::connect(&app, false).unwrap();
    let course = client.course("11:21").unwrap();
    let sequence = selected(&client.jobs(&course, "102", true).unwrap(), "book", None).unwrap();
    let payload = json!({"course":course.key,"course_name":course.name,"_enrollment":digest(&course.cpi),
        "job":"book","chapter":"102","sequence":sequence,"deadline":now()+60});
    let key = random_id().unwrap();
    let path = name(&key).unwrap();
    let mut state = records::initial(&client, "study", &payload);
    // Exercise the worker signal path. The HTTP client stays on its synthetic
    // campus throughout; no application or actual reader is started.
    state["demo"] = json!(false);
    app.paths.put(&path, &state).unwrap();
    let worker_app = app.clone();
    let worker_path = path.clone();
    let worker = thread::spawn(move || {
        let c = Client::connect(&worker_app, false).unwrap();
        player::run(
            &c,
            &worker_path,
            &payload,
            &mut state,
            |operation| match operation {
                player::Request::Visit(_) => {
                    worker_app.paths.write("demo-reader-open", b"book")?;
                    Ok(Value::Null)
                }
                player::Request::Inspect(v) => {
                    assert_eq!(v["job"], "book");
                    Ok(json!({"found":true,"page":5,"secret":"discard"}))
                }
                player::Request::Alive => unreachable!(),
            },
        )
    });
    let limit = Instant::now() + Duration::from_secs(5);
    while client.window(&key).unwrap()["status"] != "awaiting_reader" {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(10));
    }
    let reading = client.window_status(&key, false).unwrap();
    assert!(!reading.to_string().contains("discard"));
    assert_eq!(reading["progress"]["page"], 5);
    assert!(client.study_next(&key, "notes").is_err());
    assert_eq!(
        client.study_next(&key, "book").unwrap()["status"],
        "continue_requested"
    );
    assert!(client.study_next(&key, "book").is_err());
    worker.join().unwrap().unwrap();
    assert_eq!(client.window(&key).unwrap()["status"], "finished");
    assert!(!app.paths.root().join(format!("{path}.next")).exists());
}

#[test]
fn native_navigation_never_switches_class_or_runs_a_script_on_another_page() {
    let _guard = TEST_LOCK.lock().unwrap();
    let app = Core::demo().unwrap();
    let c = Client::connect(&app, false).unwrap();
    let course = c.course("11:21").unwrap();
    let one =
        json!({"job_id":"one","page":0,"kind":"document","name":"第一页","initial":"pending"});
    let two = json!({"job_id":"two","page":1,"kind":"video","name":"第二页","initial":"pending"});
    let data = json!({"sequence":[one,two],"chapter":"102","deadline":now()+60});
    let first = cards_page(&course, "102", 0).unwrap();
    let second = cards_page(&course, "102", 1).unwrap();
    let target = mobile::Target::new(&course, "study", &data, None).unwrap();
    let window = Window::new().unwrap();
    let shell = thread::spawn(|| {
        for kind in ["launch", "navigate", "evaluate", "close"] {
            let cmd = fetch();
            assert_eq!(cmd["kind"], kind);
            assert_eq!(cmd["purpose"], "study");
            match kind {
                "launch" | "navigate" => {
                    assert!(cmd.get("script").is_none());
                    if kind == "navigate" {
                        assert!(cmd.get("cookies").is_none());
                        assert!(string(&cmd["url"]).contains("&num=1&"));
                    }
                    reply(&cmd, json!({"opened":true}));
                }
                "evaluate" => reply(&cmd, json!({"found":true,"paused":true})),
                _ => deliver(&json!({"event":"closed","window":cmd["window"]}).to_string()),
            }
        }
    });
    window.launch_study(&c, target).unwrap();
    assert!(
        window
            .navigate(&second.as_str().replace("clazzid=21", "clazzid=22"))
            .is_err()
    );
    assert!(
        window
            .navigate(cards_page(&course, "102", 2).unwrap().as_str())
            .is_err()
    );
    assert!(window.evaluate(player::input(&second, &two, true)).is_err());
    window.navigate(second.as_str()).unwrap();
    assert!(window.evaluate(player::input(&first, &one, true)).is_err());
    assert_eq!(
        window.evaluate(player::input(&second, &two, true)).unwrap()["found"],
        true
    );
    window.close().unwrap();
    shell.join().unwrap();
    preflight().unwrap();
}
