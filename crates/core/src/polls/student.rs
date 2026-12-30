//! A student-facing form must describe its own submission. A type number or
//! a correctly-shaped quizDetail alone does not authorize posting to a route.
use super::*;
use crate::{
    catalog::{CheckClassAnswers, PrepareClassForm},
    classroom::{check_open, versioned},
};
use scraper::{ElementRef, Html};
use url::Url;

const SUBMIT: &str = "/v2/apis/studentQuestion/doQuestion";

fn incompatible() -> Problem {
    err(
        "NO_STUDENT_FORM",
        "未核实完整的学生表单，请在官方课堂页面操作。",
    )
}
fn visible(el: ElementRef<'_>) -> bool {
    std::iter::once(el)
        .chain(el.ancestors().filter_map(ElementRef::wrap))
        .all(|e| {
            let style = e
                .attr("style")
                .unwrap_or_default()
                .split_whitespace()
                .collect::<String>()
                .to_ascii_lowercase();
            e.attr("disabled").is_none()
                && e.attr("hidden").is_none()
                && e.attr("aria-hidden") != Some("true")
                && !style.contains("display:none")
                && !style.contains("visibility:hidden")
                && !matches!(e.value().name(), "template" | "noscript")
        })
}

fn verify_form(html: &str, url: &Url, c: &Course, aid: &str, questions: &[Value]) -> Result<()> {
    let doc = Html::parse_document(html);
    if doc.select(&dom::sel(".captcha,.verify-mask,iframe,input[type=password],input[form],select[form],textarea[form],[formaction],base[href]")).next().is_some(){
        return Err(incompatible());
    }
    let forms = doc
        .select(&dom::sel("form[action][method]"))
        .filter(|el| {
            el.attr("method")
                .is_some_and(|m| m.eq_ignore_ascii_case("post"))
                && el.attr("onsubmit").is_none()
                && el.attr("target").is_none()
                && el
                    .attr("enctype")
                    .is_none_or(|e| e == "application/x-www-form-urlencoded")
                && el
                    .attr("action")
                    .and_then(|s| url.join(s).ok())
                    .is_some_and(|u| u.as_str() == format!("{MOBILE}{SUBMIT}"))
        })
        .collect::<Vec<_>>();
    let [form] = forms.as_slice() else {
        return Err(incompatible());
    };
    if !visible(*form) {
        return Err(incompatible());
    }
    let mut hidden = BTreeMap::<String, Vec<String>>::new();
    let mut controls = BTreeMap::<String, Vec<ElementRef<'_>>>::new();
    let mut submit = 0;
    for el in form.select(&dom::sel("input,textarea,button,select,[contenteditable]")) {
        let key = dom::attr(el, "name");
        let tag = el.value().name();
        let ty = dom::attr(el, "type").to_ascii_lowercase();
        if el.attr("disabled").is_some()
            || el.attr("readonly").is_some()
            || el.attr("onclick").is_some()
            || el.attr("onchange").is_some()
        {
            return Err(incompatible());
        }
        if (tag == "input" || tag == "button")
            && (ty == "submit" || (tag == "button" && ty.is_empty()))
            && key.is_empty()
            && visible(el)
        {
            let label = if tag == "button" {
                dom::text(el)
            } else {
                dom::attr(el, "value").to_string()
            };
            if !matches!(
                label.trim(),
                "提交" | "提交反馈" | "提交问卷" | "提交答案" | "提交练习" | "确认提交"
            ) {
                return Err(incompatible());
            }
            submit += 1;
        } else if tag == "input"
            && ty == "hidden"
            && [
                "courseId",
                "classId",
                "activeId",
                "questionId",
                "preventsubmit",
            ]
            .contains(&key)
        {
            hidden
                .entry(key.to_owned())
                .or_default()
                .push(dom::attr(el, "value").to_owned());
        } else if let Some(qid) = key.strip_prefix("answer").filter(|v| is_id(v))
            && visible(el)
        {
            controls.entry(qid.to_owned()).or_default().push(el);
        } else {
            return Err(incompatible());
        }
    }
    if submit != 1 || controls.len() != questions.len() {
        return Err(incompatible());
    }
    for (k, v) in [
        ("courseId", c.id.as_str()),
        ("classId", &c.class),
        ("activeId", aid),
        ("preventsubmit", "1"),
    ] {
        if !hidden
            .get(k)
            .is_some_and(|vals| vals.len() == 1 && vals[0] == v)
        {
            return Err(incompatible());
        }
    }
    let expected = questions
        .iter()
        .map(|q| string(&q["id"]))
        .collect::<Vec<_>>();
    if hidden.get("questionId") != Some(&expected) {
        return Err(incompatible());
    }
    for q in questions {
        let els = controls.get(&string(&q["id"])).ok_or_else(incompatible)?;
        for el in els {
            if let Some(group) = el
                .ancestors()
                .filter_map(ElementRef::wrap)
                .find(|e| e.value().name() == "fieldset")
                && let Some(legend) = group.select(&dom::sel("legend")).next()
                && !dom::text(legend).is_empty()
                && dom::text(legend) != string(&q["title"])
            {
                return Err(incompatible());
            }
        }
        if q["supported"] != true
            || els.iter().any(|el| {
                el.attr("checked").is_some()
                    || el.attr("required").is_some() && q["required"] != true
            })
        {
            return Err(incompatible());
        }
        match int(&q["type"]) {
            Some(0 | 1 | 3 | 16) => {
                let options = q["options"].as_array().ok_or_else(incompatible)?;
                let ty = if int(&q["type"]) == Some(1) {
                    "checkbox"
                } else {
                    "radio"
                };
                if options.len() != els.len()
                    || !els.iter().zip(options).all(|(el, opt)| {
                        let label = el
                            .ancestors()
                            .filter_map(ElementRef::wrap)
                            .find(|e| e.value().name() == "label")
                            .map(dom::text);
                        el.value().name() == "input"
                            && el.attr("type") == Some(ty)
                            && el.attr("value") == opt["value"].as_str()
                            && label
                                .as_ref()
                                .is_none_or(|s| s.is_empty() || opt["content"] == *s)
                    })
                {
                    return Err(incompatible());
                }
            }
            Some(4 | 6) => {
                let [el] = els.as_slice() else {
                    return Err(incompatible());
                };
                if el.value().name() != "textarea"
                    || !dom::text(*el).is_empty()
                    || el.attr("minlength").is_some()
                    || el
                        .attr("maxlength")
                        .is_some_and(|n| !n.parse::<usize>().is_ok_and(|n| n >= 3000))
                {
                    return Err(incompatible());
                }
            }
            _ => return Err(incompatible()),
        }
    }
    Ok(())
}

fn blocked(mut data: Value, code: &str) -> Result {
    data["writable"] = json!(false);
    data["form_error"] = json!(code);
    data["block_message"] = json!("未能核对完整的学生表单、权限或题目，请在官方课堂页面查看。");
    versioned(data)
}

impl Client<'_> {
    fn source_for(&self, c: &Course, row: &Value, sheet: &Sheet) -> Result<Url> {
        let aid = string(&row["id"]);
        require(
            sheet.data["form_bound"] == true && sheet.data["writable"] == true,
            "NO_STUDENT_FORM",
            "未能确认完整的学生表单。",
        )?;
        let url = page::student_url(&string(&row["_quiz_page"]), c, &aid, &self.who.uid)?;
        let response = self.http.get(&url).single().send()?;
        if response.status != 200 {
            return Err(incompatible());
        }
        verify_form(
            response.text()?,
            &url,
            c,
            &aid,
            sheet.data["questions"]
                .as_array()
                .ok_or_else(incompatible)?,
        )?;
        Ok(url)
    }

    pub(super) fn load_class_form(
        &self,
        c: &Course,
        row: &Value,
        write: bool,
    ) -> Result<(Sheet, Option<Url>)> {
        let kind = match int(&row["type_id"]) {
            Some(46) => "feedback",
            Some(68) => "interactive_practice",
            Some(14) => "questionnaire",
            _ => return Err(err("WRONG_ACTIVITY", "请选择学生反馈、互动练习或问卷。")),
        };
        let mut sheet = match self.form_sheet(c, row) {
            Ok(sheet) => sheet,
            Err(e)
                if !write
                    && matches!(
                        e.code,
                        "NO_QUESTIONS"
                            | "UNKNOWN_PAGE"
                            | "NO_DETAIL"
                            | "NO_PERMISSION"
                            | "INCOMPLETE"
                            | "UNKNOWN_WIDGET"
                    ) =>
            {
                let mut data = context(c, row);
                data["kind"] = json!(kind);
                data["questions"] = json!([]);
                data["participated"] = Value::Null;
                data["description"] = row["description"].clone();
                data["questions_hidden"] = json!(true);
                return Ok((
                    Sheet {
                        data: blocked(data, e.code)?,
                        fields: vec![],
                        assets: vec![],
                        conflicting: false,
                    },
                    None,
                ));
            }
            Err(e) => return Err(e),
        };
        sheet.data["kind"] = json!(kind);
        sheet.data["description"] = row["description"].clone();
        let mut action = None;
        if sheet.data["participated"] == false && sheet.data["writable"] == true {
            match self.source_for(c, row, &sheet) {
                Ok(url) => action = Some(url),
                Err(e) if !write && !e.fatal() => sheet.data = blocked(sheet.data, e.code)?,
                Err(e) => return Err(e),
            }
        }
        if write {
            check_open(&sheet.data)?;
            ensure_new(&sheet.data)?;
            require(
                action.is_some(),
                "NO_STUDENT_FORM",
                "当前活动未提供完整的学生表单。",
            )?;
        }
        let key = fingerprint(&(&sheet.data, action.as_ref().map(|u| u.path())))?;
        sheet.data["revision"] = json!(key);
        Ok((sheet, action))
    }
    pub(crate) fn class_form(&self, c: &Course, aid: &str) -> Result {
        let row = self.activity(c, aid, false)?;
        Ok(self.load_class_form(c, &row, false)?.0.data)
    }
    pub(crate) fn prepare_class_form(&self, q: PrepareClassForm) -> Result {
        let c = self.course(&q.course)?;
        let row = self.activity(&c, &q.activity_id, true)?;
        let form = self.load_class_form(&c, &row, true)?.0.data;
        match_revision(&form, &q.revision)?;
        let choices = validate(&form, &q.answers)?;
        let action = match form["kind"].as_str() {
            Some("feedback") => "提交课堂反馈",
            Some("interactive_practice") => "提交互动练习",
            _ => "提交问卷",
        };
        Preview{client:self,kind:"class_form",
            target:json!([if form["type_id"]==14 {"poll"}else{"class_form"},c.key,q.activity_id]),
            label:label(action,&c,&form),ttl:120,
            payload:json!({"course":c.key,"id":q.activity_id,"revision":q.revision,"choices":choices}),
            display:json!({"form":form,"answers":choices})}.save()
    }
    pub(crate) fn commit_class_form(&self, b: &Value) -> Result {
        let c = self.course(&string(&b["course"]))?;
        let aid = string(&b["id"]);
        let row = self.activity(&c, &aid, true)?;
        let (sheet, source) = self.load_class_form(&c, &row, true)?;
        match_revision(&sheet.data, &string(&b["revision"]))?;
        let choices = validate(
            &sheet.data,
            &serde_json::from_value(b["choices"].clone()).map_err(|_| bad())?,
        )?;
        let mut fields = vec![
            ("preventsubmit".to_owned(), "1".to_owned()),
            ("courseId".into(), c.id.clone()),
            ("classId".into(), c.class.clone()),
            ("activeId".into(), aid.clone()),
        ];
        append_answers(&sheet.data, &choices, &mut fields)?;
        let plan = self
            .http
            .post(format!("{MOBILE}{SUBMIT}"))
            .header("Referer", source.ok_or_else(incompatible)?.as_str())
            .form(&fields);
        check_open(&sheet.data)?;
        self.begin_write()?;
        let reply = receipt(plan.single().send())?;
        let after = self.activity(&c, &aid, false)?;
        let latest = self.load_class_form(&c, &after, false)?.0;
        let matched = latest.matching(&sheet, &choices);
        let participated = latest.data["participated"] == true;
        let consistent = latest.data["form_bound"] == true
            && matched == Some(true)
            && latest.data["anonymity"] == sheet.data["anonymity"];
        let mut result = personal_readback(reply, participated, consistent);
        result["answers_matched"] = json!(matched);
        result["participated"] = latest.data["participated"].clone();
        Ok(result)
    }
    pub(crate) fn check_class_answers(&self, q: CheckClassAnswers) -> Result {
        let c = self.course(&q.course)?;
        let row = self.activity(&c, &q.activity_id, false)?;
        let data = if q.form || matches!(int(&row["type_id"]), Some(46 | 68)) {
            self.load_class_form(&c, &row, false)?.0.data
        } else {
            self.load_sheet(&c, &row, row["type_id"] == 42, false)?.data
        };
        match_revision(&data, &q.revision)?;
        let questions = data["questions"].as_array().ok_or_else(unknown)?;
        let mut issues = vec![];
        let mut count = 0;
        let mut answered = 0;
        for (i, question) in questions.iter().enumerate() {
            let id = string(&question["id"]);
            let checked = match q.answers.get(&id) {
                Some(Answer::Parts(parts)) => check_values(question, &mut parts.clone()),
                Some(Answer::Text(text)) => check_values(question, &mut vec![text.clone()]),
                None if question["required"] == false => continue,
                None => Err(err("MISSING", "未填写必答题。")),
            };
            answered += usize::from(q.answers.contains_key(&id));
            if let Err(e) = checked {
                issues.push(json!({"id":id,"number":i+1,"code":e.code,"message":e.message}));
            } else {
                count += 1;
            }
        }
        for key in q.answers.keys() {
            if !questions.iter().any(|v| v["id"] == *key) {
                issues.push(
                    json!({"code":"UNKNOWN_QUESTION","message":"存在不属于当前活动的题号。"}),
                );
            }
        }
        Ok(
            json!({"checked":questions.len(),"answered":answered,"valid_answers":count,"issues":issues,
            "ready":count>0 && issues.is_empty() && data["writable"]==true,"writable":data["writable"],
            "anonymous":data["anonymous"],"anonymity":data["anonymity"],"saved":false,"submitted":false}),
        )
    }
}

#[cfg(test)]
mod tests;
