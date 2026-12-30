//! Decode only the bounded public subset of a single, scoped IM page.
//! Per-attachment download material remains private to this module's caller.
use super::*;
use crate::net::im::media_url;
use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub(super) struct Envelope {
    #[prost(uint64, tag = "1")]
    pub id: u64,
    #[prost(bytes, tag = "2")]
    pub from: Vec<u8>,
    #[prost(bytes, tag = "3")]
    pub to: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub ts: u64,
    #[prost(message, optional, tag = "6")]
    pub body: Option<Body>,
}
#[derive(Clone, PartialEq, Message)]
pub(super) struct Body {
    #[prost(message, optional, tag = "2")]
    pub sender: Option<Peer>,
    #[prost(message, optional, tag = "3")]
    pub receiver: Option<Peer>,
    #[prost(message, repeated, tag = "4")]
    pub parts: Vec<Part>,
    #[prost(message, repeated, tag = "5")]
    pub extras: Vec<Extra>,
}
#[derive(Clone, PartialEq, Message)]
pub(super) struct Peer {
    #[prost(string, tag = "2")]
    pub id: String,
    #[prost(string, tag = "3")]
    pub domain: String,
}
#[derive(Clone, PartialEq, Message)]
pub(super) struct Part {
    #[prost(uint32, tag = "1")]
    pub kind: u32,
    #[prost(string, tag = "2")]
    pub text: String,
    #[prost(string, tag = "6")]
    pub name: String,
    #[prost(string, tag = "7")]
    pub address: String,
    #[prost(string, tag = "8")]
    pub secret: String,
    #[prost(uint64, tag = "9")]
    pub size: u64,
}
#[derive(Clone, PartialEq, Message)]
pub(super) struct Extra {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(bytes, tag = "6")]
    pub value: Vec<u8>,
}
pub(super) struct Attachment {
    pub key: String,
    pub part: Part,
    pub filename: String,
}
pub(super) struct Record {
    pub data: Value,
    pub assets: Vec<Attachment>,
    pub own_receipt: bool,
    pub raw_text: String,
}
fn peer(raw: &[u8], nested: Option<&Peer>) -> Option<String> {
    let primary = if raw.is_empty() {
        String::new()
    } else {
        Peer::decode(raw)
            .ok()
            .map(|p| p.id)
            .or_else(|| String::from_utf8(raw.to_vec()).ok())?
    };
    let second = nested.map(|p| p.id.as_str()).unwrap_or_default();
    if !primary.is_empty() && !second.is_empty() && primary != second {
        return None;
    }
    let id = if primary.is_empty() {
        second.to_owned()
    } else {
        primary
    };
    (id.is_empty() || valid_id(&id)).then_some(id)
}
fn cards(extras: &[Extra], binding: &str) -> Vec<Value> {
    let mut cards = vec![];
    for extra in extras.iter().filter(|v| v.name == "attachment").take(30) {
        let Ok(raw) = serde_json::from_slice::<Value>(&extra.value) else {
            continue;
        };
        let list = raw
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(&raw));
        for v in list {
            if cards.len() >= 30 {
                break;
            }
            let mut card = json!({"type":"附件","title":""});
            for (key, title, fields) in [
                ("att_chat_course", "课程活动", ["title", "activeTitle"]),
                ("att_clouddisk", "云盘文件", ["name", "title"]),
                ("att_topic", "讨论", ["content", "title"]),
                ("att_micro_course", "速课", ["title", "name"]),
                ("att_web", "网页", ["title", "name"]),
                ("att_note", "笔记", ["title", "content"]),
            ] {
                if v[key].is_object() {
                    card = json!({"type":clean(v[key]["atypeName"].as_str().unwrap_or(title),48),
                        "title":clean(&crate::dom::plain(&first(&v[key],&fields)),512)});
                    // A plain text link, a compound card with conflicting destinations,
                    // or an arbitrary embedded web URL never becomes a launch action.
                    if matches!(key, "att_web" | "att_micro_course")
                        && v.as_object().is_some_and(|obj| {
                            obj.iter()
                                .filter(|(k, v)| k.starts_with("att_") && v.is_object())
                                .count()
                                == 1
                        })
                        && let Some((route, url)) = v[key]["url"]
                            .as_str()
                            .and_then(crate::liveclass::shared_url)
                        && let Ok(reference) = fingerprint(&(
                            "shared-lesson",
                            binding,
                            cards.len(),
                            key,
                            route,
                            url.as_str(),
                        ))
                    {
                        let name = crate::liveclass::lesson_kind(route);
                        card["type"] = json!(name);
                        card["lesson_type"] = json!(name);
                        card["lesson_ref"] = json!(reference);
                        card["_lesson_entry"] = json!(url.as_str());
                        if string(&card["title"]).contains("chaoxing.com") {
                            card["title"] = json!(name);
                        }
                    }
                    break;
                }
            }
            cards.push(card);
        }
    }
    cards
}
pub(super) fn decode(raw: &str, scope: &str, me: &str, chat: &Value) -> Option<Record> {
    if raw.len() > 1_400_000 {
        return None;
    }
    let bytes = STANDARD.decode(raw).ok()?;
    if bytes.len() > 1024 * 1024 {
        return None;
    }
    let envelope = Envelope::decode(bytes.as_slice()).ok()?;
    if envelope.id == 0 || envelope.ts == 0 {
        return None;
    }
    let body = envelope.body?;
    if body.parts.len() > 32 || body.extras.len() > 96 {
        return None;
    }
    let sender = peer(&envelope.from, body.sender.as_ref())?;
    let receiver = peer(&envelope.to, body.receiver.as_ref())?;
    let mine = sender == me;
    let group = chat["group"] == true;
    let destination = if group || mine {
        chat["id"].as_str()?
    } else {
        me
    };
    if sender.is_empty()
        || (!group && !mine && sender != chat["id"])
        || (!receiver.is_empty() && receiver != destination)
    {
        return None;
    }
    let id = envelope.id.to_string();
    let mut texts = Vec::new();
    let mut media = Vec::new();
    let mut assets = Vec::new();
    let cards = if body.extras.iter().any(|v| v.name == "attachment") {
        let binding =
            fingerprint(&(scope, &chat["id"], &chat["group"], &id, digest(&bytes))).ok()?;
        cards(&body.extras, &binding)
    } else {
        vec![]
    };
    let mut reply_to = None;
    for attr in body.extras.iter().filter(|v| v.name == "msgQuote") {
        let object = serde_json::from_slice::<Value>(&attr.value).ok()?;
        let quoted = string(&object["msgID"]);
        if !is_id(&quoted) || reply_to.replace(quoted).is_some() {
            return None;
        }
    }
    let mut kind = if cards.is_empty() { "text" } else { "card" };
    let mut own_receipt = mine && !receiver.is_empty() && cards.is_empty() && body.parts.len() == 1;
    for (i, part) in body.parts.into_iter().enumerate() {
        if part.kind == 0 {
            texts.push(part.text);
            continue;
        }
        let media_kind = match part.kind {
            1 => "image",
            2 => "video",
            4 => "audio",
            5 => "file",
            3 => {
                kind = "location";
                own_receipt = false;
                continue;
            }
            6 => {
                kind = "system";
                own_receipt = false;
                continue;
            }
            _ => {
                kind = "other";
                own_receipt = false;
                continue;
            }
        };
        kind = media_kind;
        let filename = clean(&part.name, 200);
        let key = media_url(&part.address)
            .then(|| fingerprint(&(scope, &chat["id"], &id, i, digest(&bytes))).ok())
            .flatten();
        media.push(
            json!({"kind":media_kind,"name":filename,"bytes":(part.size>0).then_some(part.size),
            "downloadable":key.is_some(),"ref":key}),
        );
        if let Some(key) = key {
            assets.push(Attachment {
                key,
                part,
                filename,
            });
        }
    }
    let raw_text = texts.join("\n");
    if raw_text.is_empty() && kind == "text" {
        kind = "other";
        own_receipt = false;
    }
    let data = json!({"id":id,"ts":envelope.ts,"sender_id":sender,"mine":mine,"text":clean(&raw_text,12000),
        "kind":kind,"cards":cards,"reply_to":reply_to,"media":media,"non_text":raw_text.is_empty() && cards.is_empty()});
    Some(Record {
        data,
        assets,
        own_receipt,
        raw_text,
    })
}
pub(super) struct History {
    pub messages: Vec<Record>,
    pub skipped: usize,
    pub next_before: Option<u64>,
}
impl History {
    pub fn parse(
        raw: &[Value],
        scope: &str,
        me: &str,
        chat: &Value,
        limit: usize,
        before: u64,
    ) -> Result<Self> {
        let mut seen = BTreeMap::new();
        let mut skipped = 0;
        let mut records = Vec::new();
        for item in raw.iter().take(500) {
            if let Some(encoded) = item["msg"].as_str()
                && let Some(record) = decode(encoded, scope, me, chat)
            {
                let stamp = record.data["ts"].as_u64().ok_or_else(unknown)?;
                if before > 0 && stamp >= before {
                    skipped += 1;
                    continue;
                }
                let id = string(&record.data["id"]);
                if let Some(prior) = seen.insert(id, encoded) {
                    require(
                        prior == encoded,
                        "IM_CONFLICT",
                        "同一消息编号对应多份内容，请在原会话核对。",
                    )?;
                    continue;
                }
                records.push(record);
            } else {
                skipped += 1;
            }
        }
        require(
            raw.len() <= 500,
            "IM_INCOMPLETE",
            "平台返回过多消息，请缩小范围。",
        )?;
        records.sort_by_key(|r| (r.data["ts"].as_u64(), int(&r.data["id"])));
        let offset = records.len().saturating_sub(limit);
        records.drain(..offset);
        let next_before = records
            .first()
            .and_then(|r| r.data["ts"].as_u64())
            .filter(|t| *t >= 1_000_000_000_000);
        Ok(Self {
            messages: records,
            skipped,
            next_before,
        })
    }
}

pub(super) fn matches(m: &Value, query: &str, filter: &str) -> bool {
    let eligible = match filter {
        "" | "all" => true,
        "card" => m["cards"].as_array().is_some_and(|v| !v.is_empty()),
        "text" => !string(&m["text"]).is_empty(),
        name => {
            m["kind"] == name
                || m["media"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|v| v["kind"] == name))
        }
    };
    let term = query.to_lowercase();
    let has = |v: &Value| v.as_str().is_some_and(|s| s.to_lowercase().contains(&term));
    eligible
        && (term.is_empty()
            || has(&m["text"])
            || has(&m["sender_id"])
            || m["cards"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|v| has(&v["type"]) || has(&v["title"])))
            || m["media"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|v| has(&v["name"]))))
}
