//! Work widgets are parsed as inert HTML. Only validated identifiers are bound to the write.
use crate::{
    catalog::{Answer, Answers},
    common::*,
    courses::Course,
    dom::{self, attr, sel, text},
    net::{self, MOOC},
    work::detail,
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
pub(crate) type Fields = BTreeMap<String, String>;

#[derive(Serialize)]
pub(crate) struct Resource {
    pub name: String,
    pub downloadable: bool,
    pub r#ref: String,
    #[serde(skip)]
    pub url: String,
}
#[derive(Serialize)]
pub(crate) struct Question {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: i32,
    kind: &'static str,
    stem: String,
    options: Vec<String>,
    blanks: usize,
}
pub(crate) struct Form {
    pub page: Url,
    pub title: String,
    pub item: String,
    pub quiz: bool,
    pub fields: Fields,
    pub action: Option<Url>,
    pub upload: Option<Url>,
    pub resources: Vec<Resource>,
    pub questions: Vec<Question>,
    pub issues: Vec<String>,
    pub meta: Value,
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
    let parsed = net::join(MOOC, raw, true).ok();
    let path = parsed.as_ref().map(|v| v.path()).unwrap_or_default();
    let host = parsed.as_ref().and_then(Url::host_str).unwrap_or("");
    let ok = (image
        && matches!(
            host,
            "image.chaoxing.com" | "p.ananas.chaoxing.com" | "p.chaoxing.com"
        )
        && IMAGE.is_match(path))
        || (host == "d0.cldisk.com" && FILE.is_match(path));
    let key = fingerprint(&(index, &label, host, path))?;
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
        Regex::new(r"^/(?:mooc-ans/)?(?:mooc2/)?work/addStudentWorkNewWeb$").unwrap()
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
            .select(&sel("form#form1,form[action*='addStudentWorkNewWeb']"))
            .collect::<Vec<_>>();
        if holders.len() > 1 {
            issues.push("存在多份作业表单。".to_owned());
        }
        let holder = holders
            .first()
            .copied()
            .unwrap_or_else(|| doc.root_element());
        let mut fields = Fields::new();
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
        for e in doc.select(&sel(
            "input#standardEnc,input#enc_work,input#totalQuestionNum,input#workAnswerId",
        )) {
            fields
                .entry(attr(e, "id").into())
                .or_insert_with(|| attr(e, "value").to_owned());
        }
        if let Some(c) = COUNT.captures(raw) {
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
        let upload = UP.captures(raw).and_then(|c| {
            net::safe(&format!("{MOOC}/upload-ans{}", dom::unescape(&c[1])), false).ok()
        });
        let mut nodes = doc
            .select(&sel(
                ".questionLi,div[class*='QuesId'][id^='question'],.question-item",
            ))
            .collect::<Vec<_>>();
        if nodes.is_empty() {
            nodes = doc.select(&sel(".mark_name,.question-title")).collect();
        }
        require(nodes.len() <= 512, "TOO_LARGE", "表单超出单次读取上限。")?;
        if nodes.is_empty() {
            issues.push("未能识别题目。".into());
        }
        let mut questions = Vec::new();
        let mut ids = BTreeSet::new();
        let mut resources = vec![];
        for (index, node) in nodes.into_iter().enumerate() {
            let tag = node
                .select(&sel("input[id^='answertype'],input[name^='answertype']"))
                .next();
            let qid = [
                attr(node, "id").trim_start_matches("question"),
                attr(node, "data"),
                tag.map(field_key)
                    .unwrap_or("")
                    .trim_start_matches("answertype"),
            ]
            .into_iter()
            .find(|s| is_id(s))
            .unwrap_or_default();
            if qid.is_empty() || !ids.insert(qid.to_string()) {
                issues.push(format!("第 {} 题缺少唯一编号。", index + 1));
            }
            let ty = tag
                .and_then(|t| t.attr("value"))
                .or_else(|| fields.get(&format!("answertype{qid}")).map(String::as_str))
                .and_then(|v| v.parse().ok())
                .unwrap_or(-1);
            if !rich(ty) && !(0..=3).contains(&ty) {
                issues.push(format!("第 {} 题的控件需要本人处理。", index + 1));
            }
            let mut stem = node
                .select(&sel(
                    ".mark_name,.Zy_TItle,.qtContent,.question-title,.stem,.questionStem",
                ))
                .next()
                .map(text)
                .unwrap_or_else(|| text(node));
            for a in node.select(&sel(
                "img,iframe[module='insertAttach'],a[download],a[href*='cldisk.com/download/']",
            )) {
                let index = resources.len() + 1;
                resources.push(asset(a, index)?);
                stem.push_str(&format!(" [附件{index}]"));
            }
            let mut options = node
                .select(&sel(".qtDetail li,li[qid]"))
                .map(text)
                .collect::<Vec<_>>();
            if options.is_empty() {
                options = node
                    .select(&sel(".option-content,.optionContent,.num_option"))
                    .map(text)
                    .collect();
            }
            let blanks = fields
                .get(&format!("tiankongsize{qid}"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            if ty == 2 && !(1..=128).contains(&blanks) {
                issues.push("未识别完整空位数。".into());
            }
            if matches!(ty, 0 | 1)
                && (!(2..=26).contains(&options.len()) || options.iter().any(String::is_empty))
            {
                issues.push("选项解析不完整。".into());
            }
            if stem.is_empty()
                || stem.chars().count() > 16000
                || options.iter().any(|s| s.chars().count() > 3000)
            {
                issues.push("题目正文或选项不完整。".into());
            }
            questions.push(Question {
                id: qid.to_owned(),
                ty,
                kind: kind(ty),
                stem: clean(&stem, 16000),
                options,
                blanks,
            });
        }
        let meta = detail(raw);
        if int(&meta["question_count"]).is_some_and(|n| n as usize != questions.len()) {
            issues.push("识别题数与页面标注不匹配。".into());
        }
        let expected = fields
            .keys()
            .filter_map(|s| s.strip_prefix("answertype"))
            .filter(|s| is_id(s))
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        if !expected.is_empty() && expected != ids {
            issues.push("题号与表单字段不一致。".into());
        }
        if doc.select(&sel(".font-cxsecret")).next().is_some() {
            issues.push("页面使用特殊字体，请在官方页面核对。".into());
        }
        Ok(Self {
            page,
            title,
            item,
            quiz,
            fields,
            action,
            upload,
            resources,
            questions,
            issues,
            meta,
        })
    }
    pub fn bind(
        &mut self,
        c: &Course,
        work: &str,
        answer: &str,
        job: &str,
        ch: &str,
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
        json!({"title":self.title,"id":self.item,"detail":self.meta,"questions":self.questions,"resources":self.resources,
            "writable":self.writable(),"issues":self.issues})
    }
    fn writable(&self) -> bool {
        self.action.is_some() && !self.questions.is_empty() && self.issues.is_empty()
    }
    pub fn snapshot(&self) -> Result<String> {
        let old = self
            .fields
            .iter()
            .filter(|(k, _)| {
                k.starts_with("answer")
                    || k.as_str() == "workAnswerId"
                    || k.as_str() == "workRelationId"
            })
            .collect::<BTreeMap<_, _>>();
        fingerprint(&(
            &self.title,
            &self.item,
            &self.questions,
            &self.resources,
            old,
            &self.meta["deadline"],
            self.quiz,
        ))
    }
    pub fn validate(&self, answers: &Answers, files: &Fields) -> Result<Answers> {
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
        require(
            answers.keys().chain(files.keys()).collect::<BTreeSet<_>>() == ids,
            "INCOMPLETE",
            "答案须覆盖全部题目且不含额外题号。",
        )?;
        require(
            files.len() <= 10 && (files.is_empty() || self.upload.is_some()),
            "NO_UPLOAD",
            "无可用附件入口或超过 10 个文件。",
        )?;
        let mut out = Answers::new();
        for q in &self.questions {
            let key = &q.id;
            let attached = files.contains_key(key);
            require(
                !attached || rich(q.ty),
                "BAD_ATTACHMENT",
                "该题型不可附加文件。",
            )?;
            let bad =
                || err("BAD_ANSWER", "答案类型、长度或内容无效。").with(json!({"question":key}));
            let val = match (q.ty, answers.get(key)) {
                (2, Some(Answer::Parts(parts)))
                    if parts.len() == q.blanks
                        && parts
                            .iter()
                            .all(|s| !s.trim().is_empty() && s.chars().count() <= 60000) =>
                {
                    Answer::Parts(parts.iter().map(|s| s.trim().to_owned()).collect())
                }
                (2, _) => return Err(bad()),
                (_, None) if attached => Answer::Text(String::new()),
                (_, Some(Answer::Text(s))) => {
                    let t = s.trim();
                    if (t.is_empty() && !attached) || t.chars().count() > 60000 {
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
