use super::*;
use crate::{
    catalog::PrepareRating,
    journal::{Preview, readback, receipt},
};
use std::borrow::Cow;

// Both the ordered rubric and the optional echoed scores can be JSON strings.
fn list(raw: &Value) -> Result<Cow<'_, [Value]>> {
    let items: Cow<'_, [Value]> = match raw {
        Value::Array(values) => Cow::Borrowed(values),
        Value::String(s) => Cow::Owned(serde_json::from_str(s).map_err(|_| unknown())?),
        _ => return Err(unknown()),
    };
    if items.len() > 50 {
        return Err(unknown());
    }
    Ok(items)
}

// Scores are integral, but a numeric echo may be serialized as e.g. 80.0.
// Never round fractional or malformed responses into a matching score.
fn score(raw: &Value) -> Option<u32> {
    if let Some(text) = raw.as_str() {
        let integer = match text.split_once('.') {
            Some((n, zeros)) if !zeros.is_empty() && zeros.bytes().all(|b| b == b'0') => n,
            Some(_) => return None,
            None => text,
        };
        if !integer.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        return integer.parse().ok();
    }
    let n = raw.as_f64()?;
    (n >= 0.0 && n <= f64::from(u32::MAX) && n.fract() == 0.0).then_some(n as u32)
}

fn rubric(active: &Value, d: &Value) -> Result {
    let mut standards = None;
    let sources = [active, &d["pptActive"], d];
    for source in sources {
        if !source["normList"].is_null() {
            let mut items = Vec::new();
            for (index, n) in list(&source["normList"])?.iter().enumerate() {
                let max = score(&n["score"])
                    .filter(|v| (1..=1000).contains(v))
                    .ok_or_else(unknown)?;
                let title = dom::plain(n["content"].as_str().unwrap_or_default());
                require(!title.is_empty(), "BAD_RUBRIC", "评分标准缺少名称。")?;
                items.push(json!({"number":index+1,"title":title,"max":max}));
            }
            require(
                standards.as_ref().is_none_or(|old| old == &items),
                "BAD_RUBRIC",
                "不同页面的分项评分标准不一致，请刷新核对。",
            )?;
            standards = Some(items);
        }
    }
    let mut items = standards.unwrap_or_default();
    let split = !items.is_empty();
    if !split {
        let mut overall = None;
        for raw in sources
            .iter()
            .map(|s| &s["maxScore"])
            .filter(|v| !v.is_null())
        {
            let max = score(raw)
                .filter(|v| (1..=1000).contains(v))
                .ok_or_else(unknown)?;
            require(
                overall.is_none_or(|n| n == max),
                "BAD_RUBRIC",
                "评分上限不一致，请刷新核对。",
            )?;
            overall = Some(max);
        }
        items.push(json!({"number":1,"title":"综合评分","max":overall.unwrap_or(100)}));
    }
    let maximum = items.iter().filter_map(|i| int(&i["max"])).sum::<i64>();
    Ok(json!({"items":items,"split":split,"maximum":maximum}))
}
fn validate(data: &Value, scores: &[u32], comment: &str) -> Result<u32> {
    let fields = data["rubric"]["items"].as_array().ok_or_else(unknown)?;
    require(
        !fields.is_empty()
            && fields.len() == scores.len()
            && fields
                .iter()
                .zip(scores)
                .all(|(f, v)| f["max"].as_u64().is_some_and(|n| u64::from(*v) <= n)),
        "BAD_SCORE",
        "请按每项评分标准依次填写范围内的整数分数。",
    )?;
    if !comment.is_empty() || data["comment_required"] == true {
        plain_input(comment, 1000)?;
    }
    Ok(scores.iter().sum())
}
fn rating_result(
    reply: &str,
    before: &Value,
    after: &Value,
    record: &Value,
    scores: &[u32],
    comment: &str,
) -> Value {
    let split = before["rubric"]["split"] == true;
    let total = scores.iter().sum::<u32>();
    let matched = score(&after["recorded_score"]).map(|n| n == total);
    let parts = (!record["scoreList"].is_null()).then(|| {
        let expected = if split { scores } else { &[] };
        list(&record["scoreList"]).is_ok_and(|values| {
            values.len() == expected.len()
                && values
                    .iter()
                    .zip(expected)
                    .all(|(v, n)| score(v) == Some(*n))
        })
    });
    let text = (!record["content"].is_null()).then(|| record["content"].as_str() == Some(comment));
    let unchanged = ["rubric", "description", "anonymous", "comment_required"]
        .iter()
        .all(|k| before[*k] == after[*k]);
    let verified = after["participated"] == true
        && reply != "rejected"
        && unchanged
        && matched == Some(true)
        && parts != Some(false)
        && text != Some(false);
    let mut out = readback(reply, verified);
    out["score_matched"] = json!(matched);
    out["parts_matched"] = json!(parts);
    out["comment_matched"] = json!(text);
    if verified {
        let mut message = String::from("已核实本人评分总分。");
        if split {
            message.push_str(if parts == Some(true) {
                "各分项与预览一致。"
            } else {
                "平台未回显分项分数。"
            });
        }
        if !comment.is_empty() {
            message.push_str(if text == Some(true) {
                "评语与预览一致。"
            } else {
                "平台未回显评语。"
            });
        }
        out["message"] = json!(message);
    } else if after["participated"] == true {
        out["state"] = json!("uncertain");
        out["message"] = json!("平台有本人参与记录，但未能核实本次评分，请核对后再操作。");
    }
    out
}

impl Client<'_> {
    pub(crate) fn rating(&self, c: &Course, aid: &str, write: bool) -> Result {
        Ok(self.rating_detail(c, aid, write)?.0)
    }
    fn rating_detail(&self, c: &Course, aid: &str, write: bool) -> Result<(Value, Value)> {
        let row = self.typed_activity(c, aid, 23, write)?;
        let raw = self
            .http
            .get(format!("{MOBILE}/v2/apis/active/getPPTActiveInfo"))
            .query(&[("activeId", aid)])
            .single()
            .json()?;
        let active = response(&raw)?;
        check_active(c, &row, active, write)?;
        let record = self
            .http
            .get(format!("{MOBILE}/v2/apis/score/getStuScoreDetail"))
            .query(&[
                ("activeId", aid),
                ("courseId", &c.id),
                ("classId", &c.class),
            ])
            .single()
            .json()?;
        // A successful but empty detail response still permits viewing the rubric.
        // It does not establish that the current student has not submitted.
        let d = if truth(&record["result"]) && record.get("data").is_some_and(Value::is_null) {
            &Value::Null
        } else {
            let detail = response(&record)?;
            check_detail(c, aid, detail)?;
            detail
        };
        if !d["pptActive"].is_null() {
            check_active(c, &row, &d["pptActive"], write)?;
        }
        let own = self.own_attend(c, aid, d)?;
        let mut out = context(c, &row);
        out["description"] = json!(clean(&dom::plain(&string(&active["content"])), 3000));
        out["rubric"] = rubric(active, d)?;
        let sources = [active, &d["pptActive"], d];
        let mut anonymous = None;
        for source in sources {
            for field in ["isanony", "isAnony", "isAnonymous", "anonymous"] {
                let flag = match string(&source[field]).trim().to_ascii_lowercase().as_str() {
                    "1" | "true" => Some(true),
                    "0" | "false" => Some(false),
                    _ => None,
                };
                if let Some(flag) = flag {
                    require(
                        anonymous.is_none_or(|previous| previous == flag),
                        "AMBIGUOUS",
                        "评分匿名设置不一致，请核对。",
                    )?;
                    anonymous = Some(flag);
                }
            }
        }
        let permitted = sources
            .iter()
            .all(|s| !truth(&s["isTeacher"]) && s.get("hasAnswerPermission").is_none_or(truth));
        out["comment_required"] = json!(sources.iter().any(|v| truth(&v["commentRequired"])));
        out["anonymous"] = json!(anonymous);
        out["anonymity"] = json!(match anonymous {
            Some(true) => "anonymous",
            Some(false) => "named",
            None => "unknown",
        });
        out["writable"] = json!(
            permitted
                && own == Some(false)
                && check_open(&row).is_ok()
                && check_active(c, &row, active, true).is_ok()
                && (d["pptActive"].is_null()
                    || check_active(c, &row, &d["pptActive"], true).is_ok())
        );
        out["participated"] = json!(own);
        if own == Some(true) {
            out["recorded_score"] = json!(score(&d["pptUserAttend"]["score"]));
            if out["rubric"]["split"] == true
                && let Ok(parts) = list(&d["pptUserAttend"]["scoreList"])
                && let Some(scores) = parts.iter().map(score).collect::<Option<Vec<_>>>()
                && let Some(items) = out["rubric"]["items"].as_array()
                && scores.len() == items.len()
                && scores
                    .iter()
                    .zip(items)
                    .all(|(v, i)| u64::from(*v) <= i["max"].as_u64().unwrap_or(0))
                && score(&out["recorded_score"]) == Some(scores.iter().sum())
            {
                out["recorded_parts"] = json!(scores);
            }
        }
        if write {
            ensure_new(&out)?;
            require(permitted, "NO_PERMISSION", "当前身份或权限不允许评分。")?;
        }
        // Keep the raw personal echo local. No free text or class details enter the receipt.
        let echo = if own == Some(true) {
            d["pptUserAttend"].clone()
        } else {
            Value::Null
        };
        Ok((versioned(out)?, echo))
    }
    pub(crate) fn prepare_rating(&self, q: PrepareRating) -> Result {
        let c = self.course(&q.course)?;
        let data = self.rating(&c, &q.activity_id, true)?;
        if !q.revision.is_empty() {
            match_revision(&data, &q.revision)?
        }
        let total = validate(&data, &q.scores, &q.comment)?;
        Preview {
            client: self,
            kind: "rating",
            target: json!(["rating", c.key, q.activity_id]),
            label: label("提交评分", &c, &data),
            ttl: 120,
            payload: json!({
                "course":c.key, "activity":q.activity_id, "scores":q.scores,
                "comment":q.comment, "revision":data["revision"]
            }),
            display: json!({"activity":data,"scores":q.scores,"total":total,"comment":q.comment}),
        }
        .save()
    }
    pub(crate) fn commit_rating(&self, b: &Value) -> Result {
        let c = self.course(&string(&b["course"]))?;
        let aid = string(&b["activity"]);
        let data = self.rating(&c, &aid, true)?;
        match_revision(&data, &string(&b["revision"]))?;
        let scores = serde_json::from_value::<Vec<u32>>(b["scores"].clone()).map_err(|_| bad())?;
        let comment = string(&b["comment"]);
        let total = validate(&data, &scores, &comment)?;
        let parts = if data["rubric"]["split"] == true {
            b["scores"].to_string()
        } else {
            "[]".into()
        };
        self.begin_write()?;
        let reply = receipt(
            self.http
                .post(format!("{MOBILE}/v2/apis/score/stuSubmitAnswer"))
                .form(&[
                    ("classId", c.class.as_str()),
                    ("courseId", &c.id),
                    ("activeId", &aid),
                    ("content", &comment),
                    ("score", &total.to_string()),
                    ("scoreList", &parts),
                ])
                .single()
                .send(),
        )?;
        let (after, record) = self.rating_detail(&c, &aid, false)?;
        Ok(rating_result(
            reply, &data, &after, &record, &scores, &comment,
        ))
    }
}

#[cfg(test)]
mod tests;
