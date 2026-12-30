//! Scoped companion requests and explicitly approved handoffs. Each device sees only
//! its own requests and cannot browse host files, credentials or other profiles.
//! Invitations, device tokens and operator keys are never returned through MCP.
pub(crate) mod delivery;
mod location;
use crate::{
    Core,
    common::*,
    storage::{self, MAX_UPLOAD},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

const PAIRS: &str = "paired-devices.json";
const REMOTE: &str = "companion.json";
const SERVER_KEY: &str = "operator.json";
const TLS_KEY: &str = "link-certificate.json";
const TTL: i64 = 900;

#[derive(Serialize, Deserialize, Clone)]
pub struct LinkCertificate {
    pub address: String,
    pub certificate: String,
    pub private_key: String,
}
// Before multiple accounts existed, every pairing belonged to the original profile.
fn primary_account() -> String {
    "primary".into()
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Remote {
    #[serde(default = "primary_account")]
    pub account_id: String,
    pub url: String,
    pub certificate: String,
    pub device_id: String,
    pub name: String,
    pub token: String,
}
#[derive(Serialize, Deserialize)]
struct Invitation {
    digest: String,
    expires: i64,
}
#[derive(Serialize, Deserialize)]
struct Device {
    id: String,
    name: String,
    digest: String,
    paired: i64,
}
impl Device {
    fn summary(&self) -> Value {
        json!({"id":self.id,"name":self.name,"paired":self.paired})
    }
}
#[derive(Serialize, Deserialize)]
struct Transfer {
    request_id: String,
    device_id: String,
    reason: String,
    kind: String,
    state: String,
    expires: i64,
    file: Option<Value>,
    #[serde(default)]
    binding: String,
    #[serde(default)]
    handle: Option<location::Handle>,
}
impl Transfer {
    fn summary(&self) -> Value {
        json!({"request_id":self.request_id,"device_id":self.device_id,"reason":self.reason,"kind":self.kind,"state":self.state,"expires":self.expires,"file":self.file})
    }
}
#[derive(Serialize, Deserialize, Default)]
struct Database {
    invite: Option<Invitation>,
    devices: Vec<Device>,
    queue: Vec<Transfer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    orders: Vec<delivery::Order>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    receipts: Vec<delivery::Receipt>,
}
fn denied() -> Problem {
    err("FORBIDDEN", "配对凭据无效、已使用或已撤销。")
}
fn match_token(hash: &str, key: &str) -> bool {
    key.len() == 32 && bool::from(hash.as_bytes().ct_eq(digest(key).as_bytes()))
}
fn validate_line(raw: &str, max: usize) -> Result<()> {
    require(
        !raw.trim().is_empty() && raw == clean(raw, max) && !raw.chars().any(char::is_control),
        "INVALID_INPUT",
        "请输入不含敏感链接的简短单行文字。",
    )
}
impl Database {
    fn purge(&mut self) {
        let t = now();
        self.purge_deliveries(t);
        if self.invite.as_ref().is_some_and(|v| v.expires <= t) {
            self.invite = None;
        }
        for r in &mut self.queue {
            if r.expires <= t
                && (r.state == "waiting" || r.kind == "location" && r.state == "received")
            {
                r.handle = None;
                r.state = "expired".into();
            }
        }
        self.queue.retain(|r| r.expires > t - 86400);
    }
    fn revoke(&mut self, id: &str) -> Result {
        require(
            self.devices.iter().any(|dev| dev.id == id),
            "NOT_FOUND",
            "没有该设备。",
        )?;
        self.devices.retain(|v| v.id != id);
        self.queue.retain(|r| r.device_id != id);
        self.revoke_deliveries(id);
        Ok(json!({"revoked":true}))
    }
    fn device(&self, secret: &str) -> Result<&Device> {
        self.devices
            .iter()
            .find(|d| match_token(&d.digest, secret))
            .ok_or_else(denied)
    }
}
impl Core {
    // The listener, operator credential and device role belong to this installation.
    // Remote credentials, invitations, pending requests and files belong to a profile.
    pub fn companion_mode(&self) -> Result<bool> {
        Ok(self
            .host_paths()
            .get::<bool>("companion-mode.json")?
            .unwrap_or(false))
    }
    pub fn set_companion_mode(&self, enabled: bool) -> Result<()> {
        self.host_paths().put("companion-mode.json", &enabled)
    }
    pub fn operator_key(&self) -> Result<String> {
        let _lock = self.host_paths().lock("operator.lock")?;
        if let Some(s) = self.host_paths().get::<String>(SERVER_KEY)? {
            require(s.len() == 32, "BAD_STATE", "服务访问密钥格式异常。")?;
            return Ok(s);
        }
        let s = random_id()?;
        self.host_paths().put(SERVER_KEY, &s)?;
        Ok(s)
    }
    pub fn certificate(
        &self,
        address: &str,
        make: impl FnOnce() -> Result<LinkCertificate>,
    ) -> Result<LinkCertificate> {
        let _lock = self.host_paths().lock("cert.lock")?;
        if let Some(c) = self.host_paths().get::<LinkCertificate>(TLS_KEY)?
            && c.address == address
        {
            return Ok(c);
        }
        let cert = make()?;
        self.host_paths().put(TLS_KEY, &cert)?;
        Ok(cert)
    }
    fn link_profile(&self) -> Result<Self> {
        if self.account_id().is_empty() {
            self.account_core("")
        } else {
            Ok(self.clone())
        }
    }
    pub fn companion(&self) -> Result<Option<Remote>> {
        self.link_profile()?.paths.get(REMOTE)
    }
    pub fn save_companion(&self, remote: &Remote) -> Result<()> {
        let profile = self.link_profile()?;
        let _account = profile.lock_account()?;
        let _lock = profile.paths.lock("companion.lock")?;
        require(
            profile.paths.get::<Remote>(REMOTE)?.is_none(),
            "ALREADY_PAIRED",
            "请先断开原有连接。",
        )?;
        profile.paths.put(REMOTE, remote)
    }
    pub fn forget(&self) -> Result<()> {
        self.forget_if(None)
    }
    /// A slow unpair response must not remove a replacement connection.
    pub fn forget_device(&self, expected: &Remote) -> Result<()> {
        self.forget_if(Some(expected))
    }
    fn forget_if(&self, expected: Option<&Remote>) -> Result<()> {
        let profile = self.link_profile()?;
        let _account = profile.lock_account()?;
        let _lock = profile.paths.lock("companion.lock")?;
        if expected.is_some() && profile.paths.get::<Remote>(REMOTE)?.as_ref() != expected {
            return Err(err("STALE", "设备连接已改变，请刷新后重试。"));
        }
        profile.links(true, |db| {
            db.receipts.clear();
            Ok(())
        })?;
        profile.paths.remove(REMOTE)
    }
    // External calls do not pass through Core::run's account lock. Take that lock once
    // here and retain the same profile through validation, staging and queue updates.
    fn update_links<T>(&self, f: impl FnOnce(&Core, &mut Database) -> Result<T>) -> Result<T> {
        let profile = self.link_profile()?;
        let _account = profile.lock_account()?;
        profile.links(true, |d| f(&profile, d))
    }
    fn links<T>(&self, write: bool, f: impl FnOnce(&mut Database) -> Result<T>) -> Result<T> {
        let _lock = self.paths.lock("links.lock")?;
        let mut data = self.paths.get::<Database>(PAIRS)?.unwrap_or_default();
        let before = write.then(|| data.handoff_files());
        data.purge();
        let result = f(&mut data)?;
        if let Some(files) = before {
            if data.invite.is_none()
                && data.devices.is_empty()
                && data.queue.is_empty()
                && data.orders.is_empty()
                && data.receipts.is_empty()
            {
                self.paths.remove(PAIRS)?;
            } else {
                self.paths.put(PAIRS, &data)?;
            }
            for retired in files.difference(&data.handoff_files()) {
                self.paths.remove(retired)?;
            }
        }
        Ok(result)
    }
    pub(crate) fn clear_links(&self) -> Result<()> {
        let _lock = self.paths.lock("links.lock")?;
        if let Some(db) = self.paths.get::<Database>(PAIRS)? {
            for name in db.handoff_files() {
                self.paths.remove(&name)?;
            }
        }
        self.paths.remove(PAIRS)
    }
    /// Reject foreign or unknown credentials before opening a profile's writable locks.
    /// Each operation rechecks the grant under links.lock, including after reading a body.
    pub fn link_account(&self, id: &str, secret: &str, enrolling: bool) -> Result<Self> {
        if !crate::valid_account_id(id) {
            return Err(denied());
        }
        let account = self.account_core(id).map_err(|_| denied())?;
        let db = account
            .paths
            .get::<Database>(PAIRS)
            .map_err(|_| denied())?
            .ok_or_else(denied)?;
        if enrolling {
            if !db
                .invite
                .is_some_and(|i| i.expires > now() && match_token(&i.digest, secret))
            {
                return Err(denied());
            }
        } else {
            db.device(secret)?;
        }
        Ok(account)
    }
    pub fn invite(&self) -> Result<String> {
        self.update_links(|_, d| {
            require(
                d.devices.len() < 16,
                "LIMIT",
                "已达到配对设备上限，请移除不用的设备。",
            )?;
            let key = random_id()?;
            d.invite = Some(Invitation {
                digest: digest(&key),
                expires: now() + 180,
            });
            Ok(key)
        })
    }
    pub fn cancel_invite(&self) -> Result<()> {
        self.update_links(|_, d| {
            d.invite = None;
            Ok(())
        })
    }
    pub fn enroll(&self, key: &str, name: &str) -> Result {
        validate_line(name, 64)?;
        self.update_links(|_, d| {
            if !d
                .invite
                .as_ref()
                .is_some_and(|i| match_token(&i.digest, key))
            {
                return Err(denied());
            }
            d.invite = None;
            let token = random_id()?;
            let device = Device {
                id: random_id()?,
                name: name.to_owned(),
                digest: digest(&token),
                paired: now(),
            };
            let grant = json!({"device_id":device.id,"name":device.name,"token":token});
            d.devices.push(device);
            Ok(grant)
        })
    }
    pub fn revoke(&self, id: &str) -> Result {
        self.update_links(|_, d| d.revoke(id))
    }
    pub fn unpair(&self, key: &str) -> Result {
        self.update_links(|_, d| {
            let id = d.device(key)?.id.clone();
            d.revoke(&id)
        })
    }
    pub(crate) fn devices(&self) -> Result {
        self.links(false, |d| {
            Ok(json!({"items":d.devices.iter().map(Device::summary).collect::<Vec<_>>()}))
        })
    }
    pub(crate) fn request_file(&self, id: String, reason: String, kind: &str) -> Result {
        validate_line(&reason, 240)?;
        require(
            matches!(kind, "file" | "photo"),
            "INVALID_INPUT",
            "请选择文件或照片。",
        )?;
        self.links(true, |d| {
            require(
                d.devices.iter().any(|v| v.id == id),
                "NOT_FOUND",
                "设备未配对。",
            )?;
            require(
                d.queue.len() < 256
                    && d.queue
                        .iter()
                        .filter(|v| v.device_id == id && v.state == "waiting")
                        .count()
                        < 12,
                "LIMIT",
                "待处理请求过多。",
            )?;
            let t = Transfer {
                request_id: random_id()?,
                device_id: id,
                reason,
                kind: kind.into(),
                state: "waiting".into(),
                expires: now() + TTL,
                file: None,
                binding: String::new(),
                handle: None,
            };
            let v = t.summary();
            d.queue.push(t);
            Ok(v)
        })
    }
    pub(crate) fn transfer_status(&self, id: &str, cancel: bool) -> Result {
        self.links(cancel,|d|{
            if id.is_empty()&&!cancel{return Ok(json!({"items":d.queue.iter().rev().take(30).map(Transfer::summary).collect::<Vec<_>>()}));}
            let t=d.queue.iter_mut().find(|r|r.request_id==id).ok_or_else(||err("NOT_FOUND","未找到设备请求。"))?;
            if cancel{require(t.state=="waiting"||(t.kind=="location"&&t.state=="received"),"NOT_PENDING","请求已经结束。")?;t.handle=None;t.state="cancelled".into();}
            Ok(t.summary())
        })
    }
    pub fn pending(&self, token: &str) -> Result {
        self.link_profile()?.links(false, |d| {
            let dev = d.device(token)?;
            let list = d
                .queue
                .iter()
                .filter(|v| v.device_id == dev.id && v.state == "waiting")
                .map(Transfer::summary)
                .collect::<Vec<_>>();
            Ok(json!({"device":dev.summary(),"items":list}))
        })
    }
    pub fn fulfill(&self, token: &str, id: &str, document: Option<(&str, &[u8])>) -> Result {
        self.update_links(|profile, d| {
            let device = d.device(token)?.id.clone();
            let t = d
                .queue
                .iter_mut()
                .find(|t| t.device_id == device && t.request_id == id && t.state == "waiting")
                .ok_or_else(denied)?;
            if let Some((name, bytes)) = document {
                require(
                    matches!(t.kind.as_str(), "file" | "photo"),
                    "BAD_FILE",
                    "定位请求不接收文件。",
                )?;
                if t.kind == "photo" {
                    let ok = match name
                        .rsplit('.')
                        .next()
                        .unwrap_or("")
                        .to_lowercase()
                        .as_str()
                    {
                        "jpeg" | "jpg" => bytes.starts_with(b"\xff\xd8\xff"),
                        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
                        _ => false,
                    };
                    require(ok, "BAD_FILE", "请使用 PNG 或 JPEG 照片。")?;
                }
                let file = profile.stage_locked(name, bytes)?;
                t.file = Some(
                    json!({"name":file["name"],"bytes":file["bytes"],"sha256":file["sha256"]}),
                );
                t.state = "received".into();
            } else {
                t.state = "declined".into();
            }
            Ok(json!({"state":t.state,"request_id":t.request_id}))
        })
    }
    pub fn stage_bytes(&self, name: &str, bytes: &[u8]) -> Result {
        let profile = self.link_profile()?;
        let _account = profile.lock_account()?;
        profile.stage_locked(name, bytes)
    }
    fn stage_locked(&self, name: &str, bytes: &[u8]) -> Result {
        require(
            storage::allowed_attachment(name) && name == clean(name, 210),
            "BAD_FILE",
            "文件名或类型不可用。",
        )?;
        let mut file = storage::store(
            &self.paths.inbox()?,
            name,
            bytes,
            MAX_UPLOAD,
            Some(bytes.len() as u64),
        )?;
        let actual = std::path::Path::new(file["path"].as_str().ok_or_else(bad)?)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(bad)?
            .to_string();
        file["name"] = json!(actual);
        file["uploaded"] = json!(false);
        Ok(file)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delegation_is_narrow_and_revocable() {
        let c = Core::demo().unwrap();
        let key = c.invite().unwrap();
        let token = string(&c.enroll(&key, "手机").unwrap()["token"]);
        assert!(c.enroll(&key, "重放").is_err());
        let devices = c.devices().unwrap();
        let id = string(&devices["items"][0]["id"]);
        assert!(!devices.to_string().contains(&token));
        let other = string(&c.enroll(&c.invite().unwrap(), "平板").unwrap()["token"]);
        let req = c
            .request_file(id.clone(), "课堂附件".into(), "file")
            .unwrap();
        let rid = string(&req["request_id"]);
        assert!(
            c.pending(&other).unwrap()["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(c.fulfill(&other, &rid, None).is_err());
        assert!(c.fulfill(&token, &rid, Some(("../a.pdf", b"bad"))).is_err());
        c.fulfill(&token, &rid, Some(("notes.pdf", b"file")))
            .unwrap();
        assert!(
            c.fulfill(&token, &rid, Some(("notes.pdf", b"again")))
                .is_err()
        );
        let out = c.transfer_status(&rid, false).unwrap();
        assert_eq!(out["file"]["name"], "notes.pdf");
        assert_eq!(out["state"], "received");
        c.revoke(&id).unwrap();
        assert!(c.pending(&token).is_err());
    }
    #[test]
    fn direct_writes_follow_the_selected_profile_and_never_rebind_a_fixed_profile() {
        let c = Core::demo().unwrap();
        let primary = c.account_core("primary").unwrap();
        let other = c.account_core("demo2").unwrap();
        assert_eq!(
            c.call("account_switch", json!({"account_id":"demo2"}))["ok"],
            true
        );
        c.stage_bytes("second.pdf", b"other").unwrap();
        let grant = c.enroll(&c.invite().unwrap(), "平板").unwrap();
        let token = grant["token"].as_str().unwrap();
        assert!(primary.pending(token).is_err());
        assert!(other.pending(token).is_ok());
        assert_eq!(primary.call("inbox", json!({}))["data"]["files"], json!([]));
        assert_eq!(
            other.call("inbox", json!({}))["data"]["files"][0]["name"],
            "second.pdf"
        );
        assert_eq!(
            c.call("account_switch", json!({"account_id":"primary"}))["ok"],
            true
        );
        assert!(c.unpair(token).is_err());
        assert!(other.unpair(token).is_ok());
        let old = Remote {
            account_id: "primary".into(),
            url: "https://example.invalid".into(),
            certificate: String::new(),
            device_id: random_id().unwrap(),
            token: random_id().unwrap(),
            name: "设备".into(),
        };
        other.save_companion(&old).unwrap();
        assert!(c.companion().unwrap().is_none());
        other.forget().unwrap();
        let replacement = Remote {
            token: random_id().unwrap(),
            ..old.clone()
        };
        other.save_companion(&replacement).unwrap();
        assert!(other.forget_device(&old).is_err());
        assert!(other.companion().unwrap() == Some(replacement));
    }
    #[test]
    fn decline_expiry_cancel() {
        let c = Core::demo().unwrap();
        let token = string(&c.enroll(&c.invite().unwrap(), "手机").unwrap()["token"]);
        let id = string(&c.devices().unwrap()["items"][0]["id"]);
        for mode in 0..3 {
            let r = c.request_file(id.clone(), "图片".into(), "photo").unwrap();
            let rid = string(&r["request_id"]);
            match mode {
                0 => {
                    c.fulfill(&token, &rid, None).unwrap();
                }
                1 => {
                    c.transfer_status(&rid, true).unwrap();
                }
                _ => {
                    c.links(true, |d| {
                        d.queue.last_mut().unwrap().expires = now() - 1;
                        Ok(())
                    })
                    .unwrap();
                }
            }
            assert!(
                c.fulfill(&token, &rid, Some(("photo.jpg", b"\xff\xd8\xffx")))
                    .is_err()
            );
        }
    }
}
