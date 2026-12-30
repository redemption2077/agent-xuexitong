//! Classroom topic discussions. Resolve the course, activity and current editor on every pass.
//! No caller-supplied destination, author, session field or HTML is used for a post.
mod editor;
mod forum;
mod replies;
mod route;

use super::*;
use crate::{
    catalog::PrepareDiscussion,
    journal::{Preview, readback, receipt},
    net,
};
use editor::Editor;
use regex::Regex;
use replies::{Replies, Reply};
use route::{Route, Target, check_ids, check_scope, payload};
use std::sync::LazyLock;

const GROUP: &str = "https://groupweb.chaoxing.com";
struct Thread {
    target: Target,
    editor: Option<Editor>,
    data: Value,
    replies: Replies,
}

fn nonce() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| bad())?;
    bytes[6] = (bytes[6] & 15) | 64;
    bytes[8] = (bytes[8] & 63) | 128;
    let x = u128::from_be_bytes(bytes);
    let n = format!("{x:032x}");
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &n[..8],
        &n[8..12],
        &n[12..16],
        &n[16..20],
        &n[20..]
    ))
}
fn encode_content(text: &str) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    const COMPONENT: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'!')
        .remove(b'~')
        .remove(b'*')
        .remove(b'\'')
        .remove(b'(')
        .remove(b')');
    utf8_percent_encode(text, COMPONENT).to_string()
}
fn redact(s: &str) -> String {
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?i)\b(?:urlToken|puid|uid|cpi|bbsid|knowledgeEnc|stuenc|_uid)["']?\s*[:=]\s*\S+"#,
        )
        .unwrap()
    });
    PRIVATE.replace_all(s, "[敏感内容已省略]").into_owned()
}
fn comment_text(raw: &str) -> String {
    redact(&clean(&dom::plain(raw), 5000))
}
fn canonical(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn attachments(v: &Value) -> bool {
    ["attachment", "content_imgs", "contentImgs"]
        .iter()
        .any(|k| match &v[*k] {
            Value::String(s) => !matches!(s.trim(), "" | "[]" | "{}" | "null"),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
            _ => false,
        })
}
fn removed(v: &Value) -> bool {
    ["isdelete", "isDelete", "isDeleted", "deleted"]
        .iter()
        .any(|key| truth(&v[*key]))
}
fn flag(v: &Value) -> Option<bool> {
    match string(v).as_str() {
        "0" | "false" | "False" => Some(false),
        "1" | "true" | "True" => Some(true),
        _ => None,
    }
}
fn quote_info(value: &Value) -> Result<Value> {
    match value {
        Value::Null => Ok(Value::Null),
        Value::Object(_) => Ok(value.clone()),
        Value::String(s) if s.trim().is_empty() || s == "null" => Ok(Value::Null),
        Value::String(s) => serde_json::from_str::<Value>(s)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(unknown),
        _ => Err(unknown()),
    }
}

struct Policy {
    writable: bool,
    minimum: i64,
    deadline: Option<i64>,
    allow: Option<bool>,
}
impl Policy {
    fn resolve(
        c: &Course,
        aid: &str,
        topic: &Value,
        d: &Value,
        editor: Option<&Editor>,
    ) -> Result<Self> {
        let mut policy = Policy {
            writable: editor.is_some_and(|e| !e.token.is_empty()),
            minimum: 1,
            deadline: None,
            allow: None,
        };
        let mut unlocked = false;
        let web_topic = editor.map_or(&Value::Null, |e| &e.topic);
        let activity = editor.map_or(&Value::Null, |e| &e.activity);
        for source in [topic, d, web_topic, activity] {
            if source.is_null() {
                continue;
            }
            policy.writable &= !removed(source)
                && (source["activeStatus"].is_null() || int(&source["activeStatus"]) == Some(1));
            for key in ["lock_reply", "lockReply"] {
                if !source[key].is_null() {
                    unlocked = true;
                    policy.writable &= flag(&source[key]) == Some(false);
                }
            }
            let quote = quote_info(&source["quoteInfo"])?;
            if !quote.is_null() {
                check_scope(c, aid, &quote)?;
            }
            let setting = quote_info(&quote["replySetting"])?;
            for v in [source, &quote, &setting, &source["replySetting"]] {
                if !v["allowViewReply"].is_null() {
                    policy.allow = Some(
                        policy.allow.unwrap_or(true) && flag(&v["allowViewReply"]) == Some(true),
                    );
                }
                for key in ["replywordnum", "replyWordNum"] {
                    if !v[key].is_null() {
                        match int(&v[key]) {
                            Some(n) if n >= 0 => policy.minimum = policy.minimum.max(n),
                            _ => policy.writable = false,
                        }
                    }
                }
            }
            if !quote["deadline"].is_null() {
                match int(&quote["deadline"]) {
                    Some(0 | 1) => {} // No time limit or teacher-controlled end.
                    Some(ms) if ms > 1 => {
                        policy.deadline = Some(ms.min(policy.deadline.unwrap_or(ms)))
                    }
                    _ => policy.writable = false,
                }
            }
        }
        policy.writable &= unlocked && policy.minimum <= 3000;
        Ok(policy)
    }
}
impl Thread {
    fn view(mut self) -> Value {
        self.replies.show(&mut self.data);
        if !self.replies.own_complete {
            self.data["writable"] = json!(false);
        }
        self.data
    }

    fn validate(&self, revision: &str, parent: &str, message: &str) -> Result<Option<&Reply>> {
        match_revision(&self.data, revision)?;
        require(
            self.data["writable"] == true && self.editor.is_some(),
            "CLOSED",
            "讨论已关闭或暂时无法核实发布条件。",
        )?;
        require(
            self.replies.own_complete,
            "CHECK_PREVIOUS",
            "未能核实本人的全部发言，请先核对原讨论。",
        )?;
        plain_input(message, 3000)?;
        require(
            redact(message) == message && !dom::unescape(message).contains(['<', '>']),
            "INVALID_TEXT",
            "回复中不能包含账号或讨论表单字段。",
        )?;
        require(
            message.trim().chars().count() >= int(&self.data["minimum"]).unwrap_or(1) as usize,
            "TOO_SHORT",
            "回复未达到本次讨论的最低字数。",
        )?;
        require(
            !self.replies.duplicate(parent, message),
            "DUPLICATE",
            "已看到本人相同的发言。",
        )?;
        self.replies.parent(parent)
    }

    // A transport acknowledgement alone cannot verify a post. If a reply is returned, bind its
    // identity to the later independent readback and refuse conflicting metadata.
    fn receipt_id(
        &self,
        raw: &Value,
        c: &Course,
        uid: &str,
        parent: &str,
        uuid: &str,
    ) -> Result<String> {
        let reply = &raw["datas"]["reply"];
        if reply.is_null() {
            return Ok(String::new());
        }
        check_scope(c, &string(&self.data["activity"]), reply)?;
        check_ids(reply, &["bbsid", "bbsId"], &self.target.space)?;
        check_ids(reply, &["topicId", "topic_id"], &self.target.number)?;
        check_ids(reply, &["topicUUID", "topicUuid"], &self.target.key)?;
        check_ids(reply, &["createrPuid", "creatorPuid"], uid)?;
        check_ids(reply, &["uuid"], uuid)?;
        check_ids(
            reply,
            &["parent_id", "parentId"],
            if parent.is_empty() { "-1" } else { parent },
        )?;
        let key = first(reply, &["id", "replyId"]);
        id(&key)?;
        check_ids(reply, &["id", "replyId"], &key)?;
        Ok(key)
    }
}
impl Client<'_> {
    fn thread(&self, c: &Course, aid: &str, write: bool, include: bool) -> Result<Thread> {
        self.thread_with_images(c, aid, write, include)
            .map(|(thread, _)| thread)
    }
    pub(crate) fn discussion_image(
        &self,
        c: &Course,
        aid: &str,
        revision: &str,
        reference: &str,
    ) -> Result {
        let (thread, images) = self.thread_with_images(c, aid, false, false)?;
        match_revision(&thread.data, revision)?;
        let image = images
            .iter()
            .find(|img| img.r#ref == reference && img.downloadable)
            .ok_or_else(|| err("NO_IMAGE", "无法核对该讨论主题图。"))?;
        crate::polls::reencode_image(&self.http, &image.url)
    }
    fn thread_with_images(
        &self,
        c: &Course,
        aid: &str,
        write: bool,
        include: bool,
    ) -> Result<(Thread, Vec<crate::forms::Resource>)> {
        let row = self.typed_activity(c, aid, 5, write)?;
        let response = self
            .http
            .get(format!("{MOBILE}/v2/apis/discuss/getTopicDiscussInfo"))
            .query(&[("activeId", aid)])
            .single()
            .send()?;
        require(response.status == 200, "NO_TOPIC", "讨论入口发生跳转。")?;
        let raw = response.json()?;
        let d = payload(&raw)?;
        let route = Route::resolve(c, aid, d)?;
        let topic = route.topic(self)?;
        let target = Target::bind(&route, c, &row, d, &topic)?;
        let editor = target.editor(self, c, aid, route.v3)?;
        let policy = Policy::resolve(c, aid, &topic, d, editor.as_ref())?;
        let mut data = context(c, &row);
        data["title"] = json!(redact(&string(&data["title"])));
        data["topic"] = json!(comment_text(&string(&topic["title"])));
        data["content"] = json!(
            ["rtf_content", "text_content", "content"]
                .iter()
                .map(|k| comment_text(&string(&topic[*k])))
                .find(|s| !s.trim().is_empty())
                .unwrap_or_default()
        );
        let (mut images, missing) = crate::polls::topic_images(&topic);
        for (index, img) in images.iter_mut().enumerate() {
            img.name = format!("讨论主题图 {}", index + 1);
        }
        data["images"] = json!(images);
        data["unrendered_media"] =
            json!(missing || attachments(&json!({"attachment":topic["attachment"]})));
        data["has_attachment"] = json!(attachments(&topic) || !images.is_empty() || missing);
        data["minimum"] = json!(policy.minimum);
        data["ends"] = json!(
            policy
                .deadline
                .into_iter()
                .chain(int(&row["ends_at"]))
                .min()
        );
        let mut current = row.clone();
        current["ends_at"] = data["ends"].clone();
        data["writable"] = json!(check_open(&current).is_ok() && policy.writable);
        // Bind to this account session, the untruncated source and the attachment identity.
        // Reply counts and the temporary page field must not invalidate previews by themselves.
        data["revision"] = json!(fingerprint(&(
            &self.scope,
            &target.space,
            &target.key,
            &target.number,
            &data,
            policy.allow,
            &topic["title"],
            &topic["content"],
            &topic["text_content"],
            &topic["rtf_content"],
            &topic["attachment"],
            &topic["contentImgs"],
            &topic["content_imgs"]
        ))?);
        let count = int(&topic["myReplysCount"]).filter(|&n| n >= 0);
        let visible = policy.allow == Some(true) || count.is_some_and(|n| n > 0);
        let mut replies = Replies::load(self, c, aid, &target, include, visible, count)?;
        if policy.allow != Some(true) && replies.found() == 0 {
            // A stale aggregate count alone cannot unlock hidden posts.
            replies.hide_class();
        }
        data["participated"] = json!(if replies.found() > 0 {
            Some(true)
        } else {
            count.map(|n| n > 0)
        });
        Ok((
            Thread {
                target,
                editor,
                data,
                replies,
            },
            images,
        ))
    }
    pub(crate) fn discussion(&self, course: &str, aid: &str, include: bool) -> Result {
        Ok(self
            .thread(&self.course(course)?, aid, false, include)?
            .view())
    }

    pub(crate) fn prepare_discussion(&self, q: PrepareDiscussion) -> Result {
        let c = self.course(&q.course)?;
        let thread = self.thread(&c, &q.activity_id, true, !q.reply_id.is_empty())?;
        let parent = thread.validate(&q.revision, &q.reply_id, &q.message)?;
        let audience = if parent.is_none() {
            "回复讨论主题".to_string()
        } else {
            format!("公开回复同学 #{}", q.reply_id)
        };
        Preview {
            client:self,kind:"discussion",target:json!(["discussion",c.key,q.activity_id,q.reply_id]),
            label:label(&audience,&c,&thread.data),ttl:180,
            payload:json!({"course":c.key,"activity":q.activity_id,"parent":q.reply_id,
                "parent_hash":parent.map(|p|&p.fingerprint),"message":q.message,"revision":q.revision}),
            display:json!({"topic":thread.data["topic"],"visibility":"实名发言，课程讨论区可见",
                "reply_to":parent.map(|p|&p.view),"message":q.message})
        }.save()
    }

    pub(crate) fn commit_discussion(&self, b: &Value) -> Result {
        let c = self.course(&string(&b["course"]))?;
        let aid = string(&b["activity"]);
        let parent = string(&b["parent"]);
        let message = string(&b["message"]);
        let thread = self.thread(&c, &aid, true, !parent.is_empty())?;
        let recipient = thread.validate(&string(&b["revision"]), &parent, &message)?;
        require(
            json!(recipient.map(|p| &p.fingerprint)) == b["parent_hash"],
            "STALE",
            "被回复的发言或作者已经变化。",
        )?;
        self.send_discussion_reply(&c, &thread, &parent, &message, || {
            self.thread(&c, &aid, false, false)
        })
    }

    fn send_discussion_reply(
        &self,
        c: &Course,
        thread: &Thread,
        parent: &str,
        message: &str,
        reload: impl FnOnce() -> Result<Thread>,
    ) -> Result {
        let editor = thread.editor.as_ref().ok_or_else(unknown)?;
        let uuid = nonce()?;
        let body = [
            ("courseId", c.id.as_str()),
            ("classId", &c.class),
            ("replyId", if parent.is_empty() { "-1" } else { parent }),
            ("uuid", &uuid),
            ("topic_content", &encode_content(message)),
            ("urlToken", &editor.token),
            ("bbsid", &thread.target.space),
            ("anonymous", ""),
            ("files_url", ""),
            ("files_attr", ""),
        ];
        // The activity can expire during pagination, even after a fresh preview check.
        require(
            int(&thread.data["ends"]).is_none_or(|end| {
                time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000 < end as i128
            }),
            "CLOSED",
            "讨论已结束。",
        )?;
        self.begin_write()?;
        let response = self
            .http
            .post(format!(
                "{GROUP}/pc/invitation/{}/addReplys",
                thread.target.key
            ))
            .header("Referer", &editor.referer)
            .header("Origin", GROUP)
            .header("X-Requested-With", "XMLHttpRequest")
            .form(&body)
            .single()
            .send();
        let sent = response
            .as_ref()
            .ok()
            .filter(|r| r.status == 200)
            .and_then(|r| r.json().ok());
        let reply = receipt(response)?;
        if reply == "rejected" {
            return Ok(readback(reply, false));
        }
        let reply_id =
            thread.receipt_id(&sent.unwrap_or_default(), c, &self.who.uid, parent, &uuid)?;
        let after = reload()?;
        let verified = thread.target.key == after.target.key
            && thread.target.space == after.target.space
            && thread.target.number == after.target.number
            && after
                .replies
                .verified(&thread.replies, parent, message, &uuid, &reply_id);
        Ok(readback(reply, verified))
    }
}
#[cfg(test)]
mod tests;
