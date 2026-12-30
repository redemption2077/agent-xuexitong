//! A group window performs one pre-approved action and remains open for manual review.
//! Its driver, target, account and allowed steps cannot be chosen from the UI or MCP.
use super::*;
use crate::native::Window;
pub(crate) use crate::native::preflight;

pub(crate) struct Target {
    url: String,
    pub(crate) deadline: i64,
    steps: Vec<String>,
    next: usize,
}
impl Target {
    fn new(c: &Client<'_>, data: &Value, url: &Url) -> Result<Self> {
        let (course, class) = data["course"]
            .as_str()
            .and_then(|v| v.split_once(':'))
            .ok_or_else(bad)?;
        let aid = data["activity"].as_str().ok_or_else(bad)?;
        let text = data["text"].as_str().ok_or_else(bad)?;
        let steps: &[&str] = match data["op"].as_str() {
            Some("open") if text.is_empty() => &["open"],
            Some("join") if text.is_empty() => &["join_inspect", "join"],
            Some("create") if text.is_empty() => {
                &["create_inspect", "create_begin", "create_fill", "create"]
            }
            Some("draft" | "fill" | "submit") if data["answer_page"] == true => {
                plain_input(text, 3000)?;
                match (data["op"].as_str(), data["file"].is_null()) {
                    (Some("draft"), true) => &["inspect", "fill", "check", "draft"],
                    (Some("fill"), true) => &["inspect", "fill", "check"],
                    (Some("fill"), false) => &["inspect", "fill", "check", "attach", "file_check"],
                    (Some("submit"), true) => &["inspect", "fill", "check", "click"],
                    (Some("submit"), false) => {
                        &["inspect", "fill", "check", "attach", "file_check", "click"]
                    }
                    _ => return Err(bad()),
                }
            }
            _ => return Err(bad()),
        };
        let expected = task_url(data, course, class, aid, &c.who.fid)?;
        let deadline = int(&data["deadline"]).ok_or_else(bad)?;
        require(
            expected == *url && deadline > now(),
            "STALE",
            "任务地址、操作或有效期不符，请重新核对。",
        )?;
        // The bridge remembers fingerprints, not file bytes or the answer.
        let mut allowed = Vec::new();
        for step in steps {
            if *step == "attach" {
                for piece in attachment::parts(data) {
                    allowed.push(fingerprint(&controller::part(c, data, url, piece))?);
                }
            }
            allowed.push(fingerprint(&controller::input(c, data, url, step))?);
        }
        Ok(Self {
            url: expected.into(),
            deadline,
            steps: allowed,
            next: 0,
        })
    }
    pub(crate) fn url(&self) -> &str {
        &self.url
    }
    pub(crate) fn script(&mut self, input: &Value) -> Result<String> {
        let key = fingerprint(input)?;
        let advance = self.steps.get(self.next) == Some(&key);
        // Only the initial non-writing inspection can repeat while the page loads.
        let waiting = self.next == 1 && self.steps.first() == Some(&key);
        require(
            (advance || waiting) && self.deadline > now(),
            "STALE",
            "任务窗口、账号、正文或有效期不符，请核对官方记录。",
        )?;
        // Consume permission before dispatch. A lost reply must never cause a second click.
        if advance {
            self.next += 1;
        }
        // Native URL checks and this document-local check both bind the exact URL.
        // Serialize the whole input as data. Never treat text or a title as code.
        let driver = controller::DRIVER;
        let url = json!(&self.url);
        Ok(format!(
            "(location.href==={url}?({driver})({input}):({{result:'wrong_page'}}))"
        ))
    }
}

pub(super) fn open(c: &Client<'_>, data: &Value, url: &Url) -> Result {
    let target = Target::new(c, data, url)?;
    let window = Window::new()?;
    let launch = window.launch_group(c, target);
    let mut result = match launch {
        Ok(reply) if reply["opened"] == true => controller::run(c, data, url, |input| {
            c.verify_generation()?;
            window.evaluate(input)
        })
        .unwrap_or_else(|e| {
            json!({"state":"uncertain","verified":false,"code":e.code,
                "message":"任务操作中断，请在官方页面核对暂存和提交记录，勿重复操作。"})
        }),
        Ok(reply) if reply["failed_before_open"] == true => {
            return Ok(json!({"state":"rejected","verified":false,
                "message":"未能核对官方窗口或本人账号，未打开任务。"}));
        }
        Err(e) if !c.started.get() => return Err(e),
        _ => json!({"state":"uncertain","verified":false,
            "message":"无法核实官方任务是否打开，请在原窗口检查，不要重复操作。"}),
    };
    result["window_id"] = json!(&window.id);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Core,
        native::{TEST_LOCK, deliver, exam_tab, next_command},
        net::Wire,
    };
    use std::{
        sync::atomic::Ordering::SeqCst,
        thread,
        time::{Duration, Instant},
    };

    fn request() -> Value {
        let until = Instant::now() + Duration::from_secs(4);
        loop {
            if let Some(text) = next_command() {
                let job: Value = serde_json::from_str(&text).unwrap();
                assert!(next_command().is_none());
                assert_eq!(job["purpose"], "group");
                return job;
            }
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(5));
        }
    }
    fn answer(job: &Value, result: Value) {
        // Ignore replies for an old document or a different in-flight job.
        deliver(&json!({"window":"other","id":job["id"],"result":{}}).to_string());
        deliver(&json!({"window":job["window"],"id":"other","result":{}}).to_string());
        deliver(&json!({"window":job["window"],"id":job["id"],"result":result}).to_string());
    }
    fn close(id: &Value) {
        deliver(&json!({"event":"closed","window":id}).to_string());
    }
    fn payload(c: &Client<'_>, action: &str) -> (Value, Url) {
        let course = c.course("11:21").unwrap();
        let mut data = c.group_task(&course, "68").unwrap();
        data["group_id"] = json!("78");
        data["op"] = json!(action);
        data["text"] = json!(if action == "open" {
            ""
        } else {
            "蓝色与橙色。\n原样显示 \");window.fake=true;//"
        });
        data["deadline"] = json!(now() + 90);
        let url = c.group_url(&data).unwrap();
        (data, url)
    }

    #[test]
    fn only_the_confirmed_group_page_and_action_are_valid() {
        let core = Core::demo().unwrap();
        let client = Client::connect(&core, false).unwrap();
        let (mut data, url) = payload(&client, "fill");
        for wrong in [
            url.as_str().replace("mobilelearn.", "mooc1."),
            url.as_str().replace("https:", "http:"),
            url.as_str().replace("classId=21", "classId=22"),
            url.as_str().replace("activeId=68", "activeId=69"),
            url.as_str().replace("fid=102", "fid=103"),
            format!("{url}&activeId=68"),
            format!("{url}#extra"),
        ] {
            assert!(Target::new(&client, &data, &Url::parse(&wrong).unwrap()).is_err());
        }
        let mut target = Target::new(&client, &data, &url).unwrap();
        let inspect = controller::input(&client, &data, &url, "inspect");
        let input = controller::input(&client, &data, &url, "fill");
        assert!(target.script(&input).is_err());
        assert!(target.script(&inspect).is_ok());
        assert!(target.script(&inspect).is_ok());
        for (key, value) in [
            ("op", "click"),
            ("op", "eval"),
            ("uid", "202"),
            ("group_id", "79"),
            ("group_name", "其他组"),
            ("title", "其他任务"),
            ("script", "eval"),
            ("text", "替换"),
            ("url", "about:blank"),
        ] {
            let mut changed = input.clone();
            changed[key] = json!(value);
            assert!(target.script(&changed).is_err());
        }
        assert!(target.script(&input).is_ok());
        assert!(target.script(&input).is_err());
        assert!(target.script(&inspect).is_err());
        data["op"] = json!("submit");
        let mut submit = Target::new(&client, &data, &url).unwrap();
        let click = controller::input(&client, &data, &url, "click");
        assert!(submit.script(&click).is_err());
        for step in ["inspect", "fill", "check"] {
            assert!(
                submit
                    .script(&controller::input(&client, &data, &url, step))
                    .is_ok()
            );
        }
        assert!(submit.script(&click).is_ok());
        assert!(submit.script(&click).is_err());
        data["deadline"] = json!(now());
        assert!(Target::new(&client, &data, &url).is_err());
        assert!(!client.started.get());
    }

    #[test]
    fn group_transport_uses_fixed_steps_and_observes_the_receipt() {
        let _serial = TEST_LOCK.lock().unwrap();
        let (core, campus) = Core::simulated().unwrap();
        let cases: [(&str, &str, &[&str]); 3] = [
            ("open", "opened", &["open"]),
            ("fill", "filled", &["inspect", "fill", "check"]),
            (
                "submit",
                "submitted",
                &["inspect", "fill", "check", "click"],
            ),
        ];
        for (action, phase, steps) in cases {
            preflight().unwrap();
            let client = Client::connect(&core, false).unwrap();
            let (data, url) = payload(&client, action);
            let expected = url.clone();
            let wire = campus.clone();
            let worker = thread::spawn(move || {
                let launch = request();
                assert_eq!(launch["kind"], "launch");
                assert_eq!(launch["url"], expected.as_str());
                assert_eq!(launch["uid"], "101");
                assert!(int(&launch["deadline"]).unwrap() > now());
                assert!(launch.get("script").is_none());
                assert!(
                    launch["cookies"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|v| matches!(
                            v["domain"].as_str(),
                            Some(
                                "chaoxing.com"
                                    | "passport2.chaoxing.com"
                                    | "mobilelearn.chaoxing.com"
                            )
                        ))
                );
                close(&json!("wrong"));
                answer(&launch, json!({"opened":true}));
                for op in steps {
                    let job = request();
                    assert_eq!(job["kind"], "evaluate");
                    assert_eq!(job["window"], launch["window"]);
                    assert!(job.get("cookies").is_none());
                    let script = job["script"].as_str().unwrap();
                    let args = script
                        .split_once(&format!("({})(", controller::DRIVER))
                        .unwrap()
                        .1;
                    let input = serde_json::Deserializer::from_str(args)
                        .into_iter::<Value>()
                        .next()
                        .unwrap()
                        .unwrap();
                    assert_eq!(&input["op"], op);
                    let reply = wire.demo_group_button(&input).unwrap();
                    answer(&job, reply);
                }
            });
            let result = open(&client, &data, &url).unwrap();
            worker.join().unwrap();
            assert_eq!(result["phase"], phase);
            assert_eq!(result["verified"], action == "submit");
            assert!(client.started.get());
            assert!(crate::exam::native::preflight().is_err());
            assert!(exam_tab(&client, "").is_err());
            let second = Client::connect(&core, false).unwrap();
            assert_eq!(open(&second, &data, &url).unwrap_err().code, "BUSY");
            assert!(!second.started.get());
            assert!(next_command().is_none());
            assert_eq!(campus.writes.load(SeqCst), usize::from(action == "submit"));
            close(&result["window_id"]);
        }
        preflight().unwrap();
    }
    #[test]
    fn account_rejection_or_closing_the_pane_stops_the_flow() {
        let _serial = TEST_LOCK.lock().unwrap();
        let core = Core::demo().unwrap();
        for phase in ["rejected", "closed", "interrupted"] {
            let client = Client::connect(&core, false).unwrap();
            let (data, url) = payload(&client, "submit");
            let worker = thread::spawn(move || {
                let job = request();
                if phase == "rejected" {
                    answer(&job, json!({"failed_before_open":true}));
                } else if phase == "interrupted" {
                    answer(&job, json!({"opened":true}));
                    let inspect = request();
                    answer(&inspect, json!({"result":"ready"}));
                    let fill = request();
                    assert_eq!(fill["window"], job["window"]);
                }
                close(&job["window"]);
            });
            let reply = open(&client, &data, &url).unwrap();
            worker.join().unwrap();
            assert_eq!(
                reply["state"],
                if phase == "rejected" {
                    "rejected"
                } else {
                    "uncertain"
                }
            );
            assert!(next_command().is_none());
            preflight().unwrap();
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    #[ignore = "Requires private Chromium. In-memory task fixture only; no navigation or site data."]
    fn native_group_script_treats_the_confirmed_answer_as_text() {
        let core = Core::demo().unwrap();
        let client = Client::connect(&core, false).unwrap();
        let (data, url) = payload(&client, "submit");
        let mut browser = crate::browser::Browser::launch(false).unwrap();
        let html = r#"<h1>校园一角 · 合作海报</h1><h2>蓝调组</h2>
            <input type="hidden" name="uid" value="101"><input type="hidden" name="groupId" value="78">
            <textarea name="answer"></textarea>
            <button type="button" onclick="window.count++">提交任务</button>"#;
        // Run the exact Android expression and iOS async wrapper on about:blank.
        // Shadow location in this fixture so Chromium never loads a site.
        for ios in [false, true] {
            browser
                .eval(
                    "s=>{document.body.innerHTML=s;window.count=0;return true}",
                    json!(html),
                )
                .unwrap();
            let mut target = Target::new(&client, &data, &url).unwrap();
            for (step, expected) in [
                ("inspect", "ready"),
                ("fill", "filled"),
                ("check", "filled"),
                ("click", "clicked"),
            ] {
                let script = target
                    .script(&controller::input(&client, &data, &url, step))
                    .unwrap();
                let eval = if ios {
                    format!("u=>(async location=>{{return await ({script})}})(new URL(u))")
                } else {
                    format!("u=>(location=>({script}))(new URL(u))")
                };
                let wrong = browser.eval(&eval, json!(format!("{url}#other"))).unwrap();
                assert_eq!(wrong["result"], "wrong_page");
                let actual = browser.eval(&eval, json!(url.as_str())).unwrap();
                assert_eq!(actual["result"], expected);
            }
            let state=browser.eval("()=>[document.querySelector('textarea').value,window.count,!!window.fake,location.href]",Value::Null).unwrap();
            assert_eq!(state, json!([data["text"], 1, false, "about:blank"]));
        }
    }

    #[test]
    fn approved_mobile_steps_cover_file_draft_and_membership_without_replays() {
        for (op, activity, choice, expected) in [
            ("draft", "68", "", "draft_saved"),
            ("submit", "68", "", "submitted"),
            ("join", "72", "水彩组", "joined"),
            ("create", "72", "晨曦组", "created"),
        ] {
            let (app, wire) = Core::simulated().unwrap();
            let client = Client::connect(&app, false).unwrap();
            let course = client.course("11:21").unwrap();
            let snapshot = client.group_snapshot(&course, activity).unwrap();
            let mut b = snapshot.data;
            b["group_id"] = json!(snapshot.group_id);
            b["op"] = json!(op);
            b["text"] = json!(if choice.is_empty() {
                "本人作答"
            } else {
                ""
            });
            b["deadline"] = json!(now() + 90);
            if !choice.is_empty() {
                b["team"] = team::target(&b, op, choice).unwrap();
            }
            if op == "submit" {
                let document = vec![b'A'; crate::storage::BRIDGE_BLOCK * 2 + 1];
                crate::storage::store(
                    &app.paths().inbox().unwrap(),
                    "作答.txt",
                    document.as_slice(),
                    document.len() as u64,
                    None,
                )
                .unwrap();
                b["file"] = attachment::describe(&client, "作答.txt").unwrap();
                b = attachment::materialize(&client, &b).unwrap();
                assert_eq!(attachment::parts(&b).len(), 3);
            }
            let url = client.group_url(&b).unwrap();
            let mut target = Target::new(&client, &b, &url).unwrap();
            let result = controller::run(&client, &b, &url, |input| {
                let mut wrong = input.clone();
                wrong["script"] = json!("unreviewed");
                assert!(target.script(&wrong).is_err());
                target.script(&input)?;
                if !matches!(
                    input["op"].as_str(),
                    Some("inspect" | "join_inspect" | "create_inspect")
                ) {
                    assert!(target.script(&input).is_err());
                }
                wire.demo_group_button(&input)
            })
            .unwrap();
            assert_eq!(result["phase"], expected);
            assert_eq!(wire.writes.load(SeqCst), 1);
        }
    }
}
