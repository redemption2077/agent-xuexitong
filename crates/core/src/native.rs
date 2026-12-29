//! One temporary official WebView per mobile process. Exam and group windows
//! share the private ABI, never a live document or a concurrent cookie session.
//! Only the two bundled adapters can construct work for that ABI.
use crate::{
    auth::Client,
    classroom::group::native as group,
    common::*,
    exam::{self, native as paper},
};
use serde_json::{Value, json};
use std::{
    sync::{
        Mutex,
        mpsc::{SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

struct Job {
    id: String,
    deadline: Instant,
    request: Option<String>,
    result: SyncSender<Value>,
}

enum Page {
    Exam(paper::Tab),
    Group(group::Target),
}
struct Active {
    scope: String,
    window: String,
    page: Page,
    job: Option<Job>,
}
static OPEN: Mutex<Option<Active>> = Mutex::new(None);

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

fn gone() -> Problem {
    err("NO_WINDOW", "请先在本机打开对应的官方窗口。")
}
pub(crate) fn busy() -> Problem {
    err(
        "BUSY",
        "官方窗口正在使用，请先核对并关闭当前考试或分组任务。",
    )
}
pub(crate) fn preflight() -> Result<()> {
    if OPEN.lock().map_err(|_| busy())?.is_some() {
        return Err(busy());
    }
    Ok(())
}

pub fn next_command() -> Option<String> {
    let mut active = OPEN.lock().ok()?;
    let job = active.as_mut()?.job.as_mut()?;
    if job.deadline <= Instant::now() {
        return None;
    }
    job.request.take()
}
pub fn deliver(input: &str) {
    if input.len() > 2 * 1024 * 1024 {
        return;
    }
    let Ok(mut v) = serde_json::from_str::<Value>(input) else {
        return;
    };
    let Ok(mut active) = OPEN.lock() else { return };
    let Some(view) = active.as_mut().filter(|p| p.window == v["window"]) else {
        return;
    };
    if v["event"] == "closed" {
        // Dropping a pending sender wakes its single waiter, even during a launch.
        *active = None;
        return;
    }
    if view
        .job
        .as_ref()
        .is_some_and(|j| j.id == v["id"] && j.request.is_none() && j.deadline > Instant::now())
        && let Some(job) = view.job.take()
    {
        let _ = job.result.try_send(v["result"].take());
    }
}

pub(crate) fn exam_tab(c: &Client<'_>, id: &str) -> Result<paper::Tab> {
    let guard = OPEN.lock().map_err(|_| busy())?;
    let active = guard
        .as_ref()
        .filter(|s| s.scope == c.scope && (id.is_empty() || id == s.window))
        .ok_or_else(gone)?;
    match &active.page {
        Page::Exam(tab) => Ok(tab.clone()),
        Page::Group(_) => Err(gone()),
    }
}

#[derive(Clone)]
pub(crate) struct Window {
    pub(crate) id: String,
}

impl Window {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self { id: random_id()? })
    }
    pub(crate) fn launch_exam(&self, c: &Client<'_>, tab: paper::Tab, row: &Value) -> Result {
        let command = json!({"purpose":"exam", "url":exam::LIST, "script":paper::entry(row)});
        self.launch(c, Page::Exam(tab), command)
    }
    pub(crate) fn launch_group(&self, c: &Client<'_>, target: group::Target) -> Result {
        let command = json!({"purpose":"group", "url":target.url(),"deadline":target.deadline});
        self.launch(c, Page::Group(target), command)
    }
    fn launch(&self, c: &Client<'_>, page: Page, mut command: Value) -> Result {
        let cookies: Vec<_> = c
            .http
            .cookies()
            .into_iter()
            .filter(|cookie| match cookie.domain.trim_start_matches('.') {
                "chaoxing.com" | "passport2.chaoxing.com" => true,
                "mooc1.chaoxing.com" | "mooc1-api.chaoxing.com" => matches!(page, Page::Exam(_)),
                "mobilelearn.chaoxing.com" => matches!(page, Page::Group(_)),
                _ => false,
            })
            .collect();
        command["kind"] = json!("launch");
        command["account"] = json!("https://passport2.chaoxing.com/mooc/accountManage");
        command["uid"] = json!(c.who.uid);
        command["cookies"] = json!(cookies);
        self.ask(command, Some((c, page)))
    }
    pub(crate) fn evaluate(&self, input: Value) -> Result {
        let command = {
            let mut active = OPEN.lock().map_err(|_| busy())?;
            let view = active
                .as_mut()
                .filter(|v| v.window == self.id)
                .ok_or_else(gone)?;
            let (purpose, script) = match &mut view.page {
                Page::Exam(_) => ("exam", paper::script(&input)),
                Page::Group(target) => ("group", target.script(&input)?),
            };
            json!({"kind":"evaluate","purpose":purpose,"script":script})
        };
        self.ask(command, None)
    }
    fn ask(&self, mut data: Value, launch: Option<(&Client<'_>, Page)>) -> Result {
        let (tx, rx) = sync_channel(1);
        let id = random_id()?;
        let opening = launch.is_some();
        let wait = Duration::from_secs(if opening { 65 } else { 30 });
        data["id"] = json!(id);
        data["window"] = json!(self.id);
        {
            let mut slot = OPEN.lock().map_err(|_| busy())?;
            if let Some((c, page)) = launch {
                if slot.is_some() {
                    return Err(busy());
                }
                c.begin_write()?;
                *slot = Some(Active {
                    scope: c.scope.clone(),
                    window: self.id.clone(),
                    page,
                    job: None,
                });
            }
            let active = slot
                .as_mut()
                .filter(|v| v.window == self.id)
                .ok_or_else(gone)?;
            if active.job.is_some() {
                return Err(busy());
            }
            active.job = Some(Job {
                id: id.clone(),
                request: Some(data.to_string()),
                result: tx,
                deadline: Instant::now() + wait,
            });
        }
        let response = rx.recv_timeout(wait).ok().filter(Value::is_object);
        let rejected = opening
            && response
                .as_ref()
                .is_some_and(|v| v["failed_before_open"] == true);
        let mut slot = OPEN.lock().map_err(|_| busy())?;
        if let Some(active) = slot.as_mut().filter(|v| v.window == self.id) {
            let pending = active.job.take_if(|job| job.id == id);
            // If the shell never fetched the launch, there is no pane to close.
            // A dispatched launch stays reserved until an explicit close event.
            if rejected || (opening && pending.is_some_and(|j| j.request.is_some())) {
                *slot = None;
            }
        } else if !rejected {
            return Err(gone());
        }
        response.ok_or_else(|| {
            err(
                "OFFICIAL_IO",
                "原生窗口未返回可识别的结果，请核对官方页面。",
            )
        })
    }
}
