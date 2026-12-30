use super::*;
use crate::journal::{Preview, readback};

const FOLLOW: &str = "community_follow";
const TOPIC: &str = "community_topic";
const REPLY: &str = "community_reply";

fn validate_message(s: &str, min: usize, max: usize) -> Result<()> {
    require(
        !s.trim().is_empty()
            && s == s.trim()
            && s == clean(s, max)
            && !s.contains(['<', '>', '\r'])
            && s.chars().count() >= min.max(1),
        "INVALID_TEXT",
        "请核对小组字数要求，使用纯文本，不含敏感链接或标签。",
    )
}
fn nonce() -> Result<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| err("ENTROPY", "无法分配话题请求标识。"))?;
    random[6] = (random[6] & 15) | 64;
    random[8] = (random[8] & 63) | 128;
    let v = format!("{:032x}", u128::from_be_bytes(random));
    Ok([&v[..8], &v[8..12], &v[12..16], &v[16..20], &v[20..]].join("-"))
}
fn same_body(a: &str, b: &str) -> bool {
    dom::unescape(a).replace("\r\n", "\n").trim() == b
}
fn valid_revision(expected: &str, actual: &str) -> Result<()> {
    if expected.is_empty() || actual != expected {
        return Err(changed());
    }
    Ok(())
}
fn ensure_new_reply(t: &Thread, message: &str) -> Result<()> {
    require(
        !t.view["replies"]
            .as_array()
            .ok_or_else(shape)?
            .iter()
            .any(|r| r["mine"] == true && r["content"] == message),
        "ALREADY_SENT",
        "近期已有本人的相同回复，请先核对。",
    )
}
impl Client<'_> {
    fn check_new_topic(&self, index: &Topics, title: &str, message: &str) -> Result<()> {
        require(
            !topics_of(&index.raw)?.iter().any(|r| {
                string(&r["title"]) == title
                    && same_body(&string(&r["content"]), message)
                    && first(r, &["create_puid", "createrPuid"]) == self.who.uid
            }),
            "ALREADY_SENT",
            "近期已有本人的相同话题，请先核对。",
        )
    }

    pub(crate) fn prepare_group_follow(&self, q: catalog::PrepareGroupFollow) -> Result {
        let group = self.require_group(&q.group_id)?;
        valid_revision(&q.revision, &fingerprint(&(&self.owner, &group))?)?;
        require(
            group.following == Some(!q.follow),
            "FOLLOW_STATE",
            "关注状态已变化或不可核对。",
        )?;
        let action = if q.follow {
            "关注学习小组"
        } else {
            "取消关注学习小组"
        };
        Preview {
            client: self,
            kind: FOLLOW,
            target: json!([FOLLOW, group.id]),
            label: format!("{action} · {} [{}]", group.name, group.id),
            payload: json!({"id":group.id,"revision":q.revision,"follow":q.follow}),
            display: json!({"group":group.name,"following":group.following,"follow":q.follow,
                "message":format!("{action}。不会加入或退出小组。")}),
            ttl: 120,
        }
        .save()
    }
    pub(crate) fn prepare_group_topic(&self, q: catalog::PrepareGroupTopic) -> Result {
        let index = self.topics_for(&q.group_id, 1, "")?;
        valid_revision(&q.revision, &index.revision)?;
        require(
            index.can_post,
            "OFFICIAL_REQUIRED",
            "小组没有明确授权普通文本发帖，或需要附件、审核等额外步骤。",
        )?;
        heading(&q.title)?;
        validate_message(&q.message, index.group.min_post, 3000)?;
        self.check_new_topic(&index, &q.title, &q.message)?;
        let g = index.group;
        Preview{
            client:self,kind:TOPIC,target:json!([TOPIC,g.id,q.title]),
            label:format!("公开发布学习小组话题 · {} [{}] · {}",g.name,g.id,q.title),
            payload:json!({"id":g.id,"revision":q.revision,"title":q.title,"message":q.message,"request":nonce()?}),
            display:json!({"group":g.name,"title":q.title,"message":q.message,
                "visibility":"以本人账号发布。小组成员及平台允许的其他读者可能看到这条话题。"}),
            ttl:120
        }.save()
    }
    pub(crate) fn prepare_group_reply(&self, q: catalog::PrepareGroupReply) -> Result {
        let t = self.community_thread(&q.group_id, &q.topic_id, q.page, &q.query, 1)?;
        valid_revision(&q.revision, &string(&t.view["revision"]))?;
        require(
            t.view["can_reply"] == true,
            "OFFICIAL_REQUIRED",
            "当前话题不允许普通回复，或未能核实发言权限。",
        )?;
        validate_message(&q.message, t.group.min_reply, 3000)?;
        ensure_new_reply(&t, &q.message)?;
        let label = format!(
            "公开回复学习小组话题 · {} [{}] · {} [{}]",
            t.group.name,
            t.group.id,
            string(&t.view["title"]),
            t.topic_id
        );
        Preview {
            client: self,
            kind: REPLY,
            target: json!([REPLY, t.group.id, t.topic_id]),
            label,
            payload: json!({"id":t.group.id,"revision":q.revision,"topic_id":t.topic_id,
                "page":q.page,"query":q.query,"message":q.message,"request":nonce()?}),
            display: json!({"group":t.group.name,"title":t.view["title"],"message":q.message,
                "visibility":"以本人账号公开回复主话题。可见范围由学习通和小组设置决定。"}),
            ttl: 120,
        }
        .save()
    }

    pub(crate) fn commit_community(&self, kind: &str, data: &Value) -> Result {
        let group_id = string(&data["id"]);
        let revision = string(&data["revision"]);
        let text = string(&data["message"]);
        let title = string(&data["title"]);
        let key = string(&data["request"]);
        let uid = self.who.uid.as_str();
        let mut topic_key = String::new();
        let topic_id = string(&data["topic_id"]);
        let plan = match kind {
            FOLLOW => {
                let group = self.require_group(&group_id)?;
                valid_revision(&revision, &fingerprint(&(&self.owner, &group))?)?;
                let follow = data["follow"].as_bool().ok_or_else(bad)?;
                if group.following != Some(!follow) {
                    return Err(changed());
                }
                self.http
                    .get(format!("{GROUP}/cmem/attentionCircle"))
                    .query(&[
                        ("circleId", group_id.as_str()),
                        ("uid", uid),
                        ("attention", if follow { "1" } else { "0" }),
                    ])
            }
            TOPIC => {
                let index = self.topics_for(&group_id, 1, "")?;
                valid_revision(&revision, &index.revision)?;
                if !index.can_post || !self::key(&key) {
                    return Err(changed());
                }
                heading(&title)?;
                validate_message(&text, index.group.min_post, 3000)?;
                self.check_new_topic(&index, &title, &text)?;
                self.http
                    .post(format!("{GROUP}/topic/addTopic"))
                    .query(&[
                        ("puid", uid),
                        ("uuid", &key),
                        ("bbsid", &index.group.board),
                        ("maxW", MAX_W),
                    ])
                    .form(&[
                        ("topicTitle", title.as_str()),
                        ("topicContent", text.as_str()),
                    ])
            }
            REPLY => {
                let page = data["page"].as_u64().ok_or_else(bad)? as usize;
                let thread =
                    self.community_thread(&group_id, &topic_id, page, &string(&data["query"]), 1)?;
                valid_revision(&revision, &string(&thread.view["revision"]))?;
                if thread.view["can_reply"] != true || !self::key(&key) {
                    return Err(changed());
                }
                validate_message(&text, thread.group.min_reply, 3000)?;
                ensure_new_reply(&thread, &text)?;
                topic_key = thread.topic_key;
                self.http
                    .post(format!("{GROUP}/invitation/addReply"))
                    .query(&[
                        ("puid", uid),
                        ("uuid", &key),
                        ("topicUUID", &topic_key),
                        ("maxW", MAX_W),
                        ("anonymous", "0"),
                    ])
                    .form(&[("content", &text)])
            }
            _ => return Err(bad()),
        };
        self.begin_write()?;
        let res = plan.single().send()?;
        if res.status != 200 {
            return Err(shape());
        }
        let ack = res.json()?;
        match flag(&ack["result"]) {
            Some(false) => return Ok(readback("rejected", false)),
            None => return Err(shape()),
            Some(true) => {}
        }
        self.pause(750);
        let verified = match kind {
            FOLLOW => {
                let after = self.require_group(&group_id)?;
                after.following == data["follow"].as_bool()
            }
            TOPIC => {
                let index = self.topics_for(&group_id, 1, "")?;
                let reported = string(&ack["data"]["topicId"]);
                topics_of(&index.raw)?.iter().any(|r| {
                    let actual = string(&r["uuid"]);
                    let same = actual == key
                        || (actual.is_empty() && is_id(&reported) && string(&r["id"]) == reported);
                    same && first(r, &["create_puid", "createrPuid"]) == uid
                        && dom::unescape(&string(&r["title"])) == title
                        && same_body(&first(r, &["content", "text_content"]), &text)
                })
            }
            REPLY => {
                let replies = self.reply_list(&topic_id, &topic_key, 1)?;
                topics_of(&replies)?.iter().any(|r| {
                    !truth(&r["isdelete"])
                        && r["uuid"] == key
                        && string(&r["createrPuid"]) == uid
                        && same_body(&string(&r["content"]), &text)
                })
            }
            _ => false,
        };
        Ok(readback("accepted", verified))
    }
}
fn heading(value: &str) -> Result<()> {
    validate_message(value, 1, 100)?;
    require(
        !value.contains('\n'),
        "INVALID_TEXT",
        "话题标题应为单行文字。",
    )
}
