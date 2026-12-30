//! A learning task in the course's 任务 tab is separate from a chapter job or classroom event.
//! Only receive the per-user task locator from the current session. Never export or synthesize it.
use super::*;
use crate::{forms::visible::text_of, schedule};
const ENGINE: &str = "https://task.chaoxing.com";

fn identity(v: &Value, c: &Course, uid: &str, task: &str) -> Result<()> {
    for (name, expected) in [
        ("courseId", c.id.as_str()),
        ("moocCourseId", &c.id),
        ("classId", &c.class),
        ("moocClassId", &c.class),
        ("clazzId", &c.class),
        ("puid", uid),
        ("currentPuid", uid),
        ("taskId", task),
    ] {
        let actual = &v[name];
        require(
            actual.is_null() || actual == "" || string(actual) == expected,
            "TARGET_CHANGED",
            "学习任务与当前用户、课程或班级不一致。",
        )?;
    }
    Ok(())
}
fn clean_label(raw: &Value, size: usize) -> String {
    let doc = Html::parse_fragment(raw.as_str().unwrap_or_default());
    clean(&text_of(doc.root_element()), size)
}
fn time(v: &Value) -> Option<String> {
    if let Some(t) = crate::classroom::timestamp(v) {
        return Some(schedule::time_string(&json!(t)));
    }
    let raw = v.as_str()?.trim().replace('T', " ");
    let minute = raw.get(..16)?;
    let stamp = schedule::parse_time(minute)?;
    if raw.len() > 16
        && (!raw[16..].starts_with(':')
            || raw[17..].len() != 2
            || raw[17..].parse::<u8>().ok()? > 59)
    {
        return None;
    }
    Some(schedule::iso(stamp).replace('T', " ")[..16].to_owned())
}
fn finished(v: &Value) -> Option<bool> {
    match string(v).as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}
fn list(data: &Value, c: &Course, uid: &str) -> Result<Vec<Value>> {
    require(
        truth(&data["result"]),
        "NO_STUDY_TASK",
        "未能核实课程学习任务列表。",
    )?;
    let rows = data["data"]
        .as_array()
        .or_else(|| data["data"]["taskList"].as_array())
        .ok_or_else(unknown)?;
    let mut seen = BTreeSet::new();
    let mut out = vec![];
    require(rows.len() <= 500, "TOO_LARGE", "学习任务过多。")?;
    for row in rows {
        let key = string(&row["id"]);
        id(&key)?;
        require(
            seen.insert(key.clone()),
            "AMBIGUOUS",
            "学习任务编号不唯一。",
        )?;
        identity(row, c, uid, &key)?;
        let name = clean_label(&row["name"], 300);
        require(!name.is_empty(), "UNKNOWN_PAGE", "学习任务缺少标题。")?;
        let count = int(&row["planCount"]).filter(|n| *n >= 0);
        let done = int(&row["planFinishCount"]).filter(|n| *n >= 0);
        require(
            done.zip(count).is_none_or(|(a, b)| a <= b),
            "UNKNOWN_PAGE",
            "已完成项数超出任务总数。",
        )?;
        let status = first(row, &["userTaskQualifyStatusName", "qualifyStatusName"]);
        let status = matches!(
            status.as_str(),
            "已达标" | "达标" | "未达标" | "待核实" | "进行中"
        )
        .then_some(status);
        let progress = string(&row["taskStudyProgress"]);
        let percent = progress
            .trim()
            .strip_suffix('%')
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|f| f.is_finite() && (0.0..=100.0).contains(f));
        out.push(
            json!({"task_id":key,"title":name,"plan_count":count,"finished_count":done,
            "progress_percent":percent,
            "all_items_finished":done.zip(count).filter(|(_,b)|*b>0).map(|(a,b)|a==b),
            "qualification":status,"qualification_code":int(&row["userTaskQualifyStatus"]),
            "starts":time(&row["startDate"]),"ends":time(&row["endDate"])}),
        );
    }
    Ok(out)
}
fn valid_locator(value: &str) -> Result<String> {
    require(
        (1..=2048).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_/+=%".contains(&b)),
        "NO_STUDY_TASK",
        "未能确认本次学习任务入口。",
    )?;
    Ok(value.to_owned())
}
fn page_locator(raw: &str) -> Result<String> {
    static KEY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)^\s*const\s+eTaskUserId\s*=\s*["']([0-9a-zA-Z_.+%=/\-]+)["']\s*;?\s*$"#)
            .unwrap()
    });
    let doc = Html::parse_document(raw);
    let mut values = vec![];
    for node in doc.select(&sel("head > script:not([src]),body > script:not([src])")) {
        let s = node.text().collect::<String>();
        for cap in KEY.captures_iter(&s) {
            values.push(valid_locator(&cap[1])?);
        }
    }
    require(values.len() == 1, "NO_STUDY_TASK", "没有唯一学习任务入口。")?;
    Ok(values.remove(0))
}
fn check_target(link: &Url, c: &Course, task: &str) -> Result<()> {
    require(
        link.host_str() == Some("task.chaoxing.com"),
        "TARGET_CHANGED",
        "学习任务跳转离开了任务服务。",
    )?;
    for (k, v) in [
        ("taskId", task),
        ("moocClassId", &c.class),
        ("classId", &c.class),
        ("courseId", &c.id),
    ] {
        require(
            dom::param(link, k)?.is_none_or(|s| s == v),
            "TARGET_CHANGED",
            "学习任务与本班分配记录不符。",
        )?;
    }
    Ok(())
}
impl Client<'_> {
    fn study_locator(&self, c: &Course, task: &str) -> Result<String> {
        let url = Url::parse_with_params(
            &format!("{ENGINE}/api/v1/middlePageApi/jumpStudyPlanList"),
            [("taskId", task), ("moocClassId", c.class.as_str())],
        )
        .map_err(|_| bad())?;
        let mut response = match self.http.head(url.as_str()).single().send() {
            Err(e) if e.code == "HTTP_ERROR" && int(&e.details["status"]) == Some(405) => {
                self.http.get(url.as_str()).single().send()?
            }
            Ok(r) if r.status == 200 => self.http.get(url.as_str()).single().send()?,
            r => r?,
        };
        for _ in 0..3 {
            if response.status == 200 {
                return page_locator(response.text()?);
            }
            let redirect = response
                .headers
                .get("location")
                .and_then(|h| h.to_str().ok())
                .ok_or_else(unknown)?;
            let next = join(response.url.as_str(), redirect, false)?;
            check_target(&next, c, task)?;
            if let Some(value) = dom::param(&next, "encryTaskUserId")? {
                return valid_locator(&value);
            }
            require(
                next.path().starts_with("/userStudyPlan/"),
                "TARGET_CHANGED",
                "无法确认任务详情入口。",
            )?;
            response = self.http.get(next.as_str()).single().send()?;
        }
        Err(unknown())
    }
    pub fn study_plans(&self, course: &str, task_id: &str) -> Result {
        let c = self.course(course)?;
        let page = self
            .http
            .get(format!("{MOBILE}/v2/apis/active/getData"))
            .query(&[
                ("DB_STRATEGY", "DEFAULT"),
                ("courseId", &c.id),
                ("classId", &c.class),
            ])
            .single()
            .send()?;
        require(
            page.status == 200,
            "NO_STUDY_TASK",
            "学习任务入口发生跳转。",
        )?;
        let rows = list(&page.json()?, &c, &self.who.uid)?;
        if task_id.is_empty() {
            return Ok(json!({"course":c,"items":rows}));
        }
        id(task_id)?;
        let task = rows
            .into_iter()
            .find(|r| r["task_id"] == task_id)
            .ok_or_else(|| err("NO_STUDY_TASK", "未找到本班学习任务。"))?;
        let locator = self.study_locator(&c, task_id)?;
        let response = self
            .http
            .get(format!("{ENGINE}/userStudyPlan/getUserStandard"))
            .query(&[("encryTaskUserId", &locator)])
            .single()
            .send()?;
        require(
            response.status == 200,
            "NO_STUDY_TASK",
            "学习计划入口发生变化。",
        )?;
        let raw = response.json()?;
        require(
            ["result", "success"]
                .iter()
                .all(|k| raw.get(k).is_none_or(truth))
                && raw
                    .get("status")
                    .is_none_or(|v| truth(v) || int(v) == Some(200)),
            "NO_STUDY_TASK",
            "未能确认本人计划。",
        )?;
        let dto = &raw["data"]["userTaskQualifyDTO"];
        identity(dto, &c, &self.who.uid, task_id)?;
        let plans = match dto["planUserBOList"].as_array() {
            Some(rows) => rows.iter().collect::<Vec<_>>(),
            None => dto["passStandardCalcResultDTOList"]
                .as_array()
                .ok_or_else(unknown)?
                .iter()
                .map(|r| &r["planUserBO"])
                .collect(),
        };
        require(plans.len() <= 500, "TOO_LARGE", "计划项目数量过多。")?;
        let mut items = vec![];
        let mut seen = BTreeSet::new();
        let mut unresolved = 0;
        for (i, entry) in plans.into_iter().enumerate() {
            let plan = &entry["plan"];
            if !plan.is_object() {
                unresolved += 1;
                continue;
            }
            identity(entry, &c, &self.who.uid, task_id)?;
            identity(plan, &c, &self.who.uid, task_id)?;
            let code = int(&plan["planType"]);
            let title = clean_label(&plan["name"], 300);
            if title.is_empty() {
                unresolved += 1;
                continue;
            }
            let external = string(&plan["externalDataId"]);
            let key = fingerprint(&(
                &self.scope,
                &c.key,
                task_id,
                &plan["id"],
                &external,
                &title,
                code,
            ))?;
            require(seen.insert(key.clone()), "AMBIGUOUS", "计划项目编号重复。")?;
            items.push(json!({"ref":key,"number":i+1,"title":title,"description":clean_label(&plan["introduce"],3000),
                "kind":match code{Some(1)=>"topic",Some(4)=>"homework",_=>"other"},"type_code":code,"finished":finished(&entry["finish"]),
                "starts":time(&plan["startDate"]),"ends":time(&plan["endDate"]),"can_locate_chapter":code==Some(1)&&is_id(&external),
                "_external":external}));
        }
        let complete =
            unresolved == 0 && int(&task["plan_count"]).is_none_or(|n| n == items.len() as i64);
        Ok(
            json!({"course":c,"task":task,"items":items,"unresolved":unresolved,"complete":complete}),
        )
    }
    pub fn study_plan_chapter(&self, course: &str, task: &str, reference: &str) -> Result {
        let data = self.study_plans(course, task)?;
        let c = self.course(&string(&data["course"]["key"]))?;
        let row = data["items"]
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|p| p["ref"] == reference && p["can_locate_chapter"] == true)
            })
            .ok_or_else(|| err("MISSING_PLAN", "未找到对应的章节计划。"))?;
        let topic = string(&row["_external"]);
        let landing = self
            .http
            .get(format!("{ANS}/coursetopic/topicdetailsmiddle"))
            .query(&[
                ("taskEngine", "true"),
                ("courseid", &c.id),
                ("clazzid", &c.class),
                ("cpi", &c.cpi),
                ("topicid", id(&topic)?),
                ("ut", "s"),
            ])
            .single()
            .send()?;
        let location = landing
            .headers
            .get("location")
            .and_then(|s| s.to_str().ok())
            .ok_or_else(unknown)?;
        let url = join(landing.url.as_str(), location, false)?;
        require(
            matches!(
                url.host_str(),
                Some("mooc1.chaoxing.com" | "mooc2-ans.chaoxing.com" | "mooc1-2.chaoxing.com")
            ),
            "TARGET_CHANGED",
            "章节跳转站点不一致。",
        )?;
        for (key, expected) in [
            ("courseid", &c.id),
            ("classid", &c.class),
            ("clazzid", &c.class),
            ("cpi", &c.cpi),
            ("topicid", &topic),
        ] {
            require(
                dom::param(&url, key)?.is_none_or(|s| s == *expected),
                "TARGET_CHANGED",
                "章节跳转与本课程不符。",
            )?;
        }
        let chapter = dom::param(&url, "chapterid")?.ok_or_else(unknown)?;
        let tree = self.tree_for(&c)?;
        let mut matches = tree["items"]
            .as_array()
            .ok_or_else(unknown)?
            .iter()
            .filter(|r| r["chapter_id"] == chapter && r["locked"] == false);
        let visible = matches
            .next()
            .ok_or_else(|| err("CHAPTER_UNAVAILABLE", "章节未开放或不在当前课程目录。"))?;
        require(matches.next().is_none(), "AMBIGUOUS", "章节编号重复。")?;
        Ok(json!({"course":c,"chapter":visible}))
    }
}

#[cfg(test)]
mod tests;
