//! Offline group editor. Only fake activity and browser state are changed.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};

#[derive(Default)]
pub(super) struct Model {
    answers: BTreeMap<String, Answer>,
    team: Option<Value>,
    new_name: String,
}
#[derive(Default)]
struct Answer {
    editor: String,
    transfer: String,
    parts: Vec<u8>,
    selected: Value,
    draft: Option<String>,
    sent: Option<String>,
    file: Value,
}
fn choices() -> Value {
    json!([{"id":79,"groupName":"水彩组","memberCount":1,"maxCount":4,"canJoin":1},
        {"id":80,"groupName":"素描组","memberCount":4,"maxCount":4,"canJoin":0}])
}
impl Model {
    fn group(&self, aid: &str, uid: u32) -> Value {
        let mut value = if aid == "68" {
            json!({"id":78,"name":"蓝调组","leaderPuid":uid})
        } else {
            self.team.clone().unwrap_or_default()
        };
        if value.is_object() {
            value["ifMark"] = json!(0);
            value["submitStatus"] = json!(i32::from(self.sent(aid)));
        }
        value
    }
    fn sent(&self, aid: &str) -> bool {
        self.answers.get(aid).is_some_and(|s| s.sent.is_some())
    }
    pub(super) fn active(&self, aid: &str, tamper: bool, changed: bool) -> Value {
        let unassigned = aid == "72" && self.team.is_none();
        json!({"result":1,"data":{"activeId":aid,"courseId":11,"classId":if tamper{22}else{21},
            "isNorm":1,"toAnswerPage":i32::from(!self.sent(aid)),"useNoteEditor":1,"onlyLeaderSubmit":i32::from(aid=="68"),
            "canJoinGroup":unassigned,"canCreateGroup":unassigned,
            "content":if changed{"新的海报要求。"}else if aid=="72"{"请加入一个可用小组，或按老师安排新建分组。"}else{"以小组为单位，设计一张介绍校园建筑的海报，附一段配色说明。"}}})
    }
    pub(super) fn detail(&self, aid: &str, uid: u32, mismatch: bool) -> Value {
        let group = self.group(aid, uid);
        let att = self.answers.get(aid).and_then(|state| {
            if let Some(text) = &state.sent {
                let files = state.file.is_object().then(|| json!([state.file]));
                return Some(json!({"uid":uid,"status":3,"activeId":aid,"files":files,
                    "answer":if mismatch{json!("其他正文")}else{json!(text)}}));
            }
            state
                .draft
                .as_ref()
                .map(|value| json!({"uid":uid,"activeId":aid,"status":0,"draft":value}))
        });
        let available = group.is_null().then(choices);
        json!({"result":1,"data":{"activeId":aid,"pptUserAttend":att,"taskGroupInfo":group,"taskGroupList":available}})
    }
    pub(super) fn run(&mut self, wire: &Campus, input: &Value) -> Result {
        let url = url::Url::parse(&string(&input["url"])).map_err(|_| bad())?;
        let aid = url
            .query_pairs()
            .find(|(k, _)| k == "activeId")
            .ok_or_else(bad)?
            .1
            .into_owned();
        let group = self.group(&aid, wire.uid);
        require(
            matches!(aid.as_str(), "68" | "72")
                && int(&input["uid"]) == Some(i64::from(wire.uid))
                && string(&input["group_id"]) == string(&group["id"])
                && string(&input["group_name"]) == string(&group["name"]),
            "WRONG_ACTIVITY",
            "演示小组或账号不匹配。",
        )?;
        let text = string(&input["text"]);
        let op = string(&input["op"]);
        let name = string(&input["team"]["name"]);
        let s = self.answers.entry(aid).or_default();
        let write = !wire.unconfirmed.load(SeqCst);
        let result = match op.as_str() {
            "open" => "opened",
            "join_inspect" | "create_inspect" if group.is_null() => "ready",
            "create_begin" if group.is_null() => "opened",
            "create_fill" if group.is_null() => {
                self.new_name = name;
                "filled"
            }
            "join" if group.is_null() && name == "水彩组" && input["team"]["id"] == "79" => {
                if write {
                    self.team = Some(json!({"id":79,"name":name,"leaderPuid":900}));
                }
                "clicked"
            }
            "create" if group.is_null() && self.new_name == name && !name.is_empty() => {
                if write {
                    self.team = Some(json!({"id":81,"name":name,"leaderPuid":wire.uid}));
                }
                "clicked"
            }
            "inspect" if group.is_object() && s.sent.is_none() => {
                s.editor = s.draft.clone().unwrap_or_default();
                s.selected = Value::Null;
                s.transfer.clear();
                s.parts.clear();
                if s.editor == string(&input["previous"]) {
                    "ready"
                } else {
                    "occupied"
                }
            }
            "fill" if !text.is_empty() && s.editor == string(&input["previous"]) => {
                s.editor = text;
                "filled"
            }
            "check" if s.editor == text => "filled",
            "part" if s.editor == text && input["file"].is_object() => {
                let offset = s.parts.len();
                if offset == 0 {
                    s.transfer = string(&input["transfer"]);
                }
                let bytes = STANDARD
                    .decode(string(&input["encoded"]))
                    .map_err(|_| bad())?;
                require(
                    input["offset"] == offset
                        && input["transfer"] == s.transfer
                        && !s.transfer.is_empty()
                        && !bytes.is_empty()
                        && bytes.len() <= crate::storage::BRIDGE_BLOCK
                        && offset + bytes.len() <= 8 * 1024 * 1024,
                    "BAD_FILE",
                    "附件片段不连续。",
                )?;
                s.parts.extend(bytes);
                "staged"
            }
            "attach" if s.editor == text && input["file"].is_object() => {
                let bytes = if !input["transfer"].is_null() {
                    require(
                        input["transfer"] == s.transfer,
                        "BAD_FILE",
                        "附件传输标识不符。",
                    )?;
                    std::mem::take(&mut s.parts)
                } else {
                    STANDARD
                        .decode(string(&input["encoded"]))
                        .map_err(|_| bad())?
                };
                require(
                    digest(&bytes) == input["file"]["sha256"]
                        && bytes.len() == input["file"]["bytes"],
                    "BAD_FILE",
                    "文件已变化。",
                )?;
                s.selected = input["file"].clone();
                "attached"
            }
            "file_check" if s.editor == text && s.selected == input["file"] => "attached",
            "draft" if s.editor == text && s.sent.is_none() => {
                if write {
                    s.draft = Some(text);
                }
                "clicked"
            }
            "click" if s.editor == text && s.sent.is_none() && s.selected == input["file"] => {
                if write {
                    s.sent = Some(text);
                    s.file = s.selected.take();
                    s.draft = None;
                }
                "clicked"
            }
            _ => "changed",
        };
        if result == "clicked" {
            wire.writes.fetch_add(1, SeqCst);
            if wire.timeout.load(SeqCst) {
                return Err(err("NETWORK", "模拟点击超时。"));
            }
        }
        Ok(json!({"result":result}))
    }
}
