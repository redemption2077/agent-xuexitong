//! Read the signed-in user's record. The timer, grading and release policy are independent.
use super::*;
fn published(s: &str) -> bool {
    !matches!(
        s.trim(),
        "" | "-"
            | "--"
            | "—"
            | "——"
            | "暂无"
            | "未公布"
            | "待公布"
            | "未批阅"
            | "待批阅"
            | "未批改"
            | "待批改"
            | "不显示"
            | "保密"
    ) && !["不可", "暂不", "无权", "隐藏", "未公开", "暂未", "无成绩"]
        .iter()
        .any(|n| s.contains(n))
}
impl Client<'_> {
    pub(crate) fn exam_result(&self, key: &str, query: &str) -> Result {
        let row = self.exam_entry(key, query)?;
        let submitted = recorded(&row);
        let display = string(&row["score"]);
        let score = (submitted && published(&display)).then_some(display);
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
        let state = if score.is_some() {
            "published"
        } else if !submitted {
            "unconfirmed"
        } else if ["answer", "status", "score"].iter().any(|k| {
            matches!(
                row[k].as_str(),
                Some("待批阅" | "未批阅" | "待批改" | "未批改")
            )
        }) {
            "pending"
        } else {
            "unreleased"
        };
        Ok(
            json!({"exam_key":key,"name":row["name"],"status":row["status"],"answer":row["answer"],
            "state":state,"course_key":row["course_key"],"submitted":known.then_some(submitted),"answers_matched":null,"score":score,"can_review":row["can_review"],"source":"exam_list"}),
        )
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
