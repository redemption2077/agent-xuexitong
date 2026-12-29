//! Cross-check every source before reading a second one or preparing a write.
use super::*;
use crate::classroom::{check_open, timestamp};

#[derive(Default)]
struct Evidence {
    attendance: mine::Attendance,
    anonymous: bool,
    count: Option<usize>,
    closed: bool,
    no_permission: bool,
}
impl Evidence {
    fn inspect(&mut self, d: &Value, c: &Course, row: &Value, uid: &str) -> Result<Vec<Value>> {
        let aid = string(&row["id"]);
        check_detail(c, &aid, d)?;
        mine::check_owner(d, uid)?;
        require(
            !truth(&d["isTeacher"]),
            "NO_PERMISSION",
            "仅能读取本人的学生答题页面。",
        )?;
        self.no_permission |= d.get("hasAnswerPermission").is_some_and(|v| !truth(v));
        let mut has_active = false;
        for active in [&d["pptActive"], &d["active"]]
            .into_iter()
            .filter(|obj| !obj.is_null())
        {
            check_active(c, row, active, false)?;
            require(
                !truth(&active["isTeacher"]),
                "NO_PERMISSION",
                "仅能读取本人的学生答题页面。",
            )?;
            has_active = true;
            self.closed |= check_active(c, row, active, true).is_err()
                || timestamp(&active["startTime"]).is_some_and(|v| v > now() * 1000 + 999)
                || timestamp(&active["endtime"]).is_some_and(|v| v <= now() * 1000)
                || truth(&active["isDelete"]);
            self.no_permission |= active.get("hasAnswerPermission").is_some_and(|v| !truth(v));
            self.anonymous |= truth(&active["isanony"]) || truth(&active["isAnony"]);
        }
        if let Some(record) = d.get("pptUserAttend") {
            self.attendance.inspect(c, &aid, uid, record)?;
        }
        let mut questions = array(&d["questionlist"])?;
        if !d["questionList"].is_null() {
            let other = array(&d["questionList"])?;
            require(
                questions.is_empty() || other.is_empty() || other == questions,
                "AMBIGUOUS",
                "题目列表不一致。",
            )?;
            if questions.is_empty() {
                questions = other;
            }
        }
        require(
            has_active || questions.is_empty(),
            "NO_DETAIL",
            "未能核实题目所属活动。",
        )?;
        for key in ["questioncount", "questionCount"] {
            if !d[key].is_null() {
                let n = int(&d[key])
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(unknown)?;
                if n == 0 && questions.is_empty() {
                    continue;
                }
                require(
                    (1..=100).contains(&n) && self.count.is_none_or(|prev| prev == n),
                    "INCOMPLETE",
                    "无法确认题目总数。",
                )?;
                self.count = Some(n);
            }
        }
        require(
            questions.is_empty()
                || (questions.len() <= 100 && self.count.is_none_or(|n| n == questions.len())),
            "INCOMPLETE",
            "题量和页面不一致。",
        )?;
        Ok(questions)
    }
    fn can_lookup(&self) -> bool {
        !self.closed && !self.no_permission && self.attendance != mine::Attendance::Submitted
    }
}

impl Client<'_> {
    pub(super) fn load_sheet(
        &self,
        c: &Course,
        row: &Value,
        quiz: bool,
        write: bool,
    ) -> Result<Sheet> {
        let aid = string(&row["id"]);
        let kind = match (int(&row["type_id"]), quiz) {
            (Some(43), false) => "poll",
            (Some(14), false) => "survey",
            (Some(42), true) => "class_quiz",
            _ => {
                return Err(err(
                    "WRONG_ACTIVITY",
                    "请核对投票、问卷或随堂练习的活动类型。",
                ));
            }
        };
        let mut evidence = Evidence {
            closed: check_open(row).is_err(),
            ..Evidence::default()
        };
        let mut source = Vec::new();
        for endpoint in ["quizDetail", "quizDetail2"] {
            let mut params = vec![("activeId", aid.as_str())];
            if endpoint == "quizDetail2" {
                if !quiz || !source.is_empty() || !evidence.can_lookup() {
                    break;
                }
                params.extend([
                    ("moreClassAttendEnc", ""),
                    ("DB_STRATEGY", "PRIMARY_KEY"),
                    ("STRATEGY_PARA", "activeId"),
                ]);
            }
            let result = self
                .http
                .get(format!("{MOBILE}/v2/apis/quiz/{endpoint}"))
                .query(&params)
                .single()
                .send()?;
            require(result.status == 200, "NO_DETAIL", "未能核实当前活动详情。")?;
            let raw = result.json()?;
            source = evidence.inspect(response(&raw)?, c, row, &self.who.uid)?;
        }
        if quiz
            && source.is_empty()
            && evidence.can_lookup()
            && let Some(url) = row["_quiz_page"].as_str().filter(|s| !s.is_empty())
        {
            let d = page::load(&self.http, url, c, &aid, &self.who.uid)?;
            source = evidence.inspect(&d, c, row, &self.who.uid)?;
        }
        if write {
            require(!evidence.closed, "CLOSED", "该活动已关闭或尚未开放。")?;
        }
        require(
            !evidence.no_permission || evidence.attendance == mine::Attendance::Submitted,
            "NO_PERMISSION",
            "当前账号没有答题权限。",
        )?;
        if evidence.no_permission {
            source.clear();
        }
        let hidden = source.is_empty() && evidence.attendance == mine::Attendance::Submitted;
        require(
            hidden || (!source.is_empty() && (kind != "poll" || source.len() == 1)),
            "NO_QUESTIONS",
            "暂时无法取得完整题目。",
        )?;
        let mut ids = BTreeSet::new();
        let mut assets = vec![];
        let mut questions = vec![];
        let mut rows = vec![];
        let mut records = mine::Records::default();
        for q in &source {
            check_detail(c, &aid, q)?;
            for key in ["studentAnswer", "personAnswer"] {
                if q[key].is_object() {
                    check_detail(c, &aid, &q[key])?;
                    require(
                        q[key]["questionId"].is_null()
                            || string(&q[key]["questionId"]) == string(&q["id"]),
                        "ACTIVITY_CHANGED",
                        "答题记录和题目不匹配。",
                    )?;
                }
            }
            let (question, fields) =
                question::parse(q, kind, &mut assets, &mut records, &self.who.uid)?;
            require(
                ids.insert(string(&question["id"])),
                "AMBIGUOUS",
                "题号重复。",
            )?;
            questions.push(question);
            rows.push(fields);
        }
        let mut data = context(c, row);
        let participated = records.participated(questions.len(), evidence.attendance);
        data["participated"] = json!(participated);
        data["kind"] = json!(kind);
        data["anonymous"] = json!(evidence.anonymous);
        data["questions_hidden"] = json!(hidden);
        data["has_draft"] = json!(records.draft && participated != Some(true));
        let complete = questions.iter().any(|q| q["supported"] == true)
            && questions
                .iter()
                .all(|q| q["supported"] == true || q["required"] == false);
        data["writable"] = json!(
            !evidence.closed && !evidence.no_permission && participated == Some(false) && complete
        );
        if write {
            ensure_new(&data)?;
            require(
                complete,
                "UNKNOWN_WIDGET",
                "必答题或题图不完整，请到官方页面核对。",
            )?;
        }
        data["questions"] = Value::Array(questions);
        // Include routing and blank order in the revision without exposing internal fields.
        data["revision"] = json!(fingerprint(&(&data, &rows))?);
        Ok(Sheet {
            data,
            fields: rows,
            assets,
            conflicting: records.unknown,
        })
    }
}
