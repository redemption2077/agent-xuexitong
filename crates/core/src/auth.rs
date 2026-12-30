//! Account verification and the QR flow (see yjp-jdp and DanMo661 in THIRD_PARTY.md).
use crate::{
    Core, VERSION,
    common::*,
    dom,
    net::*,
    storage::{MIB, Paths, read_private},
};
use scraper::Html;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{cell::Cell, path::Path};

pub(crate) const SESSION: &str = "rust-session.json";
pub(crate) const QR: &str = "rust-qr-session.json";
const LIFETIME: i64 = 260;

#[derive(Serialize, Deserialize)]
pub(crate) struct Session {
    pub identity: Identity,
    pub cookies: Vec<SavedCookie>,
    pub agent: String,
    pub generation: String,
    saved: i64,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Qr {
    at: i64,
    uuid: String,
    enc: String,
    cookies: Vec<SavedCookie>,
    approved: bool,
    ext: String,
    // Older pending challenges have no digest. New ones bind the private image to the
    // authenticated QR state so swapping two profiles' files cannot swap their display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    image_sha256: Option<String>,
    // A renewal must still be replacing exactly the session the user approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replacing: Option<String>,
    #[serde(default)]
    challenge: String,
}
impl Qr {
    fn path(&self) -> Result<&'static str> {
        match self.ext.as_str() {
            "png" => Ok("login-qr.png"),
            "jpg" => Ok("login-qr.jpg"),
            _ => Err(bad()),
        }
    }
    fn check(&self, expected: &str) -> Result<()> {
        require(
            self.challenge == expected,
            "QR_CHANGED",
            "扫码请求已被替换，请使用最新二维码。",
        )
    }
    fn active(&self) -> bool {
        (0..LIFETIME).contains(&now().saturating_sub(self.at))
    }
}

fn identify(h: &Http) -> Result<Identity> {
    let uid = h.cookie("_uid");
    let fid = h.cookie("fid");
    if let (Some(uid), Some(fid)) = (&uid, &fid) {
        let account = h
            .get(format!("{AUTH}/mooc/accountManage"))
            .single()
            .send()?;
        if account.status == 200 {
            let doc = Html::parse_document(account.text()?);
            let id = dom::one(&doc, "#uid");
            if !id.is_empty() {
                require(
                    &id == uid && is_id(uid) && uid != "0" && is_id(fid),
                    "ACCOUNT_UNVERIFIED",
                    "会话与个人资料不一致。",
                )?;
                let schools = doc.select(&dom::sel("#messageFid li")).collect::<Vec<_>>();
                let school = if schools.len() == 1 {
                    schools[0]
                        .children()
                        .find_map(|n| {
                            n.value()
                                .as_text()
                                .map(|s| s.text.trim().to_owned())
                                .filter(|s| !s.is_empty())
                        })
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                return Ok(Identity {
                    uid: id,
                    fid: fid.clone(),
                    name: dom::one(&doc, "#messageName"),
                    school,
                });
            }
        }
    }
    let page = h.get(BASE).text()?;
    let vars = dom::js_vars(&page);
    let Some(id) = vars.get("uid") else {
        return Err(login_required());
    };
    let Some(school_id) = vars.get("fid") else {
        return Err(login_required());
    };
    require(
        is_id(id)
            && id != "0"
            && is_id(school_id)
            && uid.as_ref().is_none_or(|v| v == id)
            && fid.as_ref().is_none_or(|v| v == school_id),
        "ACCOUNT_UNVERIFIED",
        "无法从个人空间确认账号和机构。",
    )?;
    let doc = Html::parse_document(&page);
    let name = doc
        .select(&dom::sel("[aria-label^='账号：']"))
        .next()
        .and_then(|n| n.attr("aria-label"))
        .unwrap_or("")
        .trim_start_matches("账号：")
        .trim()
        .to_owned();
    let school = doc
        .select(&dom::sel("#siteName"))
        .next()
        .map(|n| {
            n.attr("title")
                .map(str::to_owned)
                .unwrap_or_else(|| dom::text(n))
        })
        .unwrap_or_default();
    Ok(Identity {
        uid: id.clone(),
        fid: school_id.clone(),
        name,
        school,
    })
}
fn assert_same(previous: &Identity, current: &Identity) -> Result<()> {
    require(
        previous.uid == current.uid && previous.fid == current.fid,
        "ACCOUNT_CHANGED",
        "登录身份或学校已变化，操作已停止。",
    )
}

pub(crate) struct Client<'a> {
    pub app: &'a Core,
    pub http: Http,
    pub who: Identity,
    pub owner: String,
    pub scope: String,
    pub(crate) action_scope: Option<String>,
    pub(crate) action_validity: Option<std::ops::Range<i64>>,
    pub started: Cell<bool>,
    generation: String,
}
impl<'a> Client<'a> {
    pub fn connect(app: &'a Core, verify: bool) -> Result<Self> {
        let s = app.session()?;
        let http = Http::new(&s.cookies, &s.agent, app.wire()?)?;
        let who = if verify {
            let user = identify(&http)?;
            assert_same(&s.identity, &user)?;
            user
        } else {
            s.identity
        };
        let owner = who.owner()?;
        let scope = fingerprint(&[&owner, &s.generation])?;
        Ok(Self {
            app,
            http,
            who,
            owner,
            scope,
            action_scope: None,
            action_validity: None,
            started: Cell::new(false),
            generation: s.generation,
        })
    }
    pub fn verify_generation(&self) -> Result<()> {
        let current = self.app.session()?;
        assert_same(&self.who, &current.identity)?;
        require(
            current.generation == self.generation,
            "ACCOUNT_CHANGED",
            "已重新登录，请再次核对操作。",
        )
    }
    pub fn begin_write(&self) -> Result<()> {
        self.verify_generation()?;
        // Validation may take long enough to exhaust the shortest batch TTL.
        if let Some(validity) = &self.action_validity {
            require(
                validity.contains(&now()),
                "EXPIRED",
                "批次已过期，未发送本项。",
            )?;
        }
        require(
            !self.started.replace(true),
            "DUPLICATE",
            "同一操作不能重复执行。",
        )
    }
    pub fn term_file(&self) -> String {
        format!("term-{}.json", self.owner)
    }
}
impl Core {
    pub(crate) fn wire(&self) -> Result<Override> {
        match &self.fixture {
            Some(wire) => Ok(wire
                .for_account(self.account_id())?
                .or_else(|| Some(wire.clone()))),
            None => Ok(None),
        }
    }

    pub(crate) fn session(&self) -> Result<Session> {
        let s: Session = self.paths.get(SESSION)?.ok_or_else(login_required)?;
        self.verify_account(&s.identity)?;
        Ok(s)
    }
    pub(crate) fn ensure_no_session(&self) -> Result<()> {
        let file = self.paths.root.join(SESSION);
        require(
            !file.is_symlink() && !file.try_exists()?,
            "ALREADY_LOGGED_IN",
            "此账号已保存登录，请先退出或新建其他账号。",
        )
    }
    pub(crate) fn login_scope(&self, renew: bool) -> Result<Option<String>> {
        if !renew {
            self.ensure_no_session()?;
            return Ok(None);
        }
        let s = self.session()?;
        Ok(Some(fingerprint(&(&s.identity.owner()?, &s.generation))?))
    }
    pub(crate) fn check_scope(&self, replacing: Option<&str>) -> Result<()> {
        require(
            self.login_scope(replacing.is_some())?.as_deref() == replacing,
            "LOGIN_CHANGED",
            "登录已变化，未替换会话。",
        )
    }
    fn save_login(&self, h: &Http, previous: Option<&Identity>, agent: &str) -> Result {
        self.finish_login(h, previous, agent, None)
    }
    pub(crate) fn finish_login(
        &self,
        h: &Http,
        previous: Option<&Identity>,
        agent: &str,
        replacing: Option<&str>,
    ) -> Result {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.check_windows(false)?;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        crate::exam::native::preflight()?;
        self.check_scope(replacing)?;
        let who = identify(h)?;
        if replacing.is_some() {
            assert_same(&self.session()?.identity, &who)?;
        }
        if let Some(old) = previous {
            assert_same(old, &who)?;
        }
        let cookies = h.cookies();
        require(!cookies.is_empty(), "NO_COOKIES", "尚未建立登录会话。")?;
        let s = Session {
            identity: who,
            cookies,
            agent: agent.to_string(),
            generation: random_id()?,
            saved: now(),
        };
        self.check_scope(replacing)?;
        self.paths.check_credential_write()?;
        self.bind_account(&s.identity)?;
        self.paths.put(SESSION, &s)?;
        // Session publication is the commit point. Do not claim renewal failed
        // on a subsequent cleanup error. A stale QR cannot replace this generation.
        let qr_cleared = clear_qr(&self.paths).is_ok();
        let cleaned = replacing.is_none() || self.retire_previews().is_ok();
        Ok(
            json!({"status":"verified","account":s.identity,"account_id":self.account_id(),
            "renewed":replacing.is_some(),"cleanup_pending":!qr_cleared || !cleaned}),
        )
    }
    /// CLI-only migration. The previously installed client and its data are never modified.
    pub fn import_session(&self, path: &Path) -> Result {
        if self.account_id().is_empty() {
            return self.account_core("")?.import_session(path);
        }
        let _guard = self.lock_account()?;
        self.ensure_no_session()?;
        self.paths.check_credential_write()?;
        let raw = read_private(path, 2 * MIB)?;
        let s: Session =
            serde_json::from_slice(&raw).map_err(|_| err("BAD_SESSION", "旧版会话格式不匹配。"))?;
        let h = Http::new(&s.cookies, &s.agent, self.wire()?)?;
        self.save_login(&h, Some(&s.identity), &s.agent)
    }
    pub(crate) fn status(&self, doctor: bool) -> Result {
        let (state, qr, mut credentials) = self.credential_state()?;
        // Check again under the account lock so expiration cannot delete a replacement challenge.
        if qr.as_ref().is_some_and(|q| !q.active())
            && let Ok(_guard) = self.lock_account()
            && self.paths.get::<Qr>(QR)?.is_some_and(|q| !q.active())
        {
            clear_qr(&self.paths)?;
            credentials["qr"] = json!("absent");
        }
        let mut out = json!({"version":VERSION,"stored_session":state.is_some(),"verification":"not_checked",
            "account":state.as_ref().map(|s|s.identity.short()),"qr_pending":qr.is_some_and(|q|q.active()),
            "login_hint": format!("axxt {} --account-id {}", if state.is_some() {"profile"}else{"login"}, self.account_id())});
        out["account_id"] = json!(self.account_id());
        out["account_name"] = json!(self.account_name());
        out["credentials"] = credentials;
        if doctor {
            out["system"] = json!(std::env::consts::OS);
            out["arch"] = json!(std::env::consts::ARCH);
            out["data"] = json!(self.paths.root);
            out["runtime"] = json!("rust");
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            {
                out["system_chromium_detected"] = json!(crate::browser::chromium().is_ok());
            }
            out["tool_count"] = json!(crate::tools().len());
        }
        Ok(out)
    }
    pub(crate) fn start_qr(&self, renew: bool) -> Result {
        let replacing = self.login_scope(renew)?;
        self.paths.check_credential_write()?;
        let wire = self.wire()?;
        if let Some(cookies) = wire.as_ref().and_then(|w| w.demo_cookies()) {
            let h = Http::new(&cookies, "axxt-offline", wire)?;
            let mut data = self.finish_login(&h, None, "axxt-offline", replacing.as_deref())?;
            data["demo"] = json!(true);
            return Ok(data);
        }
        let h = Http::new(&[], AGENT, wire)?;
        let login = format!("{AUTH}/login");
        h.get(&login)
            .query(&[("fid", "-1"), ("refer", BASE)])
            .login()
            .send()?;
        let challenge = h
            .post(format!("{AUTH}/refreshQRCode"))
            .header("Referer", &login)
            .header("X-Requested-With", "XMLHttpRequest")
            .form(&[] as &[(&str, &str); 0])
            .login()
            .json()?;
        let uuid = string(&challenge["uuid"]);
        let enc = string(&challenge["enc"]);
        require(
            !uuid.is_empty() && !enc.is_empty(),
            "NO_QR",
            "登录服务未返回二维码。",
        )?;
        let bytes = h
            .get(format!("{AUTH}/createqr"))
            .query(&[("uuid", uuid.as_str()), ("fid", "-1")])
            .header("Referer", &login)
            .header("X-Requested-With", "XMLHttpRequest")
            .login()
            .limit(MIB)
            .send()?
            .bytes;
        let ext = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            "jpg"
        } else {
            return Err(err("NO_QR", "无效的二维码图像。"));
        };
        let state = Qr {
            at: now(),
            uuid,
            enc,
            cookies: h.cookies(),
            approved: false,
            ext: ext.into(),
            image_sha256: Some(digest(&bytes)),
            replacing,
            challenge: random_id()?,
        };
        clear_qr(&self.paths)?;
        self.paths.write(state.path()?, &bytes)?;
        if let Err(e) = self.paths.put(QR, &state) {
            clear_qr(&self.paths)?;
            return Err(e);
        }
        Ok(
            json!({"status":"waiting","challenge":state.challenge,"renew":renew,"account_id":self.account_id(),"path":self.paths.root.join(state.path()?),"expires_in":LIFETIME,
            "instruction":"用本人设备扫码。请勿上传或转发二维码。"}),
        )
    }
    pub fn qr_image(&self) -> Result<Vec<u8>> {
        self.qr_image_for("")
    }
    pub fn qr_image_for(&self, challenge: &str) -> Result<Vec<u8>> {
        if self.account_id().is_empty() {
            return self.account_core("")?.qr_image_for(challenge);
        }
        self.check_account()?;
        let state = self
            .paths
            .get::<Qr>(QR)?
            .filter(Qr::active)
            .ok_or_else(|| err("NO_QR", "没有有效的登录二维码。"))?;
        state.check(challenge)?;
        self.check_scope(state.replacing.as_deref())?;
        let bytes = read_private(&self.paths.root.join(state.path()?), MIB)?;
        require(
            state.image_sha256.is_none_or(|d| d == digest(&bytes)),
            "QR_IMAGE_CHANGED",
            "登录二维码与本次扫码不匹配，请重新申请。",
        )?;
        Ok(bytes)
    }
    pub(crate) fn poll_qr(&self, challenge: &str) -> Result {
        let Some(mut state) = self.paths.get::<Qr>(QR)? else {
            self.ensure_no_session()?;
            return Err(err("NO_QR", "没有正在等待的二维码。"));
        };
        state.check(challenge)?;
        self.check_scope(state.replacing.as_deref())?;
        if !state.active() {
            clear_qr(&self.paths)?;
            return Err(err("EXPIRED", "二维码已过期。"));
        }
        let h = Http::new(&state.cookies, AGENT, self.wire()?)?;
        if !state.approved {
            let result = h
                .post(format!("{AUTH}/getauthstatus/v2"))
                .header("Referer", &format!("{AUTH}/login"))
                .header("X-Requested-With", "XMLHttpRequest")
                .form(&[
                    ("uuid", state.uuid.as_str()),
                    ("enc", &state.enc),
                    ("doubleFactorLogin", "0"),
                ])
                .login()
                .json()?;
            state.cookies = h.cookies();
            state.approved = truth(&result["status"]);
            self.paths.put(QR, &state)?;
            if !state.approved {
                return match string(&result["type"]).as_str() {
                    "2" => {
                        clear_qr(&self.paths)?;
                        Err(err("EXPIRED", "二维码已失效。"))
                    }
                    "4" => Ok(json!({"status":"confirm_on_phone"})),
                    _ => Ok(json!({"status":"waiting"})),
                };
            }
        }
        let saved = self.finish_login(&h, None, AGENT, state.replacing.as_deref());
        if matches!(&saved, Err(e) if matches!(e.code, "ACCOUNT_CHANGED" | "ACCOUNT_EXISTS" | "ACCOUNT_UNVERIFIED"))
        {
            clear_qr(&self.paths)?;
        }
        saved
    }
    pub(crate) fn cancel_challenge(&self, challenge: &str) -> Result {
        if let Some(qr) = self.paths.get::<Qr>(QR)? {
            qr.check(challenge)?;
        }
        clear_qr(&self.paths)?;
        Ok(json!({"state":"cancelled","session_removed":false,"account_id":self.account_id()}))
    }
    pub fn cancel_login(&self) -> Result<()> {
        if self.account_id().is_empty() {
            return self.account_core("")?.cancel_login();
        }
        let _guard = self.lock_account()?;
        self.paths.get::<Qr>(QR)?;
        clear_qr(&self.paths)
    }
    pub(crate) fn logout(&self) -> Result {
        // A process started with a missing or incorrect key must not clear another login.
        let (existing, _, _) = self.credential_state()?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.check_windows(true)?;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            crate::exam::native::preflight()?;
            self.clear_mobile_windows(true)?;
        }
        // Legacy installations have no registry binding yet. Keep this identity reserved
        // when the session is removed so the retained inbox cannot be reassigned.
        if let Some(existing) = existing {
            self.bind_account(&existing.identity)?;
        }
        self.clear_history()?;
        self.paths.remove("places.json")?;
        self.paths.remove("message-bookmarks.json")?;
        self.paths.remove("course-archive.json")?;
        self.paths.remove("notice-state.json")?;
        self.clear_scan_cache();
        self.paths.remove("forum-follows.json")?;
        self.clear_links()?;
        clear_qr(&self.paths)?;
        self.paths.remove(SESSION)?;
        if self.is_demo() {
            self.paths.remove("demo-exam.json")?;
            self.paths.remove("demo-exam-completed")?;
        }
        for item in std::fs::read_dir(self.paths.root())? {
            let name = item?.file_name().to_string_lossy().into_owned();
            if let Some(k) = name
                .strip_prefix("term-")
                .and_then(|s| s.strip_suffix(".json"))
                && k.len() == 64
                && k.bytes().all(|b| b.is_ascii_hexdigit())
            {
                self.paths.remove(&name)?;
            }
        }
        Ok(
            json!({"local_session":"removed","note":"已退出当前账号，保留待交文件、下载、本机笔记、错题本、书架与日程。"}),
        )
    }
}
fn clear_qr(paths: &Paths) -> Result<()> {
    for n in [QR, "login-qr.png", "login-qr.jpg"] {
        paths.remove(n)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::{
        blocking::Request,
        header::{HeaderMap, SET_COOKIE},
    };
    use std::{
        io::Cursor,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    struct QrService(AtomicUsize);
    impl Wire for QrService {
        fn exchange(&self, r: Request) -> Result<Stream> {
            let mut headers = HeaderMap::new();
            let bytes = match r.url().path() {
                "/login" => b"start".to_vec(),
                "/refreshQRCode" => json!({"uuid":"untrusted-id","enc":"private"})
                    .to_string()
                    .into_bytes(),
                "/createqr" => b"\x89PNG\r\n\x1a\nfake".to_vec(),
                "/getauthstatus/v2" => {
                    if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                        json!({"status":0,"type":"4"}).to_string().into_bytes()
                    } else {
                        headers.append(
                            SET_COOKIE,
                            "_uid=123; Domain=chaoxing.com; Path=/; Secure; HttpOnly"
                                .parse()
                                .unwrap(),
                        );
                        headers.append(
                            SET_COOKIE,
                            "fid=42; Domain=chaoxing.com; Path=/; Secure"
                                .parse()
                                .unwrap(),
                        );
                        json!({"status":true,"url":"https://not-a-service.invalid/collect"})
                            .to_string()
                            .into_bytes()
                    }
                }
                "/mooc/accountManage" => {
                    b"<span id='uid'>123</span><span id='messageName'>User</span>".to_vec()
                }
                _ => panic!("unexpected route"),
            };
            Ok(Stream {
                status: 200,
                headers,
                body: Box::new(Cursor::new(bytes)),
            })
        }
    }
    #[test]
    fn qr_survives_a_switch_without_reassigning_the_identity() {
        let tmp = tempfile::tempdir().unwrap();
        let app = Core {
            paths: Paths::new(tmp.path().join("app"), tmp.path().join("out")).unwrap(),
            fixture: Some(Arc::new(QrService(AtomicUsize::new(1)))),
        };
        let start = app.call("login_qr", json!({}));
        let pinned = app
            .account_core(start["data"]["account_id"].as_str().unwrap())
            .unwrap();
        let second = app.call(
            "account_create",
            json!({"name":"另一个账号", "activate":true}),
        );
        let id = second["data"]["id"].as_str().unwrap();
        assert_ne!(pinned.account_id(), id);
        assert!(
            pinned
                .qr_image_for(start["data"]["challenge"].as_str().unwrap())
                .is_ok()
        );
        assert!(app.qr_image().is_err());
        assert_eq!(app.call("login_poll", json!({}))["error"]["code"], "NO_QR");
        assert_eq!(
            pinned.call(
                "login_poll",
                json!({"challenge":start["data"]["challenge"]})
            )["data"]["status"],
            "verified"
        );
        assert_eq!(
            app.call("status", json!({}))["data"]["stored_session"],
            false
        );
        let next = app.call("login_qr", json!({}));
        assert_eq!(next["data"]["account_id"], id);
        // The second synthetic QR resolves to the same identity. Never keep duplicate logins.
        assert_eq!(
            app.call("login_poll", json!({"challenge":next["data"]["challenge"]}))["error"]["code"],
            "ACCOUNT_EXISTS"
        );
        assert!(app.qr_image().is_err());
        assert!(app.account_core(id).unwrap().session().is_err());
        assert!(pinned.session().is_ok());
    }

    #[test]
    fn qr_flow_uses_only_fixed_account_endpoint() {
        let tmp = tempfile::tempdir().unwrap();
        let app = Core {
            paths: Paths::new(tmp.path().join("app"), tmp.path().join("out")).unwrap(),
            fixture: Some(Arc::new(QrService(AtomicUsize::new(0)))),
        };
        let qr = app.call("login_qr", json!({}));
        assert_eq!(qr["ok"], true, "{qr}");
        assert!(!qr.to_string().contains("untrusted-id"));
        let key = qr["data"]["challenge"].as_str().unwrap();
        assert!(app.qr_image_for(key).is_ok());
        assert_eq!(app.qr_image().unwrap_err().code, "QR_CHANGED");
        assert_eq!(
            app.call("login_poll", json!({}))["error"]["code"],
            "QR_CHANGED"
        );
        assert_eq!(
            app.call("login_poll", json!({"challenge":qr["data"]["challenge"]}))["data"]["status"],
            "confirm_on_phone"
        );
        assert!(app.session().is_err());
        let done = app.call("login_poll", json!({"challenge":key}));
        assert_eq!(done["data"]["status"], "verified", "{done}");
        assert!(app.qr_image().is_err());
        assert_eq!(app.session().unwrap().identity.fid, "42");
        assert_eq!(app.call("logout", json!({}))["ok"], true);
        assert!(app.session().is_err());
    }
    #[test]
    fn encrypted_qr_survives_pending_confirmation_and_ends_in_an_encrypted_session() {
        use std::{fs, io::Write};
        let tmp = tempfile::tempdir().unwrap();
        let mut key = tempfile::NamedTempFile::new_in(tmp.path()).unwrap();
        key.write_all(&[127; 32]).unwrap();
        let mut paths = Paths::new(tmp.path().join("app"), tmp.path().join("out")).unwrap();
        paths.key_file = Some(key.path().into());
        let app = Core {
            paths,
            fixture: Some(Arc::new(QrService(AtomicUsize::new(0)))),
        };
        let qr = app.call("login_qr", json!({}));
        assert_eq!(qr["ok"], true, "{qr}");
        let pending = fs::read(app.paths.root.join(QR)).unwrap();
        assert!(serde_json::from_slice::<Qr>(&pending).is_err());
        assert!(!String::from_utf8_lossy(&pending).contains("untrusted-id"));
        assert_eq!(
            app.call("status", json!({}))["data"]["credentials"]["qr"],
            "aes_256_gcm"
        );
        let id = qr["data"]["challenge"].as_str().unwrap();
        let original = app.qr_image_for(id).unwrap();
        app.paths.write("login-qr.png", b"different").unwrap();
        assert_eq!(app.qr_image_for(id).unwrap_err().code, "QR_IMAGE_CHANGED");
        app.paths.write("login-qr.png", &original).unwrap();
        let mut missing = app.clone();
        missing.paths.key_file = None;
        assert_eq!(
            missing.cancel_login().unwrap_err().code,
            "CREDENTIAL_KEY_REQUIRED"
        );
        for operation in ["login_qr", "login_poll", "logout"] {
            assert_eq!(
                missing.call(operation, json!({}))["error"]["code"],
                "CREDENTIAL_KEY_REQUIRED"
            );
        }
        assert_eq!(
            app.credential_command("decrypt").unwrap_err().code,
            "CREDENTIAL_QR_PENDING"
        );
        assert_eq!(fs::read(app.paths.root.join(QR)).unwrap(), pending);
        assert_eq!(
            app.call("login_poll", json!({"challenge":qr["data"]["challenge"]}))["data"]["status"],
            "confirm_on_phone"
        );
        assert_ne!(fs::read(app.paths.root.join(QR)).unwrap(), pending);
        assert_eq!(
            app.call("login_poll", json!({"challenge":qr["data"]["challenge"]}))["data"]["status"],
            "verified"
        );
        assert!(!app.paths.root.join(QR).exists());
        assert!(!app.paths.root.join("login-qr.png").exists());
        assert_eq!(app.session().unwrap().identity.fid, "42");
        assert_eq!(
            app.credential_command("status").unwrap(),
            json!({
                "mode":"aes_256_gcm", "qr":"absent", "session":"aes_256_gcm"
            })
        );
        let sealed = fs::read(app.paths.root.join(SESSION)).unwrap();
        assert!(serde_json::from_slice::<Session>(&sealed).is_err());
        assert!(!String::from_utf8_lossy(&sealed).contains("chaoxing.com"));
        assert_eq!(app.call("logout", json!({}))["ok"], true);
        assert!(!app.paths.root.join(SESSION).exists());
        assert!(key.path().exists());
    }

    #[test]
    fn renewing_checks_the_exact_generation_and_account_before_replacing_login() {
        let demo = Core::demo().unwrap();
        let a = demo.account_core("primary").unwrap();
        let b = demo.account_core("demo2").unwrap();
        let prior = a.session().unwrap();
        let other = b.session().unwrap();
        let wrong = Http::new(&other.cookies, &other.agent, b.wire().unwrap()).unwrap();
        let scope = a.login_scope(true).unwrap().unwrap();
        let file = a.paths.root.join(SESSION);
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!(
            a.finish_login(&wrong, None, &other.agent, Some(&scope))
                .unwrap_err()
                .code,
            "ACCOUNT_CHANGED"
        );
        assert_eq!(
            a.finish_login(&wrong, None, &other.agent, Some("obsolete"))
                .unwrap_err()
                .code,
            "LOGIN_CHANGED"
        );
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        let pending = a.call(
            "prepare_checkin",
            json!({"course":"11:21","activity_id":"50"}),
        );
        assert_eq!(pending["data"]["state"], "preview");
        let done = a.call("login_qr", json!({"renew":true}));
        assert_eq!(done["data"]["renewed"], true);
        assert_eq!(done["data"]["cleanup_pending"], false);
        let fresh = a.session().unwrap();
        assert_eq!(
            fresh.identity.owner().unwrap(),
            prior.identity.owner().unwrap()
        );
        assert_ne!(fresh.generation, prior.generation);
        assert_eq!(b.session().unwrap().generation, other.generation);
        let lookup = json!({"ticket":pending["data"]["ticket"]});
        assert_eq!(a.call("actions", lookup)["data"][0]["state"], "expired");
        let confirm =
            json!({"ticket":pending["data"]["ticket"],"target":pending["data"]["target"]});
        assert_eq!(
            a.call("confirm", confirm)["error"]["code"],
            "UNKNOWN_TICKET"
        );
        assert_eq!(
            a.call("login_qr", json!({}))["error"]["code"],
            "ALREADY_LOGGED_IN"
        );
        assert_eq!(b.call("logout", json!({}))["ok"], true);
        assert_eq!(
            b.call("login_qr", json!({"renew":true}))["error"]["code"],
            "LOGIN_REQUIRED"
        );
    }

    #[test]
    fn qr_renewal_is_cancellable_and_cannot_approve_another_tabs_request() {
        let tmp = tempfile::tempdir().unwrap();
        let app = Core {
            paths: Paths::new(tmp.path().join("app"), tmp.path().join("files")).unwrap(),
            fixture: Some(Arc::new(QrService(AtomicUsize::new(1)))),
        };
        let first = app.call("login_qr", json!({}));
        let wait = json!({"challenge":first["data"]["challenge"]});
        assert_eq!(
            app.call("login_poll", wait.clone())["data"]["renewed"],
            false
        );
        let raw = std::fs::read(app.paths.root.join(SESSION)).unwrap();
        let renew = app.call("login_qr", json!({"renew":true}));
        let key = renew["data"]["challenge"].as_str().unwrap();
        assert_eq!(key.len(), 32);
        assert_ne!(wait["challenge"], key);
        assert!(app.qr_image_for(key).is_ok());
        assert_eq!(app.qr_image_for("other").unwrap_err().code, "QR_CHANGED");
        assert_eq!(
            app.call("login_poll", json!({}))["error"]["code"],
            "QR_CHANGED"
        );
        assert_eq!(
            app.call("login_cancel", wait.clone())["error"]["code"],
            "QR_CHANGED"
        );
        assert_eq!(app.call("login_poll", wait)["error"]["code"], "QR_CHANGED");
        assert_eq!(
            app.call("login_cancel", json!({"challenge":key}))["data"]["session_removed"],
            false
        );
        assert_eq!(std::fs::read(app.paths.root.join(SESSION)).unwrap(), raw);
        assert!(app.qr_image().is_err());
        let renew = app.call("login_qr", json!({"renew":true}));
        let answer = app.call(
            "login_poll",
            json!({"challenge":renew["data"]["challenge"]}),
        );
        assert_eq!(answer["data"]["renewed"], true);
        assert_ne!(std::fs::read(app.paths.root.join(SESSION)).unwrap(), raw);
    }

    #[test]
    fn expired_qr_removed_on_status() {
        let app = Core::demo().unwrap();
        let qr = Qr {
            at: now() - 300,
            uuid: "unused".into(),
            enc: "unused".into(),
            approved: false,
            ext: "png".into(),
            image_sha256: None,
            replacing: None,
            challenge: "expired".into(),
            cookies: vec![],
        };
        app.paths.put(QR, &qr).unwrap();
        app.paths.write(qr.path().unwrap(), b"dummy").unwrap();
        assert_eq!(app.call("status", json!({}))["data"]["qr_pending"], false);
        assert!(!app.paths.root().join(QR).exists());
        assert!(!app.paths.root().join(qr.path().unwrap()).exists());
    }
}
