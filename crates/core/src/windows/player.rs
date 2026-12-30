//! Same foreground player and server readback on desktop and mobile.
use super::*;
use std::{
    thread,
    time::{Duration, Instant},
};

pub(super) const DRIVER: &str = include_str!("player.js");
pub(super) enum Request<'a> {
    Visit(&'a Url),
    Inspect(Value),
    Alive,
}

pub(super) fn address(course: &Course, ch: &str, t: &Value) -> Result<Url> {
    let page = t["page"].as_u64().ok_or_else(bad)?;
    cards_page(course, ch, usize::try_from(page).map_err(|_| bad())?)
}

pub(super) fn input(url: &Url, t: &Value, start: bool) -> Value {
    // A prepared sequence stores the original state as initial. A direct
    // card has state instead. Only an explicitly pending task can start.
    let pending = t
        .get("initial")
        .or_else(|| t.get("state"))
        .is_some_and(|s| s == "pending");
    json!({"address":url.as_str(),"job":t["job_id"],"kind":t["kind"],"title":t["name"],
        "personal":t["requires_person"]==true,"manualPlay":!pending || t["manual_preview"]==true,"start":start})
}

// Site data must never introduce fields into a status file or control response.
fn observation(raw: Value, media: bool) -> Result<(&'static str, Value)> {
    let reason = if raw["hidden"] == true {
        Some("hidden")
    } else {
        raw["reason"].as_str().filter(|v| {
            matches!(
                *v,
                "interaction"
                    | "locate"
                    | "embedded"
                    | "tap_play"
                    | "unavailable"
                    | "verification"
                    | "hidden"
                    | "loading"
                    | "page_changed"
            )
        })
    };
    require(
        reason != Some("page_changed"),
        "STALE",
        "官方窗口已离开本次章节。",
    )?;
    let found = raw["found"] == true;
    let ended = media && found && raw["ended"] == true;
    let paused = media && raw["paused"] != false;
    let manual = !found || raw["manual"] == true || reason.is_some() || (!ended && paused);
    let number = |s: &str| raw[s].as_u64().filter(|v| *v <= 864000);
    let status = if manual {
        "waiting_user"
    } else if !media {
        "reading"
    } else if ended {
        "checking"
    } else {
        "playing"
    };
    Ok((
        status,
        json!({"found":found,"manual":manual,"reason":reason,"paused":paused,"ended":ended,
        "seconds":number("seconds"),"duration":number("duration"),"page":number("page")}),
    ))
}

pub(super) fn run(
    c: &Client<'_>,
    path: &str,
    payload: &Value,
    state: &mut Value,
    mut view: impl FnMut(Request<'_>) -> Result,
) -> Result<()> {
    let course = c.course(&string(&payload["course"]))?;
    require(
        payload["_enrollment"] == digest(&course.cpi),
        "STALE",
        "当前课程身份已变化。",
    )?;
    let start = Instant::now();
    let check = || -> Result<()> {
        c.verify_generation()?;
        require(
            !c.app.paths.root().join(format!("{path}.stop")).exists()
                && start.elapsed() < Duration::from_secs(4 * 3600),
            "STOPPED",
            "窗口收到停止请求或达到四小时时限。",
        )
    };
    let mut step =
        |status: &str, current: &Value, progress: &Value, verified: &[String]| -> Result<()> {
            check()?;
            state["status"] = json!(status);
            state["current"] = current.clone();
            state["progress"] = progress.clone();
            state["verified"] = json!(verified);
            state["updated"] = json!(now());
            #[cfg(any(target_os = "android", target_os = "ios"))]
            return mobile::save(c.app, path, state);
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            c.app.paths.put(path, state)
        };
    let Some(sequence) = payload["sequence"].as_array() else {
        check()?;
        view(Request::Visit(&c.checked_destination(&course, payload)?))?;
        loop {
            view(Request::Alive)?;
            step("waiting_user", &payload["title"], &Value::Null, &[])?;
            thread::sleep(Duration::from_secs(3));
        }
    };
    let chapter = string(&payload["chapter"]);
    let mut verified = vec![];
    let mut address_now = None;
    for task in sequence {
        step("opening", task, &Value::Null, &verified)?;
        let rows = c.jobs(&course, &chapter, true)?;
        let row = locate(&rows, task)?;
        let mut passed = task["initial"] == "pending" && row["state"] == "passed";
        require(
            same_task(row, task) && (passed || row["state"] == task["initial"]),
            "STALE",
            "任务内容或状态已变化。",
        )?;
        let url = address(&course, &chapter, task)?;
        if address_now.as_ref() != Some(&url) {
            check()?;
            view(Request::Visit(&url))?;
            address_now = Some(url.clone());
        }
        let media = matches!(task["kind"].as_str(), Some("audio" | "video"));
        let mut next = Instant::now() + Duration::from_secs(if c.app.is_demo() { 0 } else { 12 });
        let mut started = false;
        let mut ended_checks = 0;
        let mut reader_wait = false;
        loop {
            check()?;
            let raw = view(Request::Inspect(input(&url, task, !started)))?;
            let (status, progress) = observation(raw, media)?;
            if progress["found"] == true {
                started = true;
            }
            if !reader_wait {
                step(status, task, &progress, &verified)?;
            }
            if !passed
                && task["initial"] == "pending"
                && (Instant::now() >= next || (progress["ended"] == true && ended_checks == 0))
            {
                let fresh = c.jobs(&course, &chapter, false)?;
                let updated = locate(&fresh, task)?;
                require(
                    same_task(updated, task),
                    "STALE",
                    "任务点已变化，请在平台核实。",
                )?;
                passed = updated["state"] == "passed";
                if progress["ended"] == true {
                    ended_checks += 1;
                }
                require(
                    passed || (updated["state"] == "pending" && ended_checks < 3),
                    "NEEDS_REVIEW",
                    "平台暂未确认完成，请刷新任务点记录。",
                )?;
                next = Instant::now() + Duration::from_secs(if ended_checks > 0 { 8 } else { 30 });
            }
            if passed {
                let job = string(&task["job_id"]);
                if verified.last() != Some(&job) {
                    verified.push(job);
                }
                if !media {
                    // Some official readers mark a document as passed as soon
                    // as it is displayed. Never take it away from the reader.
                    reader_wait = true;
                    step("awaiting_reader", task, &progress, &verified)?;
                    let signal = format!("{path}.next");
                    if let Some(key) = c.app.paths.get::<String>(&signal)? {
                        require(
                            key == fingerprint(&(&c.scope, path, task))?,
                            "STALE",
                            "阅读确认与当前资源不一致。",
                        )?;
                        step("checking", task, &progress, &verified)?;
                        c.app.paths.remove(&signal)?;
                        break;
                    }
                } else if progress["ended"] == true
                    || matches!(progress["reason"].as_str(), Some("embedded" | "locate"))
                {
                    step("checking", task, &progress, &verified)?;
                    break;
                }
            }
            thread::sleep(Duration::from_millis(1800));
        }
    }
    step("finished", &Value::Null, &Value::Null, &verified)
}

pub(super) fn failed(data: &mut Value, problem: &Problem) {
    data["status"] = json!(match problem.code {
        "STOPPED" | "BROWSER_ERROR" | "NO_WINDOW" => "stopped",
        "NEEDS_REVIEW" | "STALE" | "OFFICIAL_IO" | "JOB_MISSING" => "needs_review",
        _ => "failed",
    });
    data["reason"] = json!(problem.message);
    data["updated"] = json!(now());
}

// SYNTHETIC. A stale or absent state must never enable automatic playback.
#[test]
fn only_pending_card_or_prepared_sequence_can_start() {
    let url = Url::parse("https://mooc1.chaoxing.com/").unwrap();
    for card in [
        json!({}),
        json!({"state":"unknown"}),
        json!({"initial":"passed","state":"pending"}),
        json!({"initial":null,"state":"pending"}),
        json!({"initial":"pending","manual_preview":true}),
    ] {
        assert_eq!(input(&url, &card, true)["manualPlay"], true);
    }
    for card in [json!({"initial":"pending"}), json!({"state":"pending"})] {
        assert_eq!(input(&url, &card, true)["manualPlay"], false);
    }
}
