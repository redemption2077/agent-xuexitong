//! User-scoped IM reads. A user identity in the app and the IM user ID
//! are different namespaces; never use one as a fallback for the other.
use super::*;
use crate::net::im::Route;
use std::io::Read;
use zeroize::Zeroizing;

const MAIN: &str = "https://learn.chaoxing.com";
const INFO: &str = "https://im.chaoxing.com";
const REFERER: &str = "https://fe.chaoxing.com/front/webim/";

pub(super) struct Hub<'a> {
    pub c: &'a Client<'a>,
    pub me: String,
    token: Zeroizing<String>,
}
pub(super) struct List {
    pub rows: Vec<Value>,
    pub skipped: usize,
    pub complete: bool,
}
fn account_data(raw: &Value) -> Result<&Value> {
    require(
        truth(&raw["result"]),
        "IM_AUTH",
        "未能确认当前账号的消息服务授权。",
    )?;
    [&raw["msg"], &raw["data"]]
        .into_iter()
        .find(|r| r.is_object())
        .ok_or_else(unknown)
}
fn maybe_flag(v: &Value) -> Option<bool> {
    match string(v).as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}
fn title(raw: &str) -> Option<String> {
    (!raw.trim().is_empty() && raw == clean(raw, 140) && !raw.chars().any(char::is_control))
        .then(|| raw.trim().to_owned())
}
fn json_field(field: &Value) -> Value {
    match field.as_str() {
        Some(s) if s.len() <= 32768 => serde_json::from_str(s).unwrap_or(Value::Null),
        _ if field.is_object() => field.clone(),
        _ => Value::Null,
    }
}
fn read_channel(row: &Value) -> Option<Value> {
    let id = first(row, &["session_to", "chatId"]);
    if !valid_id(&id) {
        return None;
    }
    let group = match string(&row["session_type"]).as_str() {
        "groupchat" => true,
        "chat" => false,
        "" => maybe_flag(&row["isGroup"])?,
        _ => return None,
    };
    let channel = string(&row["channel_id"]);
    if !channel.is_empty() && channel.contains('@') {
        let (raw, domain) = channel.split_once('@')?;
        let supplied = raw.strip_prefix("cx-dev#cxstudy_").unwrap_or(raw);
        if supplied != id
            || domain
                != if group {
                    "conference.easemob.com"
                } else {
                    "easemob.com"
                }
        {
            return None;
        }
    }
    let meta = &row["meta"];
    let latest = first(meta, &["id"]);
    let unread = int(&row["unread_num"])
        .or_else(|| int(&row["unreadCount"]))
        .filter(|n| *n >= 0);
    let stamp = int(&row["update_unread_msg_time"])
        .or_else(|| int(&meta["timestamp"]))
        .unwrap_or(0);
    // Untrusted message extensions can never redirect a conversation, identify a
    // recipient, advertise group privileges or supply a download URL.
    let name = title(&string(&row["chatName"]));
    Some(json!({"id":id,"group":group,"name":name,"unread":unread,
        "timestamp":stamp,"latest":latest,"name_confirmed":false,"disabled":false}))
}
impl<'a> Hub<'a> {
    pub fn new(c: &'a Client<'a>) -> Result<Self> {
        c.verify_generation()?;
        let raw = c
            .http
            .get(format!("{MAIN}/apis/user/getUserImToken"))
            .query(&[("crossOrigin", "true")])
            .header("Referer", REFERER)
            .single()
            .send()?;
        require(
            raw.status == 200,
            "IM_AUTH",
            "平台没有提供本次登录的消息授权。",
        )?;
        let value = raw.json()?;
        let data = account_data(&value)?;
        let me = first(data, &["uid", "tuid"]);
        require(
            string(&data["puid"]) == c.who.uid
                && valid_id(&me)
                && (data["fid"].is_null() || string(&data["fid"]) == c.who.fid),
            "ACCOUNT_CHANGED",
            "平台账号、学校或消息身份不匹配。",
        )?;
        let key = string(&data["hxToken"]);
        let token = Zeroizing::new(key.strip_prefix("Bearer ").unwrap_or(&key).to_owned());
        require(
            !token.is_empty()
                && token.len() <= 8192
                && token.bytes().all(|ch| ch.is_ascii_graphic()),
            "IM_AUTH",
            "当前账号没有可用的消息服务。",
        )?;
        Ok(Self { c, me, token })
    }
    pub(super) fn read(&self, route: Route<'_>) -> Result {
        let stream = self.c.http.im(&self.me, &self.token, route)?;
        let mut bytes = Vec::new();
        stream.body.take(8 * MIB + 1).read_to_end(&mut bytes)?;
        require(
            bytes.len() as u64 <= 8 * MIB,
            "TOO_LARGE",
            "消息服务返回的数据过多，请缩小范围。",
        )?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| unknown())?;
        require(
            data.is_object() && data["error"].is_null() && data["error_code"].is_null(),
            "IM_UNAVAILABLE",
            "消息服务返回异常，请稍后再试。",
        )?;
        Ok(data)
    }
    pub fn groups(&self) -> Result<List> {
        let mut rows = vec![];
        let mut seen = BTreeSet::new();
        let mut skipped = 0;
        let mut complete = false;
        for page in 1..=3 {
            let raw = self.read(Route::Groups { page })?;
            let groups = raw["data"].as_array().ok_or_else(unknown)?;
            for g in groups.iter().take(200) {
                let id = string(&g["id"]);
                if !valid_id(&id) {
                    skipped += 1;
                    continue;
                }
                require(
                    seen.insert(id.clone()),
                    "IM_CONFLICT",
                    "已加入的群聊存在重复编号。",
                )?;
                let description = json_field(&g["description"]);
                let course = description.get("courseInfo").filter(|v| !v.is_null());
                let course_group = course.is_some()
                    || [
                        "courseId",
                        "courseid",
                        "clazzId",
                        "classId",
                        "classid",
                        "courseInfo",
                    ]
                    .iter()
                    .any(|key| {
                        [g, &description].iter().any(|r| {
                            !r[*key].is_null()
                                && !matches!(string(&r[*key]).as_str(), "0" | "false")
                        })
                    });
                let ordinary = !course_group
                    && (g["description"].is_null()
                        || g["description"] == ""
                        || description.is_object());
                let owner = string(&g["owner"]);
                let own = valid_id(&owner).then(|| owner == self.me);
                let disabled = maybe_flag(&g["disabled"]);
                let name = title(&string(&g["name"]));
                let course_name = course.and_then(|v| title(&string(&v["coursename"])));
                let public_name = name.as_ref().or(course_name.as_ref());
                let mut row = json!({"id":id,"name":public_name,"group":true,"timestamp":0,"latest":"","unread":null,
                    "name_confirmed":public_name.is_some(),"is_owner":own,"course_group":course_group,
                    "disabled":disabled,"can_rename":own==Some(true)&&disabled==Some(false)&&name.is_some()&&ordinary,
                    "course_name":course_name});
                row["revision"] = json!(fingerprint(&(
                    &self.c.scope,
                    &self.me,
                    &row,
                    &owner,
                    &description
                ))?);
                rows.push(row);
            }
            if groups.len() < 200 {
                complete = true;
                break;
            }
        }
        Ok(List {
            rows,
            skipped,
            complete: complete && skipped == 0,
        })
    }
    pub fn members(&self, group: &Value, page: usize, query: &str) -> Result {
        let id = string(&group["id"]);
        require(
            group["group"] == true && (1..=40).contains(&page),
            "BAD_CHAT",
            "请指定自己已加入的群聊和有效页码。",
        )?;
        let data = self.read(Route::Members { group: &id, page })?;
        let items = data["data"].as_array().ok_or_else(unknown)?;
        let mut result = vec![];
        let mut skipped = 0;
        let mut seen = BTreeSet::new();
        let term = query.trim().to_lowercase();
        for item in items.iter().take(50) {
            let uid = first(item, &["member", "tuid", "owner", "admin"]);
            if !valid_id(&uid) || !seen.insert(uid.clone()) {
                skipped += 1;
                continue;
            }
            let name = title(&first(item, &["name", "userName", "nickName"])).unwrap_or_default();
            let role = if item["owner"] == uid {
                "群主"
            } else if item["admin"] == uid {
                "管理员"
            } else {
                "成员"
            };
            if uid.to_lowercase().contains(&term) || name.to_lowercase().contains(&term) {
                result.push(json!({"id":uid,"name":name,"mine":uid==self.me,"role":role}));
            }
        }
        let complete = skipped == 0 && page == 1 && items.len() < 50;
        Ok(
            json!({"chat":group,"items":result,"page":page,"skipped":skipped,"complete":complete,
            "next_page":(items.len()>=50&&page<40).then_some(page+1),"scope":"仅当前群和本页公开的成员信息"}),
        )
    }
    fn private_name(&self, id: &str) -> Result<Option<String>> {
        let raw = self
            .c
            .http
            .get(format!("{INFO}/webim/user/getUserInfoByTuid"))
            .query(&[("crossOrigin", "true"), ("tuid", id)])
            .header("Referer", REFERER)
            .single()
            .json()?;
        let info = if raw["data"].is_object() {
            &raw["data"]
        } else {
            &raw
        };
        require(
            info["tuid"].is_null() || string(&info["tuid"]) == id,
            "IM_CONFLICT",
            "私聊名称与会话编号不匹配。",
        )?;
        Ok(title(&first(info, &["name", "userName", "nickName"])))
    }
    pub fn sessions(&self, focus: &str) -> Result<List> {
        let mut cursor = String::new();
        let mut seen = BTreeSet::new();
        let mut skipped = 0;
        let mut rows = vec![];
        let mut complete = false;
        for _ in 0..4 {
            let raw = self.read(Route::Channels { cursor: &cursor })?;
            let data = &raw["data"];
            let source = [
                &data["channel_infos"],
                &data["channels"],
                data,
                &raw["channels"],
            ]
            .into_iter()
            .find_map(|v| v.as_array())
            .ok_or_else(unknown)?;
            for row in source.iter().take(200) {
                if let Some(chat) = read_channel(row) {
                    require(
                        seen.insert(string(&chat["id"])),
                        "IM_CONFLICT",
                        "同一会话编号出现多次，不能唯一定位。",
                    )?;
                    rows.push(chat);
                } else {
                    skipped += 1;
                }
            }
            if source.len() > 200 {
                skipped += source.len() - 200;
                break;
            }
            let next = string(&data["cursor"]);
            if next.is_empty() {
                complete = source.len() < 50 || data["has_more"] == false;
                break;
            }
            if next == cursor || source.is_empty() {
                break;
            }
            cursor = next;
        }
        match self.groups() {
            Ok(groups) => {
                skipped += groups.skipped;
                complete &= groups.complete;
                for g in groups.rows {
                    if let Some(row) = rows.iter_mut().find(|c| c["id"] == g["id"]) {
                        require(
                            row["group"] == true,
                            "IM_CONFLICT",
                            "同一编号同时出现在群聊和私聊中。",
                        )?;
                        for k in [
                            "name",
                            "name_confirmed",
                            "is_owner",
                            "disabled",
                            "can_rename",
                            "course_name",
                            "course_group",
                            "revision",
                        ] {
                            row[k] = g[k].clone();
                        }
                    } else {
                        rows.push(g);
                    }
                }
            }
            Err(e) if e.fatal() || matches!(e.code, "IM_AUTH" | "IM_CONFLICT") => return Err(e),
            Err(_) => complete = false,
        }
        rows.sort_by_key(|r| std::cmp::Reverse(int(&r["timestamp"]).unwrap_or_default()));
        let mut names = 0;
        for row in &mut rows {
            let id = string(&row["id"]);
            if row["group"] == false && ((focus.is_empty() && names < 8) || id == focus) {
                names += 1;
                match self.private_name(&id) {
                    Ok(Some(name)) => {
                        row["name"] = json!(name);
                        row["name_confirmed"] = json!(true);
                    }
                    Err(e) if e.fatal() || e.code == "IM_CONFLICT" => return Err(e),
                    _ => {}
                }
            }
            if !row["name"].is_string() {
                row["name"] = json!(format!(
                    "{} {id}",
                    if row["group"] == true {
                        "群聊"
                    } else {
                        "私聊"
                    }
                ));
            }
            row["can_send"] = json!(row["name_confirmed"] == true && row["disabled"] != true);
            row["chat_revision"] = json!(fingerprint(&(
                &self.c.scope,
                &self.me,
                &id,
                &row["name"],
                &row["group"],
                &row["revision"]
            ))?);
        }
        Ok(List {
            rows,
            skipped,
            complete: complete && skipped == 0,
        })
    }
    pub fn history(&self, chat: &Value, count: usize, before: u64) -> Result<codec::History> {
        let id = string(&chat["id"]);
        let raw = self.read(Route::History {
            peer: &id,
            group: chat["group"] == true,
            limit: count,
            before,
        })?;
        let messages = raw["data"]["msgs"].as_array().ok_or_else(unknown)?;
        require(
            before > 0 || !messages.is_empty() || string(&chat["latest"]).is_empty(),
            "NO_HISTORY",
            "该会话存在最新记录，但服务没有返回历史消息。",
        )?;
        codec::History::parse(messages, &self.c.scope, &self.me, chat, count, before)
    }
    pub fn media(&self, part: &codec::Part) -> Result<crate::net::Stream> {
        self.c.http.im(
            &self.me,
            &self.token,
            Route::Media {
                address: &part.address,
                secret: &part.secret,
            },
        )
    }
    pub fn change_group(&self, group: &str, name: &str) -> Result {
        let create = group.is_empty();
        let route = if create {
            "creatChatGroupsForH5"
        } else {
            "updatetChatGroupName"
        };
        let field = if create { "owner" } else { "groupid" };
        let id = if create {
            self.c.who.uid.as_str()
        } else {
            group
        };
        let res = self
            .c
            .http
            .post(format!("{MAIN}/apis/im/{route}"))
            .query(&[
                ("puid", self.c.who.uid.as_str()),
                ("token", self.token.as_str()),
                (field, id),
            ])
            .form(&[("groupname", name)])
            .header("Referer", REFERER)
            .single()
            .send()?;
        require(
            res.status == 200,
            "IM_UNAVAILABLE",
            "未能确认群聊修改结果。",
        )?;
        let ack = res.json()?;
        require(
            truth(&ack["result"]),
            "IM_UNCONFIRMED",
            "未取得群聊修改回执。",
        )?;
        let key = if create {
            if ack["msg"].is_object() {
                string(&ack["msg"]["groupid"])
            } else {
                string(&ack["msg"])
            }
        } else {
            group.to_owned()
        };
        require(valid_id(&key), "IM_UNCONFIRMED", "群聊修改结果缺少群编号。")?;
        Ok(json!(key))
    }
}
