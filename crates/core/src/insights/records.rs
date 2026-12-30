use super::*;

fn metrics(section: &str, v: &Value, score: bool) -> Result {
    let value = match section {
        "job" => {
            json!({"done":count(&v["job"]),"total":count(&v["publishJobNum"]),"percent":percentage(&v["jobPer"])})
        }
        "work" => json!({"done":count(&v["finishCount"]),"total":count(&v["receivedNum"]),
            "percent":percentage(&v["finishPer"]),"score":score.then(||number(&v["workScore"])).flatten()}),
        "test" => json!({"done":count(&v["finishCount"]),"total":count(&v["testNum"]),
            "percent":percentage(&v["finishPer"]),"average":score.then(||number(&v["testAvgScore"])).flatten()}),
        "sign" => json!({"attended":count(&v["attendanceCount"]),"total":count(&v["allCount"]),
            "percent":percentage(&v["signPer"]),"absent":count(&v["absenceCount"]),"late":count(&v["lateCount"])}),
        "groupTask" => json!({"done":count(&v["taskNum"]),"total":count(&v["publishTaskNum"]),
            "percent":percentage(&v["taskPer"]),"score":score.then(||number(&v["taskScore"])).flatten()}),
        "videoTest" => json!({"done":count(&v["finishCount"]),"total":count(&v["count"])}),
        "live" => {
            json!({"live_minutes":number(&v["livingTime"]),"replay_minutes":number(&v["playbackTime"])})
        }
        "cxclass" => {
            json!({"live_minutes":number(&v["liveTime"]),"replay_minutes":number(&v["lookBackTime"]),"minutes":number(&v["watchTimeMinutes"])})
        }
        "self-exam" => {
            json!({"total":count(&v["quesCount"]),"accuracy":percentage(&v["objRightPercent"])})
        }
        "ai-evaluate-stat" => {
            json!({"done":count(&v["aiEvaluateReachCount"]),"total":count(&v["publishLibraryNum"]),"percent":percentage(&v["aiEvaluatePer"])})
        }
        "weekPv" => {
            let dates = v["dates"].as_array().ok_or_else(unknown)?;
            let counts = v["counts"].as_array().ok_or_else(unknown)?;
            require(
                dates.len() == counts.len() && dates.len() <= 31,
                "INCOMPLETE",
                "访问记录的日期和次数不匹配。",
            )?;
            let mut days = vec![];
            for (date, n) in dates.iter().zip(counts) {
                let date = label(date);
                require(
                    !date.is_empty() && date.chars().count() <= 24,
                    "INCOMPLETE",
                    "访问日期无法识别。",
                )?;
                days.push(json!({"date":date,"count":count(n).ok_or_else(unknown)?}));
            }
            return Ok(Value::Array(days));
        }
        _ => return Err(bad()),
    };
    require(
        value
            .as_object()
            .is_some_and(|m| m.values().any(|x| !x.is_null())),
        "STATS_UNAVAILABLE",
        "平台未返回可识别的个人数据。",
    )?;
    Ok(value)
}

fn duration(doc: &Html) -> Value {
    static VIDEO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"累计观看\s*([0-9.]+)\s*分钟").unwrap());
    static READ: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"累计阅读\s*([0-9.]+)\s*分钟").unwrap());
    let text = visible::text_of(doc.root_element());
    let take = |pattern: &Regex| pattern.captures(&text).and_then(|m| number(&json!(m[1])));
    json!({"video_minutes":take(&VIDEO),"reading_minutes":take(&READ)})
}
impl Portal<'_, '_> {
    fn history(&self, page: usize) -> Result {
        let (url, doc) = self.html("/task/s/index", true)?;
        let n = page.to_string();
        let mut params = self.params(true);
        params.extend([("page", n.as_str()), ("pageSize", "16"), ("status", "0")]);
        let result = self.json("/task/s/progress/detail", url.as_str(), &params, false)?;
        let data = &result["data"];
        let total = count(&data["pageInfo"]["totalPage"]).ok_or_else(unknown)? as usize;
        let groups = data["results"].as_array().ok_or_else(unknown)?;
        require(
            groups.len() <= 100
                && page <= total.max(1)
                && (total > 0 || groups.is_empty())
                && (!groups.is_empty() || total <= 1),
            "INCOMPLETE",
            "学习记录分页不完整或已变化。",
        )?;
        let mut items = vec![];
        for chapter in groups {
            self.check(chapter)?;
            let title = label(if chapter["combineName"].is_null() {
                &chapter["name"]
            } else {
                &chapter["combineName"]
            });
            let tasks = chapter["list"].as_array().ok_or_else(unknown)?;
            for task in tasks {
                self.check(task)?;
                let name = label(&task["name"]);
                require(
                    items.len() < 500 && !name.is_empty(),
                    "INCOMPLETE",
                    "本页任务记录不完整。",
                )?;
                let state = label(&task["status"]);
                let complete = match (int(&task["status0"]), state.as_str()) {
                    (Some(1), "未完成") | (Some(0), "已完成") => None,
                    (Some(1), _) | (_, "已完成") => Some(true),
                    (Some(0), _) | (_, "未完成" | "未开始") => Some(false),
                    _ => None,
                };
                let watch = &task["list"][0];
                self.check(watch)?;
                let score = &task["workScore"];
                self.check(score)?;
                let points = if self.enabled("showScore") && truth(&score["allowScore"]) {
                    number(&score["score"])
                } else {
                    None
                };
                items.push(json!({"chapter":title,"title":name,"kind":label(&task["type"]),
                    "status":state,"complete":complete,"finished_at":clean(&string(&task["completeTime"]),48),
                    "chapter_percent":percentage(&chapter["completePercent"]),"duration":label(&task["intro"]),
                    "watch_time":label(&watch["watchTimeStr"]),"watch_ms":count(&watch["watchTime"]),"score":points}));
            }
        }
        Ok(
            json!({"items":items,"duration":duration(&doc),"page":page,"total_pages":total,
            "next_page":(page<total).then_some(page+1),"complete":page==1&&total<=1}),
        )
    }
}
impl Client<'_> {
    pub(crate) fn class_points(&self, course: &str) -> Result {
        let portal = Portal::open(self, course)?;
        let v = portal.module("point")?;
        let points = number(&v["ponits"]);
        let activity = number(&v["totalActivityScore"]);
        let rate = percentage(&v["activityParticipationRate"]);
        require(
            points.is_some() || activity.is_some() || rate.is_some(),
            "STATS_UNAVAILABLE",
            "平台未显示本人的课堂积分或参与率。",
        )?;
        Ok(
            json!({"course":portal.course,"points":points,"activity_score":activity,
            "participation_percent":rate,"source":"student_point"}),
        )
    }
    pub(crate) fn learning_records(&self, course: &str, page: usize) -> Result {
        require(
            (1..=1000).contains(&page),
            "BAD_PAGE",
            "请提供有效的学习记录页号。",
        )?;
        let portal = Portal::open(self, course)?;
        let mut summary = json!({});
        let mut errors = vec![];
        let history = partial(&mut errors, "history", portal.history(page))?;
        if page == 1 {
            let mut modules = vec![
                "job",
                "work",
                "test",
                "sign",
                "groupTask",
                "videoTest",
                "weekPv",
            ];
            for (flag, section) in [
                ("showSelfExam", "self-exam"),
                ("showCxClass", "cxclass"),
                ("haveLivePlaybackTime", "live"),
            ] {
                if portal.enabled(flag) {
                    modules.push(section);
                }
            }
            if portal.config.get("v").is_some_and(|v| v == "3")
                && portal
                    .config
                    .get("isDigitalTextbook")
                    .is_some_and(|v| v == "false" || v == "0")
            {
                modules.push("ai-evaluate-stat");
            }
            for section in modules {
                let result = portal.module(section).and_then(|v| {
                    metrics(
                        section,
                        &v,
                        portal.enabled("showScore")
                            && v.get("allowScore").is_none_or(truth)
                            && v.get("showScore").is_none_or(truth),
                    )
                });
                if let Some(v) = partial(&mut errors, section, result)? {
                    summary[section] = v
                }
            }
        }
        require(
            history.is_some() || !summary.as_object().is_none_or(|o| o.is_empty()),
            "STATS_UNAVAILABLE",
            "本页没有可核对的学习记录，请稍后重试。",
        )?;
        let mut out = history.unwrap_or_else(
            || json!({"items":[],"page":page,"next_page":null,"total_pages":null,"complete":false}),
        );
        out["course"] = json!(portal.course);
        out["summary"] = summary;
        out["complete"] = json!(errors.is_empty() && out["complete"] == true);
        out["errors"] = json!(errors);
        Ok(out)
    }
}
