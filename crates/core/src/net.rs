//! All platform traffic goes through one boundary. No proxy discovery, automatic redirects or retries.
use crate::common::*;
use crate::storage::MIB;
use cookie_store::{CookieDomain, CookieExpiration, CookieStore};
use regex::Regex;
use reqwest::{
    blocking::{Client, Request, RequestBuilder},
    header::{self, HeaderMap},
    redirect::Policy,
};
use serde::{Deserialize, Serialize};

use std::{
    cell::RefCell,
    io::Read,
    sync::{Arc, LazyLock},
    time::Duration,
};
use url::Url;
pub(crate) mod im;
mod profile;
mod public;

pub(crate) const AUTH: &str = "https://passport2.chaoxing.com";
pub(crate) const BASE: &str = "https://i.chaoxing.com/base";
pub(crate) const MOOC: &str = "https://mooc1.chaoxing.com";
pub(crate) const ANS: &str = "https://mooc2-ans.chaoxing.com/mooc2-ans";
pub(crate) const MOBILE: &str = "https://mobilelearn.chaoxing.com";
pub(crate) const AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";
const APP: &[&str] = &[
    "passport2.chaoxing.com",
    "i.chaoxing.com",
    "passport.chaoxing.com",
    "mooc1.chaoxing.com",
    "mooc1-api.chaoxing.com",
    "mooc1-2.chaoxing.com",
    "mooc2-ans.chaoxing.com",
    "kb.chaoxing.com",
    "mobilelearn.chaoxing.com",
    "task.chaoxing.com",
    "groupweb.chaoxing.com",
    "groupyd.chaoxing.com",
    "groupyd2.chaoxing.com",
    "notice.chaoxing.com",
    "noteyd.chaoxing.com",
    "stat2-ans.chaoxing.com",
    "learn.chaoxing.com",
    "useryd.chaoxing.com",
    "pan-yz.cldisk.com",
    "pan-yz.chaoxing.com",
    "fe.chaoxing.com",
    "im.chaoxing.com",
    "contactsyd.chaoxing.com",
    "structureyd.chaoxing.com",
];
const CDN: &[&str] = &[
    ".cldisk.com",
    ".chaoxing.com",
    ".chaoxingcdn.com",
    ".chaoxingcdn.net",
];

pub(crate) fn invalid_url() -> Problem {
    err("BAD_URL", "已阻止非预期站点、端口或跳转。")
}
pub(crate) fn safe(raw: &str, cdn: bool) -> Result<Url> {
    if raw.len() > 16384
        || raw.contains(['\\', '\0'])
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid_url());
    }
    let url = Url::parse(raw).map_err(|_| invalid_url())?;
    let host = url.host_str().ok_or_else(invalid_url)?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !profile::allowed(&url, cdn)
        || !(APP.contains(&host) || (cdn && CDN.iter().any(|s| host.ends_with(s))))
    {
        return Err(invalid_url());
    }
    Ok(url)
}
pub(crate) fn join(base: &str, href: &str, cdn: bool) -> Result<Url> {
    if href.contains(['\\', '\r', '\n', '\t']) {
        return Err(invalid_url());
    }
    let u = Url::parse(base)
        .and_then(|b| b.join(href))
        .map_err(|_| invalid_url())?;
    safe(u.as_str(), cdn)
}
fn blocked() -> Problem {
    err(
        "VERIFICATION",
        "平台要求验证或限制访问，请在官方客户端处理后再操作。",
    )
}
pub(crate) fn login_required() -> Problem {
    err("LOGIN_REQUIRED", "请在本人设备上运行 axxt login 登录。")
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct SavedCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    #[serde(rename = "hostOnly", default)]
    pub host_only: bool,
    #[serde(rename = "httpOnly", default)]
    pub http_only: bool,
    pub expires: Option<i64>,
}
fn valid_domain(host: &str) -> bool {
    APP.contains(&host) || matches!(host, "chaoxing.com" | "cldisk.com")
}
fn restore(rows: &[SavedCookie]) -> Result<CookieStore> {
    let mut jar = CookieStore::new();
    for row in rows {
        let domain = row.domain.trim_start_matches('.');
        require(
            valid_domain(domain)
                && !row.name.is_empty()
                && !row.name.contains(['=', ';', '\r', '\n'])
                && !row.value.contains([';', '\r', '\n'])
                && row.path.starts_with('/')
                && !row.path.contains([';', '\r', '\n']),
            "BAD_SESSION",
            "会话格式或站点无效。",
        )?;
        if row.expires.is_some_and(|t| t > 0 && t <= now()) {
            continue;
        }
        let link = Url::parse(&format!("https://{domain}/")).map_err(|_| invalid_url())?;
        let mut b = cookie::Cookie::build((row.name.clone(), row.value.clone()))
            .path(row.path.clone())
            .secure(true)
            .http_only(row.http_only);
        if !row.host_only {
            b = b.domain(domain.to_string());
        }
        if let Some(exp) = row.expires.filter(|t| *t > 0) {
            b = b.expires(
                cookie::time::OffsetDateTime::from_unix_timestamp(exp)
                    .map_err(|_| err("BAD_SESSION", "会话过期时间无效。"))?,
            );
        }
        jar.insert_raw(&b.build(), &link)
            .map_err(|_| err("BAD_SESSION", "无法加载登录信息。"))?;
    }
    Ok(jar)
}

pub(crate) struct Response {
    pub status: u16,
    pub url: Url,
    pub headers: HeaderMap,
    pub bytes: Vec<u8>,
}
impl Response {
    pub fn text(&self) -> Result<&str> {
        std::str::from_utf8(&self.bytes).map_err(|_| unknown())
    }
    pub fn json(&self) -> Result {
        serde_json::from_slice(&self.bytes).map_err(|_| unknown())
    }
}

pub(crate) struct Stream {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Box<dyn Read + Send>,
}
/// Tests and the built-in demo replace the entire wire. They cannot fall through to the network.
pub(crate) trait Wire: Send + Sync {
    fn demo_im_step(&self, _input: &serde_json::Value) -> Result {
        Err(unknown())
    }
    // A demo profile may own an independent simulated campus. No alternative transport
    // means this wire handles the request itself, never that networking is enabled.
    fn for_account(&self, _id: &str) -> Result<Override> {
        Ok(None)
    }
    fn demo_cookies(&self) -> Option<Vec<SavedCookie>> {
        None
    }
    // Simulate the visible group editor, without inventing an HTTP submission route.
    fn demo_group_button(&self, _input: &serde_json::Value) -> Result {
        Err(unknown())
    }
    fn demo_notice_action(&self, _input: &serde_json::Value) -> Result {
        Err(unknown())
    }
    fn exchange(&self, req: Request) -> Result<Stream>;
}
pub(crate) type Override = Option<Arc<dyn Wire>>;
pub(crate) struct Http {
    client: Client,
    jar: RefCell<CookieStore>,
    fixture: Override,
}
impl Http {
    pub fn new(rows: &[SavedCookie], agent: &str, fixture: Override) -> Result<Self> {
        let client = Client::builder()
            .https_only(true)
            .no_proxy()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(30))
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .user_agent(agent)
            .build()?;
        Ok(Self {
            client,
            jar: RefCell::new(restore(rows)?),
            fixture,
        })
    }
    pub fn cookies(&self) -> Vec<SavedCookie> {
        self.jar
            .borrow()
            .iter_unexpired()
            .filter_map(|c| {
                let domain = c.domain.as_cow()?.to_string();
                if !valid_domain(&domain) {
                    return None;
                }
                let expires = match c.expires {
                    CookieExpiration::AtUtc(t) => Some(t.unix_timestamp()),
                    _ => None,
                };
                Some(SavedCookie {
                    name: c.name().to_string(),
                    value: c.value().to_string(),
                    path: c.path.as_ref().to_string(),
                    host_only: matches!(c.domain, CookieDomain::HostOnly(_)),
                    domain,
                    http_only: c.http_only().unwrap_or(false),
                    expires,
                })
            })
            .collect()
    }
    pub fn cookie(&self, key: &str) -> Option<String> {
        let mut values = self
            .cookies()
            .into_iter()
            .filter(|r| {
                r.name == key && (r.domain == "chaoxing.com" || r.domain.ends_with(".chaoxing.com"))
            })
            .map(|r| r.value);
        let first = values.next()?;
        values.all(|v| v == first).then_some(first)
    }
    fn plan(&self, b: RequestBuilder) -> Plan<'_> {
        Plan {
            http: self,
            b,
            login: false,
            redirects: true,
            limit: 8 * MIB,
        }
    }
    pub fn get(&self, url: impl AsRef<str>) -> Plan<'_> {
        self.plan(self.client.get(url.as_ref()))
    }
    pub fn head(&self, url: impl AsRef<str>) -> Plan<'_> {
        self.plan(self.client.head(url.as_ref())).single()
    }
    pub fn post(&self, url: impl AsRef<str>) -> Plan<'_> {
        self.plan(self.client.post(url.as_ref()))
    }
    fn exchange(&self, mut req: Request, login: bool, cdn: bool) -> Result<Stream> {
        static CHALLENGE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)antispider|showverify|/captcha\b|/verifycode").unwrap()
        });
        let url = safe(req.url().as_str(), cdn)?;
        self.own_request(&req, login)?;
        let host = url.host_str().ok_or_else(invalid_url)?;
        if CHALLENGE.is_match(url.path()) {
            return Err(blocked());
        }
        if !login && host.starts_with("passport") && url.path().contains("/login") {
            return Err(login_required());
        }
        let trusted = APP.contains(&host);
        if trusted {
            let pairs = self
                .jar
                .borrow()
                .get_request_values(&url)
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; ");
            if !pairs.is_empty() {
                let mut h = header::HeaderValue::from_str(&pairs)
                    .map_err(|_| err("BAD_SESSION", "会话头无效。"))?;
                h.set_sensitive(true);
                req.headers_mut().insert(header::COOKIE, h);
            }
        } else {
            req.headers_mut().remove(header::REFERER);
            req.headers_mut().remove(header::COOKIE);
            req.headers_mut().remove(header::AUTHORIZATION);
        }
        let stream = if let Some(f) = &self.fixture {
            f.exchange(req)?
        } else {
            let raw = self.client.execute(req)?;
            Stream {
                status: raw.status().as_u16(),
                headers: raw.headers().clone(),
                body: Box::new(raw),
            }
        };
        if matches!(stream.status, 202 | 403 | 429) {
            return Err(blocked());
        }
        if stream.status == 401 {
            return Err(login_required());
        }
        if trusted {
            let mut store = self.jar.borrow_mut();
            for s in stream.headers.get_all(header::SET_COOKIE) {
                if let Ok(s) = s.to_str()
                    && let Ok(c) = cookie::Cookie::parse(s)
                    && c.domain()
                        .is_none_or(|d| valid_domain(d.trim_start_matches('.')))
                {
                    let _ = store.insert_raw(&c, &url);
                }
            }
        }
        Ok(stream)
    }
}

pub(crate) struct Plan<'a> {
    http: &'a Http,
    b: RequestBuilder,
    login: bool,
    redirects: bool,
    limit: u64,
}
impl Plan<'_> {
    pub fn query(mut self, pairs: &impl Serialize) -> Self {
        self.b = self.b.query(pairs);
        self
    }
    pub fn json_body(mut self, data: &impl Serialize) -> Self {
        self.b = self.b.json(data);
        self
    }
    pub fn form(mut self, pairs: &impl Serialize) -> Self {
        self.b = self.b.form(pairs);
        self
    }
    pub fn multipart(mut self, form: reqwest::blocking::multipart::Form) -> Self {
        self.b = self.b.multipart(form);
        self
    }
    pub fn header(mut self, k: &'static str, v: &str) -> Self {
        self.b = self.b.header(k, v);
        self
    }
    pub fn login(mut self) -> Self {
        self.login = true;
        self
    }
    pub fn single(mut self) -> Self {
        self.redirects = false;
        self
    }
    pub fn limit(mut self, n: u64) -> Self {
        self.limit = n;
        self
    }
    fn run(self, cdn: bool) -> Result<(Url, Stream)> {
        let mut req = self
            .b
            .header("Accept-Language", "zh-CN,zh;q=0.9")
            .header("Accept-Encoding", "identity")
            .build()?;
        for _ in 0..6 {
            let url = req.url().clone();
            let get = req.method() == reqwest::Method::GET;
            // Only validators for a bounded GET download may survive a CDN redirect.
            // Each destination is checked again; cookies and other headers are not copied.
            let partial = if cdn && get {
                req.headers()
                    .get(header::RANGE)
                    .cloned()
                    .zip(req.headers().get(header::IF_RANGE).cloned())
            } else {
                None
            };
            if cdn {
                *req.timeout_mut() = Some(Duration::from_secs(90));
            }
            let res = self.http.exchange(req, self.login, cdn)?;
            if matches!(res.status, 301 | 302 | 303 | 307 | 308) {
                if !self.redirects {
                    return Ok((url, res));
                }
                require(get, "REDIRECT", "未重发发生跳转的请求。")?;
                let next = res
                    .headers
                    .get(header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(invalid_url)?;
                let url = join(url.as_str(), next, cdn)?;
                req = self
                    .http
                    .client
                    .get(url)
                    .header("Accept-Encoding", "identity")
                    .build()?;
                if let Some((range, validator)) = partial {
                    req.headers_mut().insert(header::RANGE, range);
                    req.headers_mut().insert(header::IF_RANGE, validator);
                }
                continue;
            }
            if !(200..=299).contains(&res.status) {
                return Err(err("HTTP_ERROR", "平台请求失败。")
                    .with(serde_json::json!({"status":res.status})));
            }
            return Ok((url, res));
        }
        Err(err("BAD_REDIRECT", "平台跳转次数过多。"))
    }
    pub fn download(self) -> Result<Stream> {
        self.run(true).map(|r| r.1)
    }
    pub fn send(self) -> Result<Response> {
        static CHALLENGE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)<title[^>]*>\s*(?:安全验证|操作异常|访问验证)|9010.{0,40}验证码|请完成安全验证").unwrap()
        });
        static LOGIN: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?i)<title[^>]*>[^<]*(?:用户登录|学习通登录|超星登录)|<input[^>]*type=["']password"#).unwrap()
        });
        let (limit, login) = (self.limit, self.login);
        let (url, s) = self.run(false)?;
        let mut bytes = Vec::new();
        s.body
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| err("NETWORK", "响应读取中断。"))?;
        require(
            bytes.len() as u64 <= limit,
            "TOO_LARGE",
            "平台响应超过限制。",
        )?;
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(24000)]);
        if CHALLENGE.is_match(&head) {
            return Err(blocked());
        }
        if !login && LOGIN.is_match(&head) {
            return Err(login_required());
        }
        Ok(Response {
            url,
            status: s.status,
            headers: s.headers,
            bytes,
        })
    }
    pub fn text(self) -> Result<String> {
        self.send()?.text().map(str::to_owned)
    }
    pub fn json(self) -> Result {
        self.send()?.json()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_and_cdn() {
        for u in [
            "http://mooc1.chaoxing.com/",
            "https://x@mooc1.chaoxing.com",
            "https://mooc1.chaoxing.com.evil.invalid",
            "https://mooc1.chaoxing.com:8000",
            "https://127.0.0.1",
            "https://x.invalid/#mooc1.chaoxing.com",
        ] {
            assert!(safe(u, true).is_err());
        }
        assert!(safe("https://doc.chaoxingcdn.com/x", false).is_err());
        assert!(safe("https://doc.chaoxingcdn.com/x", true).is_ok());
    }
    #[test]
    fn domain_path_and_expiry() {
        let now = now();
        let row = SavedCookie {
            name: "test".into(),
            value: "abc".into(),
            domain: "chaoxing.com".into(),
            path: "/a".into(),
            host_only: false,
            http_only: true,
            expires: Some(now + 999),
        };
        let mut expired = row.clone();
        expired.expires = Some(now - 5);
        expired.name = "old".into();
        let jar = restore(&[row, expired]).unwrap();
        assert_eq!(
            jar.matches(&Url::parse("https://i.chaoxing.com/a/b").unwrap())
                .len(),
            1
        );
        assert!(
            jar.matches(&Url::parse("https://i.chaoxing.com/foo").unwrap())
                .is_empty()
        );
        assert!(
            jar.matches(&Url::parse("https://other.invalid/a/b").unwrap())
                .is_empty()
        );
    }
}
