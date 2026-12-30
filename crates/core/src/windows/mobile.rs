//! Only destinations and playback observations for the confirmed plan reach
//! the app's private queue. The course home has no page-evaluation capability.
use super::*;
use crate::native::Window;
// A dismissed WebView can leave a slow network read in flight. Its last
// observation must not recreate files removed during logout.
static RECORDS: std::sync::Mutex<()> = std::sync::Mutex::new(());
impl Core {
    pub(crate) fn clear_mobile_windows(&self, all: bool) -> Result<()> {
        let _guard = RECORDS.lock().map_err(|_| crate::native::busy())?;
        for key in self.windows()? {
            let file = name(&key)?;
            if all
                || self
                    .paths
                    .get::<Value>(&file)?
                    .is_some_and(|s| now().saturating_sub(int(&s["updated"]).unwrap_or(0)) > 604800)
            {
                self.paths.remove(&file)?;
                self.paths.remove(&format!("{file}.stop"))?;
                self.paths.remove(&format!("{file}.next"))?;
            }
        }
        Ok(())
    }
}
pub(super) fn save(app: &Core, path: &str, state: &Value) -> Result<()> {
    let _guard = RECORDS.lock().map_err(|_| crate::native::busy())?;
    require(
        app.paths.root().join(path).is_file(),
        "STOPPED",
        "学习记录已清除。",
    )?;
    app.paths.put(path, state)
}

pub(crate) struct Target {
    pub(crate) address: String,
    pub(crate) deadline: i64,
    // An observation may probe the current frame again, with or without the
    // initial scroll/play request. It must always match one approved card.
    cards: Vec<(String, String, String)>,
}
impl Target {
    pub(super) fn new(
        course: &Course,
        kind: &str,
        payload: &Value,
        destination: Option<Url>,
    ) -> Result<Self> {
        let deadline = int(&payload["deadline"]).ok_or_else(bad)?;
        require(deadline > now(), "STALE", "本次学习窗口确认已过期。")?;
        let mut cards = vec![];
        let address = match kind {
            "window" => destination.ok_or_else(bad)?.to_string(),
            "study" => {
                let ch = string(&payload["chapter"]);
                for task in payload["sequence"].as_array().ok_or_else(bad)? {
                    let url = player::address(course, &ch, task)?;
                    cards.push((
                        url.to_string(),
                        fingerprint(&player::input(&url, task, true))?,
                        fingerprint(&player::input(&url, task, false))?,
                    ));
                }
                cards.first().ok_or_else(bad)?.0.clone()
            }
            _ => return Err(bad()),
        };
        Ok(Self {
            address,
            deadline,
            cards,
        })
    }
    pub(crate) fn purpose(&self) -> &'static str {
        if self.cards.is_empty() {
            "course"
        } else {
            "study"
        }
    }
    pub(crate) fn authorize(&self, url: &str) -> Result<()> {
        require(
            self.cards.iter().any(|card| card.0 == url),
            "STALE",
            "未确认进入此任务分页。",
        )
    }
    pub(crate) fn script(&self, input: &Value) -> Result<String> {
        let hash = fingerprint(input)?;
        require(
            self.cards.iter().any(|(address, initial, check)| {
                *address == self.address && (&hash == initial || &hash == check)
            }),
            "STALE",
            "学习窗口、课程或任务点不匹配。",
        )?;
        let player = player::DRIVER;
        Ok(format!("({player})({input})"))
    }
}

pub(super) fn open(c: &Client<'_>, kind: &str, payload: &Value) -> Result {
    crate::native::preflight()?;
    c.app.clear_mobile_windows(false)?;
    let (course, destination) = c.validate_window(kind, payload)?;
    let target = Target::new(&course, kind, payload, destination)?;
    let window = Window::new()?;
    let address = target.address.clone();
    let key = window.id.clone();
    let path = name(&key)?;
    let mut state = records::initial(c, kind, payload);
    let launch = window.launch_study(c, target);
    let ready = matches!(&launch,Ok(reply) if reply["opened"]==true);
    if !ready {
        if let Err(ref e) = launch
            && !c.started.get()
        {
            return Err(e.clone());
        }
        if matches!(launch,Ok(ref reply) if reply["failed_before_open"]==true) {
            return Ok(
                json!({"state":"rejected","message":"无法核实账号或学习入口，未打开任务。"}),
            );
        }
        state["status"] = json!("needs_review");
        c.app.paths.put(&path, &state)?;
        return Ok(json!({"state":"uncertain","window_id":key,
            "message":"未能核实学习窗口，请在手机上查看本次打开的页面。"}));
    }
    state["status"] = json!("waiting_user");
    state["updated"] = json!(now());
    state["current"] = if kind == "study" {
        payload["sequence"][0].clone()
    } else {
        payload["title"].clone()
    };
    c.app.paths.put(&path, &state)?;
    let app = c.app.clone();
    let request = payload.clone();
    let worker = std::thread::Builder::new()
        .name("axxt-study".into())
        .spawn(move || {
            let run = || -> Result<()> {
                let client = Client::connect(&app, false)?;
                require(
                    client.scope == state["scope"],
                    "ACCOUNT_CHANGED",
                    "窗口登录状态已变更。",
                )?;
                let mut current = address;
                player::run(&client, &path, &request, &mut state, |action| {
                    require(window.is_open(), "NO_WINDOW", "官方学习窗口已关闭。")?;
                    match action {
                        player::Request::Visit(url) => {
                            if current != url.as_str() {
                                window.navigate(url.as_str())?;
                                current = url.to_string();
                            }
                            Ok(Value::Null)
                        }
                        player::Request::Inspect(input) => window.evaluate(input),
                        player::Request::Alive => Ok(Value::Null),
                    }
                })
            };
            if let Err(e) = run() {
                player::failed(&mut state, &e);
            }
            if state["status"] == "stopped" && window.is_open() {
                let _ = window.close();
            }
            let _ = save(&app, &path, &state);
            let _ = app.paths.remove(&format!("{path}.stop"));
            let _ = app.paths.remove(&format!("{path}.next"));
        });
    if worker.is_err() {
        return Ok(
            json!({"state":"uncertain","window_id":key,"message":"学习窗口已经打开，未能启动进度核验，请在课程中查看任务状态。"}),
        );
    }
    Ok(
        json!({"state":"opened","window_id":key,"status":"waiting_user",
        "message":"已打开官方页面。请在前台学习，遇到播放按钮、弹题或验证时请本人操作。完成情况以平台回查为准。"}),
    )
}

pub(super) fn profile(c: &Client<'_>, deadline: i64) -> Result {
    crate::native::preflight()?;
    let window = Window::new()?;
    let result = window.launch_profile(c, deadline);
    let state = match result {
        Ok(v) if v["opened"] == true => "opened",
        Ok(v) if v["failed_before_open"] == true => {
            return Ok(
                json!({"state":"rejected","message":"未能核对登录账号，未打开官方个人资料。"}),
            );
        }
        Err(e) if !c.started.get() => return Err(e),
        _ => "uncertain",
    };
    let status = if state == "opened" {
        "waiting_user"
    } else {
        "needs_review"
    };
    c.app.paths.put(
        &name(&window.id)?,
        &json!({"scope":c.scope,"mode":"profile","status":status,
        "updated":now(),"verified":[]}),
    )?;
    Ok(json!({"state":state,"status":status,"window_id":window.id,
        "message":if state=="opened"{"请本人在官方账号页操作，办完后关闭窗口。"}else{"请在手机上核对官方账号窗口状态。"}}))
}
