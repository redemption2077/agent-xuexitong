//! Native exam browser transport. These functions are called over the in-process
//! mobile ABI only; they are never HTTP/MCP routes. No general purpose evaluator
//! is accepted from a caller or from a site.
use super::{
    controller::{Call, DRIVER, ENTRY, Engine, ExamTab},
    *,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::{SyncSender, sync_channel},
};
use std::time::{Duration, Instant};

struct Job {
    id: String,
    window: String,
    deadline: Instant,
    request: Option<String>,
    result: SyncSender<Value>,
}
struct NativeTab {
    window: String,
    closed: Arc<AtomicBool>,
}
struct Running {
    scope: String,
    id: String,
    closed: Arc<AtomicBool>,
    tab: Arc<Mutex<ExamTab<NativeTab>>>,
}
static OPEN: Mutex<Option<Running>> = Mutex::new(None);
static JOB: Mutex<Option<Job>> = Mutex::new(None);

fn gone() -> Problem {
    err("NO_WINDOW", "请先在本机打开这场考试，或核对官方窗口。")
}
fn busy() -> Problem {
    err("EXAM_BUSY", "官方窗口尚在处理前一次操作。")
}
pub fn next_command() -> Option<String> {
    let mut slot = JOB.lock().ok()?;
    let job = slot.as_mut()?;
    if job.deadline <= Instant::now() {
        *slot = None;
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
    if v["event"] == "closed" {
        let Ok(mut active) = OPEN.lock() else {
            return;
        };
        if let Some(s) = active.as_ref()
            && s.id == v["window"]
        {
            s.closed.store(true, Ordering::Release);
            if let Ok(mut job) = JOB.lock()
                && job.as_ref().is_some_and(|j| j.window == s.id)
            {
                *job = None;
            }
            *active = None;
        }
        return;
    }
    let Ok(mut slot) = JOB.lock() else {
        return;
    };
    if slot.as_ref().is_some_and(|j| {
        j.id == v["id"]
            && j.window == v["window"]
            && j.request.is_none()
            && j.deadline > Instant::now()
    }) && let Some(j) = slot.take()
    {
        let _ = j.result.try_send(v["result"].take());
    }
}
impl NativeTab {
    fn ask(&self, mut data: Value) -> Result {
        let (tx, rx) = sync_channel(1);
        let id = random_id()?;
        let wait = Duration::from_secs(if data["kind"] == "launch" { 65 } else { 30 });
        data["id"] = json!(id);
        data["window"] = json!(self.window);
        {
            let mut slot = JOB.lock().map_err(|_| busy())?;
            if self.closed.load(Ordering::Acquire) {
                return Err(gone());
            }
            if slot.is_some() {
                return Err(busy());
            }
            *slot = Some(Job {
                id: id.clone(),
                window: self.window.clone(),
                request: Some(data.to_string()),
                result: tx,
                deadline: Instant::now() + wait,
            });
        }
        let result = rx.recv_timeout(wait);
        if let Ok(mut job) = JOB.lock()
            && job.as_ref().is_some_and(|j| j.id == id)
        {
            *job = None;
        }
        if self.closed.load(Ordering::Acquire) {
            return Err(gone());
        }
        result.ok().filter(Value::is_object).ok_or_else(|| {
            err(
                "EXAM_IO",
                "原生考试窗口未返回可识别的结果，请在原窗口核查。",
            )
        })
    }
}
impl Engine for NativeTab {
    fn run_page(&mut self, input: Value) -> Result {
        self.ask(json!({"kind":"evaluate","script":format!("({DRIVER})({input})")}))
    }
}
pub(crate) fn preflight() -> Result<()> {
    require(
        OPEN.lock().map_err(|_| busy())?.is_none(),
        "BUSY",
        "请先核对并关闭当前官方考试窗口。",
    )
}

pub(super) fn open(c: &Client<'_>, row: &Value) -> Result {
    let id = random_id()?;
    let closed = Arc::new(AtomicBool::new(false));
    let engine = NativeTab {
        window: id.clone(),
        closed: closed.clone(),
    };
    let command = json!({
        "kind":"launch","url":LIST,
        "account":"https://passport2.chaoxing.com/mooc/accountManage",
        "uid":c.who.uid,
        "cookies":c.http.cookies().into_iter().filter(|cookie| matches!(cookie.domain.trim_start_matches('.'),"chaoxing.com"|"passport2.chaoxing.com"|"mooc1.chaoxing.com"|"mooc1-api.chaoxing.com")).collect::<Vec<_>>(),
        "script":format!("({ENTRY})({row})")
    });
    let tab = Arc::new(Mutex::new(ExamTab {
        browser: engine,
        name: string(&row["name"]),
        key: string(&row["exam_key"]),
        id: id.clone(),
        owner: c.who.uid.clone(),
        bound: None,
    }));
    {
        let mut active = OPEN.lock().map_err(|_| busy())?;
        if active.is_some() {
            return Err(busy());
        }
        c.begin_write()?;
        *active = Some(Running {
            scope: c.scope.clone(),
            id: id.clone(),
            closed,
            tab: tab.clone(),
        });
    }
    let response = tab.lock().map_err(|_| busy())?.browser.ask(command);
    if let Ok(reply) = response.as_ref()
        && reply["clicked"] == true
    {
        return Ok(
            json!({"state":"opened","window_id":id,"message":"已请求打开考试。请核对官方页面中的考试说明。"}),
        );
    }
    if let Ok(reply) = response
        && reply["failed_before_open"] == true
    {
        deliver(&json!({"event":"closed","window":id}).to_string());
        return Ok(
            json!({"state":"rejected","message":"未能核对浏览器账号或定位考试，未点击进入。"}),
        );
    }
    Ok(
        json!({"state":"uncertain","window_id":id,"message":"未核实进入结果，请查看原生考试窗口，勿重复操作。"}),
    )
}
fn tab(c: &Client<'_>, id: &str) -> Result<Arc<Mutex<ExamTab<NativeTab>>>> {
    let guard = OPEN.lock().map_err(|_| busy())?;
    let active = guard
        .as_ref()
        .filter(|s| s.scope == c.scope && (id.is_empty() || id == s.id))
        .ok_or_else(gone)?;
    Ok(active.tab.clone())
}
pub(super) fn inspect(c: &Client<'_>, id: &str) -> Result<Screen> {
    tab(c, id)?.try_lock().map_err(|_| busy())?.inspect()
}
pub(super) fn execute(c: &Client<'_>, state: &Screen, op: &Operation) -> Result {
    tab(c, &state.window_id)?
        .try_lock()
        .map_err(|_| busy())?
        .handle(
            &c.scope,
            Call::Change {
                operation: op.clone(),
                revision: state.revision(&c.scope)?,
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    fn answer(response: Value) {
        let stop = Instant::now() + Duration::from_secs(4);
        let job = loop {
            if let Some(s) = next_command() {
                break serde_json::from_str::<Value>(&s).unwrap();
            }
            assert!(Instant::now() < stop);
            thread::sleep(Duration::from_millis(10));
        };
        assert!(next_command().is_none());
        deliver(&json!({"window":job["window"],"id":"wrong","result":{}}).to_string());
        deliver(&json!({"window":job["window"],"id":job["id"],"result":response}).to_string());
    }
    #[test]
    fn only_bound_host_can_answer() {
        let c = crate::Core::demo().unwrap();
        let client = Client::connect(&c, false).unwrap();
        let row = json!({"name":"测试页","exam_key":digest("test")});
        preflight().unwrap();
        let worker = thread::spawn(|| {
            answer(json!({"clicked":true}));
            let cover = json!({"identity":"demo","page":{"phase":"instructions","can_start":true}});
            answer(cover.clone());
            answer(cover);
            answer(json!({"result":"clicked"}));
            answer(
                json!({"identity":"demo","page":{"phase":"answering","questions":[{"id":"9","kind":"single","stem":"示例"}]}}),
            );
        });
        let v = open(&client, &row).unwrap();
        let id = string(&v["window_id"]);
        assert_eq!(v["state"], "opened");
        assert!(inspect(&client, "wrong").is_err());
        let before = inspect(&client, &id).unwrap();
        let r = execute(&client, &before, &Operation::Start).unwrap();
        assert_eq!(r["state"], "verified");
        worker.join().unwrap();
        deliver(&json!({"event":"closed","window":id}).to_string());
        assert!(inspect(&client, &id).is_err());
        preflight().unwrap();
    }
}
