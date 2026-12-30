use super::*;

pub(super) fn initial(c: &Client<'_>, kind: &str, payload: &Value) -> Value {
    json!({"scope":c.scope,"mode":kind,"started_at":now(),"updated":now(),"status":"starting",
        "course":payload["course"],"course_name":payload["course_name"],"title":payload["title"],"_enrollment":payload["_enrollment"],
        "chapter_id":payload["chapter"],"activity_id":payload["activity"],"sequence":payload["sequence"],
        "verified":[],"demo":c.app.is_demo()})
}
impl Client<'_> {
    pub(super) fn validate_window(
        &self,
        kind: &str,
        payload: &Value,
    ) -> Result<(Course, Option<Url>)> {
        let c = self.course(&string(&payload["course"]))?;
        require(
            payload["course"] == c.key
                && payload["course_name"] == c.name
                && payload["_enrollment"] == digest(&c.cpi),
            "STALE",
            "已选课程或班级发生变化。",
        )?;
        let address = match kind {
            "study" => {
                let ch = string(&payload["chapter"]);
                let tasks = self.jobs(&c, &ch, true)?;
                let position = payload["position"]
                    .as_array()
                    .and_then(|p| match p.as_slice() {
                        [page, index] => Some((page.as_u64()?, index.as_u64()?)),
                        _ => None,
                    });
                let seq = selected(&tasks, &string(&payload["job"]), position)?;
                require(
                    json!(seq) == payload["sequence"],
                    "STALE",
                    "学习内容、页面或完成状态已改变。",
                )?;
                None
            }
            "window" => Some(self.checked_destination(&c, payload)?),
            _ => return Err(bad()),
        };
        require(
            int(&payload["deadline"]).is_some_and(|n| n > now()),
            "STALE",
            "学习窗口预览已过期。",
        )?;
        Ok((c, address))
    }
    pub(super) fn demo_window(&self, kind: &str, payload: &Value) -> Result {
        let (course, _) = self.validate_window(kind, payload)?;
        self.app.check_windows(false)?;
        let key = random_id()?;
        let mut d = initial(self, kind, payload);
        d["status"] = json!("waiting_user");
        d["current"] = if kind == "study" {
            d["sequence"][0].clone()
        } else {
            payload["title"].clone()
        };
        self.begin_write()?;
        // The isolated fixture has a reader that acknowledges a single book
        // when opened. The user still decides when to leave it.
        if self.app.is_demo()
            && kind == "study"
            && d["chapter_id"] == "102"
            && d["sequence"].as_array().is_some_and(|seq| seq.len() == 1)
            && d["current"]["job_id"] == "book"
            && d["current"]["initial"] == "pending"
        {
            self.app.paths.write("demo-reader-open", b"book")?;
            let rows = self.jobs(&course, "102", false)?;
            let row = locate(&rows, &d["current"])?;
            if same_task(row, &d["current"]) && row["state"] == "passed" {
                d["verified"] = json!(["book"]);
                d["status"] = json!("awaiting_reader");
            }
        }
        self.app.paths.put(&name(&key)?, &d)?;
        Ok(
            json!({"state":"opened","window_id":key,"status":d["status"],"demo":true,
            "message":"离线演示已建立本机窗口记录。未访问平台，不会播放或上报学习时长。"}),
        )
    }
    pub fn window_list(&self) -> Result {
        let mut rows = Vec::new();
        for key in self.app.windows()? {
            let d = match self.window(&key) {
                Ok(d) => d,
                Err(e) if e.code == "NO_WINDOW" => continue,
                Err(e) => return Err(e),
            };
            if !matches!(d["mode"].as_str(), Some("study" | "window")) {
                continue;
            }
            rows.push(json!({"window_id":key,"mode":d["mode"],"course":d["course"],"course_name":d["course_name"],
                "chapter_id":d["chapter_id"],"title":d["title"],"current":d["current"],"updated":d["updated"],
                "status":d["status"],"verified":d["verified"],"demo":d["demo"]}));
        }
        rows.sort_by_key(|r| std::cmp::Reverse(int(&r["updated"]).unwrap_or_default()));
        let total = rows.len();
        rows.truncate(30);
        Ok(json!({"items":rows,"total":total}))
    }
    // An explicit readback remains available after a window has been closed or
    // interrupted. Count only unchanged task points in this profile and chapter.
    pub fn study_check(&self, key: &str) -> Result {
        let d = self.window(key)?;
        require(
            d["mode"] == "study",
            "NOT_STUDY",
            "请提供本次学习窗口编号。",
        )?;
        let c = self.course(&string(&d["course"]))?;
        require(
            d["_enrollment"] == digest(&c.cpi),
            "STALE",
            "当前课程身份与学习窗口不一致。",
        )?;
        let chapter = string(&d["chapter_id"]);
        let rows = self.jobs(&c, &chapter, true)?;
        let mut verified = Vec::new();
        let mut tasks = Vec::new();
        for t in d["sequence"].as_array().ok_or_else(unknown)? {
            let current = match locate(&rows, t) {
                Ok(row) if same_task(row, t) => string(&row["state"]),
                Ok(_) => "changed".into(),
                Err(_) => "unknown".into(),
            };
            if current == "passed" && t["initial"] == "pending" && !string(&t["job_id"]).is_empty()
            {
                verified.push(string(&t["job_id"]));
            }
            let mut item = t.clone();
            item["state"] = json!(current);
            tasks.push(item);
        }
        let all = !tasks.is_empty() && verified.len() == tasks.len();
        Ok(
            json!({"window_id":key,"course":c.key,"chapter_id":chapter,"verified":verified,"items":tasks,
            "checked_at":now(),"all_verified":all,"demo":self.app.is_demo()}),
        )
    }
    pub fn study_next(&self, key: &str, job: &str) -> Result {
        let state = self.window(key)?;
        let task = &state["current"];
        let path = name(key)?;
        let signal = format!("{path}.next");
        require(
            state["mode"] == "study"
                && state["status"] == "awaiting_reader"
                && !job.is_empty()
                && task["job_id"] == job
                && task["initial"] == "pending"
                && matches!(task["kind"].as_str(), Some("book" | "document"))
                && state["verified"]
                    .as_array()
                    .is_some_and(|list| list.last().is_some_and(|item| item == job))
                && state["sequence"]
                    .as_array()
                    .is_some_and(|list| list.contains(task))
                && !self.app.paths.root().join(format!("{path}.stop")).exists()
                && !self.app.paths.root().join(&signal).exists(),
            "NOT_READING",
            "当前没有对应的已核实待阅读任务，或已经请求继续。",
        )?;
        self.verify_generation()?;
        if state["demo"] == true && self.app.is_demo() {
            let mut updated = state;
            updated["status"] = json!("finished");
            updated["current"] = Value::Null;
            updated["updated"] = json!(now());
            self.app.paths.put(&path, &updated)?;
            return Ok(json!({"window_id":key,"job_id":job,"status":"finished","demo":true}));
        }
        self.app
            .paths
            .put(&signal, &fingerprint(&(&self.scope, &path, task))?)?;
        Ok(
            json!({"window_id":key,"job_id":job,"status":"continue_requested",
            "message":"已请求继续本次清单，没有提交新的学习进度。"}),
        )
    }
    pub(crate) fn window(&self, key: &str) -> Result {
        let mut d = self
            .app
            .paths
            .get::<Value>(&name(key)?)?
            .filter(|d| d["scope"] == self.scope)
            .ok_or_else(|| err("NO_WINDOW", "没有属于本次登录的指定窗口。"))?;
        if live(&d) {
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let interrupted =
                !self.app.is_demo() && crate::native::managed_window(self, key)?.is_none();
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            let interrupted = now().saturating_sub(int(&d["updated"]).unwrap_or_default()) > 150;
            if interrupted {
                d["status"] = json!(if d["mode"] == "profile" {
                    "stopped"
                } else {
                    "interrupted"
                });
            }
        }
        Ok(d)
    }
    pub fn window_status(&self, key: &str, stop: bool) -> Result {
        let mut d = self.window(key)?;
        d["window_id"] = json!(key);
        let file = name(key)?;
        if d["status"] == "awaiting_reader"
            && self.app.paths.root().join(format!("{file}.next")).exists()
        {
            d["status"] = json!("continue_requested");
        }
        if stop
            && self.app.is_demo()
            && d["demo"] == true
            && live(&d)
            && matches!(d["mode"].as_str(), Some("study" | "window" | "profile"))
        {
            d["status"] = json!("stopped");
            d["updated"] = json!(now());
            self.app.paths.put(&file, &d)?;
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if !self.app.is_demo()
            && let Some(pane) = crate::native::managed_window(self, key)?
        {
            d["can_close"] = json!(true);
            if stop {
                if d["mode"] == "profile" {
                    pane.close()?;
                    d["status"] = json!("stopped");
                    d["updated"] = json!(now());
                    self.app.paths.put(&file, &d)?;
                    return Ok(json!({"window_id":key,"status":"stopped"}));
                } else if live(&d) {
                    self.app.paths.write(&format!("{file}.stop"), b"stop")?;
                } else {
                    pane.close()?;
                }
                return Ok(json!({"window_id":key,"status":"stop_requested"}));
            }
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if stop && live(&d) {
            require(
                d["mode"] != "exam",
                "EXAM_ACTIVE",
                "请在官方考试窗口中检查保存和交卷状态后自行关闭，关闭窗口不代表交卷。",
            )?;
            self.app.paths.write(&format!("{file}.stop"), b"stop")?;
            return Ok(json!({"window_id":key,"status":"stop_requested"}));
        }
        let obj = d.as_object_mut().ok_or_else(unknown)?;
        obj.remove("scope");
        obj.remove("body");
        Ok(d)
    }
}
