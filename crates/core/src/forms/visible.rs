//! Read only published content. Never use hidden fields as a source of grading feedback.
use super::*;

pub(crate) fn concealed(node: ElementRef<'_>) -> bool {
    node.attr("aria-hidden") == Some("true") || concealed_except_aria(node)
}
pub(crate) fn concealed_except_aria(node: ElementRef<'_>) -> bool {
    if matches!(
        node.value().name(),
        "script" | "style" | "noscript" | "textarea" | "template" | "svg" | "object" | "embed"
    ) || node.attr("hidden").is_some()
        || node.value().classes().any(|s| {
            matches!(
                s,
                "hidden" | "hide" | "displayNone" | "d-none" | "display-none"
            )
        })
    {
        return true;
    }
    let style = attr(node, "style")
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    style.contains("display:none")
        || style.contains("visibility:hidden")
        || style.contains("visibility:collapse")
        || style.contains("content-visibility:hidden")
        || style.split(';').any(|v| {
            v.strip_prefix("opacity:").is_some_and(|s| {
                s.trim_end_matches("!important")
                    .parse::<f32>()
                    .is_ok_and(|v| v == 0.)
            })
        })
}
pub(crate) fn shown(node: ElementRef<'_>) -> bool {
    !concealed(node) && !node.ancestors().filter_map(ElementRef::wrap).any(concealed)
}
pub(crate) fn text_of(node: ElementRef<'_>) -> String {
    let values = node
        .descendants()
        .filter_map(|child| {
            let t = child.value().as_text()?;
            let hidden = child
                .ancestors()
                .filter_map(ElementRef::wrap)
                .take_while(|n| *n != node)
                .any(concealed);
            (!hidden).then_some(t.text.trim())
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    values
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn one(root: ElementRef<'_>, selector: &'static str) -> Option<String> {
    root.select(&sel(selector))
        .filter(|e| shown(*e))
        .map(text_of)
        .find(|v| !v.is_empty())
        .map(|s| clean(&s, 16000))
}
fn trim_label(s: String, labels: &[&str]) -> String {
    for label in labels {
        if let Some(v) = s.strip_prefix(label) {
            return v.trim_start_matches([' ', ':', '：']).to_owned();
        }
    }
    s
}

pub(crate) fn report(root: ElementRef<'_>, ty: i32) -> Value {
    let mut out = json!({});
    let answers = root
        .select(&sel(
            ".stuAnswerContent,.myAnswer,.Py_answer,.stuAnswer,.answerCon,.Briefanswer",
        ))
        .filter(|el| shown(*el))
        .filter(|el| !el.select(&sel(".stuAnswerContent")).any(shown))
        .map(|el| clean(&trim_label(text_of(el), &["我的答案", "学生答案"]), 16000))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if !answers.is_empty() {
        out["my_answer"] = if ty == 2 && answers.len() > 1 {
            json!(answers)
        } else {
            json!(answers.join("\n"))
        };
    }
    if let Some(value) = one(
        root,
        ".rightAnswerContent,.rightAnswer,.correctAnswer,.Py_tk",
    ) {
        out["correct_answer"] = json!(trim_label(value, &["正确答案", "参考答案"]));
    }
    if let Some(value) = one(
        root,
        ".mark_answer .analysis,.answerAnalysis,.jx_con,.Py_p,.analysis_con,.analysis",
    ) {
        out["analysis"] = json!(trim_label(value, &["答案解析", "解析"]));
    }
    if let Some(value) = one(
        root,
        ".teacherComment,.py_txt,.mark_comment,.remarkCon,.comment_con",
    ) {
        out["comment"] = json!(trim_label(
            value,
            &["老师评语", "教师评语", "评语", "教师批语"]
        ));
    }
    if let Some(value) = one(
        root,
        ".mark_score .num,.stuScore,.totalScore,.getScore,.score_num",
    ) && let Some(score) = numeric_score(&value)
    {
        out["score"] = json!(score);
    }
    let correct = root
        .select(&sel(".marking_dui,[aria-label='答案正确']"))
        .any(shown);
    let wrong = root
        .select(&sel(".marking_cuo,[aria-label='答案错误']"))
        .any(shown);
    if correct != wrong {
        out["verdict"] = json!(if correct { "正确" } else { "错误" });
    }
    out
}

fn numeric_score(value: &str) -> Option<String> {
    let score = value.trim().trim_end_matches('分').trim();
    score
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0. && *n <= 1_000_000.)
        .map(|_| score.to_owned())
}

pub(crate) fn details(doc: &Html) -> Value {
    let root = doc.root_element();
    // Keep individual question scores, example phrases and answer text out of the paper total.
    let header=doc.select(&sel(".mark_info,.detailsHead .infoHead,.mark_summary,.work-info,.workInfo,.workTime,.work_title,.work_detail,.work-time,.zyInfo,.time,.work_header"))
        .filter(|el|shown(*el) && !inside_question(*el)).map(text_of).collect::<Vec<_>>().join(" ");
    let visible_body = || {
        root.descendants()
            .filter_map(|n| {
                let t = n.value().as_text()?;
                let mut ancestors = n.ancestors().filter_map(ElementRef::wrap);
                (!ancestors.any(|a| {
                    concealed(a)
                        || is_question(a)
                        || a.value().classes().any(|name| {
                            matches!(
                                name,
                                "mark_answer"
                                    | "mark_name"
                                    | "qtContent"
                                    | "answerBg"
                                    | "workDesc"
                                    | "teacherComment"
                                    | "stuAnswerContent"
                            )
                        })
                }))
                .then_some(t.text.trim())
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let fallback = header.is_empty();
    let body = if fallback { visible_body() } else { header };
    let mut detail = crate::work::detail(&html_escape::encode_text(&body));
    if !fallback && detail["deadline_status"] == "unknown" {
        // Some versions put the time in a sibling of the score header. Keep
        // this fallback isolated from grading fields and question contents.
        let all = crate::work::detail(&html_escape::encode_text(&visible_body()));
        for key in ["deadline", "start_time", "deadline_status"] {
            detail[key] = all[key].clone();
        }
    }
    if let Some(t) = one(root, "h2.mark_title,.workTitle,.zy_title") {
        detail["title"] = json!(t);
    }
    let total_selector = sel(
        ".detailsHead > .resultNum,.finalScore,.scoreNum,.workScore,.totalScore,.mark_score .num",
    );
    let mut totals = doc
        .select(&total_selector)
        .filter(|el| {
            shown(*el)
                && !inside_question(*el)
                && !el.ancestors().filter_map(ElementRef::wrap).any(|p| {
                    p.value().classes().any(|s| {
                        matches!(
                            s,
                            "mark_answer"
                                | "mark_answer_key"
                                | "aiAreaContent"
                                | "qtContent"
                                | "mark_name"
                                | "mark_title"
                        )
                    })
                })
        })
        .filter_map(|el| numeric_score(&text_of(el)));
    if let Some(first) = totals.next() {
        let same = totals.all(|s| s.parse::<f64>().ok() == first.parse::<f64>().ok())
            && detail["score"]
                .as_str()
                .is_none_or(|s| s.parse::<f64>().ok() == first.parse::<f64>().ok());
        detail["score"] = if same { json!(first) } else { Value::Null };
    }
    if let Some(v) = doc
        .select(&sel(
            ".py_txt,.teacherComment,.mark_comment,.remarkCon,.comment_con",
        ))
        .find(|el| shown(*el) && !inside_question(*el))
    {
        detail["comment"] = json!(clean(
            &trim_label(text_of(v), &["教师评语", "老师评语", "评语"]),
            6000
        ));
    }
    if let Some(s) = one(
        root,
        ".workDesc,.work-description,.work_instruction,.task-description,.work_require,.workExplain",
    ) {
        detail["instructions"] = json!(s);
    }
    detail
}
pub(crate) fn is_question(el: ElementRef<'_>) -> bool {
    // The marked-paper wrapper and individual legacy questions share "TiMu".
    // Treating the wrapper as a question hides all rows and even the paper header.
    if el.value().classes().any(|v| v == "fanyaMarking")
        && el.value().classes().any(|v| v == "TiMu")
        && !el.attr("data").is_some_and(is_id)
    {
        return false;
    }
    el.value().classes().any(|v| {
        matches!(
            v,
            "questionLi" | "singleQuesId" | "mark_item" | "question-item" | "TiMu" | "wrong-item"
        )
    }) || el
        .attr("id")
        .is_some_and(|i| i.strip_prefix("question").is_some_and(is_id))
}
pub(crate) fn inside_question(el: ElementRef<'_>) -> bool {
    el.ancestors().filter_map(ElementRef::wrap).any(is_question)
}

pub(crate) fn mistakes(html: &str) -> Result {
    let doc = Html::parse_fragment(html);
    let mut rows = vec![];
    for block in doc
        .select(&sel(
            ".questionLi,.singleQuesId,.question-item,.wrong-item,.mark_item",
        ))
        .filter(|b| shown(*b) && !inside_question(*b))
    {
        require(
            rows.len() < 500,
            "TOO_LARGE",
            "错题数超过本次读取上限，请缩小范围。",
        )?;
        let ty = one(block, ".colorShallow,.questionType,.type").unwrap_or_default();
        let stem = one(
            block,
            ".qtContent,.mark_name,.question-title,.Zy_TItle,.stem",
        )
        .unwrap_or_default();
        if stem.is_empty() {
            continue;
        }
        let mut options = block
            .select(&sel(
                ".qtDetail li,.answer_p,.option-content,.optionContent",
            ))
            .filter(|e| shown(*e))
            .map(|e| clean(&text_of(e), 3000))
            .collect::<Vec<_>>();
        if options.is_empty() {
            options = block
                .select(&sel(".num_option"))
                .filter(|e| shown(*e))
                .map(text_of)
                .collect();
        }
        let mut row = report(block, -1);
        row["index"] = json!(rows.len() + 1);
        row["type"] = json!(ty.trim_matches(['(', ')', '（', '）', ' ']));
        row["stem"] = json!(stem);
        row["options"] = json!(options);
        row["answer"] = if row["correct_answer"].is_null() {
            json!(one(block, ".answer").unwrap_or_default())
        } else {
            row["correct_answer"].clone()
        };
        rows.push(row);
    }
    if rows.is_empty()
        && !html.contains("empty-date")
        && !html.contains("暂无")
        && !html.contains("没有错题")
    {
        return Err(unknown());
    }
    Ok(json!(rows))
}

#[cfg(test)]
mod marking_tests {
    use super::*;

    #[test]
    fn marked_paper_root_does_not_consume_contained_questions() {
        let html = Html::parse_document(
            r#"<div class="TiMu fanyaMarking">
        <h2 class="mark_title">成绩 99 分</h2>
        <div class="detailsHead"><div class="fl infoHead"><span>题量：2</span><span>满分：100</span></div>
          <div class="finalScore">83.5</div><i style="opacity: 0" class="scoreNum">0</i></div>
        <div class="mark_item"><h3 class="mark_name">示例总评分</h3><div class="totalScore">50</div></div>
        <div class="TiMu" data="3"><div class="totalScore">33.5</div></div>
        </div>"#,
        );
        let d = details(&html);
        assert_eq!(d["score"], "83.5");
        assert_eq!(d["full_score"], 100);
        assert_eq!(d["question_count"], 2);
        assert_eq!(
            html.select(&sel(".TiMu,.mark_item"))
                .filter(|n| is_question(*n) && !inside_question(*n))
                .count(),
            2
        );
    }
    #[test]
    fn review_header_uses_the_published_total_not_the_last_question_score() {
        let html = Html::parse_document(
            r#"<div class="TiMu fanyaMarking">
        <div class="fanyaMarking_left whiteBg"><div class="borderBom detailsHead">
        <h2 class="mark_title">已批阅作业</h2><div class="fl infoHead"><span>题量：1</span><span>满分：100</span></div>
        <span class="resultNum"><i class="custom-style">0</i>分</span></div>
        <div class="mark_item"><div class="mark_answer"><div class="aiAreaContent">
        <div class="mark_score"><div class="fr totalScore">98</div></div></div></div></div></div></div>"#,
        );
        let d = details(&html);
        assert_eq!(d["score"], "0");
        assert_eq!(d["full_score"], 100);
        assert_eq!(d["question_count"], 1);
        assert_eq!(d["title"], "已批阅作业");
    }

    #[test]
    fn a_subscore_or_hidden_total_is_never_the_published_result() {
        for row in [
            r#"<div class="mark_answer"><div class="totalScore">15</div></div>"#,
            r#"<div class="scoreNum">98</div><div class="finalScore">80</div>"#,
            r#"<p hidden><span class="finalScore">90</span></p>"#,
            r#"<div style="opacity:0.00 !important"><div class="workScore">99</div></div>"#,
        ] {
            let html = Html::parse_document(&format!(
                r#"<div class="TiMu fanyaMarking"><div class="mark_info">满分：100</div>{row}</div>"#
            ));
            assert!(details(&html)["score"].is_null());
        }
    }
}
