//! Only a one-use claim may reach the upload and submission paths.
use crate::{
    auth::Client,
    catalog::{Answer, Answers, PrepareHomework, PrepareQuiz, SaveMode},
    chapters::{cards_url, find_task},
    common::*,
    courses::Course,
    dom,
    files::download,
    forms::{Fields, Form, rich, valid_action},
    journal::{Preview, readback, receipt},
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
    static OLD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:answer(?:Editor|type)?|tiankongsize)\d+$").unwrap());
    let mut url = form.action.clone().ok_or_else(unknown)?;
    valid_action(&url)?;
    let mut fields = form
        .fields
        .iter()
        .filter(|(k, _)| !OLD.is_match(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<Fields>();
    let mut args = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect::<Fields>();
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
    fields.insert(
        "answerwqbid".into(),
        form.questions
            .iter()
            .map(|q| format!("{},", q.id))
            .collect(),
    );
    for q in &form.questions {
        let k = &q.id;
        fields.insert(format!("answertype{k}"), q.ty.to_string());
        match answers.get(k).ok_or_else(bad)? {
            Answer::Parts(v) => {
                fields.insert(format!("tiankongsize{k}"), v.len().to_string());
                for (idx, t) in v.iter().enumerate() {
                    let old = fields.insert(format!("answerEditor{k}{}", idx + 1), escape(t));
                    require(old.is_none(), "AMBIGUOUS", "填空题的回答字段有冲突。")?;
                }
            }
            Answer::Text(t) => {
                let key = format!("answer{k}");
                let mut val = t.clone();
                if q.ty == 3 && !form.quiz {
                    val = if val == "true" { "Right" } else { "Wrong" }.into();
                }
                if rich(q.ty) {
                    if !val.is_empty() {
                        val = format!("<p>{}</p>", escape(&val).replace('\n', "<br>"));
                    }
                    if let Some(markup) = uploaded.get(k) {
                        val.push_str(markup);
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
        }
    }
    Ok((url, fields))
}

struct Attachments {
    manifest: BTreeMap<String, Value>,
    bytes: BTreeMap<String, Vec<u8>>,
}
impl Client<'_> {
    pub fn assignment_form(&self, c: &Course, item: &Work, open: bool) -> Result<Form> {
        let response = self.work_page(c, item, open)?;
        let writable = open && item.active() && response.url.path().ends_with("/dowork");
        let mut form = Form::parse(
            response.url.clone(),
            response.text()?,
            item.title.clone(),
            item.work_id.clone(),
            false,
            writable,
        )?;
        if writable {
            let answer = dom::param(&item.url, "answerid")?.unwrap_or_default();
            form.bind(c, &item.work_id, &answer, "", "0")?;
        } else {
            form.issues.push("当前只读，未开启可写作答。".into());
        }
        Ok(form)
    }
    pub fn assignment(&self, s: &str, w: &str, open: bool) -> Result {
        let c = self.course(s)?;
        let work = self.work(&c, w)?;
        let mut data = self.assignment_form(&c, &work, open)?.show();
        data["course"] = json!(c);
        data["status"] = json!(work.status);
        Ok(data)
    }
    pub fn assignment_file(&self, s: &str, w: &str, reference: &str, open: bool) -> Result {
        let c = self.course(s)?;
        let form = self.assignment_form(&c, &self.work(&c, w)?, open)?;
        let item = form
            .resources
            .iter()
            .find(|r| r.r#ref == reference && r.downloadable)
            .ok_or_else(|| err("NO_FILE", "附件已变化，或需要在官方页面查看。"))?;
        download(
            self.http.get(&item.url),
            &self.app.paths.downloads,
            &item.name,
            None,
        )
    }
    pub fn quiz_form(&self, c: &Course, ch: &str, key: &str) -> Result<Form> {
        let rows = self.jobs(c, ch, true)?;
        let task = find_task(&rows, key)?;
        let work_id = string(&task["_work"]);
        require(
            task["kind"] == "quiz" && task["state"] == "pending" && !work_id.is_empty(),
            "QUIZ_UNAVAILABLE",
            "当前任务不是可作答的常规测验。",
        )?;
        let res = self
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
            .header("Referer", cards_url(c, ch)?.as_str())
            .send()?;
        require(
            res.url.host_str() == Some("mooc1.chaoxing.com")
                && res.url.path().ends_with("/work/doHomeWorkNew"),
            "QUIZ_UNAVAILABLE",
            "当前入口不是常规章节测验。",
        )?;
        let real = dom::param(&res.url, "workid")?.unwrap_or_else(|| work_id.clone());
        require(
            !is_id(&work_id) || work_id == real,
            "TARGET_CHANGED",
            "测验编号不符。",
        )?;
        let answer = dom::param(&res.url, "workanswerid")?.unwrap_or_default();
        let mut f = Form::parse(
            res.url.clone(),
            res.text()?,
            string(&task["name"]),
            key.to_string(),
            true,
            true,
        )?;
        f.bind(c, &real, &answer, key, ch)?;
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
    fn plan_form(
        &self,
        c: &Course,
        form: Form,
        mode: &'static str,
        answers: Answers,
        files: Fields,
        ch: &str,
    ) -> Result {
        let normalized = form.validate(&answers, &files)?;
        let at = self.attachments(&files)?;
        let title = match mode {
            "draft" => "暂存作业",
            "submit" => "正式提交作业",
            "quiz" => "正式提交章节测验",
            _ => return Err(bad()),
        };
        let label = format!(
            "{title} · {} [{}] · {} [{}]",
            c.name, c.key, form.title, form.item
        );
        let payload = json!({"course":c.key,"item":form.item,"snapshot":form.snapshot()?,"answers":normalized,"files":files,
            "manifest":at.manifest,"chapter_id":ch});
        let display = json!({"mode":title,"title":form.title,"questions":form.questions.len(),"answers":normalized,"files":at.manifest});
        Preview {
            client: self,
            kind: mode,
            target: json!([
                if form.quiz { "quiz" } else { "work" },
                c.key,
                ch,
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
            if q.mode == SaveMode::Draft {
                "draft"
            } else {
                "submit"
            },
            q.answers,
            q.files.unwrap_or_default(),
            "",
        )
    }
    pub fn prepare_quiz(&self, q: PrepareQuiz) -> Result {
        let c = self.course(&q.course)?;
        let form = self.quiz_form(&c, &q.chapter_id, &q.job_id)?;
        self.plan_form(&c, form, "quiz", q.answers, Fields::new(), &q.chapter_id)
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
        let u = escape(link.as_str());
        let name = escape(name);
        Ok(if image {
            format!(r#"<p><img src="{u}" alt="{name}"></p>"#)
        } else {
            format!(r#"<p><a href="{u}" target="_blank" rel="noopener">{name}</a></p>"#)
        })
    }
    fn submit(&self, form: &Form, b: &Value, draft: bool) -> Result<&'static str> {
        require(
            form.snapshot()? == string(&b["snapshot"]),
            "STALE",
            "题目、作答状态或附件入口发生变化。",
        )?;
        let files: Fields = serde_json::from_value(b["files"].clone()).map_err(|_| bad())?;
        let input: Answers = serde_json::from_value(b["answers"].clone()).map_err(|_| bad())?;
        let answers = form.validate(&input, &files)?;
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
        let form = if kind == "quiz" {
            self.quiz_form(&c, &chapter, &item)?
        } else {
            let row = self.work(&c, &item)?;
            require(row.active(), "STALE", "已提交或不可作答。")?;
            self.assignment_form(&c, &row, true)?
        };
        let reply = self.submit(&form, b, kind == "draft")?;
        if kind == "draft" {
            return Ok(
                json!({"state":reply,"verified":false,"message":if reply=="accepted"{"已受理暂存，未正式交卷。"}else{"尚未确认草稿保存。"}}),
            );
        }
        if kind == "quiz" {
            let rows = self.jobs(&c, &chapter, false)?;
            let current = find_task(&rows, &item)?;
            let mut result = readback(
                reply,
                current["kind"] == "quiz" && current["state"] == "passed",
            );
            result["platform"] = current["state"].clone();
            return Ok(result);
        }
        let row = self.work(&c, &item)?;
        let mut out = readback(reply, row.finished() && form.title == row.title);
        out["platform_status"] = json!(row.status);
        Ok(out)
    }
}
