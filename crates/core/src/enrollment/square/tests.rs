use super::*;
use crate::catalog;

#[test]
fn catalog_queries_enforce_filters_and_visible_identity() {
    let arg = |params: Value| match catalog::decode("course_square", params).unwrap().1 {
        catalog::Command::CourseSquare(q) => q,
        _ => unreachable!(),
    };
    assert!(listing_url(&arg(json!({"query":"http://not-public.invalid"}))).is_err());
    assert!(listing_url(&arg(json!({"query":"input","kind":"national"}))).is_err());
    assert!(listing_url(&arg(json!({"source":"english"}))).is_err());
    assert!(listing_url(&arg(json!({"category_id":"1&do=bad"}))).is_err());
    assert!(
        parse_xueyin(
            "<div class='resultList_item'><a href='?'></a></div>",
            &arg(json!({}))
        )
        .is_err()
    );
    assert!(parse_elective("<main>变化的空目录</main>", 1).is_err());
}

#[test]
fn public_catalog_uses_no_saved_session_and_does_not_expose_playback_urls() {
    let (app, wire) = Core::simulated().unwrap();
    assert_eq!(app.call("logout", json!({}))["ok"], true);
    let list = app.call("course_square", json!({}));
    assert_eq!(list["data"]["items"][0]["course_id"], "61001", "{list}");
    let course = app.call("public_course", json!({"course_id":"61001"}));
    assert_eq!(course["data"]["trailer_available"], true, "{course}");
    assert_eq!(course["data"]["chapters"][0]["name"], "平面构成");
    assert_eq!(course["data"]["complete"], true);
    assert!(app.course_trailer("61001").is_ok());
    assert!(app.course_trailer("../61001").is_err());
    for field in [
        "demo-token",
        "ak_",
        "s2.cldisk.com",
        "script>",
        "http://",
        "courseEnc",
    ] {
        assert!(!course.to_string().contains(field));
    }
    assert_eq!(wire.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn catalog_modes_return_expected_filters_pagination_and_periods() {
    let app = Core::demo().unwrap();
    let get = |name: &str, args: Value| {
        let result = app.call(name, args);
        assert_eq!(result["ok"], true, "{result}");
        result["data"].clone()
    };
    let list = get("course_categories", json!({}));
    assert_eq!(list["categories"][0]["id"], "7261");
    let list = get(
        "course_square",
        json!({"category_id":"7261","kind":"national"}),
    );
    assert_eq!(list["items"][0]["name"], "色彩与城市记忆");
    let list = get("course_square", json!({"category_id":"7261","page":2}));
    assert!(list["next_page"].is_null());
    assert_eq!(
        get("course_square", json!({"query":"<script>"}))["items"],
        json!([])
    );
    let english = get("course_square", json!({"source":"english","query":"art"}));
    assert_eq!(english["items"][0]["name"], "Geometry in Architecture");
    let elective = get("course_square", json!({"source":"elective"}));
    assert!(elective["items"][0]["course_id"].is_null());
    assert_eq!(elective["items"][0]["elective_id"], "62003");
    let past = get("public_course", json!({"course_id":"61002"}));
    assert_eq!(past["status"], "已结束");
    assert_eq!(past["trailer_available"], false);
    assert!(app.course_trailer("61002").is_err());
    for id in [
        "0",
        "..",
        "61001?a=b",
        "https://www.xueyinonline.com/detail/61001",
        "61001#data",
    ] {
        assert_eq!(
            app.call("public_course", json!({"course_id":id}))["error"]["code"],
            "INVALID_INPUT"
        );
    }
}
