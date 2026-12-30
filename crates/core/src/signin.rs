//! Private mobile sign-in rendezvous. The Rust request holds the account write lock.
//! The official WebView is separate from the local workspace and has no JS bridge.
//! A late reply may release the WebView but can never replace a newer login.
use crate::{
    common::*,
    native,
    net::{Http, SavedCookie},
};
use serde::Deserialize;
use std::{
    sync::{
        Mutex,
        mpsc::{SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

const LIFETIME: Duration = Duration::from_secs(300);
const CAP: usize = 256 * 1024;
struct Pending {
    id: String,
    claimed: bool,
    until: Instant,
    tx: SyncSender<Result<Receipt>>,
}
static LOGIN: Mutex<Option<Pending>> = Mutex::new(None);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    agent: String,
    cookies: Vec<SavedCookie>,
}
impl Receipt {
    fn parse(text: &str) -> Result<Self> {
        require(
            !text.is_empty(),
            "LOGIN_CANCELLED",
            "已取消登录，原会话未改变。",
        )?;
        require(text.len() <= CAP, "BAD_SESSION", "登录数据过大。")?;
        let input: Self = serde_json::from_str(text).map_err(|_| bad())?;
        require(
            !input.agent.trim().is_empty()
                && input.agent.len() <= 2048
                && input.agent.is_ascii()
                && !input.agent.chars().any(char::is_control)
                && (1..=200).contains(&input.cookies.len()),
            "BAD_SESSION",
            "登录数据无效。",
        )?;
        for row in &input.cookies {
            let domain = row.domain.strip_prefix('.').unwrap_or(&row.domain);
            require(
                matches!(
                    domain,
                    "chaoxing.com"
                        | "passport2.chaoxing.com"
                        | "i.chaoxing.com"
                        | "passport.chaoxing.com"
                        | "mooc1.chaoxing.com"
                        | "mooc2-ans.chaoxing.com"
                ) && !(row.host_only && row.domain.starts_with('.'))
                    && row.path.starts_with('/')
                    && row.path.len() <= 1024
                    && !row.path.chars().any(char::is_control)
                    && row.value.len() <= 16384
                    && row.name.len() <= 256,
                "BAD_SESSION",
                "未接受非登录站点的数据。",
            )?;
        }
        Ok(input)
    }
}

pub fn take() -> Option<String> {
    let mut request = LOGIN.lock().ok()?;
    let pending = request.as_mut()?;
    if pending.claimed || pending.until <= Instant::now() {
        return None;
    }
    pending.claimed = true;
    Some(pending.id.clone())
}

pub fn closed(id: &str, text: &str) {
    let mut guard = match LOGIN.lock() {
        Ok(v) => v,
        Err(_) => return,
    };
    if !guard.as_ref().is_some_and(|p| p.claimed && p.id == id) {
        return;
    }
    if let Some(p) = guard.take() {
        native::release_login();
        if p.until > Instant::now() {
            let _ = p.tx.try_send(Receipt::parse(text));
        }
    }
}

fn prompt(time: Duration) -> Result<Receipt> {
    let (tx, rx) = sync_channel(1);
    let id = random_id()?;
    {
        let mut pending = LOGIN.lock().map_err(|_| native::busy())?;
        if pending.is_some() {
            return Err(native::busy());
        }
        native::reserve_login()?;
        *pending = Some(Pending {
            id: id.clone(),
            claimed: false,
            tx,
            until: Instant::now() + time,
        });
    }
    if let Ok(v) = rx.recv_timeout(time) {
        return v;
    }
    // A displayed Android view must finish clearing its private session before
    // another view can use the app's CookieManager. Unclaimed jobs can just expire.
    let mut pending = LOGIN.lock().map_err(|_| native::busy())?;
    if pending.as_ref().is_some_and(|p| p.id == id && !p.claimed) {
        *pending = None;
        native::release_login();
    }
    Err(err(
        "LOGIN_TIMEOUT",
        "登录已超时，原会话未改变。请关闭登录页后再试。",
    ))
}
#[cfg(any(target_os = "android", target_os = "ios"))]
impl crate::Core {
    pub fn browser_sign_in(&self, renew: bool) -> Result {
        if self.account_id().is_empty() {
            return self.account_core("")?.browser_sign_in(renew);
        }
        require(!self.is_demo(), "DEMO_ONLY", "演示模式不连接真实登录页。")?;
        let _lock = self.lock_account()?;
        let replacing = self.login_scope(renew)?;
        self.paths.check_credential_write()?;
        let received = prompt(LIFETIME)?;
        let http = Http::new(&received.cookies, &received.agent, None)?;
        self.finish_login(&http, None, &received.agent, replacing.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::thread;

    fn wait_token() -> String {
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(ticket) = take() {
                return ticket;
            }
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(2));
        }
    }
    fn synthetic(domain: &str) -> String {
        json!({"agent":"axxt-test","cookies":[{"name":"_uid","value":"100","domain":domain,"path":"/"}]}).to_string()
    }
    #[test]
    fn audience_is_only_the_login_site() {
        assert!(Receipt::parse(&synthetic("chaoxing.com.evil.test")).is_err());
        assert!(Receipt::parse(&synthetic("noteyd.chaoxing.com")).is_err());
        assert!(Receipt::parse(&synthetic("example.edu.cn")).is_err());
        assert!(Receipt::parse(&synthetic("..chaoxing.com")).is_err());
        assert!(Receipt::parse(&" ".repeat(CAP + 1)).is_err());
        let input = Receipt::parse(&synthetic(".chaoxing.com")).unwrap();
        let http = Http::new(&input.cookies, &input.agent, None).unwrap();
        assert_eq!(http.cookie("_uid").as_deref(), Some("100"));
    }
    #[test]
    fn close_releases_exactly_one_request_and_never_crosses_profiles() {
        let _guard = native::TEST_LOCK.lock().unwrap();
        let handle = thread::spawn(|| prompt(LIFETIME));
        let ticket = wait_token();
        assert!(take().is_none());
        assert!(prompt(Duration::ZERO).is_err());
        closed("wrong", &synthetic(".chaoxing.com"));
        assert!(native::preflight().is_err());
        closed(&ticket, "");
        assert_eq!(
            handle.join().unwrap().err().unwrap().code,
            "LOGIN_CANCELLED"
        );
        native::preflight().unwrap();
        let handle = thread::spawn(|| prompt(LIFETIME));
        let next = wait_token();
        assert_ne!(ticket, next);
        closed(&ticket, &synthetic(".chaoxing.com"));
        assert!(native::preflight().is_err());
        closed(&next, &synthetic(".chaoxing.com"));
        assert!(handle.join().unwrap().is_ok());
        native::preflight().unwrap();
        assert!(prompt(Duration::ZERO).is_err());
        native::preflight().unwrap();
    }
    #[test]
    fn claimed_timeout_blocks_reuse_until_native_cleanup() {
        let _guard = native::TEST_LOCK.lock().unwrap();
        let handle = thread::spawn(|| prompt(Duration::from_millis(250)));
        let ticket = wait_token();
        assert_eq!(handle.join().unwrap().err().unwrap().code, "LOGIN_TIMEOUT");
        assert!(native::preflight().is_err());
        closed(&ticket, &synthetic(".chaoxing.com"));
        native::preflight().unwrap();
    }
}
