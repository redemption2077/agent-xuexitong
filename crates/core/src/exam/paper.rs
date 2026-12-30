use super::*;
use crate::catalog::Answer;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Phase {
    Instructions,
    Answering,
    Submitted,
    NeedsUser,
    Closed,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Single,
    Multiple,
    Judge,
    Blanks,
    Text,
    Compound,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Choice {
    pub label: String,
    pub text: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub(super) struct Feedback {
    pub mine: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mine_parts: Vec<String>,
    pub reference: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reference_parts: Vec<String>,
    pub analysis: String,
    pub score: String,
    pub comment: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub(super) struct Report {
    pub score: String,
    pub comment: String,
    pub can_review: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objective_score: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt_score: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_score: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retakes_allowed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retakes_used: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submitted_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submission_method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grading: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Question {
    pub id: String,
    pub kind: Kind,
    pub stem: String,
    #[serde(default)]
    pub options: Vec<Choice>,
    #[serde(default)]
    pub blanks: usize,
    #[serde(default)]
    pub answer: Option<Answer>,
    #[serde(default)]
    pub has_media: bool,
    #[serde(default)]
    pub images: Vec<media::Asset>,
    #[serde(default)]
    pub children: Vec<Question>,
    #[serde(default)]
    pub feedback: Option<Feedback>,
    #[serde(default)]
    pub upload: Vec<String>,
    #[serde(default)]
    pub answer_media: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Position {
    pub question_id: String,
    pub section: usize,
    pub ordinal: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Mark {
    pub number: usize,
    pub answered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Page {
    pub phase: Phase,
    #[serde(default)]
    pub notice: String,
    #[serde(default)]
    pub remaining: String,
    #[serde(default)]
    pub questions: Vec<Question>,
    #[serde(default)]
    pub navigation: Vec<ExamPage>,
    #[serde(default)]
    pub sheet: Vec<Mark>,
    #[serde(default)]
    pub can_submit: bool,
    #[serde(default)]
    pub can_start: bool,
    #[serde(default)]
    pub total: Option<usize>,
    #[serde(default)]
    pub busy: bool,
    #[serde(default)]
    pub report: Option<Report>,
}
impl Page {
    // This desktop preview renders editable iframes without reliably
    // persisting them. A confirmed single-page navigation does persist them.
    fn single_view_required(&self, q: &Question) -> bool {
        self.phase == Phase::Answering
            && self.navigation.contains(&ExamPage::Back)
            && self.sheet.iter().any(|m| m.position.is_some())
            && matches!(q.kind, Kind::Blanks | Kind::Text)
    }
    fn show_question(&self, q: &Question) -> Result {
        let mut out = q.show()?;
        if self.single_view_required(q) {
            out["single_view_required"] = json!(true);
        }
        for (item, child) in out["children"]
            .as_array_mut()
            .ok_or_else(unknown)?
            .iter_mut()
            .zip(&q.children)
        {
            if self.single_view_required(child) {
                item["single_view_required"] = json!(true);
            }
        }
        Ok(out)
    }
    pub fn all_items(&self) -> impl Iterator<Item = &Question> {
        self.questions
            .iter()
            .flat_map(|q| std::iter::once(q).chain(q.children.iter()))
    }
    pub fn items_mut(&mut self) -> impl Iterator<Item = &mut Question> {
        self.questions.iter_mut().flat_map(|q| {
            if q.children.is_empty() {
                std::slice::from_mut(q).iter_mut()
            } else {
                q.children.iter_mut()
            }
        })
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Screen {
    pub key: String,
    pub name: String,
    pub window_id: String,
    pub binding: String,
    pub page: Page,
}
fn invalid_answer() -> Problem {
    err(
        "BAD_ANSWER",
        "请使用题目显示的选项字母、判断值、非空文本或对应空位数的数组。",
    )
}
impl Question {
    fn normalize(&self, a: &Answer) -> Result<Answer> {
        require(
            !self.answer_media,
            "UNKNOWN_WIDGET",
            "本题已有图片或录音，请在原窗口核对，以免覆盖。",
        )?;
        let values = match a {
            Answer::Text(s) => vec![s.trim().to_string()],
            Answer::Parts(v) => v.iter().map(|s| s.trim().to_owned()).collect(),
        };
        if values.is_empty()
            || values
                .iter()
                .any(|s| s.is_empty() || s.chars().count() > 16000 || clean(s, 16000) != *s)
        {
            return Err(invalid_answer());
        }
        let first = &values[0];
        match self.kind {
            Kind::Judge if values.len() == 1 => {
                let label = match first.to_lowercase().as_str() {
                    "正确" | "对" | "true" | "√" => "true",
                    "错误" | "错" | "false" | "×" => "false",
                    _ => return Err(invalid_answer()),
                };
                require(
                    self.options.iter().any(|c| c.label == label),
                    "BAD_ANSWER",
                    "此判断选项不存在。",
                )?;
                Ok(Answer::Text(label.into()))
            }
            Kind::Single | Kind::Multiple => {
                let mut options = BTreeSet::new();
                if self.options.len() < 2
                    || self.options.len() > 26
                    || self.options.iter().any(|o| {
                        o.label.len() != 1
                            || !o.label.as_bytes()[0].is_ascii_uppercase()
                            || !options.insert(o.label.as_str())
                    })
                {
                    return Err(err(
                        "UNKNOWN_WIDGET",
                        "选项缺失或不唯一，请在官方页面核对。",
                    ));
                }
                let pieces = if values.len() == 1 && self.kind == Kind::Multiple {
                    first
                        .chars()
                        .filter(|c| !c.is_whitespace() && !matches!(c, ',' | '，' | '、'))
                        .map(|c| c.to_string())
                        .collect::<Vec<_>>()
                } else {
                    values
                };
                let mut picks = BTreeSet::new();
                for s in &pieces {
                    let label = s.to_ascii_uppercase();
                    if !options.contains(label.as_str()) || !picks.insert(label) {
                        return Err(invalid_answer());
                    }
                }
                if picks.is_empty() || (self.kind == Kind::Single && picks.len() != 1) {
                    return Err(invalid_answer());
                }
                if self.kind == Kind::Single {
                    Ok(Answer::Text(
                        picks.into_iter().next().ok_or_else(invalid_answer)?,
                    ))
                } else {
                    Ok(Answer::Parts(picks.into_iter().collect()))
                }
            }
            Kind::Blanks if matches!(a, Answer::Parts(_)) && values.len() == self.blanks => {
                Ok(Answer::Parts(values))
            }
            Kind::Text if matches!(a, Answer::Text(_)) => Ok(Answer::Text(first.clone())),
            Kind::Compound => Err(err("BAD_ANSWER", "请按小题编号逐项作答。")),
            Kind::Unsupported => Err(err("UNKNOWN_WIDGET", "此题需要在官方页面作答。")),
            _ => Err(invalid_answer()),
        }
    }
    pub fn answered(&self) -> bool {
        if self.kind == Kind::Compound {
            return !self.children.is_empty() && self.children.iter().all(Self::answered);
        }
        self.answer
            .as_ref()
            .is_some_and(|a| self.normalize(a).is_ok())
    }
}
impl Question {
    pub fn show(&self) -> Result {
        let mut out = json!(self);
        out["images"] = json!(
            self.images
                .iter()
                .enumerate()
                .map(|(n, v)| { Ok(json!({"slot":v.slot,"name":v.name,"ref":v.key(&self.id,n)?})) })
                .collect::<Result<Vec<_>>>()?
        );
        out["children"] = Value::Array(
            self.children
                .iter()
                .map(Self::show)
                .collect::<Result<Vec<_>>>()?,
        );
        Ok(out)
    }
}
impl Screen {
    pub fn verify(&self) -> Result<()> {
        if self.key.len() != 64
            || !self.key.bytes().all(|c| c.is_ascii_hexdigit())
            || self.name.is_empty()
            || self.window_id.len() != 32
            || self.binding.is_empty()
        {
            return Err(unknown());
        }
        let p = &self.page;
        let mut ids = BTreeSet::new();
        require(
            p.questions.len() <= 500
                && p.questions
                    .iter()
                    .all(|q| is_id(&q.id) && ids.insert(&q.id)),
            "EXAM_STRUCTURE",
            "题号重复或缺失，请在官方页面检查。",
        )?;
        require(
            p.all_items().count() <= 1000
                && p.all_items().map(|q| q.images.len()).sum::<usize>() <= 200
                && p.questions.iter().all(|q| {
                    (q.kind == Kind::Compound) != q.children.is_empty()
                        && q.children.len() <= 100
                        && q.children.iter().enumerate().all(|(i, child)| {
                            child.children.is_empty()
                                && child.kind != Kind::Compound
                                && child.id == format!("{}.{}", q.id, i + 1)
                        })
                })
                && p.all_items().all(|q| {
                    q.images.iter().all(|i| {
                        i.source.len() <= 16384 && i.name.len() <= 512 && i.slot.len() <= 48
                    }) && (p.phase == Phase::Submitted || q.feedback.is_none())
                })
                && (p.phase == Phase::Submitted || p.report.is_none()),
            "EXAM_STRUCTURE",
            "题目、分项或题图结构有误。",
        )?;
        if p.sheet.iter().any(|mark| mark.position.is_some()) {
            let mut seen = BTreeSet::new();
            let (mut group, mut index) = (0, 0);
            for item in &p.sheet {
                let pos = item.position.as_ref().ok_or_else(unknown)?;
                if pos.section == group + 1 {
                    group += 1;
                    index = 0
                }
                index += 1;
                require(
                    group > 0
                        && pos.section == group
                        && pos.ordinal == index
                        && is_id(&pos.question_id)
                        && seen.insert(&pos.question_id),
                    "EXAM_STRUCTURE",
                    "答题卡分区、题序或题号不一致。",
                )?;
            }
            require(
                p.questions.iter().all(|q| seen.contains(&q.id))
                    && (p.questions.len() != p.sheet.len()
                        || p.questions.iter().zip(&p.sheet).all(|(q, m)| {
                            m.position
                                .as_ref()
                                .is_some_and(|pos| pos.question_id == q.id)
                        })),
                "EXAM_STRUCTURE",
                "试题和答题卡对应关系已改变。",
            )?;
        }
        require(
            p.sheet.len() <= 500
                && p.sheet.iter().enumerate().all(|(i, m)| m.number == i + 1)
                && p.total.is_none_or(|n| {
                    (1..=500).contains(&n)
                        && n >= p.questions.len()
                        && (p.sheet.is_empty() || n == p.sheet.len())
                }),
            "EXAM_STRUCTURE",
            "答题卡编号、总数或页面题量不一致。",
        )
    }
    pub fn revision(&self, scope: &str) -> Result<String> {
        self.verify()?;
        let mut view = self.clone();
        // Natural countdown ticks do not invalidate a preview. Expiry changes phase.
        view.page.remaining.clear();
        fingerprint(&(scope, view))
    }
    fn marks(&self) -> Vec<Mark> {
        let p = &self.page;
        if p.phase != Phase::Answering {
            return vec![];
        }
        if !p.sheet.is_empty() {
            let mut marks = p.sheet.clone();
            if p.questions.len() == marks.len() {
                for (mark, q) in marks.iter_mut().zip(&p.questions) {
                    if (q.kind == Kind::Compound
                        || (mark.position.is_some()
                            && q.kind != Kind::Unsupported
                            && !q.answer_media))
                        && !q.answered()
                    {
                        mark.answered = false;
                    }
                }
            }
            return marks;
        }
        if p.total == Some(p.questions.len()) {
            return p
                .questions
                .iter()
                .enumerate()
                .map(|(i, q)| Mark {
                    number: i + 1,
                    answered: q.answered(),
                    position: None,
                })
                .collect();
        }
        vec![]
    }
    fn missing(&self) -> Vec<usize> {
        self.marks()
            .into_iter()
            .filter_map(|m| (!m.answered).then_some(m.number))
            .collect()
    }
    pub fn show(&self, scope: &str) -> Result {
        self.verify()?;
        let mut v = json!(self.page);
        v["questions"] = Value::Array(
            self.page
                .questions
                .iter()
                .map(|q| self.page.show_question(q))
                .collect::<Result<Vec<_>>>()?,
        );
        v["window_id"] = json!(self.window_id);
        v["exam_key"] = json!(self.key);
        // Distinguish another attempt at the same paper without publishing
        // the platform's relation, session or user identifiers.
        if let Ok((paper, attempt)) = serde_json::from_str::<(String, String)>(&self.binding)
            && is_id(&paper)
            && is_id(&attempt)
        {
            v["attempt_ref"] = json!(fingerprint(&(scope, &self.key, &self.binding))?);
        }
        v["name"] = json!(self.name);
        v["revision"] = json!(self.revision(scope)?);
        v["sheet"] = json!(self.marks());
        v["missing"] = json!(self.missing());
        v["complete_sheet"] = json!(self.complete_sheet());
        Ok(v)
    }
    fn complete_sheet(&self) -> bool {
        let marks = self.marks();
        !marks.is_empty() && self.page.total == Some(marks.len())
    }
    pub fn validate(&self, scope: &str, revision: &str, op: Operation) -> Result<Operation> {
        require(
            revision == self.revision(scope)?,
            "STALE",
            "试卷或已填答案已变化，请重新读取当前页面。",
        )?;
        let p = &self.page;
        require(!p.busy, "EXAM_BUSY", "平台正在保存或切页，请稍后读取。")?;
        if op == Operation::Review {
            require(
                p.phase == Phase::Submitted && p.report.as_ref().is_some_and(|r| r.can_review),
                "REVIEW_UNAVAILABLE",
                "官方页面没有唯一可用的试卷回看入口。",
            )?;
            return Ok(op);
        }
        if op == Operation::Start {
            require(
                p.phase == Phase::Instructions && p.can_start,
                "OFFICIAL_REQUIRED",
                "请本人查看考试说明并完成必要的验证，不能重复开考。",
            )?;
            return Ok(op);
        }
        require(
            p.phase == Phase::Answering,
            "NOT_ANSWERING",
            "当前窗口不在可作答阶段。",
        )?;
        match &op {
            Operation::Start | Operation::Review => unreachable!(),
            Operation::Image(photo) => {
                let q = p
                    .all_items()
                    .find(|q| q.id == photo.question_id)
                    .ok_or_else(|| err("QUESTION_MISSING", "题号不在当前页。"))?;
                require(
                    q.kind == Kind::Text
                        && !q.answer_media
                        && q.upload.contains(&photo.mime)
                        && (1..=media::PHOTO_LIMIT).contains(&photo.bytes),
                    "UPLOAD_UNAVAILABLE",
                    "此题没有可核对的空白图片上传控件，或格式不符。",
                )?;
            }
            Operation::Page(direction) => require(
                p.navigation.contains(direction),
                "NO_PAGE",
                "当前页面没有这个翻页操作。",
            )?,
            Operation::Save(answers) => {
                require(
                    !answers.is_empty(),
                    "MISSING",
                    "请为本页至少一道题提供答案。",
                )?;
                let mut normalized = Answers::new();
                for (id, answer) in answers {
                    let q = p
                        .all_items()
                        .find(|q| q.id == *id)
                        .ok_or_else(|| err("QUESTION_MISSING", "题号不在当前页。"))?;
                    require(
                        !q.stem.is_empty() || q.has_media,
                        "EXAM_STRUCTURE",
                        "题干不完整。",
                    )?;
                    require(
                        !p.single_view_required(q),
                        "SINGLE_VIEW_REQUIRED",
                        "该预览页的填空和简答可能在切页后丢失。请返回单题填写，翻页后再读回核对。",
                    )
                    .map_err(|e| e.with(json!({"question_id":id})))?;
                    let a = q
                        .normalize(answer)
                        .map_err(|e| e.with(json!({"question_id":id})))?;
                    normalized.insert(id.clone(), a);
                }
                return Ok(Operation::Save(normalized));
            }
            Operation::Submit { allow_incomplete } => {
                require(
                    p.can_submit && self.complete_sheet(),
                    "EXAM_REVIEW_REQUIRED",
                    "请先打开完整答题卡或整卷预览核对。",
                )?;
                let missing = self.missing();
                if !allow_incomplete && !missing.is_empty() {
                    return Err(
                        err("INCOMPLETE", "存在未答题，未交卷。").with(json!({"missing":missing}))
                    );
                }
            }
        }
        Ok(op)
    }
    pub fn review(&self, op: &Operation) -> Result {
        let mut data = json!({"exam":self.name,"operation":op.kind().1,"remaining":self.page.remaining,"window_id":self.window_id});
        match op {
            Operation::Review => {
                data["notice"] = json!("只打开已交考试的试卷详情。可见范围由平台决定。");
            }
            Operation::Image(photo) => {
                data["photo"] = json!(photo);
                let q = self
                    .page
                    .all_items()
                    .find(|q| q.id == photo.question_id)
                    .ok_or_else(bad)?;
                data["question"] = q.show()?;
                data["notice"] = json!(if photo.resized {
                    "图片已缩小到预览标明的尺寸并去除元数据。确认后交给官方页面，可能立即上传并暂存，不会点击交卷。"
                } else {
                    "将去除元数据并按原格式重新编码的图片交给官方页面，可能立即上传并暂存，不会点击交卷。"
                });
            }
            Operation::Start => {
                data["notice"] = json!("确认后将开始计时。");
            }
            Operation::Page(dir) => {
                data["direction"] = json!(dir);
                data["notice"] = json!("切页可能触发平台暂存。");
            }
            Operation::Save(answers) => {
                data["answers"] = json!(answers);
                data["questions"] = Value::Array(
                    self.page
                        .all_items()
                        .filter(|q| answers.contains_key(&q.id))
                        .map(Question::show)
                        .collect::<Result<Vec<_>>>()?,
                );
                data["notice"] = json!("填写并尝试暂存。不会点击交卷。");
            }
            Operation::Submit { allow_incomplete } => {
                data["total"] = json!(self.page.total);
                data["missing"] = json!(self.missing());
                data["allow_incomplete"] = json!(allow_incomplete);
                data["sheet"] = json!(self.marks());
                data["visible_answers"] = json!(
                    self.page
                        .all_items()
                        .filter(|q| q.children.is_empty())
                        .map(|q| (&q.id, &q.answer))
                        .collect::<std::collections::BTreeMap<_, _>>()
                );
                data["notice"] =
                    json!("将正式提交整份试卷，可能无法修改。请在官方窗口核对全部答案。");
            }
        }
        Ok(data)
    }
}
