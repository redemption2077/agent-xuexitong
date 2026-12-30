//! Per-account offline transport for ordinary interest groups and note feeds.
use super::{Campus, Request, Stream, stream};
use crate::common::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Mutex, atomic::Ordering::SeqCst},
};

#[derive(Default)]
pub(super) struct Lab(Mutex<Forum>);
#[derive(Default)]
struct Forum {
    following: BTreeMap<String, bool>,
    posts: Vec<Value>,
    replies: Vec<Value>,
}

impl Lab {
    pub(super) fn exchange(&self, user: &Campus, req: &Request) -> Result<Stream> {
        let mut board = self.0.lock().map_err(|_| bad())?;
        let mut params: BTreeMap<_, _> = req.url().query_pairs().into_owned().collect();
        if let Some(v) = req.body().and_then(|b| b.as_bytes()) {
            params.extend(url::form_urlencoded::parse(v).into_owned());
        }
        let arg = |name: &str| params.get(name).map_or("", String::as_str);
        let id = user.uid.to_string();
        let key = format!("bookclub-{id}");
        let name = if user.change.load(SeqCst) {
            "读书会已调整"
        } else {
            "校园共读会"
        };
        let info = json!({"id":id,"name":name,"bbsid":key,"attention":board.following.get(&id).copied().unwrap_or(false),
            "mem_count":26,"topic_Count":1+board.posts.len(),"introduce":"每周选一篇散文，交流阅读和写作。",
            "lock_add":0,"onlyManagerReply":0,"leastTopicWord":2,"replyInvitationWord":2});
        let quiet = json!({"id":"888","name":"书画展讯","bbsid":"gallery","attention":board.following.get("888").copied().unwrap_or(true),"lock_add":1,"onlyManagerReply":1,
            "introduce":"展览通知，普通成员只读。"});
        let prompt = json!({"id":"7001","uuid":"club-topic-1","bbsid":key,"circleId":id,"createrName":"周同学","create_puid":"812",
            "title":"城市里最想记下的声音","content":"最近读到一段关于雨声的描写。你会怎样记录一个地方的声音？",
            "create_time":(now()-600)*1000,"reply_count":board.replies.len()+1,"lock_reply":0});
        if arg("puid") != id && arg("uid") != id {
            return Err(bad());
        }
        let path = req.url().path();
        let data = match (req.method().as_str(), path) {
            ("GET", "/apis/circle/myJoinCircles") => {
                if user.bad_feed.load(SeqCst) {
                    Value::Null
                } else {
                    json!([info,quiet,{"id":999,"name":"课程内部讨论","courseTag":{"courseId":"11"}}])
                }
            }
            ("GET", "/apis/circle/getCircleList") => {
                json!({"list":[{"id":"6611","name":"校园摄影社","introduce":"每周五分享校园摄影作品。"}],"lastPage":true})
            }
            ("POST", "/apis/topic/getTopicListWithPoff") => {
                if arg("bbsid") == "gallery" {
                    json!({"circle":quiet,"userAuth":{"operationAuth":{"add":0}},"list":[],"lastPage":true})
                } else {
                    require(arg("bbsid") == key, "NOT_JOINED", "不属于此模拟小组。")?;
                    let mut posts = board.posts.clone();
                    posts.push(prompt);
                    posts.retain(|v| {
                        string(&v["title"]).contains(arg("kw"))
                            || string(&v["content"]).contains(arg("kw"))
                    });
                    json!({"circle":info,"userAuth":{"operationAuth":{"add":1}},"list":posts,"lastPage":true})
                }
            }
            ("POST", "/apis/topic/getTopic") => {
                let mut v = if arg("topicId") == "7001" {
                    prompt
                } else {
                    board
                        .posts
                        .iter()
                        .find(|v| v["id"] == arg("topicId"))
                        .ok_or_else(unknown)?
                        .clone()
                };
                v["text_content"] = v["content"].clone();
                v["userAuth"] = json!({"replyAuth":{"add":1}});
                v
            }
            ("POST", "/apis/invitation/getReplys2") => {
                let mut rows = board
                    .replies
                    .iter()
                    .filter(|v| v["topicUUID"] == arg("uuid"))
                    .cloned()
                    .collect::<Vec<_>>();
                if arg("uuid") == "club-topic-1" {
                    rows.push(json!({"id":"9021","topic_id":"7001","uuid":"club-reply-1","content":"早晨图书馆门口的脚步声。",
                        "creater_name":"蒋同学","createrPuid":321,"create_time":(now()-260)*1000}));
                }
                json!({"list":rows,"lastPage":true})
            }
            ("GET", "/apis/cmem/attentionCircle")
            | ("POST", "/apis/topic/addTopic")
            | ("POST", "/apis/invitation/addReply") => {
                user.writes.fetch_add(1, SeqCst);
                let mut reply = json!({});
                if !user.unconfirmed.load(SeqCst) {
                    if path.ends_with("attentionCircle") {
                        require(
                            arg("circleId") == id || arg("circleId") == "888",
                            "BAD_GROUP",
                            "模拟小组不一致。",
                        )?;
                        board
                            .following
                            .insert(arg("circleId").to_owned(), arg("attention") == "1");
                    } else if path.ends_with("addTopic") {
                        require(
                            arg("bbsid") == key && !arg("uuid").is_empty(),
                            "BAD_GROUP",
                            "模拟发帖对象不一致。",
                        )?;
                        let post = (7010 + board.posts.len()).to_string();
                        board.posts.insert(0,json!({"id":post,"uuid":arg("uuid"),"circleId":id,
                            "bbsid":key,"title":arg("topicTitle"),"content":arg("topicContent"),"create_time":now()*1000,
                            "createrName":user.name,"create_puid":id,"lock_reply":0,"reply_count":0}));
                        reply["topicId"] = json!(post);
                    } else {
                        let topic = if arg("topicUUID") == "club-topic-1" {
                            "7001".into()
                        } else {
                            let row = board
                                .posts
                                .iter()
                                .find(|r| r["uuid"] == arg("topicUUID"))
                                .ok_or_else(unknown)?;
                            string(&row["id"])
                        };
                        let rid = (9030 + board.replies.len()).to_string();
                        board.replies.insert(0,json!({"id":rid,"uuid":arg("uuid"),"createrPuid":id,"creater_name":user.name,
                            "topicUUID":arg("topicUUID"),"topic_id":topic,"content":arg("content"),"create_time":now()*1000}));
                    }
                }
                if user.timeout.load(SeqCst) {
                    return Err(err("NETWORK", "模拟操作回执丢失。"));
                }
                reply
            }
            (
                "GET",
                "/apis/activity/getActivitys_attention"
                | "/apis/activity/getActivitys_me"
                | "/apis/activity/getActivitys_all",
            ) => {
                let own = path.ends_with("_me");
                let notes = vec![
                    json!({"note":{"title":if own{"我的读书清单"}else{"水彩日记"},
                    "content":"透过图书馆的窗，能看见树影的变化。","createrName":if own{user.name.as_str()}else{"叶同学"},
                    "reply_count":2,"praise_count":6,"updateTime":(now()-1800)*1000}}),
                    json!({"note":{"title":"纸上风景","content":"用冷暖色表现清晨的空气。",
                        "createrName":"许同学","updateTime":(now()-7200)*1000}}),
                ];
                let mut rows = notes
                    .into_iter()
                    .take(if own { 1 } else { 2 })
                    .filter(|n| {
                        string(&n["note"]["title"]).contains(arg("kw"))
                            || string(&n["note"]["content"]).contains(arg("kw"))
                    })
                    .collect::<Vec<_>>();
                rows.push(json!({"type":6,"topic":prompt}));
                json!({"list":rows})
            }
            _ => return Err(unknown()),
        };
        Ok(stream(json!({"result":1,"data":data}).to_string()))
    }
}
