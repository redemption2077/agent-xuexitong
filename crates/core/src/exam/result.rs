//! Read the signed-in user's record. The timer, grading and release policy are independent.
use super::*;
use crate::dom;
use scraper::ElementRef;
use std::collections::BTreeSet;

fn hidden(e: ElementRef<'_>) -> bool {
    let css = e
        .attr("style")
        .unwrap_or_default()
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    e.attr("hidden").is_some()
        || e.attr("aria-hidden") == Some("true")
        || css.contains("display:none")
        || css.contains("visibility:hidden")
        || css.contains("opacity:0")
        || e.value().classes().any(|s| {
            matches!(
                s,
                "hide" | "hidden" | "displayNone" | "d-none" | "visually-hidden"
            )
        })
}
fn visible(e: ElementRef<'_>) -> bool {
    !hidden(e) && !e.ancestors().filter_map(ElementRef::wrap).any(hidden)
}
pub(crate) fn list_details(row: ElementRef<'_>, data: &mut Value) {
    // Never join a hidden mark with a visible label.
    let score = row
        .select(&dom::sel("td"))
        .nth(6)
        .filter(|cell| visible(*cell))
        .map(|cell| {
            cell.descendants()
                .filter_map(|n| {
                    let text = n.value().as_text()?;
                    n.ancestors()
                        .filter_map(ElementRef::wrap)
                        .all(|el| {
                            !hidden(el)
                                && !matches!(
                                    el.value().name(),
                                    "script" | "style" | "noscript" | "template"
                                )
                        })
                        .then_some(text.text.trim())
                })
                .collect::<String>()
        })
        .unwrap_or_default();
    data["score"] = json!(clean(&score, 64));
    let mut courses = BTreeSet::new();
    let mut reviews = 0;
    for el in row
        .select(&dom::sel(
            "a,button,input[type=button],[role=button],span[onclick]",
        ))
        .filter(|el| visible(*el))
    {
        if el.attr("disabled").is_some() || el.attr("aria-disabled") == Some("true") {
            continue;
        }
        let name = el
            .attr("value")
            .map(str::to_owned)
            .unwrap_or_else(|| dom::text(el));
        let href = el.attr("href").unwrap_or_default().trim();
        let inert = href.is_empty()
            || href == "#"
            || matches!(
                href,
                "javascript:;" | "javascript:void(0)" | "javascript:void(0);"
            );
        if !inert {
            let Ok(url) = crate::net::join(LIST, href, false) else {
                continue;
            };
            if !matches!(
                url.host_str(),
                Some("mooc1-api.chaoxing.com" | "mooc1.chaoxing.com")
            ) || !url.path().starts_with("/exam-ans/")
            {
                continue;
            }
            if let (Ok(Some(course)), Ok(Some(class))) =
                (dom::param(&url, "courseId"), dom::param(&url, "classId"))
                && is_id(&course)
                && course != "0"
                && is_id(&class)
                && class != "0"
            {
                courses.insert(format!("{course}:{class}"));
            }
            if !matches!(
                url.path(),
                "/exam-ans/exam/test/look"
                    | "/exam-ans/mooc2/exam/look"
                    | "/exam-ans/exam/test/reVersionPaperMarkContentNew"
            ) {
                continue;
            }
        }
        if matches!(
            name.split_whitespace().collect::<String>().as_str(),
            "查看试卷"
                | "查看试卷详情"
                | "试卷详情"
                | "查看答卷"
                | "查看结果"
                | "查看成绩"
                | "查看"
        ) {
            reviews += 1;
        }
    }
    if courses.len() == 1 {
        data["course_key"] = json!(courses.first())
    }
    data["can_review"] = json!(recorded(data) && reviews == 1);
}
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
    pub(crate) fn exam_result(&self, key: &str) -> Result {
        let row = self.exam_entry(key)?;
        let submitted = recorded(&row);
        let display = string(&row["score"]);
        let score = published(&display).then_some(display);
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
            "state":state,"submitted":submitted,"score":score,"can_review":row["can_review"],"source":"exam_list"}),
        )
    }
    pub(crate) fn prepare_exam_review(&self, key: &str, window: &str, revision: &str) -> Result {
        let entry = self.exam_entry(key)?;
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
