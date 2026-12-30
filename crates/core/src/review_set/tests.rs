use super::*;
use crate::{
    Core,
    net::{Stream, Wire},
};
use std::sync::{Arc, atomic::Ordering::SeqCst};
fn ok(app: &Core, tool: &str, input: Value) -> Value {
    let result = app.call(tool, input);
    assert_eq!(result["ok"], true, "{tool} {result}");
    result["data"].clone()
}
fn code(app: &Core, tool: &str, input: Value) -> String {
    let result = app.call(tool, input);
    assert_eq!(result["ok"], false, "{tool} was expected to reject");
    string(&result["error"]["code"])
}
fn args(card: &Value, mut extra: Value) -> Value {
    extra["card_id"] = card["card_id"].clone();
    extra["revision"] = card["revision"].clone();
    extra
}
fn add(app: &Core, material: Value) -> Value {
    ok(app, "review_add", json!({"material":material}))["card"].clone()
}
fn attempt(app: &Core, card: &Value, answer: Value) -> Value {
    ok(app, "review_attempt", args(card, json!({"answer":answer})))
}
fn rate(app: &Core, card: &Value, rating: &str) -> Value {
    ok(app, "review_rate", args(card, json!({"rating":rating})))
}
fn card(app: &Core, c: &Value, reveal: bool) -> Value {
    ok(
        app,
        "review_card",
        json!({"card_id":c["card_id"],"reveal":reveal}),
    )
}
struct Offline;
impl Wire for Offline {
    fn exchange(&self, _: reqwest::blocking::Request) -> Result<Stream> {
        panic!("Local review must never send a platform request")
    }
}
#[test]
fn visible_homework_is_copied_only_by_choice_and_answers_stay_hidden_before_practice() {
    let (mut app, wire) = Core::simulated().unwrap();
    let file = app.paths.root().join("review-set-v1.json");
    let data = ok(
        &app,
        "work_review",
        json!({"course":"11:21","work_id":"95"}),
    );
    let material = &data["questions"][0]["review_material"];
    assert_eq!(material["reference"], "A", "{material}");
    assert_eq!(material["source"], "homework");
    assert!(data["questions"][1]["review_material"]["reference"].is_null());
    assert!(!data.to_string().contains("隐藏内容"));
    app.fixture = Some(Arc::new(Offline));
    assert_eq!(ok(&app, "review_set", json!({}))["total"], 0);
    assert!(!file.exists());
    let c = add(&app, material.clone());
    assert!(!std::fs::read_to_string(&file).unwrap().contains("proof"));
    let blind = ok(&app, "review_practice", json!({"course":"11:21"}));
    assert_eq!(blind["total"], 1);
    assert_eq!(blind["items"][0], card(&app, &c, false));
    assert_eq!(blind["items"][0]["prompt"]["can_check"], true);
    for word in [
        "\"reference\"",
        "\"analysis\"",
        "\"previous\"",
        "\"note\"",
        "温暖的视觉感受",
        "proof",
    ] {
        assert!(!blind.to_string().contains(word));
    }
    let miss = attempt(&app, &c, json!("B"));
    assert_eq!(miss["correct_now"], false);
    assert_eq!(miss["reference"], "A");
    assert_eq!(miss["previous"], "A");
    assert_eq!(miss["pending_rating"], false);
    assert!(miss["analysis"].as_str().unwrap().contains("温暖"));
    assert_eq!(
        code(&app, "review_rate", args(&miss, json!({"rating":"easy"}))),
        "NOT_PENDING"
    );
    let correct = attempt(&app, &miss, json!("a"));
    assert_eq!(correct["correct_now"], true);
    assert_eq!(rate(&app, &correct, "good")["level"], 1);
    assert_eq!(wire.writes.load(SeqCst), 0);
}
#[test]
fn owner_bound_material_cannot_be_edited_or_transferred_and_blank_mistake_reference_is_manual() {
    let c = Core::demo().unwrap();
    let mistakes = ok(&c, "mistakes", json!({"course":"11:21"}));
    let source = &mistakes[0]["review_material"];
    assert_eq!(source["source"], "mistake");
    // A generic .answer element is not proof of an official key.
    assert!(source["reference"].is_null());
    let mut altered = source.clone();
    altered["reference"] = json!("正确");
    assert_eq!(
        code(&c, "review_add", json!({"material":altered})),
        "STALE_SOURCE"
    );
    assert_eq!(
        code(
            &c,
            "review_add",
            json!({"material":source,"account_id":"demo2"})
        ),
        "STALE_SOURCE"
    );
    let m = add(&c, source.clone());
    let response = attempt(&c, &m, json!("正确"));
    assert!(response["correct_now"].is_null());
    assert_eq!(response["check"], "self");
    assert_eq!(response["checked"], 0);
    let rated = rate(&c, &response, "good");
    assert_eq!(rated["correct"], 0);
    assert_eq!(rated["attempts"], 1);
    assert_eq!(
        ok(&c, "review_set", json!({"account_id":"demo2"}))["total"],
        0
    );
}
#[test]
fn only_completed_exams_can_export_prompts_with_visible_reference_and_material() {
    let c = Core::demo().unwrap();
    let scoped = c.account_core("primary").unwrap();
    let client = Client::connect(&scoped, false).unwrap();
    let mut view = json!({"phase":"answering","name":"样题","report":{},"questions":[{"id":"10","kind":"compound","stem":"阅读材料","children":[{
        "id":"10.1","kind":"judge","stem":"根据材料判断","feedback":{"mine":"false","reference":"正确","analysis":"说明"}}]}]});
    client.review_exam(&mut view).unwrap();
    assert!(!view.to_string().contains("review_material"));
    view["phase"] = json!("submitted");
    client.review_exam(&mut view).unwrap();
    let source = &view["questions"][0]["children"][0]["review_material"];
    assert_eq!(source["material"], "阅读材料");
    let card = add(&c, source.clone());
    let result = attempt(&c, &card, json!("√"));
    assert_eq!(result["correct_now"], true);
    assert_eq!(result["previous"], "false");
}
#[test]
fn personal_practice_preserves_blank_order_handles_multiple_choice_and_never_grades_free_text() {
    let c = Core::demo().unwrap();
    let multi = add(
        &c,
        json!({"stem":"选择两项","kind":"multiple","options":[{"label":"A","text":"甲"},{"label":"B","text":"乙"},{"label":"C","text":"丙"}],"reference":["C","A"]}),
    );
    for bad in [json!("X"), json!(["A", "A"]), json!([]), json!("")] {
        assert_eq!(
            code(&c, "review_attempt", args(&multi, json!({"answer":bad}))),
            "BAD_REVIEW_ANSWER"
        );
    }
    assert_eq!(attempt(&c, &multi, json!("a、C"))["correct_now"], true);
    let blanks = add(
        &c,
        json!({"stem":"填两空","kind":"blanks","blanks":2,"reference":["0","0"]}),
    );
    assert_eq!(attempt(&c, &blanks, json!(["0", "0"]))["correct_now"], true);
    let text = add(&c, json!({"stem":"举例","reference":"红蓝"}));
    let r = attempt(&c, &text, json!("红蓝"));
    assert_eq!(r["check"], "compare");
    assert!(r["correct_now"].is_null());
    assert_eq!(
        code(
            &c,
            "review_add",
            json!({"material":{"kind":"judge","stem":"判断","reference":"不知道"}})
        ),
        "BAD_REFERENCE"
    );
}
#[test]
fn revisions_block_replays_and_repetition_updates_only_the_local_queue() {
    let c = Core::demo().unwrap();
    let mut m = add(
        &c,
        json!({"stem":"颜色题","kind":"judge","reference":"正确"}),
    );
    for step in 1..=7 {
        let r = attempt(&c, &m, json!("对"));
        assert_eq!(
            code(&c, "review_attempt", args(&m, json!({"answer":"对"}))),
            "STALE"
        );
        m = rate(&c, &r, "good");
        assert_eq!(m["level"], step.min(6));
        assert_eq!(m["mastered"], step >= 3);
        assert!(int(&m["due_at"]).unwrap() >= now() + INTERVALS[step.min(6)] - 2);
        assert_eq!(
            code(&c, "review_rate", args(&r, json!({"rating":"again"}))),
            "STALE"
        );
        assert_eq!(ok(&c, "review_practice", json!({}))["total"], 0);
        assert_eq!(
            ok(&c, "review_practice", json!({"due_only":false}))["total"],
            1
        );
    }
    for _ in 0..5 {
        m = attempt(&c, &m, json!("错误"));
    }
    assert_eq!(m["level"], 0);
    assert_eq!(m["history"].as_array().unwrap().len(), 10);
    assert_eq!(m["attempts"], 12);
    assert_eq!(m["correct"], 7);
    assert_eq!(m["checked"], 12);
    assert!(int(&m["due_at"]).unwrap() >= now() + 598);
}
#[test]
fn annotation_filter_favorite_and_trash_do_not_destroy_prior_notes() {
    let c = Core::demo().unwrap();
    let mat = json!({"stem":"分类示例","course":"11:21"});
    let a = add(&c, mat.clone());
    let b = ok(
        &c,
        "review_update",
        args(
            &a,
            json!({"action":"annotate","category":"概念","note":"保留笔记"}),
        ),
    );
    let d = ok(
        &c,
        "review_update",
        args(&b, json!({"action":"annotate","category":"技巧"})),
    );
    let d = ok(&c, "review_update", args(&d, json!({"action":"star"})));
    assert_eq!(card(&c, &d, true)["note"], "保留笔记");
    assert_eq!(
        ok(
            &c,
            "review_set",
            json!({"category":"技巧","starred":true,"query":"保留","course":"11:21"})
        )["total"],
        1
    );
    assert_eq!(
        ok(&c, "review_add", json!({"material":mat,"note":"替换"}))["added"],
        false
    );
    assert_eq!(card(&c, &d, true)["note"], "保留笔记");
    let d = ok(&c, "review_update", args(&d, json!({"action":"trash"})));
    assert_eq!(ok(&c, "review_set", json!({"filter":"trash"}))["total"], 1);
    assert_eq!(ok(&c, "review_practice", json!({}))["total"], 0);
    assert_eq!(
        code(&c, "review_attempt", args(&d, json!({"answer":"回答"}))),
        "IN_TRASH"
    );
    let d = ok(&c, "review_update", args(&d, json!({"action":"restore"})));
    assert_eq!(card(&c, &d, true)["category"], "技巧");
    let d = ok(&c, "review_update", args(&d, json!({"action":"trash"})));
    assert_eq!(
        code(&c, "review_update", args(&d, json!({"action":"purge"}))),
        "PERMANENT_REQUIRED"
    );
    ok(
        &c,
        "review_update",
        args(&d, json!({"action":"purge","permanent":true})),
    );
    assert!(!c.paths.root().join("review-set-v1.json").exists());
}
#[test]
fn logout_locks_the_library_and_relogin_rejects_old_material() {
    let c = Core::demo().unwrap();
    let mut session = c.session().unwrap();
    let old = ok(&c, "mistakes", json!({"course":"11:21"}))[0]["review_material"].clone();
    let a = add(&c, old.clone());
    ok(&c, "logout", json!({}));
    assert_eq!(code(&c, "review_set", json!({})), "LOGIN_REQUIRED");
    session.generation = random_id().unwrap();
    c.paths.put(crate::auth::SESSION, &session).unwrap();
    assert_eq!(card(&c, &a, false)["card_id"], a["card_id"]);
    assert_eq!(
        code(&c, "review_add", json!({"material":old})),
        "STALE_SOURCE"
    );
}
#[test]
fn damaged_or_swapped_files_do_not_get_overwritten() {
    let c = Core::demo().unwrap();
    let second = c.account_core("demo2").unwrap();
    let raw = "review-set-v1.json";
    add(&c, json!({"stem":"只属于账号甲"}));
    let bytes = std::fs::read(c.paths.root().join(raw)).unwrap();
    second.paths.write(raw, &bytes).unwrap();
    assert_eq!(
        code(&c, "review_set", json!({"account_id":"demo2"})),
        "ACCOUNT_CHANGED"
    );
    second.paths.write(raw, b"not valid").unwrap();
    assert_eq!(
        code(
            &c,
            "review_add",
            json!({"account_id":"demo2","material":{"stem":"新题"}})
        ),
        "REVIEW_DATA"
    );
    assert_eq!(
        std::fs::read(second.paths.root().join(raw)).unwrap(),
        b"not valid"
    );
}

#[test]
fn queue_matches_filters_and_never_reveals_notes_or_answer_history() {
    let app = Core::demo().unwrap();
    let card = add(
        &app,
        json!({"kind":"judge","stem":"判断练习","reference":"正确"}),
    );
    let card = rate(&app, &attempt(&app, &card, json!("正确")), "easy");
    let card = rate(&app, &attempt(&app, &card, json!("正确")), "good");
    assert_eq!(card["mastered"], true);
    let b = ok(
        &app,
        "review_add",
        json!({"material":{"stem":"新题","analysis":"隐藏至反馈"},"note":"自用备注","starred":true}),
    );
    for (filter, total) in [
        ("mastered", 1),
        ("new", 1),
        ("learning", 0),
        ("all", 2),
        ("trash", 0),
    ] {
        let items = ok(
            &app,
            "review_practice",
            json!({"filter":filter,"due_only":false}),
        );
        assert_eq!(items["total"], total);
        assert!(!items.to_string().contains("隐藏至反馈"));
        assert!(!items.to_string().contains("自用备注"));
    }
    let due = ok(&app, "review_practice", json!({"starred":true}));
    assert_eq!(due["items"][0]["card_id"], b["card"]["card_id"]);
    assert_eq!(ok(&app, "review_set", json!({"limit":1}))["next_offset"], 1);
}
#[test]
fn answer_release_may_update_the_source_but_keeps_learner_annotations() {
    let app = Core::demo().unwrap();
    let client = Client::connect(&app, false).unwrap();
    let c = client.course("11:21").unwrap();
    let mut raw = json!({"title":"准备回看的题","questions":[{"id":"51","type":3,"stem":"练习一","my_answer":"错",
        "correct_answer":"正确","analysis":"批阅公布后可见。"}]});
    let scoped = app.account_core("primary").unwrap();
    let client = Client::connect(&scoped, false).unwrap();
    client.review_homework(&c, &mut raw, false).unwrap();
    let item = raw["questions"][0]["review_material"].clone();
    assert!(item["reference"].is_null());
    assert_eq!(item["analysis"], "");
    assert!(item["previous"].is_null());
    let added = ok(
        &app,
        "review_add",
        json!({"material":item,"note":"保留","category":"理解"}),
    );
    let first = attempt(&app, &added["card"], json!("正确"));
    assert!(first["correct_now"].is_null());
    client.review_homework(&c, &mut raw, true).unwrap();
    let updated = ok(
        &app,
        "review_add",
        json!({"material":raw["questions"][0]["review_material"]}),
    );
    assert_eq!(updated["updated"], true);
    let fresh = card(&app, &updated["card"], true);
    assert_eq!(fresh["note"], "保留");
    assert_eq!(fresh["category"], "理解");
    assert_eq!(fresh["reference"], "正确");
    assert!(fresh["history"][0]["correct"].is_null());
    assert_eq!(fresh["attempts"], 1);
}
