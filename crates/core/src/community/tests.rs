use crate::Core;
use serde_json::{Value, json};
use std::sync::atomic::Ordering::SeqCst;

fn ok(c: &Core, tool: &str, args: Value) -> Value {
    let result = c.call(tool, args);
    assert_eq!(result["ok"], true, "{tool}: {}", result["error"]);
    result["data"].clone()
}
fn denied(c: &Core, tool: &str, args: Value, code: &str) {
    let result = c.call(tool, args);
    assert_eq!(result["ok"], false, "{tool} accepted invalid input");
    assert_eq!(result["error"]["code"], code, "{tool}: {}", result["error"]);
}
fn ticket(preview: &Value) -> Value {
    json!({"ticket":preview["ticket"],"target":preview["target"]})
}
fn topic_input(c: &Core) -> Value {
    let list = ok(c, "group_topics", json!({"group_id":"101"}));
    json!({"group_id":"101","revision":list["revision"],"title":"周末计划","message":"交流《故乡》的第一段。"})
}
fn reply_input(c: &Core) -> Value {
    let post = ok(
        c,
        "group_topic",
        json!({"group_id":"101","topic_id":"7001"}),
    );
    json!({"group_id":"101","topic_id":"7001","revision":post["revision"],"message":"下雨时的自习室很安静。"})
}

#[test]
fn community_joined_discovery_and_scope() {
    let (c, w) = Core::simulated().unwrap();
    let joined = ok(&c, "study_groups", json!({}));
    assert_eq!(joined["total"], 2);
    assert!(!joined.to_string().contains("课程内部讨论"));
    assert!(!joined.to_string().contains("bbsid"));
    assert_eq!(ok(&c, "study_groups", json!({"query":"共读"}))["total"], 1);
    denied(&c, "study_groups", json!({"discover":true}), "BAD_QUERY");
    let public = ok(&c, "study_groups", json!({"discover":true,"query":"摄影"}));
    assert_eq!(public["items"][0]["can_open"], false);
    for id in ["6611", "999", "201"] {
        denied(&c, "group_topics", json!({"group_id":id}), "NOT_JOINED");
    }
    denied(
        &c,
        "group_topics",
        json!({"group_id":"101","account_id":"demo2"}),
        "NOT_JOINED",
    );
    denied(
        &c,
        "group_topic",
        json!({"group_id":"888","topic_id":"7001"}),
        "STALE",
    );
    denied(
        &c,
        "group_topics",
        json!({"group_id":"101","page":0}),
        "INVALID_INPUT",
    );
    denied(
        &c,
        "group_topic",
        json!({"group_id":"101","topic_id":"7001","reply_page":9}),
        "INVALID_INPUT",
    );
    let quiet = ok(&c, "group_topics", json!({"group_id":"888"}));
    assert_eq!(quiet["can_post"], false);
    denied(
        &c,
        "prepare_group_topic",
        json!({"group_id":"888","title":"无权限","message":"不能发送","revision":quiet["revision"]}),
        "OFFICIAL_REQUIRED",
    );
    w.bad_feed.store(true, SeqCst);
    denied(&c, "study_groups", json!({}), "COMMUNITY_UNAVAILABLE");
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn community_note_feed_is_scoped_text_only() {
    let (c, w) = Core::simulated().unwrap();
    let list = ok(&c, "note_feed", json!({"scope":"following","query":"水彩"}));
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert_eq!(list["omitted"], 1);
    let mine = ok(
        &c,
        "note_feed",
        json!({"scope":"mine","account_id":"demo2"}),
    );
    assert_eq!(mine["items"][0]["author"], "沈遥");
    assert!(!mine.to_string().contains("puid"));
    assert_eq!(
        ok(&c, "note_feed", json!({"scope":"all"}))["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    denied(&c, "note_feed", json!({"puid":"101"}), "INVALID_INPUT");
    denied(&c, "note_feed", json!({"page":2}), "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn community_follow_unfollow_recheck_and_cancel() {
    let (c, w) = Core::simulated().unwrap();
    let first = ok(&c, "study_groups", json!({}))["items"][0].clone();
    let args = json!({"group_id":first["id"],"revision":first["revision"],"follow":true});
    let discard = ok(&c, "prepare_group_follow", args.clone());
    ok(&c, "cancel", json!({"ticket":discard["ticket"]}));
    denied(&c, "confirm", ticket(&discard), "NOT_PENDING");
    assert_eq!(w.writes.load(SeqCst), 0);
    let preview = ok(&c, "prepare_group_follow", args.clone());
    let receipt = ok(&c, "confirm", ticket(&preview));
    assert_eq!(receipt["state"], "verified");
    denied(&c, "prepare_group_follow", args, "STALE");
    let fresh = ok(&c, "study_groups", json!({}))["items"][0].clone();
    assert_eq!(fresh["following"], true);
    let off = ok(
        &c,
        "prepare_group_follow",
        json!({"group_id":"101","revision":fresh["revision"],"follow":false}),
    );
    assert_eq!(ok(&c, "confirm", ticket(&off))["verified"], true);
    assert_eq!(
        ok(&c, "study_groups", json!({}))["items"][0]["following"],
        false
    );
    assert_eq!(w.writes.load(SeqCst), 2);
}

#[test]
fn community_post_and_reply_exactly_once() {
    let (c, w) = Core::simulated().unwrap();
    for (name, q) in [
        ("prepare_group_topic", topic_input(&c)),
        ("prepare_group_reply", reply_input(&c)),
    ] {
        let before = w.writes.load(SeqCst);
        let mut invalid = q.clone();
        invalid["message"] = json!("<script>payload</script>");
        denied(&c, name, invalid, "INVALID_TEXT");
        let p = ok(&c, name, q.clone());
        assert_eq!(p["preview"]["message"], q["message"]);
        assert_eq!(w.writes.load(SeqCst), before);
        denied(
            &c,
            "confirm",
            json!({"account_id":"demo2","ticket":p["ticket"],"target":p["target"]}),
            "UNKNOWN_TICKET",
        );
        let r = ok(&c, "confirm", ticket(&p));
        assert_eq!(r["state"], "verified");
        denied(&c, "confirm", ticket(&p), "NOT_PENDING");
        denied(&c, name, q, "ALREADY_SENT");
        assert_eq!(w.writes.load(SeqCst), before + 1);
    }
    let own = ok(&c, "group_topics", json!({"group_id":"101","query":"周末"}));
    assert_eq!(own["items"][0]["title"], "周末计划");
    let post = ok(
        &c,
        "group_topic",
        json!({"group_id":"101","topic_id":"7001"}),
    );
    assert_eq!(post["replies"][0]["mine"], true);
}

#[test]
fn community_stale_and_uncertain_do_not_replay() {
    for operation in ["prepare_group_topic", "prepare_group_reply"] {
        for condition in ["stale", "missing", "timeout"] {
            let (c, w) = Core::simulated().unwrap();
            let q = if operation.ends_with("reply") {
                reply_input(&c)
            } else {
                topic_input(&c)
            };
            let p = ok(&c, operation, q.clone());
            w.change.store(condition == "stale", SeqCst);
            w.timeout.store(condition == "timeout", SeqCst);
            w.unconfirmed.store(condition == "missing", SeqCst);
            denied(
                &c,
                "confirm",
                ticket(&p),
                if condition == "stale" {
                    "STALE"
                } else {
                    "UNCERTAIN"
                },
            );
            denied(&c, "confirm", ticket(&p), "NOT_PENDING");
            assert_eq!(w.writes.load(SeqCst), usize::from(condition != "stale"));
            assert_eq!(c.call(operation, q)["ok"], false);
        }
    }
}
