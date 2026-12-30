//! A per-profile, in-memory forum. Validate the shape and scope of requests on the
//! synthetic transport so the UI cannot accidentally exercise a different endpoint.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Lab(Mutex<Option<State>>);
struct State {
    topics: Vec<Value>,
    replies: Vec<Value>,
    serial: i64,
    opened: i64,
}
fn row(
    id: i64,
    uuid: &str,
    author: u32,
    title: &str,
    content: &str,
    tag: &str,
    created: i64,
) -> Value {
    json!({"id":id,"uuid":uuid,"bbsid":"forum-11","create_puid":author,"createrName":"不应显示的姓名",
        "title":title,"content":content,"tags":tag,"topicType":0,"create_time":created,"topicReadTime":0,
        "reply_count":0,"isPraise":0,"praise_count":0,"lock_reply":0,"allowViewReply":1,
        "myReplysCount":0,"replywordnum":4,"topicReplyTime":0})
}
impl State {
    fn new(uid: u32) -> Self {
        let opened = now() * 1000;
        let mut first = row(
            410,
            "forum-color",
            301,
            "画面里怎样确定主色？",
            "观察光源和环境色，分享你自己的配色思路。",
            "courseId11",
            opened - 900_000,
        );
        first["top"] = json!(1);
        first["choice"] = json!(1);
        first["reply_count"] = json!(1);
        let mut mine = row(
            411,
            "forum-pencil",
            uid,
            "线稿与留白",
            "我试着让画面右上方留出一些空白。",
            "classId21",
            opened - 3_600_000,
        );
        mine["topicReadTime"] = json!(opened - 1_000);
        let mut folder = row(
            413,
            "forum-paper",
            303,
            "水彩纸怎么选？",
            "大家平时用什么纹理的纸？",
            "classId21",
            opened - 1_200_000,
        );
        folder["folder_uuid"] = json!("forum-materials");
        let mut class = row(
            414,
            "forum-in-class",
            305,
            "课堂专属",
            "这条属于课堂活动。",
            "classId21",
            opened - 600_000,
        );
        class["topicType"] = json!(10);
        let other = row(
            415,
            "forum-private",
            306,
            "其他班不可见",
            "其他班的私人正文。",
            "classId99",
            opened - 1000,
        );
        Self {
            opened,
            serial: 500,
            topics: vec![
                first,
                mine,
                row(
                    412,
                    "forum-light",
                    302,
                    "怎样画出透明的阴影？",
                    "我发现暗部有很多偏蓝的颜色。",
                    "classId21",
                    opened - 1_800_000,
                ),
                folder,
                class,
                other,
            ],
            replies: vec![
                json!({"bbsid":"forum-11","topic_id":410,"id":551,"parent_id":-1,"uuid":"forum-peer",
                "createrPuid":303,"content":"我会先观察天空和建筑的冷暖关系。","tags":"classId21","create_time":opened-500_000}),
            ],
        }
    }
}
fn check(v: bool) -> Result<()> {
    require(v, "DEMO_FORM", "讨论区演示请求不完整。")
}
fn page(obj: Value) -> Stream {
    stream(format!(
        "<script>window.obj={};</script>",
        obj.to_string().replace('<', "\\u003c")
    ))
}
fn decode(s: &str) -> Result<String> {
    percent_encoding::percent_decode_str(s)
        .decode_utf8()
        .map(|s| s.into_owned())
        .map_err(|_| bad())
}
pub(super) fn handles(req: &Request) -> bool {
    let url = req.url();
    url.path() == "/mooc2-ans/coursemanagev3/stu-base-info"
        || (url.host_str() == Some("groupweb.chaoxing.com")
            && (url.path().contains("/forum-")
                || url.path() == "/course/topic/topicList"
                || url
                    .query_pairs()
                    .any(|(k, v)| k == "bbsid" && v.starts_with("forum-"))
                || req
                    .headers()
                    .get("Referer")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v.contains("forum-"))))
}
impl Lab {
    pub(super) fn exchange(&self, wire: &Campus, req: &Request) -> Result<Stream> {
        let url = req.url();
        let path = url.path();
        let segments = path.split('/').collect::<Vec<_>>();
        let mut args = url.query_pairs().into_owned().collect::<BTreeMap<_, _>>();
        if let Some(body) = req.body().and_then(|b| b.as_bytes()) {
            args.extend(url::form_urlencoded::parse(body).into_owned());
        }
        let arg = |k: &str| args.get(k).map(String::as_str).unwrap_or_default();
        let post = req.method() == "POST";
        let mut guard = self.0.lock().map_err(|_| bad())?;
        let state = guard.get_or_insert_with(|| State::new(wire.uid));
        let mut did_write = false;
        let persist = !wire.unconfirmed.load(SeqCst);
        let author = if wire.classroom.other_user.load(SeqCst) {
            909
        } else {
            wire.uid
        };
        let banned = wire.classroom.close.load(SeqCst);
        let changed = wire.change.load(SeqCst);
        let response = match segments.as_slice() {
            ["", "mooc2-ans", "coursemanagev3", "stu-base-info"] => {
                let course = arg("courseId");
                let class = arg("clazzId");
                check(!post && is_id(course) && is_id(class) && arg("cpi") == "300")?;
                let link = format!(
                    "https://groupweb.chaoxing.com/course/topic/topicList?courseid={course}&clazzid={class}&ut=s&cpi=300&bbsid=forum-{course}&enc=demo-forum-private"
                );
                json!({"status":true,"navigationList":[{"children":[{"linkUrl":link}]}]})
            }
            ["", "course", "topic", "topicList"] => {
                check(!post && arg("ut") == "s" && arg("enc") == "demo-forum-private")?;
                return Ok(page(
                    json!({"courseId":arg("courseid"),"classId":arg("clazzid"),
                  "classTag":format!("classId{}",arg("clazzid")),"cpi":300,"authUser":{"puid":wire.uid},"isManager":0,
                  "circle":{"bbsid":arg("bbsid"),"sign_ban":banned,"prohibitTopicPasting":changed},
                  "canAddTopic":arg("courseid")=="11","showRichTextEidtor":1,"urlToken":"demo-forum-form",
                  "lastGetTopicListTime":state.opened-3_000_000}),
                ));
            }
            [
                "",
                "course",
                "topic",
                space,
                action @ ("getTopTopicList" | "getTopicList"),
            ] => {
                check(
                    post && (*space == format!("forum-{}", arg("courseId")))
                        && !arg("tags").is_empty(),
                )?;
                let top = *action == "getTopTopicList";
                let folder = arg("folder_uuid");
                let mut rows = vec![];
                let mut folders = vec![];
                if *space == "forum-11" {
                    check(arg("tags") == "classId0000001,classId21,courseId11")?;
                    if folder.is_empty() {
                        folders.push(json!({"folder_uuid":"forum-materials","ftag":"classId21","name":"画材交流"}));
                    }
                    for topic in &state.topics {
                        if top != truth(&topic["top"]) || string(&topic["folder_uuid"]) != folder {
                            continue;
                        }
                        let mut row = topic.clone();
                        if changed {
                            row["title"] = json!("内容发生变化");
                        }
                        rows.push(row);
                    }
                }
                let split = !top && rows.len() > 1;
                let more = split && arg("page") == "1";
                if more {
                    rows.truncate(1);
                } else if split {
                    check(
                        arg("page") == "2"
                            && arg("last_reply_time") == "987"
                            && arg("lastAuxValue") == "654",
                    )?;
                    rows.remove(0);
                }
                json!({"status":true,"datas":rows,"folder_list":folders,"poff":{"lastPage":!more&&!wire.classroom.partial.load(SeqCst),"lastValue":"987","lastAuxValue":"654"}})
            }
            [
                "",
                "course",
                "topic",
                "v3",
                "bbs",
                "forum-11",
                uuid,
                "replysList",
            ] => {
                check(
                    !post
                        && arg("courseId") == "11"
                        && arg("classId") == "21"
                        && arg("cpi") == "300"
                        && arg("ut") == "s",
                )?;
                let topic = state
                    .topics
                    .iter_mut()
                    .find(|t| t["uuid"] == *uuid)
                    .ok_or_else(unknown)?;
                topic["topicReadTime"] = json!(now() * 1000);
                return Ok(page(
                    json!({"user":{"puid":wire.uid},"course":{"courseId":11,"classId":21},
                    "topic":topic,"circle":{"bbsid":"forum-11","sign_ban":banned},"isManager":0,"urlToken":"demo-forum-reply"}),
                ));
            }
            ["", "course", "topic", uuid, "getTopic"] => {
                let topic = state
                    .topics
                    .iter()
                    .find(|t| t["uuid"] == *uuid)
                    .ok_or_else(unknown)?;
                json!({"status":true,"datas":topic})
            }
            [
                "",
                "pc",
                "invitation",
                action @ ("getTopReplyList" | "getReplyList"),
            ] => {
                check(!post && arg("bbsid") == "forum-11" && arg("tag") == "classId21")?;
                let topic = state
                    .topics
                    .iter()
                    .find(|t| t["uuid"] == arg("uuid"))
                    .ok_or_else(unknown)?;
                let rows = state
                    .replies
                    .iter()
                    .filter(|r| *action == "getReplyList" && r["topic_id"] == topic["id"])
                    .collect::<Vec<_>>();
                json!({"status":true,"datas":rows,"poff":{"lastPage":1}})
            }
            ["", "pc", "invitation", uuid, "addReplys"] => {
                check(
                    post && !banned
                        && arg("courseId") == "11"
                        && arg("classId") == "21"
                        && arg("bbsid") == "forum-11"
                        && arg("urlToken") == "demo-forum-reply"
                        && arg("uuid").len() == 36,
                )?;
                let message = decode(arg("topic_content"))?;
                let topic = state
                    .topics
                    .iter_mut()
                    .find(|t| t["uuid"] == *uuid)
                    .ok_or_else(unknown)?;
                did_write = true;
                state.serial += 1;
                let reply = json!({"bbsid":"forum-11","topic_id":topic["id"],"parent_id":arg("replyId"),
                    "id":state.serial,"uuid":arg("uuid"),"createrPuid":author,"content":message,"tags":"classId21","create_time":now()*1000});
                if persist {
                    topic["reply_count"] = json!(int(&topic["reply_count"]).unwrap_or(0) + 1);
                    topic["myReplysCount"] = json!(int(&topic["myReplysCount"]).unwrap_or(0) + 1);
                    topic["topicReplyTime"] = json!(now() * 1000);
                    state.replies.push(reply.clone());
                }
                json!({"status":true,"datas":{"reply":reply}})
            }
            ["", "pc", "topic", "forum-11", "addTopic"] => {
                check(
                    post && !banned
                        && !changed
                        && arg("urlToken") == "demo-forum-form"
                        && arg("tags") == "classId21"
                        && arg("courseId") == "11"
                        && arg("bbsid") == "forum-11"
                        && arg("uuid").len() == 36
                        && arg("folder_uuid").is_empty()
                        && arg("isRichText") == "1"
                        && arg("sendNoticeToStu") == "0"
                        && arg("anonymous").is_empty(),
                )?;
                did_write = true;
                state.serial += 1;
                let title = decode(arg("topicTitle"))?;
                let message = decode(arg("topicContent"))?;
                if persist {
                    state.topics.insert(
                        0,
                        row(
                            state.serial,
                            arg("uuid"),
                            author,
                            &title,
                            &message,
                            arg("tags"),
                            now() * 1000,
                        ),
                    );
                }
                json!({"status":true,"objs":{"uuid":arg("uuid")}})
            }
            [
                "",
                "pc",
                "praise",
                uuid,
                action @ ("addTopicPraise" | "cancelTopicPraise"),
            ] => {
                check(!post && !banned)?;
                let topic = state
                    .topics
                    .iter_mut()
                    .find(|t| t["uuid"] == *uuid)
                    .ok_or_else(unknown)?;
                let like = *action == "addTopicPraise";
                did_write = true;
                if persist {
                    topic["isPraise"] = json!(like);
                    topic["praise_count"] = json!(i64::from(like));
                }
                json!({"status":true,"datas":{"topicId":topic["id"]}})
            }
            ["", "pc", "topic", "forum-11", uuid, "deleteTopic"] => {
                check(
                    !post
                        && !banned
                        && !arg("_t").is_empty()
                        && state
                            .topics
                            .iter()
                            .any(|t| t["uuid"] == *uuid && t["create_puid"] == wire.uid),
                )?;
                did_write = true;
                if persist {
                    state.topics.retain(|t| t["uuid"] != *uuid);
                }
                json!({"status":true})
            }
            _ => return Err(bad()),
        };
        if did_write {
            wire.writes.fetch_add(1, SeqCst);
            if wire.timeout.load(SeqCst) {
                return Err(err("NETWORK", "演示响应超时。"));
            }
        }
        Ok(stream(response.to_string()))
    }
}
