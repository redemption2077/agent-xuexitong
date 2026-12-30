use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

pub type Result<T = Value> = std::result::Result<T, Problem>;

// Never convert dependency errors, response bodies, URLs or cookies to display strings.
#[derive(Clone, Debug, Serialize)]
pub struct Problem {
    pub code: &'static str,
    pub message: &'static str,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub details: Value,
}
impl Problem {
    pub fn new(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            details: Value::Null,
        }
    }
    pub(crate) fn with(mut self, details: Value) -> Self {
        self.details = details;
        self
    }
    pub fn response(&self) -> Value {
        public(json!({"ok":false,"error":self}))
    }
    pub(crate) fn fatal(&self) -> bool {
        matches!(
            self.code,
            "LOGIN_REQUIRED"
                | "ACCOUNT_CHANGED"
                | "ACCOUNT_UNVERIFIED"
                | "VERIFICATION"
                | "BAD_SESSION"
                | "CANCELLED"
        )
    }
}
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.code, self.message)
    }
}
impl std::error::Error for Problem {}
impl From<std::io::Error> for Problem {
    fn from(_: std::io::Error) -> Self {
        err("IO_ERROR", "本地读写失败，请检查文件和权限。")
    }
}
impl From<rusqlite::Error> for Problem {
    fn from(_: rusqlite::Error) -> Self {
        err("JOURNAL", "无法读写操作记录，请检查本地状态。")
    }
}
impl From<reqwest::Error> for Problem {
    fn from(_: reqwest::Error) -> Self {
        err("NETWORK", "请求失败或超时，未自动重试。")
    }
}
pub(crate) fn err(code: &'static str, message: &'static str) -> Problem {
    Problem::new(code, message)
}
pub(crate) fn bad() -> Problem {
    err("INVALID_INPUT", "参数无效，请检查工具定义和参数范围。")
}
pub(crate) fn unknown() -> Problem {
    err("UNKNOWN_PAGE", "未识别平台响应，不能据此推断没有任务。")
}
pub(crate) fn require(ok: bool, code: &'static str, msg: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(err(code, msg)) }
}
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub(crate) fn is_id(s: &str) -> bool {
    (1..=24).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())
}
pub(crate) fn id(s: &str) -> Result<&str> {
    require(is_id(s), "INVALID_ID", "需要数字编号。")?;
    Ok(s)
}
pub(crate) fn digest(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub(crate) fn fingerprint(v: &impl Serialize) -> Result<String> {
    Ok(digest(serde_json::to_vec(v).map_err(|_| bad())?))
}
pub fn random_id() -> Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|_| err("ENTROPY", "系统随机数不可用。"))?;
    use base64::Engine as _;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}
pub(crate) fn string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}
pub(crate) fn first(v: &Value, names: &[&str]) -> String {
    names
        .iter()
        .map(|k| string(&v[k]))
        .find(|x| !x.is_empty())
        .unwrap_or_default()
}
pub(crate) fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
pub(crate) fn truth(v: &Value) -> bool {
    matches!(string(v).as_str(), "true" | "1" | "True")
}
pub(crate) fn clean(s: &str, max: usize) -> String {
    static CONTROLS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]").unwrap()
    });
    static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:https?:)?//[^\s<>?]*\?[^\s<>]*|(?:\b(?:authorization|access_token|token|cookie|enc|password)\s*[:=]\s*)(?:bearer\s+)?\S+").unwrap()
    });
    let s = CONTROLS.replace_all(s, "");
    SENSITIVE
        .replace_all(&s, "[敏感内容已省略]")
        .chars()
        .take(max)
        .collect()
}
pub(crate) fn public(mut v: Value) -> Value {
    fn visit(v: &mut Value) {
        match v {
            Value::Object(m) => {
                m.retain(|k, _| {
                    !(k.starts_with('_')
                        || matches!(
                            k.to_ascii_lowercase().as_str(),
                            "url"
                                | "cookie"
                                | "cookies"
                                | "enc"
                                | "openc"
                                | "cpi"
                                | "stuenc"
                                | "encrypted_id"
                                | "object_id"
                                | "token"
                                | "puid"
                                | "standardenc"
                                | "workenc"
                                | "enc_work"
                                | "jtoken"
                                | "ktoken"
                                | "password"
                                | "authorization"
                                | "secret"
                                | "generation"
                                | "access_token"
                                | "uuid"
                                | "qr_link"
                        ))
                });
                for obj in m.values_mut() {
                    visit(obj);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(visit),
            Value::String(s) => *s = clean(s, 60000),
            _ => {}
        }
    }
    visit(&mut v);
    v
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub(crate) struct Identity {
    pub uid: String,
    pub fid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub school: String,
}
impl Identity {
    pub fn owner(&self) -> Result<String> {
        fingerprint(&[&self.uid, &self.fid])
    }
    pub fn short(&self) -> Value {
        json!({"name":self.name,"school":self.school})
    }
}

/// Aggregate only coverage signals, never the state of nested tasks or grades.
/// Some readers return a continuation even on the final page (notably next_before).
pub(crate) fn incomplete_read(tool: &str, data: &Value) -> bool {
    let positive = |key: &str| data[key].as_u64().is_some_and(|n| n > 0);
    let errors = match &data["errors"] {
        Value::Array(rows) => !rows.is_empty(),
        Value::Object(map) => !map.is_empty(),
        _ => false,
    };
    if errors
        || data["complete"] == false
        || data["partial"] == true
        || data["truncated"] == true
        || [
            "next_offset",
            "next_page",
            "next_cursor",
            "next_course_offset",
        ]
        .iter()
        .any(|key| !data[*key].is_null() && data[*key] != "")
    {
        return true;
    }
    match tool {
        "exams" => positive("unparsed"),
        "messages" => positive("undecoded") || data["page_full"] == true,
        "message_search" => {
            positive("undecoded") || positive("full_pages") || data["list_complete"] == false
        }
        "chats" | "chat_group" => positive("skipped") || data["list_complete"] == false,
        "inbox" => positive("skipped"),
        "discussion" => data["replies_complete"] == false,
        "agenda" => data["conflicts_truncated"] == true,
        "live_class" => !data["metadata_error"].is_null(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregate_coverage_is_independent_of_student_outcomes() {
        for (tool, result) in [
            (
                "message_search",
                json!({"items":[],"errors":[{"reason":"NETWORK"}]}),
            ),
            ("message_search", json!({"list_complete":false})),
            ("message_search", json!({"undecoded":1})),
            ("message_search", json!({"full_pages":1})),
            (
                "messages",
                json!({"page_full":true,"items":[],"next_before":42}),
            ),
            (
                "classroom",
                json!({"complete":true,"errors":[{"course":"11:21"}]}),
            ),
            ("exams", json!({"unparsed":1})),
            ("discussion", json!({"replies_complete":false})),
            ("brief", json!({"errors":{"notices":"NETWORK"}})),
            ("chat_group", json!({"next_page":2})),
            ("notice_inbox", json!({"next_cursor":"more"})),
            ("cloud_notes", json!({"partial":true})),
            ("materials", json!({"truncated":true})),
            (
                "agenda",
                json!({"complete":true,"conflicts_truncated":true}),
            ),
        ] {
            assert!(incomplete_read(tool, &result), "{tool}");
        }
        for (tool, result) in [
            (
                "messages",
                json!({"next_before":42,"page_full":false,"undecoded":0}),
            ),
            (
                "message_search",
                json!({"list_complete":true,"errors":[],"full_pages":0}),
            ),
            (
                "learning_records",
                json!({"items":[{"complete":false}],"complete":true}),
            ),
            (
                "classroom",
                json!({"items":[{"participated":null}],"errors":[],"next_offset":null}),
            ),
            ("exams", json!({"unparsed":0,"items":[{"score":null}]})),
            ("brief", json!({"errors":{}})),
            ("activities", json!([])),
        ] {
            assert!(!incomplete_read(tool, &result), "{tool}");
        }
    }
    #[test]
    fn secrets_are_removed_recursively() {
        let v = public(
            json!({"messages":[{"enc":"signed","url":"private","_secret":0,"title":"查看 https://school.invalid/?enc=abc \u{202e}Cookie: private"}]}),
        );
        assert_eq!(
            v,
            json!({"messages":[{"title":"查看 [敏感内容已省略] [敏感内容已省略]"}]})
        );
        assert!(id("999").is_ok());
        assert!(id("９").is_err());
    }
}
