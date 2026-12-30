//! Single-user changes only, no administrative API, arbitrary destination, or
//! ambiguous member lookup. A local bookmark stores just an account-bound locator.
use super::*;
use crate::{
    journal::{Preview, readback},
    net::im::Route,
};

impl Hub<'_> {
    pub(super) fn pins(&self) -> Result<BTreeMap<String, i64>> {
        let raw = self
            .c
            .http
            .get("https://im.chaoxing.com/webim/apis/message/getSessionTopList")
            .query(&[("crossOrigin", "true"), ("puid", &self.c.who.uid)])
            .header("Referer", "https://fe.chaoxing.com/")
            .single()
            .json()?;
        require(
            raw.get("result").is_none_or(truth),
            "IM_UNAVAILABLE",
            "无法核对置顶记录。",
        )?;
        let mut pins = BTreeMap::new();
        for v in raw["data"].as_array().ok_or_else(unknown)? {
            let id = string(&v["sessionId"]);
            require(
                valid_id(&id)
                    && pins
                        .insert(id, int(&v["sort"]).ok_or_else(unknown)?)
                        .is_none(),
                "IM_CONFLICT",
                "置顶记录不明确。",
            )?;
        }
        Ok(pins)
    }
    fn setting(&self, row: &Value, op: &str) -> Result<bool> {
        let id = string(&row["id"]);
        if op == "chat_pin" {
            return Ok(self.pins()?.contains_key(&id));
        }
        let raw = self.read(Route::Mute)?;
        let items = raw["data"].as_array().ok_or_else(unknown)?;
        let mut result = None;
        for item in items {
            let key = first(item, &["user", "group", "conversationId"]);
            require(valid_id(&key), "IM_UNAVAILABLE", "无法识别免打扰记录。")?;
            if key != id {
                continue;
            }
            require(
                result.is_none(),
                "IM_CONFLICT",
                "同一会话有多条免打扰记录。",
            )?;
            result = Some(match string(&item["value"]).as_str() {
                "NONE" => true,
                "ALL" => false,
                _ => {
                    return Err(err(
                        "IM_UNAVAILABLE",
                        "会话采用其他通知策略，请在官方客户端设置。",
                    ));
                }
            });
        }
        result
            .or((items.len() < 100).then_some(false))
            .ok_or_else(unknown)
    }
    pub(super) fn marked(&self, row: &Value, operation: &str) -> Result<Value> {
        match self.setting(row, operation) {
            Ok(value) => Ok(json!(value)),
            Err(e) if e.fatal() || e.code == "IM_AUTH" => Err(e),
            Err(_) => Ok(Value::Null),
        }
    }
    fn members_snapshot(&self, row: &Value) -> Result<Vec<Value>> {
        require(
            row["group"] == true
                && row["can_rename"] == true
                && row["is_owner"] == true
                && row["course_group"] == false,
            "GROUP_PERMISSION",
            "仅可管理本人拥有的普通群，不支持修改班级群。",
        )?;
        let mut result = vec![];
        let mut ids = BTreeSet::new();
        for page in 1..=10 {
            let members = self.members(row, page, "")?;
            require(
                members["skipped"] == 0,
                "IM_INCOMPLETE",
                "成员列表不完整，未修改。",
            )?;
            for member in members["items"].as_array().ok_or_else(unknown)? {
                require(
                    ids.insert(string(&member["id"])),
                    "IM_CONFLICT",
                    "群成员列表重复，无法安全修改。",
                )?;
                result.push(member.clone());
            }
            if members["next_page"].is_null() {
                require(
                    ids.contains(&self.me),
                    "IM_INCOMPLETE",
                    "未在群成员列表中核实本人的身份。",
                )?;
                result.sort_by_key(|v| string(&v["id"]));
                return Ok(result);
            }
        }
        Err(err("IM_INCOMPLETE", "成员列表未读取完整，未修改。"))
    }
    fn control(&self, row: &Value, kind: &str, args: &Value) -> Result {
        match kind {
            "chat_pin" | "chat_mute" => {
                let active = self.setting(row, kind)?;
                let wanted = args["enabled"].as_bool().ok_or_else(bad)?;
                require(
                    active != wanted,
                    "UNCHANGED",
                    "设置已符合要求，无须重复操作。",
                )?;
                let verb = match (kind, wanted) {
                    ("chat_pin", true) => "置顶会话",
                    ("chat_pin", false) => "取消置顶",
                    (_, true) => "开启免打扰",
                    _ => "关闭免打扰",
                };
                Ok(
                    json!({"verb":verb,"enabled":wanted,"notice":"更改本人当前账号的会话设置，可能同步到其他已登录设备。"}),
                )
            }
            "chat_invite" | "chat_remove" => {
                let roster = self.members_snapshot(row)?;
                let (id, name, verb, notice) = if kind == "chat_invite" {
                    let person = self.c.chat_contact(args)?;
                    let id = string(&person["im_id"]);
                    require(
                        person["mutual"] == true
                            && id != self.me
                            && !roster.iter().any(|v| v["id"] == id),
                        "GROUP_PERMISSION",
                        "只能单独邀请尚未在群中的互相关注联系人。",
                    )?;
                    (
                        id,
                        string(&person["name"]),
                        "邀请成员",
                        "对方可能收到入群通知，部分群设置会使受邀者直接加入。",
                    )
                } else {
                    let id = string(&args["member_id"]);
                    let member = roster
                        .iter()
                        .find(|v| v["id"] == id)
                        .ok_or_else(|| err("NOT_FOUND", "当前群中未找到该成员。"))?;
                    require(
                        member["role"] == "成员" && member["mine"] == false && id != self.me,
                        "GROUP_PERMISSION",
                        "不能移除本人、群主或管理员。",
                    )?;
                    (
                        id,
                        string(&member["name"]),
                        "移除成员",
                        "该成员将失去本群访问权限，不能在本机撤销。",
                    )
                };
                let others = roster.iter().filter(|r| r["id"] != id).collect::<Vec<_>>();
                Ok(json!({"verb":verb,"person":name,"member_id":id,
                    "roster_revision":fingerprint(&roster)?,"others":fingerprint(&others)?,"notice":notice}))
            }
            "message_recall" => {
                let source = self.history(row, 100, 0)?;
                let message = quote(&source, &string(&args["message_id"]), true)?;
                Ok(
                    json!({"verb":"撤回消息","original":message,"notice":"将打开原会话并尝试撤回本人这条文字消息，受平台时限和权限约束，无法保证对方未看到。"}),
                )
            }
            _ => Err(bad()),
        }
    }
}

pub(super) fn quote(history: &codec::History, id: &str, own: bool) -> Result {
    let msg = history
        .messages
        .iter()
        .find(|r| r.data["id"] == id)
        .ok_or_else(|| err("NOT_FOUND", "最近一页中未找到指定消息。"))?;
    require(
        history.skipped == 0
            && msg.data["kind"] == "text"
            && msg.raw_text == msg.data["text"]
            && msg.raw_text == clean(&msg.raw_text, 1500)
            && (!own || msg.own_receipt),
        "UNSUPPORTED_MESSAGE",
        "仅支持可完整识别的文字消息，撤回还须核实本人发送记录。",
    )?;
    Ok(json!({"id":id,"ts":msg.data["ts"],"sender_id":msg.data["sender_id"],"text":msg.raw_text}))
}

impl Client<'_> {
    pub(crate) fn chat_settings(&self, id: &str) -> Result {
        let hub = Hub::new(self)?;
        let list = hub.sessions(id)?;
        let row = chat(&list.rows, id)?;
        Ok(
            json!({"chat":row,"pinned":hub.marked(row,"chat_pin")?,"muted":hub.marked(row,"chat_mute")?}),
        )
    }
    pub(crate) fn prepare_im_control(&self, id: &str, kind: &'static str, args: Value) -> Result {
        let hub = Hub::new(self)?;
        let list = hub.sessions(id)?;
        let row = chat(&list.rows, id)?;
        let label = actions::label(row)?;
        let control = hub.control(row, kind, &args)?;
        self.im_window_available()?;
        let verb = string(&control["verb"]);
        let target = match kind {
            "chat_invite" | "chat_remove" => "chat_members",
            "message_recall" => "im",
            n => n,
        };
        let mut display = control.clone();
        display.as_object_mut().unwrap().remove("roster_revision");
        display.as_object_mut().unwrap().remove("others");
        display["chat"] = json!(label);
        display["demo"] = json!(self.app.is_demo());
        let address = if control["member_id"].is_string() {
            format!(
                " · {} [{}]",
                string(&control["person"]),
                string(&control["member_id"])
            )
        } else {
            String::new()
        };
        Preview{client:self,kind,target:json!([target,id]),label:format!("{verb} · {label}{address}"),ttl:90,
            payload:json!({"id":id,"name":row["name"],"group":row["group"],"me":hub.me,
                "revision":row["chat_revision"],"deadline":now()+90,"control":control,"action":kind,"args":args}),
            display}.save()
    }
    pub(crate) fn commit_im_control(&self, kind: &str, b: &Value) -> Result {
        require(
            kind == b["action"] && int(&b["deadline"]).is_some_and(|t| t > now()),
            "STALE",
            "本次会话预览已失效。",
        )?;
        let mut shared = json!({"op":"inspect","uid":self.who.uid,"me":b["me"],"name":b["name"],"id":b["id"],
            "group":b["group"],"revision":b["revision"],"deadline":b["deadline"],"action":b["action"]});
        let mut steps = vec![shared.clone()];
        if kind == "message_recall" {
            shared["op"] = json!("select");
            steps.push(shared.clone());
        }
        shared["op"] = json!("control");
        shared["change"] = b["control"].clone();
        steps.push(shared);
        let hub = Hub::new(self)?;
        let row = actions::fresh(&hub, b)?;
        require(
            hub.control(&row, kind, &b["args"])? == b["control"],
            "STALE",
            "群成员、会话设置或原消息已变化。",
        )?;
        self.im_page(&steps)
    }

    pub(crate) fn message_bookmarks(&self) -> Result {
        let entries = self
            .app
            .paths
            .get::<Vec<Value>>("message-bookmarks.json")?
            .unwrap_or_default();
        let mine = entries
            .into_iter()
            .filter(|r| r["_owner"] == self.owner)
            .collect::<Vec<_>>();
        Ok(
            json!({"items":mine,"local_only":true,"scope":"仅保存本机定位信息，不保存消息正文或附件。"}),
        )
    }
    pub(crate) fn message_bookmark(
        &self,
        id: &str,
        message: &str,
        before: u64,
        enabled: bool,
    ) -> Result {
        let mut entries = self.message_bookmarks()?["items"]
            .as_array()
            .ok_or_else(unknown)?
            .clone();
        entries.retain(|r| r["chat_id"] != id || r["message_id"] != message);
        if enabled {
            require(
                entries.len() < 200,
                "BOOKMARK_LIMIT",
                "本机消息收藏最多 200 条。",
            )?;
            let hub = Hub::new(self)?;
            let list = hub.sessions(id)?;
            let row = chat(&list.rows, id)?;
            let history = hub.history(row, 100, before)?;
            let record = history
                .messages
                .iter()
                .find(|v| v.data["id"] == message)
                .ok_or_else(|| err("NOT_FOUND", "未找到当前会话中的原消息。"))?;
            let ts = record.data["ts"]
                .as_u64()
                .filter(|t| (1_000_000_000_000..9_999_999_999_999).contains(t))
                .ok_or_else(unknown)?;
            entries.insert(0,json!({"_owner":self.owner,"chat_id":id,"message_id":message,"before":ts+1,"ts":ts,"kind":record.data["kind"]}));
        }
        self.verify_generation()?;
        self.app.paths.put("message-bookmarks.json", &entries)?;
        Ok(json!({"local_only":true,"saved":enabled}))
    }
}
pub(super) fn run(
    c: &Client<'_>,
    steps: &[Value],
    mut evaluate: impl FnMut(Value) -> Result,
) -> Result {
    let first = steps.first().ok_or_else(bad)?;
    let last = steps.last().ok_or_else(bad)?;
    let control = &last["change"];
    let op = string(&last["action"]);
    require(
        evaluate(first.clone())?["result"] == "ready",
        "CHAT_UI",
        "未找到唯一的官方会话。",
    )?;
    let hub = Hub::new(c)?;
    let row = actions::fresh(&hub, first)?;
    if op == "chat_invite" || op == "chat_remove" {
        let members = hub.members_snapshot(&row)?;
        require(
            fingerprint(&members)? == control["roster_revision"],
            "STALE",
            "群成员发生变化。",
        )?;
    } else if op == "message_recall" {
        let history = hub.history(&row, 100, 0)?;
        require(
            quote(&history, &string(&control["original"]["id"]), true)? == control["original"],
            "STALE",
            "目标消息已改变。",
        )?;
    } else {
        require(
            hub.setting(&row, &op)? != control["enabled"],
            "STALE",
            "会话设置已改变。",
        )?;
    }
    require(
        int(&last["deadline"]).is_some_and(|v| v > now()),
        "STALE",
        "本次操作超时，请再次核对。",
    )?;
    c.begin_write()?;
    if op == "message_recall" && evaluate(steps[1].clone())?["result"] != "selected" {
        return Ok(
            json!({"state":"stale","verified":false,"message":"未能定位原聊天，未点击撤回。"}),
        );
    }
    c.verify_generation()?;
    let attempt = evaluate(last.clone());
    if attempt.as_ref().is_ok_and(|v| {
        matches!(
            v["result"].as_str(),
            Some("blocked" | "changed" | "wrong_page" | "unknown")
        )
    }) {
        return Ok(
            json!({"state":"stale","verified":false,"message":"官方页面未提供唯一可用的操作，未执行变更。"}),
        );
    }
    let ack = attempt.is_ok_and(|v| v["result"] == "requested");
    c.pause(1050);
    let hub = Hub::new(c)?;
    let fresh = actions::fresh(&hub, first)?;
    let verified = match op.as_str() {
        "chat_invite" | "chat_remove" => {
            let members = hub.members_snapshot(&fresh)?;
            let others = members
                .iter()
                .filter(|r| r["id"] != control["member_id"])
                .collect::<Vec<_>>();
            members.iter().any(|v| v["id"] == control["member_id"]) == (op == "chat_invite")
                && fingerprint(&others)? == control["others"]
        }
        "message_recall" => {
            let after = hub.history(&fresh, 100, 0)?;
            ack && after.skipped == 0
                && after.messages.len() < 100
                && after
                    .messages
                    .iter()
                    .all(|m| m.data["id"] != control["original"]["id"])
        }
        _ => hub.setting(&fresh, &op)? == control["enabled"],
    };
    let mut result = readback("uncertain", verified);
    if verified {
        result["message"] = json!(match op.as_str() {
            "chat_invite" => "已从当前群成员列表核实对方加入。",
            "chat_remove" => "已从当前群成员列表核实对方不再在群内。",
            "message_recall" => "官方窗口显示撤回成功，回查原会话未再找到该消息。",
            _ => "已从当前账号的会话设置核实变更。",
        });
    } else if op == "chat_invite" && ack {
        result["message"] =
            json!("官方服务已收到邀请请求，但成员列表尚未确认对方加入，请勿重复邀请。");
    }
    result["demo"] = json!(c.app.is_demo());
    Ok(result)
}
