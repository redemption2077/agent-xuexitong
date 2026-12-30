//! Sending may also mark a conversation read. Bind one action to a reviewed
//! recipient and verify it by a separate, fresh IM read, never just a DOM click.
use super::*;
use crate::journal::{Preview, readback};
use crate::storage::{BRIDGE_BLOCK as BLOCK, browser_file_parts};

const FILE_LIMIT: u64 = 8 * MIB;

pub(super) fn label(row: &Value) -> Result<String> {
    require(
        row["can_send"] == true,
        "CHAT_UI",
        "无法核实会话名称、群组状态或发送权限。",
    )?;
    let title = format!(
        "{} · {} [{}]",
        if row["group"] == true {
            "群聊"
        } else {
            "私聊"
        },
        string(&row["name"]),
        string(&row["id"])
    );
    require(
        clean(&title, 300) == title && !title.chars().any(char::is_control),
        "BAD_CHAT",
        "无法完整展示会话名称。",
    )?;
    Ok(title)
}
fn message_text(text: &str) -> Result<()> {
    require(
        !text.trim().is_empty()
            && text == clean(text, 1500)
            && text.chars().all(|c| !c.is_control() || c == '\n'),
        "BAD_MESSAGE",
        "请提供 1 至 1500 字的纯文本，不含敏感链接或控制字符。",
    )
}
fn file(c: &Client<'_>, name: &str) -> Result<(Value, Vec<u8>)> {
    require(
        crate::storage::allowed_attachment(name) && name == clean(name, 200),
        "BAD_FILE",
        "请从当前账号的待交文件中选择支持的文件。",
    )?;
    let bytes = crate::storage::read_private(&c.app.paths.inbox()?.join(name), FILE_LIMIT)?;
    require(
        !bytes.is_empty() && bytes.len() as u64 <= FILE_LIMIT,
        "FILE_TOO_LARGE",
        "聊天附件须为非空文件，最大 8 MiB。",
    )?;
    let mime = mime_guess::from_path(name)
        .first_or_octet_stream()
        .to_string();
    Ok((
        json!({"name":name,"mime":mime,"bytes":bytes.len(),"sha256":digest(&bytes)}),
        bytes,
    ))
}

impl Client<'_> {
    pub(crate) fn prepare_message(
        &self,
        id: &str,
        message: &str,
        attachment: &str,
        kind: &'static str,
        revision: &str,
    ) -> Result {
        let (verb, notice, asset) = match kind {
            "message" | "message_reply" => {
                message_text(message)?;
                (
                    if kind == "message_reply" {
                        "引用回复"
                    } else {
                        "发送消息"
                    },
                    "会打开官方会话并发送一次正文，可能同步标记已读。",
                    Value::Null,
                )
            }
            "message_file" => {
                let (asset, _) = file(self, attachment)?;
                (
                    "发送附件",
                    "会打开官方会话，将这份文件交给发送控件一次。可能标记已读，图片可能包含位置等元数据。",
                    asset,
                )
            }
            "chat_read" => (
                "标记已读",
                "会打开本人指定的会话，可能向对方发送已读回执。不会发送聊天正文。",
                Value::Null,
            ),
            _ => return Err(bad()),
        };
        let hub = Hub::new(self)?;
        let list = hub.sessions(id)?;
        let row = chat(&list.rows, id)?;
        let title = label(row)?;
        require(
            revision.is_empty() || row["chat_revision"] == revision,
            "STALE",
            "会话名称、身份或权限已变更。",
        )?;
        if kind == "chat_read" {
            require(
                int(&row["unread"]).is_some_and(|v| v > 0) && !string(&row["latest"]).is_empty(),
                "NO_UNREAD",
                "没有可以核实的未读记录。",
            )?;
        }
        self.im_window_available()?;
        let original = if kind == "message_reply" {
            social::quote(&hub.history(row, 100, 0)?, attachment, false)?
        } else {
            Value::Null
        };
        let target = if kind == "chat_read" { "read" } else { "im" };
        Preview {client:self,kind,target:json!([target,id]),label:format!("{verb} · {title}"),ttl:180,
            payload:json!({"kind":kind,"id":id,"group":row["group"],"name":row["name"],"message":message,
                "asset":asset,"original":original,"me":hub.me,"revision":row["chat_revision"],"latest":row["latest"],"unread":row["unread"],"deadline":now()+180}),
            display:json!({"chat":title,"message":message,"original":original,"file":asset,"notice":notice,"unread":row["unread"],"demo":self.app.is_demo()})
        }.save()
    }

    pub(crate) fn commit_message(&self, kind: &str, b: &Value) -> Result {
        require(
            b["kind"] == kind && int(&b["deadline"]).is_some_and(|v| v > now()),
            "STALE",
            "消息预览已失效。",
        )?;
        let plan = steps(self, b)?;
        self.im_page(&plan)
    }
    pub(super) fn im_window_available(&self) -> Result<()> {
        if !self.app.is_demo() {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                crate::browser::chromium()?;
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            crate::native::preflight()?;
        }
        Ok(())
    }
    pub(super) fn im_page(&self, plan: &[Value]) -> Result {
        if self.app.is_demo() {
            let wire = self.app.wire()?.ok_or_else(bad)?;
            return run_steps(self, plan, |input| wire.demo_im_step(&input));
        }
        fresh(&Hub::new(self)?, plan.first().ok_or_else(bad)?)?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let mut browser = crate::browser::Browser::authorized(self, true)?;
            browser.goto(OFFICIAL)?;
            run_steps(self, plan, |step| browser.eval(DRIVER, step))
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            native::run(self, plan)
        }
        #[cfg(not(any(
            target_os = "ios",
            target_os = "android",
            target_os = "macos",
            target_os = "linux"
        )))]
        {
            Err(err("OFFICIAL_REQUIRED", "请使用带官方消息窗口的客户端。"))
        }
    }

    pub(crate) fn prepare_chat_change(
        &self,
        id: Option<&str>,
        name: &str,
        revision: &str,
    ) -> Result {
        require(
            id.is_none_or(valid_id),
            "BAD_CHAT",
            "请指定本人拥有的普通群聊。",
        )?;
        let id = id.unwrap_or_default();
        require(
            !name.is_empty()
                && name.trim() == name
                && clean(name, 64) == name
                && !name.contains(['<', '>'])
                && !name.chars().any(char::is_control),
            "BAD_CHAT",
            "群名须为 1 至 64 个字，不含标签、控制字符或敏感链接。",
        )?;
        let groups = Hub::new(self)?.groups()?;
        let (kind, old, notice, verb) = change_check(&groups, id, name, revision)?;
        Preview {
            client:self,kind,target:json!(["chat_group",id]),ttl:120,
            label:if id.is_empty(){format!("{verb} · {name}")}else{format!("{verb} · {old} [{id}]")},
            payload:json!({"id":id,"name":name,"revision":revision,"kind":kind,"old":old}),
            display:json!({"group_name":name,"old_name":old,"notice":notice,"demo":self.app.is_demo()}),
        }.save()
    }
    pub(crate) fn commit_chat_change(&self, kind: &str, b: &Value) -> Result {
        let hub = Hub::new(self)?;
        let (id, name) = (string(&b["id"]), string(&b["name"]));
        let before = hub.groups()?;
        let (requested, old, _, _) = change_check(&before, &id, &name, &string(&b["revision"]))?;
        require(
            kind == requested && b["kind"] == kind && b["old"] == old,
            "STALE",
            "群聊信息已变化。",
        )?;
        self.begin_write()?;
        let ack = hub.change_group(&id, &name);
        if ack.as_ref().is_err_and(Problem::fatal) {
            return Err(ack.unwrap_err());
        }
        self.pause(700);
        let after = hub.groups()?;
        let key = if id.is_empty() {
            string(&ack?)
        } else {
            id.clone()
        };
        let valid = chat(&after.rows, &key)
            .is_ok_and(|r| r["name"] == name && r["is_owner"] == true)
            && (!id.is_empty() || before.rows.iter().all(|r| r["id"] != key));
        let mut result = readback("uncertain", valid);
        if valid {
            result["chat_id"] = json!(key);
            result["message"] = json!(if id.is_empty() {
                "已从本人加入的群聊列表核实新建群聊，未邀请成员。"
            } else {
                "已从本人加入的群聊列表核实新群名。"
            });
        }
        Ok(result)
    }
}

fn change_check(
    groups: &List,
    id: &str,
    name: &str,
    revision: &str,
) -> Result<(&'static str, String, &'static str, &'static str)> {
    require(
        groups.complete,
        "IM_INCOMPLETE",
        "群聊列表不完整，暂不修改。",
    )?;
    if id.is_empty() {
        require(
            !groups.rows.iter().any(|r| r["name"] == name),
            "DUPLICATE",
            "本人已加入同名群，请先核对。",
        )?;
        return Ok((
            "chat_create",
            String::new(),
            "会创建本人拥有的普通群，不邀请成员。",
            "创建群聊",
        ));
    }
    let row = chat(&groups.rows, id)?;
    require(
        row["can_rename"] == true,
        "GROUP_PERMISSION",
        "只能修改本人拥有且未停用的普通群聊，课程群请在官方端核对。",
    )?;
    require(
        row["revision"] == revision && !revision.is_empty(),
        "STALE",
        "群名、归属或权限已发生变化。",
    )?;
    require(
        !groups.rows.iter().any(|r| r["name"] == name),
        "DUPLICATE",
        "请使用未与现有群聊重名的新名称。",
    )?;
    Ok((
        "chat_rename",
        string(&row["name"]),
        "修改后全体群成员会看到新名称。",
        "修改群名",
    ))
}

fn steps(c: &Client<'_>, b: &Value) -> Result<Vec<Value>> {
    let mut shared = json!({"id":b["id"],"group":b["group"],"name":b["name"],"uid":c.who.uid,
        "me":b["me"],"read":b["kind"]=="chat_read","latest":b["latest"],"unread":b["unread"],
        "deadline":b["deadline"],"revision":b["revision"],"op":"inspect"});
    let mut steps = vec![shared.clone()];
    shared["op"] = json!("select");
    steps.push(shared.clone());
    match b["kind"].as_str() {
        Some("message" | "message_reply") => {
            if b["kind"] == "message_reply" {
                shared["original"] = b["original"].clone();
                shared["op"] = json!("quote");
                steps.push(shared.clone());
            }
            message_text(&string(&b["message"]))?;
            shared["message"] = b["message"].clone();
            shared["op"] = json!("fill");
            steps.push(shared.clone());
            shared["op"] = json!("send");
            steps.push(shared);
        }
        Some("message_file") => {
            let (asset, bytes) = file(c, &string(&b["asset"]["name"]))?;
            require(asset == b["asset"], "STALE", "待发文件已改变，请重新预览。")?;
            shared["file"] = asset;
            if bytes.len() > BLOCK {
                shared["transfer"] = json!(random_id()?);
                shared["op"] = json!("part");
                for (offset, content) in browser_file_parts(&bytes) {
                    let mut step = shared.clone();
                    step["offset"] = json!(offset);
                    step["content"] = Value::String(content);
                    steps.push(step);
                }
            } else {
                shared["file"]["content"] = json!(STANDARD.encode(bytes));
            }
            shared["op"] = json!("file");
            steps.push(shared);
        }
        Some("chat_read") => {}
        _ => return Err(bad()),
    }
    Ok(steps)
}

pub(super) fn fresh(hub: &Hub<'_>, step: &Value) -> Result {
    let id = string(&step["id"]);
    let rows = hub.sessions(&id)?;
    let current = chat(&rows.rows, &id)?;
    require(
        hub.me == step["me"]
            && current["group"] == step["group"]
            && current["name"] == step["name"]
            && current["chat_revision"] == step["revision"]
            && current["can_send"] == true,
        "WRONG_CHAT",
        "目标会话、账号或群聊权限已发生变化。",
    )?;
    Ok(current.clone())
}

pub(super) fn run_steps(
    c: &Client<'_>,
    steps: &[Value],
    mut evaluate: impl FnMut(Value) -> Result,
) -> Result {
    let initial = steps.first().ok_or_else(bad)?;
    let last = steps.last().ok_or_else(bad)?;
    if last["op"] == "control" {
        return social::run(c, steps, evaluate);
    }
    let hub = Hub::new(c)?;
    let mut row = fresh(&hub, initial)?;
    require(
        evaluate(initial.clone())?["result"] == "ready",
        "CHAT_UI",
        "当前官方窗口未显示唯一的目标会话。",
    )?;
    let read = initial["read"] == true;
    let before = if read {
        row = fresh(&hub, initial)?;
        require(
            row["unread"] == initial["unread"]
                && row["latest"] == initial["latest"]
                && int(&row["unread"]).is_some_and(|n| n > 0),
            "STALE",
            "未读数量或最新消息已经变化。",
        )?;
        None
    } else {
        let history = hub.history(&row, 100, 0)?;
        if last["original"].is_object() {
            require(
                social::quote(&history, &string(&last["original"]["id"]), false)?
                    == last["original"],
                "STALE",
                "引用的原消息已经变化。",
            )?;
        }
        require(
            history.skipped == 0,
            "IM_INCOMPLETE",
            "不能完整识别最近消息，未执行发送。",
        )?;
        Some(history)
    };
    require(
        int(&last["deadline"]).is_some_and(|v| v > now()),
        "STALE",
        "消息预览已失效。",
    )?;
    c.begin_write()?;
    let mut attempt = false;
    for step in &steps[1..] {
        c.verify_generation()?;
        let op = string(&step["op"]);
        attempt = matches!(op.as_str(), "send" | "file") || (read && op == "select");
        let response = evaluate(step.clone());
        match response {
            Ok(result)
                if result["result"]
                    == match op.as_str() {
                        "select" => "selected",
                        "fill" => "filled",
                        "quote" => "quoted",
                        "part" => "staged",
                        _ => "requested",
                    } => {}
            Ok(result)
                if matches!(
                    result["result"].as_str(),
                    Some("changed" | "blocked" | "wrong_page" | "unknown")
                ) =>
            {
                if read && op == "select" {
                    break;
                }
                return Ok(
                    json!({"state":"stale","verified":false,"message":"官方会话、草稿或发送控件无法核实。未触发发送，打开会话可能已标记已读。"}),
                );
            }
            _ if attempt => break,
            _ => return Err(err("CHAT_UI", "打开会话或填写时中断，可能已同步已读状态。")),
        }
        if op != "part" {
            c.pause(180);
        }
    }
    require(attempt, "CHAT_UI", "未发起消息操作。")?;
    let mut result = readback("uncertain", false);
    for delay in [850, 1600, 2600] {
        c.pause(delay);
        c.verify_generation()?;
        let hub = Hub::new(c)?;
        let current = fresh(&hub, initial)?;
        if let Some(before) = &before {
            let after = hub.history(&current, 50, 0)?;
            if let Some(id) = receipt(&hub, last, before, &after)? {
                result = readback("accepted", true);
                result["message_id"] = json!(id);
                result["message"] =
                    json!("已从该会话回查到本人新发的同一条消息。对方是否收到或阅读仍未知。");
                result["recipient_read"] = Value::Null;
                break;
            }
        } else if current["unread"] == 0 && current["latest"] == initial["latest"] {
            result = readback("accepted", true);
            result["message"] = json!("已核实当前会话的未读数归零，最新消息未变。");
            break;
        }
        if c.app.is_demo() {
            break;
        }
    }
    result["chat_id"] = initial["id"].clone();
    result["demo"] = json!(c.app.is_demo());
    Ok(result)
}

fn receipt(
    hub: &Hub<'_>,
    last: &Value,
    before: &codec::History,
    after: &codec::History,
) -> Result<Option<String>> {
    if after.skipped != 0 {
        return Ok(None);
    }
    let mut matched = vec![];
    let latest = before
        .messages
        .iter()
        .filter_map(|m| m.data["ts"].as_u64())
        .max()
        .unwrap_or(0);
    let known = before
        .messages
        .iter()
        .map(|m| string(&m.data["id"]))
        .collect::<BTreeSet<_>>();
    for message in after.messages.iter().filter(|m| {
        m.own_receipt
            && !known.contains(&string(&m.data["id"]))
            && m.data["ts"].as_u64().is_some_and(|ts| ts >= latest)
    }) {
        let ok = if last["op"] == "file" {
            if let [asset] = message.assets.as_slice()
                && asset.filename == last["file"]["name"]
                && asset.part.size == last["file"]["bytes"]
            {
                let bytes = super::media::bytes(hub, &asset.part, FILE_LIMIT)?;
                digest(bytes) == last["file"]["sha256"]
            } else {
                false
            }
        } else {
            message.data["kind"] == "text"
                && message.raw_text == last["message"]
                && message.data["reply_to"] == last["original"]["id"]
        };
        if ok {
            matched.push(string(&message.data["id"]));
        }
    }
    Ok((matched.len() == 1).then(|| matched.remove(0)))
}
