//! Student course forums are separate from teacher-led classroom topics.
//! Only use a topic obtained from the current student's scoped, fresh listing.
use super::*;
use crate::catalog::{
    CourseForum, ForumFollow, ForumTopic, PrepareForumDelete, PrepareForumLike, PrepareForumOpen,
    PrepareForumPost, PrepareForumReply,
};
use std::collections::BTreeMap;
use url::Url;

mod access;
mod actions;
mod detail;
mod list;
#[cfg(test)]
mod tests;

const FOLLOWS: &str = "forum-follows.json";
const TTL: i64 = 180;

fn valid_until(b: &Value) -> Result<()> {
    require(
        int(&b["deadline"]).is_some_and(|end| end > now()),
        "EXPIRED",
        "本次讨论预览已超时，请刷新后重新确认。",
    )
}

fn label_for(verb: &str, c: &Course, view: &Value) -> String {
    let short = view["topic_key"]
        .as_str()
        .and_then(|s| s.get(..10))
        .map(|s| format!(" · {s}"))
        .unwrap_or_default();
    format!(
        "{verb} · {} [{}] · {}{short}",
        clean(&c.name, 100),
        c.key,
        clean(&string(&view["title"]), 200)
    )
}
fn ok(v: &Value) -> Result<()> {
    require(
        truth(&v["status"])
            && ["result", "success"]
                .iter()
                .all(|k| v.get(*k).is_none_or(truth)),
        "FORUM_UNAVAILABLE",
        "平台没有返回可用的讨论内容。",
    )
}
fn valid(v: &str) -> bool {
    (1..=96).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn check_text(s: &str, limit: usize) -> Result<()> {
    plain_input(s, limit)?;
    require(
        s.trim() == s && redact(s) == s && !dom::unescape(s).contains(['<', '>']),
        "INVALID_TEXT",
        "请使用无首尾空白的纯文本，不含账号或表单参数。",
    )
}

struct Board {
    c: Course,
    space: String,
    entry: Url,
    secret: String,
    revision: String,
    period: [String; 2],
    last_visit: Option<i64>,
    learning: bool,
    rich: bool,
    can_post: bool,
    banned: bool,
    prohibit_reply: bool,
    post_reason: &'static str,
}
struct Topic {
    target: Target,
    author: String,
    view: Value,
    raw: Value,
    follow_key: String,
}
struct Listing {
    board: Board,
    folder: String,
    items: Vec<Topic>,
    folders: Vec<Value>,
    complete: bool,
    omitted: usize,
}
impl Listing {
    fn item(&self, key: &str) -> Result<&Topic> {
        self.items
            .iter()
            .find(|t| t.view["topic_key"] == key)
            .ok_or_else(|| {
                err(
                    "FORUM_TOPIC_MISSING",
                    "本课当前目录没有找到可见的对应话题，请重新读取。",
                )
            })
    }
}

impl Client<'_> {
    pub(crate) fn course_forum(&self, q: CourseForum) -> Result {
        if !q.query.is_empty() {
            check_text(&q.query, 120)?;
        }
        let list = Listing::load(self, &q.course, &q.folder)?;
        let search = q.query.to_lowercase();
        let rows = list
            .items
            .iter()
            .filter(|t| !q.mine || t.view["mine"] == true)
            .filter(|t| !q.following || t.view["following_local"] == true)
            .filter(|t| string(&t.view["title"]).to_lowercase().contains(&search))
            .map(|t| &t.view)
            .collect::<Vec<_>>();
        let end = q.offset.saturating_add(q.limit);
        let items = rows.iter().skip(q.offset).take(q.limit).collect::<Vec<_>>();
        let b = &list.board;
        let root = q.folder.is_empty();
        Ok(
            json!({"course":b.c,"items":items,"count":rows.len(),"folder":q.folder,
            "folders":list.folders,"complete":list.complete,"omitted":list.omitted,
            "next_offset":(end<rows.len()).then_some(end),"revision":b.revision,
            "can_post":b.can_post&&root,"post_reason":if root{b.post_reason}else{"新话题请从讨论区首页发布。"},
            "scope":"本班与全课可见的普通课程话题","follow_scope":"本机本账号",
            "note":"仅列本目录的课程话题。打开全文可能在平台留下阅读记录。"}),
        )
    }
    pub(crate) fn forum_topic(&self, q: ForumTopic) -> Result {
        let list = Listing::load(self, &q.course, &q.folder)?;
        let mut v = list.item(&q.topic_key)?.view.clone();
        v["course"] = json!(list.board.c);
        v["summary_only"] = json!(true);
        v["note"] = json!("仅展示讨论列表中的摘要。查看全文和回复需另行确认。");
        Ok(v)
    }
    pub(crate) fn forum_follow(&self, q: ForumFollow) -> Result {
        let list = Listing::load(self, &q.course, &q.folder)?;
        let item = list.item(&q.topic_key)?;
        match_revision(&item.view, &q.revision)?;
        let mut keys = self
            .app
            .paths
            .get::<BTreeSet<String>>(FOLLOWS)?
            .unwrap_or_default();
        if q.following {
            keys.insert(item.follow_key.clone());
        } else {
            keys.remove(&item.follow_key);
        }
        self.verify_generation()?;
        if keys.is_empty() {
            self.app.paths.remove(FOLLOWS)?;
        } else {
            self.app.paths.put(FOLLOWS, &keys)?;
        }
        Ok(
            json!({"topic_key":q.topic_key,"following_local":q.following,"local_only":true,
            "message":if q.following{"已加入本机关注，退出该账号会清除。"}else{"已取消本机关注。"}}),
        )
    }
}
