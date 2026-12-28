use crate::{
    auth::Client,
    catalog::{Answer, Answers},
    common::*,
    courses::Course,
    dom::plain,
    journal::{Preview, readback, receipt},
    net::MOBILE,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

fn questions(row: &Value, d: &Value) -> Result {
    let list = d["questionlist"]
        .as_array()
        .filter(|a| (1..=100).contains(&a.len()))
        .ok_or_else(|| err("NO_QUESTIONS", "请使用官方课程页面查看活动。"))?;
    let poll = row["type_id"] == 43;
    let mut ids = BTreeSet::new();
    let mut questions = vec![];
    for q in list {
        let qid = string(&q["id"]);
        id(&qid)?;
        let ty = int(&q["type"]).ok_or_else(unknown)?;
        require(ids.insert(qid.clone()), "AMBIGUOUS", "题号重复。")?;
        let mut options = vec![];
        let mut names = BTreeSet::new();
        for opt in q["answer"].as_array().into_iter().flatten() {
            let value = string(&opt["name"]);
            let content = plain(&string(&opt["content"]));
            require(
                !value.is_empty() && !content.is_empty() && names.insert(value.clone()),
                "AMBIGUOUS",
                "选项不完整或重复。",
            )?;
            options.push(json!({"value":value,"content":content}));
        }
        require(
            matches!(ty, 0 | 1 | 4 | 16)
                && (ty == 4 || !options.is_empty())
                && (!poll || (list.len() == 1 && matches!(ty, 0 | 16))),
            "UNKNOWN_WIDGET",
            "请使用官方客户端处理此类题型。",
        )?;
        questions.push(json!({"id":qid,"type":ty,"title":plain(&string(&q["content"])),"required":int(&q["ismust"])!=Some(0),"options":options}));
    }
    let posted = match &d["pptUserAttend"] {
        Value::Null | Value::Bool(false) => false,
        Value::Object(m) => !m.is_empty(),
        Value::Array(a) => !a.is_empty(),
        v => !matches!(string(v).as_str(), "" | "0" | "false"),
    };
    require(
        d["pptActive"]["id"].is_null() || string(&d["pptActive"]["id"]) == string(&row["id"]),
        "STALE",
        "活动详情与活动编号不匹配。",
    )?;
    Ok(
        json!({"activity":row["id"],"kind":if poll{"poll"}else{"survey"},"title":row["title"],"participated":if posted{json!(true)}else{row["participated"].clone()},"questions":questions}),
    )
}
fn validate(data: &Value, answers: &Answers) -> Result<BTreeMap<String, Vec<String>>> {
    let mut choices = BTreeMap::new();
    for q in data["questions"].as_array().ok_or_else(unknown)? {
        let key = string(&q["id"]);
        let values = match answers.get(&key) {
            Some(Answer::Text(t)) => vec![t.clone()],
            Some(Answer::Parts(p)) => p.clone(),
            None => vec![],
        };
        if values.is_empty() {
            require(
                q["required"] == false && data["kind"] != "poll",
                "MISSING",
                "缺少必答题答案。",
            )?;
            continue;
        }
        let opts = q["options"].as_array().ok_or_else(unknown)?;
        require(
            values.iter().all(|s| {
                !s.trim().is_empty()
                    && s.chars().count() <= 3000
                    && (q["type"] == 4 || opts.iter().any(|o| o["value"] == *s))
            }) && (q["type"] == 1 || values.len() == 1)
                && values.len() == values.iter().collect::<BTreeSet<_>>().len(),
            "BAD_OPTION",
            "选项无效、重复或数量有误。",
        )?;
        choices.insert(key, values);
    }
    require(
        !choices.is_empty() && choices.len() == answers.len(),
        "INVALID_OPTIONS",
        "请核对题号与答案。",
    )?;
    Ok(choices)
}
impl Client<'_> {
    pub fn poll(&self, c: &Course, aid: &str, write: bool) -> Result {
        let row = self.activity(c, aid, write)?;
        require(
            matches!(int(&row["type_id"]), Some(14 | 43)),
            "WRONG_ACTIVITY",
            "请选择问卷或投票。",
        )?;
        let res = self
            .http
            .get(format!("{MOBILE}/v2/apis/quiz/quizDetail"))
            .query(&[("activeId", aid)])
            .json()?;
        let out = questions(&row, &res["data"])?;
        require(
            !write || out["participated"] == false,
            "ALREADY_OR_UNKNOWN",
            "可能已参与，不重复操作。",
        )?;
        Ok(out)
    }
    pub fn prepare_poll(&self, course: &str, aid: &str, answers: Answers) -> Result {
        let c = self.course(course)?;
        let data = self.poll(&c, aid, true)?;
        let choices = validate(&data, &answers)?;
        let action = if data["kind"] == "poll" {
            "投票"
        } else {
            "提交问卷"
        };
        let label = format!(
            "{action} · {} [{}] · {} [{aid}]",
            c.name,
            c.key,
            string(&data["title"])
        );
        Preview{client:self,kind:"poll",target:json!(["poll",c.key,aid]),label,ttl:120,
            payload:json!({"course":c.key,"id":aid,"digest":fingerprint(&data)?,"choices":choices}),
            display:json!({"form":data,"answers":choices})}.save()
    }
    pub fn commit_poll(&self, b: &Value) -> Result {
        let c = self.course(&string(&b["course"]))?;
        let aid = string(&b["id"]);
        let data = self.poll(&c, &aid, true)?;
        require(
            fingerprint(&data)? == string(&b["digest"]),
            "STALE",
            "投票或问卷题目已更新。",
        )?;
        let choices = validate(
            &data,
            &serde_json::from_value(b["choices"].clone()).map_err(|_| bad())?,
        )?;
        let mut fields = vec![
            ("classId".to_owned(), c.class.clone()),
            ("courseId".to_owned(), c.id.clone()),
            ("activeId".to_owned(), aid.clone()),
        ];
        let url = if data["kind"] == "poll" {
            let (key, values) = choices.first_key_value().ok_or_else(bad)?;
            fields.push(("questionId".into(), key.clone()));
            fields.push(("option".into(), values[0].clone()));
            "/widget/quickvote/doQuestion"
        } else {
            fields.push(("preventsubmit".into(), "1".into()));
            for (k, answers) in choices {
                for a in answers {
                    fields.push((format!("answer{k}"), a));
                }
            }
            "/v2/apis/studentQuestion/doQuestion"
        };
        self.begin_write()?;
        let reply = receipt(
            self.http
                .post(format!("{MOBILE}{url}"))
                .form(&fields)
                .single()
                .send(),
        )?;
        let after = self.activity(&c, &aid, false)?;
        Ok(readback(reply, after["participated"] == true))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn questionnaire() {
        let data=questions(&json!({"id":"1","type_id":14,"participated":false}),&json!({"questionlist":[{"id":8,"type":1,"content":"选择","answer":[{"name":"A","content":"甲"},{"name":"B","content":"乙"}]}]})).unwrap();
        for v in [
            json!({}),
            json!({"8":["B","B"]}),
            json!({"8":"C"}),
            json!({"8":"A","9":"A"}),
        ] {
            assert!(validate(&data, &serde_json::from_value(v).unwrap()).is_err());
        }
        assert!(
            validate(
                &data,
                &serde_json::from_value(json!({"8":["A","B"]})).unwrap()
            )
            .is_ok()
        );
    }
}
