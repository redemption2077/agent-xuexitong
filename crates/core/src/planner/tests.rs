//! Synthetic end-to-end protocol and file tests. All writes use the demo's private directories.
use super::*;
use crate::Core;

fn call(c: &Core, name: &str, args: Value) -> Value {
    let result = c.call(name, args);
    assert_eq!(result["ok"], true, "{name} {result}");
    result["data"].clone()
}
fn error(c: &Core, name: &str, args: Value, code: &str) {
    let result = c.call(name, args);
    assert_eq!(result["error"]["code"], code, "{name} {result}");
}
fn save(c: &Core, event: Value) -> Value {
    call(c, "planner_save", json!({"event":event}))["items"][0].clone()
}
fn view(c: &Core) -> Value {
    call(c, "planner_events", json!({}))
}
fn mark(c: &Core, row: &Value, action: &str) -> Value {
    call(
        c,
        "planner_mark",
        json!({"id":row["id"],"revision":row["revision"],"action":action}),
    )["item"]
        .clone()
}
fn ics(body: &str) -> String {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}\r\nEND:VCALENDAR\r\n")
}
fn preview(c: &Core, text: &str) -> Value {
    call(c, "planner_import", json!({"calendar":{"text":text}}))
}
fn approval(text: &str, p: &Value) -> Value {
    json!({"calendar":{"text":text},"target":p["target"],"issued_at":p["issued_at"]})
}
fn inline(r: &Value) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let bytes = r["chunks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|v| STANDARD.decode(v.as_str().unwrap()).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(r["bytes"], bytes.len());
    String::from_utf8(bytes).unwrap()
}

#[test]
fn source_aggregation_respects_beijing_time_undated_work_and_course_filtering() {
    let (c, w) = Core::simulated().unwrap();
    let today = beijing().date();
    let tomorrow = today + Duration::DAY;
    let local = save(
        &c,
        json!({"title":"演示点名","course":"11:21","start":format!("{today}T08:15"),"end":format!("{today}T08:30")}),
    );
    let day = call(
        &c,
        "agenda",
        json!({"from":today.to_string(),"to":tomorrow.to_string()}),
    );
    assert_eq!(day["timezone"], "Asia/Shanghai");
    assert_eq!(day["counts"]["lesson"], 3);
    assert_eq!(day["counts"]["exam"], 1);
    assert_eq!(day["counts"]["homework"], 2);
    assert!(day["counts"]["activity"].as_i64().unwrap() > 0);
    assert_eq!(day["counts"]["local"], 1);
    assert_eq!(day["undated"][0]["work_id"], "81");
    assert_eq!(day["complete"], false);
    let events = day["items"].as_array().unwrap();
    assert!(
        events
            .windows(2)
            .all(|rows| rows[0]["start"].as_str() <= rows[1]["start"].as_str())
    );
    let lesson = events
        .iter()
        .find(|r| r["source"] == "lesson" && r["course"] == "11:21")
        .unwrap();
    assert_eq!(lesson["start"], format!("{today}T08:15:00"));
    assert_eq!(lesson["end"], format!("{today}T10:00:00"));
    assert!(
        day["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|edge| edge["type"] == "overlap"
                && [edge["left"].clone(), edge["right"].clone()].contains(&local["id"]))
    );
    assert!(
        events
            .iter()
            .any(|e| e["source"] == "exam" && e["timing"] == "window")
    );
    let selected = call(
        &c,
        "agenda",
        json!({"course":"11:21","from":today.to_string(),"to":tomorrow.to_string()}),
    );
    assert!(
        selected["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["course"] == "11:21")
    );
    assert!(!day.to_string().contains("demo-opaque"));
    assert_eq!(w.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn partial_sources_and_next_page_are_visible() {
    let (c, w) = Core::simulated().unwrap();
    w.classroom
        .partial
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let r = call(&c, "agenda", json!({"sources":["activity"],"limit":2}));
    assert_eq!(r["next_offset"], 2);
    assert_eq!(r["complete"], false);
    assert_eq!(r["errors"][0]["course"], "12:22");
    assert!(!r["items"].as_array().unwrap().is_empty());
    let r = call(
        &c,
        "agenda",
        json!({"sources":["lesson"],"from":"2024-01-01","to":"2024-01-02"}),
    );
    assert_eq!(r["errors"][0]["reason"], "OUTSIDE_TERM");
    assert_eq!(r["complete"], false);
    assert_eq!(r["items"], json!([]));
    error(
        &c,
        "agenda",
        json!({"from":"2025-01-01","to":"2025-12-30"}),
        "BAD_RANGE",
    );
    error(
        &c,
        "agenda",
        json!({"sources":["exam","exam"]}),
        "INVALID_INPUT",
    );
    error(&c, "agenda", json!({"course":"同名课"}), "BAD_COURSE");
    error(&c, "agenda", json!({"sources":["shell"]}), "INVALID_INPUT");
}

#[test]
fn local_mutations_check_revision_owner_and_title_without_network() {
    let (c, w) = Core::simulated().unwrap();
    w.wrong_id.store(true, std::sync::atomic::Ordering::SeqCst);
    let event = json!({"title":"读书会","start":"2028-02-29T12:00","location":"图书馆"});
    let row = save(&c, event.clone());
    assert_eq!(row["source"], "local");
    assert_eq!(view(&c)["items"][0], {
        let mut expected = row.clone();
        expected["conflict_count"] = json!(0);
        expected
    });
    error(&c, "planner_save", json!({"event":event}), "DUPLICATE");
    let mut update = json!({"event":event,"id":row["id"],"revision":row["revision"]});
    update["event"]["title"] = json!("新读书会");
    let changed = call(&c, "planner_save", update.clone())["items"][0].clone();
    assert_ne!(row["revision"], changed["revision"]);
    error(&c, "planner_save", update, "STALE");
    let mut remove = json!({"title":"其他事项","id":row["id"],"revision":changed["revision"]});
    error(&c, "planner_remove", remove.clone(), "TARGET_CHANGED");
    let second = c.account_core("demo2").unwrap();
    assert_eq!(view(&second)["items"], json!([]));
    std::fs::copy(c.paths.root().join(FILE), second.paths.root().join(FILE)).unwrap();
    error(&second, "planner_events", json!({}), "ACCOUNT_CHANGED");
    remove["title"] = changed["title"].clone();
    call(&c, "planner_remove", remove);
    assert!(!c.paths.root().join(FILE).exists());
    assert_eq!(w.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn malformed_dates_missing_times_or_sensitive_content_do_not_create_records() {
    let c = Core::demo().unwrap();
    for start in [
        "2027-02-29T08:00",
        "2027-11-01T25:00",
        "2027-02-01T00:61",
        "日期错误12:00",
        "2027-01-01T12:00Z",
    ] {
        error(
            &c,
            "planner_save",
            json!({"event":{"start":start,"title":"日程"}}),
            "BAD_DATE",
        );
    }
    for event in [
        json!({"title":"  ","start":"2027-01-01T12:00"}),
        json!({"title":"\u{001b}[31m","start":"2027-01-01T12:00"}),
        json!({"title":"同日","start":"2027-01-01","end":"2027-01-01","all_day":true}),
        json!({"title":"待办","kind":"todo","reminder_minutes":2}),
        json!({"title":"课程","kind":"lesson","start":"2027-01-01T12:00"}),
        json!({"title":"课程","start":"2027-01-01T12:00","notes":"cookie=hidden"}),
        json!({"title":"课程","start":"2027-01-01T12:00","reminder_minutes":43201}),
        json!({"title":"课程","start":"2027-01-01T12:00","course":"1:2:3"}),
        json!({"title":"课程","start":"2027-01-01T12:00","account_id":"demo2"}),
    ] {
        assert_eq!(c.call("planner_save", json!({"event":event}))["ok"], false);
    }
    assert!(!c.paths.root().join(FILE).exists());
}

#[test]
fn editable_weekly_lessons_and_half_open_conflicts() {
    let c = Core::demo().unwrap();
    let r = call(
        &c,
        "planner_save",
        json!({"repeat_count":3,"interval_weeks":2,
        "event":{"kind":"lesson","title":"双周课","start":"2028-02-15T09:00","end":"2028-02-15T10:00"}}),
    );
    assert_eq!(r["items"][1]["start"], "2028-02-29T09:00:00");
    assert_eq!(r["items"][2]["start"], "2028-03-14T09:00:00");
    save(
        &c,
        json!({"title":"相邻","start":"2028-02-29T10:00","end":"2028-02-29T11:00"}),
    );
    save(
        &c,
        json!({"title":"不占用","start":"2028-02-29T08:00","end":"2028-02-29T12:00","transparent":true}),
    );
    assert_eq!(view(&c)["conflict_count"], 0);
    let due = save(
        &c,
        json!({"title":"截止","kind":"todo","start":"2028-02-29T09:00"}),
    );
    assert_eq!(view(&c)["conflicts"][0]["type"], "deadline");
    assert_eq!(view(&c)["conflict_count"], 1);
    mark(&c, &due, "done");
    assert_eq!(view(&c)["conflict_count"], 0);
    save(
        &c,
        json!({"title":"通宵讨论","start":"2028-02-28T23:30","end":"2028-02-29T01:00"}),
    );
    save(
        &c,
        json!({"title":"全天","all_day":true,"start":"2028-02-28"}),
    );
    let day = call(
        &c,
        "planner_events",
        json!({"from":"2028-02-29","to":"2028-02-29","include_done":false}),
    );
    assert_eq!(day["items"].as_array().unwrap().len(), 4);
    assert_eq!(day["items"][0]["title"], "通宵讨论");
}

#[test]
fn reminders_can_be_snoozed_dismissed_or_completed() {
    let c = Core::demo().unwrap();
    let t = current();
    let event = save(
        &c,
        json!({"title":"即将开始","start":iso(t+Duration::minutes(5)),"reminder_minutes":10}),
    );
    let check = || call(&c, "planner_reminders", json!({}));
    assert_eq!(check()["due_count"], 1);
    let done = mark(&c, &event, "done");
    assert_eq!(check()["due_count"], 0);
    let active = mark(&c, &done, "reopen");
    let snooze = mark(&c, &active, "snooze");
    assert_eq!(check()["due_count"], 0);
    assert_eq!(check()["upcoming_count"], 1);
    assert_eq!(check()["upcoming"][0]["id"], snooze["id"]);
    let dismissed = mark(&c, &snooze, "dismiss");
    assert!(dismissed["remind_at"].is_null());
    assert_eq!(check()["upcoming_count"], 0);
    let restored = mark(&c, &dismissed, "restore");
    assert_eq!(restored["remind_at"], event["remind_at"]);
    save(&c, json!({"title":"无日期待办","kind":"todo"}));
    assert_eq!(view(&c)["undated"][0]["title"], "无日期待办");
}

#[test]
fn import_requires_an_unchanged_preview_and_never_replaces_an_edited_item() {
    let c = Core::demo().unwrap();
    let text = ics(
        "BEGIN:VEVENT\r\nUID:item@example.invalid\r\nSUMMARY:跨日课程\r\nDTSTART:20280101T180000Z\r\nDURATION:PT2H\r\nEND:VEVENT",
    );
    let p = preview(&c, &text);
    assert_eq!(p["state"], "preview");
    assert_eq!(p["items"][0]["start"], "2028-01-02T02:00:00");
    assert_eq!(p["items"][0]["end"], "2028-01-02T04:00:00");
    assert!(view(&c)["items"].as_array().unwrap().is_empty());
    error(
        &c,
        "planner_import",
        approval(&text.replace("跨日", "变更"), &p),
        "STALE",
    );
    error(
        &c.account_core("demo2").unwrap(),
        "planner_import",
        approval(&text, &p),
        "STALE",
    );
    let mut old = approval(&text, &p);
    old["issued_at"] = json!(now() - 700);
    error(&c, "planner_import", old, "STALE");
    call(&c, "planner_import", approval(&text, &p));
    error(&c, "planner_import", approval(&text, &p), "STALE");
    let r = preview(&c, &text);
    assert_eq!(r["state"], "nothing");
    assert_eq!(r["duplicates"], 1);
    assert_eq!(preview(&c, &text.replace("跨日", "变更"))["changed"], 1);
    assert_eq!(view(&c)["items"][0]["title"], "跨日课程");
}

#[test]
fn recurring_ics_uses_local_weekdays_exclusions_and_display_alarms() {
    let c = Core::demo().unwrap();
    let p = preview(
        &c,
        &ics("BEGIN:VEVENT
UID:group-a
SUMMARY:水彩\\, 构
 图
DTSTART;TZID=Asia/Shanghai:20280103T083000
DTEND;TZID=Asia/Shanghai:20280103T093000
RRULE:FREQ=WEEKLY;COUNT=5;INTERVAL=2;BYDAY=MO,WE
EXDATE;TZID=Asia/Shanghai:20280105T083000
BEGIN:VALARM
ACTION:DISPLAY
TRIGGER:-PT15M
END:VALARM
END:VEVENT
BEGIN:VEVENT
SUMMARY:假期
DTSTART;VALUE=DATE:20280115
DTEND;VALUE=DATE:20280117
END:VEVENT
BEGIN:VTODO
SUMMARY:交报告
DUE:20280118T080000
END:VTODO"),
    );
    assert_eq!(p["count"], 6, "{p}");
    assert_eq!(p["items"][0]["title"], "水彩, 构图");
    assert_eq!(p["items"][0]["reminder_minutes"], 15);
    assert_eq!(p["items"][1]["start"], "2028-01-17T08:30:00");
    assert_eq!(p["items"][3]["start"], "2028-01-31T08:30:00");
    assert_eq!(p["items"][4]["all_day"], true);
    assert_eq!(p["items"][5]["kind"], "todo");
}

#[test]
fn reject_invitation_methods_and_unbounded_repeat_and_never_fetch_links() {
    let (c, w) = Core::simulated().unwrap();
    let p = preview(
        &c,
        &ics("BEGIN:VEVENT
SUMMARY:校历
DTSTART:20270101T000000
URL:https://invalid.invalid/?token=hidden
ATTACH;VALUE=URI:https://invalid.invalid/data
BEGIN:VALARM
ACTION:EMAIL
ATTENDEE:mailto:unknown@invalid.invalid
TRIGGER:-PT1H
END:VALARM
END:VEVENT
BEGIN:VEVENT
SUMMARY:未知时区
DTSTART;TZID=America/Chicago:20270101T000000
END:VEVENT
BEGIN:VEVENT
SUMMARY:无限
DTSTART:20270101T000000
RRULE:FREQ=DAILY
END:VEVENT"),
    );
    assert_eq!(p["count"], 1);
    assert_eq!(p["skipped"], 2);
    assert_eq!(p["ignored"], 3);
    assert!(p["items"][0]["reminder_minutes"].is_null());
    assert!(!p.to_string().contains("invalid.invalid"));
    for input in [
        "BEGIN:VCALENDAR".into(),
        ics("METHOD:REQUEST\nBEGIN:VEVENT\nSUMMARY:X\nEND:VEVENT"),
        ics(
            "BEGIN:VEVENT\nSUMMARY:X\nDTSTART:20270101T000000\nRRULE:FREQ=DAILY;COUNT=600\nEND:VEVENT",
        ),
    ] {
        assert_eq!(
            c.call("planner_import", json!({"calendar":{"text":input}}))["ok"],
            false
        );
    }
    assert_eq!(w.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn exported_ics_round_trips_and_protects_lines_and_files() {
    let c = Core::demo().unwrap();
    let title = "报告；演示".repeat(14);
    save(
        &c,
        json!({"title":title,"start":"2028-02-29T09:00","end":"2028-02-29T10:00","course":"11:21",
        "location":"A, B; C","notes":"一行\nEND:VEVENT\nBEGIN:VEVENT\n末尾","reminder_minutes":20}),
    );
    save(&c, json!({"kind":"todo","title":"记得带书"}));
    let result = call(&c, "planner_export", json!({"inline":true}));
    let text = inline(&result);
    assert!(text.lines().all(|line| line.len() <= 75));
    assert_eq!(text.matches("\r\nEND:VEVENT\r\n").count(), 1);
    assert!(text.contains("DTSTART:20280229T010000Z"));
    assert!(text.contains("TRIGGER:-PT20M"));
    assert_eq!(preview(&c, &text)["duplicates"], 2);
    let other = c.account_core("demo2").unwrap();
    let parsed = preview(&other, &text);
    assert_eq!(parsed["count"], 2);
    assert_eq!(parsed["items"][0]["location"], "A, B; C");
    assert_eq!(parsed["items"][0]["title"], title);
    assert_eq!(parsed["items"][1]["kind"], "todo");
    let a = call(&c, "planner_export", json!({}));
    let b = call(&c, "planner_export", json!({}));
    assert_ne!(a["path"], b["path"]);
    assert_eq!(a["events"], 2);
    assert_eq!(a["state"], "ready");
    assert_ne!(a["offline_id"], b["offline_id"]);
    assert!(a["name"].as_str().unwrap().ends_with(".ics"));
    let week = call(&c, "export_calendar", json!({}));
    assert_eq!(week["state"], "ready");
    assert!(week["offline_id"].is_string());
    assert_eq!(
        call(&c, "offline_files", json!({"query":".ics"}))["total"],
        3
    );
    let exported = call(
        &c,
        "export_agenda",
        json!({"sources":["lesson"],"alarm_minutes":30,"inline":true}),
    );
    assert!(inline(&exported).contains("TRIGGER:-PT30M"));
}

#[test]
fn alarm_projection_exposes_only_authorized_future_slots_and_rotates_on_relogin() {
    let (c, w) = Core::simulated().unwrap();
    let starts = current() + Duration::hours(2);
    for title in ["私人标题甲", "私人标题乙"] {
        save(
            &c,
            json!({"title":title,"start":iso(starts),"reminder_minutes":10,"location":"私人地点"}),
        );
    }
    save(
        &c,
        json!({"title":"范围外","start":iso(starts+Duration::days(10)),"reminder_minutes":0}),
    );
    let notice = call(&c, "notice_inbox", json!({"limit":1}))["items"][0].clone();
    let soon = now() + 120;
    call(
        &c,
        "notice_local",
        json!({"notice_key":notice["notice_key"],"mark":"remind","remind_at":soon}),
    );
    // Make all platform identity probes fail to prove scheduling is fully local.
    w.wrong_id.store(true, std::sync::atomic::Ordering::SeqCst);
    let all = call(&c, "planner_alerts", json!({}));
    assert_eq!(all["total"], 2);
    assert_eq!(all["items"][0], json!({"kind":"notice","at":soon}));
    assert_eq!(
        all["items"][1],
        json!({"kind":"planner","at":(starts-Duration::minutes(10)).assume_offset(china()).unix_timestamp()})
    );
    for s in [
        "私人",
        "林澈",
        "写生课",
        "地点",
        "notice_key",
        "name",
        "title",
    ] {
        assert!(!all.to_string().contains(s));
    }
    let no_notices = call(&c, "planner_alerts", json!({"notices":false}));
    assert_eq!(no_notices["total"], 1);
    let other = call(&c, "planner_alerts", json!({"account_id":"demo2"}));
    assert_eq!(other["items"], json!([]));
    assert_ne!(all["scope_id"], other["scope_id"]);
    let profile = c.account_core("primary").unwrap();
    let mut session = profile.session().unwrap();
    session.generation = random_id().unwrap();
    profile.paths.put(crate::auth::SESSION, &session).unwrap();
    assert_ne!(
        call(&c, "planner_alerts", json!({}))["scope_id"],
        all["scope_id"]
    );
    assert_eq!(w.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn alarm_projection_caps_bulk_imports_and_excludes_dismissed_slots() {
    let c = Core::demo().unwrap();
    let start = current() + Duration::hours(1);
    let mut rows = vec![];
    for n in 0..35 {
        rows.push(save(&c,json!({"title":format!("事项 {n}"),"start":iso(start+Duration::minutes(n)),"reminder_minutes":0})));
    }
    let data = call(&c, "planner_alerts", json!({}));
    assert_eq!(data["complete"], false);
    assert_eq!(data["total"], 35);
    assert_eq!(data["items"].as_array().unwrap().len(), 32);
    mark(&c, &rows[0], "dismiss");
    mark(&c, &rows[1], "done");
    let next = call(&c, "planner_alerts", json!({}));
    assert_eq!(next["items"][0], data["items"][2]);
    assert_eq!(next["total"], 33);
}
