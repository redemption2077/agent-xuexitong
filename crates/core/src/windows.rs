//! A visible official player. No progress reports are generated here; only the platform confirms a task.
use crate::{
    Core,
    auth::Client,
    browser::{Browser, chromium},
    chapters::{cards_url, find_task},
    classroom::group::desktop as group,
    common::*,
    courses::Course,
    journal::Preview,
    net::MOOC,
};
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use url::Url;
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
        Some("starting" | "opening" | "waiting_user" | "playing" | "checking" | "reading")
    )
}
fn preview(t: &Value) -> Value {
    json!({"job_id":t["job_id"],"kind":t["kind"],"name":t["name"],"duration":t["duration"],"requires_person":t["requires_person"]})
}
fn selected(rows: &[Value], job: &str) -> Result<Vec<Value>> {
    let pending = if job.is_empty() {
        rows.iter().filter(|r| r["state"] == "pending").collect()
    } else {
        vec![find_task(rows, job)?]
    };
    let mut seq = Vec::new();
    for t in pending {
        let key = string(&t["job_id"]);
        find_task(rows, &key)?;
        require(
            t["state"] == "pending",
            "NOT_PENDING",
            "任务不是明确待做状态。",
        )?;
        if !matches!(
            t["kind"].as_str(),
            Some("video" | "audio" | "document" | "book")
        ) {
            break;
        }
        seq.push(preview(t));
    }
    require(
        !seq.is_empty(),
        "INTERACTION_REQUIRED",
        "没有待播放资源或下一项需要本人互动。",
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
                }
            }
        }
        Ok(())
    }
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
            let payload = if data["mode"] == "group" {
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
            if data["mode"] == "group" {
                return group::serve(&client, key, payload, &mut data, &mut b);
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
            let course = client.course(&string(&payload["course"]))?;
            let start = Instant::now();
            let mut step = |status: &str,
                            current: &Value,
                            progress: &Value,
                            verified: &[String]|
             -> Result<()> {
                client.verify_generation()?;
                require(
                    !self.paths.root().join(format!("{path}.stop")).exists()
                        && start.elapsed() < Duration::from_secs(4 * 3600),
                    "STOPPED",
                    "窗口收到停止请求或达到时限。",
                )?;
                data["status"] = json!(status);
                data["current"] = current.clone();
                data["progress"] = progress.clone();
                data["verified"] = json!(verified);
                data["updated"] = json!(now());
                self.paths.put(&path, &data)
            };
            if let Some(seq) = payload["sequence"].as_array() {
                let ch = string(&payload["chapter"]);
                let mut verified = Vec::<String>::new();
                for t in seq {
                    step("opening", t, &Value::Null, &verified)?;
                    let job = string(&t["job_id"]);
                    let rows = client.jobs(&course, &ch, true)?;
                    let row = find_task(&rows, &job)?;
                    require(
                        preview(row) == *t && row["state"] == "pending",
                        "STALE",
                        "任务内容或状态已变化。",
                    )?;
                    b.goto(cards_url(&course, &ch)?.as_str())?;
                    let media = matches!(t["kind"].as_str(), Some("video" | "audio"));
                    let mut next = Instant::now() + Duration::from_secs(12);
                    let mut found = false;
                    loop {
                        let progress =
                            b.eval(PLAYER, json!({"job":job,"media":media,"start":!found}))?;
                        if progress["found"] == true {
                            found = true;
                        }
                        let status =
                            if !found || progress["manual"] == true || progress["paused"] == true {
                                "waiting_user"
                            } else if !media {
                                "reading"
                            } else if progress["ended"] == true {
                                "checking"
                            } else {
                                "playing"
                            };
                        step(status, t, &progress, &verified)?;
                        if Instant::now() >= next {
                            let rows = client.jobs(&course, &ch, false)?;
                            let updated = find_task(&rows, &job)?;
                            require(
                                preview(updated) == *t,
                                "STALE",
                                "任务点变化，请在平台核实。",
                            )?;
                            if updated["state"] == "passed"
                                && (!media
                                    || progress["ended"] == true
                                    || progress["manual"] == true)
                            {
                                verified.push(job);
                                step("checking", t, &progress, &verified)?;
                                break;
                            }
                            require(
                                updated["state"] != "unknown" && progress["ended"] != true,
                                "NEEDS_REVIEW",
                                "平台尚未确认任务完成。",
                            )?;
                            next = Instant::now() + Duration::from_secs(30);
                        }
                        thread::sleep(Duration::from_millis(1500));
                    }
                }
                step("finished", &Value::Null, &Value::Null, &verified)?;
                return Ok(());
            }
            let url = Url::parse_with_params(
                &format!("{MOOC}/visit/stucoursemiddle"),
                [
                    ("courseid", course.id.as_str()),
                    ("clazzid", &course.class),
                    ("cpi", &course.cpi),
                    ("ismooc2", "1"),
                    ("v", "2"),
                ],
            )
            .map_err(|_| bad())?;
            b.goto(url.as_str())?;
            loop {
                b.eval("()=>document.readyState", Value::Null)?;
                step("waiting_user", &payload["title"], &Value::Null, &[])?;
                thread::sleep(Duration::from_millis(1500));
            }
        };
        let mut task = task;
        if let Err(e) = task() {
            data["status"] = json!(match e.code {
                "STOPPED" | "BROWSER_ERROR" => "stopped",
                "NEEDS_REVIEW" => "needs_review",
                _ => "failed",
            });
            data["reason"] = json!(e.message);
        }
        data["updated"] = json!(now());
        self.paths.put(&path, &data)?;
        self.paths.remove(&format!("{path}.stop"))
    }
}

const PLAYER: &str = r#"({job,media,start})=>{
 if(location.origin!=='https://mooc1.chaoxing.com')return {manual:true};
 const list=[...document.querySelectorAll('iframe')].filter(el=>{
    let x={};try{x=JSON.parse(el.getAttribute('data')||'{}')}catch{}
    return String(x.jobid||x._jobid||el.getAttribute('jobid')||'')===job;
 });
 if(list.length!==1)return {found:false,manual:true};
 const frame=list[0];if(start)frame.scrollIntoView({block:'center'});
 if(!media)return {found:true};
 const doc=frame.contentDocument;
 if(!doc)return {manual:true};
 const player=doc.querySelector('video,audio');
 if(!player)return {found:false,manual:true};
 if(start&&player.paused)player.play().catch(()=>{});
 const quiz=doc.querySelector('.ans-videoquiz');
 return {found:true,paused:player.paused,ended:player.ended,manual:!!quiz?.getClientRects().length,
   seconds:Math.floor(player.currentTime),duration:Number.isFinite(player.duration)?Math.ceil(player.duration):null};
}"#;

impl Client<'_> {
    pub fn prepare_study(&self, course: &str, ch: &str, job: &str) -> Result {
        chromium()?;
        require(
            !self.app.is_demo(),
            "DEMO_ONLY",
            "演示模式不启动真实浏览器。",
        )?;
        let c = self.course(course)?;
        let seq = selected(&self.jobs(&c, ch, true)?, job)?;
        let label = format!(
            "打开学习窗口 · {} [{}] · 章节 {ch} · {} 项",
            c.name,
            c.key,
            seq.len()
        );
        Preview {
            client: self,
            kind: "study",
            target: json!(["study", c.key, ch]),
            label,
            ttl: 600,
            payload: json!({"course":c.key,"chapter":ch,"job":job,"sequence":seq}),
            display: json!(seq),
        }
        .save()
    }
    pub fn prepare_window(&self, course: &str, aid: &str) -> Result {
        chromium()?;
        require(
            !self.app.is_demo(),
            "DEMO_ONLY",
            "演示模式不启动真实浏览器。",
        )?;
        let c = self.course(course)?;
        let title = self.course_title(&c, aid)?;
        let label = format!("打开官方页面 · {} [{}] · {title}", c.name, c.key);
        let data = json!({"course":c.key,"activity":aid,"title":title});
        Preview {
            client: self,
            kind: "window",
            target: json!(["window", c.key]),
            label,
            ttl: 600,
            payload: data.clone(),
            display: data,
        }
        .save()
    }
    fn course_title(&self, c: &Course, aid: &str) -> Result<String> {
        if aid.is_empty() {
            return Ok("课程首页".to_owned());
        }
        Ok(string(&self.activity(c, aid, false)?["title"]))
    }
    pub(crate) fn window(&self, key: &str) -> Result {
        let mut d = self
            .app
            .paths
            .get::<Value>(&name(key)?)?
            .filter(|d| d["scope"] == self.scope)
            .ok_or_else(|| err("NO_WINDOW", "没有属于本次登录的指定窗口。"))?;
        if live(&d) && now().saturating_sub(int(&d["updated"]).unwrap_or_default()) > 150 {
            d["status"] = json!("interrupted");
        }
        Ok(d)
    }
    pub fn window_status(&self, key: &str, stop: bool) -> Result {
        let mut d = self.window(key)?;
        if stop && live(&d) {
            require(
                d["mode"] != "exam",
                "EXAM_ACTIVE",
                "请在官方考试窗口中检查保存和交卷状态后自行关闭，关闭窗口不代表交卷。",
            )?;
            self.app
                .paths
                .write(&format!("{}.stop", name(key)?), b"stop")?;
            return Ok(json!({"status":"stop_requested"}));
        }
        let obj = d.as_object_mut().ok_or_else(unknown)?;
        obj.remove("scope");
        obj.remove("body");
        Ok(d)
    }
    pub fn open_window(&self, kind: &str, payload: &Value) -> Result {
        chromium()?;
        if kind == "exam" {
            crate::exam::desktop::preflight(self)?;
        } else if kind != "group" {
            let c = self.course(&string(&payload["course"]))?;
            if kind == "study" {
                let seq = selected(
                    &self.jobs(&c, &string(&payload["chapter"]), true)?,
                    &string(&payload["job"]),
                )?;
                require(
                    json!(seq) == payload["sequence"],
                    "STALE",
                    "学习内容已改变。",
                )?;
            } else {
                require(
                    self.course_title(&c, &string(&payload["activity"]))? == payload["title"],
                    "STALE",
                    "活动信息已改变。",
                )?;
            }
        }
        self.app.check_windows(false)?;
        let key = random_id()?;
        let file = name(&key)?;
        self.begin_write()?;
        let body = if kind == "group" {
            json!(fingerprint(payload)?)
        } else {
            payload.clone()
        };
        self.app.paths.put(&file,&json!({"scope":self.scope,"mode":kind,"status":"starting","updated":now(),"body":body,"verified":[]}))?;
        let mut proc = Command::new(std::env::current_exe()?);
        use std::os::unix::process::CommandExt;
        proc.process_group(0)
            .args(["window-worker", &key, "--account-id", self.app.account_id()])
            .env("AXXT_HOME", self.app.host_paths().root())
            .stdin(if kind == "group" {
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
        if kind == "group" {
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
        assert_eq!(selected(&rows, "").unwrap().len(), 1);
        assert!(selected(&rows, "2").is_err());
        assert!(name("../../session").is_err());
    }
}
