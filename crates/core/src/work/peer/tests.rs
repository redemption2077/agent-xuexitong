use super::*;
use crate::Core;
use std::sync::atomic::Ordering::SeqCst;
fn call(c: &Core, name: &str, args: Value) -> Value {
    let response = c.call(name, args);
    assert_eq!(response["ok"], true, "{name} {response}");
    response["data"].clone()
}
fn selected(c: &Core, n: usize) -> (Value, Value) {
    let mut args = json!({"course":"11:21","work_id":"95"});
    let list = call(c, "peer_reviews", args.clone());
    assert_eq!(list["complete"], true, "{list}");
    assert!(!list.to_string().contains("同学姓名"));
    args["review_ref"] = list["items"][n]["review_ref"].clone();
    let paper = call(c, "peer_review", args.clone());
    for private in [
        "同学姓名",
        "workAnswerId",
        "evaluationId",
        "recordId",
        "evalMark",
        "mooc1-api",
    ] {
        assert!(!paper.to_string().contains(private), "{private}");
    }
    (args, paper)
}
fn input(c: &Core, n: usize) -> Value {
    let (mut args, paper) = selected(c, n);
    assert_eq!(paper["writable"], true, "{paper}");
    args["revision"] = paper["revision"].clone();
    args["scores"] = if n == 0 { json!([83]) } else { json!([50, 35]) };
    args["comments"] = if n == 0 {
        json!(["写出了远山和树叶的冷暖关系。"])
    } else {
        json!(["对比明确。", "补充了明度变化。"])
    };
    args
}
fn ticket(plan: &Value) -> Value {
    json!({"ticket":plan["ticket"],"target":plan["target"]})
}

#[test]
fn individual_evaluations_are_scoped_and_require_exact_confirmation() {
    let (c, w) = Core::simulated().unwrap();
    for n in 0..2 {
        let q = input(&c, n);
        let p = call(&c, "prepare_peer_review", q.clone());
        assert!(!p.to_string().contains("远山是青蓝色"));
        assert_eq!(w.writes.load(SeqCst), n);
        let done = call(&c, "confirm", ticket(&p));
        assert_eq!(done["evaluation_matched"], true);
        assert_eq!(
            c.call("confirm", ticket(&p))["error"]["code"],
            "NOT_PENDING"
        );
        let (_, paper) = selected(&c, n);
        assert_eq!(paper["writable"], false);
        assert_eq!(paper["status"], "已评");
        assert_eq!(paper["criteria"][0]["my_comment"], q["comments"][0]);
        assert_eq!(c.call("prepare_peer_review", q)["ok"], false);
    }
    assert_eq!(w.writes.load(SeqCst), 2);
    let logs = call(&c, "actions", json!({})).to_string();
    assert!(!logs.contains("远山") && !logs.contains("明度变化"));
}
#[test]
fn malformed_and_stale_evaluations_never_reach_the_platform() {
    let (c, w) = Core::simulated().unwrap();
    let q = input(&c, 1);
    for (key, value) in [
        ("scores", json!([35])),
        ("scores", json!([61, 1])),
        ("scores", json!([59.9, 30])),
        ("comments", json!(["", "第二问"])),
        ("comments", json!(["<p>不允许</p>", "第二问"])),
        ("account_id", json!("demo2")),
        ("work_id", json!("81")),
        ("course", json!("12:22")),
    ] {
        let mut other = q.clone();
        other[key] = value;
        assert_eq!(c.call("prepare_peer_review", other)["ok"], false);
    }
    let p = call(&c, "prepare_peer_review", q);
    w.change.store(true, SeqCst);
    assert_eq!(c.call("confirm", ticket(&p))["error"]["code"], "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn a_success_message_without_a_matching_peer_record_does_not_count() {
    let (c, w) = Core::simulated().unwrap();
    let q = input(&c, 0);
    let p = call(&c, "prepare_peer_review", q.clone());
    w.unconfirmed.store(true, SeqCst);
    assert_eq!(c.call("confirm", ticket(&p))["error"]["code"], "UNCERTAIN");
    assert_eq!(
        c.call("prepare_peer_review", q)["error"]["code"],
        "CHECK_PREVIOUS"
    );
    assert_eq!(w.writes.load(SeqCst), 1);
}
