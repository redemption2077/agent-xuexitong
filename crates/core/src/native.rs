//! A single visible, temporary official WebView. Each purpose has its own
//! typed adapter and per-domain cookie set. The ABI is private to the app.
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

enum Lesson {
    Broadcast,
    Synchronous,
    Micro,
}
enum Page {
    Exam(paper::Tab),
    Group(group::Target),
    Chat(crate::messages::native::Target),
    Notice(crate::notice::native::Target),
    Study(crate::windows::mobile::Target),
    Profile,
    Live(Lesson),
}
struct Active {
    scope: String,
    window: String,
    page: Page,
    job: Option<Job>,
}
struct Slot {
    login: bool,
    pane: Option<Active>,
}
impl Slot {
    fn available(&self) -> Result<()> {
        if self.login || self.pane.is_some() {
            return Err(busy());
        }
        Ok(())
    }
}
// Android WebViews have one application-wide cookie manager. Hold the same
// mutex for both kinds of reservation, including the final check at launch.
static OPEN: Mutex<Slot> = Mutex::new(Slot {
    login: false,
    pane: None,
});
pub(crate) fn reserve_login() -> Result<()> {
    let mut slot = OPEN.lock().map_err(|_| busy())?;
    slot.available()?;
    slot.login = true;
    Ok(())
}
pub(crate) fn release_login() {
    if let Ok(mut slot) = OPEN.lock() {
        slot.login = false;
    }
}

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

fn gone() -> Problem {
    err("NO_WINDOW", "请先在本机打开对应的官方窗口。")
}
pub(crate) fn busy() -> Problem {
    err("BUSY", "官方窗口正在使用，请先核对并关闭当前窗口。")
}
pub(crate) fn preflight() -> Result<()> {
    OPEN.lock().map_err(|_| busy())?.available()
}

pub fn next_command() -> Option<String> {
    let mut active = OPEN.lock().ok()?;
    let job = active.pane.as_mut()?.job.as_mut()?;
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
    let Some(view) = active.pane.as_mut().filter(|p| p.window == v["window"]) else {
        return;
    };
    if v["event"] == "closed" {
        // Dropping a pending sender wakes its single waiter, even during a launch.
        active.pane = None;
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
        .pane
        .as_ref()
        .filter(|s| s.scope == c.scope && (id.is_empty() || id == s.window))
        .ok_or_else(gone)?;
    match &active.page {
        Page::Exam(tab) => Ok(tab.clone()),
        _ => Err(gone()),
    }
}

#[derive(Clone)]
pub(crate) struct Window {
    pub(crate) id: String,
}

pub(crate) fn managed_window(c: &Client<'_>, id: &str) -> Result<Option<Window>> {
    let active = OPEN.lock().map_err(|_| busy())?;
    Ok(active
        .pane
        .as_ref()
        .filter(|v| {
            v.scope == c.scope && v.window == id && matches!(v.page, Page::Study(_) | Page::Profile)
        })
        .map(|v| Window {
            id: v.window.clone(),
        }))
}

impl Window {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self { id: random_id()? })
    }
    pub(crate) fn launch_profile(&self, c: &Client<'_>, deadline: i64) -> Result {
        require(deadline > now(), "STALE", "个人资料窗口预览已过期。")?;
        self.launch(
            c,
            Page::Profile,
            json!({"purpose":"profile",
            "url":"https://passport2.chaoxing.com/mooc/accountManage","deadline":deadline}),
        )
    }
    pub(crate) fn launch_exam(&self, c: &Client<'_>, tab: paper::Tab, row: &Value) -> Result {
        let command = json!({"purpose":"exam", "url":exam::LIST, "script":paper::entry(row),"filtered_script":paper::filtered_entry(row)});
        self.launch(c, Page::Exam(tab), command)
    }
    pub(crate) fn launch_group(&self, c: &Client<'_>, target: group::Target) -> Result {
        let command = json!({"purpose":"group", "url":target.url(),"deadline":target.deadline});
        self.launch(c, Page::Group(target), command)
    }
    pub(crate) fn launch_chat(
        &self,
        c: &Client<'_>,
        target: crate::messages::native::Target,
    ) -> Result {
        require(
            target.url() == "https://fe.chaoxing.com/front/webim/index.html"
                && target.deadline > now(),
            "STALE",
            "消息窗口已失效。",
        )?;
        let command = json!({"purpose":"chat","url":target.url(),"deadline":target.deadline});
        self.launch(c, Page::Chat(target), command)
    }
    pub(crate) fn launch_notice(
        &self,
        c: &Client<'_>,
        target: crate::notice::native::Target,
    ) -> Result {
        require(
            target.url() == "https://notice.chaoxing.com/pc/notice/myNotice"
                && target.deadline > now(),
            "STALE",
            "通知窗口已失效。",
        )?;
        let command = json!({"purpose":"notice","url":target.url(),"deadline":target.deadline});
        self.launch(c, Page::Notice(target), command)
    }
    pub(crate) fn launch_study(
        &self,
        c: &Client<'_>,
        target: crate::windows::mobile::Target,
    ) -> Result {
        let command =
            json!({"purpose":target.purpose(),"url":target.address,"deadline":target.deadline});
        self.launch(c, Page::Study(target), command)
    }
    pub(crate) fn navigate(&self, url: &str) -> Result<()> {
        {
            let active = OPEN.lock().map_err(|_| busy())?;
            let view = active
                .pane
                .as_ref()
                .filter(|p| p.window == self.id)
                .ok_or_else(gone)?;
            let Page::Study(target) = &view.page else {
                return Err(bad());
            };
            target.authorize(url)?;
        }
        let result = self.ask(json!({"kind":"navigate","purpose":"study","url":url}), None)?;
        require(
            result["opened"] == true,
            "OFFICIAL_IO",
            "请保持学习窗口在前台，并核对章节页面。",
        )?;
        let mut active = OPEN.lock().map_err(|_| busy())?;
        let view = active
            .pane
            .as_mut()
            .filter(|p| p.window == self.id)
            .ok_or_else(gone)?;
        let Page::Study(target) = &mut view.page else {
            return Err(bad());
        };
        target.address = url.into();
        Ok(())
    }
    pub(crate) fn launch_live(&self, c: &Client<'_>, url: &url::Url, deadline: i64) -> Result {
        let valid=regex::Regex::new(concat!(
            r"^https://(?:zhibo[.]chaoxing[.]com/[0-9]{1,24}",
            r"|x[.]chaoxing[.]com/course/begin[?]connectCode=[A-Z0-9]{4,5}",
            r"|appswh[.]chaoxing[.]com/(?:vclass/page|screen/vclass)/view/[A-Za-z0-9_-]{1,96}",
            r"|mobilelearn[.]chaoxing[.]com/page/active/stuActiveList[?]courseid=[0-9]{1,24}&clazzid=[0-9]{1,24}&cpi=[0-9]{1,24}&ut=s",
            r"|mooc1[.]chaoxing[.]com/mooc-ans/knowledge/cards[?]clazzid=[0-9]{1,24}&courseid=[0-9]{1,24}&knowledgeid=[0-9]{1,24}&num=(?:[0-9]|[12][0-9]|3[01])&ut=s&cpi=[0-9]{1,24}&mooc2=1)$"
        )).map_err(|_|bad())?;
        require(
            deadline > now() && valid.is_match(url.as_str()),
            "STALE",
            "直播入口或本次确认已失效。",
        )?;
        self.launch(
            c,
            Page::Live(match url.host_str() {
                Some("x.chaoxing.com") => Lesson::Synchronous,
                Some("appswh.chaoxing.com") => Lesson::Micro,
                _ => Lesson::Broadcast,
            }),
            json!({"purpose":"live","url":url.as_str(),"deadline":deadline}),
        )
    }
    fn launch(&self, c: &Client<'_>, page: Page, mut command: Value) -> Result {
        let cookies: Vec<_> = c
            .http
            .cookies()
            .into_iter()
            .filter(|cookie| match cookie.domain.trim_start_matches('.') {
                "chaoxing.com" | "passport2.chaoxing.com" => true,
                "mooc1.chaoxing.com" => matches!(
                    page,
                    Page::Exam(_) | Page::Live(Lesson::Broadcast) | Page::Study(_)
                ),
                "mooc1-2.chaoxing.com" | "mooc2-ans.chaoxing.com" => matches!(page, Page::Study(_)),
                "mooc1-api.chaoxing.com" => matches!(page, Page::Exam(_)),
                "mobilelearn.chaoxing.com" => {
                    matches!(page, Page::Group(_) | Page::Live(Lesson::Broadcast))
                }
                "fe.chaoxing.com" | "learn.chaoxing.com" => matches!(page, Page::Chat(_)),
                "zhibo.chaoxing.com" => matches!(page, Page::Live(Lesson::Broadcast)),
                "x.chaoxing.com" => matches!(page, Page::Live(Lesson::Synchronous)),
                "appswh.chaoxing.com" => matches!(page, Page::Live(Lesson::Micro)),
                "notice.chaoxing.com" => matches!(page, Page::Notice(_)),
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
                .pane
                .as_mut()
                .filter(|v| v.window == self.id)
                .ok_or_else(gone)?;
            let (purpose, script) = match &mut view.page {
                Page::Exam(_) => ("exam", paper::script(&input)),
                Page::Group(target) => ("group", target.script(&input)?),
                Page::Chat(target) => ("chat", target.script(&input)?),
                Page::Notice(target) => ("notice", target.script(&input)?),
                Page::Study(target) => ("study", target.script(&input)?),
                Page::Live(_) | Page::Profile => return Err(bad()),
            };
            json!({"kind":"evaluate","purpose":purpose,"script":script})
        };
        self.ask(command, None)
    }
    pub(crate) fn is_open(&self) -> bool {
        OPEN.lock()
            .is_ok_and(|s| s.pane.as_ref().is_some_and(|v| v.window == self.id))
    }
    pub(crate) fn close(&self) -> Result<()> {
        let purpose = {
            let active = OPEN.lock().map_err(|_| busy())?;
            let Some(view) = active.pane.as_ref().filter(|v| v.window == self.id) else {
                return Ok(());
            };
            match &view.page {
                Page::Chat(_) => "chat",
                Page::Notice(_) => "notice",
                Page::Study(target) => target.purpose(),
                Page::Profile => "profile",
                _ => return Err(bad()),
            }
        };
        let _ = self.ask(json!({"kind":"close","purpose":purpose}), None);
        require(
            !self.is_open(),
            "OFFICIAL_IO",
            "请在手机上检查并关闭官方窗口。",
        )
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
                slot.available()?;
                if matches!(page, Page::Chat(_)) {
                    c.verify_generation()?;
                } else {
                    c.begin_write()?;
                }
                slot.pane = Some(Active {
                    scope: c.scope.clone(),
                    window: self.id.clone(),
                    page,
                    job: None,
                });
            }
            let active = slot
                .pane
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
        if let Some(active) = slot.pane.as_mut().filter(|v| v.window == self.id) {
            let pending = active.job.take_if(|job| job.id == id);
            // If the shell never fetched the launch, there is no pane to close.
            // A dispatched launch stays reserved until an explicit close event.
            if rejected || (opening && pending.is_some_and(|j| j.request.is_some())) {
                slot.pane = None;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_and_official_windows_share_one_reservation() {
        let _serial = TEST_LOCK.lock().unwrap();
        let app = crate::Core::demo().unwrap();
        let client = Client::connect(&app, false).unwrap();
        let window = Window::new().unwrap();
        let live = url::Url::parse("https://zhibo.chaoxing.com/1234").unwrap();
        reserve_login().unwrap();
        assert!(reserve_login().is_err());
        deliver(r#"{"event":"closed","window":"unknown"}"#);
        assert!(preflight().is_err());
        assert_eq!(
            window
                .launch_live(&client, &live, now() + 60)
                .unwrap_err()
                .code,
            "BUSY"
        );
        assert!(!client.started.get() && next_command().is_none());
        release_login();
        preflight().unwrap();
        for raw in [
            "https://zhibo.chaoxing.com/1234?extra=1",
            "https://example.invalid/1234",
            "https://mobilelearn.chaoxing.com/page/active/stuActiveList?courseid=1&clazzid=2&cpi=3&ut=t",
        ] {
            assert!(
                window
                    .launch_live(&client, &url::Url::parse(raw).unwrap(), now() + 60)
                    .is_err()
            );
        }
        let worker = std::thread::spawn(|| {
            let until = Instant::now() + Duration::from_secs(4);
            loop {
                if let Some(command) = next_command() {
                    let v: Value = serde_json::from_str(&command).unwrap();
                    assert_eq!(v["purpose"], "live");
                    assert!(v.get("script").is_none());
                    assert!(reserve_login().is_err());
                    deliver(
                        &json!({"window":v["window"],"id":v["id"],"result":{"opened":true}})
                            .to_string(),
                    );
                    return;
                }
                assert!(Instant::now() < until);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        assert_eq!(
            window.launch_live(&client, &live, now() + 60).unwrap()["opened"],
            true
        );
        worker.join().unwrap();
        assert!(window.evaluate(json!({"op":"inspect"})).is_err());
        assert!(reserve_login().is_err());
        deliver(&json!({"event":"closed","window":window.id}).to_string());
        reserve_login().unwrap();
        release_login();
        preflight().unwrap();
    }
}
