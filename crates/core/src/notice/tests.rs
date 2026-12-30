use super::*;
use crate::Core;
use std::sync::atomic::Ordering::SeqCst;

fn good(c: &Core, tool: &str, a: Value) -> Value {
    let result = c.call(tool, a);
    assert_eq!(result["ok"], true, "{tool} {result}");
    result["data"].clone()
}
fn first_row(c: &Core) -> Value {
    good(c, "notice_inbox", json!({"limit":1}))["items"][0].clone()
}
fn detail(c: &Core, n: &Value) -> Value {
    good(c, "notice_detail", json!({"notice_key":n["notice_key"]}))
}
fn args(n: &Value, kind: &str) -> Value {
    json!({"notice_key":n["notice_key"],"revision":n["revision"],"action":kind,
        "message":if kind=="reply"{"收到，谢谢老师。"}else{""}})
}
fn execute(c: &Core, p: &Value) -> Value {
    c.call(
        "confirm",
        json!({"ticket":p["ticket"],"target":p["target"]}),
    )
}

#[test]
fn notices_parse_untrusted_content() {
    let raw = json!({"id":4,"title":"<i>新作业</i>","isread":"0",
        "attachment":[{"att_web":{"title":"例题","courseId":17,"url":"secret","examOrWork":"work"}},
        {"att_clouddisk":{"name":"文档.pdf","downloadUrl":"https://mobilelearn.chaoxing.com/activity"}}],
        "content":"<script>leak()</script>正文<img src='https://evil.invalid/file.png'><a href='https://notice.chaoxing.com/pc/notice/delete?id=5'></a>",
        "replyList":[{"puid":2,"id":10,"content":"别人的私密内容"},{"uid":1,"userId":2,"id":11,"content":"混淆账号"}]});
    let n = Notice::from_row("owner", "1", &raw).unwrap();
    assert_eq!(n.view["body"], "正文");
    assert_eq!(n.view["unread"], true);
    assert_eq!(n.view["attachments"][0]["course_id"], "17");
    assert_eq!(n.files.len(), 2);
    assert!(n.files.iter().all(|f| f.link.is_none()));
    assert_eq!(n.view["my_replies"], json!([]));
    assert!(!n.view.to_string().contains("secret"));
    let item = Notice::from_row(
        "owner",
        "1",
        &json!({"title":"通知","content":"内容","attachment":"not json"}),
    )
    .unwrap();
    assert!(item.view["unread"].is_null());
    assert_eq!(item.view["platform_actions"], false);
    assert_eq!(item.view["attachments_incomplete"], true);
    let m = Notice::from_row(
        "owner",
        "1",
        &json!({"title":"通知","isRead":false,"isread":1}),
    )
    .unwrap();
    assert!(m.view["unread"].is_null());
    let paragraphs = Notice::from_row("owner", "1", &json!({"title":"课程通知","content":"第一项<br>第二项\n第三项<p>第四项</p><div hidden>忽略</div>"})).unwrap();
    assert_eq!(paragraphs.view["body"], "第一项\n第二项\n第三项\n第四项");
}

#[test]
fn inbox_paginates_without_losing_an_item_and_rejects_filter_or_account_change() {
    let c = Core::demo().unwrap();
    let mut cursor = json!("");
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..3 {
        let page = good(&c, "notice_inbox", json!({"limit":1,"cursor":cursor}));
        assert_eq!(page["scanned"], 1);
        assert!(seen.insert(string(&page["items"][0]["notice_key"])));
        assert_eq!(page["complete"], i == 2);
        cursor = page["next_cursor"].clone();
        if i == 0 {
            assert_eq!(
                c.call("notice_inbox", json!({"cursor":cursor,"status":"unread"}))["error"]["code"],
                "NOTICE_CHANGED"
            );
            assert_eq!(
                c.call(
                    "notice_inbox",
                    json!({"cursor":cursor,"account_id":"demo2"})
                )["error"]["code"],
                "NOTICE_CHANGED"
            );
        }
    }
    assert!(cursor.is_null());
    for q in [
        json!({"sender":"沈","attachment":"work"}),
        json!({"keyword":"材料清单"}),
        json!({"status":"read","keyword":"复习"}),
        json!({"status":"awaiting_receipt"}),
    ] {
        let r = good(&c, "notice_inbox", q);
        assert_eq!(r["items"].as_array().unwrap().len(), 1);
    }
    assert_eq!(
        good(&c, "notices", json!({"unread":true}))
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        c.call("notice_inbox", json!({"from_day":"2026-02-30"}))["error"]["code"],
        "BAD_DATE"
    );
    assert_eq!(c.call("notice_inbox", json!({"limit":101}))["ok"], false);
    assert_eq!(
        c.call("notice_inbox", json!({"cursor":"trash"}))["ok"],
        false
    );
}

#[test]
fn inbox_local_flags_updates_and_reminders_are_scoped_and_redacted() {
    let (c, w) = Core::simulated().unwrap();
    let n = first_row(&c);
    let key = &n["notice_key"];
    assert_eq!(good(&c, "notice_updates", json!({}))["baseline"], true);
    for mark in ["star", "read"] {
        let data = good(&c, "notice_local", json!({"notice_key":key,"mark":mark}));
        assert_eq!(data["platform_changed"], false);
    }
    let detail = detail(&c, &n);
    assert_eq!(detail["unread"], true);
    assert_eq!(detail["local"]["read"], true);
    assert_eq!(detail["local"]["starred"], true);
    let later = now() + 3600;
    good(
        &c,
        "notice_local",
        json!({"notice_key":key,"mark":"remind","remind_at":later}),
    );
    let mut data: Value = c.paths.get("notice-state.json").unwrap().unwrap();
    for raw in ["写生课", "林老师", "301，请", "写生材料", "downloadUrl"] {
        assert!(!data.to_string().contains(raw));
    }
    data["flags"][string(key)]["remind_at"] = json!(now() - 1);
    c.paths.put("notice-state.json", &data).unwrap();
    assert_eq!(good(&c, "notice_reminders", json!({}))["summary"]["due"], 1);
    assert_eq!(
        good(&c, "notice_reminders", json!({"account_id":"demo2"}))["summary"]["due"],
        0
    );
    assert_eq!(
        c.call(
            "notice_detail",
            json!({"account_id":"demo2","notice_key":key})
        )["error"]["code"],
        "NOTICE_MISSING"
    );
    assert_eq!(
        good(&c, "notice_inbox", json!({"status":"due"}))["items"][0]["notice_key"],
        *key
    );
    good(
        &c,
        "notice_local",
        json!({"notice_key":key,"mark":"dismiss"}),
    );
    assert_eq!(good(&c, "notice_reminders", json!({}))["summary"]["due"], 0);
    w.change.store(true, SeqCst);
    let changes = good(&c, "notice_updates", json!({}));
    assert_eq!(changes["items"][0]["change"], "updated");
    assert_eq!(good(&c, "notice_updates", json!({}))["items"], json!([]));
    assert_eq!(w.writes.load(SeqCst), 0);
    good(&c, "logout", json!({}));
    assert!(!c.paths.root().join("notice-state.json").exists());
}

#[test]
fn preview_is_read_only_and_actions_verify_once() {
    for action in ["read", "receipt", "reply"] {
        let (c, w) = Core::simulated().unwrap();
        let n = first_row(&c);
        let p = good(&c, "prepare_notice", args(&n, action));
        assert_eq!(p["preview"]["may_mark_read"], true);
        assert_eq!(detail(&c, &n)["unread"], true);
        assert_eq!(w.writes.load(SeqCst), 0);
        let result = execute(&c, &p);
        assert_eq!(result["data"]["verified"], true, "{result}");
        let updated = detail(&c, &n);
        assert_eq!(updated["unread"], false);
        if action == "receipt" {
            assert_eq!(updated["receipt_confirmed"], true);
        }
        if action == "reply" {
            assert_eq!(updated["my_replies"][0]["body"], "收到，谢谢老师。");
        }
        assert_eq!(execute(&c, &p)["error"]["code"], "NOT_PENDING");
        assert_eq!(c.call("prepare_notice", args(&n, action))["ok"], false);
        assert_eq!(w.writes.load(SeqCst), 1);
        let history = good(&c, "actions", json!({}));
        assert!(!history.to_string().contains("收到，谢谢老师。"));
    }
}
#[test]
fn edit_after_preview_and_unknown_receipts_never_resend() {
    let (c, w) = Core::simulated().unwrap();
    let n = first_row(&c);
    let p = good(&c, "prepare_notice", args(&n, "reply"));
    w.change.store(true, SeqCst);
    assert_eq!(execute(&c, &p)["error"]["code"], "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
    for accepted in [true, false] {
        let (c, w) = Core::simulated().unwrap();
        let n = first_row(&c);
        let p = good(&c, "prepare_notice", args(&n, "reply"));
        w.unconfirmed.store(!accepted, SeqCst);
        w.timeout.store(true, SeqCst);
        let result = execute(&c, &p);
        assert_eq!(result["data"]["verified"], accepted, "{result}");
        if !accepted {
            assert_eq!(result["error"]["code"], "UNCERTAIN");
            assert_eq!(
                c.call("prepare_notice", args(&n, "reply"))["error"]["code"],
                "CHECK_PREVIOUS"
            );
        }
        assert_eq!(w.writes.load(SeqCst), 1);
    }
}
#[test]
fn attachment_from_selected_notice_only_and_course_results() {
    let (c, w) = Core::simulated().unwrap();
    let n = first_row(&c);
    let q = json!({"notice_key":n["notice_key"],"revision":n["revision"],"ref":"a1"});
    let a = good(&c, "notice_file", q.clone());
    let b = good(&c, "notice_file", q.clone());
    assert_ne!(a["path"], b["path"]);
    assert_eq!(a["bytes"], n["attachments"][0]["bytes"]);
    assert_eq!(detail(&c, &n)["unread"], true);
    let other = good(&c, "notice_inbox", json!({"attachment":"work"}))["items"][0].clone();
    assert_eq!(
        c.call(
            "notice_file",
            json!({"notice_key":other["notice_key"],"revision":other["revision"],"ref":"a1"})
        )["error"]["code"],
        "NO_DOWNLOAD"
    );
    w.change.store(true, SeqCst);
    assert_eq!(c.call("notice_file", q)["error"]["code"], "STALE");
    let page = good(&c, "course_bulletins", json!({"limit":2,"keyword":"小组"}));
    assert_eq!(page["next_offset"], 2);
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    let single = good(&c, "announcements", json!({"course":"11:21"}));
    assert_eq!(single[0]["label"], "课程公告");
    assert_eq!(single[0]["content"], page["items"][0]["content"]);
    assert_eq!(w.writes.load(SeqCst), 0);
}
