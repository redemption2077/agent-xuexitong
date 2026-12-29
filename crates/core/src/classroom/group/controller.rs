//! The page driver can only fill one empty editor and click one visible submit control.
//! Neither an open page, a changed team status nor a "success" toast verifies a submission.
use super::*;

pub(crate) const DRIVER: &str = include_str!("driver.js");

fn halt(phase: &str) -> Value {
    let message = match phase {
        "page" => "官方任务页面、账号或小组无法核实，未点击提交。请本人查看。",
        "occupied" => "官方编辑区已有内容、附件或不是唯一的空白作答区，未覆盖或提交。",
        "blocked" => "官方页面有限制、弹窗或核验要求，未点击提交。请本人查看。",
        "changed" => "提交前任务、权限或编辑区已变化，未点击提交。请核对平台暂存记录。",
        _ => "未能唯一识别可编辑区域或提交控件，未点击提交。请在官方页面核对。",
    };
    json!({"state":"stale","verified":false,"phase":phase,"message":message})
}
fn manual(result: &Value) -> Value {
    halt(match result["result"].as_str() {
        Some("occupied") => "occupied",
        Some("blocked") => "blocked",
        Some("wrong_page") => "page",
        Some("changed") => "changed",
        _ => "manual",
    })
}

pub(super) fn input(c: &Client<'_>, b: &Value, url: &Url, step: &str) -> Value {
    json!({
        "op":step,"url":url.as_str(),"uid":c.who.uid,
        "group_id":b["group_id"],"group_name":b["group_name"],"title":b["title"],"is_leader":b["is_leader"],
        "text": if matches!(step,"fill" | "check" | "click"){string(&b["text"])}else{String::new()},
        "deadline":b["deadline"]
    })
}

pub(crate) fn run(
    c: &Client<'_>,
    b: &Value,
    url: &Url,
    mut evaluate: impl FnMut(Value) -> Result,
) -> Result {
    let op = string(&b["op"]);
    let input = |step: &str| input(c, b, url, step);
    let first = if op == "open" { "open" } else { "inspect" };
    let mut page = evaluate(input(first))?;
    for _ in 0..10 {
        if page["result"] != "loading" {
            break;
        }
        c.pause(300);
        page = evaluate(input(first))?;
    }
    if op == "open" {
        return Ok(if page["result"] == "opened" {
            json!({"state":"opened","verified":false,"phase":"opened",
                "message":if c.app.is_demo(){"已打开演示任务，本次没有执行提交。"}else{"已打开官方任务页，本次没有执行提交。手动操作后请刷新任务记录。"}})
        } else {
            halt("page")
        });
    }
    if page["result"] != "ready" {
        return Ok(manual(&page));
    }
    // A page launch may be slow. Refresh before any keystroke, then again directly before the click.
    if !c.group_url(b).is_ok_and(|current| current == *url) {
        return Ok(halt("changed"));
    }
    let filled = evaluate(input("fill"))?;
    if filled["result"] != "filled" {
        return Ok(manual(&filled));
    }
    c.pause(250);
    let check = evaluate(input("check"))?;
    if check["result"] != "filled" {
        return Ok(manual(&check));
    }
    if op == "fill" {
        return Ok(json!({"state":"opened","verified":false,"phase":"filled",
            "message":if c.app.is_demo(){"已在模拟编辑区核对文字，未提交。"}else{"已在官方编辑区核对文字，未点击提交。平台可能自动暂存，请在原窗口继续。"}}));
    }
    if op != "submit" || !c.group_url(b).is_ok_and(|current| current == *url) {
        return Ok(halt("changed"));
    }
    // A navigation can consume the browser's response. Never dispatch a second click.
    let click = evaluate(input("click"));
    if let Ok(v) = &click
        && matches!(
            v["result"].as_str(),
            Some("wrong_page" | "occupied" | "manual" | "changed" | "blocked" | "loading")
        )
    {
        return Ok(manual(v));
    }
    let readback = || -> Result<bool> {
        c.verify_generation()?;
        let course = c.course(&string(&b["course"]))?;
        let current = c.group_snapshot(&course, &string(&b["activity"]))?;
        Ok(current.matches_receipt(c, b))
    };
    c.pause(700);
    let mut record = readback();
    if !c.app.is_demo() && matches!(record, Ok(false)) {
        c.pause(1250);
        record = readback();
    }
    Ok(if matches!(record, Ok(true)) {
        json!({"state":"verified","verified":true,"phase":"submitted",
            "message":if c.app.is_demo(){"已核对演示任务的本人记录与正文。"}else{"已从当前任务回查本人提交记录，正文与预览一致。"}})
    } else {
        json!({"state":"uncertain","verified":false,"phase":"needs_review",
            "message":"未能从同一任务核实本人提交和正文。请核对官方页面及小组记录，勿重复提交。"})
    })
}
