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

#[cfg(test)]
mod tests {
    use super::*;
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
