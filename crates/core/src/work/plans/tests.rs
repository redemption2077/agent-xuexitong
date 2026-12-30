use super::*;
use crate::Core;
fn ok(c: &Core, name: &str, args: Value) -> Value {
    let result = c.call(name, args);
    assert_eq!(result["ok"], true, "{name} {result}");
    result["data"].clone()
}
#[test]
fn standard_and_plan_lists_do_not_imply_qualification() {
    let (c, w) = Core::simulated().unwrap();
    let all = ok(&c, "study_plans", json!({"course":"11:21"}));
    assert_eq!(all["items"][0]["finished_count"], 1);
    assert_eq!(all["items"][1]["all_items_finished"], true);
    assert_eq!(all["items"][1]["qualification"], "未达标");
    let d = ok(&c, "study_plans", json!({"course":"11:21","task_id":"71"}));
    assert_eq!(d["items"][1]["description"], "提交一则观察记录。");
    assert_eq!(d["items"][1]["ends"], "2027-01-12 21:30");
    assert_eq!(d["complete"], true);
    for secret in [
        "local-only-plan",
        "encryTaskUserId",
        "_external",
        "puid",
        "hidden",
    ] {
        assert!(!d.to_string().contains(secret));
    }
    let second = ok(&c, "study_plans", json!({"course":"11:21","task_id":"72"}));
    assert_eq!(second["items"][0]["kind"], "homework");
    assert_eq!(second["items"][0]["finished"], true);
    let target = json!({"course":"11:21","task_id":"71","ref":d["items"][0]["ref"]});
    let chapter = ok(&c, "study_plan_chapter", target.clone());
    assert_eq!(chapter["chapter"]["chapter_id"], "101");
    for (field, value) in [
        ("course", "12:22"),
        ("account_id", "demo2"),
        ("task_id", "72"),
        ("ref", "fake"),
    ] {
        let mut changed = target.clone();
        changed[field] = json!(value);
        assert_eq!(c.call("study_plan_chapter", changed)["ok"], false);
    }
    assert_eq!(w.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
}
#[test]
fn task_locator_and_cross_course_rows_must_be_unambiguous() {
    let c = Course {
        key: "11:21".into(),
        id: "11".into(),
        class: "21".into(),
        cpi: "300".into(),
        name: "课".into(),
        teacher: String::new(),
    };
    let task = json!({"id":71,"name":"任务","planCount":1,"planFinishCount":1});
    assert!(list(&json!({"result":1,"data":[task,task]}), &c, "101").is_err());
    for (field, value) in [
        ("moocClassId", 22),
        ("courseId", 12),
        ("puid", 999),
        ("planFinishCount", 2),
    ] {
        let mut t = task.clone();
        t[field] = json!(value);
        assert!(list(&json!({"result":1,"data":[t]}), &c, "101").is_err());
    }
    for url in [
        "https://mooc1.chaoxing.com/fake",
        "https://task.chaoxing.com/a?taskId=72",
        "https://task.chaoxing.com/a?moocClassId=22",
        "https://task.chaoxing.com/a?taskId=71&taskId=72",
    ] {
        assert!(check_target(&Url::parse(url).unwrap(), &c, "71").is_err());
    }
    assert!(page_locator("<div>const eTaskUserId='invented';</div>").is_err());
    assert!(
        page_locator(
            "<script>const eTaskUserId='a';</script><script>const eTaskUserId='b';</script>"
        )
        .is_err()
    );
}
