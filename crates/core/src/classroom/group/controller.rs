//! Only the reviewed, fixed step sequence is eligible. A browser click or
//! upload indicator alone never confirms a platform write.
use super::*;
pub(crate) const DRIVER: &str = include_str!("driver.js");

fn halt(phase: &str) -> Value {
    let message = match phase {
        "page" => "官方任务页面、账号或小组无法核实，请本人查看。",
        "occupied" => "官方编辑区已有其他内容或附件，未覆盖或提交。",
        "blocked" => "官方页面有限制、弹窗或核验要求，请本人查看。",
        "changed" => "任务、权限或编辑区已变化，请核对暂存及提交记录。",
        _ => "未能唯一识别所需控件，请在官方页面核对。",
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
fn uncertain() -> Value {
    json!({"state":"uncertain","verified":false,"phase":"needs_review",
        "message":"可能已经写入，但未能核实本人的完整记录。请查看官方任务页及小组记录，勿重复操作。"})
}

pub(super) fn input(c: &Client<'_>, b: &Value, url: &Url, step: &str) -> Value {
    let file_step = matches!(step, "part" | "attach" | "file_check" | "click");
    json!({
        "op":step,"url":url.as_str(),"uid":c.who.uid,
        "group_id":b["group_id"],"group_name":b["group_name"],"title":b["title"],"is_leader":b["is_leader"],
        "text":if matches!(step,"fill"|"check"|"draft") || file_step {string(&b["text"])}else{String::new()},
        "previous":if matches!(step,"inspect"|"fill"){b["previous"].as_str()}else{None},"team":b["team"],"file":b["file"],
        "encoded":if file_step {b["_encoded"].as_str()}else{None},
        "transfer":if file_step {b["_transfer"].as_str()}else{None},
        "deadline":b["deadline"]
    })
}
pub(super) fn part(c: &Client<'_>, b: &Value, url: &Url, piece: &Value) -> Value {
    let mut data = input(c, b, url, "part");
    data["offset"] = piece["offset"].clone();
    data["encoded"] = piece["content"].clone();
    data
}
fn inspect(c: &Client<'_>, first: &str, eval: &mut impl FnMut(&str) -> Result) -> Result {
    let mut page = eval(first)?;
    for _ in 0..10 {
        if page["result"] != "loading" {
            break;
        }
        c.pause(300);
        page = eval(first)?;
    }
    Ok(page)
}

fn readback(c: &Client<'_>, b: &Value) -> Result<bool> {
    c.verify_generation()?;
    let course = c.course(&string(&b["course"]))?;
    let current = c.group_snapshot(&course, &string(&b["activity"]))?;
    Ok(match b["op"].as_str() {
        Some("draft") => draft::receipt(&current, b),
        Some("join" | "create") => team::receipt(&current, b),
        Some("submit") => current.matches_receipt(c, b),
        _ => false,
    })
}
fn verified(b: &Value) -> Value {
    let (phase, message) = match b["op"].as_str() {
        Some("draft") => (
            "draft_saved",
            "已回查本人草稿，与预览正文一致。尚未正式提交。",
        ),
        Some("join") => ("joined", "已回查本人所在小组，与选择的小组一致。"),
        Some("create") => ("created", "已回查新小组名称及本人组长身份，未添加其他人。"),
        _ if !b["file"].is_null() => ("submitted", "已回查本人提交、正文及附件摘要。"),
        _ => (
            "submitted",
            "已从当前任务回查本人提交记录，正文与预览一致。",
        ),
    };
    json!({"state":"verified","verified":true,"phase":phase,"message":message})
}
fn after_click(c: &Client<'_>, b: &Value, click: Result) -> Result {
    // An official navigation can consume the response. Never dispatch a second click.
    if let Ok(v) = &click
        && matches!(
            v["result"].as_str(),
            Some("wrong_page" | "occupied" | "manual" | "changed" | "blocked" | "loading")
        )
    {
        return Ok(if !b["file"].is_null() {
            uncertain()
        } else {
            manual(v)
        });
    }
    c.pause(700);
    let mut record = readback(c, b);
    if !c.app.is_demo() && matches!(record, Ok(false)) {
        c.pause(1250);
        record = readback(c, b);
    }
    Ok(if matches!(record, Ok(true)) {
        verified(b)
    } else {
        uncertain()
    })
}
pub(crate) fn run(
    c: &Client<'_>,
    b: &Value,
    url: &Url,
    mut evaluate: impl FnMut(Value) -> Result,
) -> Result {
    let op = string(&b["op"]);
    let still_current = || c.group_url(b).is_ok_and(|current| current == *url);
    let mut eval = |step: &str| -> Result {
        if step == "attach" && !attachment::parts(b).is_empty() {
            for piece in attachment::parts(b) {
                if int(&b["deadline"]).is_none_or(|n| n <= now())
                    || evaluate(part(c, b, url, piece))?["result"] != "staged"
                {
                    return Ok(json!({"result":"changed"}));
                }
            }
            if !still_current() {
                return Ok(json!({"result":"changed"}));
            }
        }
        evaluate(input(c, b, url, step))
    };
    let first = match op.as_str() {
        "open" => "open",
        "join" => "join_inspect",
        "create" => "create_inspect",
        "draft" | "fill" | "submit" => "inspect",
        _ => return Err(bad()),
    };
    let page = inspect(c, first, &mut eval)?;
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
    if !still_current() {
        return Ok(halt("changed"));
    }
    if op == "join" {
        return after_click(c, b, eval("join"));
    }
    if op == "create" {
        let begin = eval("create_begin")?;
        if begin["result"] != "opened" {
            return Ok(manual(&begin));
        }
        c.pause(350);
        if !still_current() {
            return Ok(uncertain());
        }
        let filled = eval("create_fill")?;
        if filled["result"] != "filled" {
            return Ok(manual(&filled));
        }
        if !still_current() {
            return Ok(uncertain());
        }
        return after_click(c, b, eval("create"));
    }
    let filled = eval("fill")?;
    if filled["result"] != "filled" {
        return Ok(manual(&filled));
    }
    c.pause(250);
    let check = eval("check")?;
    if check["result"] != "filled" {
        return Ok(manual(&check));
    }
    if !b["file"].is_null() {
        if !still_current() {
            return Ok(halt("changed"));
        }
        let attached = eval("attach")?;
        if attached["result"] != "attached" {
            return Ok(if attached["result"] == "uncertain" {
                uncertain()
            } else {
                manual(&attached)
            });
        }
        c.pause(500);
        if eval("file_check")?["result"] != "attached" {
            return Ok(uncertain());
        }
    }
    if op == "fill" {
        return Ok(json!({"state":"opened","verified":false,"phase":"filled",
            "message":if !b["file"].is_null(){"已在编辑区核对文字和所选附件，未点击提交。请核对上传和暂存状态。"}else if c.app.is_demo(){"已在模拟编辑区核对文字，未提交。"}else{"已在官方编辑区核对文字，未点击提交。平台可能自动暂存，请在原窗口继续。"}}));
    }
    if !still_current() {
        // A page may already have saved the exact personal draft on input.
        if op == "draft" && matches!(readback(c, b), Ok(true)) {
            return Ok(verified(b));
        }
        return Ok(if b["file"].is_null() {
            halt("changed")
        } else {
            uncertain()
        });
    }
    after_click(c, b, eval(if op == "draft" { "draft" } else { "click" }))
}
