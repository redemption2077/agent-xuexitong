//! Synthetic variants of the existing student question form. No additional
//! platform write route is introduced for a feedback or practice activity.
use super::*;

pub(super) fn questions(id: &str, changed: bool) -> Value {
    let scale = json!({"type":0,"id":201,"ismust":1,"pageNum":1,
        "content":if changed{"今天练习的难度如何？"}else{"你对课堂示范的满意程度如何？"},
        "answer":[{"name":"A","content":"非常不满意"},{"name":"B","content":"不满意"},{"name":"C","content":"一般"},
            {"name":"D","content":"满意"},{"name":"E","content":"非常满意"}]});
    let text =
        json!({"type":4,"id":202,"ismust":0,"pageNum":1,"content":"说说希望老师补充的内容。"});
    let choices = json!({"type":1,"id":203,"ismust":1,"pageNum":1,
        "content":"选出画面构图中需要考虑的两个要素。","answerLimitMap":{"min":"2","max":"2"},
        "answer":[{"name":"A","content":"视觉重心"},{"name":"B","content":"疏密变化"},{"name":"C","content":"画纸售价"}]});
    match id {
        "745" => json!([scale, text]),
        "746" => {
            json!([choices,{"type":4,"id":204,"ismust":1,"pageNum":1,"content":"举例说明视觉重心的作用。"}])
        }
        "747" => {
            json!([scale,{"type":6,"id":205,"ismust":1,"pageNum":2,"content":"请写下你下周想练习的内容。"}])
        }
        _ => Value::Null,
    }
}
pub(super) fn page(id: &str, changed: bool) -> Result<Stream> {
    let questions = questions(id, changed);
    let mut html = format!(
        r#"<form method="post" action="/v2/apis/studentQuestion/doQuestion">
    <input type=hidden name=activeId value="{id}"><input type=hidden name=classId value=21>
    <input type=hidden name=courseId value=11><input type=hidden name=preventsubmit value=1>"#
    );
    for question in questions.as_array().ok_or_else(bad)? {
        let key = string(&question["id"]);
        html.push_str(&format!(
            r#"<fieldset><legend>{}</legend><input type=hidden name=questionId value="{key}">"#,
            string(&question["content"])
        ));
        if let Some(opts) = question["answer"].as_array() {
            let ty = if question["type"] == 1 {
                "checkbox"
            } else {
                "radio"
            };
            for opt in opts {
                html.push_str(&format!(
                    r#"<label><input type="{ty}" name="answer{key}" value="{}">{}</label>"#,
                    string(&opt["name"]),
                    string(&opt["content"])
                ));
            }
        } else {
            html.push_str(&format!(r#"<textarea name="answer{key}"></textarea>"#));
        }
        html.push_str("</fieldset>");
    }
    html.push_str("<button type=submit>提交</button></form>");
    Ok(stream(html))
}
pub(super) fn record(a: &str, args: &[(String, String)]) -> Result {
    let ids = args
        .iter()
        .filter(|(k, _)| k == "questionId")
        .map(|(_, id)| id.as_str())
        .collect::<Vec<_>>();
    let valid = match a {
        "745" => ids == ["201"] || ids == ["201", "202"],
        "746" => ids == ["203", "204"],
        "747" => ids == ["201", "205"],
        _ => false,
    };
    require(valid, "BAD_FORM", "演示表单不完整。")?;
    let mut saved = json!({});
    for id in ids {
        let values = args
            .iter()
            .filter(|(k, _)| k == &format!("answer{id}"))
            .map(|(_, v)| v)
            .collect::<Vec<_>>();
        require(
            values.len() == if id == "203" { 2 } else { 1 },
            "BAD_FORM",
            "演示表单缺少回答。",
        )?;
        saved[id] = if id == "203" {
            json!(values)
        } else {
            json!(values[0])
        };
    }
    Ok(saved)
}
