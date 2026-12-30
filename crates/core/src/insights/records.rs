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
// The student record can use -1 for incomplete. A numeric flag and
// contradictory visible text may never be promoted to a receipt.
fn task_status(code: Option<i64>, label: &str) -> Option<bool> {
    let from_code = match code {
        Some(1) => Some(true),
        Some(-1 | 0) => Some(false),
        _ => None,
    };
    let from_text = match label {
        "已完成" => Some(true),
        "未完成" | "未开始" => Some(false),
        _ => None,
    };
    if from_code.is_some() && from_text.is_some() && from_code != from_text {
        return None;
    }
    if code.is_some() && from_code.is_none() || !label.is_empty() && from_text.is_none() {
        return None;
    }
    from_code.or(from_text)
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
                let complete = task_status(int(&task["status0"]), &state);
                let receipt = crate::chapters::receipts::identity(
                    &task["chapterId"],
                    &task["jobId"],
                    &task["attachmentId"],
                );
                let finished = clean(&string(&task["completeTime"]), 48);
                let finished = (complete == Some(true)
                    && !matches!(finished.as_str(), "" | "-" | "--" | "—" | "/"))
                .then_some(finished);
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
                    "status":state,"complete":complete,"finished_at":finished,
                    "_receipt":receipt,"_chapter_id":string(&task["chapterId"]),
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
    // A bounded read of only the task history. Do not request unrelated
    // grade, class or activity summaries when reconciling one chapter.
    pub(crate) fn chapter_receipts(&self, course: &Course, chapter: &str) -> Result<Vec<Value>> {
        const MAX_HISTORY_PAGES: u64 = 8;
        let portal = Portal::open(self, &course.key)?;
        require(
            portal.course.key == course.key && portal.course.cpi == course.cpi,
            "ACCOUNT_CHANGED",
            "核对学习记录时选课关系已改变。",
        )?;
        let mut rows = Vec::new();
        let mut total = None;
        for page in 1..=MAX_HISTORY_PAGES {
            let mut result = portal.history(page as usize)?;
            let count = result["total_pages"].as_u64().ok_or_else(unknown)?;
            require(
                count <= MAX_HISTORY_PAGES && total.is_none_or(|n| n == count),
                "INCOMPLETE",
                "学习记录超出核对范围或分页已变化。",
            )?;
            total = Some(count);
            for row in result["items"].as_array_mut().ok_or_else(unknown)? {
                if row["_chapter_id"] == chapter {
                    rows.push(row.take());
                }
            }
            if page >= count {
                break;
            }
        }
        Ok(rows)
    }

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

#[test]
fn real_redacted_minus_one_is_unfinished_and_synthetic_conflicts_remain_unknown() {
    assert_eq!(task_status(Some(-1), "未完成"), Some(false));
    assert_eq!(task_status(Some(1), "已完成"), Some(true));
    assert_eq!(task_status(Some(-1), "已完成"), None);
    assert_eq!(task_status(Some(1), "未开始"), None);
    assert_eq!(task_status(Some(1), "超时"), None);
    assert_eq!(task_status(Some(99), "已完成"), None);
}
