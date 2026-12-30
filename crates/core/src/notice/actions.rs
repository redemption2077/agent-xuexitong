use super::*;
use crate::{catalog::PrepareNotice, journal::Preview};

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Action {
    Read,
    Receipt,
    Reply,
}
impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Read => "在平台标记已读",
            Self::Receipt => "确认收到通知",
            Self::Reply => "回复通知",
        }
    }
}

fn validate(n: &Notice, action: Action, message: &str) -> Result<()> {
    require(
        n.view["platform_actions"] == true,
        "NO_NOTICE_ACTION",
        "无法唯一核对官方通知的编号与标题。",
    )?;
    if action == Action::Reply {
        crate::classroom::plain_input(message, 1000)?;
        require(
            message == message.trim() && !message.contains('\n'),
            "INVALID_TEXT",
            "请输入一行回复，不含首尾空格。",
        )?;
        require(
            n.view["can_reply"] != false,
            "REPLY_CLOSED",
            "该通知不允许回复。",
        )?;
        require(
            !n.view["my_replies"]
                .as_array()
                .is_some_and(|list| list.iter().any(|r| r["body"] == message)),
            "ALREADY_REPLIED",
            "已看到本人发出的同样回复，请核实。",
        )?;
    } else {
        require(
            message.is_empty(),
            "INVALID_INPUT",
            "此操作不接收回复内容。",
        )?;
        if action == Action::Read {
            require(
                n.view["unread"] == true,
                "NOT_UNREAD",
                "通知已读或平台未提供已读状态。",
            )?;
        } else {
            require(
                n.view["receipt_required"] != false && n.view["receipt_confirmed"] != true,
                "NO_RECEIPT",
                "未要求回执或已确认收到。",
            )?;
        }
    }
    Ok(())
}

fn plan(c: &Client<'_>, n: &Notice, action: Action, message: &str, deadline: i64) -> Vec<Value> {
    let steps: &[&str] = match action {
        Action::Read => &["list", "open"],
        Action::Receipt => &["list", "open", "inspect", "send", "observe"],
        Action::Reply => &["list", "open", "inspect", "fill", "send", "observe"],
    };
    steps
        .iter()
        .map(|step| {
            json!({"op":step,"action":action,"id":n.id,"uid":c.who.uid,
                "title":n.view["title"],"deadline":deadline,
                "message":if matches!(*step,"inspect"|"fill"|"send"|"observe"){message}else{""}
            })
        })
        .collect()
}
fn stopped(opened: bool, why: &str) -> Value {
    let msg = match why {
        "duplicate" => "官方页面已有相同的本人回复，未再次发送。",
        "occupied" => "回复区域已有内容，未覆盖，也没有点击发送。",
        "blocked" => "官方页面有核验或操作限制，请本人核实。",
        "changed" => "通知或编辑内容已变化，没有点击发送。",
        _ if opened => "没有唯一匹配的操作控件，未发送回复或回执。打开页面可能已标为已读。",
        _ => "没有唯一匹配的可见通知，未点击通知。",
    };
    json!({"state":"stale","verified":false,"opened":opened,"phase":if opened{"detail"}else{"inbox"},
        "message":msg,"may_mark_read":opened})
}

impl Client<'_> {
    pub(crate) fn prepare_notice(&self, q: PrepareNotice) -> Result {
        valid_key(&q.revision)?;
        let n = self.locate_notice(&q.notice_key)?;
        require(
            n.revision == q.revision,
            "STALE",
            "通知已变化，请重新查看。",
        )?;
        validate(&n, q.action, &q.message)?;
        if !self.app.is_demo() {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            crate::browser::chromium()?;
            #[cfg(any(target_os = "android", target_os = "ios"))]
            crate::native::preflight()?;
        }
        let title = string(&n.view["title"]);
        let sender = string(&n.view["sender"]);
        let label = format!(
            "{} · {} · {} [{}]",
            q.action.label(),
            title,
            sender,
            &n.key[..12]
        );
        let display = json!({"operation":q.action.label(),"sender":sender,"title":title,"time":n.view["time"],
            "message":q.message,"unread":n.view["unread"],"may_mark_read":true,
            "warning":if q.action==Action::Reply {"进入官方详情可能记录已读。回复可能对其他收件人可见。"}else{"进入官方详情可能记录已读，发送人可能看到阅读状态。"}});
        Preview{client:self,kind:"notice",target:json!(["notice",n.key]),label,display,
            payload:json!({"key":n.key,"revision":n.revision,"action":q.action,"message":q.message,"deadline":now()+180}),
            ttl:180}.save()
    }
    pub(crate) fn commit_notice(&self, body: &Value) -> Result {
        let n = self.locate_notice(&string(&body["key"]))?;
        require(
            n.revision == body["revision"],
            "STALE",
            "通知已变化，请重新阅读。",
        )?;
        let action: Action = serde_json::from_value(body["action"].clone()).map_err(|_| bad())?;
        let message = body["message"].as_str().ok_or_else(bad)?;
        let deadline = int(&body["deadline"]).ok_or_else(bad)?;
        require(deadline > now(), "STALE", "通知操作已过期。")?;
        validate(&n, action, message)?;
        let steps = plan(self, &n, action, message, deadline);
        let run = |eval: &mut dyn FnMut(Value) -> Result| {
            self.run_notice(&steps, &n, action, message, eval)
        };
        if let Some(wire) = self.app.wire()? {
            self.begin_write()?;
            return run(&mut |v| wire.demo_notice_action(&v));
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let mut browser = crate::browser::Browser::authorized(self, true)?;
            self.begin_write()?;
            browser.goto(PAGE)?;
            run(&mut |input| browser.eval(DRIVER, input))
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            native::open(self, &steps, run)
        }
        #[cfg(not(any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos",
            target_os = "linux"
        )))]
        Err(err("UNSUPPORTED", "本机没有可用的官方通知窗口。"))
    }
    fn run_notice(
        &self,
        steps: &[Value],
        before: &Notice,
        action: Action,
        message: &str,
        eval: &mut dyn FnMut(Value) -> Result,
    ) -> Result {
        let mut opened = false;
        let mut observed = false;
        let mut dispatched = false;
        for input in steps {
            self.verify_generation()?;
            let op = input["op"].as_str().ok_or_else(bad)?;
            if matches!(op, "open" | "send") {
                let fresh = self.locate_notice(&before.key)?;
                if fresh.revision != before.revision
                    || validate(&fresh, action, message).is_err()
                    || int(&input["deadline"]).is_none_or(|end| end <= now())
                {
                    return Ok(stopped(opened, "changed"));
                }
            }
            dispatched |= op == "send" || (op == "open" && action == Action::Read);
            let mut reply = eval(input.clone());
            if matches!(op, "list" | "inspect" | "observe") {
                for _ in 0..12 {
                    if !reply.as_ref().is_ok_and(|v| v["result"] == "loading") {
                        break;
                    }
                    self.pause(300);
                    reply = eval(input.clone());
                }
            }
            let result = reply
                .as_ref()
                .ok()
                .and_then(|r| r["result"].as_str())
                .unwrap_or("unknown");
            match (op, result) {
                ("list" | "inspect", "ready") | ("fill", "filled") | ("send", "sent") => {}
                ("open", "opened") => opened = true,
                ("observe", _) => {
                    observed = matches!(
                        (action, result),
                        (Action::Reply, "replied") | (Action::Receipt, "acknowledged")
                    );
                }
                ("send" | "open", "unknown") => break, // A navigation may swallow the response. Never click twice.
                _ => return Ok(stopped(opened, result)),
            }
        }
        self.pause(450);
        let latest = self.locate_notice(&before.key);
        let current = latest
            .as_ref()
            .ok()
            .filter(|n| n.revision == before.revision);
        let verified = dispatched
            && current.is_some_and(|after| match action {
                Action::Read => after.view["unread"] == false,
                Action::Receipt => {
                    after.view["receipt_confirmed"] == true
                        || (observed && after.view["receipt_confirmed"].is_null())
                }
                Action::Reply => {
                    observed
                        || (after.replies.difference(&before.replies).next().is_some()
                            && after.view["my_replies"]
                                .as_array()
                                .is_some_and(|rs| rs.iter().any(|r| r["body"] == message)))
                }
            });
        let msg = if !verified {
            "未能核实该通知的操作结果，请先检查官方收件箱，勿重复发送。"
        } else if self.app.is_demo() {
            "已从演示收件箱核实本次操作。"
        } else {
            match action {
                Action::Read => "已回查平台已读状态。",
                Action::Receipt => "已核实该通知的回执状态。",
                Action::Reply => "已核对通知下新增的本人回复。",
            }
        };
        Ok(
            json!({"state":if verified{"verified"}else{"uncertain"},"verified":verified,"message":msg,
            "phase":action,"unread":current.map(|n|&n.view["unread"]),"may_mark_read":true}),
        )
    }
}
