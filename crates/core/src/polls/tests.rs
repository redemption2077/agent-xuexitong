use super::*;
use crate::{
    Core,
    demo::Campus,
    net::{Stream, Wire},
};
use reqwest::{blocking::Request, header::HeaderMap};
use std::{
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};

/// Intercept only classroom requests. Identity and course selection use the offline campus.
struct Offline<F> {
    campus: Arc<Campus>,
    handle: F,
}
impl<F: Fn(&Request) -> Stream + Send + Sync> Wire for Offline<F> {
    fn exchange(&self, req: Request) -> Result<Stream> {
        if req.url().host_str() == Some("mobilelearn.chaoxing.com") {
            Ok((self.handle)(&req))
        } else {
            self.campus.exchange(req)
        }
    }
}
fn app(handle: impl Fn(&Request) -> Stream + Send + Sync + 'static) -> Core {
    let (mut core, campus) = Core::simulated().unwrap();
    core.fixture = Some(Arc::new(Offline { campus, handle }));
    core
}
fn body(text: impl ToString) -> Stream {
    Stream {
        status: 200,
        headers: HeaderMap::new(),
        body: Box::new(Cursor::new(text.to_string().into_bytes())),
    }
}
fn redirect(dest: &str) -> Stream {
    let mut r = body("");
    r.status = 302;
    r.headers.insert("Location", dest.parse().unwrap());
    r
}
const FEED: &str = "/v2/apis/active/student/activelist";
const DETAIL: &str = "/v2/apis/quiz/quizDetail";
const SECOND: &str = "/v2/apis/quiz/quizDetail2";
const PAGE: &str = "/pptTestPaperStu/quiz";
const STATUS: &str = "/pptTestPaperStu/checkActiveStatus";
const SUBMIT: &str = "/v2/apis/studentQuestion/doQuestionAnswering";
fn feed(kind: i64) -> Stream {
    body(
        json!({"result":1,"data":{"activeList":[{"id":72,"courseId":11,"classId":21,
        "activeType":kind,"nameOne":"课堂练习","status":1,"userStatus":1,
        "url":format!("{MOBILE}{PAGE}?activeId=72&classId=21&courseId=11&enc=private")} ]}}),
    )
}
fn detail(extra: Value) -> Stream {
    let mut info =
        json!({"puid":"101","pptActive":{"id":72,"status":1,"classId":21},"pptUserAttend":null});
    info.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    body(json!({"result":1,"data":info}))
}
fn args(extra: Value) -> Value {
    let mut v = json!({"course":"11:21","activity_id":"72"});
    v.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    v
}
fn read(c: &Core) -> Value {
    c.call("class_quiz", args(json!({})))
}
fn plan(c: &Core, rev: &Value, answer: Value) -> Value {
    c.call(
        "prepare_class_quiz",
        args(json!({"revision":rev,"answers":answer})),
    )
}
fn confirm(c: &Core, p: &Value) -> Value {
    c.call(
        "confirm",
        json!({"target":p["data"]["target"],"ticket":p["data"]["ticket"]}),
    )
}

#[test]
fn quiz_from_course_page_is_inert_and_only_posts_once_on_confirmation() {
    let count = Arc::new(AtomicUsize::new(0));
    let count_ref = count.clone();
    let c = app(move |req| {
        let path = req.url().path();
        assert_eq!(
            req.method().as_str(),
            if matches!(path, STATUS | SUBMIT) {
                "POST"
            } else {
                "GET"
            }
        );
        match path {
            FEED => feed(42),
            DETAIL if count_ref.load(SeqCst) > 0 => {
                detail(json!({"pptUserAttend":{"uid":101,"status":3}}))
            }
            DETAIL => detail(json!({"questioncount":"2","hasAnswerPermission":1})),
            SECOND => {
                assert!(
                    req.url()
                        .query_pairs()
                        .any(|(k, v)| k == "STRATEGY_PARA" && v == "activeId")
                );
                detail(json!({"questionlist":[]}))
            }
            PAGE => redirect("/pptTestPaperStu/quiz2?activeId=72&classId=21"),
            "/pptTestPaperStu/quiz2" => body(
                r#"
                <input name="puid" value="101">
                <script src="/must-not-load"></script>
                <script>
                // questionList = [];
                var x=";questionList = [];";
                var active = {"id":72,"activeType":42,"classId":21,"status":1};
                window.quizList = [
                    {"id":7,"type":1,"content":"选出两项；];<i hidden>teacher-only</i>",
                    "answer":[{"name":"A","content":"红","isAnswer":true},
                              {"name":"B","content":"蓝","isAnswer":false}],
                    "studentAnswer":{"myoption":""},"answerLimitMap":{"min":"2","max":2}},
                    {"id":8,"type":2,"content":"填两空","studentAnswer":null,"testPaperId":123,
                     "answer":[{"name":"a","content":"teacher-only"},{"name":"b","answer":"teacher-only"}]}
                ];
                fetch("/must-not-run");
                </script>"#,
            ),
            STATUS => body(json!({"result":1,"status":1,"type":42})),
            SUBMIT => {
                assert_eq!(count_ref.fetch_add(1, SeqCst), 0);
                let submitted: Value =
                    serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
                assert_eq!(submitted[0]["personAnswer"]["myoption"], "AB");
                assert_eq!(
                    submitted[1]["personAnswer"]["blankAnswer"],
                    json!([{"name":"a","content":"0"},{"name":"b","content":"0"}])
                );
                assert_eq!(submitted[1]["testPaperId"], 123);
                for key in ["teacher-only", "isAnswer", "studentAnswer", "blank_names"] {
                    assert!(!submitted.to_string().contains(key));
                }
                body(json!({"result":1}))
            }
            _ => panic!("unexpected classroom operation {path}"),
        }
    });
    let v = read(&c);
    assert_eq!(v["data"]["writable"], true, "{v}");
    for token in ["teacher-only", "isAnswer", "private", "/pptTest", "fetch"] {
        assert!(!v.to_string().contains(token))
    }
    let rev = &v["data"]["revision"];
    assert_eq!(
        plan(&c, rev, json!({"7":["A"],"8":["0","0"]}))["error"]["code"],
        "BAD_OPTION"
    );
    let p = plan(&c, rev, json!({"7":["B","A"],"8":["0","0"]}));
    assert_eq!(p["ok"], true, "{p}");
    assert_eq!(count.load(SeqCst), 0);
    let result = confirm(&c, &p);
    assert_eq!(result["data"]["state"], "verified", "{result}");
    assert!(result["data"]["answers_matched"].is_null());
    assert_eq!(read(&c)["data"]["questions_hidden"], true);
    assert_eq!(confirm(&c, &p)["error"]["code"], "NOT_PENDING");
    assert_eq!(count.load(SeqCst), 1);
}

#[test]
fn alternate_json_precedes_html_and_denials_never_trigger_fallback() {
    let c = app(|req| match req.url().path() {
        FEED => feed(42),
        DETAIL => detail(json!({"questionlist":[]})),
        SECOND => detail(
            json!({"pptUserAttend":{"status":0},"questionList":[{"id":3,"type":4,"content":"简答"}]}),
        ),
        _ => panic!("only detail reads allowed"),
    });
    assert_eq!(read(&c)["data"]["writable"], true);
    for response in [
        json!({"hasAnswerPermission":0}),
        json!({"puid":999}),
        json!({"pptActive":{"id":8}}),
        json!({"pptActive":{"id":72,"status":2}}),
        json!({"pptActive":{"id":72,"isTeacher":1}}),
        json!({"pptUserAttend":{"uid":101,"puid":999,"status":0}}),
        json!({"questioncount":2,"questionlist":[{"type":4,"id":8,"content":"简答"}]}),
    ] {
        let c = app(move |req| match req.url().path() {
            FEED => feed(42),
            DETAIL => detail(response.clone()),
            _ => panic!("unexpected fallback"),
        });
        assert_eq!(read(&c)["ok"], false);
    }
}

#[test]
fn student_redirects_are_bound_to_the_same_quiz_identity_and_route() {
    for target in [
        "/widget/quickvote/doQuestion?activeId=72",
        "/pptTestPaperStu/quiz?activeId=72&activeId=73",
        "/pptTestPaperStu/quiz?activeId=72&classId=12",
        "/pptTestPaperStu/quiz?activeId=72&puid=102",
        "/pptTestPaperStu/quiz?activeId=72&action=start",
        "https://mooc1.chaoxing.com/pptTestPaperStu/quiz?activeId=72",
        "http://mobilelearn.chaoxing.com/pptTestPaperStu/quiz?activeId=72",
    ] {
        let c = app(move |req| match req.url().path() {
            FEED => feed(42),
            DETAIL | SECOND => detail(json!({})),
            PAGE if req.url().query().unwrap().contains("enc=private") => redirect(target),
            _ => panic!("must reject unsafe target before contacting it"),
        });
        assert_eq!(read(&c)["ok"], false);
    }
}

#[test]
fn safe_json_literals_only_and_no_ambiguous_pages() {
    for (html, ok) in [
        (
            r#"<script>let quizList = JSON.parse('[{"id":1,"type":4,"content":"原题"}]');</script>"#,
            true,
        ),
        (
            r#"<script>questionList = "[{\"id\":1,\"type\":4,\"content\":\"原题\"}]";</script>"#,
            true,
        ),
        (
            r#"<script>questionList = evaluate("dynamic");</script>"#,
            false,
        ),
        (
            r#"<script>/* questionList = [{"id":1,"type":4,"content":"伪题"}]; */</script>"#,
            false,
        ),
        (
            r#"<script>quizList = [{"type":4,"id":6,"content":"问题"}]; questionList = [];</script>"#,
            false,
        ),
        (
            r#"<script>quizList = [{"type":4,"id":6,"content":"问题"}];</script><input name=puid value=99>"#,
            false,
        ),
    ] {
        let c = app(move |req| match req.url().path() {
            FEED => feed(42),
            DETAIL | SECOND => detail(json!({})),
            PAGE => body(format!(
                r#"<script>const active = {{"id":72,"status":1}};</script>{html}"#
            )),
            _ => panic!("external script or write requested"),
        });
        assert_eq!(read(&c)["ok"], ok, "{html}");
    }
}

#[test]
fn attendance_drafts_media_and_prepopulated_widgets_are_distinct() {
    for (att, student, person, expected, draft) in [
        (
            Value::Null,
            json!({}),
            json!({"content":"<p>&nbsp;</p>","imgs":[]}),
            json!(false),
            false,
        ),
        (
            json!({"status":"0"}),
            json!(" \u{200b}"),
            Value::Null,
            json!(false),
            false,
        ),
        (
            json!({"status":1}),
            Value::Null,
            Value::Null,
            Value::Null,
            false,
        ),
        (
            json!({"status":3,"isdelete":1}),
            Value::Null,
            Value::Null,
            Value::Null,
            false,
        ),
        (
            json!({"status":0}),
            Value::Null,
            json!({"content":"草稿","imgs":[]}),
            Value::Null,
            true,
        ),
        (
            Value::Null,
            Value::Null,
            json!({"recs":[{"objectid":"private"}]}),
            Value::Null,
            true,
        ),
        (
            json!({"status":3}),
            json!({"content":0}),
            Value::Null,
            json!(true),
            false,
        ),
    ] {
        let c = app(move |req| match req.url().path() {
            FEED => feed(42),
            DETAIL => detail(
                json!({"pptUserAttend":att,"questionlist":[{"id":4,"type":4,"content":"题干",
                "answer":[{"content":"参考答案"}],"studentAnswer":student,"personAnswer":person}]}),
            ),
            _ => panic!("answer lookup must be read-only"),
        });
        let v = read(&c);
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["data"]["participated"], expected, "{v}");
        assert_eq!(v["data"]["has_draft"], draft);
        assert_eq!(v["data"]["writable"], expected == false);
        assert!(!v.to_string().contains("private") && !v.to_string().contains("参考答案"));
        if expected == true {
            assert_eq!(v["data"]["questions"][0]["my_answer"], json!(["0"]));
        }
        if expected != false {
            assert_eq!(
                plan(&c, &v["data"]["revision"], json!({"4":"改写"}))["error"]["code"],
                "ALREADY_OR_UNKNOWN"
            );
        }
    }
}

fn parse(q: Value, kind: &str) -> Result {
    question::parse(&q, kind, &mut vec![], &mut mine::Records::default(), "101").map(|(q, _)| q)
}
#[test]
fn multi_choice_limits_do_not_silently_expand_and_values_remain_native() {
    let mut q = json!({"id":25,"type":1,"content":"挑选两项","options":r#"[{"name":"M1","content":"甲"},{"name":"M2","content":"乙"},{"name":"M3","content":"丙"},{"ismust":"1"}]"#});
    for limit in [
        json!({"min":"0","max":"0"}),
        json!({"min":"2","max":"1"}),
        json!({"min":0,"max":4}),
        json!({"min":false,"max":2}),
        json!({"min":-1,"max":1}),
        json!({"min":"a","max":2}),
        json!({"min":"1"}),
    ] {
        q["answerLimitMap"] = limit;
        assert_eq!(parse(q.clone(), "survey").unwrap_err().code, "BAD_LIMIT");
    }
    q["answerLimitMap"] = json!({"min":"2","max":2});
    let parsed = parse(q.clone(), "survey").unwrap();
    assert_eq!(parsed["required"], true);
    assert_eq!(parsed["max_choices"], 2);
    let check = |values: Value| {
        validate(
            &json!({"questions":[parsed]}),
            &serde_json::from_value(json!({"25":values})).unwrap(),
        )
    };
    for bad in [
        json!(["M1"]),
        json!(["M1", "M2", "M3"]),
        json!(["M1", "M1"]),
        json!(["A", "C"]),
    ] {
        assert_eq!(check(bad).unwrap_err().code, "BAD_OPTION");
    }
    assert_eq!(check(json!(["M3", "M1"])).unwrap()["25"], ["M1", "M3"]);
    assert_eq!(parse(q, "class_quiz").unwrap()["supported"], false);
    let poll = parse(
        json!({"id":7,"answer":[{"name":"X","content":"甲"},{"name":"Y","content":"乙"}]}),
        "poll",
    )
    .unwrap();
    assert_eq!(poll["type"], 0);
    assert_eq!(poll["max_choices"], 1);
}

#[test]
fn named_blanks_never_leak_keys_or_reorder_values_and_html_is_not_an_answer() {
    let parsed=parse(json!({"id":5,"type":2,"content":"填两空","answer":[{"name":"first","content":"秘密"},{"name":"second","answer":"秘密"}],
        "studentAnswer":[{"name":"second","content":"乙"},{"name":"first","content":0}]}),"class_quiz").unwrap();
    assert_eq!(parsed["my_answer"], json!(["0", "乙"]));
    assert_eq!(parsed["blanks"], json!(["1", "2"]));
    assert!(!parsed.to_string().contains("秘密"));
    for pair in [
        json!(["", "甲"]),
        json!(["甲", "\u{200b}"]),
        json!(["<p><br></p>", "甲"]),
        json!(["甲"]),
        json!(["甲", "乙", "丙"]),
    ] {
        let choices = serde_json::from_value(json!({"5":pair})).unwrap();
        assert!(validate(&json!({"questions":[parsed]}), &choices).is_err());
    }
    assert_eq!(
        parse(
            json!({"id":5,"type":2,"content":"填写","answer":[{"name":"1"},{"name":"2"}],
        "personAnswer":{"blankAnswer":[{"name":"1","content":""}]}}),
            "class_quiz"
        )
        .unwrap_err()
        .code,
        "UNKNOWN_WIDGET"
    );
    assert_eq!(
        parse(
            json!({"id":5,"type":2,"content":"填写","answer":[{"name":"1"}],
        "studentAnswer":{"blankAnswer":[{"name":"1","uid":777,"content":"他人"}]}}),
            "class_quiz"
        )
        .unwrap_err()
        .code,
        "ACCOUNT_CHANGED"
    );
}

#[test]
fn images_include_distinct_inline_and_attached_media_but_no_hidden_labels_or_urls() {
    let attached = "https://p.cldisk.com/star4/abc/origin.jpg?token=private";
    let q = json!({"id":5,"type":0,"content":format!(r#"<span>看图</span><span style="display: none">参考值</span>
        <script>throw "参考值"</script><span class="right-answer">参考值</span>
        <img data-src="{attached}" alt="示意图"><i hidden><img src="/hidden"></i>"#),
        "imgArray":[{"url":attached},"http://image.chaoxing.com/star3/test.png"],
        "answer":[{"name":"A","content":"题图选项","imgs":[{"url":"https://p.chaoxing.com/pic/test.jpg"}]},
        {"name":"B","content":"<img src='//p.ananas.chaoxing.com/star4/def/origin.jpg'>"}]});
    let mut assets = vec![];
    let (parsed, _) = question::parse(
        &q,
        "class_quiz",
        &mut assets,
        &mut mine::Records::default(),
        "101",
    )
    .unwrap();
    assert_eq!(parsed["title"], "看图");
    assert_eq!(parsed["images"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["images"][0]["name"], "示意图");
    assert_eq!(assets.len(), 4);
    assert!(assets.iter().all(|v| v.url.starts_with("https://")));
    assert_eq!(parsed["supported"], true);
    for token in ["参考值", "private", "chaoxing.com", "cldisk.com"] {
        assert!(!parsed.to_string().contains(token));
    }
    for extra in [
        json!({"imgArray":[{"objectid":"private"}]}),
        json!({"imgs":["https://d0.cldisk.com/download/1"]}),
        json!({"content":"看图<iframe src='/action'></iframe>"}),
        json!({"recs":[{}]}),
        json!({"content":"<img src='https://mobilelearn.chaoxing.com/pptSign/stuSignajax'>"}),
    ] {
        let mut bad = q.clone();
        bad.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let v = parse(bad, "class_quiz").unwrap();
        assert_eq!(v["supported"], false, "{v}");
        assert_eq!(v["unrendered_media"], true);
    }
}

#[test]
fn image_cdn_redirects_are_anonymous_and_cannot_reach_an_application_route() {
    use crate::net::{Http, SavedCookie};
    struct Cdn;
    impl Wire for Cdn {
        fn exchange(&self, req: Request) -> Result<Stream> {
            assert_eq!(req.method(), "GET");
            assert!(
                !req.headers().contains_key("cookie")
                    && !req.headers().contains_key("authorization")
            );
            Ok(match req.url().path() {
                "/star3/allowed.jpg" => redirect("https://p.cldisk.com/star4/ok/origin.jpg"),
                "/star4/ok/origin.jpg" => body("pixels"),
                "/star3/bad.jpg" => {
                    redirect("https://mobilelearn.chaoxing.com/pptSign/stuSignajax")
                }
                _ => panic!("unexpected application route"),
            })
        }
    }
    let cookie = SavedCookie {
        name: "dummy".into(),
        value: "private".into(),
        domain: ".chaoxing.com".into(),
        path: "/".into(),
        host_only: false,
        http_only: false,
        expires: None,
    };
    let http = Http::new(&[cookie], "offline-test", Some(Arc::new(Cdn))).unwrap();
    assert!(media::download(&http, "https://image.chaoxing.com/star3/allowed.jpg").is_ok());
    assert!(media::download(&http, "https://image.chaoxing.com/star3/bad.jpg").is_err());
    assert!(media::download(&http, "https://d0.cldisk.com/download/abcdef").is_err());
}

#[test]
fn survey_repeats_fields_in_display_order_and_single_encodes_text() {
    let writes = Arc::new(AtomicUsize::new(0));
    let seen = writes.clone();
    let c = app(move |req| match req.url().path() {
        FEED => feed(14),
        DETAIL => {
            let mut info = json!({"questionlist":[
                {"type":1,"id":70,"content":"多选","answer":[{"name":"X","content":"甲"},{"name":"Y","content":"乙"}]},
                {"type":2,"id":71,"content":"两空","answer":[{"name":"1"},{"name":"2"}]},
                {"type":16,"id":72,"content":"判断","answer":[{"name":"0","content":"否"},{"name":"1","content":"是"}]},
                {"type":4,"id":73,"content":"建议","ismust":"0"}]});
            if seen.load(SeqCst) > 0 {
                info["pptUserAttend"] = json!({"status":3,"userId":101});
                info["questionlist"][0]["studentAnswer"] = json!({"myoption":"Y,X"});
                info["questionlist"][1]["studentAnswer"] = json!(["0 + 1", "甲&乙"]);
                info["questionlist"][2]["studentAnswer"] = json!(0);
            }
            detail(info)
        }
        "/v2/apis/studentQuestion/doQuestion" => {
            assert_eq!(seen.fetch_add(1, SeqCst), 0);
            let values = url::form_urlencoded::parse(req.body().unwrap().as_bytes().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(
                values
                    .iter()
                    .map(|(k, v)| (k.as_ref(), v.as_ref()))
                    .collect::<Vec<_>>(),
                vec![
                    ("preventsubmit", "1"),
                    ("classId", "21"),
                    ("courseId", "11"),
                    ("activeId", "72"),
                    ("questionId", "70"),
                    ("answer70", "X"),
                    ("answer70", "Y"),
                    ("questionId", "71"),
                    ("answer71", "0 + 1"),
                    ("answer71", "甲&乙"),
                    ("questionId", "72"),
                    ("answer72", "0")
                ]
            );
            body(json!({"result":1}))
        }
        _ => panic!("unexpected activity call"),
    });
    let p = c.call(
        "prepare_poll",
        args(json!({"answers":{"70":["Y","X"],"71":["0 + 1","甲&乙"],"72":"0"}})),
    );
    assert_eq!(p["ok"], true, "{p}");
    assert_eq!(writes.load(SeqCst), 0);
    let r = confirm(&c, &p);
    assert_eq!(r["data"]["answers_matched"], true, "{r}");
    assert_eq!(writes.load(SeqCst), 1);
}

#[test]
fn negative_final_status_or_changed_hidden_paper_id_prevent_submission() {
    for status in [
        json!({"result":0,"type":42,"status":1}),
        json!({"type":42,"status":1,"activePrimaryId":131}),
        json!({"type":42,"status":1,"pptUserAttend":{"status":3}}),
        json!({"type":42,"status":1,"hasAnswerPermission":false}),
        Value::Null,
    ] {
        let count = AtomicUsize::new(0);
        let c = app(move |req| match req.url().path() {
            FEED => feed(42),
            DETAIL => {
                let changed = count.fetch_add(1, SeqCst) >= 2 && status.is_null();
                detail(
                    json!({"questionlist":[{"type":4,"id":4,"content":"简答","testPaperId":if changed {2}else{1}}]}),
                )
            }
            STATUS if !status.is_null() => body(status.clone()),
            _ => panic!("must stop before actual submission"),
        });
        let rev = read(&c)["data"]["revision"].clone();
        let p = plan(&c, &rev, json!({"4":"我的回答"}));
        assert_eq!(p["ok"], true, "{p}");
        let result = confirm(&c, &p);
        assert_eq!(result["error"]["code"], "STALE", "{result}");
    }
}

#[test]
fn changed_question_and_rejected_receipt_do_not_verify_a_personal_record() {
    for changed in [true, false] {
        let sent = AtomicUsize::new(0);
        let c = app(move |req| match req.url().path() {
            FEED => feed(43),
            DETAIL => {
                let posted = sent.load(SeqCst) > 0;
                let mut info = json!({"questionlist":[{"id":4,"content":if posted && changed {"新问题"} else {"原问题"},
                    "answer":[{"name":"A","content":"甲"},{"name":"B","content":"乙"}]}]});
                if posted {
                    info["pptUserAttend"] = json!({"status":3,"uid":101});
                    info["questionlist"][0]["studentAnswer"] = json!("A");
                }
                detail(info)
            }
            "/widget/quickvote/doQuestion" => {
                assert_eq!(sent.fetch_add(1, SeqCst), 0);
                body(json!({"result":i32::from(changed)}))
            }
            _ => panic!("unexpected write"),
        });
        let p = c.call("prepare_poll", args(json!({"answers":{"4":"A"}})));
        assert_eq!(p["ok"], true, "{p}");
        let result = confirm(&c, &p);
        assert_eq!(result["error"]["code"], "UNCERTAIN", "{result}");
        assert_eq!(result["data"]["verified"], false);
        if !changed {
            assert_eq!(result["data"]["response"], "rejected");
            assert_eq!(result["data"]["personal_record"], true);
        }
    }
}

#[test]
fn empty_widgets_and_partial_answers_never_count_as_complete_without_a_receipt() {
    let probe = |student: Value| {
        let q = json!({"id":9,"type":2,"content":"甲、乙","answer":[{"name":"1"},{"name":"2"}],
            "studentAnswer":student});
        let mut rec = mine::Records::default();
        let (item, _) = question::parse(&q, "class_quiz", &mut vec![], &mut rec, "101").unwrap();
        (
            rec.participated(1, mine::Attendance::Missing),
            item["my_answer"].clone(),
            rec.unknown,
        )
    };
    let empty = probe(
        json!({"blankAnswer":[{"name":"1","content":""},{"name":"2","content":" "}],"imgs":[]}),
    );
    assert_eq!(empty, (Some(false), Value::Null, false));
    let partial =
        probe(json!({"blankAnswer":[{"name":"1","content":"甲"},{"name":"2","content":""}]}));
    assert_eq!(partial, (None, json!(["甲", ""]), true));
    let complete =
        probe(json!({"blankAnswer":[{"name":"1","content":"甲"},{"name":"2","content":"乙"}]}));
    assert_eq!(complete, (Some(true), json!(["甲", "乙"]), false));
    let extra = probe(
        json!({"blankAnswer":[{"name":"1","content":"甲","imgs":[{"objectid":"private"}]},{"name":"2","content":"乙"}]}),
    );
    assert_eq!(extra, (None, json!(["甲", "乙"]), true));
}

#[test]
fn page_denies_permission_and_rejects_other_account_or_template_markup() {
    for (meta, code) in [
        ("var isTeacher = true;", "NO_PERMISSION"),
        ("var puid = 999;", "ACCOUNT_CHANGED"),
        ("var hasAnswerPermission = 0;", "NO_PERMISSION"),
        (
            "var pptUserAttend = {\"puid\":999,\"status\":3};",
            "ACCOUNT_CHANGED",
        ),
    ] {
        let c = app(move |req| match req.url().path() {
            FEED => feed(42),
            DETAIL | SECOND => detail(json!({})),
            PAGE => body(format!(
                r#"<script type="text/template">var quizList = [];</script>
               <script>var active = {{"id":72}}; {meta} const quizList=[{{"id":2,"type":4,"content":"私有内容"}}];</script>"#
            )),
            _ => panic!("unexpected additional request"),
        });
        let result = read(&c);
        assert_eq!(result["error"]["code"], code, "{result}");
        assert!(!result.to_string().contains("私有内容"));
    }
}

// REAL_REDACTED. All activity rows (including open work) used the same
// userStatus. An ended poll had an owned receipt with no released choice.
#[test]
fn real_redacted_vote_receipt_without_disclosed_answers() {
    let c = app(|req| match req.url().path() {
        FEED => body(
            json!({"result":1,"data":{"readingDuration":0,"ext":{},"activeList":[
                {"id":72,"activeType":43,"status":2,"userStatus":1,"nameOne":"样例投票"},
                {"id":73,"activeType":42,"status":1,"userStatus":1,"nameOne":"未结束"}
            ]}}),
        ),
        DETAIL => detail(json!({"pptActive":{"id":72,"classId":21,"status":2},
          "pptUserAttend":{"uid":101,"activeId":72,"status":3,"submittime":null,"result":null},
          "questioncount":1,"questionlist":[{"id":3,"type":0,"content":"请选择",
          "options":"[{\"name\":\"A\",\"content\":\"甲\"},{\"name\":\"B\",\"content\":\"乙\"}]",
          "haveAnswer":false,"studentAnswer":null,"personAnswer":null,"statistic":null,
          "statistics":null,"memberList":[{"name":"不返回人员"}],"userArray":[{"uid":"外部编号"}]}]})),
        _ => panic!("read-only history must not try another route"),
    });
    let list = c.call("activities", json!({"course":"11:21","ongoing":false}));
    assert_eq!(list["data"].as_array().unwrap().len(), 2);
    for i in list["data"].as_array().unwrap() {
        assert!(i["participated"].is_null());
    }
    let poll = c.call("poll", args(json!({})));
    assert_eq!(poll["ok"], true, "{poll}");
    let data = &poll["data"];
    assert_eq!(data["participated"], true);
    assert_eq!(data["writable"], false);
    assert_eq!(data["questions"][0]["options"].as_array().unwrap().len(), 2);
    assert!(data["questions"][0]["my_answer"].is_null());
    assert!(!poll.to_string().contains("不返回人员"));
    assert!(!poll.to_string().contains("外部编号"));
    assert_eq!(data["answer_visibility"], "not_returned");
    assert_eq!(data["participation_source"], "student_record");
    assert_eq!(
        c.call("prepare_poll", args(json!({"answers":{"3":"A"}})))["error"]["code"],
        "CLOSED"
    );
}

#[test]
fn synthetic_truncated_activity_feed_cannot_be_used_to_prepare_an_action() {
    for tag in [
        json!({"hasMore":true}),
        json!({"total":3}),
        json!({"totalCount":2}),
    ] {
        let c = app(move |req| {
            assert_eq!(req.url().path(), FEED);
            let mut data = tag.clone();
            data["activeList"] = json!([{"id":72,"activeType":43,"status":1}]);
            body(json!({"result":1,"data":data}))
        });
        assert_eq!(
            c.call("activities", json!({"course":"11:21"}))["error"]["code"],
            "INCOMPLETE"
        );
        assert_eq!(
            c.call("prepare_poll", args(json!({"answers":{"3":"A"}})))["error"]["code"],
            "INCOMPLETE"
        );
    }
}
