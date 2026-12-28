//! Official Web IM only. Account tokens stay in the isolated service page.
//! Message fields based on XueQian17654 (MIT), see THIRD_PARTY.md.
use crate::{auth::Client, browser::Browser, catalog::Messages, common::*, journal::Preview};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use prost::Message;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    thread,
    time::Duration,
};

#[derive(Clone, PartialEq, Message)]
struct Envelope {
    #[prost(uint64, tag = "1")]
    id: u64,
    #[prost(uint64, tag = "4")]
    ts: u64,
    #[prost(message, optional, tag = "6")]
    body: Option<Body>,
}
#[derive(Clone, PartialEq, Message)]
struct Body {
    #[prost(message, optional, tag = "2")]
    sender: Option<Part>,
    #[prost(message, optional, tag = "4")]
    content: Option<Part>,
    #[prost(message, repeated, tag = "5")]
    extras: Vec<Extra>,
}
#[derive(Clone, PartialEq, Message)]
struct Part {
    #[prost(string, tag = "2")]
    value: String,
}
#[derive(Clone, PartialEq, Message)]
struct Extra {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(bytes, tag = "6")]
    value: Vec<u8>,
}
fn decode(encoded: &str, mine: &str) -> Option<Value> {
    if encoded.len() > 1_400_000 {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() > 1024 * 1024 {
        return None;
    }
    let msg = Envelope::decode(bytes.as_slice()).ok()?;
    if msg.id == 0 || msg.ts == 0 {
        return None;
    }
    let body = msg.body?;
    let sender = body.sender?.value;
    let text = body.content.unwrap_or_default().value;
    let mut cards = vec![];
    for extra in body
        .extras
        .iter()
        .take(64)
        .filter(|e| e.name == "attachment")
    {
        let Ok(v) = serde_json::from_slice::<Value>(&extra.value) else {
            continue;
        };
        let rows = if let Value::Array(a) = v { a } else { vec![v] };
        for row in rows.iter().take(30) {
            let mut card = json!({"type":"附件","title":""});
            for (key, name, label) in [
                ("att_chat_course", "课程活动", "title"),
                ("att_clouddisk", "文件", "name"),
                ("att_topic", "讨论", "content"),
                ("att_web", "网页", "title"),
            ] {
                if row[key].is_object() {
                    card = json!({"type":clean(row[key]["atypeName"].as_str().unwrap_or(name),48),"title":clean(&string(&row[key][label]),512)});
                    break;
                }
            }
            cards.push(card);
        }
    }
    Some(
        json!({"id":msg.id.to_string(),"ts":msg.ts,"sender_id":clean(&sender,128),"mine":sender==mine,"text":clean(&text,12000),"cards":cards,"non_text":text.is_empty()&&cards.is_empty()}),
    )
}
const LIST: &str = r#"()=>{
 if(location.origin!=='https://fe.chaoxing.com'||!location.pathname.startsWith('/front/webim/'))return null;
 const state=document.querySelector('#app,[data-v-app]')?.__vue_app__?.config?.globalProperties?.$pinia?.state?.value;
 const rows=state?.conversation?.conversations;
 if(!Array.isArray(rows))return null;
 return rows.map(c=>({id:String(c.id),name:String(c.name||''),group:c.isGroup!==false,
   latest:String(c.lastMessageId||''),timestamp:Number(c.lastMessageTimestamp)||0,unread:Number(c.unread)||0}));
}"#;
const HISTORY: &str = r#"async ({id,group,count})=>{
 if(location.origin!=='https://fe.chaoxing.com'||!location.pathname.startsWith('/front/webim/'))return null;
 const paths=performance.getEntriesByType('resource').map(e=>e.name).filter(s=>s.includes('.easemob.com/'));
 paths.sort((a,b)=>Number(b.includes('/messageroaming'))-Number(a.includes('/messageroaming')));
 const re=/^https:\/\/([a-z0-9.-]+\.easemob\.com)\/([\w-]+)\/([\w-]+)\/users?\/([\w-]{2,80})(?:\/|$)/i;
 const found=paths.map(s=>s.match(re)).find(Boolean);
 if(!found)return null;
 const [,host,org,app,me]=found;
 const url='https://'+host+'/'+org+'/'+app+'/users/'+me+'/messageroaming';
 const service=await fetch('https://learn.chaoxing.com/apis/user/getUserImToken?crossOrigin=true',
   {signal:AbortSignal.timeout(9000),redirect:'error',credentials:'include',headers:{Accept:'application/json, text/plain, */*'}});
 const token=(await service.json())?.msg?.hxToken;
 if(!token)return null;
 let empty=false;
 for(const queue of group?[id+'@conference.easemob.com',id]:[id,id+'@easemob.com']){
   const res=await fetch(url,{signal:AbortSignal.timeout(7000),redirect:'error',method:'POST',credentials:'omit',
      headers:{'content-type':'application/json',authorization:'Bearer '+token},body:JSON.stringify({queue,start:-1,pull_number:count,is_positive:false,msgType:'',end:-1,startTime:null,endTime:null,userId:null})});
   if(!res.ok)continue;
   const rows=(await res.json())?.data?.msgs;
   if(!Array.isArray(rows))continue;
   if(rows.length)return {me,records:rows.slice(0,count).map(x=>x.msg)};
   empty=true;
 }
 return empty?{me,records:[]}:null;
}"#;

const SELECT: &str = r#"({id,name})=>{
 if(location.origin!=='https://fe.chaoxing.com'||!location.pathname.startsWith('/front/webim/'))return false;
 const hits=[...document.querySelectorAll(['data-conversation-id','data-session-id','data-chat-id','data-id']
   .map(k=>'['+k+'="'+CSS.escape(id)+'"]').join(','))]
   .filter(n=>n.getClientRects().length && [n,...n.querySelectorAll('*')].some(el=>el.innerText?.trim()===name));
 if(hits.length!==1)return false;
 hits[0].click();return true;
}"#;
const EDIT: &str = r#"({id,message,commit})=>{
 if(location.origin!=='https://fe.chaoxing.com'||!location.pathname.startsWith('/front/webim/'))return false;
 const current=()=>{
   const a=document.querySelector('#app,[data-v-app]')?.__vue_app__?.config?.globalProperties?.$pinia?.state?.value?.conversation;
   const row=a?.currentConversation??a?.currentSession??a?.activeConversation;
   return String(row?.id??a?.currentConversationId??a?.activeConversationId??'');
 };
 if(current()!==id)return false;
 const visible=s=>[...document.querySelectorAll(s)].filter(n=>n.getClientRects().length);
 const boxes=visible('[contenteditable=true],textarea');
 const buttons=visible('button,[role=button]').filter(b=>b.innerText.trim()==='发送');
 if(boxes.length!==1||buttons.length!==1)return false;
 const el=boxes[0],text=()=>el.value??el.innerText;
 if(!commit){
   if(text().trim()!=='')return false;
   el.focus();
   if(el.tagName==='TEXTAREA')el.value=message;else el.textContent=message;
   el.dispatchEvent(new Event('input',{bubbles:true}));
   return text()===message && current()===id;
 }
 if(text()!==message||current()!==id||buttons[0].disabled)return false;
 buttons[0].click();return true;
}"#;
fn chat<'a>(rows: &'a [Value], key: &str) -> Result<&'a Value> {
    require(
        (1..=100).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
        "CHAT_MISSING",
        "会话编号不合法。",
    )?;
    let mut matched = rows.iter().filter(|c| c["id"] == key);
    let c = matched
        .next()
        .ok_or_else(|| err("CHAT_MISSING", "未找到目标会话。"))?;
    require(matched.next().is_none(), "CHAT_MISSING", "会话编号重复。")?;
    Ok(c)
}
fn label(rows: &[Value], c: &Value) -> Result<String> {
    require(
        !string(&c["name"]).trim().is_empty()
            && rows.iter().filter(|r| r["name"] == c["name"]).count() == 1,
        "AMBIGUOUS",
        "会话名缺失或不唯一。",
    )?;
    let name = format!(
        "{} · {} [{}]",
        if c["group"] == true {
            "群聊"
        } else {
            "私聊"
        },
        string(&c["name"]),
        string(&c["id"])
    );
    require(
        name == clean(&name, 256),
        "BAD_CHAT",
        "无法完整显示会话名称。",
    )?;
    Ok(name)
}
fn open(c: &Client<'_>, visible: bool) -> Result<(Browser, Vec<Value>)> {
    let mut b = Browser::authorized(c, visible)?;
    b.goto("https://fe.chaoxing.com/front/webim/index.html")?;
    for _ in 0..50 {
        let value = b.eval(LIST, Value::Null)?;
        if let Value::Array(r) = value
            && !r.is_empty()
        {
            return Ok((b, r));
        }
        thread::sleep(Duration::from_millis(400));
    }
    Err(err("IM_UNAVAILABLE", "未能识别官方网页会话列表。"))
}
fn history(b: &mut Browser, c: &Value, count: usize) -> Result<(Vec<Value>, usize)> {
    let result = b.eval(
        HISTORY,
        json!({"id":c["id"],"group":c["group"],"count":count}),
    )?;
    let me = result["me"]
        .as_str()
        .ok_or_else(|| err("IM_UNAVAILABLE", "未能确认官方消息服务。"))?;
    let raw = result["records"].as_array().ok_or_else(unknown)?;
    require(
        !raw.is_empty() || string(&c["latest"]).is_empty(),
        "NO_HISTORY",
        "未能获取会话历史。",
    )?;
    let mut unique = BTreeMap::new();
    let mut invalid = 0;
    for message in raw.iter().take(count) {
        if let Some(m) = message.as_str().and_then(|s| decode(s, me)) {
            unique.insert(string(&m["id"]), m);
        } else {
            invalid += 1;
        }
    }
    let mut rows: Vec<_> = unique.into_values().collect();
    rows.sort_by_key(|r| r["ts"].as_u64());
    Ok((rows, invalid))
}
impl Client<'_> {
    pub fn chats(&self, query: &str, unread: bool) -> Result {
        let (_browser, mut rows) = open(self, false)?;
        rows.retain(|v| {
            string(&v["name"])
                .to_lowercase()
                .contains(&query.to_lowercase())
                && (!unread || int(&v["unread"]).unwrap_or_default() > 0)
        });
        let total = rows.len();
        rows.truncate(200);
        Ok(json!({"items":rows,"total":total}))
    }
    pub fn messages(&self, q: Messages) -> Result {
        let (mut browser, rows) = open(self, false)?;
        let c = chat(&rows, &q.chat_id)?;
        let (mut messages, skipped) = history(&mut browser, c, q.limit)?;
        if !q.anchor.is_empty() {
            let i = messages
                .iter()
                .position(|r| r["id"] == q.anchor)
                .ok_or_else(|| err("NOT_FOUND", "本页未找到目标消息。"))?;
            messages.truncate(i + 1 + q.radius);
            messages.drain(..i.saturating_sub(q.radius));
        }
        let term = q.query.to_lowercase();
        messages.retain(|m| {
            format!(
                "{} {} {}",
                string(&m["text"]),
                string(&m["sender_id"]),
                m["cards"]
            )
            .to_lowercase()
            .contains(&term)
        });
        Ok(
            json!({"items":messages,"chat":c,"undecoded":skipped,"scope":"最近一页，不存储历史消息"}),
        )
    }
    pub fn prepare_message(&self, id: &str, message: &str) -> Result {
        require(
            !message.trim().is_empty()
                && !message.chars().any(char::is_control)
                && clean(message, 1500) == message,
            "BAD_MESSAGE",
            "请提供一条不含控制字符和敏感链接的纯文本消息。",
        )?;
        let (_browser, rows) = open(self, false)?;
        let title = label(&rows, chat(&rows, id)?)?;
        Preview {
            client: self,
            kind: "message",
            target: json!(["im", id]),
            label: title.clone(),
            ttl: 180,
            payload: json!({"chat_id":id,"label":title,"message":message}),
            display: json!({"chat":title,"message":message}),
        }
        .save()
    }
    pub fn commit_message(&self, body: &Value) -> Result {
        let (mut b, rows) = open(self, true)?;
        let key = string(&body["chat_id"]);
        let c = chat(&rows, &key)?;
        require(
            label(&rows, c)? == body["label"],
            "WRONG_CHAT",
            "会话名称或类型已改变。",
        )?;
        let (before, skipped) = history(&mut b, c, 20)?;
        require(skipped == 0, "IM_INCOMPLETE", "无法完整识别最近的消息。")?;
        require(
            b.eval(SELECT, c.clone())? == true,
            "CHAT_UI",
            "页面没有提供唯一会话编号。",
        )?;
        self.pause(650);
        let mut args = json!({"id":key,"message":body["message"],"commit":false});
        require(
            b.eval(EDIT, args.clone())? == true,
            "WRONG_CHAT",
            "无法确认活动会话或输入框内已有草稿。",
        )?;
        self.pause(150);
        self.begin_write()?;
        args["commit"] = json!(true);
        require(b.eval(EDIT, args)? == true, "CHAT_UI", "无法核实发送。")?;
        self.pause(1800);
        let (after, skipped) = history(&mut b, c, 25)?;
        let seen = before
            .iter()
            .map(|v| string(&v["id"]))
            .collect::<BTreeSet<_>>();
        let latest = before
            .iter()
            .filter_map(|v| v["ts"].as_u64())
            .max()
            .unwrap_or_default();
        let matches = after
            .iter()
            .filter(|m| {
                !seen.contains(&string(&m["id"]))
                    && m["mine"] == true
                    && m["text"] == body["message"]
                    && m["ts"].as_u64().is_some_and(|t| t >= latest)
            })
            .collect::<Vec<_>>();
        let verified = matches.len() == 1 && skipped == 0;
        let mut r = crate::journal::readback("uncertain", verified);
        if verified {
            r["message_id"] = matches[0]["id"].clone();
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire() {
        let m = Envelope {
            id: 6,
            ts: 1700000000123,
            body: Some(Body {
                sender: Some(Part {
                    value: "abc".into(),
                }),
                content: Some(Part {
                    value: "例题".into(),
                }),
                extras: vec![Extra {
                    name: "attachment".into(),
                    value: json!({"att_topic":{"content":"讨论"}})
                        .to_string()
                        .into_bytes(),
                }],
            }),
        };
        let v = decode(&STANDARD.encode(m.encode_to_vec()), "abc").unwrap();
        assert_eq!(v["mine"], true);
        assert_eq!(v["cards"][0]["title"], "讨论");
        for s in ["", "YQ==", "junk", "/////w=="] {
            assert!(decode(s, "").is_none());
        }
    }
    #[test]
    fn identity_conflict() {
        let rows = [
            json!({"name":"同名","id":"11"}),
            json!({"name":"同名","id":"12"}),
        ];
        assert!(label(&rows, chat(&rows, "11").unwrap()).is_err());
        assert!(chat(&rows, "99").is_err());
    }
    #[test]
    #[ignore = "Uses a local in-memory Chromium document without network"]
    fn edit_in_isolation() {
        let mut b = Browser::launch(false).unwrap();
        let html = r#"<main id="app"><div data-chat-id="77"><span>实验群</span></div><textarea></textarea><button onclick="window.sent=document.querySelector('textarea').value">发送</button></main>"#;
        b.eval("x=>{document.body.innerHTML=x;document.querySelector('#app').__vue_app__={config:{globalProperties:{$pinia:{state:{value:{conversation:{currentConversationId:'77',conversations:[{id:77,name:'实验群'}]}}}}}}}}",json!(html)).unwrap();
        let local = |s: &str| {
            s.replace("location.origin!=='https://fe.chaoxing.com'||!location.pathname.startsWith('/front/webim/')","location.href!=='about:blank'")
        };
        let rows = b.eval(&local(LIST), Value::Null).unwrap();
        assert_eq!(rows[0]["id"], "77");
        assert_eq!(b.eval(&local(SELECT), rows[0].clone()).unwrap(), true);
        let mut args = json!({"id":"77","message":"仅模拟","commit":false});
        assert_eq!(b.eval(&local(EDIT), args.clone()).unwrap(), true);
        assert_eq!(b.eval(&local(EDIT), args.clone()).unwrap(), false);
        assert_eq!(b.eval("()=>window.sent", Value::Null).unwrap(), Value::Null);
        args["commit"] = json!(true);
        assert_eq!(b.eval(&local(EDIT), args).unwrap(), true);
        assert_eq!(b.eval("()=>window.sent", Value::Null).unwrap(), "仅模拟");
    }
}
