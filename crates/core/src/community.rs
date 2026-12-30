//! Student interest groups. Course activity and coursework APIs deliberately
//! use different resolvers and cannot be targeted by these operations.
#[cfg(test)]
mod tests;
mod write;
use crate::{Client, catalog, common::*, dom, net::Response};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const GROUP: &str = "https://groupyd.chaoxing.com/apis";
const ACTIVITY: &str = "https://groupyd2.chaoxing.com/apis/activity";
const MAX_W: &str = "720";
const SIZE: &str = "20";

#[derive(Clone, Copy, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Feed {
    #[default]
    Following,
    Mine,
    All,
}
fn shape() -> Problem {
    err(
        "COMMUNITY_RESPONSE",
        "无法识别学习小组数据，请使用官方客户端核对。",
    )
}
fn changed() -> Problem {
    err(
        "STALE",
        "所属小组、话题、权限或内容已变化，请刷新后再核对。",
    )
}
fn plain(value: &str, limit: usize) -> String {
    clean(
        &if value.contains('<') {
            dom::plain(value)
        } else {
            dom::unescape(value)
        },
        limit,
    )
}
fn query(s: &str) -> Result<&str> {
    require(
        s == clean(s, 100) && !s.chars().any(char::is_control),
        "BAD_QUERY",
        "关键词最多 100 字，不含敏感字段。",
    )?;
    Ok(s.trim())
}
fn key(v: &str) -> bool {
    (1..=96).contains(&v.len())
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
fn flag(v: &Value) -> Option<bool> {
    match string(v).as_str() {
        "0" | "false" => Some(false),
        "1" | "true" => Some(true),
        _ => None,
    }
}
fn body(res: Response) -> Result {
    if res.status != 200 {
        return Err(shape());
    }
    let v = res.json()?;
    require(
        truth(&v["result"]) && !v["data"].is_null(),
        "COMMUNITY_UNAVAILABLE",
        "平台未返回可读数据，当前账号可能需要在官方客户端完成验证。",
    )?;
    Ok(v["data"].clone())
}
fn nonempty(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
        _ => !matches!(
            string(value).as_str(),
            "" | "0" | "[]" | "{}" | "false" | "null"
        ),
    }
}
fn blocked(v: &Value, keys: &[&str]) -> bool {
    keys.iter().any(|k| nonempty(&v[*k]))
}
fn author(v: &Value) -> String {
    if blocked(v, &["isAnonymous", "anonymous"]) {
        return "匿名成员".into();
    }
    plain(
        &first(v, &["createrName", "creater_name", "creatorName"]),
        80,
    )
}
fn page_info(data: &Value, n: usize) -> (bool, String) {
    let next = string(&data["lastValue"]);
    let done = flag(&data["lastPage"]) == Some(true)
        || n == 0
        || int(&data["allCount"]).is_some_and(|v| v >= 0 && v <= n as i64);
    (!done && !next.is_empty(), next)
}
pub(crate) fn first_page() -> usize {
    1
}
fn page_number(page: usize) -> Result<()> {
    require(
        (1..=5).contains(&page),
        "BAD_PAGE",
        "请选择前五页内的记录。",
    )
}
#[derive(Serialize)]
struct Group {
    id: String,
    name: String,
    board: String,
    following: Option<bool>,
    post_limited: bool,
    reply_limited: bool,
    min_post: usize,
    min_reply: usize,
}
impl Group {
    fn decode(v: &Value) -> Result<Option<Self>> {
        if truth(&v["isFolder"])
            || blocked(
                v,
                &[
                    "courseTag",
                    "courseId",
                    "classId",
                    "clazzId",
                    "isCourseGroup",
                ],
            )
        {
            return Ok(None);
        }
        let gid = first(v, &["id", "circleId"]);
        let name = plain(&string(&v["name"]), 128);
        if !is_id(&gid) || gid == "0" || name.trim().is_empty() {
            return Err(shape());
        }
        let board = string(&v["bbsid"]);
        let restricted = blocked(v, &["isMirror", "mirrorConfig", "isDeleted", "deleted"]);
        let min = |s: &str| int(&v[s]).unwrap_or_default().clamp(0, 10_000) as usize;
        Ok(Some(Self {
            id: gid,
            name,
            board,
            following: flag(&v["attention"]),
            post_limited: restricted
                || blocked(
                    v,
                    &[
                        "lock_add",
                        "topicNeedAttachment",
                        "topicNeedCheck",
                        "prohibitTopicPasting",
                    ],
                ),
            reply_limited: restricted
                || blocked(
                    v,
                    &["onlyManagerReply", "replyNeedCheck", "prohibitReplyPasting"],
                ),
            min_post: min("leastTopicWord"),
            min_reply: min("replyInvitationWord"),
        }))
    }
    fn view(&self, user: &Client<'_>, v: &Value, joined: bool) -> Result {
        let mut data = json!({"id":self.id,"name":self.name,"description":plain(&string(&v["introduce"]),320),
            "member_count":int(&v["mem_count"]),"topic_count":int(&v["topic_Count"]),"source":if joined{"joined"}else{"discovery"},
            "can_open":joined&&key(&self.board)});
        if joined {
            data["revision"] = json!(fingerprint(&(&user.owner, self))?);
            data["following"] = json!(self.following);
        }
        Ok(data)
    }
    fn match_circle(&self, c: &Value) -> Result<()> {
        for field in ["id", "circleId"] {
            let actual = string(&c[field]);
            if !actual.is_empty() && actual != self.id {
                return Err(changed());
            }
        }
        let board = string(&c["bbsid"]);
        if !board.is_empty() && board != self.board {
            return Err(changed());
        }
        if blocked(
            c,
            &[
                "courseTag",
                "courseId",
                "classId",
                "clazzId",
                "isCourseGroup",
                "isMirror",
            ],
        ) {
            return Err(changed());
        }
        Ok(())
    }
    fn match_topic(&self, t: &Value) -> Result<()> {
        self.match_circle(&t["circle"])?;
        self.match_circle(&t["group"])?;
        if blocked(t, &["courseId", "classId", "clazzId"]) {
            return Err(changed());
        }
        let id = string(&t["circleId"]);
        let board = string(&t["bbsid"]);
        if (!id.is_empty() && id != self.id) || (!board.is_empty() && board != self.board) {
            return Err(changed());
        }
        Ok(())
    }
}

fn topics_of(data: &Value) -> Result<&[Value]> {
    data["list"].as_array().map(Vec::as_slice).ok_or_else(shape)
}
struct Topics {
    group: Group,
    raw: Value,
    can_post: bool,
    revision: String,
}
impl Topics {
    fn visible(&self, page: usize) -> Result {
        let rows = topics_of(&self.raw)?;
        let list=rows.iter().map(|r|json!({
            "id":string(&r["id"]),"title":plain(&string(&r["title"]),200),
            "author":author(r),"excerpt":plain(&first(r,&["content","text_content"]),300),
            "replies":int(&r["reply_count"]),"created":int(&r["create_time"]),"pinned":truth(&r["top"]),
            "locked":truth(&r["lock_reply"]),"media":blocked(r,&["attachment","content_imgs","isRtf"])
        })).collect::<Vec<_>>();
        let more = page_info(&self.raw, list.len()).0;
        Ok(
            json!({"group_id":self.group.id,"name":self.group.name,"revision":self.revision,"items":list,
            "can_post":self.can_post,"page":page,"next_page":(more&&page<5).then_some(page+1),
            "partial":more||nonempty(&self.raw["folder_list"]),"minimum":self.group.min_post}),
        )
    }
}
struct Thread {
    group: Group,
    topic_id: String,
    topic_key: String,
    view: Value,
}
fn topic_id_matches(row: &Value, id: &str) -> bool {
    ["topic_id", "topicId"]
        .into_iter()
        .all(|k| string(&row[k]).is_empty() || string(&row[k]) == id)
}

impl Client<'_> {
    fn joined_groups(&self) -> Result<Vec<(Group, Value)>> {
        let data = body(
            self.http
                .get(format!("{GROUP}/circle/myJoinCircles"))
                .query(&[("puid", self.who.uid.as_str()), ("maxW", MAX_W)])
                .single()
                .send()?,
        )?;
        let root = data.get("stainfo").unwrap_or(&data);
        let list = root
            .get("circleList")
            .or_else(|| root.get("list"))
            .unwrap_or(root)
            .as_array()
            .ok_or_else(shape)?;
        let mut rows: Vec<&Value> = list.iter().collect();
        if let Some(folders) = root.get("folderList").and_then(Value::as_array) {
            rows.extend(folders);
        }
        let mut seen = BTreeSet::new();
        let mut result = Vec::new();
        let mut total = 0;
        while let Some(item) = rows.pop() {
            total += 1;
            if total > 2000 {
                return Err(shape());
            }
            if truth(&item["isFolder"]) || (item["bbsid"].is_null() && item["list"].is_array()) {
                let children = item["list"].as_array().ok_or_else(shape)?;
                rows.extend(children);
                continue;
            }
            let Some(group) = Group::decode(item)? else {
                continue;
            };
            if !seen.insert(group.id.clone()) {
                return Err(shape());
            }
            result.push((group, item.clone()));
        }
        result.reverse();
        Ok(result)
    }
    fn require_group(&self, id: &str) -> Result<Group> {
        if !is_id(id) {
            return Err(bad());
        }
        self.joined_groups()?
            .into_iter()
            .find(|(r, _)| r.id == id)
            .map(|r| r.0)
            .ok_or_else(|| err("NOT_JOINED", "未在本人已加入的普通学习小组中找到该编号。"))
    }
    pub(crate) fn study_groups(&self, q: catalog::StudyGroups) -> Result {
        let kw = query(&q.query)?;
        let mut items = vec![];
        if q.discover {
            require(!kw.is_empty(), "BAD_QUERY", "查找平台小组时请输入关键词。")?;
            let page = q.page.to_string();
            let data = body(
                self.http
                    .get(format!("{GROUP}/circle/getCircleList"))
                    .query(&[
                        ("uid", self.who.uid.as_str()),
                        ("fid", &self.who.fid),
                        ("kw", kw),
                        ("order", "0"),
                        ("page", &page),
                        ("pageSize", SIZE),
                    ])
                    .single()
                    .send()?,
            )?;
            let list = data
                .as_array()
                .map(Vec::as_slice)
                .map(Ok)
                .unwrap_or_else(|| topics_of(&data))?;
            for item in list {
                if let Some(group) = Group::decode(item)? {
                    items.push(group.view(self, item, false)?)
                }
            }
            let more = flag(&data["lastPage"]) != Some(true) && list.len() >= 20;
            return Ok(
                json!({"items":items,"scope":"discovery","page":q.page,"next_page":(more&&q.page<5).then_some(q.page+1),"partial":more}),
            );
        }
        let keyword = kw.to_lowercase();
        for (group, v) in self.joined_groups()? {
            let d = group.view(self, &v, true)?;
            if keyword.is_empty()
                || group.name.to_lowercase().contains(&keyword)
                || string(&d["description"]).to_lowercase().contains(&keyword)
            {
                items.push(d);
            }
        }
        let count = items.len();
        let page = items
            .into_iter()
            .skip((q.page - 1) * 20)
            .take(20)
            .collect::<Vec<_>>();
        Ok(
            json!({"items":page,"scope":"joined","total":count,"page":q.page,
            "next_page":(q.page*20<count&&q.page<5).then_some(q.page+1),"partial":count>100}),
        )
    }

    fn topics_for(&self, id: &str, page: usize, kw: &str) -> Result<Topics> {
        page_number(page)?;
        let group = self.require_group(id)?;
        let kw = query(kw)?;
        require(
            key(&group.board),
            "COMMUNITY_BOARD",
            "此小组没有可核对的话题区，请在官方客户端查看。",
        )?;
        let mut cursor = String::new();
        let mut raw = Value::Null;
        let mut seen = BTreeSet::new();
        for index in 1..=page {
            raw = body(
                self.http
                    .post(format!("{GROUP}/topic/getTopicListWithPoff"))
                    .form(&[
                        ("bbsid", group.board.as_str()),
                        ("puid", &self.who.uid),
                        ("maxW", MAX_W),
                        ("kw", kw),
                        ("lastValue", &cursor),
                        ("pageSize", SIZE),
                        ("folderId", "0"),
                        ("order", "0"),
                    ])
                    .single()
                    .send()?,
            )?;
            group.match_circle(&raw["circle"])?;
            let rows = topics_of(&raw)?;
            for item in rows {
                group.match_topic(item)?;
                let id = string(&item["id"]);
                if !is_id(&id) || !seen.insert(id) {
                    return Err(shape());
                }
            }
            if index < page {
                let (more, next) = page_info(&raw, rows.len());
                if !more || cursor == next || next.len() > 512 {
                    return Err(changed());
                }
                cursor = next;
                self.pause(160);
            }
        }
        let policy = &raw["userAuth"]["operationAuth"];
        let scoped = first(&raw["circle"], &["id", "circleId"]) == group.id
            || string(&raw["circle"]["bbsid"]) == group.board;
        let can_post = scoped
            && !group.post_limited
            && flag(&policy["add"]) == Some(true)
            && !blocked(
                &raw["circle"],
                &[
                    "lock_add",
                    "topicNeedAttachment",
                    "topicNeedCheck",
                    "prohibitTopicPasting",
                ],
            );
        let revision = fingerprint(&(&self.owner, &group, can_post))?;
        Ok(Topics {
            group,
            raw,
            can_post,
            revision,
        })
    }
    pub(crate) fn group_topics(&self, q: catalog::GroupTopics) -> Result {
        self.topics_for(&q.group_id, q.page, &q.query)?
            .visible(q.page)
    }

    fn reply_list(&self, identifier: &str, key: &str, requested: usize) -> Result {
        let mut cursor = String::new();
        let mut aux = String::new();
        let mut data = Value::Null;
        let mut seen = BTreeSet::new();
        for index in 1..=requested {
            data = body(
                self.http
                    .post(format!("{GROUP}/invitation/getReplys2"))
                    .form(&[
                        ("puid", self.who.uid.as_str()),
                        ("uuid", key),
                        ("maxW", MAX_W),
                        ("lastValue", &cursor),
                        ("lastAuxValue", &aux),
                        ("order", "0"),
                    ])
                    .single()
                    .send()?,
            )?;
            let list = topics_of(&data)?;
            for item in list {
                let parent_key = first(item, &["topicUUID", "topicUuid"]);
                if !topic_id_matches(item, identifier)
                    || (!parent_key.is_empty() && parent_key != key)
                {
                    return Err(changed());
                }
                let id = first(item, &["id", "uuid"]);
                if !self::key(&id) || !seen.insert(id) {
                    return Err(shape());
                }
            }
            if index < requested {
                let (more, next) = page_info(&data, list.len());
                aux = string(&data["lastAuxValue"]);
                if !more || cursor == next || next.len() > 512 || aux.len() > 512 {
                    return Err(changed());
                }
                cursor = next;
                self.pause(160);
            }
        }
        Ok(data)
    }
    fn community_thread(
        &self,
        id: &str,
        topic: &str,
        page: usize,
        kw: &str,
        replies: usize,
    ) -> Result<Thread> {
        page_number(replies)?;
        if !is_id(topic) {
            return Err(bad());
        }
        let index = self.topics_for(id, page, kw)?;
        let group = index.group;
        let item = topics_of(&index.raw)?
            .iter()
            .find(|r| string(&r["id"]) == topic)
            .ok_or_else(changed)?;
        let post = body(
            self.http
                .post(format!("{GROUP}/topic/getTopic"))
                .form(&[
                    ("puid", self.who.uid.as_str()),
                    ("maxW", MAX_W),
                    ("topicId", topic),
                ])
                .single()
                .send()?,
        )?;
        group.match_topic(&post)?;
        let topic_key = string(&post["uuid"]);
        if !key(&topic_key)
            || string(&post["id"]) != topic
            || (!string(&item["uuid"]).is_empty() && item["uuid"] != topic_key)
        {
            return Err(changed());
        }
        let data = self.reply_list(topic, &topic_key, replies)?;
        let rows = topics_of(&data)?;
        let list=rows.iter().filter(|r|!truth(&r["isdelete"])).map(|r|json!({
            "author":author(r),"content":plain(&string(&r["content"]),3000),"created":int(&r["create_time"]),
            "mine":string(&r["createrPuid"])==self.who.uid,
            "media":blocked(r,&["img_data","attachment"])
        })).collect::<Vec<_>>();
        let auth = &post["userAuth"];
        let permission = [
            flag(&auth["replyAuth"]["add"]),
            flag(&auth["operationAuth"]["reply"]),
        ];
        let can_reply = !group.reply_limited
            && item["uuid"] == topic_key
            && permission.contains(&Some(true))
            && !permission.contains(&Some(false))
            && !blocked(item, &["lock_reply", "isdelete"])
            && !blocked(
                &post,
                &[
                    "lock_reply",
                    "isdelete",
                    "replyNeedCheck",
                    "prohibitReplyPasting",
                ],
            );
        let title = plain(&string(&post["title"]), 200);
        let content = plain(&first(&post, &["text_content", "content"]), 12_000);
        let revision = fingerprint(&(
            &self.owner,
            &group,
            topic,
            &topic_key,
            &post["title"],
            &post["text_content"],
            &post["content"],
            &post["attachment"],
            &post["img_data"],
            can_reply,
        ))?;
        let more = page_info(&data, rows.len()).0;
        let view = json!({"group_id":id,"name":group.name,"topic_id":topic,"title":title,"content":content,
            "author":author(&post),"media":blocked(&post,&["img_data","attachment","isRtf"]),
            "revision":revision,"replies":list,"can_reply":can_reply,"minimum":group.min_reply,
            "reply_page":replies,"next_page":(more&&replies<5).then_some(replies+1),"partial":more});
        Ok(Thread {
            group,
            topic_id: topic.into(),
            topic_key,
            view,
        })
    }
    pub(crate) fn group_topic(&self, q: catalog::GroupTopic) -> Result {
        Ok(self
            .community_thread(&q.group_id, &q.topic_id, q.page, &q.query, q.reply_page)?
            .view)
    }

    pub(crate) fn note_feed(&self, q: catalog::NoteFeed) -> Result {
        page_number(q.page)?;
        let kw = query(&q.query)?;
        let scope = match q.scope {
            Feed::Following => "attention",
            Feed::Mine => "me",
            Feed::All => "all",
        };
        let mut cursor = (String::new(), String::new());
        let mut result = Value::Null;
        let mut more = false;
        for page in 1..=q.page {
            let mut query = vec![
                ("puid", self.who.uid.as_str()),
                ("pageSize", SIZE),
                ("kw", kw),
                ("maxW", MAX_W),
                ("index_updateTime", &cursor.0),
                ("index_Id", &cursor.1),
            ];
            if matches!(q.scope, Feed::Following) {
                query.extend([("queryPrivate", "0"), ("unitPrivate", "0")])
            }
            result = body(
                self.http
                    .get(format!("{ACTIVITY}/getActivitys_{scope}"))
                    .query(&query)
                    .single()
                    .send()?,
            )?;
            let list = topics_of(&result)?;
            let next = (
                string(&result["index_updateTime"]),
                string(&result["index_Id"]),
            );
            more = !list.is_empty()
                && !next.0.is_empty()
                && !next.1.is_empty()
                && next != cursor
                && next.0.len() <= 128
                && next.1.len() <= 128;
            if page < q.page {
                if !more {
                    return Err(changed());
                }
                cursor = next;
                self.pause(160);
            }
        }
        let rows = topics_of(&result)?;
        let mut visible = vec![];
        for v in rows {
            if !v["note"].is_object() {
                continue;
            }
            let n = &v["note"];
            if blocked(n, &["delete", "isdelete"]) {
                continue;
            }
            let title = plain(&string(&n["title"]), 160);
            let content = plain(&first(n, &["textContent", "content"]), 5000);
            let media = blocked(
                n,
                &["attachment", "attachments", "imgs", "imgs_size", "isRtf"],
            );
            if !title.is_empty() || !content.is_empty() || media {
                visible.push(
                    json!({"author":author(n),"title":title,"content":content,"media":media,
                    "updated":int(&n["updateTime"]).or_else(||int(&n["createTime"])),
                    "replies":int(&n["reply_count"]),"likes":int(&n["praise_count"])}),
                )
            }
        }
        Ok(
            json!({"items":visible,"scope":q.scope,"page":q.page,"omitted":rows.len()-visible.len(),
            "partial":more,"next_page":(more&&q.page<5).then_some(q.page+1)}),
        )
    }
}
