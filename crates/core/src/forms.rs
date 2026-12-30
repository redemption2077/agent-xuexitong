//! Work widgets are parsed as inert HTML. Only validated identifiers are bound to the write.
use crate::{
    catalog::{Answer, Answers},
    common::*,
    courses::Course,
    dom::{self, attr, sel, text},
    net::{self, MOOC},
};
use regex::Regex;
use scraper::{ElementRef, Html};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
use url::Url;
mod questions;
pub(crate) mod retained;
pub(crate) mod visible;
pub(crate) type Fields = BTreeMap<String, String>;

#[derive(Serialize)]
pub(crate) struct Resource {
    pub name: String,
    pub downloadable: bool,
    pub r#ref: String,
    #[serde(skip)]
    pub url: String,
}
#[derive(Serialize, PartialEq, Eq)]
pub(crate) struct Child {
    pub parent: String,
    pub item: String,
    pub ty: i32,
}
#[derive(Serialize)]
pub(crate) struct Question {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: i32,
    kind: &'static str,
    stem: String,
    options: Vec<String>,
    pub blanks: usize,
    pub left: Vec<String>,
    pub material: String,
    pub resources: Vec<usize>,
    pub can_attach: bool,
    pub retained_files: Vec<retained::SavedFile>,
    pub my_answer: Option<Answer>,
    #[serde(flatten)]
    pub feedback: serde_json::Map<String, Value>,
    #[serde(skip)]
    pub child: Option<Child>,
    #[serde(skip)]
    pub wire: Vec<String>,
}
impl Question {
    pub fn top(&self) -> &str {
        self.child.as_ref().map_or(&self.id, |c| &c.parent)
    }
    pub fn mapped_choice(&self, value: &str) -> Result<String> {
        let mut raw = value
            .bytes()
            .map(|b| {
                let i = b.checked_sub(b'A').ok_or_else(bad)?;
                self.wire.get(i as usize).cloned().ok_or_else(bad)
            })
            .collect::<Result<Vec<_>>>()?;
        raw.sort();
        Ok(raw.concat())
    }
}
pub(crate) struct Form {
    pub page: Url,
    pub title: String,
    pub item: String,
    pub quiz: bool,
    pub fields: Fields,
    control_digest: String,
    pub action: Option<Url>,
    pub upload: Option<Url>,
    pub resources: Vec<Resource>,
    pub questions: Vec<Question>,
    pub issues: Vec<String>,
    pub meta: Value,
    pub scope: String,
    pub can_draft: bool,
}
fn kind(n: i32) -> &'static str {
    match n {
        0 => "单选",
        1 => "多选",
        2 => "填空",
        3 => "判断",
        4 => "简答",
        5 => "名词解释",
        6 => "论述",
        7 => "计算",
        8 => "文本",
        9 => "完形",
        10 => "阅读",
        11 => "连线",
        13 => "排序",
        15 => "阅读理解",
        17 => "编程",
        19 => "复合",
        22 => "附件",
        26 => "作文",
        _ => "未知",
    }
}
pub(crate) fn rich(n: i32) -> bool {
    matches!(n, 4..=8 | 17 | 22 | 26)
}
pub(crate) fn asset(n: ElementRef<'_>, index: usize) -> Result<Resource> {
    static IMAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/(?:star[34]|pic)/[a-zA-Z0-9._/-]+$").unwrap());
    static FILE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/download/[a-zA-Z0-9_-]+$").unwrap());
    let get = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| n.attr(k).filter(|s| !s.is_empty()))
    };
    let image = n.value().name() == "img";
    let raw = get(&["data-original", "data-src", "src", "href"]).unwrap_or_default();
    let mut label = get(&["filename", "download", "alt", "title"])
        .map(str::to_owned)
        .unwrap_or_else(|| text(n));
    if label.is_empty() {
        label = if image { "题图" } else { "附件" }.to_string();
    }
    let upgraded = raw
        .strip_prefix("http://")
        .map(|rest| format!("https://{rest}"));
    let parsed = net::join(MOOC, upgraded.as_deref().unwrap_or(raw), true).ok();
    let path = parsed.as_ref().map(|v| v.path()).unwrap_or_default();
    let host = parsed.as_ref().and_then(Url::host_str).unwrap_or("");
    let ok = (image
        && matches!(
            host,
            "image.chaoxing.com" | "p.ananas.chaoxing.com" | "p.chaoxing.com" | "p.cldisk.com"
        )
        && IMAGE.is_match(path)
        && !path.ends_with('/'))
        || (host == "d0.cldisk.com" && FILE.is_match(path));
    // The query or an attachment object id can select a different file at the
    // same path. Hash the locator even for resources we cannot download.
    let key = fingerprint(&(
        index,
        &label,
        raw,
        n.value().name(),
        [
            "objectid",
            "data-objectid",
            "data-id",
            "src",
            "href",
            "data-src",
            "data-original",
        ]
        .map(|key| n.attr(key)),
    ))?;
    Ok(Resource {
        name: clean(&label, 160),
        r#ref: key[..18].to_string(),
        downloadable: ok,
        url: if ok {
            parsed.map(|s| s.into()).unwrap_or_default()
        } else {
            String::new()
        },
    })
}
fn field_key(n: ElementRef<'_>) -> &str {
    n.attr("name")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| attr(n, "id"))
}
pub(crate) fn valid_action(u: &Url) -> Result<()> {
    static ROUTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^/(?:mooc-ans/)?(?:mooc2/)?work/addStudentWorkNew(?:Web)?$").unwrap()
    });
    net::safe(u.as_str(), false)?;
    require(
        u.host_str() == Some("mooc1.chaoxing.com") && ROUTE.is_match(u.path()),
        "BAD_FORM",
        "不支持此作业提交地址。",
    )
}
impl Form {
    pub fn parse(
        page: Url,
        raw: &str,
        title: String,
        item: String,
        quiz: bool,
        write: bool,
    ) -> Result<Self> {
        static KEY: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[A-Za-z_][a-zA-Z0-9_]{0,60}$").unwrap());
        static COUNT: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"totalQuestionNum=([a-zA-Z0-9_-]+)").unwrap());
        static UP: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"imageUrl\s*=\s*ServerHost\.uploadDomain\s*\+\s*["'](/ueditorupload/upload(?:\?[^#\s"']*)?)["']"#).unwrap()
        });
        let doc = Html::parse_document(raw);
        require(
            doc.select(&sel(
                ".verify-mask,.captcha:not([hidden]),iframe[src*='antispiderShowVerify']",
            ))
            .next()
            .is_none(),
            "VERIFICATION",
            "请本人在官方客户端完成验证。",
        )?;
        let mut issues = vec![];
        let holders = doc
            .select(&sel(
                "form#form1,form#submitForm,form[action*='addStudentWorkNew']",
            ))
            .collect::<Vec<_>>();
        if write && holders.len() != 1 {
            issues.push("没有唯一的作业表单。".to_owned());
        }
        let holder = holders
            .first()
            .copied()
            .unwrap_or_else(|| doc.root_element());
        let mut fields = Fields::new();
        let scripts = doc
            .select(&sel("script:not([src])"))
            .filter(|n| !visible::inside_question(*n))
            .map(|s| s.text().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        for e in holder.select(&sel("input[type='hidden']")) {
            let key = field_key(e);
            if !KEY.is_match(key) {
                continue;
            }
            let value = attr(e, "value");
            if let Some(old) = fields.insert(key.to_owned(), value.to_owned())
                && old != value
            {
                issues.push("表单内存在相互冲突的字段。".into());
            }
        }
        for e in holder.select(&sel("textarea[id^=answer],textarea[name^=answer]")) {
            let key = field_key(e);
            if !KEY.is_match(key) || !key.starts_with("answer") {
                continue;
            }
            let value = e.text().collect::<String>();
            if let Some(old) = fields.get(key)
                && !old.is_empty()
                && !value.is_empty()
                && *old != value
            {
                issues.push("原有作答内容不一致。".into());
            } else if !value.is_empty() || !fields.contains_key(key) {
                fields.insert(key.into(), value);
            }
        }
        for e in doc.select(&sel(
            "input#standardEnc,input#enc_work,input#totalQuestionNum,input#workAnswerId",
        )) {
            fields
                .entry(attr(e, "id").into())
                .or_insert_with(|| attr(e, "value").to_owned());
        }
        if let Some(c) = COUNT.captures(&scripts) {
            fields
                .entry("totalQuestionNum".into())
                .or_insert_with(|| c[1].into());
        }
        let action = if write && let Some(a) = holder.attr("action").filter(|s| !s.is_empty()) {
            let u = net::join(page.as_str(), a, false)?;
            valid_action(&u)?;
            Some(u)
        } else {
            None
        };
        let upload = UP.captures(&scripts).and_then(|c| {
            net::safe(&format!("{MOOC}/upload-ans{}", dom::unescape(&c[1])), false).ok()
        });
        let meta = visible::details(&doc);
        // Bind the controls before bind() fills in missing default values.
        let control_digest = fingerprint(&(
            ["id", "name", "method", "action", "enctype"].map(|key| holder.attr(key)),
            &fields,
            holder
                .select(&sel("input,textarea,select,button"))
                .map(|node| {
                    (
                        node.value().name(),
                        [
                            "name",
                            "id",
                            "type",
                            "disabled",
                            "required",
                            "formaction",
                            "formmethod",
                        ]
                        .map(|key| node.attr(key)),
                    )
                })
                .collect::<Vec<_>>(),
        ))?;
        let review = !write
            && (page.path().ends_with("/view")
                || page.path().ends_with("/viewWork")
                || page.path().ends_with("/record-detail")
                || (quiz
                    && doc
                        .select(&sel(".mark_answer,.Py_answer,.stuAnswerContent"))
                        .any(visible::shown)));
        let can_draft = write
            && (!quiz
                || doc
                    .select(&sel("button,a,input[type=button]"))
                    .filter(|n| visible::shown(*n))
                    .any(|e| {
                        visible::text_of(e).contains("暂存") || attr(e, "value").contains("暂存")
                    }));
        let (questions, resources) = questions::parse(
            holder,
            &fields,
            write,
            review,
            upload.is_some(),
            &meta,
            &mut issues,
        )?;
        if doc.select(&sel(".font-cxsecret")).next().is_some() {
            issues.push("页面使用特殊字体，请在官方页面核对。".into());
        }
        Ok(Self {
            page,
            title,
            item,
            quiz,
            fields,
            control_digest,
            action,
            upload,
            resources,
            questions,
            issues,
            meta,
            can_draft,
            scope: String::new(),
        })
    }
    pub fn bind(
        &mut self,
        c: &Course,
        work: &str,
        answer: &str,
        job: &str,
        ch: &str,
        write: bool,
    ) -> Result<()> {
        let mut checks = BTreeMap::from([
            ("courseid", c.id.as_str()),
            ("classid", &c.class),
            ("_classid", &c.class),
            ("clazzid", &c.class),
            ("workid", work),
            ("workrelationid", work),
            ("cpi", &c.cpi),
            ("jobid", job),
            ("knowledgeid", ch),
        ]);
        if !answer.is_empty() && answer != "0" {
            checks.insert("workanswerid", answer);
            checks.insert("answerid", answer);
        }
        let mismatch = || err("TARGET_CHANGED", "作业表单、课程或作答记录不匹配。");
        for (k, want) in checks {
            for url in std::iter::once(&self.page).chain(self.action.iter()) {
                if dom::param(url, k)?.is_some_and(|v| !v.is_empty() && v != want) {
                    return Err(mismatch());
                }
            }
            if self
                .fields
                .iter()
                .any(|(key, v)| key.eq_ignore_ascii_case(k) && !v.is_empty() && v != want)
            {
                return Err(mismatch());
            }
        }
        if !write {
            return Ok(());
        }
        let enc = self
            .fields
            .get("enc_work")
            .map(String::as_str)
            .unwrap_or_default();
        let total = self
            .fields
            .get("totalQuestionNum")
            .map(String::as_str)
            .unwrap_or_default();
        if enc.is_empty() || total.is_empty() {
            self.issues.push("作答凭据不完整。".into());
        } else if self.action.is_none() && !self.quiz {
            self.action = Some(
                Url::parse_with_params(
                    &format!("{MOOC}/mooc-ans/work/addStudentWorkNewWeb"),
                    [
                        ("_classId", c.class.as_str()),
                        ("courseid", &c.id),
                        ("token", enc),
                        ("totalQuestionNum", total),
                        ("wMicroNodeId", ""),
                    ],
                )
                .map_err(|_| unknown())?,
            );
        }
        if self.fields.get("workAnswerId").is_none_or(String::is_empty) && answer.is_empty() {
            self.issues.push("未找到作答记录编号。".into());
        }
        for (key, v) in [
            ("courseId", c.id.as_str()),
            ("classId", &c.class),
            ("cpi", &c.cpi),
            ("workRelationId", work),
            ("workAnswerId", answer),
            ("knowledgeid", ch),
            ("jobid", job),
            ("mooc2", "1"),
        ] {
            if self.fields.get(key).is_none_or(String::is_empty) {
                self.fields.insert(key.into(), v.into());
            }
        }
        Ok(())
    }
    pub fn show(&self) -> Value {
        let assets=self.resources.iter().map(|r|json!({"name":r.name,"downloadable":r.downloadable,"ref":r.r#ref,"image":r.downloadable && !r.url.starts_with("https://d0.cldisk.com/")})).collect::<Vec<_>>();
        json!({"title":self.title,"id":self.item,"detail":self.meta,"questions":self.questions,"resources":assets,
            "revision":self.snapshot().ok(),"can_draft":self.can_draft && self.writable(),"writable":self.writable(),"issues":self.issues})
    }
    fn writable(&self) -> bool {
        self.action.is_some() && !self.questions.is_empty() && self.issues.is_empty()
    }
    pub fn snapshot(&self) -> Result<String> {
        // Hash all submitted fields and complete endpoints, including opaque
        // attempt parameters. Never return the private inputs themselves.
        fingerprint(&(
            &self.scope,
            self.page.as_str(),
            self.action.as_ref().map(Url::as_str),
            self.upload.as_ref().map(Url::as_str),
            self.questions
                .iter()
                .map(|q| (&q.child, &q.wire))
                .collect::<Vec<_>>(),
            &self.title,
            &self.item,
            &self.questions,
            &self.resources,
            &self.fields,
            &self.control_digest,
            &self.meta,
            &self.issues,
            self.can_draft,
            self.quiz,
        ))
    }
    pub fn validate(&self, answers: &Answers, files: &Fields, partial: bool) -> Result<Answers> {
        if !self.writable() {
            return Err(
                err("NOT_WRITABLE", "当前表单不可安全提交。").with(json!({"issues":self.issues}))
            );
        }
        let ids = self
            .questions
            .iter()
            .map(|q| &q.id)
            .collect::<BTreeSet<_>>();
        let supplied = answers.keys().chain(files.keys()).collect::<BTreeSet<_>>();
        require(
            !supplied.is_empty() && (supplied == ids || partial && supplied.is_subset(&ids)),
            "INCOMPLETE",
            "答案须覆盖全部题目且不含额外题号。",
        )?;
        require(
            files.len()
                + self
                    .questions
                    .iter()
                    .map(|q| q.retained_files.len())
                    .sum::<usize>()
                <= 10
                && (files.is_empty() || self.upload.is_some()),
            "NO_UPLOAD",
            "无可用附件入口或超过 10 个文件。",
        )?;
        let mut out = Answers::new();
        for q in &self.questions {
            let key = &q.id;
            let attached = files.contains_key(key) || !q.retained_files.is_empty();
            if partial && !supplied.contains(key) && q.my_answer.is_none() && !attached {
                continue;
            }
            require(
                !files.contains_key(key) || q.can_attach,
                "BAD_ATTACHMENT",
                "该题型不可附加文件。",
            )?;
            let bad =
                || err("BAD_ANSWER", "答案类型、长度或内容无效。").with(json!({"question":key}));
            // A partial draft is a patch. Omitted questions, empty slots and
            // adding an attachment must not erase a prior answer.
            let value = answers
                .get(key)
                .filter(|answer| {
                    !(partial
                        && matches!(answer, Answer::Text(s) if s.trim().is_empty())
                        && q.my_answer.is_some())
                })
                .or_else(|| {
                    (partial || files.contains_key(key))
                        .then_some(q.my_answer.as_ref())
                        .flatten()
                });
            let merged;
            let value = if partial
                && let (Some(Answer::Parts(parts)), Some(Answer::Parts(old))) =
                    (value, &q.my_answer)
            {
                if parts.len() != q.blanks || old.len() != q.blanks {
                    return Err(bad());
                }
                merged = Answer::Parts(
                    parts
                        .iter()
                        .zip(old)
                        .map(|(new, prior)| {
                            if new.trim().is_empty() {
                                prior.clone()
                            } else {
                                new.clone()
                            }
                        })
                        .collect(),
                );
                Some(&merged)
            } else {
                value
            };
            let val = match (q.ty, value) {
                (11, Some(Answer::Parts(parts))) if parts.len() == q.blanks => {
                    let choices = parts
                        .iter()
                        .map(|s| s.trim().to_ascii_uppercase())
                        .collect::<Vec<_>>();
                    let filled = choices.iter().filter(|s| !s.is_empty()).count();
                    if filled == 0
                        || (!partial && filled != choices.len())
                        || !choices.iter().all(|s| s.is_empty() || q.wire.contains(s))
                        || choices
                            .iter()
                            .filter(|s| !s.is_empty())
                            .collect::<BTreeSet<_>>()
                            .len()
                            != filled
                    {
                        return Err(bad());
                    }
                    Answer::Parts(choices)
                }
                (11, _) => return Err(bad()),
                (2, Some(Answer::Parts(parts)))
                    if parts.len() == q.blanks
                        && parts.iter().any(|s| !s.trim().is_empty())
                        && parts.iter().all(|s| {
                            (partial || !s.trim().is_empty()) && clean(s, 60000) == *s
                        }) =>
                {
                    Answer::Parts(parts.iter().map(|s| s.trim().to_owned()).collect())
                }
                (2, _) => return Err(bad()),
                (_, None) if attached => Answer::Text(String::new()),
                (_, Some(Answer::Text(s))) => {
                    let t = s.trim();
                    if (t.is_empty() && !attached) || t != clean(t, 60000) {
                        return Err(bad());
                    }
                    Answer::Text(match q.ty {
                        0 | 1 => {
                            let choices = t.to_ascii_uppercase();
                            let mut sorted = choices.chars().collect::<Vec<_>>();
                            if !choices.bytes().all(|b| {
                                b.is_ascii_uppercase() && ((b - b'A') as usize) < q.options.len()
                            }) || (q.ty == 0 && choices.len() != 1)
                            {
                                return Err(bad());
                            }
                            sorted.sort_unstable();
                            sorted.dedup();
                            if sorted.len() != choices.len() {
                                return Err(bad());
                            }
                            sorted.into_iter().collect()
                        }
                        3 => match t.to_lowercase().as_str() {
                            "true" | "对" | "正确" | "right" => "true".to_string(),
                            "false" | "错" | "错误" | "wrong" => "false".to_string(),
                            _ => return Err(bad()),
                        },
                        _ => t.to_string(),
                    })
                }
                _ => return Err(bad()),
            };
            out.insert(key.clone(), val);
        }
        Ok(out)
    }
}

impl Form {
    pub fn answer_match(&self, before: &Form, answers: &Answers, files: &Fields) -> Option<bool> {
        if self.scope != before.scope
            || self.item != before.item
            || self.title != before.title
            || self.quiz != before.quiz
        {
            return Some(false);
        }
        if self.questions.is_empty()
            || !self.issues.is_empty()
            || self.questions.iter().any(|q| q.id.is_empty())
            || self
                .questions
                .iter()
                .map(|q| &q.id)
                .collect::<BTreeSet<_>>()
                .len()
                != self.questions.len()
        {
            return None;
        }
        if let Some(attempt) = self.fields.get("workAnswerId").filter(|v| !v.is_empty())
            && before
                .fields
                .get("workAnswerId")
                .is_some_and(|v| !v.is_empty() && attempt != v)
        {
            return Some(false);
        }
        // A partial review is not proof. Still surface an observable mismatch
        // even when a different question or an uploaded file cannot be read.
        let mut complete = !answers.is_empty()
            && self.questions.len() == before.questions.len()
            && self.resources.len() == before.resources.len();
        if self.resources.len() == before.resources.len()
            && self
                .resources
                .iter()
                .zip(&before.resources)
                .any(|(a, b)| a.r#ref != b.r#ref)
        {
            return Some(false);
        }
        let records = self
            .questions
            .iter()
            .enumerate()
            .map(|(i, q)| (&q.id, (i, q)))
            .collect::<BTreeMap<_, _>>();
        for (index, prior) in before.questions.iter().enumerate() {
            let Some(&(observed_index, q)) = records.get(&prior.id) else {
                complete = false;
                continue;
            };
            if q.ty != prior.ty
                || q.child != prior.child
                || q.material != prior.material
                || q.options != prior.options
                || q.left != prior.left
                || (q.blanks != 0 && q.blanks != prior.blanks)
            {
                return Some(false);
            }
            if q.resources.len() != prior.resources.len() {
                complete = false;
            } else if q.stem != prior.stem
                || q.resources.iter().zip(&prior.resources).any(|(&a, &b)| {
                    self.resources.get(a - 1).map(|r| &r.r#ref)
                        != before.resources.get(b - 1).map(|r| &r.r#ref)
                })
            {
                return Some(false);
            }
            complete &= index == observed_index;
            if files.contains_key(&q.id)
                || !prior.retained_files.is_empty()
                || !q.retained_files.is_empty()
            {
                complete = false;
                continue;
            }
            let Some(expected) = answers.get(&q.id) else {
                complete &= q.my_answer.is_none();
                continue;
            };
            let Some(observed) = q.my_answer.as_ref() else {
                complete = false;
                continue;
            };
            match (q.ty, observed, expected) {
                (0 | 1, Answer::Text(got), Answer::Text(want)) => {
                    let mut letters = got
                        .to_ascii_uppercase()
                        .replace([' ', ',', '，', '、'], "")
                        .chars()
                        .collect::<Vec<_>>();
                    letters.sort_unstable();
                    if letters.into_iter().collect::<String>() != *want {
                        return Some(false);
                    }
                }
                (3, Answer::Text(got), Answer::Text(want)) => {
                    let actual = match got.to_lowercase().as_str() {
                        "true" | "right" | "对" | "正确" | "√" => "true",
                        "false" | "wrong" | "错" | "错误" | "×" => "false",
                        _ => {
                            complete = false;
                            continue;
                        }
                    };
                    if actual != want {
                        return Some(false);
                    }
                }
                (2, Answer::Text(_), Answer::Parts(_)) => complete = false,
                _ if observed != expected => return Some(false),
                _ => {}
            }
        }
        complete.then_some(true)
    }
}
