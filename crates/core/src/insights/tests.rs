use super::*;
use crate::{
    Core,
    demo::Campus,
    net::{Stream, Wire},
};
use reqwest::{blocking::Request, header::HeaderMap};
use std::{io::Cursor, sync::Arc};

fn data(c: &Core, name: &str, input: Value) -> Value {
    let r = c.call(name, input);
    assert_eq!(r["ok"], true, "{name} {r}");
    r["data"].clone()
}
#[test]
fn own_scores_weights_rank_and_totals_stay_separate() {
    let (c, server) = Core::simulated().unwrap();
    let result = data(&c, "course_insights", json!({"course":"11:21"}));
    assert_eq!(result["complete"], true, "{result}");
    assert_eq!(result["score"], 86.5);
    assert_eq!(result["class_average"], 78.2);
    assert_eq!(result["rank"]["mine"], 6);
    assert_eq!(result["components"][0]["weight_percent"], 30.0);
    assert_eq!(result["components"][0]["score"], 90.0);
    assert_eq!(result["components"][1]["class_average"], 75.0);
    assert_eq!(result["standards"][1]["score"], 82.0);
    assert_eq!(result["work"][0]["weight_text"], "40%");
    let other = data(
        &c,
        "course_insights",
        json!({"course":"11:21","details":false,"account_id":"demo2"}),
    );
    assert_eq!(other["score"], 75.0);
    assert_eq!(other["standards"], json!([]));
    assert_eq!(other["work"], json!([]));
    assert_eq!(server.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
    for token in [
        "demo-stat",
        "demo-job",
        "pEnc",
        "cpi",
        "stat2-ans",
        "username",
    ] {
        assert!(!result.to_string().contains(token));
    }
}
#[test]
fn history_and_personal_points_never_expose_peers_or_query_more_pages_implicitly() {
    let c = Core::demo().unwrap();
    let r = data(&c, "learning_records", json!({"course":"11:21"}));
    assert_eq!(r["next_page"], 2, "{r}");
    assert_eq!(r["complete"], false);
    assert_eq!(r["duration"]["reading_minutes"], 23.5);
    assert_eq!(r["summary"]["job"]["done"], 8);
    assert_eq!(r["summary"]["weekPv"][3]["count"], 0);
    assert_eq!(r["summary"]["ai-evaluate-stat"]["total"], 3);
    assert_eq!(r["summary"]["sign"]["percent"], 87.5);
    assert_eq!(r["items"][0]["watch_ms"], 720000);
    assert_eq!(r["items"][1]["score"], 80.0);
    let r = data(&c, "learning_records", json!({"course":"11:21","page":2}));
    assert!(r["next_page"].is_null());
    assert_eq!(r["summary"], json!({}));
    assert_eq!(r["items"][0]["complete"], false);
    let r = data(&c, "class_points", json!({"course":"11:21"}));
    assert_eq!(r["points"], 35.0);
    assert_eq!(r["participation_percent"], 87.5);
    assert!(!r.to_string().contains("同学"));
    assert!(!r.to_string().contains("studentList"));
}
#[test]
fn hidden_grades_are_not_inferred_from_task_history_or_averages() {
    let c = Core::demo().unwrap();
    let a = json!({"course":"12:22"});
    let score = data(&c, "course_insights", a.clone());
    assert_eq!(score["available"], false);
    assert_eq!(score["score"], Value::Null);
    let history = data(&c, "learning_records", a.clone());
    assert!(history["items"][1]["score"].is_null());
    assert!(history["summary"]["work"]["score"].is_null());
    assert_eq!(
        c.call("score_distribution", a)["error"]["code"],
        "SCORE_HIDDEN"
    );
}
#[test]
fn personal_distribution_uses_denominators_and_excludes_pending_or_masked_values() {
    let c = Core::demo().unwrap();
    let r = data(&c, "score_distribution", json!({"course":"11:21"}));
    assert_eq!(r["complete"], true, "{r}");
    assert_eq!(r["included"], 5);
    assert_eq!(r["excluded"], 2);
    assert_eq!(r["buckets"][2]["count"], 2);
    assert_eq!(r["buckets"][3]["count"], 3);
    assert!(!r.to_string().contains("暂未公布"));
    let only = data(
        &c,
        "score_distribution",
        json!({"course":"11:21","category":"exam"}),
    );
    assert_eq!(only["items"][0]["percent"], 80.0);
    assert_eq!(only["included"], 1);
    for input in [
        json!({"course":"11:21","category":"student"}),
        json!({"course":"11:21","page":2}),
        json!({"course":"11:21","uid":2}),
    ] {
        assert_eq!(c.call("score_distribution", input)["ok"], false);
    }
}

struct Override<F> {
    campus: Arc<Campus>,
    handle: F,
}
impl<F: Fn(&Request) -> Option<Stream> + Send + Sync> Wire for Override<F> {
    fn exchange(&self, req: Request) -> Result<Stream> {
        if req.url().host_str() == Some("stat2-ans.chaoxing.com")
            && let Some(stream) = (self.handle)(&req)
        {
            return Ok(stream);
        }
        self.campus.exchange(req)
    }
}
fn simulation(handle: impl Fn(&Request) -> Option<Stream> + Send + Sync + 'static) -> Core {
    let (mut c, campus) = Core::simulated().unwrap();
    c.fixture = Some(Arc::new(Override { campus, handle }));
    c
}
fn body(text: impl ToString) -> Stream {
    Stream {
        status: 200,
        headers: HeaderMap::new(),
        body: Box::new(Cursor::new(text.to_string().into_bytes())),
    }
}
#[test]
fn no_cross_account_course_or_ambiguous_statistics() {
    for html in [
        "<input id=courseid value=999><input id=pEnc value=demo-stat>",
        "<input id=clazzid value=999><input id=pEnc value=demo-stat>",
        "<input id=pEnc value=demo-stat><input id=uid value=777>",
        "<input id=pEnc value=demo-stat><input id=ut value=t>",
        "<input id=pEnc value=demo-stat><script>var pEnc='different';</script>",
        "<input id=pEnc value=demo-stat><div class=verify-mask>确认</div>",
        "<script>var pEnc=dynamic()</script>",
    ] {
        let c = simulation(move |req| {
            assert_eq!(req.url().path(), "/study-data/index", "{html}");
            Some(body(html))
        });
        assert_eq!(
            c.call("class_points", json!({"course":"11:21"}))["ok"],
            false
        );
    }
    let c = simulation(|req| match req.url().path() {
        "/stat2/study-data/point" => Some(body(json!({"uid":555,"ponits":10}))),
        _ => None,
    });
    assert_eq!(
        c.call("class_points", json!({"course":"11:21"}))["error"]["code"],
        "ACCOUNT_CHANGED"
    );
}
#[test]
fn zero_published_rank_hidden_and_no_score_reconstruction() {
    let c = simulation(|req| match req.url().path() {
        "/stat2/study-data/score" => Some(body(
            json!({"data":{"score":{"score":0},"weight":{"work":"40%"}}}),
        )),
        "/stat2/overall-score/stu-score" => Some(body(
            r#"<h2>考试：60%</h2><div class="model"><span class="num">0</span><p>总分</p></div>
            <script>const students=[{"username":"其他同学","score":91}];</script>"#,
        )),
        "/stat2/mobile/study/rank" => {
            Some(body(json!({"showRank":false,"rank":2,"studentCount":32})))
        }
        _ => None,
    });
    let r = data(
        &c,
        "course_insights",
        json!({"course":"11:21","details":false}),
    );
    assert_eq!(r["score"], 0.0, "{r}");
    assert_eq!(r["rank"], Value::Null);
    assert_eq!(r["components"].as_array().unwrap().len(), 2);
    assert!(!r.to_string().contains("其他同学"));
    let c = simulation(|req| match req.url().path() {
        "/stat2/study-data/score" => Some(body(json!({"data":{"score":{"score":60}}}))),
        _ => None,
    });
    let r = data(&c, "course_insights", json!({"course":"11:21"}));
    assert!(r["score"].is_null());
    assert_eq!(r["complete"], false);
    assert_eq!(r["errors"][0]["code"], "INCONSISTENT");
}
#[test]
fn failure_in_one_statistics_tab_is_neither_zero_nor_a_full_report() {
    let c = simulation(|req| match req.url().path() {
        "/stat2/study-data/weekPv" => {
            Some(body(json!({"data":{"dates":["周一","周二"],"counts":[0]}})))
        }
        "/stat2/exam-stastics/stu-exams" => Some(body("<html>unknown</html>")),
        _ => None,
    });
    let r = data(&c, "learning_records", json!({"course":"11:21"}));
    assert_eq!(r["errors"][0]["section"], "weekPv");
    assert!(r["summary"]["weekPv"].is_null());
    assert_eq!(r["summary"]["sign"]["total"], 8);
    let r = data(&c, "score_distribution", json!({"course":"11:21"}));
    assert_eq!(r["errors"][0]["section"], "exam");
    assert_eq!(r["complete"], false);
    assert_eq!(r["included"], 4);
}

#[test]
fn grade_sources_respect_scope_on_nested_fields_and_explicit_denials() {
    let a = json!({"course":"11:21"});
    for reply in [
        json!({"status":false,"data":{"score":{"score":90}}}),
        json!({"showScore":0,"data":{"score":{"score":80}}}),
        json!({"data":{"score":{"allowScore":false,"score":70}}}),
    ] {
        let c = simulation(move |req| match req.url().path() {
            "/study-data/index" => None,
            "/stat2/study-data/score" => Some(body(reply.clone())),
            _ => panic!("Should not request any further scores after an explicit refusal"),
        });
        let result = data(&c, "course_insights", a.clone());
        assert_eq!(result["available"], false);
        assert!(result["score"].is_null());
    }
    let c = simulation(|req| match req.url().path() {
        "/stat2/study-data/score" => Some(body(json!({"data":{"score":{"uid":999,"score":90}}}))),
        _ => None,
    });
    assert_eq!(
        c.call("course_insights", a)["error"]["code"],
        "ACCOUNT_CHANGED"
    );
}
#[test]
fn grade_rows_are_bounded_after_parsing_and_cannot_break_following_requests() {
    let c = simulation(|req| match req.url().path() {
        "/stat2/overall-score/stu-score" => Some(body(format!(
            r#"<script>var data=[{{"username":I18N.MyPoint,"text":"{}"}}]</script>"#,
            "x".repeat(18000)
        ))),
        _ => None,
    });
    let result = data(&c, "course_insights", json!({"course":"11:21"}));
    assert_eq!(result["errors"][0]["code"], "TOO_LARGE");
    assert_eq!(result["score"], 86.5);
    assert_eq!(
        data(
            &Core::demo().unwrap(),
            "course_insights",
            json!({"course":"11:21"})
        )["complete"],
        true
    );
}
#[test]
fn statistical_index_redirects_are_pinned_to_account_course_and_path() {
    for target in [
        "/stat2/study-data/index?courseid=11&clazzid=22&cpi=300",
        "/stat2/study-data/index?courseid=11&clazzid=21&cpi=301",
        "/stat2/study-data/index?courseid=11&clazzid=21&cpi=300&ut=t",
        "/stat2/teach-data/export?courseid=11&clazzid=21&cpi=300",
    ] {
        let c = simulation(move |req| {
            assert_eq!(req.url().path(), "/study-data/index");
            let mut r = body("");
            r.status = 302;
            r.headers.insert("location", target.parse().unwrap());
            Some(r)
        });
        assert_eq!(
            c.call("learning_records", json!({"course":"11:21"}))["ok"],
            false
        );
    }
}
#[test]
fn distribution_paginates_and_checks_boundaries_before_rounding() {
    let c = simulation(|req| match req.url().path() {
        "/stat2/work-stastics/stu-works" => {
            let page = crate::dom::param(req.url(), "page")
                .unwrap()
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let score = [0.0, 59.999, 60.0, 70.0, 80.0, 90.0, 100.0, 45.0, 65.0][page - 1];
            Some(body(
                json!({"totalPage":9,"data":[{"wrId":page,"statusStr":"已批阅","title":"练习","selfScore":score,"totalScore":100}]}),
            ))
        }
        _ => None,
    });
    let result = data(
        &c,
        "score_distribution",
        json!({"course":"11:21","category":"work"}),
    );
    assert_eq!(result["included"], 8);
    assert_eq!(result["buckets"][0]["count"], 3);
    assert_eq!(result["buckets"][4]["count"], 2);
    assert_eq!(result["next"], json!([{"category":"work","page":9}]));
    let more = data(
        &c,
        "score_distribution",
        json!({"course":"11:21","category":"work","page":9}),
    );
    assert_eq!(more["included"], 1);
    assert_eq!(more["next"], json!([]));
}

#[test]
fn score_access_markers_are_distinct_even_on_multiline_pages() {
    for (page, expected) in [
        (
            "<input id=pEnc value=demo-stat><script>\nvar showScore = true\nvar jobEnc = 'demo-job'\n</script>",
            "open",
        ),
        (
            "<script>var pEnc = 'demo-stat'; window.showScore=1; </script>",
            "open",
        ),
        (
            "<input id=pEnc value=demo-stat><input name=showScore value=0>",
            "hidden",
        ),
        (
            "<input id=pEnc value=demo-stat><script>showScore=false;var x=1;</script>",
            "hidden",
        ),
        (
            "<input id=pEnc value=demo-stat><script>var showScore = true && false;</script>",
            "unknown",
        ),
        ("<input id=pEnc value=demo-stat>", "unknown"),
    ] {
        let c = simulation(move |req| {
            if req.url().path() == "/study-data/index" {
                return Some(body(page));
            }
            assert_eq!(expected, "open");
            None
        });
        let result = data(
            &c,
            "course_insights",
            json!({"course":"11:21","details":false}),
        );
        assert_eq!(result["score_access"], expected, "{page}");
        assert_eq!(result["available"], expected == "open");
    }
}

// REAL_REDACTED task status, placeholder and grouping fields. The course
// and dashboard shell use DEMO data; neither contributes completion flags.
#[test]
fn real_redacted_task_history_keeps_an_unfinished_vote_and_a_finished_document_distinct() {
    let core = simulation(|req| {
        (req.url().path()=="/stat2/task/s/progress/detail").then(||body(json!({
        "data":{"pageInfo":{"totalPage":1},"results":[
            {"id":31,"combineName":"章节示例","list":[
                {"chapterId":31,"jobId":"demo-v","attachmentId":22,"type":"投票问卷",
                  "name":"问卷示例","status0":-1,"status":"未完成","completeTime":"-"},
                {"chapterId":31,"jobId":"demo-d","attachmentId":23,"type":"文档",
                  "name":"阅读示例","status0":1,"status":"已完成","completeTime":"01-02 09:30"}
            ]}
        ]}
    })))
    });
    let result = data(
        &core,
        "learning_records",
        json!({"course":"11:21","page":1}),
    );
    let rows = &result["items"];
    assert_eq!(rows[0]["complete"], false);
    assert!(rows[0]["finished_at"].is_null());
    assert_eq!(rows[1]["complete"], true);
    assert_eq!(rows[1]["finished_at"], "01-02 09:30");
    assert!(!result.to_string().contains("_receipt"));
    assert!(!result.to_string().contains("_chapter_id"));
    assert!(!result.to_string().contains("demo-d"));
}
