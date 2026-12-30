//! Only a one-use claim may reach the upload and submission paths.
use crate::{
    auth::Client,
    catalog::{Answer, Answers, PrepareHomework, PrepareQuiz, SaveMode},
    chapters::{cards_page, find_task},
    common::*,
    courses::Course,
    dom,
    forms::{Fields, Form, rich, valid_action},
    journal::{Preview, receipt},
    net::{self, MOOC},
    storage::{MAX_UPLOAD, allowed_attachment, read_private},
    work::Work,
};
use regex::Regex;
use reqwest::blocking::multipart;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::LazyLock};
use url::Url;

fn escape(s: &str) -> String {
    html_escape::encode_double_quoted_attribute(s)
        .to_string()
        .replace('\'', "&#39;")
}
fn build(form: &Form, answers: &Answers, uploaded: &Fields, draft: bool) -> Result<(Url, Fields)> {
    static OLD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:answer(?:Editor|type)?|tiankongsize|blankNum)\d+").unwrap()
    });
    static EDITABLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:[^<]|</?p>|<br\s*/?>)*$").unwrap());
    let mut url = form.action.clone().ok_or_else(unknown)?;
    valid_action(&url)?;
    let mut fields = form
        .fields
        .iter()
        .filter(|(k, _)| !OLD.is_match(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<Fields>();
    let mut args = Fields::new();
    for (k, v) in url.query_pairs() {
        require(
            args.insert(k.into_owned(), v.into_owned()).is_none(),
            "BAD_FORM",
            "表单入口含有重复字段。",
        )?;
    }
    for (k, v) in [("ua", "pc"), ("formType", "post"), ("saveStatus", "1")] {
        args.insert(k.into(), v.into());
    }
    args.entry("version".into()).or_insert_with(|| "1".into());
    let flag = if draft {
        "1"
    } else if form.quiz {
        ""
    } else {
        "3"
    };
    if draft || args.contains_key("pyFlag") {
        args.insert("pyFlag".into(), flag.into());
    }
    url.query_pairs_mut().clear().extend_pairs(&args);
    fields.insert("pyFlag".into(), flag.into());
    let mut ids = Vec::new();
    let mut groups: BTreeMap<String, serde_json::Map<String, Value>> = BTreeMap::new();
    for q in &form.questions {
        let id = q.top();
        if ids.last() != Some(&id) {
            ids.push(id);
            fields.insert(
                format!("answertype{id}"),
                q.child.as_ref().map_or(q.ty, |p| p.ty).to_string(),
            );
        }
        let answer = answers.get(&q.id);
        require(
            answer.is_some() || draft,
            "INCOMPLETE",
            "正式交卷需答完所有小题。",
        )?;
        if let Some(part) = &q.child {
            let group = groups.entry(part.parent.clone()).or_default();
            let Some(value) = answer else { continue };
            let body = match (q.ty, value) {
                (0 | 1, Answer::Text(text)) => json!(q.mapped_choice(text)?),
                (2, Answer::Parts(parts)) => json!(
                    parts
                        .iter()
                        .enumerate()
                        .map(|(i, s)| json!({"name":(i+1).to_string(),"content":escape(s)}))
                        .collect::<Vec<_>>()
                ),
                (3, Answer::Text(text)) => json!(text == "true"),
                _ => return Err(bad()),
            };
            let replaced = group.insert(part.item.clone(), json!({"type":q.ty,"answer":body}));
            require(replaced.is_none(), "AMBIGUOUS", "小题提交字段有冲突。")?;
            continue;
        }
        let key = format!("answer{id}");
        if q.ty == 2 {
            let parts = match answer {
                Some(Answer::Parts(parts)) => parts.clone(),
                None => vec![String::new(); q.blanks],
                _ => return Err(bad()),
            };
            fields.insert(format!("tiankongsize{id}"), parts.len().to_string());
            for (i, v) in parts.iter().enumerate() {
                let old = fields.insert(format!("answerEditor{id}{}", i + 1), escape(v));
                require(old.is_none(), "AMBIGUOUS", "填空题的回答字段有冲突。")?;
            }
            continue;
        }
        let mut val = match (q.ty, answer) {
            (_, None) => form.fields.get(&key).cloned().unwrap_or_default(),
            (11, Some(Answer::Parts(parts))) => {
                let mut template: Value =
                    serde_json::from_str(form.fields.get(&key).ok_or_else(bad)?)
                        .map_err(|_| bad())?;
                for (row, value) in template
                    .as_array_mut()
                    .ok_or_else(bad)?
                    .iter_mut()
                    .zip(parts)
                {
                    row["content"] = json!(value);
                }
                template.to_string()
            }
            (0 | 1, Some(Answer::Text(v))) => q.mapped_choice(v)?,
            (3, Some(Answer::Text(v))) if !form.quiz => {
                if v == "true" {
                    "Right".into()
                } else {
                    "Wrong".into()
                }
            }
            (_, Some(Answer::Text(v))) => v.clone(),
            _ => return Err(bad()),
        };
        if rich(q.ty) && answer.is_some() {
            if draft
                && q.my_answer.as_ref() == answer
                && let Some(raw) = form.fields.get(&key)
            {
                require(
                    crate::forms::retained::split(raw)
                        .is_some_and(|(body, _)| EDITABLE.is_match(&body)),
                    "UNSAFE_DRAFT",
                    "原有富文本格式无法原样保留，请在官方页面核对草稿。",
                )?;
            }
            if !val.is_empty() {
                val = format!("<p>{}</p>", escape(&val).replace('\n', "<br>"));
            }
            for old in &q.retained_files {
                val.push_str(&old.markup);
            }
            if let Some(extra) = uploaded.get(id) {
                val.push_str(extra);
            }
            if form
                .fields
                .get(&key)
                .is_some_and(|s| s.trim_start().starts_with('['))
            {
                val = json!([{"answer":val}]).to_string();
            }
        }
        fields.insert(key, val);
    }
    for (parent, obj) in groups {
        let value = if obj.is_empty() {
            String::new()
        } else {
            json!([obj]).to_string()
        };
        fields.insert(format!("answer{parent}"), value);
    }
    fields.insert("answerwqbid".into(), format!("{},", ids.join(",")));
    require(
        !form.fields.iter().any(|(key, value)| {
            key.starts_with("answer")
                && OLD.is_match(key)
                && !value.is_empty()
                && !fields.contains_key(key)
        }),
        "UNSAFE_DRAFT",
        "表单中还有未能对应到题目的原有答案，已停止保存。",
    )?;
    Ok((url, fields))
}

struct PlanInput {
    answers: Answers,
    files: Fields,
    draft: bool,
    partial: bool,
    revision: String,
    chapter: String,
}
struct Attachments {
    manifest: BTreeMap<String, Value>,
    bytes: BTreeMap<String, Vec<u8>>,
}
impl Client<'_> {
    pub fn assignment_form(&self, c: &Course, item: &Work, open: bool) -> Result<Form> {
        let response = self.work_page(c, item, open && item.active())?;
        let writable = open && item.active() && response.url.path().ends_with("/dowork");
        let mut form = Form::parse(
            response.url.clone(),
            response.text()?,
            item.title.clone(),
            item.work_id.clone(),
            false,
            writable,
        )?;
        let answer = dom::param(&item.url, "answerid")?.unwrap_or_default();
        form.bind(c, &item.work_id, &answer, "", "0", writable)?;
        self.bind_form(c, &mut form)?;
        if item.finished() && form.questions.is_empty() {
            form.issues.push("平台未显示本人逐题批阅详情。".into());
        }
        Ok(form)
    }
    fn bind_form(&self, c: &Course, form: &mut Form) -> Result<()> {
        for key in ["uid", "puid", "userId"] {
            require(
                !form.fields.iter().any(|(k, v)| {
                    k.eq_ignore_ascii_case(key) && !v.is_empty() && *v != self.who.uid
                }),
                "ACCOUNT_CHANGED",
                "当前表单与本人账号不一致。",
            )?;
        }
        form.scope = fingerprint(&(&self.scope, &c.key))?;
        Ok(())
    }
    pub fn assignment(&self, s: &str, w: &str, open: bool) -> Result {
        let c = self.course(s)?;
        let work = self.work(&c, w)?;
        self.assignment_data(&c, &work, open)
    }
    pub fn work_review(&self, s: &str, w: &str) -> Result {
        let c = self.course(s)?;
        let work = self.work(&c, w)?;
        require(work.finished(), "NOT_SUBMITTED", "只能回看已交的本人作业。")?;
        self.assignment_data(&c, &work, false)
    }
    fn assignment_data(&self, c: &Course, work: &Work, open: bool) -> Result {
        let mut data = self.assignment_form(c, work, open)?.show();
        data["course"] = json!(c);
        data["status"] = json!(work.status);
        data["can_start"] = json!(work.active() && !open);
        self.review_homework(c, &mut data, work.finished())?;
        Ok(data)
    }
    fn file_from_form(&self, form: &Form, reference: &str, revision: &str) -> Result {
        require(
            form.snapshot()? == revision,
            "STALE",
            "题目或附件已更新，请重新阅读。",
        )?;
        let item = form
            .resources
            .iter()
            .find(|r| r.r#ref == reference && r.downloadable)
            .ok_or_else(|| err("NO_FILE", "附件已变化，或需要在官方页面查看。"))?;
        self.download_registered(self.http.get(&item.url).single(), &item.name, None)
    }
    pub fn assignment_file(&self, q: crate::catalog::AssignmentFile) -> Result {
        let c = self.course(&q.course)?;
        let form = self.assignment_form(&c, &self.work(&c, &q.work_id)?, q.open_form)?;
        self.file_from_form(&form, &q.r#ref, &q.revision)
    }
    pub fn quiz_file(&self, q: crate::catalog::QuizFile) -> Result {
        let form = self.quiz_form(&self.course(&q.course)?, &q.chapter_id, &q.job_id)?;
        self.file_from_form(&form, &q.r#ref, &q.revision)
    }
    pub fn work_image(&self, q: crate::catalog::WorkImage) -> Result {
        let c = self.course(&q.course)?;
        let form = if !q.work_id.is_empty() && q.chapter_id.is_empty() && q.job_id.is_empty() {
            self.assignment_form(&c, &self.work(&c, &q.work_id)?, q.open_form)?
        } else if q.work_id.is_empty()
            && !q.chapter_id.is_empty()
            && !q.job_id.is_empty()
            && !q.open_form
        {
            self.quiz_form(&c, &q.chapter_id, &q.job_id)?
        } else {
            return Err(bad());
        };
        require(
            form.snapshot()? == q.revision,
            "STALE",
            "本次题图与作答页不一致。",
        )?;
        let image = form
            .resources
            .iter()
            .find(|r| r.r#ref == q.r#ref && r.downloadable)
            .ok_or_else(|| err("NO_IMAGE", "无法核实当前答卷的题图。"))?;
        crate::polls::reencode_image(&self.http, &image.url)
    }
    pub fn quiz_form(&self, c: &Course, ch: &str, key: &str) -> Result<Form> {
        let rows = self.jobs(c, ch, true)?;
        let task = find_task(&rows, key)?;
        let work_id = string(&task["_work"]);
        let done = task["state"] == "passed";
        require(
            task["kind"] == "quiz"
                && (done || task["state"] == "pending")
                && !work_id.is_empty()
                && task["requires_person"] != true,
            "QUIZ_UNAVAILABLE",
            "该测验未开放或需本人在官方页面核验。",
        )?;
        let page = task["page"].as_u64().unwrap_or(0) as usize;
        let referer = cards_page(c, ch, page)?;
        let mut res = self
            .http
            .get(format!("{MOOC}/mooc-ans/api/work"))
            .query(&[
                ("api", "1"),
                ("workId", &work_id),
                ("jobid", key),
                ("originJobId", key),
                ("needRedirect", "true"),
                ("skipHeader", "true"),
                ("knowledgeid", ch),
                ("ktoken", &string(&task["_ktoken"])),
                ("cpi", &c.cpi),
                ("ut", "s"),
                ("clazzId", &c.class),
                ("type", ""),
                ("enc", &string(&task["_enc"])),
                ("mooc2", "1"),
                ("courseid", &c.id),
            ])
            .header("Referer", referer.as_str())
            .single()
            .send()?;
        for _ in 0..4 {
            if res.status == 200 {
                break;
            }
            let location = res
                .headers
                .get("location")
                .and_then(|s| s.to_str().ok())
                .ok_or_else(unknown)?;
            let next = net::join(res.url.as_str(), location, false)?;
            require(
                next.host_str() == Some("mooc1.chaoxing.com")
                    && matches!(
                        next.path(),
                        "/mooc-ans/work/doHomeWorkNew"
                            | "/mooc-ans/work/view"
                            | "/mooc-ans/work/viewWork"
                            | "/mooc-ans/work/record-detail"
                            | "/mooc-ans/mooc2/work/view"
                            | "/mooc2/work/view"
                    ),
                "QUIZ_UNAVAILABLE",
                "当前入口不是常规章节测验或本人批阅页。",
            )?;
            for (k, expected) in [
                ("courseid", &c.id[..]),
                ("classid", &c.class),
                ("clazzid", &c.class),
                ("cpi", &c.cpi),
                ("knowledgeid", ch),
                ("jobid", key),
            ] {
                require(
                    dom::param(&next, k)?.is_none_or(|v| v.is_empty() || v == expected),
                    "TARGET_CHANGED",
                    "章节测验目标不一致。",
                )?;
            }
            require(
                !is_id(&work_id) || dom::param(&next, "workid")?.is_none_or(|v| v == work_id),
                "TARGET_CHANGED",
                "章节测验编号不一致。",
            )?;
            res = self
                .http
                .get(next.as_str())
                .header("Referer", referer.as_str())
                .single()
                .send()?;
        }
        require(
            res.status == 200 && res.url.path() != "/mooc-ans/api/work",
            "QUIZ_UNAVAILABLE",
            "未找到章节测验页面。",
        )?;
        let real = dom::param(&res.url, "workid")?.unwrap_or_else(|| work_id.clone());
        let answer = dom::param(&res.url, "workanswerid")?
            .or(dom::param(&res.url, "answerid")?)
            .unwrap_or_default();
        let writable = !done && res.url.path().ends_with("/work/doHomeWorkNew");
        let mut f = Form::parse(
            res.url.clone(),
            res.text()?,
            string(&task["name"]),
            key.to_owned(),
            true,
            writable,
        )?;
        f.bind(c, &real, &answer, key, ch, writable)?;
        self.bind_form(c, &mut f)?;
        if !writable && f.questions.is_empty() {
            f.issues.push("平台暂未展示章节测验答卷。".into());
        }
        Ok(f)
    }
    fn attachments(&self, names: &Fields) -> Result<Attachments> {
        let mut total = 0;
        let mut bytes = BTreeMap::new();
        let mut manifest = BTreeMap::new();
        for (key, name) in names {
            require(
                allowed_attachment(name),
                "BAD_FILE",
                "请从待交目录选择单个常见文档、图片、音视频或压缩文件。",
            )?;
            let buf = read_private(&self.app.paths.inbox()?.join(name), MAX_UPLOAD - total)?;
            total += buf.len() as u64;
            require(
                !buf.is_empty() && total <= MAX_UPLOAD,
                "BAD_FILE",
                "本次附件为空或超过总限制。",
            )?;
            manifest.insert(
                key.clone(),
                json!({"name":name,"sha256":digest(&buf),"bytes":buf.len()}),
            );
            bytes.insert(key.clone(), buf);
        }
        Ok(Attachments { manifest, bytes })
    }
    fn plan_form(&self, c: &Course, form: Form, request: PlanInput) -> Result {
        let PlanInput {
            answers,
            files,
            draft,
            partial,
            revision,
            chapter,
        } = request;
        require(!partial || draft, "BAD_MODE", "正式提交不能省略题目。")?;
        let snapshot = form.snapshot()?;
        require(
            revision == snapshot,
            "STALE",
            "答卷版本缺失或已变化，请重新读取并核对题目和答案，再用最新 revision 预览。",
        )?;
        require(
            !draft || form.can_draft,
            "NO_DRAFT",
            "页面未提供可核对的暂存入口。",
        )?;
        let normalized = form.validate(&answers, &files, partial)?;
        build(&form, &normalized, &Fields::new(), draft)?;
        let at = self.attachments(&files)?;
        let (mode, title) = match (form.quiz, draft) {
            (true, true) => ("draft", "暂存章节测验"),
            (true, false) => ("quiz", "正式提交章节测验"),
            (false, true) => ("draft", "暂存作业"),
            (false, false) => ("submit", "正式提交作业"),
        };
        let label = format!(
            "{title} · {} [{}] · {} [{}]",
            c.name, c.key, form.title, form.item
        );
        let payload = json!({"course":c.key,"item":form.item,"snapshot":snapshot,"answers":normalized,"files":files,
            "manifest":at.manifest,"chapter_id":chapter,"partial":partial});
        let retained = form
            .questions
            .iter()
            .filter(|q| !q.retained_files.is_empty())
            .map(|q| (&q.id, &q.retained_files))
            .collect::<BTreeMap<_, _>>();
        let unanswered = form
            .questions
            .iter()
            .filter(|q| match normalized.get(&q.id) {
                None => true,
                Some(Answer::Parts(parts)) => parts.iter().any(String::is_empty),
                Some(Answer::Text(_)) => false,
            })
            .count();
        let display = json!({"mode":title,"revision":snapshot,"retained_files":retained,"title":form.title,"questions":form.questions.len(),"answers":normalized,
            "files":at.manifest,"partial":partial,"unanswered":unanswered});
        Preview {
            client: self,
            kind: mode,
            target: json!([
                if form.quiz { "quiz" } else { "work" },
                c.key,
                chapter,
                form.item
            ]),
            label,
            payload,
            display,
            ttl: 600,
        }
        .save()
    }
    pub fn prepare_homework(&self, q: PrepareHomework) -> Result {
        let c = self.course(&q.course)?;
        let work = self.work(&c, &q.work_id)?;
        require(work.active(), "CLOSED", "作业已交、截止或未明确开放。")?;
        let form = self.assignment_form(&c, &work, true)?;
        self.plan_form(
            &c,
            form,
            PlanInput {
                answers: q.answers,
                files: q.files.unwrap_or_default(),
                draft: q.mode == SaveMode::Draft,
                partial: q.partial,
                revision: q.revision,
                chapter: String::new(),
            },
        )
    }
    pub fn prepare_quiz(&self, q: PrepareQuiz) -> Result {
        let c = self.course(&q.course)?;
        let form = self.quiz_form(&c, &q.chapter_id, &q.job_id)?;
        self.plan_form(
            &c,
            form,
            PlanInput {
                answers: q.answers,
                files: q.files.unwrap_or_default(),
                draft: q.mode == Some(SaveMode::Draft),
                partial: q.partial,
                revision: q.revision,
                chapter: q.chapter_id,
            },
        )
    }
    fn upload(&self, form: &Form, name: &str, bytes: Vec<u8>) -> Result<String> {
        let image = matches!(
            name.rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "png" | "jpg" | "jpeg" | "gif"
        );
        let mut dest = form.upload.clone().ok_or_else(bad)?;
        require(
            dest.host_str() == Some("mooc1.chaoxing.com")
                && dest.path() == "/upload-ans/ueditorupload/upload",
            "BAD_UPLOAD",
            "附件入口不符合预期。",
        )?;
        if !image {
            dest.set_path("/upload-ans/ueditorupload/attachment");
        }
        let len = bytes.len() as u64;
        let mime = mime_guess::from_path(name).first_or_octet_stream();
        let part = multipart::Part::bytes(bytes)
            .file_name(name.to_string())
            .mime_str(mime.as_ref())?;
        let reply = self
            .http
            .post(dest.as_str())
            .multipart(multipart::Form::new().part("upfile", part))
            .header("Referer", form.page.as_str())
            .header("X-Requested-With", "XMLHttpRequest")
            .single()
            .send()?;
        require(
            reply.status == 200,
            "UPLOAD_UNKNOWN",
            "附件上传没有返回确认。",
        )?;
        let data = reply.json()?;
        require(
            data["state"] == "SUCCESS"
                && !string(&data["url"]).is_empty()
                && (data["size"].is_null() || int(&data["size"]) == Some(len as i64)),
            "UPLOAD_UNKNOWN",
            "附件上传结果或大小未核实。",
        )?;
        let link = net::join(&format!("{MOOC}/upload-ans/"), &string(&data["url"]), true)?;
        crate::forms::retained::markup(&link, name, image)
    }
    fn submit(
        &self,
        form: &Form,
        b: &Value,
        draft: bool,
        reload: impl FnOnce() -> Result<Form>,
    ) -> Result<&'static str> {
        require(
            form.snapshot()? == string(&b["snapshot"]),
            "STALE",
            "题目、作答状态或附件入口发生变化。",
        )?;
        let files: Fields = serde_json::from_value(b["files"].clone()).map_err(|_| bad())?;
        let input: Answers = serde_json::from_value(b["answers"].clone()).map_err(|_| bad())?;
        let answers = form.validate(&input, &files, draft && b["partial"] == true)?;
        let at = self.attachments(&files)?;
        require(
            json!(at.manifest) == b["manifest"],
            "STALE",
            "待交附件已变更，请重新预览。",
        )?;
        let mut uploaded = Fields::new();
        build(form, &answers, &uploaded, draft)?;
        self.begin_write()?;
        for (key, bytes) in at.bytes {
            let markup = self.upload(form, &files[&key], bytes)?;
            uploaded.insert(key, markup);
        }
        if !uploaded.is_empty() {
            // Uploads can be slow. Recheck the same attempt before sending any
            // answers. Do not start a second action or upload the bytes again.
            let current = reload().and_then(|f| f.snapshot());
            require(
                current.is_ok_and(|rev| rev == b["snapshot"])
                    && self.verify_generation().is_ok()
                    && self
                        .action_validity
                        .as_ref()
                        .is_none_or(|v| v.contains(&now())),
                "STALE_AFTER_UPLOAD",
                "附件已上传，但答卷版本或有效期未能再次核实。未发送答案，请先核对平台记录。",
            )?;
        }
        let (url, fields) = build(form, &answers, &uploaded, draft)?;
        receipt(
            self.http
                .post(url.as_str())
                .form(&fields)
                .single()
                .header("Referer", form.page.as_str())
                .header("Origin", MOOC)
                .header("X-Requested-With", "XMLHttpRequest")
                .send(),
        )
    }
    pub fn commit_work(&self, kind: &str, b: &Value) -> Result {
        let c = self.course(&string(&b["course"]))?;
        let item = string(&b["item"]);
        let chapter = string(&b["chapter_id"]);
        let draft = kind == "draft";
        let quiz = !chapter.is_empty();
        let load = || {
            if quiz {
                self.quiz_form(&c, &chapter, &item)
            } else {
                let row = self.work(&c, &item)?;
                require(row.active(), "STALE", "已提交或不可作答。")?;
                self.assignment_form(&c, &row, true)
            }
        };
        let form = load()?;
        require(
            (draft && form.can_draft) || !draft && (kind == "quiz") == quiz,
            "STALE",
            "答卷模式已变化。",
        )?;
        let answers: Answers = serde_json::from_value(b["answers"].clone()).map_err(|_| bad())?;
        let files: Fields = serde_json::from_value(b["files"].clone()).map_err(|_| bad())?;
        let reply = match self.submit(&form, b, draft, load) {
            Err(e) if e.code == "STALE_AFTER_UPLOAD" => {
                return Ok(
                    json!({"state":"uncertain", "verification":"unverified", "verified":false,
                    "code":e.code,"message":e.message,"draft":draft,"response":null,
                    "submission_recorded":null,"answers_matched":null}),
                );
            }
            other => other?,
        };
        if reply == "rejected" {
            return Ok(work_receipt(reply, draft, None, None, false));
        }
        // Read back the status and the paper independently. A failed second read
        // must not erase an acknowledgement or upgrade it to a verified answer.
        let status = if quiz {
            self.jobs(&c, &chapter, false).and_then(|rows| {
                let task = find_task(&rows, &item)?;
                require(
                    task["kind"] == "quiz" && task["name"] == form.title,
                    "TARGET_CHANGED",
                    "测验目标已变化。",
                )?;
                Ok((
                    task["state"].clone(),
                    task["state"] == "passed",
                    task["state"] == "pending",
                    None,
                ))
            })
        } else {
            self.work(&c, &item).and_then(|row| {
                require(
                    row.title == form.title,
                    "TARGET_CHANGED",
                    "平台作业标题已变化。",
                )?;
                Ok((json!(row.status), row.finished(), row.active(), Some(row)))
            })
        };
        let (platform, finished, active, row) = match status {
            Ok(status) => status,
            Err(e) => {
                let mut result = work_receipt(reply, draft, None, None, false);
                result["code"] = json!(e.code);
                return Ok(result);
            }
        };
        let recorded = (finished || active).then_some(finished);
        let mut check_error = None;
        let matched = if (draft && active) || (!draft && finished) {
            let check = match row {
                Some(row) => self.assignment_form(&c, &row, draft),
                None => self.quiz_form(&c, &chapter, &item),
            };
            match check {
                Ok(after) => after.answer_match(&form, &answers, &files),
                Err(e) => {
                    check_error = Some(e.code);
                    None
                }
            }
        } else {
            None
        };
        let changed = form.questions.iter().any(|q| {
            answers
                .get(&q.id)
                .is_some_and(|a| q.my_answer.as_ref() != Some(a))
        });
        let mut result = work_receipt(reply, draft, recorded, matched, changed);
        result[if quiz { "platform" } else { "platform_status" }] = platform;
        if let Some(code) = check_error {
            result["code"] = json!(code);
        }
        Ok(result)
    }
}

// The journal's state determines whether another attempt is safe. Verification
// is the independent level of evidence available to the student and the agent.
fn work_receipt(
    reply: &str,
    draft: bool,
    recorded: Option<bool>,
    matched: Option<bool>,
    changed: bool,
) -> Value {
    let (state, verification, message) = if reply == "rejected" {
        ("rejected", "rejected", "平台拒绝了本次请求。")
    } else if matched == Some(false) {
        (
            "uncertain",
            "mismatch",
            "核对失败。回查的题目或答案与预览不一致，请核对平台记录，不要重发。",
        )
    } else if draft && recorded == Some(true) {
        (
            "uncertain",
            "unverified",
            "本次只请求暂存，但平台显示已交卷。请核对记录，不要重发。",
        )
    } else if !draft && recorded == Some(true) {
        if matched == Some(true) {
            (
                "verified",
                "matched",
                "平台已记录提交，逐项回查的答案与预览一致。",
            )
        } else {
            (
                "recorded",
                "recorded",
                "平台已记录提交，未能逐项核对答案或附件。",
            )
        }
    } else if draft && matched == Some(true) && changed {
        (
            "verified",
            "matched",
            "已重新读取草稿，逐项核对了本次保存的答案。尚未正式交卷。",
        )
    } else if draft && reply == "accepted" {
        (
            "accepted",
            "accepted",
            if matched == Some(true) {
                "平台已受理暂存。回查内容与原有草稿相同，无法确认本次是否写入。"
            } else {
                "平台已受理暂存，未能逐项核实草稿。"
            },
        )
    } else if reply == "accepted" {
        // Keep the replay lock on an acknowledged submission until manually reviewed.
        (
            "uncertain",
            "accepted",
            "平台已受理请求，尚未核实交卷记录，请勿重复提交。",
        )
    } else {
        (
            "uncertain",
            "unverified",
            "无法核实本次操作，请核对平台记录，不要重发。",
        )
    };
    json!({"state":state,"verification":verification, "verified":state=="verified",
        "message":message,"response":reply,"draft":draft,
        "submission_recorded":recorded,"answers_matched":matched})
}

#[cfg(test)]
mod coursework_tests;

#[cfg(test)]
mod integrity_tests;
