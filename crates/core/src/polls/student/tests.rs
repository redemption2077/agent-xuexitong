use super::*;
use crate::Core;
use std::sync::atomic::Ordering::SeqCst;

fn args(id: &str) -> Value {
    json!({"course":"11:21","activity_id":id})
}
fn good(c: &Core, tool: &str, input: Value) -> Value {
    let result = c.call(tool, input);
    assert_eq!(result["ok"], true, "{tool} {result}");
    result["data"].clone()
}
fn plan(id: &str, form: &Value, answers: Value) -> Value {
    json!({"course":"11:21","activity_id":id,"revision":form["revision"],"answers":answers})
}
fn execute(c: &Core, p: &Value) -> Value {
    c.call(
        "confirm",
        json!({"ticket":p["ticket"],"target":p["target"]}),
    )
}

#[test]
fn feedback_practice_and_complete_multi_page_questionnaire() {
    let (c, wire) = Core::simulated().unwrap();
    let cases = [
        ("745", "feedback", json!({"201":"E"})),
        (
            "746",
            "interactive_practice",
            json!({"203":["B","A"],"204":"突出主体，引导视线。"}),
        ),
        (
            "747",
            "questionnaire",
            json!({"201":"D","205":"多练习明度对比。"}),
        ),
    ];
    for (i, (id, kind, answers)) in cases.into_iter().enumerate() {
        let f = good(&c, "class_form", args(id));
        assert_eq!(f["kind"], kind);
        assert_eq!(f["writable"], true, "{f}");
        assert_eq!(f["anonymous"], id != "746");
        assert_eq!(f["questions"][0]["scale"], id != "746");
        if id == "747" {
            let poll = good(&c, "poll", args(id));
            assert_eq!(poll["form_tool"], "ax_class_form");
            assert_eq!(poll["writable"], false);
            assert_eq!(f["pages"], 2);
            assert_eq!(
                c.call("prepare_poll", plan(id, &poll, answers.clone()))["ok"],
                false
            );
        }
        let parameters = plan(id, &f, answers);
        let mut check = parameters.clone();
        check["form"] = json!(true);
        let valid = good(&c, "check_class_answers", check);
        assert_eq!(valid["ready"], true);
        assert_eq!(valid["saved"], false);
        let p = good(&c, "prepare_class_form", parameters.clone());
        assert_eq!(wire.writes.load(SeqCst), i);
        let result = execute(&c, &p);
        assert_eq!(result["data"]["verified"], true, "{result}");
        assert_eq!(result["data"]["answers_matched"], true);
        assert_eq!(execute(&c, &p)["error"]["code"], "NOT_PENDING");
        assert_eq!(
            c.call("prepare_class_form", parameters)["error"]["code"],
            "ALREADY_OR_UNKNOWN"
        );
        assert_eq!(wire.writes.load(SeqCst), i + 1);
    }
}
#[test]
fn input_check_finds_each_issue_without_returning_typed_answers() {
    let (c, w) = Core::simulated().unwrap();
    let f = good(&c, "class_form", args("746"));
    let q = plan("746", &f, json!({"203":["A"],"555":"不应回显"}));
    let check = good(&c, "check_class_answers", q.clone());
    assert_eq!(check["ready"], false);
    assert_eq!(check["issues"].as_array().unwrap().len(), 3);
    assert_eq!(check["issues"][0]["code"], "BAD_OPTION");
    assert_eq!(check["issues"][1]["code"], "MISSING");
    assert_eq!(check["issues"][2]["code"], "UNKNOWN_QUESTION");
    assert!(!check.to_string().contains("不应回显"));
    assert_eq!(c.call("prepare_class_form", q)["ok"], false);
    assert_eq!(w.writes.load(SeqCst), 0);
    assert_eq!(good(&c, "actions", json!({})), json!([]));
}
#[test]
fn changed_feedback_and_conflicting_readback_do_not_verify() {
    let (c, w) = Core::simulated().unwrap();
    let input = plan(
        "745",
        &good(&c, "class_form", args("745")),
        json!({"201":"C"}),
    );
    let p = good(&c, "prepare_class_form", input.clone());
    w.change.store(true, SeqCst);
    assert_eq!(execute(&c, &p)["error"]["code"], "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
    w.change.store(false, SeqCst);
    let p = good(&c, "prepare_class_form", input);
    w.classroom.mismatch.store(true, SeqCst);
    let result = execute(&c, &p);
    assert_eq!(result["data"]["verified"], false);
    assert_eq!(result["error"]["code"], "UNCERTAIN");
    assert_eq!(w.writes.load(SeqCst), 1);
}
#[test]
fn student_form_only_accepts_the_exact_bound_controls() {
    let c = Course {
        key: "11:21".into(),
        id: "11".into(),
        class: "21".into(),
        cpi: "300".into(),
        name: "课程".into(),
        teacher: String::new(),
    };
    let page = Url::parse(&format!("{MOBILE}/widget/question/toAnswer?activeId=745")).unwrap();
    let html = r#"<form method="POST" action="/v2/apis/studentQuestion/doQuestion">
    <input type=hidden name=activeId value=745>
    <input type=hidden name=courseId value=11>
    <input type=hidden name=classId value=21>
    <input type=hidden name=preventsubmit value=1>
    <input type=hidden name=questionId value=8>
    <input name=answer8 type=radio value=A>
    <button type=submit>提交</button></form>"#;
    let questions =
        [json!({"id":"8","type":0,"supported":true,"required":true,"options":[{"value":"A"}]})];
    verify_form(html, &page, &c, "745", &questions).unwrap();
    for (from, to) in [
        ("POST", "GET"),
        ("value=745", "value=746"),
        ("value=11", "value=99"),
        ("value=21", "value=22"),
        ("value=A", "value=B"),
        ("type=radio", "type=radio checked"),
        ("type=radio", "type=radio disabled"),
        ("name=answer8", "name=answer9"),
        ("<button", "<input type=hidden name=other value=1><button"),
        ("<button", "<div class=captcha></div><button"),
        ("/v2/apis", "https://example.invalid/v2/apis"),
        ("提交", "删除"),
    ] {
        assert!(
            verify_form(&html.replace(from, to), &page, &c, "745", &questions).is_err(),
            "{to}"
        );
    }
}

#[test]
fn discussion_picture_is_bound_to_its_topic_and_never_fetches_hidden_hosts() {
    let (c, wire) = Core::simulated().unwrap();
    let data = good(&c, "discussion", args("66"));
    assert!(!data.to_string().contains("image.chaoxing.com"));
    let input = json!({"course":"11:21","activity_id":"66","revision":data["revision"],"ref":data["images"][0]["ref"]});
    let image = good(&c, "classroom_image", input.clone());
    assert_eq!(image["mime"], "image/png");
    assert!(image["width"].as_u64().unwrap() > 0);
    let mut bad = input.clone();
    bad["ref"] = json!("https://example.com/hello.jpg");
    assert_eq!(c.call("classroom_image", bad)["error"]["code"], "NO_IMAGE");
    wire.change.store(true, SeqCst);
    assert_eq!(c.call("classroom_image", input)["error"]["code"], "STALE");
    let (images, missing) = topic_images(
        &json!({"content":"<img src='https://example.invalid/x.png'><span hidden><img src='https://image.chaoxing.com/star3/hidden.png'></span>",
        "content_imgs":"[\"https://image.chaoxing.com/star3/b.png\"]"}),
    );
    assert!(missing);
    assert_eq!(images.len(), 1);
    assert_eq!(wire.writes.load(SeqCst), 0);
}
