//! Polls, questionnaires and in-class exercises. The three write protocols are distinct.
mod detail;
mod media;
mod mine;
mod page;
mod question;
mod student;
/// A classroom topic uses the same explicitly visible static-image path
/// allowlist and pixel limits as a classroom question.
pub(crate) fn topic_images(topic: &Value) -> (Vec<Resource>, bool) {
    let raw = json!({"content":first(topic,&["rtf_content","content"]),
        "imgArray":topic["content_imgs"],"imgs":topic["contentImgs"],
        "videos":topic["videos"],"recs":topic["recs"]});
    let mut images = vec![];
    match media::fragment(&raw, &mut images) {
        Ok(parsed) => (images, parsed.missing),
        Err(_) => (vec![], true),
    }
}
#[cfg(test)]
mod tests;

use crate::{
    auth::Client,
    catalog::{Answer, Answers, PrepareClassQuiz},
    classroom::{check_active, check_detail, context, ensure_new, label, match_revision, response},
    common::*,
    courses::Course,
    dom,
    forms::Resource,
    journal::{Preview, personal_readback, receipt},
    net::MOBILE,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Choices = BTreeMap<String, Vec<String>>;
fn append_answers(
    data: &Value,
    choices: &Choices,
    fields: &mut Vec<(String, String)>,
) -> Result<()> {
    for q in data["questions"].as_array().ok_or_else(unknown)? {
        let k = string(&q["id"]);
        let Some(answers) = choices.get(&k) else {
            continue;
        };
        fields.push(("questionId".into(), k.clone()));
        for a in answers {
            fields.push((format!("answer{k}"), a.clone()));
        }
    }
    Ok(())
}
struct Sheet {
    data: Value,
    fields: Vec<Value>,
    assets: Vec<Resource>,
    conflicting: bool,
}
fn array(v: &Value) -> Result<Vec<Value>> {
    match v {
        Value::Null => Ok(vec![]),
        Value::Array(a) => Ok(a.clone()),
        Value::String(s) if s.trim().is_empty() => Ok(vec![]),
        Value::String(s) => serde_json::from_str(s).map_err(|_| unknown()),
        _ => Err(unknown()),
    }
}
fn check_values(q: &Value, values: &mut Vec<String>) -> Result<()> {
    require(
        q["supported"] == true,
        "UNKNOWN_WIDGET",
        "此题控件不完整或尚未支持。",
    )?;
    require(
        values.iter().all(|s| {
            !mine::blank(&dom::unescape(s))
                && s == &clean(s, 3000)
                && (!(s.contains('<') && s.contains('>'))
                    || dom::plain(s) == s.split_whitespace().collect::<Vec<_>>().join(" "))
        }),
        "INVALID_OPTIONS",
        "回答为空、过长或含敏感内容。",
    )?;
    let opts = q["options"].as_array().ok_or_else(unknown)?;
    match int(&q["type"]) {
        Some(2) => require(
            values.len() == q["blanks"].as_array().ok_or_else(unknown)?.len(),
            "BAD_BLANKS",
            "请按原顺序填写每一个空位。",
        )?,
        Some(4 | 6) => require(values.len() == 1, "INVALID_OPTIONS", "简答只接受一段正文。")?,
        Some(0 | 1 | 3 | 16) => {
            let selected = values.iter().collect::<BTreeSet<_>>();
            let n = values.len() as i64;
            require(
                values.len() == selected.len()
                    && values.iter().all(|v| opts.iter().any(|o| o["value"] == *v))
                    && if q["type"] == 1 {
                        n >= int(&q["min_choices"]).ok_or_else(unknown)?
                            && n <= int(&q["max_choices"]).ok_or_else(unknown)?
                    } else {
                        n == 1
                    },
                "BAD_OPTION",
                "选项无效、重复或数量有误。",
            )?;
            *values = opts
                .iter()
                .map(|o| string(&o["value"]))
                .filter(|v| selected.contains(v))
                .collect();
        }
        _ => return Err(unknown()),
    }
    Ok(())
}
pub(crate) fn validate(data: &Value, answers: &Answers) -> Result<Choices> {
    let mut choices = Choices::new();
    for q in data["questions"].as_array().ok_or_else(unknown)? {
        let key = string(&q["id"]);
        let mut values = match answers.get(&key) {
            Some(Answer::Text(t)) => vec![t.clone()],
            Some(Answer::Parts(p)) => p.clone(),
            None => vec![],
        };
        if values.is_empty() {
            require(q["required"] == false, "MISSING", "缺少必答题答案。")?;
            continue;
        }
        check_values(q, &mut values)?;
        choices.insert(key, values);
    }
    require(
        !choices.is_empty() && choices.len() == answers.len(),
        "INVALID_OPTIONS",
        "请核对题号与答案。",
    )?;
    Ok(choices)
}
impl Sheet {
    fn submission(&self, choices: &Choices) -> Result {
        let questions = self.data["questions"].as_array().ok_or_else(unknown)?;
        require(
            questions.len() == self.fields.len() && choices.len() == questions.len(),
            "INCOMPLETE",
            "答卷与题目数量不一致。",
        )?;
        let mut rows = vec![];
        for (q, original) in questions.iter().zip(&self.fields) {
            let key = string(&q["id"]);
            let values = choices.get(&key).ok_or_else(bad)?;
            let person = match int(&q["type"]) {
                Some(0 | 1 | 3 | 16) => json!({"myoption":values.concat()}),
                Some(2) => {
                    let rows = original["blank_names"]
                        .as_array()
                        .ok_or_else(bad)?
                        .iter()
                        .zip(values)
                        .map(|(name, v)| json!({"name":name,"content":v}))
                        .collect::<Vec<_>>();
                    json!({"blankAnswer":rows,"content":values.join("\n"),"imgs":[],"recs":[]})
                }
                Some(4) => json!({"content":values[0],"imgs":[],"recs":[]}),
                _ => return Err(bad()),
            };
            let mut wire = original.clone();
            wire.as_object_mut().ok_or_else(bad)?.remove("blank_names");
            wire["personAnswer"] = person;
            rows.push(wire);
        }
        Ok(json!(rows))
    }
    fn matching(&self, before: &Sheet, choices: &Choices) -> Option<bool> {
        if self.conflicting || self.data["kind"] != before.data["kind"] {
            return Some(false);
        }
        if self.data["questions_hidden"] == true {
            return None;
        }
        let current = self.data["questions"].as_array()?;
        let previous = before.data["questions"].as_array()?;
        if current.len() != previous.len()
            || current.iter().zip(previous).any(|(a, b)| {
                [
                    "id",
                    "type",
                    "title",
                    "options",
                    "blanks",
                    "images",
                    "page",
                    "required",
                    "min_choices",
                    "max_choices",
                ]
                .iter()
                .any(|k| a[k] != b[k])
            })
        {
            return Some(false);
        }
        let mut count = 0;
        for q in current {
            let Some(value) = choices.get(&string(&q["id"])) else {
                if q["my_answer"].is_array() {
                    return Some(false);
                }
                continue;
            };
            if !q["my_answer"].is_array() {
                continue;
            }
            if json!(value) != q["my_answer"] {
                return Some(false);
            }
            count += 1;
        }
        (count == choices.len()).then_some(true)
    }
}
impl Client<'_> {
    fn question_sheet(&self, c: &Course, aid: &str, quiz: bool, write: bool) -> Result<Sheet> {
        let row = self.activity(c, aid, write)?;
        self.load_sheet(c, &row, quiz, write)
    }
    pub fn poll(&self, c: &Course, aid: &str, write: bool) -> Result {
        Ok(self.question_sheet(c, aid, false, write)?.data)
    }
    pub fn class_quiz(&self, c: &Course, aid: &str) -> Result {
        Ok(self.question_sheet(c, aid, true, false)?.data)
    }
    pub fn prepare_class_quiz(&self, q: PrepareClassQuiz) -> Result {
        self.prepare_sheet(&q.course, &q.activity_id, q.answers, &q.revision, true)
    }
    pub fn prepare_poll(
        &self,
        course: &str,
        aid: &str,
        answers: Answers,
        revision: &str,
    ) -> Result {
        self.prepare_sheet(course, aid, answers, revision, false)
    }
    fn prepare_sheet(
        &self,
        course: &str,
        aid: &str,
        answers: Answers,
        revision: &str,
        quiz: bool,
    ) -> Result {
        let c = self.course(course)?;
        let data = self.question_sheet(&c, aid, quiz, true)?.data;
        if quiz || !revision.is_empty() {
            match_revision(&data, revision)?;
        }
        let choices = validate(&data, &answers)?;
        let action = match data["kind"].as_str() {
            Some("class_quiz") => "提交随堂练习",
            Some("poll") => "投票",
            _ => "提交问卷",
        };
        let kind = if quiz { "class_quiz" } else { "poll" };
        Preview {
            client: self,
            kind,
            target: json!([kind, c.key, aid]),
            label: label(action, &c, &data),
            ttl: 120,
            payload: json!({"course":c.key,"id":aid,"revision":data["revision"],"choices":choices}),
            display: json!({"form":data,"answers":choices}),
        }
        .save()
    }
    pub fn commit_poll(&self, kind: &str, b: &Value) -> Result {
        let c = self.course(&string(&b["course"]))?;
        let aid = string(&b["id"]);
        let quiz = kind == "class_quiz";
        let sheet = self.question_sheet(&c, &aid, quiz, true)?;
        match_revision(&sheet.data, &string(&b["revision"]))?;
        let choices = validate(
            &sheet.data,
            &serde_json::from_value(b["choices"].clone()).map_err(|_| bad())?,
        )?;
        let mut fields = vec![
            ("classId".to_string(), c.class.clone()),
            ("courseId".into(), c.id.clone()),
            ("activeId".into(), aid.clone()),
        ];
        let plan = if quiz {
            let status = self
                .http
                .post(format!("{MOBILE}/pptTestPaperStu/checkActiveStatus"))
                .form(&[
                    ("classId", &c.class),
                    ("activePrimaryId", &aid),
                    ("appType", &"15".to_string()),
                ])
                .single()
                .send()?;
            require(status.status == 200, "CLOSED", "未能核实当前练习状态。")?;
            let status = status.json()?;
            check_detail(&c, &aid, &status)?;
            mine::check_owner(&status, &self.who.uid)?;
            require(
                status
                    .get("activePrimaryId")
                    .is_none_or(|v| string(v) == aid),
                "ACTIVITY_CHANGED",
                "练习活动编号不符。",
            )?;
            if let Some(record) = status.get("pptUserAttend") {
                let mut state = mine::Attendance::Missing;
                state.inspect(&c, &aid, &self.who.uid, record)?;
                require(
                    state == mine::Attendance::New,
                    "ALREADY_OR_UNKNOWN",
                    "已有参与记录或状态不确定。",
                )?;
            }
            require(
                status.get("result").is_none_or(truth)
                    && int(&status["status"]) == Some(1)
                    && int(&status["type"]) == Some(42)
                    && status.get("hasAnswerPermission").is_none_or(truth),
                "CLOSED",
                "随堂练习不在答题时段。",
            )?;
            fields.extend([
                ("DB_STRATEGY".into(), "PRIMARY_KEY".into()),
                ("STRATEGY_PARA".into(), "activeId".into()),
            ]);
            self.http
                .post(format!(
                    "{MOBILE}/v2/apis/studentQuestion/doQuestionAnswering"
                ))
                .query(&fields)
                .json_body(&sheet.submission(&choices)?)
        } else if sheet.data["kind"] == "poll" {
            let (key, values) = choices.first_key_value().ok_or_else(bad)?;
            fields.push(("questionId".into(), key.clone()));
            fields.push(("option".into(), values[0].clone()));
            self.http
                .post(format!("{MOBILE}/widget/quickvote/doQuestion"))
                .form(&fields)
        } else {
            fields.insert(0, ("preventsubmit".into(), "1".into()));
            append_answers(&sheet.data, &choices, &mut fields)?;
            self.http
                .post(format!("{MOBILE}/v2/apis/studentQuestion/doQuestion"))
                .form(&fields)
        };
        crate::classroom::check_open(&sheet.data)?;
        self.begin_write()?;
        let reply = receipt(plan.single().send())?;
        let after = self.question_sheet(&c, &aid, quiz, false)?;
        let matched = after.matching(&sheet, &choices);
        let participated = after.data["participated"] == true;
        let mut r = personal_readback(reply, participated, matched != Some(false));
        r["answers_matched"] = json!(matched);
        if r["verified"] == true && matched.is_none() {
            r["message"] = json!("平台已记录本人参与，未回显完整答案。")
        }
        Ok(r)
    }
}

impl Client<'_> {
    pub(crate) fn classroom_image(&self, q: crate::catalog::ClassroomImage) -> Result {
        let c = self.course(&q.course)?;
        let row = self.activity(&c, &q.activity_id, false)?;
        if row["type_id"] == 5 && !q.form {
            return self.discussion_image(&c, &q.activity_id, &q.revision, &q.r#ref);
        }
        let sheet = if matches!(int(&row["type_id"]), Some(46 | 68)) || q.form {
            self.load_class_form(&c, &row, false)?.0
        } else {
            self.load_sheet(&c, &row, row["type_id"] == 42, false)?
        };
        match_revision(&sheet.data, &q.revision)?;
        let img = sheet
            .assets
            .into_iter()
            .find(|v| v.r#ref == q.r#ref && v.downloadable)
            .ok_or_else(|| err("NO_IMAGE", "无法核对该题图。"))?;
        reencode_image(&self.http, &img.url)
    }
}

/// Shared by classroom and coursework. Never send cookies to external image hosts.
pub(crate) fn reencode_image(http: &crate::net::Http, raw: &str) -> Result {
    use std::io::Read;
    let stream = media::download(http, raw)?;
    let mut bytes = Vec::new();
    stream
        .body
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    reencode_pixels(&bytes)
}

/// Return bounded PNG pixels only, without source metadata, URLs or embedded markup.
pub(crate) fn reencode_pixels(bytes: &[u8]) -> Result {
    use base64::Engine as _;
    use std::io::Cursor;
    require(
        bytes.len() <= 8 * 1024 * 1024,
        "TOO_LARGE",
        "题图超过大小限制。",
    )?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    require(
        matches!(
            reader.format(),
            Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
        ),
        "BAD_FILE",
        "题图暂仅支持 JPEG 或 PNG。",
    )?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    limits.max_image_width = Some(6000);
    limits.max_image_height = Some(6000);
    reader.limits(limits);
    let mut img = reader
        .decode()
        .map_err(|_| err("BAD_FILE", "题图暂仅支持 JPEG 或 PNG。"))?;
    if img.width().max(img.height()) > 1600 {
        img = img.thumbnail(1600, 1600);
    }
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| unknown())?;
    require(
        png.get_ref().len() <= 3 * 1024 * 1024,
        "TOO_LARGE",
        "题图过大。",
    )?;
    Ok(
        json!({"mime":"image/png","width":img.width(),"height":img.height(),
            "base64":base64::engine::general_purpose::STANDARD.encode(png.get_ref())}),
    )
}
