//! Synthetic, per-profile IM service and a visible-send simulation. Never uses a real host.
use super::{codec::*, *};
use crate::{demo::Campus, net::Stream};
use prost::Message;
use reqwest::{blocking::Request, header::HeaderMap};
use std::{
    io::Cursor,
    sync::{Mutex, atomic::Ordering::SeqCst},
};

#[derive(Default)]
pub(crate) struct Model {
    state: Mutex<Mock>,
}
#[derive(Default)]
struct Mock {
    groups: Vec<Value>,
    messages: BTreeMap<String, Vec<Value>>,
    unread: BTreeMap<String, usize>,
    files: BTreeMap<String, Vec<u8>>,
    counter: u64,
    selected: String,
    filled: String,
    buffer: Vec<u8>,
    pins: BTreeSet<String>,
    muted: BTreeSet<String>,
    people: Vec<Value>,
    rosters: BTreeMap<String, Vec<Value>>,
    started: u64,
}
fn stream(bytes: Vec<u8>) -> Stream {
    Stream {
        status: 200,
        headers: HeaderMap::new(),
        body: Box::new(Cursor::new(bytes)),
    }
}
fn text(s: &str) -> Part {
    Part {
        text: s.into(),
        ..Part::default()
    }
}
fn file_part(key: &str, name: &str, size: usize, kind: u32) -> Part {
    Part {
        kind,
        name: name.into(),
        address: format!("https://a1-vip6.easemob.com/cx-dev/cxstudy/chatfiles/{key}"),
        secret: "demo-file-key".into(),
        size: size as u64,
        ..Part::default()
    }
}
fn im_id(uid: u32) -> String {
    format!("6{uid}")
}
impl Mock {
    fn add(&mut self, chat: &str, from: &str, to: &str, part: Part, extras: Vec<Extra>) {
        self.counter += 1;
        let id = self.counter + 1000;
        let ts = self.started + self.counter * 1000;
        let from = Peer {
            id: from.to_string(),
            domain: "easemob.com".into(),
        };
        let to = Peer {
            id: to.to_string(),
            domain: if chat == "812" {
                "easemob.com"
            } else {
                "conference.easemob.com"
            }
            .into(),
        };
        let msg = Envelope {
            id,
            ts,
            from: from.encode_to_vec(),
            to: to.encode_to_vec(),
            body: Some(Body {
                sender: Some(from),
                receiver: Some(to),
                parts: vec![part],
                extras,
            }),
        };
        self.messages
            .entry(chat.into())
            .or_default()
            .push(json!({"id":id.to_string(),"ts":ts,"msg":STANDARD.encode(msg.encode_to_vec())}));
    }
    fn init(&mut self, me: &str) -> Result<()> {
        if self.started > 0 {
            return Ok(());
        }
        self.started = now() as u64 * 1000 - 3_600_000;
        self.people = vec![
            json!({"puid":"931","uid":"811","name":"林老师","isMyFollower":0,"isFollowedByMe":1}),
            json!({"puid":"932","uid":"812","name":"赵一","isMyFollower":1,"isFollowedByMe":1}),
            json!({"puid":"933","uid":"813","name":"姜宁","isMyFollower":1,"isFollowedByMe":1}),
            json!({"puid":"934","uid":"814","name":"夏禾","isMyFollower":0,"isFollowedByMe":0}),
        ];
        for id in ["701", "702"] {
            self.rosters.insert(
                id.into(),
                vec![
                    json!({"member":me,"name":"我"}),
                    json!({"member":"812","name":"赵一"}),
                    json!({"member":"811","name":"林老师"}),
                ],
            );
        }
        self.groups = vec![
            json!({"id":"701","name":"色彩与构成 · 课堂群","owner":"811","disabled":false,"description":{"courseInfo":{"coursename":"色彩与构成"}}}),
            json!({"id":"702","name":"校园海报协作组","owner":me,"disabled":false}),
        ];
        let pic = image::RgbImage::from_fn(420, 180, |x, y| {
            image::Rgb(if x < 155 + y / 2 {
                [243, 171, 89]
            } else if x < 300 {
                [78, 139, 174]
            } else {
                [28, 75, 112]
            })
        });
        let mut out = Cursor::new(Vec::new());
        pic.write_to(&mut out, image::ImageFormat::Png)
            .map_err(|_| bad())?;
        let png = out.into_inner();
        let note = "课程海报参考配色：橙黄、天蓝和深蓝。\n".as_bytes().to_vec();
        self.add("701", "811", "701", text("明天的课请带上彩铅。"), vec![]);
        self.add(
            "701",
            "811",
            "701",
            text("本周练习"),
            vec![Extra {
                name: "attachment".into(),
                value: json!([
                    {"att_chat_course":{"title":"色彩的三要素"}},
                    {"att_micro_course":{"title":"水彩方法速课","url":"https://appswh.chaoxing.com/screen/vclass/view/demo-micro-1"}}
                ])
                    .to_string()
                    .into_bytes(),
            }],
        );
        self.add(
            "701",
            "811",
            "701",
            file_part("demo-file", "海报配色.txt", note.len(), 5),
            vec![],
        );
        self.add(
            "701",
            "811",
            "701",
            file_part("demo-image", "参考色板.png", png.len(), 1),
            vec![],
        );
        self.add("702", me, "702", text("这周一起完成校园海报。"), vec![]);
        self.add("812", "812", me, text("海报背景选蓝色怎么样？"), vec![]);
        self.unread.insert("701".into(), 4);
        self.unread.insert("812".into(), 1);
        self.files.insert("demo-file".into(), note);
        self.files.insert("demo-image".into(), png);
        Ok(())
    }
}
impl Model {
    pub(crate) fn exchange(&self, wire: &Campus, uid: u32, req: &Request) -> Result<Stream> {
        let me = im_id(uid);
        let mut state = self.state.lock().map_err(|_| bad())?;
        state.init(&me)?;
        let url = req.url();
        let path = url.path();
        let arg = |key: &str| {
            url.query_pairs()
                .find(|v| v.0 == key)
                .map(|v| v.1.to_string())
                .unwrap_or_default()
        };
        if url.host_str().is_some_and(|h| h.ends_with(".easemob.com")) {
            require(
                req.headers()
                    .get("authorization")
                    .is_some_and(|h| h == "Bearer demo-chat-ticket")
                    && !req.headers().contains_key("cookie"),
                "IM_AUTH",
                "模拟消息服务身份异常。",
            )?;
        }
        let output = match path {
            "/pc/contacts/getFollowers" => {
                json!({"result":1,"msg":{"list":state.people.iter().filter(|v|v["isFollowedByMe"]==1).collect::<Vec<_>>()}})
            }
            "/apis/_roster/searchRosterUser" => {
                require(
                    arg("fid") == "102" && !arg("kw").is_empty(),
                    "BAD_FORM",
                    "模拟单位或查找内容错误。",
                )?;
                json!({"result":1,"data":{"list":state.people.iter().filter(|v|string(&v["name"]).contains(&arg("kw"))).collect::<Vec<_>>()}})
            }
            "/pc/user/addUserFollow" | "/pc/user/delUserFollow" => {
                let person = state
                    .people
                    .iter_mut()
                    .find(|v| v["puid"] == arg("followedPuid"))
                    .ok_or_else(bad)?;
                wire.writes.fetch_add(1, SeqCst);
                if !wire.unconfirmed.load(SeqCst) {
                    person["isFollowedByMe"] = json!(i32::from(path.ends_with("addUserFollow")));
                }
                json!({"result":1})
            }
            "/webim/apis/message/getSessionTopList" => {
                json!({"data":state.pins.iter().map(|id|json!({"sessionId":id,"sort":1})).collect::<Vec<_>>()})
            }
            p if p == format!("/cx-dev/cxstudy/users/{me}/notification/mute/type") => {
                json!({"data":state.muted.iter().map(|id|json!({"user":id,"value":"NONE"})).collect::<Vec<_>>()})
            }
            "/apis/user/getUserImToken" => {
                json!({"result":1,"msg":{"puid":uid,"uid":me,"hxToken":"demo-chat-ticket"}})
            }
            "/webim/user/getUserInfoByTuid" if arg("tuid") == "812" => {
                json!({"data":{"tuid":"812","name":"赵一"}})
            }
            p if p == format!("/cx-dev/cxstudy/sdk/user/{me}/user_channels/list") => {
                let rows=state.messages.iter().map(|(id,records)|{
                    let last=records.last().unwrap_or(&Value::Null);
                    json!({"session_type":if id=="812"{"chat"}else{"groupchat"},"session_to":id,"unread_num":state.unread.get(id).copied().unwrap_or(0),
                        "meta":{"id":last["id"],"timestamp":last["ts"]}})
                }).collect::<Vec<_>>();
                json!({"data":{"channel_infos":rows}})
            }
            p if p == format!("/cx-dev/cxstudy/users/{me}/joined_chatgroups") => {
                let mut groups = state.groups.clone();
                if wire.change.load(SeqCst) {
                    groups[0]["name"] = json!("会话已变更");
                    groups[1]["owner"] = json!("811");
                }
                json!({"data":groups})
            }
            p if p.starts_with("/cx-dev/cxstudy/chatgroups/") && p.ends_with("/users") => {
                let group = p.split('/').nth(4).ok_or_else(bad)?;
                let members = state
                    .rosters
                    .entry(group.into())
                    .or_insert_with(|| vec![json!({"owner":me,"name":"我"})]);
                json!({"data":members})
            }
            p if p == format!("/cx-dev/cxstudy/users/{me}/messageroaming") => {
                require(req.method() == "POST", "BAD_FORM", "模拟历史请求类型错误。")?;
                let q: Value =
                    serde_json::from_slice(req.body().and_then(|b| b.as_bytes()).ok_or_else(bad)?)
                        .map_err(|_| bad())?;
                let (id, domain) = q["queue"]
                    .as_str()
                    .and_then(|s| s.split_once('@'))
                    .ok_or_else(bad)?;
                require(
                    (id == "812") == (domain == "easemob.com"),
                    "BAD_FORM",
                    "模拟会话类型不符。",
                )?;
                let end = int(&q["end"]).unwrap_or(-1);
                let mut rows = state.messages.get(id).cloned().unwrap_or_default();
                rows.retain(|v| end == -1 || int(&v["ts"]).is_some_and(|t| t <= end));
                rows.reverse();
                rows.truncate(q["pull_number"].as_u64().ok_or_else(bad)? as usize);
                json!({"data":{"msgs":rows}})
            }
            p if p.starts_with("/cx-dev/cxstudy/chatfiles/") => {
                require(
                    req.headers()
                        .get("share-secret")
                        .is_some_and(|h| h == "demo-file-key"),
                    "BAD_FILE",
                    "模拟文件凭据不符。",
                )?;
                let key = p.rsplit('/').next().unwrap_or_default();
                return Ok(stream(state.files.get(key).cloned().ok_or_else(unknown)?));
            }
            "/apis/im/updatetChatGroupName" | "/apis/im/creatChatGroupsForH5" => {
                require(
                    req.method() == "POST"
                        && arg("token") == "demo-chat-ticket"
                        && arg("puid") == uid.to_string(),
                    "BAD_FORM",
                    "模拟群操作参数不符。",
                )?;
                let body = req.body().and_then(|b| b.as_bytes()).ok_or_else(bad)?;
                let name = url::form_urlencoded::parse(body)
                    .find(|v| v.0 == "groupname")
                    .map(|v| v.1.to_string())
                    .ok_or_else(bad)?;
                let create = path.ends_with("/creatChatGroupsForH5");
                let id = if create {
                    (700 + state.groups.len() + 1).to_string()
                } else {
                    arg("groupid")
                };
                wire.writes.fetch_add(1, SeqCst);
                if !wire.unconfirmed.load(SeqCst) {
                    if create {
                        state
                            .groups
                            .push(json!({"id":id,"name":name,"owner":me,"disabled":false}));
                    } else {
                        let g = state
                            .groups
                            .iter_mut()
                            .find(|g| g["id"] == id && g["owner"] == me)
                            .ok_or_else(bad)?;
                        g["name"] = json!(name);
                    }
                }
                json!({"result":1,"msg":{"groupid":id}})
            }
            _ => return Err(unknown()),
        };
        Ok(stream(output.to_string().into_bytes()))
    }
    pub(crate) fn step(&self, wire: &Campus, uid: u32, v: &Value) -> Result {
        let mut state = self.state.lock().map_err(|_| bad())?;
        let id = string(&v["id"]);
        let me = im_id(uid);
        require(
            v["me"] == me && int(&v["uid"]) == Some(i64::from(uid)),
            "ACCOUNT_CHANGED",
            "模拟账号与目标不符。",
        )?;
        let record = !wire.unconfirmed.load(SeqCst);
        let result = match v["op"].as_str() {
            Some("inspect") => "ready",
            Some("control") => {
                let change = &v["change"];
                wire.writes.fetch_add(1, SeqCst);
                if record {
                    match v["action"].as_str() {
                        Some("chat_pin" | "chat_mute") => {
                            let set = if v["action"] == "chat_pin" {
                                &mut state.pins
                            } else {
                                &mut state.muted
                            };
                            if change["enabled"] == true {
                                set.insert(id);
                            } else {
                                set.remove(&id);
                            }
                        }
                        Some("message_recall") => {
                            state
                                .messages
                                .get_mut(&id)
                                .ok_or_else(bad)?
                                .retain(|row| row["id"] != change["original"]["id"]);
                        }
                        Some("chat_invite" | "chat_remove") => {
                            let list = state.rosters.get_mut(&id).ok_or_else(bad)?;
                            if v["action"] == "chat_invite" {
                                list.push(
                                    json!({"member":change["member_id"],"name":change["person"]}),
                                );
                            } else {
                                list.retain(|x| x["member"] != change["member_id"]);
                            }
                        }
                        _ => return Err(bad()),
                    }
                }
                "requested"
            }
            Some("quote") if state.selected == id => "quoted",
            Some("select") => {
                state.selected = id.clone();
                state.buffer.clear();
                state.filled.clear();
                if record {
                    state.unread.insert(id, 0);
                }
                if v["read"] == true {
                    wire.writes.fetch_add(1, SeqCst);
                }
                "selected"
            }
            Some("fill") if state.selected == id => {
                state.filled = string(&v["message"]);
                "filled"
            }
            Some("part") if state.selected == id => {
                require(
                    v["offset"] == state.buffer.len(),
                    "BAD_FORM",
                    "模拟文件片段不连续。",
                )?;
                state
                    .buffer
                    .extend(STANDARD.decode(string(&v["content"])).map_err(|_| bad())?);
                "staged"
            }
            Some("send" | "file") if state.selected == id => {
                let part = if v["op"] == "file" {
                    let file = &v["file"];
                    let data = if v["transfer"].is_string() {
                        std::mem::take(&mut state.buffer)
                    } else {
                        STANDARD
                            .decode(string(&file["content"]))
                            .map_err(|_| bad())?
                    };
                    require(
                        data.len() == file["bytes"] && digest(&data) == file["sha256"],
                        "BAD_FORM",
                        "模拟附件内容不匹配。",
                    )?;
                    let key = format!("sent-{}", state.counter);
                    let kind = if string(&file["mime"]).starts_with("image/") {
                        1
                    } else {
                        5
                    };
                    let p = file_part(&key, &string(&file["name"]), data.len(), kind);
                    state.files.insert(key, data);
                    p
                } else {
                    require(
                        state.filled == v["message"],
                        "BAD_FORM",
                        "演示消息正文不符。",
                    )?;
                    text(&state.filled)
                };
                wire.writes.fetch_add(1, SeqCst);
                if record {
                    let extras = if v["original"]["id"].is_string() {
                        vec![Extra {
                            name: "msgQuote".into(),
                            value: json!({"msgID":v["original"]["id"]})
                                .to_string()
                                .into_bytes(),
                        }]
                    } else {
                        vec![]
                    };
                    state.add(&id, &me, &id, part, extras);
                }
                if wire.timeout.load(SeqCst) {
                    return Err(err("NETWORK", "模拟发送超时。"));
                }
                "requested"
            }
            _ => "changed",
        };
        Ok(json!({"result":result}))
    }
}
