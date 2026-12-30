use super::*;
use crate::{browser::Browser, windows};
use std::time::{Duration, Instant};

const OBSERVER: &str = include_str!("observe.js");

fn observed(value: &Value) -> Value {
    let state = value["state"]
        .as_str()
        .filter(|s| matches!(*s, "located" | "playing" | "paused" | "buffering" | "ended"))
        .unwrap_or("manual");
    let mut out = json!({"state":state});
    if !matches!(state, "manual" | "located") {
        for k in ["seconds", "duration"] {
            out[k] = json!(int(&value[k]).filter(|n| *n >= 0));
        }
        out["captions"] = json!(
            value["captions"]
                .as_array()
                .into_iter()
                .flatten()
                .take(12)
                .map(|row| {
                    let lang = row["language"].as_str().filter(|s| {
                        s.len() <= 24 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    });
                    json!({"language":lang,"showing":row["showing"]==true})
                })
                .collect::<Vec<_>>()
        );
    }
    out
}

pub(super) fn active_window(c: &Client<'_>, view: &Value) -> Result<Option<String>> {
    for key in c.app.windows()? {
        let record = match c.window(&key) {
            Ok(record) => record,
            Err(e) if e.code == "NO_WINDOW" => continue,
            Err(e) => return Err(e),
        };
        if record["mode"] == "liveclass"
            && record["current"]["course"] == view["course"]
            && record["current"]["locator"] == view["locator"]
            && record["current"]["revision"] == view["revision"]
            && matches!(record["status"].as_str(), Some("playing" | "waiting_user"))
        {
            return Ok(Some(key));
        }
    }
    Ok(None)
}

pub(crate) fn serve(
    c: &Client<'_>,
    key: &str,
    b: &Value,
    window: &mut Value,
    browser: &mut Browser,
) -> Result<()> {
    let file = windows::name(key)?;
    let stop = c.app.paths.root().join(format!("{file}.stop"));
    let target = c.confirmed_live(b)?;
    require(!stop.exists(), "STOPPED", "直播窗口已取消。")?;
    if matches!(
        target.view["route"].as_str(),
        Some("room" | "micro" | "sync")
    ) {
        browser.goto_shared_lesson(&target.entry)?;
    } else {
        browser.goto(target.entry.as_str())?;
    }
    require(
        browser.eval(
            "expected => location.href === expected",
            json!(target.entry.as_str()),
        )? == true,
        "TARGET_CHANGED",
        "官方页面已跳转，无法核实本次直播入口。",
    )?;
    let started = Instant::now();
    let mut scroll = true;
    window["current"] = json!({"course":target.view["course"],"title":target.view["title"],
        "route":target.view["route"],"locator":target.view["locator"],"revision":target.view["revision"]});
    loop {
        c.verify_generation()?;
        if stop.exists() || browser.exited() || started.elapsed() > Duration::from_secs(4 * 3600) {
            window["status"] = json!("stopped");
            return Ok(());
        }
        let progress = observed(&browser.eval(
            OBSERVER,
            json!({"expected":target.entry.as_str(),
            "route":target.view["route"],"focus":target.focus,"scroll":scroll}),
        )?);
        scroll &= progress["state"] == "manual" && started.elapsed() < Duration::from_secs(8);
        window["status"] = json!(if progress["state"] == "playing" {
            "playing"
        } else {
            "waiting_user"
        });
        window["progress"] = progress;
        window["updated"] = json!(now());
        c.app.paths.put(&file, window)?;
        c.pause(2000);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_observer_returns_numeric_status_and_caption_metadata_only() {
        let v = observed(
            &json!({"state":"playing","seconds":4,"duration":80,"source":"private",
            "captions":[{"language":"zh-Hans","showing":true,"cue":"private"},{"language":"private?token=x"}]}),
        );
        assert_eq!(v["captions"][0]["language"], "zh-Hans");
        assert_eq!(v["seconds"], 4);
        assert!(!v.to_string().contains("private"));
        assert_eq!(
            observed(&json!({"state":"verified","seconds":120})),
            json!({"state":"manual"})
        );
    }
}
