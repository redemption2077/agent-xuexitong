use super::*;
use crate::{dom, net, schedule, storage::MAX_DOWNLOAD};
use scraper::Html;
use std::collections::BTreeSet;

pub(super) struct Attachment {
    pub item: Value,
    pub link: Option<String>,
}

fn file_link(input: &str) -> Option<String> {
    let url = net::safe(input.trim(), true).ok()?;
    let host = url.host_str()?;
    let path = url.path();
    // This URL may have been placed in a teacher's HTML. Allow designated file
    // hosts/paths only, never pass arbitrary platform links to an authenticated GET.
    let media = host.ends_with(".chaoxingcdn.com")
        || host.ends_with(".chaoxingcdn.net")
        || matches!(
            host,
            "image.chaoxing.com" | "p.ananas.chaoxing.com" | "p.chaoxing.com"
        );
    let pan = matches!(host, "pan-yz.cldisk.com" | "pan-yz.chaoxing.com")
        && matches!(path, "/download/downloadFileV2" | "/download/downloadFile");
    let file = host == "notice.chaoxing.com"
        && matches!(path, "/pc/files/downloadNoticeFile" | "/pc/files/download");
    (media || pan || file).then(|| url.into())
}

fn plain(s: &str, max: usize) -> String {
    clean(&dom::plain(s), max)
}

// Do not flatten instructions, dates or lists into a single sentence.
fn body_text(html: &str) -> String {
    let doc = Html::parse_fragment(html);
    let mut content = String::new();
    for n in doc.root_element().descendants() {
        if let Some(el) = n.value().as_element()
            && matches!(
                el.name(),
                "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3"
            )
            && !content.ends_with('\n')
        {
            content.push('\n');
        }
        if let Some(t) = n.value().as_text()
            && !n
                .ancestors()
                .filter_map(scraper::ElementRef::wrap)
                .any(|el| {
                    matches!(
                        el.value().name(),
                        "script" | "style" | "template" | "noscript" | "iframe"
                    ) || el.attr("hidden").is_some()
                })
        {
            content.push_str(t);
        }
    }
    clean(&content.trim().replace("\r\n", "\n"), 60001)
}

fn make_attachment(mut item: Value, url: &str, list: &mut Vec<Attachment>) {
    let link = file_link(url);
    if link
        .as_ref()
        .is_some_and(|_| list.iter().any(|r| r.link == link))
    {
        return;
    }
    item["downloadable"] = json!(link.is_some());
    item["ref"] = json!(format!("a{}", list.len() + 1));
    list.push(Attachment { item, link });
}
fn parse_attachments(raw: &Value, html: &str) -> (Vec<Attachment>, bool) {
    let json = match raw.as_str() {
        Some(s) if s.trim().is_empty() => Value::Null,
        Some(s) => serde_json::from_str(s).unwrap_or(Value::Bool(false)),
        None => raw.clone(),
    };
    let (items, mut incomplete) = match json {
        Value::Array(v) => (v, false),
        Value::Object(_) => (vec![json], false),
        Value::Null => (vec![], false),
        _ => (vec![], true),
    };
    let mut files = Vec::new();
    for a in items {
        if files.len() >= 64 {
            incomplete = true;
            break;
        }
        if !a.is_object() {
            incomplete = true;
            continue;
        }
        let web = &a["att_web"];
        let file = &a["att_clouddisk"];
        let pic = &a["att_image"];
        let kind = match string(&web["examOrWork"]).to_lowercase().as_str() {
            "work" | "homework" => "work",
            "exam" => "exam",
            _ if file.is_object() => "file",
            _ if pic.is_object() => "image",
            _ if int(&a["attachmentType"]) == Some(25) => "task",
            _ if web.is_object() => "web",
            _ => "other",
        };
        let title = [
            &web["title"],
            &file["name"],
            &pic["name"],
            &a["title"],
            &a["name"],
        ]
        .into_iter()
        .map(string)
        .find(|s| !s.is_empty())
        .unwrap_or_default();
        let mut row = json!({"kind":kind,"title":plain(&title,240)});
        for (key, value) in [
            ("course_id", &web["courseId"]),
            ("clazz_id", &web["clazzId"]),
            ("target_id", &web["examOrWorkId"]),
            ("target_id", &a["examOrTextId"]),
        ] {
            if row[key].is_null() && is_id(&string(value)) {
                row[key] = json!(string(value));
            }
        }
        if let Some(bytes) = int(&file["size"])
            .or_else(|| int(&file["filesize"]))
            .and_then(|x| u64::try_from(x).ok())
            .filter(|x| *x > 0)
        {
            row["bytes"] = json!(bytes);
        }
        let link = if file.is_object() && row["bytes"].as_u64().is_none_or(|x| x <= MAX_DOWNLOAD) {
            first(file, &["downloadUrl", "downloadurl", "url"])
        } else if pic.is_object() {
            first(pic, &["url", "imageUrl", "originalUrl"])
        } else {
            String::new()
        };
        make_attachment(row, &link, &mut files);
    }
    for node in Html::parse_fragment(html).select(&dom::sel("img[src],a[href]")) {
        if files.len() >= 64 {
            incomplete = true;
            break;
        }
        let image = node.value().name() == "img";
        let url = dom::attr(node, if image { "src" } else { "href" });
        if file_link(url).is_none() {
            continue;
        }
        let title = if image {
            dom::attr(node, "alt").to_owned()
        } else {
            dom::text(node)
        };
        make_attachment(
            json!({"title":clean(&title,200),"kind":if image {"image"}else{"file"}}),
            url,
            &mut files,
        );
    }
    (files, incomplete)
}

fn flag(raw: &Value, names: &[&str]) -> Option<bool> {
    let mut state = None;
    for k in names {
        if raw[*k].is_null() {
            continue;
        }
        let value = match string(&raw[*k]).trim().to_ascii_lowercase().as_str() {
            "1" | "true" => true,
            "0" | "false" => false,
            _ => return None,
        };
        if state.replace(value).is_some_and(|old| old != value) {
            return None;
        }
    }
    state
}

fn stamp(raw: &Value) -> String {
    let value = first(raw, &["sendTime", "completeTime", "createTime"]);
    let t = crate::classroom::display_time(&json!(value));
    if !t.is_empty() {
        return t;
    }
    let t = clean(&value.replace('T', " "), 16);
    if schedule::parse_time(&t).is_some() {
        return t;
    }
    plain(&value, 48)
}

pub(super) struct Notice {
    pub id: String,
    pub key: String,
    pub revision: String,
    pub view: Value,
    pub files: Vec<Attachment>,
    pub replies: BTreeSet<String>,
}

impl Notice {
    pub fn from_row(owner: &str, uid: &str, raw: &Value) -> Result<Self> {
        require(raw.is_object(), "UNKNOWN_PAGE", "通知格式无法识别。")?;
        let id = first(raw, &["noticeId", "noticeid", "id"]);
        let title = plain(&string(&raw["title"]), 240);
        let sender = plain(
            &first(raw, &["createrName", "sendName", "name", "creatorName"]),
            120,
        );
        let html = string(&raw["content"]);
        let body = body_text(&html);
        let time = stamp(raw);
        let (files, incomplete) = parse_attachments(&raw["attachment"], &html);
        require(
            !title.is_empty() || !body.is_empty() || !files.is_empty(),
            "UNKNOWN_PAGE",
            "未找到可核对的通知。",
        )?;
        let unread = flag(raw, &["isread", "isRead"]).map(|b| !b);
        let receipt = flag(raw, &["isConfirm", "isConfirmed", "isReceipt"]);
        let required = flag(raw, &["needConfirm", "needReceipt", "isNeedConfirm"]);
        let can_reply = flag(raw, &["allowReply", "canReply"]);
        let mut replies = BTreeSet::new();
        let mut mine = vec![];
        if let Some(list) = raw["replyList"].as_array() {
            for r in list.iter().take(100) {
                let owner = first(r, &["puid", "uid", "userId"]);
                let reply_id = first(r, &["replyId", "id"]);
                let body = plain(&first(r, &["content", "message"]), 2000);
                if owner == uid
                    && is_id(&reply_id)
                    && !body.is_empty()
                    && ["puid", "uid", "userId"]
                        .iter()
                        .all(|k| r[*k].is_null() || string(&r[*k]) == uid)
                    && !truth(&r["isdelete"])
                {
                    replies.insert(fingerprint(&(&reply_id, &body))?);
                    mine.push(json!({"body":body,"time":stamp(r)}));
                }
            }
        }
        let sender_id = first(raw, &["createrPuid", "creatorPuid", "sendPuid"]);
        let identity = if id.is_empty() {
            fingerprint(&(&title, &sender, &sender_id, &time))?
        } else {
            id.clone()
        };
        let key = fingerprint(&(owner, "notice", &identity))?;
        let attachments = files.iter().map(|f| &f.item).collect::<Vec<_>>();
        let revision = fingerprint(&(
            &key,
            &sender_id,
            &sender,
            &title,
            &time,
            &html,
            &raw["attachment"],
            required,
            can_reply,
        ))?;
        let platform_actions = is_id(&id)
            && !title.is_empty()
            && ["noticeId", "noticeid"]
                .iter()
                .all(|k| raw[*k].is_null() || string(&raw[*k]) == id);
        let view = json!({
            "notice_key":key, "revision":revision, "title":title, "time":time, "sender":sender, "unread":unread,
            "body":body.chars().take(60000).collect::<String>(), "truncated":body.chars().count()>60000,
            "attachments":attachments,"attachments_incomplete":incomplete,"receipt_required":required,
            "receipt_confirmed":receipt, "can_reply":can_reply,"platform_actions":platform_actions,
            "my_replies":mine
        });
        Ok(Self {
            id,
            key,
            revision,
            view,
            files,
            replies,
        })
    }

    pub fn summary(&self, chars: usize) -> Value {
        let mut row = self.view.clone();
        row.as_object_mut().unwrap().remove("my_replies");
        let raw = string(&row["body"]);
        if raw.chars().count() > chars {
            row["body"] = json!(raw.chars().take(chars).collect::<String>());
            row["truncated"] = json!(true);
        }
        row
    }
}

pub(super) fn announcement(owner: &str, course: &str, label: &str, html: &str) -> Result<Notice> {
    let mut n = Notice::from_row(owner, "", &json!({"title":label,"content":html}))?;
    n.key = fingerprint(&(owner, "announcement", course, &n.revision))?;
    n.view["notice_key"] = json!(n.key);
    n.view["label"] = json!(label);
    n.view["content"] = n.view["body"].clone();
    n.view["course"] = json!(course);
    Ok(n)
}
