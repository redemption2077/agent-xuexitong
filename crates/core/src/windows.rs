//! Visible official course and chapter windows. No progress reports are
//! generated here; only the platform can confirm a task.
use crate::{
    Core,
    auth::Client,
    chapters::{cards_page, find_task},
    common::*,
    courses::Course,
    journal::Preview,
    net::MOOC,
};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use crate::{
    browser::{Browser, chromium},
    classroom::group::desktop as group,
};
use serde_json::{Value, json};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::{
    io::Write,
    process::{Command, Stdio},
    thread,
};
use url::Url;
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) mod mobile;
mod player;
mod records;

fn course_url(c: &Course) -> Result<Url> {
    Url::parse_with_params(
        &format!("{MOOC}/visit/stucoursemiddle"),
        [
            ("courseid", id(&c.id)?),
            ("clazzid", id(&c.class)?),
            ("cpi", id(&c.cpi)?),
            ("ismooc2", "1"),
            ("v", "2"),
        ],
    )
    .map_err(|_| bad())
}
pub(crate) fn name(id: &str) -> Result<String> {
    require(
        id.len() == 32
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)),
        "BAD_JOB",
        "无效窗口编号。",
    )?;
    Ok(format!("window-{id}.json"))
}
fn live(d: &Value) -> bool {
    matches!(
        d["status"].as_str(),
        Some(
            "starting"
                | "opening"
                | "waiting_user"
                | "awaiting_reader"
                | "continue_requested"
                | "playing"
                | "checking"
                | "reading"
        )
    )
}
fn preview(t: &Value) -> Value {
    json!({"job_id":t["job_id"],"kind":t["kind"],"name":t["name"],"duration":t["duration"],
        "requires_person":t["requires_person"],"page":t["page"],"card_index":t["card_index"],
        "initial":t["state"],"manual_preview":t["manual_preview"]==true,"_resource":t["_resource"]})
}
fn same_task(row: &Value, expected: &Value) -> bool {
    let mut actual = preview(row);
    actual["initial"] = expected["initial"].clone();
    actual == *expected
}
fn by_position(rows: &[Value], page: u64, index: u64) -> Result<&Value> {
    let mut found = rows
        .iter()
        .filter(|r| r["page"] == page && r["card_index"] == index);
    let row = found
        .next()
        .ok_or_else(|| err("JOB_MISSING", "没有找到选定页面上的资源。"))?;
    require(found.next().is_none(), "JOB_MISSING", "无法唯一定位资源。")?;
    Ok(row)
}
fn locate<'a>(rows: &'a [Value], t: &Value) -> Result<&'a Value> {
    let job = string(&t["job_id"]);
    if !job.is_empty() {
        return find_task(rows, &job);
    }
    by_position(
        rows,
        t["page"].as_u64().ok_or_else(bad)?,
        t["card_index"].as_u64().ok_or_else(bad)?,
    )
}
fn selected(rows: &[Value], job: &str, position: Option<(u64, u64)>) -> Result<Vec<Value>> {
    let single = if let Some((page, index)) = position {
        let row = by_position(rows, page, index)?;
        require(
            job.is_empty() || row["job_id"] == job,
            "STALE",
            "所选资源的位置已改变。",
        )?;
        Some(row)
    } else if !job.is_empty() {
        Some(find_task(rows, job)?)
    } else {
        None
    };
    let mut seq = vec![];
    for row in single.map(std::slice::from_ref).unwrap_or(rows) {
        if single.is_some() {
            require(
                matches!(
                    row["state"].as_str(),
                    Some("passed" | "optional" | "pending")
                ) || (position.is_some()
                    && row["state"] == "unknown"
                    && row["manual_preview"] == true),
                "NOT_PENDING",
                "本任务完成情况不明确，请在官方课程页核实。",
            )?;
        } else {
            if matches!(row["state"].as_str(), Some("passed" | "optional")) {
                continue;
            }
            if row["state"] != "pending" {
                break;
            }
        }
        if !matches!(
            row["kind"].as_str(),
            Some("video" | "audio" | "document" | "book")
        ) {
            break;
        }
        if !string(&row["job_id"]).is_empty() {
            find_task(rows, &string(&row["job_id"]))?;
        }
        seq.push(preview(row));
    }
    require(
        !seq.is_empty(),
        "INTERACTION_REQUIRED",
        "没有符合条件的学习资源，或下一项需要本人互动。",
    )?;
    Ok(seq)
}
impl Core {
    pub(crate) fn windows(&self) -> Result<Vec<String>> {
        let mut names = vec![];
        for entry in std::fs::read_dir(self.paths.root())? {
            let n = entry?.file_name().to_string_lossy().to_string();
            if let Some(id) = n
                .strip_prefix("window-")
                .and_then(|s| s.strip_suffix(".json"))
                && name(id).is_ok()
            {
                names.push(id.to_owned());
            }
        }
        Ok(names)
    }
    pub(crate) fn check_windows(&self, clear: bool) -> Result<()> {
        for key in self.windows()? {
            let n = name(&key)?;
            if let Some(s) = self.paths.get::<Value>(&n)? {
                let active =
                    live(&s) && now().saturating_sub(int(&s["updated"]).unwrap_or_default()) <= 150;
                if active {
                    return Err(
                        err("BUSY", "请先关闭本人当前窗口。").with(json!({"window_id":key}))
                    );
                }
                if clear || now().saturating_sub(int(&s["updated"]).unwrap_or_default()) > 604800 {
                    self.paths.remove(&n)?;
                    self.paths.remove(&format!("{n}.stop"))?;
                    self.paths.remove(&format!("{n}.next"))?;
                }
            }
        }
        Ok(())
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn window_worker(&self, key: &str) -> Result<()> {
        let path = name(key)?;
        let _guard = self.paths.lock("worker.lock")?;
        let c = Client::connect(self, false)?;
        let mut data = c.window(key)?;
        require(
            data["status"] == "starting",
            "NO_WINDOW",
            "不是待开启的新窗口。",
        )?;
        let payload = data["body"].take();
        data["status"] = json!("opening");
        self.paths.put(&path, &data)?;
        let task = || -> Result<()> {
            let from_pipe;
            let payload = if matches!(data["mode"].as_str(), Some("group" | "liveclass")) {
                from_pipe = group::receive(std::io::stdin().lock(), &payload)?;
                &from_pipe
            } else {
                &payload
            };
            let client = Client::connect(self, true)?;
            require(
                client.scope == c.scope,
                "ACCOUNT_CHANGED",
                "窗口登录状态已改变。",
            )?;
            let mut b = Browser::authorized(&client, true)?;
            if data["mode"] == "profile" {
                // Browser::authorized already checked the UID on accountManage.
                // Do not read any further profile fields or run any form scripts.
                let stop = self.paths.root().join(format!("{path}.stop"));
                while !stop.exists()
                    && !b.exited()
                    && int(&payload["deadline"]).is_some_and(|v| v > now())
                {
                    client.verify_generation()?;
                    data["status"] = json!("waiting_user");
                    data["updated"] = json!(now());
                    self.paths.put(&path, &data)?;
                    client.pause(2000);
                }
                data["status"] = json!("stopped");
                return Ok(());
            }
            if data["mode"] == "group" {
                return group::serve(&client, key, payload, &mut data, &mut b);
            }
            if data["mode"] == "liveclass" {
                return crate::liveclass::desktop::serve(&client, key, payload, &mut data, &mut b);
            }
            if data["mode"] == "exam" {
                return crate::exam::desktop::serve(
                    &client,
                    key,
                    &payload["entry"],
                    &mut data,
                    &mut b,
                );
            }
            player::run(&client, &path, payload, &mut data, |action| match action {
                player::Request::Visit(url) => {
                    b.goto(url.as_str())?;
                    Ok(Value::Null)
                }
                player::Request::Inspect(input) => b.eval(player::DRIVER, input),
                player::Request::Alive => b.eval("()=>document.readyState", Value::Null),
            })
        };
        let mut task = task;
        if let Err(e) = task() {
            player::failed(&mut data, &e);
        }
        data["updated"] = json!(now());
        self.paths.put(&path, &data)?;
        self.paths.remove(&format!("{path}.next"))?;
        self.paths.remove(&format!("{path}.stop"))
    }
}

impl Client<'_> {
    fn window_preflight(&self) -> Result<()> {
        if self.app.is_demo() {
            return self.app.check_windows(false);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            chromium()?;
            self.app.check_windows(false)?;
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        crate::native::preflight()?;
        Ok(())
    }
    pub fn prepare_study(&self, q: crate::catalog::PrepareStudy) -> Result {
        self.window_preflight()?;
        let course = self.course(&q.course)?;
        let ch = &q.chapter_id;
        let position = match (q.page, q.card_index) {
            (Some(p), Some(i)) => Some((p, i)),
            (None, None) => None,
            _ => return Err(err("INVALID_INPUT", "分页编号和页内序号须同时提供。")),
        };
        let seq = selected(&self.jobs(&course, ch, true)?, &q.job_id, position)?;
        let label = format!(
            "打开学习窗口 · {} [{}] · 章节 {ch} · {} 项",
            course.name,
            course.key,
            seq.len()
        );
        let ttl = 600;
        Preview{
            client:self,kind:"study",target:json!(["study",course.key,ch]),label,ttl,
            payload:json!({"course":course.key,"course_name":course.name,"_enrollment":digest(&course.cpi),"chapter":ch,"job":q.job_id,
                "position":position,"sequence":seq,"deadline":now()+ttl}),
            display:json!({"course":course.name,"chapter_id":ch,"sequence":public(json!(seq)),"message":if self.app.is_demo(){
                "离线演示仅模拟窗口和任务状态，不访问学习平台。"
            }else if seq.first().is_some_and(|r|r["manual_preview"]==true){
                "本项完成状态未知。仅打开选定的官方资源，不自动播放或推进，平台可能记录访问。"
            }else{"确认后会打开可见的官方学习页。手机可能需要点播放。文档或图书请在读完后再继续，弹题和身份核验须本人处理。"}}),
        }.save()
    }
    pub fn prepare_window(&self, course: &str, aid: &str) -> Result {
        self.window_preflight()?;
        let c = self.course(course)?;
        let (title, address, practice) = self.course_destination(&c, aid)?;
        let verb = if practice {
            "打开官方 AI 实践页"
        } else {
            "打开官方课程页"
        };
        let label = format!("{verb} · {} [{}] · {title}", c.name, c.key);
        let ttl = 600;
        let data = json!({"course":c.key,"course_name":c.name,"_enrollment":digest(&c.cpi),"activity":aid,"title":title,
            "practice":practice,"_destination":digest(address.as_str()),"deadline":now()+ttl});
        Preview{client:self,kind:"window",target:json!(["window",c.key]),label,ttl,payload:data,
            display:json!({"course":c.name,"activity_id":aid,"title":title,"practice":practice,"message":if self.app.is_demo(){
                "离线演示不启动官方网页。"
            }else if practice{"确认后将进入官方 AI 实践页，平台可能记录打开时间，请本人作答。"}
            else if aid.is_empty(){"打开官方课程首页，后续操作由本人完成。"}else{
                "从官方课程首页进入以上活动。请本人核对活动名称，窗口不会自动提交。"
            }})
        }.save()
    }
    fn course_destination(&self, c: &Course, aid: &str) -> Result<(String, Url, bool)> {
        if aid.is_empty() {
            return Ok(("课程首页".into(), course_url(c)?, false));
        }
        let row = self.activity(c, aid, false)?;
        let title = string(&row["title"]);
        if let Some(url) = crate::work::ai_practice_url(c, &row)? {
            crate::classroom::check_open(&row)?;
            return Ok((title, url, true));
        }
        Ok((title, course_url(c)?, false))
    }
    fn checked_destination(&self, c: &Course, payload: &Value) -> Result<Url> {
        let (title, address, practice) =
            self.course_destination(c, &string(&payload["activity"]))?;
        require(
            payload["title"] == title
                && payload["practice"] == practice
                && payload["_destination"] == digest(address.as_str()),
            "STALE",
            "官方页面或活动已变化，请重新核对。",
        )?;
        Ok(address)
    }
    pub fn open_window(&self, kind: &str, payload: &Value) -> Result {
        if kind == "profile" {
            let deadline = int(&payload["deadline"]).ok_or_else(bad)?;
            require(deadline > now(), "STALE", "账号窗口预览已过期。")?;
            if self.app.is_demo() {
                self.app.check_windows(false)?;
                let key = random_id()?;
                self.begin_write()?;
                self.app.paths.put(
                    &name(&key)?,
                    &json!({"scope":self.scope,"mode":"profile","demo":true,"status":"waiting_user",
                    "updated":now(),"verified":[]}),
                )?;
                return Ok(
                    json!({"state":"opened","window_id":key,"status":"waiting_user","demo":true,"message":"仅模拟打开账号窗口，未访问个人资料。"}),
                );
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            return mobile::profile(self, deadline);
        }
        if self.app.is_demo() && matches!(kind, "window" | "study") {
            return self.demo_window(kind, payload);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        return self.desktop_window(kind, payload);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        return mobile::open(self, kind, payload);
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn desktop_window(&self, kind: &str, payload: &Value) -> Result {
        chromium()?;
        if kind == "exam" {
            crate::exam::desktop::preflight(self)?;
        } else if !matches!(kind, "group" | "liveclass" | "profile") {
            self.validate_window(kind, payload)?;
        }
        self.app.check_windows(false)?;
        let key = random_id()?;
        let file = name(&key)?;
        self.begin_write()?;
        let private_input = matches!(kind, "group" | "liveclass");
        let body = if private_input {
            json!(fingerprint(payload)?)
        } else {
            payload.clone()
        };
        let mut record = if matches!(kind, "study" | "window") {
            records::initial(self, kind, payload)
        } else {
            json!({"scope":self.scope,"mode":kind,"status":"starting","updated":now(),"verified":[]})
        };
        record["body"] = body;
        self.app.paths.put(&file, &record)?;
        let mut proc = Command::new(std::env::current_exe()?);
        use std::os::unix::process::CommandExt;
        proc.process_group(0)
            .args(["window-worker", &key, "--account-id", self.app.account_id()])
            .env("AXXT_HOME", self.app.host_paths().root())
            .stdin(if private_input {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut worker = match proc.spawn() {
            Ok(p) => p,
            Err(e) => {
                self.app.paths.remove(&file)?;
                return Err(e.into());
            }
        };
        if private_input {
            let sent = worker
                .stdin
                .take()
                .is_some_and(|mut pipe| pipe.write_all(payload.to_string().as_bytes()).is_ok());
            if !sent {
                let _ = worker.wait();
                self.app.paths.remove(&file)?;
                return Err(err("GROUP_IO", "未能把任务发送到独立窗口，请核实。"));
            }
        }
        let mut status = String::from("starting");
        for _ in 0..if kind == "group" { 600 } else { 75 } {
            self.pause(200);
            let mut d = self.window(&key)?;
            status = string(&d["status"]);
            if !matches!(status.as_str(), "starting" | "opening") {
                break;
            }
            if worker.try_wait()?.is_some() {
                if kind == "group" {
                    // The child can finish between the earlier read and try_wait.
                    // Never overwrite a fresh, independently checked receipt.
                    d = self.window(&key)?;
                    if d["group_result"].is_object() {
                        break;
                    }
                }
                status = "failed".into();
                d["status"] = json!(status);
                self.app.paths.put(&file, &d)?;
                break;
            }
        }
        thread::spawn(move || {
            let _ = worker.wait();
        });
        if kind == "group" {
            return Ok(group::outcome(&self.window(&key)?, &key, &payload["op"]));
        }
        if kind == "exam" {
            let failed = matches!(status.as_str(), "failed" | "stopped" | "interrupted");
            return Ok(
                json!({"state":if failed{"uncertain"}else if status=="waiting_user"{"opened"}else{"accepted"},
                "window_id":key,"status":status,"message":if failed{"考试窗口未正常启动，请核实平台状态，勿重复进入。"}else{"已请求进入考试，请查看官方窗口。用 exam_paper 读取当前页面，平台可能已经计时。"}}),
            );
        }
        let state = match status.as_str() {
            "failed" | "stopped" => "rejected",
            "playing" | "reading" | "waiting_user" => "opened",
            _ => "accepted",
        };
        if kind == "profile" {
            return Ok(json!({"state":state,"window_id":key,"status":status,
                "message":if state=="rejected"{"未能打开账号窗口，请核实登录状态。"}else{"请本人在独立官方页面操作，办完后关闭窗口。"}}));
        }
        Ok(
            json!({"state":state,"window_id":key,"status":status,"message":"窗口状态不代表学习完成，请使用 window_status 查询平台记录。"}),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_to_next_quiz() {
        let rows = vec![
            json!({"job_id":"1","kind":"video","state":"pending"}),
            json!({"job_id":"2","kind":"quiz","state":"pending"}),
            json!({"job_id":"3","kind":"book","state":"pending"}),
        ];
        assert_eq!(selected(&rows, "", None).unwrap().len(), 1);
        assert!(selected(&rows, "2", None).is_err());
        assert!(name("../../session").is_err());
    }
}

#[cfg(test)]
mod integration;

// REAL_REDACTED. A document or video can expose a stable resource and
// legacy _jobid without any statement about the learner's participation.
#[test]
fn preview_of_an_ungraded_asset_is_positional_and_never_automatic() {
    let row = json!({"job_id":"legacy","kind":"video","name":"示例","state":"unknown","page":1,"card_index":2,"_resource":"one","manual_preview":true});
    let rows = [row.clone()];
    assert!(selected(&rows, "", None).is_err());
    assert!(selected(&rows, "legacy", None).is_err());
    assert!(selected(&rows, "changed", Some((1, 2))).is_err());
    let seq = selected(&rows, "", Some((1, 2))).unwrap();
    assert_eq!(seq.len(), 1);
    assert_eq!(seq[0]["initial"], "unknown");
    let url = Url::parse("https://mooc1.chaoxing.com/").unwrap();
    assert_eq!(player::input(&url, &seq[0], true)["manualPlay"], true);
    for field in ["_resource", "job_id", "name"] {
        let mut changed = row.clone();
        changed[field] = json!("unexpected");
        assert!(!same_task(&changed, &seq[0]));
    }
    let mut blocked = row;
    blocked["manual_preview"] = json!(false);
    assert!(selected(&[blocked], "", Some((1, 2))).is_err());
}
