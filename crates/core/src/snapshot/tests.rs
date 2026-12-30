use super::*;
use crate::Core;
#[test]
fn only_the_intended_account_can_read_and_erase_a_snapshot() {
    let app = Core::demo().unwrap();
    let update = app.call(
        "snapshot_update",
        json!({"sources":["courses","schedule","exams","chapters","homework"],"courses":["11:21"]}),
    );
    assert_eq!(update["ok"], true, "{update}");
    let summary = app.call("snapshot_status", json!({}));
    let rev = &summary["data"]["revision"];
    assert_eq!(summary["data"]["stored"], true);
    assert_eq!(
        app.call("snapshot_status", json!({"account_id":"demo2"}))["data"]["stored"],
        false
    );
    let rows = app.call(
        "snapshot_search",
        json!({"query":"色彩","revision":rev,"limit":1}),
    );
    assert_eq!(rows["data"]["live"], false);
    assert_eq!(rows["data"]["next_offset"], 1);
    let contents = app
        .call("snapshot_search", json!({"limit":100}))
        .to_string();
    for secret in [
        "exam_key",
        "work_id",
        "answer_id",
        "chapter_id",
        "demo-opaque",
    ] {
        assert!(!contents.contains(secret));
    }
    let preview = app.call("snapshot_remove", json!({"all":true,"revision":rev}));
    assert_eq!(preview["data"]["state"], "awaiting_confirmation");
    let confirm = json!({"all":true,"revision":rev,"issued_at":preview["data"]["issued_at"],"confirmation":preview["data"]["confirmation"]});
    let mut stale = confirm.clone();
    stale["issued_at"] = json!(0);
    assert_eq!(app.call("snapshot_remove", stale)["ok"], false);
    assert_eq!(
        app.call("snapshot_remove", confirm.clone())["data"]["state"],
        "removed"
    );
    assert_eq!(app.call("snapshot_remove", confirm)["ok"], false);
    assert_eq!(
        app.call("snapshot_status", json!({}))["data"]["stored"],
        false
    );
}
#[test]
fn explicit_scope_and_redaction() {
    let app = Core::demo().unwrap();
    for args in [
        json!({"sources":[]}),
        json!({"sources":["chapters"]}),
        json!({"sources":["courses","courses"]}),
        json!({"sources":["exams"],"courses":["11:21"]}),
    ] {
        assert_eq!(app.call("snapshot_update", args)["ok"], false);
    }
    assert_eq!(
        safe("https://learn.invalid/?token=key", 80),
        "〔内容已省略〕"
    );
    assert_eq!(safe("签到码：1234", 80), "〔内容已省略〕");
}
