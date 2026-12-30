//! Cross-platform IM. Queries stay in the Rust client. Sends and mark-read
//! actions use a separately authenticated, visible official Web IM window.
use crate::{
    auth::Client,
    catalog::{MessageSearch, Messages},
    common::*,
    storage::MIB,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

mod actions;
mod codec;
mod contacts;
pub(crate) mod demo;
mod media;
#[cfg(any(target_os = "ios", target_os = "android", test))]
pub(crate) mod native;
mod service;
mod social;
#[cfg(test)]
mod tests;
#[cfg(any(target_os = "android", target_os = "ios"))]
use actions::run_steps;
use service::{Hub, List};

#[cfg(any(target_os = "macos", target_os = "linux"))]
const OFFICIAL: &str = "https://fe.chaoxing.com/front/webim/index.html";
#[cfg(any(target_os = "macos", target_os = "linux"))]
const DRIVER: &str = include_str!("messages/official.js");

fn valid_id(id: &str) -> bool {
    (1..=100).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn chat<'a>(rows: &'a [Value], key: &str) -> Result<&'a Value> {
    require(valid_id(key), "CHAT_MISSING", "会话编号不合法。")?;
    let mut selected = rows.iter().filter(|v| v["id"] == key);
    let first = selected
        .next()
        .ok_or_else(|| err("CHAT_MISSING", "当前账号的列表中没有该会话。"))?;
    require(selected.next().is_none(), "IM_CONFLICT", "会话编号重复。")?;
    Ok(first)
}
fn validate_filter(term: &str, filter: &str) -> Result<()> {
    require(
        term == clean(term, 180)
            && matches!(
                filter,
                "" | "all" | "text" | "image" | "file" | "card" | "video" | "audio"
            ),
        "INVALID_INPUT",
        "关键词须在 180 字以内，类型支持 text、image、file、card、video 和 audio。",
    )
}

impl Client<'_> {
    pub(crate) fn chats(&self, query: &str, unread: bool, offset: usize, limit: usize) -> Result {
        validate_filter(query, "")?;
        let hub = Hub::new(self)?;
        let mut list = hub.sessions("")?;
        match hub.pins() {
            Ok(pins) => {
                for row in &mut list.rows {
                    row["pinned"] = json!(pins.contains_key(&string(&row["id"])));
                }
                list.rows
                    .sort_by_key(|r| pins.get(&string(&r["id"])).copied().unwrap_or(i64::MAX));
            }
            Err(e) if e.fatal() => return Err(e),
            Err(_) => {
                for row in &mut list.rows {
                    row["pinned"] = Value::Null;
                }
            }
        }
        let term = query.trim().to_lowercase();
        list.rows.retain(|r| {
            (!unread || int(&r["unread"]).is_some_and(|n| n > 0))
                && ["id", "name", "course_name"]
                    .iter()
                    .any(|key| string(&r[*key]).to_lowercase().contains(&term))
        });
        let total = list.rows.len();
        let items = list
            .rows
            .into_iter()
            .skip(offset)
            .take(limit)
            .collect::<Vec<_>>();
        let next = offset.saturating_add(items.len());
        Ok(
            json!({"items":items,"total":total,"next_offset":(next<total).then_some(next),
            "skipped":list.skipped,"complete":list.complete&&next>=total&&offset==0,"list_complete":list.complete}),
        )
    }
    pub(crate) fn messages(&self, q: Messages) -> Result {
        validate_filter(&q.query, &q.filter)?;
        let hub = Hub::new(self)?;
        let list = hub.sessions(&q.chat_id)?;
        let target = chat(&list.rows, &q.chat_id)?;
        let mut page = hub.history(target, q.limit, q.before)?;
        // A full source page may have older messages even when no item matches
        // the requested keyword. A short page can still carry a next_before.
        let page_full = page.messages.len() >= q.limit;
        if !q.anchor.is_empty() {
            let index = page
                .messages
                .iter()
                .position(|r| r.data["id"] == q.anchor)
                .ok_or_else(|| err("NOT_FOUND", "本页未找到指定消息，请核对会话与时间。"))?;
            page.messages.truncate(index + q.radius + 1);
            page.messages.drain(..index.saturating_sub(q.radius));
        }
        let items = page
            .messages
            .into_iter()
            .map(|m| m.data)
            .filter(|m| codec::matches(m, q.query.trim(), &q.filter))
            .collect::<Vec<_>>();
        Ok(
            json!({"chat":target,"items":items,"undecoded":page.skipped,"next_before":page.next_before,
            "before":q.before,"page_full":page_full,"scope":"仅查询当前页，page_full 表示筛选前已达到页长，可能还有更早的消息。未主动清除未读数，不在本机存储聊天历史。"}),
        )
    }
    pub(crate) fn message_search(&self, q: MessageSearch) -> Result {
        let query = q.query.trim();
        validate_filter(query, &q.filter)?;
        require(
            !query.is_empty() && q.chat_ids.len() <= 10,
            "INVALID_INPUT",
            "请输入关键词，一次最多选择 10 个会话。",
        )?;
        let hub = Hub::new(self)?;
        let list = hub.sessions("")?;
        let selected = if q.chat_ids.is_empty() {
            list.rows.iter().collect::<Vec<_>>()
        } else {
            let mut seen = BTreeSet::new();
            let mut selected = vec![];
            for id in &q.chat_ids {
                require(seen.insert(id), "INVALID_INPUT", "会话重复。")?;
                selected.push(chat(&list.rows, id)?);
            }
            selected
        };
        let mut items = vec![];
        let mut errors = vec![];
        let mut scanned = 0;
        let mut skipped = 0;
        let mut truncated = false;
        let mut full_pages = 0;
        for row in selected.iter().skip(q.offset).take(5) {
            if scanned > 0 {
                self.pause(140);
            }
            scanned += 1;
            match hub.history(row, q.limit, q.before) {
                Ok(page) => {
                    skipped += page.skipped;
                    full_pages += usize::from(page.messages.len() >= q.limit);
                    for msg in page
                        .messages
                        .into_iter()
                        .rev()
                        .filter(|v| codec::matches(&v.data, query, &q.filter))
                    {
                        if items.len() >= 60 {
                            truncated = true;
                            break;
                        }
                        items.push(json!({"chat":row,"message":msg.data}));
                    }
                }
                Err(e) if e.fatal() || e.code == "IM_AUTH" => return Err(e),
                Err(e) => errors.push(json!({"chat_id":row["id"],"reason":e.code})),
            }
        }
        items.sort_by_key(|v| std::cmp::Reverse(v["message"]["ts"].as_u64()));
        let next = q.offset.saturating_add(scanned);
        Ok(
            json!({"items":items,"scanned":scanned,"total_chats":selected.len(),"errors":errors,
            "next_offset":(next<selected.len()).then_some(next),"undecoded":skipped,
            "truncated":truncated,"list_complete":list.complete,"full_pages":full_pages,
            "scope":"每批最多 5 个会话，每个会话仅搜索指定时间之前的一页，最多返回 60 条匹配。full_pages 是筛选前已达页长的会话数，可能还有更早的消息。"}),
        )
    }
    pub(crate) fn message_receipt(&self, id: &str, message: &str, before: u64) -> Result {
        let hub = Hub::new(self)?;
        let list = hub.sessions(id)?;
        let target = chat(&list.rows, id)?;
        let history = hub.history(target, 100, before)?;
        let found = history
            .messages
            .iter()
            .find(|m| m.data["id"] == message)
            .ok_or_else(|| err("NOT_FOUND", "该页未找到指定消息，无法确认平台记录。"))?;
        Ok(
            json!({"chat_id":id,"message_id":message,"mine":found.data["mine"],"ts":found.data["ts"],
            "recorded":true,"delivered":null,"recipient_read":null,
            "notice":"已从本次会话历史读取该消息。当前没有可靠的对方送达或已读凭据。"}),
        )
    }
    pub(crate) fn chat_group(&self, id: &str, page: usize, query: &str) -> Result {
        validate_filter(query, "")?;
        let hub = Hub::new(self)?;
        let groups = hub.groups()?;
        hub.members(chat(&groups.rows, id)?, page, query)
    }
}
