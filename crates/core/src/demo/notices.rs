//! In-memory inbox for offline tests. No simulated HTTP write endpoints.
use super::*;
use std::collections::BTreeSet;

const SAMPLE: &[u8] = b"Class sketch checklist\n1. Pencil\n2. Paper\n";
#[derive(Default)]
pub(super) struct Lab {
    state: Mutex<Inbox>,
}
#[derive(Default)]
struct Inbox {
    opened: BTreeSet<String>,
    acknowledged: bool,
    replies: Vec<Value>,
}

impl Lab {
    pub(super) fn list(&self, c: &Campus, req: &Request) -> Result<Stream> {
        let state = self.state.lock().map_err(|_| bad())?;
        let body = req.body().and_then(|b| b.as_bytes()).ok_or_else(bad)?;
        let marker = url::form_urlencoded::parse(body)
            .find(|(k, _)| k == "lastValue")
            .ok_or_else(bad)?
            .1;
        let today = crate::schedule::beijing().date();
        let read = |id: &str| if state.opened.contains(id) { "1" } else { "0" };
        let data = match marker.as_ref() {
            "" => json!({"lastPage":false,"lastGetId":"older-2","list":[
                {"id":901,"title":"写生课地点调整","isread":read("901"),"needConfirm":true,"isConfirmed":state.acknowledged,
                 "allowReply":true,"replyList":state.replies,
                 "content":if c.change.load(SeqCst){"写生课临时改在艺术楼 302。"}else{"本周写生课改在艺术楼 301，请自备水彩纸。"},
                 "createrName":"林老师","sendTime":format!("{today} 09:40"),
                 "attachment":[{"att_clouddisk":{"name":"写生材料清单.txt","size":SAMPLE.len(),
                     "downloadUrl":"https://pan-yz.cldisk.com/download/downloadFileV2?demo=notice"}}]},
                {"id":"902","title":"读书会选篇已发布","isread":read("902"),"content":"请在课程资料中查看讨论篇目。","createrName":"沈老师","sendTime":format!("{today} 08:30"),
                 "allowReply":false,"needConfirm":false,"attachment":[{"att_web":{"examOrWork":"work","title":"短篇小说读书札记","courseId":12,"clazzId":22,"examOrWorkId":82}}]}
            ]}),
            "older-2" => json!({"lastPage":true,"list":[
                {"id":903,"title":"期末复习提纲","isread":"1","content":"复习提纲已上传。","createrName":"陈老师","sendTime":format!("{today} 08:10"),"needConfirm":false,"allowReply":false}
            ]}),
            _ => return Err(bad()),
        };
        Ok(stream(json!({"status":true,"notices":data}).to_string()))
    }
    pub(super) fn file() -> Stream {
        let mut reply = stream(SAMPLE);
        reply
            .headers
            .insert("Content-Type", HeaderValue::from_static("text/plain"));
        reply
    }
    pub(super) fn step(&self, c: &Campus, input: &Value) -> Result {
        let id = string(&input["id"]);
        let action = string(&input["action"]);
        let message = string(&input["message"]);
        let mut state = self.state.lock().map_err(|_| bad())?;
        require(
            int(&input["uid"]) == Some(i64::from(c.uid))
                && matches!(id.as_str(), "901" | "902" | "903"),
            "BAD_TARGET",
            "未匹配演示通知。",
        )?;
        let saved = !c.unconfirmed.load(SeqCst);
        let result = match input["op"].as_str() {
            Some("list") => "ready",
            Some("open") => {
                if saved {
                    state.opened.insert(id.clone());
                }
                if action == "read" {
                    c.writes.fetch_add(1, SeqCst);
                }
                "opened"
            }
            Some("inspect") if id == "901" => "ready",
            Some("fill") if id == "901" && action == "reply" && !message.is_empty() => "filled",
            Some("send") if id == "901" => {
                c.writes.fetch_add(1, SeqCst);
                if saved {
                    if action == "receipt" {
                        state.acknowledged = true;
                    } else if action == "reply" && !message.is_empty() {
                        let reply_id = state.replies.len() + 700;
                        state.replies.push(json!({"replyId":reply_id,"puid":c.uid,"content":message,"sendTime":now()*1000}));
                    } else {
                        return Err(bad());
                    }
                }
                if c.timeout.load(SeqCst) {
                    return Err(err("NETWORK", "模拟网络中断。"));
                }
                "sent"
            }
            Some("observe") if action == "receipt" && state.acknowledged => "acknowledged",
            Some("observe")
                if action == "reply" && state.replies.iter().any(|r| r["content"] == message) =>
            {
                "replied"
            }
            _ => "manual",
        };
        Ok(json!({"result":result}))
    }
}
