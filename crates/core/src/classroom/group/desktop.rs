//! One visible window per operation. Pass the text over an inherited stdin pipe,
//! never a command-line argument, status file, external socket or browser URL.
use super::*;
use crate::{browser::Browser, windows};
use std::io::Read;

pub(crate) fn receive(input: impl Read, expected: &Value) -> Result {
    let mut bytes = Vec::new();
    input.take(32 * 1024 + 1).read_to_end(&mut bytes)?;
    require(
        bytes.len() <= 32 * 1024 && digest(&bytes) == *expected,
        "TARGET_CHANGED",
        "分组任务预览与本次窗口不匹配。",
    )?;
    serde_json::from_slice(&bytes).map_err(|_| bad())
}

pub(crate) fn serve(
    c: &Client<'_>,
    key: &str,
    b: &Value,
    window: &mut Value,
    browser: &mut Browser,
) -> Result<()> {
    let path = windows::name(key)?;
    let stop = c.app.paths.root().join(format!("{path}.stop"));
    let url = c.group_url(b)?;
    let ready = attachment::materialize(c, b)?;
    browser.goto(url.as_str())?;
    let result = controller::run(c, &ready, &url, |input| {
        c.verify_generation()?;
        require(!stop.exists(), "STOPPED", "本次任务窗口已停止。")?;
        browser.eval(controller::DRIVER, input)
    })?;
    window["group_result"] = result.clone();
    window["updated"] = json!(now());
    if result["verified"] == true {
        if result["phase"] == "submitted" {
            window["verified"] = json!([b["activity"]]);
        }
        window["status"] = json!("finished");
        return Ok(());
    }
    // Keep the editor available after a fill or manual handoff. Closing the window never
    // upgrades a pending operation, even if the user subsequently submitted by hand.
    window["status"] = json!("waiting_user");
    loop {
        c.verify_generation()?;
        window["updated"] = json!(now());
        c.app.paths.put(&path, window)?;
        if stop.exists()
            || browser.exited()
            || browser
                .eval("()=>document.readyState", Value::Null)
                .is_err()
        {
            break;
        }
        c.pause(1800);
    }
    window["status"] = json!("stopped");
    Ok(())
}

pub(crate) fn outcome(window: &Value, key: &str, op: &Value) -> Value {
    let mut result = window["group_result"].clone();
    let valid = match result["state"].as_str() {
        Some("verified") => {
            result["verified"] == true
                && matches!(
                    (op.as_str(), result["phase"].as_str()),
                    (Some("submit"), Some("submitted"))
                        | (Some("draft"), Some("draft_saved"))
                        | (Some("join"), Some("joined"))
                        | (Some("create"), Some("created"))
                )
        }
        Some("opened") => *op == "open" || *op == "fill",
        Some("uncertain" | "stale") => true,
        _ => false,
    };
    if !valid {
        result = if *op == "open" {
            json!({"state":"stale","verified":false,"message":"未核实官方任务窗口已打开，未请求提交。"})
        } else {
            json!({"state":"uncertain","verified":false,"message":"未收到任务窗口的完整回执。请核实官方页面及组内记录，勿重复操作。"})
        };
    }
    result["window_id"] = json!(key);
    result
}
