// REAL_REDACTED. An instructor can leave a chapter unit without any
// sections. Only the actionable children have cur IDs and toOld arguments.
use super::*;
const UNITS: &str = r#"<div class="chapter_body">
<div>已完成任务点：0 / 2</div>
<div class="chapter_unit"><div class="chapter_item"><div class="catalog_title chapter_Thats_bnt">
<div class="catalog_num fl"><span>1</span></div><div class="catalog_name newCatalog_name">
<a class="clicktitle"><span title="第1章 示例 &amp; 练习">第1章 示例 &amp; 练习</span></a></div></div></div>
<div class="catalog_level" style="display:block"><div class="chapter_item" id="cur7"
onclick="toOld('1', '7', '2',0)" title="第一节">
<div class="catalog_name"><span class="catalog_sbar">1.1</span>第一节</div>
<div class="catalog_task"><input type="hidden" class="knowledgeJobCount" value="2">
<span class="catalog_points_yi">2</span><span class="bntHoverTips">2个待完成任务点</span></div></div></div></div>
<div class="chapter_unit"><div class="chapter_item"><div class="catalog_num">2</div>
<div class="catalog_name"><span title="第2章 仅标题">第2章 仅标题</span></div></div></div></div>"#;
fn course() -> Course {
    Course {
        key: "1:2".into(),
        id: "1".into(),
        class: "2".into(),
        cpi: "3".into(),
        name: "示例".into(),
        teacher: String::new(),
    }
}
#[test]
fn real_redacted_unit_headings_and_pending_counts_are_preserved() {
    let t = tree(UNITS).unwrap();
    assert_eq!(t["complete"], true);
    assert_eq!(t["items"].as_array().unwrap().len(), 1);
    assert_eq!(t["units"][0]["title"], "第1章 示例 & 练习");
    assert_eq!(t["units"][1]["number"], "2");
    assert_eq!(t["units"][1]["section_count"], 0);
    assert_eq!(t["items"][0]["chapter_id"], "7");
    assert_eq!(t["items"][0]["level"], 2);
    assert_eq!(t["items"][0]["unit_index"], 0);
    assert_eq!(t["items"][0]["pending_count"], 2);
    assert_eq!(
        tree(&UNITS.replace("display:block", "display:none")).unwrap()["items"][0]["chapter_id"],
        "7"
    );
}
#[test]
fn synthetic_malformed_or_conflicting_rows_are_not_a_complete_catalog() {
    for extra in [
        r#"<div class="chapter_item" id="curX">?</div>"#,
        r#"<div class="chapter_item" id="cur7" title="不同的标题"></div>"#,
        r#"<div class="chapter_item" id="cur9" onclick="toOld('1', '8', '2',0)">?</div>"#,
        r#"<a href="studentstudy?chapterId=9&amp;chapterId=7">?</a>"#,
        r#"<div class="chapter_body"><a rel="next" href="view?page=2">下一页</a></div>"#,
    ] {
        let t = tree(&format!("{UNITS}{extra}")).unwrap();
        assert_eq!(t["complete"], false, "{extra}");
        assert!(t["warning"].is_string());
    }
}
#[test]
fn real_redacted_image_is_a_resource_not_an_optional_job() {
    let rows=cards(r#"<script>mArg={"defaults":{"courseid":"1","clazzId":"2","knowledgeid":"7"},"attachments":[{"property":{"module":"insertimage","objectid":"fake"},"aid":1},{"type":"video","attDuration":80,"property":{"module":"insertvideo","_jobid":"old"}},{"type":"video","job":true,"jobid":"active","attDuration":80,"property":{"module":"insertvideo","_jobid":"active"}}]};</script>"#,&course(),"7").unwrap();
    assert_eq!(rows[0]["kind"], "image");
    assert_eq!(rows[0]["state"], "resource");
    assert!(rows[0]["required"].is_null());
    assert_eq!(rows[1]["state"], "unknown");
    assert!(rows[1]["required"].is_null());
    assert!(rows[1]["play_time"].is_null());
    assert_eq!(rows[2]["required"], true);
    assert_eq!(rows[2]["state"], "pending");
    assert_eq!(rows[2]["duration"], 80);
}
#[test]
fn synthetic_scripts_and_hidden_hints_cannot_prove_a_card_is_empty() {
    for html in [
        "<script>let empty='暂无内容'</script>",
        "<div hidden>暂无内容</div>",
        "<p>没有任务点的原因可能是权限不足</p>",
    ] {
        assert!(cards(html, &course(), "7").is_err());
    }
}

#[test]
fn synthetic_unknown_directories_do_not_match_another_enrollment() {
    for html in [
        UNITS.replace("'1', '7'", "'4', '7'"),
        UNITS.replace("'7', '2'", "'7', '5'"),
        UNITS.replace("2个待完成", "3个待完成"),
        UNITS.replace("0 / 2", "5 / 2"),
        UNITS.replace(
            "2个待完成任务点",
            "2个待完成任务点</span><span class='bntHoverTips'>1个待完成任务点",
        ),
    ] {
        let tree = directory::parse(&html, Some(&course())).unwrap();
        assert_eq!(tree["complete"], false);
    }
    let deep = UNITS.replace(
        "display:block\">",
        "display:block\"><div class='catalog_level'>",
    );
    assert_eq!(tree(&deep).unwrap()["items"][0]["level"], 3);
    let hidden = "<script>let p = '已完成任务点：1/1'</script><div hidden>暂无章节</div>";
    assert!(tree(hidden).is_err());
}

#[test]
fn synthetic_conflicting_or_unidentified_pages_are_not_empty_or_complete() {
    for page in [
        r#"<script>mArg={"attachments":[]};mArg={"attachments":[{"type":"video"}]};</script>"#,
        r#"<script>mArg={"attachments":[],"defaults":{"classId":"9"}};</script>"#,
        r#"<script>mArg={"attachments":[],"defaults":{"cardCount":"invalid"}};</script>"#,
        r#"<div class="nullpage">暂无内容</div><script>mArg={"attachments":[{"type":"video"}]}</script>"#,
        r#"<div id=pageDiv><p>文章</p></div><script>mArg={"attachments":[null]}</script>"#,
        r#"<main>mArg={"attachments":[]}</main>"#,
    ] {
        assert!(cards(page, &course(), "7").is_err(), "{page}");
    }
}

// REAL_REDACTED. A card may have material but no attachment records.
#[test]
fn real_redacted_text_card_is_distinct_from_the_end_illustration() {
    let text = r#"<div class="wrap"><a href="/helper">工具</a><div id=pageDiv class=ans-cc>
        <p>例子</p><img src="lesson.png"><a href="/reading">阅读</a><img hidden src="skip.png">
        </div></div><input id=cardId value=55><script>var mArg="";mArg={"defaults":{"cardid":55},"attachments":[]};</script>"#;
    let page = parse_page(text, &course(), "7", 0).unwrap();
    assert!(page.rows.is_empty() && !page.end && page.signature.is_some());
    let summary = page.summary.unwrap();
    assert_eq!(summary["has_text"], true);
    assert_eq!(summary["image_count"], 1);
    assert_eq!(summary["link_count"], 1);
    assert!(!summary.to_string().contains("例子"));
    assert!(!summary.to_string().contains(".png"));
    assert!(parse_page(&text.replace("value=55", "value=56"), &course(), "7", 0).is_err());
    let end = r#"<div id=pageDiv class=ans-cc><div class=nullpage><img src="empty.png">暂无内容</div></div>"#;
    let page = parse_page(end, &course(), "7", 1).unwrap();
    assert!(page.end && page.summary.is_none());
}

// SYNTHETIC. Neither a claimed page count nor a class from another
// enrollment can override a valid address inside this student's directory.
#[test]
fn synthetic_course_and_class_are_bound_on_legacy_links() {
    let html = r#"<a href="/mooc-ans/mycourse/studentstudy?courseId=1&amp;clazzid=2&amp;chapterId=7"><span class=articlename>第 1 节</span></a>"#;
    assert_eq!(
        directory::parse(html, Some(&course())).unwrap()["complete"],
        true
    );
    for variant in [
        html.replace("clazzid=2", "clazzid=3"),
        html.replace("courseId=1", "courseId=9"),
        html.replace("/mooc-ans/", "https://example.invalid/"),
    ] {
        let result = directory::parse(&variant, Some(&course())).unwrap();
        assert_eq!(result["complete"], false);
        assert_eq!(result["items"], json!([]));
    }
}

// REAL_REDACTED. Two attachments carry legacy identifiers. Only the
// document with a top-level job and a matching study record was completed.
#[test]
fn real_redacted_completion_requires_the_student_record_not_the_legacy_handle() {
    let page = r#"<script>mArg={"attachments":[
        {"type":"document","aid":21,"jobid":"job-a","property":{"module":"insertdoc","_jobid":"job-a","objectid":"one"}},
        {"type":"document","aid":22,"property":{"module":"insertdoc","_jobid":"job-b","objectid":"two"}},
        {"type":"video","aid":23,"jobid":"job-c","isPassed":true,"playTime":0,"attDuration":85,"property":{"module":"insertvideo","_jobid":"job-c"}},
        {"type":"video","aid":24,"jobid":"job-d","isPassed":true,"playTime":80000,"attDuration":80,"property":{"module":"insertvideo","_jobid":"job-d"}},
        {"aid":25,"property":{"module":"insertimage","_jobid":"legacy"}}]};</script>"#;
    let rows = cards(page, &course(), "7").unwrap();
    assert_eq!(rows[0]["state"], "unknown");
    assert_eq!(rows[1]["state"], "unknown");
    assert_eq!(rows[2]["state"], "passed");
    assert_eq!(rows[2]["play_time_ms"], 0);
    assert_eq!(rows[3]["play_time_ms"], 80000);
    assert_eq!(rows[4]["state"], "resource");
    assert!(rows[4]["job_id"].as_str().unwrap().is_empty());
}

// REAL_REDACTED. Labels in the official directory describe the section,
// not every attachment in it and not the number of grade points.
#[test]
fn real_redacted_completed_badge_is_not_a_task_total() {
    let html = UNITS
        .replace("2个待完成任务点", "已完成")
        .replace("0 / 2", "2 / 2");
    let t = tree(&html).unwrap();
    assert_eq!(t["items"][0]["badge"], "已完成");
    assert!(t["items"][0]["pending_count"].is_null());
}

// UPSTREAM_DERIVED. Samueli924/chaoxing f4c9b39, api/decode.py
// and tests/test_work_card_parse.py. New IDs and miniature markup.
#[test]
fn upstream_derived_locks_and_work_handles_are_not_completion_evidence() {
    for (hint, locked) in [
        ("须完成上一节才能解锁", true),
        ("未解锁", true),
        ("已解锁", false),
    ] {
        let html = UNITS.replace("2个待完成任务点", hint);
        assert_eq!(tree(&html).unwrap()["items"][0]["locked"], locked, "{hint}");
    }
    let rows=cards(r#"<script>mArg={"attachments":[{"type":"workid","property":{"module":"work","workid":"demo","_jobid":"work-example"}}]}</script>"#,&course(),"7").unwrap();
    assert_eq!(rows[0]["kind"], "quiz");
    assert_eq!(rows[0]["job_id"], "work-example");
    assert_eq!(rows[0]["state"], "unknown");
}

// UPSTREAM_DERIVED. luoyanhan/chaoxing 85b0881, chaoxing.py, lines
// 53-62. The old page numbers are one-based; num in a card request is not.
#[test]
fn upstream_derived_navigation_count_requires_the_same_chapter_and_course() {
    let html = r#"<span title="章节测验" onclick="changeDisplayContent('2','3','7','1','2','x');"></span>
        <script>mArg={"attachments":[{"type":"workid","job":true,"jobid":"test"}]}</script>"#;
    assert_eq!(parse_page(html, &course(), "7", 1).unwrap().total, Some(3));
    assert_eq!(parse_page(html, &course(), "8", 1).unwrap().total, None);
    let request = cards_page(&course(), "7", 1).unwrap();
    assert_eq!(dom::param(&request, "num").unwrap().as_deref(), Some("1"));
}

#[test]
fn synthetic_task_metadata_inside_lesson_text_cannot_control_pagination() {
    let page = r#"<div id=pageDiv class=ans-cc><p>changeDisplayContent(1,5,7,1,2,0)</p></div>
        <script>mArg={"attachments":[],"defaults":{"cardid":"3"}};</script>"#;
    assert_eq!(parse_page(page, &course(), "7", 0).unwrap().total, None);
}
