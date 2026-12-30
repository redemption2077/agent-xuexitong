//! Stateless copies of learner-visible text. Reading a paper never writes a review cache.
use super::*;
use crate::{catalog::Answer, courses::Course};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    #[default]
    Personal,
    Mistake,
    Homework,
    Exam,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Single,
    Multiple,
    Judge,
    Blanks,
    #[default]
    Text,
}
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Choice {
    label: String,
    text: String,
}
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Material {
    pub stem: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub course: String,
    #[serde(default)]
    pub course_name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    question_id: String,
    #[serde(default)]
    material: String,
    #[serde(default)]
    options: Vec<Choice>,
    #[serde(default)]
    blanks: usize,
    #[serde(default)]
    pub reference: Option<Answer>,
    #[serde(default)]
    pub analysis: String,
    #[serde(default)]
    pub previous: Option<Answer>,
    #[serde(default)]
    has_media: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    proof: String,
}

fn answer_text(a: &Value) -> Option<Answer> {
    let raw = serde_json::from_value::<Answer>(a.clone()).ok()?;
    let absent = |s: &str| {
        matches!(
            s.trim(),
            "" | "-"
                | "—"
                | "未公布"
                | "暂未公布"
                | "不公开"
                | "不可查看"
                | "未开放"
                | "暂无"
                | "无参考答案"
                | "暂不显示"
        )
    };
    match &raw {
        Answer::Text(s) if absent(s) => None,
        Answer::Parts(parts) if parts.iter().all(|s| absent(s)) => None,
        _ => Some(raw),
    }
}

fn clean_answer(answer: &Answer) -> Result<()> {
    let values = match answer {
        Answer::Text(s) => std::slice::from_ref(s),
        Answer::Parts(v) => v.as_slice(),
    };
    require(
        !values.is_empty()
            && values.len() <= 100
            && values.iter().map(String::len).sum::<usize>() <= 48000,
        "BAD_REVIEW_ANSWER",
        "答案项数量或长度异常。",
    )?;
    for s in values {
        text(s, 16000)?;
    }
    Ok(())
}
impl Material {
    fn binding(&self, c: &Client<'_>) -> Result<String> {
        fingerprint(&("review-material-1", &c.scope, c.app.account_id(), self))
    }
    pub fn verify_source(&mut self, c: &Client<'_>) -> Result<()> {
        let receipt = std::mem::take(&mut self.proof);
        if self.source == Source::Personal {
            require(
                receipt.is_empty()
                    && self.previous.is_none()
                    && !self.has_media
                    && self.question_id.is_empty(),
                "BAD_REVIEW",
                "手工题目仅接受本人提供的材料。",
            )?;
        } else {
            require(
                !receipt.is_empty() && self.binding(c)? == receipt,
                "STALE_SOURCE",
                "来源、题目或登录账号已变化，请重新读取本人可见的原题。",
            )?;
        }
        self.validate()?;
        require(
            self.source != Source::Personal
                || self.reference.is_none()
                || self.kind == Kind::Text
                || self.key().is_some(),
            "BAD_REFERENCE",
            "本人参考答案与题型、选项或空位不匹配。",
        )?;
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        valid_course(&self.course)?;
        for (value, limit) in [
            (&self.stem, 16000),
            (&self.title, 256),
            (&self.material, 24000),
            (&self.analysis, 16000),
            (&self.course_name, 180),
            (&self.question_id, 100),
        ] {
            text(value, limit)?;
        }
        require(
            !empty_text(&self.stem)
                && (!self.course.is_empty() || self.course_name.is_empty())
                && self.proof.is_empty()
                && self.options.len() <= 26
                && if self.kind == Kind::Blanks {
                    (1..=100).contains(&self.blanks)
                } else {
                    self.blanks == 0
                },
            "BAD_REVIEW",
            "请核对题干、课程、选项和空位数量。",
        )?;
        let mut labels = BTreeSet::new();
        for item in &self.options {
            text(&item.text, 3000)?;
            require(
                item.label.len() == 1
                    && item.label.as_bytes()[0].is_ascii_uppercase()
                    && labels.insert(&item.label)
                    && !empty_text(&item.text),
                "BAD_REVIEW",
                "选项须有唯一的大写字母和非空正文。",
            )?;
        }
        require(
            if matches!(self.kind, Kind::Single | Kind::Multiple) {
                self.options.len() >= 2
            } else {
                self.options.is_empty()
            },
            "BAD_REVIEW",
            "选择题至少提供两个选项，其他题型不需要选项。",
        )?;
        for answer in self.reference.iter().chain(&self.previous) {
            clean_answer(answer)?;
        }
        require(
            serde_json::to_vec(self).map_err(|_| bad())?.len() <= 80 * 1024,
            "TOO_LARGE",
            "单题材料过大。",
        )?;
        Ok(())
    }
    pub fn identity(&self) -> Result<String> {
        fingerprint(&(
            self.source,
            &self.course,
            &self.title,
            &self.question_id,
            self.kind,
            &self.stem,
            &self.material,
            &self.options,
            self.blanks,
        ))
    }
    pub fn prompt(&self) -> Value {
        json!({"source":self.source,"kind":self.kind,"stem":self.stem,"material":self.material,"title":self.title,
            "course":self.course,"course_name":self.course_name,"options":self.options,"blanks":self.blanks,"has_media":self.has_media,
            "has_reference":self.reference.is_some(),"can_check":self.key().is_some()})
    }
    pub fn compare(&self, answer: &Answer) -> Result<(Answer, Option<bool>)> {
        let normalized = self.normalize(answer)?;
        let correct = self.key().map(|key| key == normalized);
        Ok((normalized, correct))
    }
    fn key(&self) -> Option<Answer> {
        if self.kind == Kind::Text {
            return None;
        }
        let reference = self.reference.as_ref()?;
        if self.kind == Kind::Blanks && !matches!(reference, Answer::Parts(_)) {
            return None;
        }
        self.normalize(reference).ok()
    }
    fn normalize(&self, answer: &Answer) -> Result<Answer> {
        let invalid = || {
            err(
                "BAD_REVIEW_ANSWER",
                "请按题型选用有效选项，或填写所有空位。",
            )
        };
        clean_answer(answer)?;
        let values = match answer {
            Answer::Text(t) => vec![t.trim().to_owned()],
            Answer::Parts(v) => v.iter().map(|s| s.trim().to_owned()).collect(),
        };
        if values.is_empty() || values.iter().any(|s| empty_text(s)) {
            return Err(invalid());
        }
        match self.kind {
            Kind::Judge if values.len() == 1 => match values[0].to_lowercase().as_str() {
                "true" | "正确" | "对" | "√" | "是" => Ok(Answer::Text("正确".into())),
                "false" | "错误" | "错" | "×" | "否" => Ok(Answer::Text("错误".into())),
                _ => Err(invalid()),
            },
            Kind::Single | Kind::Multiple => {
                let mut picks = BTreeSet::new();
                for part in values {
                    for label in part
                        .chars()
                        .filter(|c| !c.is_whitespace() && !matches!(c, ',' | '，' | '、'))
                    {
                        let normalized = label.to_ascii_uppercase().to_string();
                        if !self.options.iter().any(|o| o.label == normalized)
                            || !picks.insert(normalized)
                        {
                            return Err(invalid());
                        }
                    }
                }
                if picks.is_empty() || self.kind == Kind::Single && picks.len() != 1 {
                    return Err(invalid());
                }
                if self.kind == Kind::Single {
                    Ok(Answer::Text(picks.into_iter().next().ok_or_else(invalid)?))
                } else {
                    Ok(Answer::Parts(picks.into_iter().collect()))
                }
            }
            Kind::Blanks if values.len() == self.blanks => Ok(Answer::Parts(values)),
            Kind::Text if values.len() == 1 => Ok(Answer::Text(values[0].clone())),
            _ => Err(invalid()),
        }
    }
}

fn options(q: &Value) -> Option<Vec<Choice>> {
    let rows = q["options"].as_array()?;
    if !(2..=26).contains(&rows.len()) {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut out = vec![];
    for (i, option) in rows.iter().enumerate() {
        let (key, body) = if let Some(s) = option.as_str() {
            let mut chars = s.trim().chars();
            let first = chars.next()?;
            if first.is_ascii_uppercase()
                && chars
                    .next()
                    .is_some_and(|x| matches!(x, '.' | '．' | '、' | ':' | '：'))
            {
                (first.to_string(), chars.as_str().trim().to_owned())
            } else {
                (((b'A' + i as u8) as char).to_string(), s.to_string())
            }
        } else {
            (string(&option["label"]), string(&option["text"]))
        };
        if key.len() != 1
            || !key.as_bytes()[0].is_ascii_uppercase()
            || !seen.insert(key.clone())
            || empty_text(&body)
        {
            return None;
        }
        out.push(Choice {
            label: key,
            text: body,
        });
    }
    Some(out)
}

impl Client<'_> {
    fn copy_material(
        &self,
        q: &mut Value,
        source: Source,
        course: Option<&Course>,
        title: &str,
        parent: &str,
        marked: bool,
    ) -> Result<()> {
        // The input is already a public question from this request. No raw HTML, files, URLs,
        // hidden fields, or other learners' submissions are fetched or stored here.
        let data = public(q.clone());
        let mut kind = match (int(&data["type"]), first(&data, &["kind", "type"]).as_str()) {
            (Some(0), _) | (_, "单选题" | "单选" | "single") => Kind::Single,
            (Some(1), _) | (_, "多选题" | "多选" | "multiple") => Kind::Multiple,
            (Some(3), _) | (_, "判断题" | "判断" | "judge") => Kind::Judge,
            (Some(2), _) | (_, "填空题" | "填空" | "blanks") => Kind::Blanks,
            _ => Kind::Text,
        };
        let mut stem = string(&data["stem"]);
        if empty_text(&stem) {
            return Ok(());
        }
        let mut choices = vec![];
        if matches!(kind, Kind::Single | Kind::Multiple) {
            if let Some(list) = options(&data) {
                choices = list;
            } else {
                kind = Kind::Text;
                if let Some(list) = data["options"].as_array() {
                    for item in list {
                        stem.push('\n');
                        stem.push_str(
                            item.as_str()
                                .or_else(|| item["text"].as_str())
                                .unwrap_or_default(),
                        );
                    }
                }
            }
        }
        let blanks = if kind == Kind::Blanks {
            data["blanks"].as_u64().unwrap_or(0) as usize
        } else {
            0
        };
        if kind == Kind::Blanks && blanks == 0 {
            kind = Kind::Text;
        }
        let result = if source == Source::Exam {
            &data["feedback"]
        } else {
            &data
        };
        let mut item = Material {
            source,
            kind,
            stem,
            title: clean(title, 256),
            course: course.map(|c| c.key.clone()).unwrap_or_default(),
            course_name: course.map(|c| clean(&c.name, 180)).unwrap_or_default(),
            question_id: string(&data["id"]),
            material: if parent.is_empty() {
                string(&data["material"])
            } else {
                parent.to_owned()
            },
            options: choices,
            blanks,
            reference: if marked {
                answer_text(
                    &result[if source == Source::Exam {
                        "reference"
                    } else {
                        "correct_answer"
                    }],
                )
            } else {
                None
            },
            previous: if marked {
                answer_text(
                    &result[if source == Source::Exam {
                        "mine"
                    } else {
                        "my_answer"
                    }],
                )
            } else {
                None
            },
            analysis: if marked {
                string(&result["analysis"])
            } else {
                String::new()
            },
            has_media: truth(&data["has_media"])
                || data["resources"].as_array().is_some_and(|a| !a.is_empty()),
            proof: String::new(),
        };
        if item.validate().is_err() {
            return Ok(());
        }
        item.proof = item.binding(self)?;
        q["review_material"] = json!(item);
        Ok(())
    }
    pub(crate) fn review_mistakes(&self, c: &Course, items: &mut Value) -> Result<()> {
        for q in items.as_array_mut().ok_or_else(unknown)? {
            self.copy_material(q, Source::Mistake, Some(c), "平台错题", "", true)?;
        }
        Ok(())
    }
    pub(crate) fn review_homework(&self, c: &Course, form: &mut Value, marked: bool) -> Result<()> {
        let title = string(&form["title"]);
        for q in form["questions"].as_array_mut().ok_or_else(unknown)? {
            self.copy_material(q, Source::Homework, Some(c), &title, "", marked)?;
        }
        Ok(())
    }
    pub(crate) fn review_exam(&self, form: &mut Value) -> Result<()> {
        if form["phase"] != "submitted" || !form["report"].is_object() {
            return Ok(());
        }
        let title = string(&form["name"]);
        for q in form["questions"].as_array_mut().ok_or_else(unknown)? {
            if q["kind"] == "compound" {
                let material = string(&q["stem"]);
                for child in q["children"].as_array_mut().ok_or_else(unknown)? {
                    self.copy_material(child, Source::Exam, None, &title, &material, true)?;
                }
            } else {
                self.copy_material(q, Source::Exam, None, &title, "", true)?;
            }
        }
        Ok(())
    }
}
