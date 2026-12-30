use super::*;
use time::Month;

fn today() -> Date {
    Date::from_calendar_date(2026, Month::December, 30).unwrap()
}

#[test]
fn audit_ranges_independent_deadlines_and_second_precision() {
    for (raw, want, inferred) in [
        (
            "作答时间：2026-12-29 08:00:00 至 2026-12-31 20:00:00",
            "2026-12-31T20:00:00",
            false,
        ),
        ("截止时间：2026-12-31 20:00", "2026-12-31T20:00:00", false),
        (
            "截止时间: 2026/12/31 08:05:59",
            "2026-12-31T08:05:59",
            false,
        ),
        (
            "提交截止时间：2026年12月31日 9：05：09。",
            "2026-12-31T09:05:09",
            false,
        ),
        ("截止日期 2026.12.31，20:00", "2026-12-31T20:00:00", false),
        (
            "截止时间: 2026-12-31T23:59:59",
            "2026-12-31T23:59:59",
            false,
        ),
        (
            "作答时间: 12-29 8:00～1-2 10:01:02",
            "2027-01-02T10:01:02",
            true,
        ),
        (
            "作答时间：12月29日 08:00 — 1月2日 10:01",
            "2027-01-02T10:01:00",
            true,
        ),
        (
            "<span>作答时间：</span>2026/12/29 8:00:10&nbsp;到&nbsp;2026/12/31 20:00",
            "2026-12-31T20:00:00",
            false,
        ),
        ("截止时间: 01/02 18:00", "2027-01-02T18:00:00", true),
        (
            "截至时间：2026年12月31日20时05分13秒",
            "2026-12-31T20:05:13",
            false,
        ),
        (
            "作答时间：2026/12/29 8:05 - 2026/12/31 10:00.",
            "2026-12-31T10:00:00",
            false,
        ),
        (
            "作答时间：2026-12-29 08:00:00~2026-12-31 10:00:00 截止时间: 2026-12-31 10:00",
            "2026-12-31T10:00:00",
            false,
        ),
    ] {
        let d = detail(raw);
        let (t, guessed) = due_time(&string(&d["deadline"]), today());
        assert_eq!(t.map(iso).as_deref(), Some(want), "{raw}: {d}");
        assert_eq!(guessed, inferred, "{raw}");
        assert_eq!(d["deadline_status"], "known", "{raw}");
    }
    assert_eq!(
        detail("作答时间：2026-12-29 08:00:42 至 2026-12-31 20:00")["start_time"],
        "2026-12-29 08:00:42"
    );
}

#[test]
fn audit_unreadable_is_not_unlimited() {
    for raw in [
        "作业详情",
        "截止时间：待定",
        "截止时间：2026-02-29 10:00",
        "截止时间：2026-01-01 25:00",
        "截止时间：2026-12-31 12:30:64",
        "截止时间: 12-31 12:30:6",
        "截止时间: 12-31 12:30:600",
        "作答时间：12-01 12:00 至",
        "截止时间：2026-12-31",
        "截止时间：无数据",
        "截止时间：2026-12-31T20:00:00Z",
        "截止时间：2026-12-31 20:00-06:00",
        "截止时间：2026-12-31 20:00:54.123",
        "作答时间：2026-12-31 20:00 至 2026-12-30 18:00",
        "作业时间：不限字数",
        "截止时间：12-31 12:00 截止时间：01-04 12:01",
        "截止时间：不限 截止时间：12-31 12:00",
    ] {
        let d = detail(raw);
        assert!(d["deadline"].is_null(), "{raw}: {d}");
        assert_eq!(d["deadline_status"], "unknown", "{raw}");
    }
    for raw in [
        "无截止时间",
        "截止时间：不限",
        "截止时间：未设置",
        "作答时间：12-01 12:00 至 长期有效",
    ] {
        let d = detail(raw);
        assert!(d["deadline"].is_null(), "{raw}");
        assert_eq!(d["deadline_status"], "none", "{raw}");
    }
    assert!(due_time("12-31 12:30:78", today()).0.is_none());
    assert!(due_time("2026/2/29 1:20", today()).0.is_none());
    assert_eq!(
        due_time("2028/2/29 1:20:35", today()).0.map(iso).unwrap(),
        "2028-02-29T01:20:35"
    );
}

#[test]
fn audit_deadline_siblings_and_year_inference_use_the_visible_window() {
    let cover = "<p class='mark_info'>题量：2 满分：20</p><p>截止时间：2026-12-31 20:00</p>";
    assert_eq!(
        read_due(cover, today()).unwrap(),
        (Some("2026-12-31T20:00:00".into()), false)
    );
    assert_eq!(
        read_due("作答时间：2028/12/29 09:00 至 01/05 13:02:44", today()).unwrap(),
        (Some("2029-01-05T13:02:44".into()), true)
    );
    assert!(read_due("作答时间：2028/12/29 13:00 至 12/29 08:00", today()).is_err());
    assert!(
        read_due(
            "<script>截止时间：不限</script><p class='questionLi'>截止时间：2026-12-31 10:00</p>",
            today()
        )
        .is_err()
    );
}

#[test]
fn audit_unreadable_detail_stays_in_pending_and_fails_completeness() {
    let c = crate::Core::demo().unwrap();
    let result = c.call("deadlines", json!({"course":"11:21"}));
    let d = &result["data"];
    assert_eq!(d["complete"], false);
    assert_eq!(d["items"][0]["deadline_status"], "unknown");
    assert_eq!(d["errors"][0]["reason"], "OPEN_FORM_REQUIRED");
}

#[test]
fn audit_coverage_is_per_page_and_bound_to_ordered_course_selection() {
    let c = crate::Core::demo().unwrap();
    let page = |offset| {
        let r = c.call("deadlines", json!({"offset":offset,"limit":1}));
        assert_eq!(r["ok"], true);
        r["data"].clone()
    };
    let first = page(0);
    let next = page(1);
    assert_eq!(first["page_complete"], false);
    assert_eq!(next["page_complete"], true);
    assert_eq!(next["complete"], false);
    assert_eq!(next["offset"], first["next_offset"]);
    assert!(next["course_scope"].is_string());
    assert_eq!(next["course_scope"], first["course_scope"]);
    assert_eq!(
        c.call("set_term", json!({"keys":["12:22","13:23"]}))["ok"],
        true
    );
    let last = page(1);
    assert!(last["next_offset"].is_null());
    assert_eq!(last["complete"], false);
    assert_ne!(last["course_scope"], first["course_scope"]);
}
