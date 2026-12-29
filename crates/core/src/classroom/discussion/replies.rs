use super::*;
use std::collections::BTreeMap;

pub(super) struct Reply {
    pub view: Value,
    // Bind a preview to the author, original reply and attachments without displaying their IDs.
    pub fingerprint: String,
    body: String,
    uuid: String,
    explicit_parent: bool,
}

pub(super) struct Replies {
    pub rows: Vec<Reply>,
    pub complete: bool,
    pub visible: bool,
    pub own_complete: bool,
    seen: BTreeMap<String, String>,
}

const DISPLAY_LIMIT: usize = 100;
const READ_LIMIT: usize = 1000;

impl Replies {
    fn new(visible: bool) -> Self {
        Self {
            rows: Vec::new(),
            complete: true,
            visible,
            own_complete: false,
            seen: BTreeMap::new(),
        }
    }
    pub fn found(&self) -> usize {
        self.rows.iter().filter(|r| r.view["mine"] == true).count()
    }
    pub fn hide_class(&mut self) {
        self.visible = false;
        self.rows.retain(|r| r.view["mine"] == true);
    }
    pub fn show(&self, data: &mut Value) {
        data["class_visible"] = json!(self.visible);
        data["replies"] = json!(
            self.rows
                .iter()
                .take(DISPLAY_LIMIT)
                .map(|r| &r.view)
                .collect::<Vec<_>>()
        );
        data["replies_complete"] = json!(self.complete && self.rows.len() <= DISPLAY_LIMIT);
    }
    pub fn parent(&self, id: &str) -> Result<Option<&Reply>> {
        if id.is_empty() {
            return Ok(None);
        }
        crate::common::id(id)?;
        require(self.visible, "HIDDEN", "该讨论未开放查看其他回复。")?;
        self.rows
            .iter()
            .take(DISPLAY_LIMIT)
            .find(|r| {
                r.view["id"] == id && r.view["parent_id"].is_null() && r.view["mine"] == false
            })
            .map(Some)
            .ok_or_else(|| err("NO_REPLY", "没有找到该讨论中可直接回复的同学发言。"))
    }
    pub fn duplicate(&self, parent: &str, text: &str) -> bool {
        let msg = canonical(text);
        self.rows.iter().any(|r| {
            r.view["mine"] == true
                && string(&r.view["parent_id"]) == parent
                && (canonical(&string(&r.view["content"])) == msg || canonical(&r.body) == msg)
        })
    }

    // Readback is intentionally stricter than the duplicate check. Truncated or scrubbed display
    // strings, collapsed whitespace, old rows, attachments and other people's posts are not proof.
    pub fn verified(
        &self,
        prior: &Replies,
        parent: &str,
        text: &str,
        uuid: &str,
        reply_id: &str,
    ) -> bool {
        self.rows.iter().any(|r| {
            let key = string(&r.view["id"]);
            r.view["mine"] == true
                && r.explicit_parent
                && string(&r.view["parent_id"]) == parent
                && !prior.seen.contains_key(&key)
                && (reply_id.is_empty() || reply_id == key)
                && (r.uuid.is_empty() || r.uuid == uuid)
                && r.view["has_attachment"] == false
                && (r.body == text || dom::unescape(&r.body) == text)
        })
    }

    pub fn load(
        client: &Client<'_>,
        c: &Course,
        aid: &str,
        target: &Target,
        include: bool,
        visible: bool,
        count: Option<i64>,
    ) -> Result<Self> {
        let mut replies = Self::new(visible);
        let scope = ReplyScope {
            c,
            aid,
            target,
            uid: &client.who.uid,
            include: include && visible,
        };
        let mut args = BTreeMap::from([
            ("bbsid", target.space.clone()),
            ("uuid", target.key.clone()),
            ("tag", format!("classId{}", c.class)),
            ("order", "2".to_string()),
        ]);
        let mut cursors = BTreeSet::new();
        let mut last = false;
        let mut read_list = false;
        for page in 0..=8 {
            let pinned = page == 0;
            let method = if pinned {
                "getTopReplyList"
            } else {
                "getReplyList"
            };
            if page > 1 {
                client.pause(120);
            }
            let response = client
                .http
                .get(format!("{GROUP}/pc/invitation/{method}"))
                .query(&args)
                .single()
                .send();
            let raw = match response {
                Ok(page) if page.status == 200 => page.json()?,
                Err(e)
                    if e.code == "HTTP_ERROR"
                        && matches!(int(&e.details["status"]), Some(404 | 405)) =>
                {
                    replies.complete = false;
                    if pinned {
                        continue;
                    }
                    break;
                }
                Err(e) => return Err(e),
                _ => return Err(unknown()),
            };
            if !truth(&raw["status"]) {
                replies.complete = false;
                break;
            }
            check_scope(c, aid, &raw)?;
            let rows = raw["datas"].as_array().ok_or_else(unknown)?;
            for row in rows.iter().take(READ_LIMIT) {
                if replies.seen.len() >= READ_LIMIT {
                    replies.complete = false;
                    break;
                }
                scope.append(&mut replies, row, None)?;
            }
            replies.complete &= rows.len() <= READ_LIMIT;
            if pinned {
                continue;
            }
            read_list = true;
            last = truth(&raw["poff"]["lastPage"]);
            if last || rows.is_empty() || replies.seen.len() >= READ_LIMIT {
                break;
            }
            let cursor = string(&raw["poff"]["lastValue"]);
            let aux = string(&raw["poff"]["lastAuxValue"]);
            if cursor.is_empty()
                || cursor.len() + aux.len() > 2048
                || !cursors.insert((cursor.clone(), aux.clone()))
            {
                break;
            }
            args.insert("lastValue", cursor);
            if aux.is_empty() {
                args.remove("lastAuxValue");
            } else {
                args.insert("lastAuxValue", aux);
            }
        }
        replies.complete &= last;
        let found = replies.found() as i64;
        if count.is_some_and(|n| n > found) {
            replies.complete = false;
        }
        replies.own_complete = read_list && (replies.complete || count == Some(found));
        Ok(replies)
    }
}

struct ReplyScope<'a> {
    c: &'a Course,
    aid: &'a str,
    target: &'a Target,
    uid: &'a str,
    include: bool,
}
impl ReplyScope<'_> {
    fn append(&self, replies: &mut Replies, row: &Value, root: Option<&str>) -> Result<()> {
        check_scope(self.c, self.aid, row)?;
        let target = self.target;
        check_ids(row, &["bbsid", "bbsId"], &target.space)?;
        check_ids(row, &["topic_id", "topicId"], &target.number)?;
        check_ids(row, &["topicUUID", "topicUuid", "topic_uuid"], &target.key)?;
        if root.is_none() {
            require(
                !first(row, &["bbsid", "bbsId"]).is_empty()
                    && !first(row, &["topic_id", "topicId"]).is_empty(),
                "WRONG_ACTIVITY",
                "回复未关联当前讨论。",
            )?;
        }
        for k in ["tag", "tags"] {
            let tag = string(&row[k]);
            if tag.starts_with("classId") {
                require(
                    tag == format!("classId{}", self.c.class),
                    "WRONG_ACTIVITY",
                    "回复的班级不一致。",
                )?;
            }
        }
        if removed(row)
            || truth(&row["isHide"])
            || matches!(string(&row["visible"]).as_str(), "0" | "false")
        {
            return Ok(());
        }
        let key = first(row, &["id", "replyId"]);
        let author = first(row, &["createrPuid", "creatorPuid"]);
        check_ids(row, &["id", "replyId"], &key)?;
        check_ids(row, &["createrPuid", "creatorPuid"], &author)?;
        let parent = first(row, &["parent_id", "parentId"]);
        check_ids(row, &["parent_id", "parentId"], &parent)?;
        let explicit_parent = !parent.is_empty();
        let parent = match (root, parent.as_str()) {
            (None, "-1" | "0") => None,
            (Some(expected), "") => Some(expected),
            (_, v) if is_id(v) && v != "0" => Some(v),
            _ => return Err(unknown()),
        };
        require(
            is_id(&key) && key != "0" && Some(&*key) != parent,
            "WRONG_ACTIVITY",
            "未能确认回复层级。",
        )?;
        if let Some(expected) = root {
            check_ids(row, &["root_id", "rootId"], expected)?;
            require(
                parent == Some(expected) || first(row, &["root_id", "rootId"]) == expected,
                "WRONG_ACTIVITY",
                "二级回复指向其他发言。",
            )?;
        } else if parent.is_none() {
            require(
                matches!(first(row, &["root_id", "rootId"]).as_str(), "" | "-1" | "0"),
                "WRONG_ACTIVITY",
                "回复层级不一致。",
            )?;
        }
        let raw = string(&row["content"]);
        let uuid = string(&row["uuid"]);
        let identity = fingerprint(&(
            &key,
            &author,
            &uuid,
            parent,
            &raw,
            &row["attachment"],
            &row["content_imgs"],
            &row["create_time"],
        ))?;
        if let Some(prior) = replies.seen.insert(key.clone(), identity.clone()) {
            require(
                prior == identity,
                "CONFLICTING_REPLY",
                "同一回复出现了不同的内容或作者。",
            )?;
        } else if author == self.uid || self.include {
            let body = raw
                .replace("<br />", "\n")
                .replace("<br/>", "\n")
                .replace("<br>", "\n");
            replies.rows.push(Reply {
                view:json!({"id":key,"parent_id":parent,"mine":author==self.uid,"content":comment_text(&raw),
                    "has_attachment":attachments(row),"time":display_time(&row["create_time"])}),
                body,uuid,explicit_parent,fingerprint:identity,
            });
        }
        if root.is_none() && parent.is_none() {
            for k in ["second_data", "childReplys", "replys", "children"] {
                if let Some(children) = row[k].as_array() {
                    for child in children.iter().take(100) {
                        if replies.seen.len() >= READ_LIMIT {
                            replies.complete = false;
                            break;
                        }
                        self.append(replies, child, Some(&key))?;
                    }
                    replies.complete &= children.len() <= 100;
                }
            }
        }
        Ok(())
    }
}
