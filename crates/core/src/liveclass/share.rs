//! Only the receiving side of a shared class is supported. A message card is
//! re-resolved in the authenticated thread at preview, confirmation and launch.
use super::*;
use crate::catalog::{Messages, PrepareSharedLesson};

const SYNC: &str = "https://x.chaoxing.com/course/begin?connectCode=";
const MICRO: [&str; 2] = [
    "https://appswh.chaoxing.com/vclass/page/view/",
    "https://appswh.chaoxing.com/screen/vclass/view/",
];

fn code(value: &str) -> bool {
    (4..=5).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

// Match the complete raw input before URL parsing. In particular URL dot-segment
// normalization, credentials, ports, arbitrary query strings and fragments are not accepted.
pub(crate) fn shared_url(raw: &str) -> Option<(&'static str, Url)> {
    if room_number(raw).is_some() {
        return Some(("room", Url::parse(raw).ok()?));
    }
    for prefix in [SYNC, "https://x.chaoxing.com/", "x.chaoxing.com/"] {
        if let Some(value) = raw.strip_prefix(prefix).filter(|v| code(v)) {
            return Some(("sync", Url::parse(&format!("{SYNC}{value}")).ok()?));
        }
    }
    for prefix in MICRO {
        if let Some(value) = raw.strip_prefix(prefix)
            && (1..=96).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            return Some(("micro", Url::parse(raw).ok()?));
        }
    }
    None
}

pub(crate) fn lesson_kind(route: &str) -> &'static str {
    match route {
        "room" => "直播间",
        "sync" => "同步课堂",
        "micro" => "速课",
        _ => "课程分享",
    }
}

fn invalid_share() -> Problem {
    err(
        "INVALID_LESSON",
        "请输入教师提供的同步课堂邀请码，或平台支持的同步课堂、速课、直播间原始分享链接。",
    )
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Source {
    Input {
        canonical: String,
    },
    Message {
        chat_id: String,
        message_id: String,
        before: u64,
        card: String,
    },
}

impl Source {
    fn parse(q: PrepareSharedLesson) -> Result<Self> {
        if !q.entry.is_empty() {
            require(
                q.chat_id.is_empty()
                    && q.message_id.is_empty()
                    && q.before == 0
                    && q.r#ref.is_empty(),
                "INVALID_INPUT",
                "分享入口和消息卡片只能选择其中一种。",
            )?;
            let raw = q.entry.as_str();
            let canonical = if code(raw) {
                format!("{SYNC}{raw}")
            } else {
                shared_url(raw).ok_or_else(invalid_share)?.1.to_string()
            };
            Ok(Self::Input { canonical })
        } else {
            id(&q.message_id)?;
            require(
                !q.chat_id.is_empty()
                    && q.r#ref.len() == 64
                    && q.r#ref.bytes().all(|c| c.is_ascii_hexdigit()),
                "INVALID_INPUT",
                "请使用该会话返回的消息编号和课程卡片标识。",
            )?;
            Ok(Self::Message {
                chat_id: q.chat_id,
                message_id: q.message_id,
                before: q.before,
                card: q.r#ref,
            })
        }
    }

    fn resolve(&self, c: &Client<'_>) -> Result<Target> {
        let (raw, title, source, caption) = match self {
            Self::Input { canonical } => (
                canonical.clone(),
                String::new(),
                "input",
                "本人提供的分享入口".to_owned(),
            ),
            Self::Message {
                chat_id,
                message_id,
                before,
                card,
            } => {
                let rows = c.messages(Messages {
                    chat_id: chat_id.clone(),
                    query: String::new(),
                    filter: String::new(),
                    before: *before,
                    limit: 100,
                    anchor: message_id.clone(),
                    radius: 1,
                })?;
                let mut records = rows["items"]
                    .as_array()
                    .ok_or_else(unknown)?
                    .iter()
                    .filter(|m| m["id"] == *message_id);
                let message = records.next().ok_or_else(invalid_share)?;
                require(
                    records.next().is_none() && rows["chat"]["id"] == *chat_id,
                    "STALE",
                    "消息或会话已改变。",
                )?;
                let mut hits = message["cards"]
                    .as_array()
                    .ok_or_else(unknown)?
                    .iter()
                    .filter(|row| row["lesson_ref"] == *card);
                let item = hits
                    .next()
                    .ok_or_else(|| err("STALE", "分享卡片已变化，请在原会话刷新。"))?;
                require(
                    hits.next().is_none(),
                    "STALE",
                    "无法唯一确认原消息中的分享卡片。",
                )?;
                let label = clean(&string(&rows["chat"]["name"]), 100);
                (
                    string(&item["_lesson_entry"]),
                    clean(&string(&item["title"]), 120),
                    "message",
                    format!("会话「{label}」 · 消息 {message_id}"),
                )
            }
        };
        let (route, entry) = shared_url(&raw).ok_or_else(invalid_share)?;
        let kind = lesson_kind(route);
        let label = if title.is_empty() || title.contains("chaoxing.com") {
            kind.to_owned()
        } else {
            title
        };
        let revision = fingerprint(&(&c.scope, self, entry.as_str(), &label, &caption))?;
        let view = json!({"source":source,"from":caption,"type":kind,"title":label,
            "route":route,"revision":revision,"can_open":true,
            "guide":"请核对分享来源。系统没有验证分享人身份，是否可观看由官方页面决定。"});
        Ok(Target {
            view,
            entry,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            focus: Value::Null,
        })
    }
}

impl Client<'_> {
    pub(crate) fn prepare_shared_lesson(&self, q: PrepareSharedLesson) -> Result {
        let source = Source::parse(q)?;
        let target = source.resolve(self)?;
        self.live_preflight()?;
        let view = target.view;
        let revision = string(&view["revision"]);
        let label = format!("打开分享 · {} · {}", string(&view["type"]), &revision[..10]);
        let effect = if self.app.is_demo() {
            "离线演示只核对分享入口，不会连接课堂。"
        } else {
            "将打开已核对的官方观看页，平台可能记录访问。请本人听讲、播放并按页面提示完成验证。"
        };
        Preview {
            client: self,
            kind: "liveclass",
            ttl: TTL,
            target: json!(["shared_lesson", revision]),
            label,
            payload: json!({"shared":source,"deadline":now()+TTL,"revision":revision}),
            display: json!({"session":view,"effect":effect}),
        }
        .save()
    }

    pub(super) fn confirmed_share(&self, b: &Value) -> Result<Target> {
        let source: Source = serde_json::from_value(b["shared"].clone()).map_err(|_| bad())?;
        let result = source.resolve(self)?;
        result.check(&string(&b["revision"]))?;
        require(
            int(&b["deadline"]).is_some_and(|end| end > now()),
            "STALE",
            "分享预览已经过期。",
        )?;
        Ok(result)
    }
}
