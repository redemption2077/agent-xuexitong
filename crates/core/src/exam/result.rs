//! Read the signed-in user's record. The timer, grading and release policy are independent.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

// A release notice, a countdown or an unknown label in the score column
// must not count as a published score. Keep the original label on the list.
fn published(s: &str) -> bool {
    static SCORE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(?:本次)?(?:客观题|主观题|总分|成绩|得分)(?:成绩|得分)?[：:]?)?(?:[0-9]+(?:\.[0-9]+)?(?:/[0-9]+(?:\.[0-9]+)?)?分?|优秀|良好|中等|及格|不及格|合格|不合格|通过|未通过|[A-F][+-]?)$").unwrap()
    });
    SCORE.is_match(&s.split_whitespace().collect::<String>())
}

fn record_state(row: &Value) -> Value {
    let submitted = recorded(row);
    let display = string(&row["score"]);
    let score = (submitted && published(&display)).then_some(&display);
    let known = submitted
        || matches!(
            row["answer"].as_str(),
            Some(
                "未交"
                    | "未交卷"
                    | "未提交"
                    | "未答"
                    | "未作答"
                    | "答题中"
                    | "作答中"
                    | "未参加"
                    | "未开始"
            )
        );
    let grading = if submitted
        && ["answer", "status", "score"].iter().any(|k| {
            matches!(
                row[k].as_str(),
                Some("待批阅" | "未批阅" | "待批改" | "未批改")
            )
        }) {
        Some("pending")
    } else if submitted && matches!(row["answer"].as_str(), Some("已批改" | "已批阅")) {
        Some("graded")
    } else {
        None
    };
    let state = if score.is_some() {
        "published"
    } else if !submitted {
        "unconfirmed"
    } else if grading == Some("pending") {
        "pending"
    } else {
        "unreleased"
    };
    let scope = score.map(|s| {
        if s.contains("客观题") {
            "objective"
        } else if s.contains("主观题") {
            "subjective"
        } else if s.contains("总分") {
            "total"
        } else {
            "unspecified"
        }
    });
    json!({"exam_key":row["exam_key"],"name":row["name"],"status":row["status"],"answer":row["answer"],
        "state":state,"course_key":row["course_key"],"submitted":known.then_some(submitted),"answers_matched":null,"score":score,"score_scope":scope,"grading":grading,"can_review":row["can_review"],"source":"exam_list"})
}

impl Client<'_> {
    pub(crate) fn exam_result(&self, key: &str, query: &str) -> Result {
        Ok(record_state(&self.exam_entry(key, query)?))
    }
    pub(crate) fn prepare_exam_review(
        &self,
        key: &str,
        query: &str,
        window: &str,
        revision: &str,
    ) -> Result {
        let entry = self.exam_entry(key, query)?;
        require(
            recorded(&entry),
            "NOT_SUBMITTED",
            "未能核实本人已交卷，不会进入试卷。",
        )?;
        if !window.is_empty() {
            let state = self.exam_view(window)?;
            require(
                state.key == key,
                "TARGET_CHANGED",
                "当前窗口与考试记录不符。",
            )?;
            return self.prepare_exam(window, revision, Operation::Review);
        }
        require(
            revision.is_empty(),
            "INVALID_INPUT",
            "请同时指定原窗口与页面版本。",
        )?;
        self.prepare_exam_entry(entry, true)
    }
}

#[test]
fn synthetic_unknown_labels_do_not_publish_a_score() {
    for text in [
        "教师未开启成绩查看",
        "仅考试结束后公布",
        "待批改",
        "重考 2 次",
        "查看",
        "待发布",
        "成绩不显示",
        "成绩将在 10 分钟后公布",
    ] {
        assert!(!published(text), "{text}");
    }
    for text in ["0", "0 分", "12.5", "客观题 20 / 80 分", "优秀", "不及格"] {
        assert!(published(text), "{text}");
    }
}

#[test]
fn synthetic_period_grading_submission_review_and_score_are_independent() {
    for (status, answer, score, view, sent, grading, scope) in [
        (
            "进行中",
            "待批阅",
            "客观题 0 分",
            true,
            Some(true),
            Some("pending"),
            Some("objective"),
        ),
        (
            "已结束",
            "待批阅",
            "",
            false,
            Some(true),
            Some("pending"),
            None,
        ),
        (
            "已结束",
            "已批阅",
            "教师未开启成绩查看",
            true,
            Some(true),
            Some("graded"),
            None,
        ),
        ("已结束", "未提交", "0", false, Some(false), None, None),
        ("已结束", "待核实", "", false, None, None, None),
        (
            "进行中",
            "已交卷",
            "总分 0",
            false,
            Some(true),
            None,
            Some("total"),
        ),
    ] {
        let r = record_state(
            &json!({"status":status, "answer":answer, "score":score, "can_review":view}),
        );
        assert_eq!(r["submitted"], json!(sent));
        assert_eq!(r["grading"], json!(grading));
        assert_eq!(r["can_review"], view);
        assert_eq!(r["score_scope"], json!(scope));
        assert_eq!(r["score"].is_string(), scope.is_some());
        assert!(r["answers_matched"].is_null());
    }
}
