//! Consented two-way document handoffs. A device only sees its own offers and receipts.
//! Direction, receiver and file identity are fixed before any file bytes can be exchanged.
use super::*;
use crate::{OfflineFile, auth::Client, storage::MIB};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io::{Read, Seek, SeekFrom, Write},
};

pub const DELIVERY_CHUNK: usize = 2 * 1024 * 1024;
pub const DELIVERY_MAX: u64 = 32 * MIB;
const KEEP: i64 = 24 * 60 * 60;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeliveryMeta {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

fn valid_key(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn invalid() -> Problem {
    err(
        "TRANSFER_CHANGED",
        "文件、设备连接或传输进度已改变，请刷新后核对。",
    )
}
fn stale() -> Problem {
    err("TRANSFER_EXPIRED", "交接邀请已过期或已结束，请刷新。")
}

impl DeliveryMeta {
    pub fn selected(name: String, bytes: &[u8]) -> Result<Self> {
        let item = Self {
            name,
            bytes: bytes.len() as u64,
            sha256: digest(bytes),
        };
        item.check()?;
        item.validate_head(bytes)?;
        Ok(item)
    }
    fn validate_head(&self, bytes: &[u8]) -> Result<()> {
        let head = &bytes[..bytes.len().min(1024)];
        crate::files::validate_prefix(head)?;
        let expected = match self
            .name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
            "jpg" | "jpeg" => head.starts_with(b"\xff\xd8\xff"),
            "pdf" => head.windows(5).any(|s| s == b"%PDF-"),
            "epub" | "docx" | "pptx" | "xlsx" => head.starts_with(b"PK\x03\x04"),
            _ => true,
        };
        require(
            expected
                && ![
                    b"MZ".as_slice(),
                    b"\x7fELF",
                    b"\xcf\xfa\xed\xfe",
                    b"\xfe\xed\xfa\xcf",
                    b"#!",
                ]
                .iter()
                .any(|m| head.starts_with(m)),
            "BAD_FILE",
            "文件内容与扩展名不符，或包含可执行内容。",
        )
    }
    pub fn check(&self) -> Result<()> {
        let ext = std::path::Path::new(&self.name)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        require(
            self.name.len() <= 190
                && storage::filename(&self.name).is_ok_and(|name| name == self.name)
                && self.name == clean(&self.name, 190)
                && matches!(
                    ext.as_str(),
                    "epub"
                        | "md"
                        | "txt"
                        | "pdf"
                        | "doc"
                        | "docx"
                        | "ppt"
                        | "pptx"
                        | "xls"
                        | "xlsx"
                        | "csv"
                        | "ics"
                        | "png"
                        | "jpg"
                        | "jpeg"
                )
                && (1..=DELIVERY_MAX).contains(&self.bytes)
                && self.sha256.len() == 64
                && self
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "BAD_FILE",
            "请选择不超过 32 MiB 的文档、电子书、课件、表格或 PNG/JPEG 图片。",
        )
    }
    pub fn matches(&self, bytes: &[u8]) -> Result<()> {
        self.check()?;
        require(
            bytes.len() as u64 == self.bytes && digest(bytes) == self.sha256,
            "BAD_DIGEST",
            "文件内容或长度与已确认的信息不一致。",
        )?;
        self.validate_head(bytes)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    pub delivery_id: String,
    pub device_id: String,
    pub file: DeliveryMeta,
    pub direction: String,
    pub state: String,
    pub expires: i64,
    pub offset: u64,
}

impl Delivery {
    fn active(&self) -> bool {
        matches!(self.state.as_str(), "draft" | "waiting" | "accepted") && self.expires > now()
    }
    fn new(device: &str, file: DeliveryMeta, to_phone: bool) -> Result<Self> {
        file.check()?;
        Ok(Self {
            delivery_id: random_id()?,
            device_id: device.into(),
            file,
            direction: if to_phone { "to_phone" } else { "to_host" }.into(),
            state: if to_phone { "draft" } else { "waiting" }.into(),
            expires: now() + if to_phone { 180 } else { TTL },
            offset: 0,
        })
    }
    pub fn validate(&self, remote: &Remote) -> Result<()> {
        self.file.check()?;
        require(
            valid_key(&self.delivery_id)
                && self.device_id == remote.device_id
                && self.offset <= self.file.bytes
                && matches!(self.direction.as_str(), "to_host" | "to_phone")
                && matches!(
                    self.state.as_str(),
                    "waiting" | "accepted" | "received" | "cancelled" | "declined" | "expired"
                )
                && self.expires <= now() + TTL + 120,
            "BAD_TRANSFER",
            "配对端返回的文件交接信息无效。",
        )
    }
    fn decide(&mut self, by_phone: bool, verb: &str, sha: &str) -> Result<()> {
        require(
            self.file.sha256 == sha,
            "BAD_DIGEST",
            "请重新核对文件信息。",
        )?;
        let receiver = (self.direction == "to_phone") == by_phone;
        if self.state == "received" && verb == "ack" && by_phone && receiver {
            return Ok(());
        }
        if !self.active() || self.state == "draft" {
            return Err(stale());
        }
        self.state = match (verb, receiver) {
            ("accept", true) if matches!(self.state.as_str(), "waiting" | "accepted") => "accepted",
            ("decline", true) => "declined",
            ("cancel", false) => "cancelled",
            ("ack", true)
                if by_phone && self.state == "accepted" && self.offset == self.file.bytes =>
            {
                "received"
            }
            _ => return Err(denied()),
        }
        .into();
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Order {
    item: Delivery,
    scope: String,
    source: String,
    grant: String,
    checkpoint: String,
    saved_name: String,
}
impl Order {
    fn summary(&self) -> Value {
        let mut item = json!(self.item);
        if self.item.direction == "to_host" && self.item.state == "received" {
            item["saved_name"] = json!(self.saved_name);
            item["offline_id"] = json!(self.source);
        }
        item
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Receipt {
    item: Delivery,
    pairing: String,
    checkpoint: String,
    keep_until: i64,
    saved_name: String,
    offline_id: String,
}
impl Receipt {
    fn summary(&self) -> Value {
        let mut result = json!(self.item);
        result["keep_until"] = json!(self.keep_until);
        result["saved_name"] = json!(self.saved_name);
        result["offline_id"] = json!(self.offline_id);
        result
    }
}
fn cache(id: &str, phone: bool) -> String {
    // Never interpret remote-controlled data as a path component.
    format!(
        ".axxt-handoff-{}-{}.part",
        if phone { "device" } else { "host" },
        digest(id)
    )
}
fn pairing(app: &Core, remote: &Remote) -> Result<String> {
    fingerprint(&(
        app.account_id(),
        &remote.url,
        &remote.certificate,
        &remote.account_id,
        &remote.device_id,
        &remote.token,
    ))
}

impl Database {
    pub(super) fn purge_deliveries(&mut self, t: i64) {
        self.orders.retain_mut(|order| {
            let item = &mut order.item;
            if item.expires <= t {
                if item.state == "draft" {
                    return false;
                }
                if matches!(item.state.as_str(), "waiting" | "accepted") {
                    item.state = "expired".into();
                }
            }
            item.expires > t - KEEP
        });
        self.receipts.retain(|r| r.keep_until > t);
    }
    pub(super) fn handoff_files(&self) -> BTreeSet<String> {
        self.orders
            .iter()
            .filter(|r| r.item.direction == "to_host" && r.item.state == "accepted")
            .map(|r| cache(&r.item.delivery_id, false))
            .chain(
                self.receipts
                    .iter()
                    .map(|r| cache(&r.item.delivery_id, true)),
            )
            .collect()
    }
    pub(super) fn revoke_deliveries(&mut self, id: &str) {
        self.orders.retain(|o| o.item.device_id != id);
    }
    fn can_offer(&self, device: &str, bytes: u64) -> Result<()> {
        let active = self.orders.iter().filter(|o| o.item.active());
        require(
            self.orders.len() < 180
                && active
                    .clone()
                    .filter(|o| o.item.device_id == device)
                    .count()
                    < 8
                && active.clone().count() < 24
                && active
                    .map(|r| r.item.file.bytes)
                    .fold(0u64, u64::saturating_add)
                    .saturating_add(bytes)
                    <= 256 * MIB,
            "LIMIT",
            "交接请求较多，请先完成或取消已有邀请。",
        )
    }
    fn order(&mut self, device: &str, id: &str, scope: &str) -> Result<&mut Order> {
        self.orders
            .iter_mut()
            .find(|r| {
                r.item.delivery_id == id
                    && r.item.device_id == device
                    && r.scope == scope
                    && r.item.state != "draft"
            })
            .ok_or_else(denied)
    }
    fn same_device(&mut self, core: &Core, token: &str, id: &str) -> Result<&mut Order> {
        let device = self.device(token)?.id.clone();
        self.order(&device, id, &core.delivery_scope()?)
    }
}
impl Client<'_> {
    pub(crate) fn delivery_offer(
        &self,
        device: &str,
        offline_id: &str,
        confirmation: &str,
    ) -> Result {
        let mut file = self.app.offline_export(offline_id, false)?;
        let meta = DeliveryMeta {
            name: file.name,
            bytes: file.bytes,
            sha256: file.sha256,
        };
        meta.check()?;
        let mut head = vec![0u8; file.bytes.min(1024) as usize];
        file.file.read_exact(&mut head)?;
        meta.validate_head(&head)?;
        self.app.links(true, |db| {
            let target = db.devices.iter().find(|d| d.id==device)
                .ok_or_else(denied)?.summary();
            if confirmation.is_empty() {
                // Reopening the same preview invalidates its previous confirmation.
                db.orders.retain(|r| {
                    !(r.item.device_id == device && r.item.state == "draft" && r.source == offline_id)
                });
                db.can_offer(device,meta.bytes)?;
                require(
                    !db.orders.iter().any(|r| r.item.device_id==device &&
                        r.source==offline_id && r.item.active() && r.scope==self.scope),
                    "ALREADY_PENDING",
                    "这份资料已发出邀请，请先查看交接记录。",
                )?;
                let item = Delivery::new(device,meta,true)?;
                let consent = random_id()?;
                let result = json!({
                    "state":"awaiting_confirmation", "delivery":item, "device":target,
                    "account_id":self.app.account_id(), "account_name":self.app.account_name(),
                    "confirmation":consent,
                    "instruction":"核对目标设备、文件名、大小与摘要。本人确认后仅发出邀请，接收方仍须手动接收。"
                });
                db.orders.push(Order {
                    item,
                    scope:self.scope.clone(),
                    source:offline_id.into(),
                    grant:digest(&consent),
                    checkpoint:String::new(),
                    saved_name:String::new(),
                });
                Ok(result)
            } else {
                let order=db.orders.iter_mut().find(|o| {
                    o.item.device_id==device && o.item.state=="draft" && o.item.active()
                        && o.source==offline_id && o.item.file==meta && o.scope==self.scope
                        && match_token(&o.grant,confirmation)
                }).ok_or_else(stale)?;
                order.item.state="waiting".into();
                order.item.expires=now()+TTL;
                order.grant.clear();
                Ok(order.summary())
            }
        })
    }
    pub(crate) fn delivery_status(&self, id: &str) -> Result {
        self.app.links(false, |db| {
            let mut visible = db
                .orders
                .iter()
                .rev()
                .filter(|o| o.item.state != "draft" && o.scope == self.scope);
            if id.is_empty() {
                return Ok(json!({"items":visible.map(Order::summary).collect::<Vec<_>>()}));
            }
            visible
                .find(|o| o.item.delivery_id == id)
                .map(Order::summary)
                .ok_or_else(denied)
        })
    }
    pub(crate) fn delivery_decide(&self, id: &str, decision: &str, sha: &str) -> Result {
        self.app.links(true, |db| {
            let order = db
                .orders
                .iter_mut()
                .find(|r| r.item.delivery_id == id && r.scope == self.scope)
                .ok_or_else(denied)?;
            order.item.decide(false, decision, sha)?;
            Ok(order.summary())
        })
    }
}

impl Core {
    fn delivery_scope(&self) -> Result<String> {
        let session = self.session()?;
        fingerprint(&[session.identity.owner()?, session.generation])
    }
    pub fn delivery_propose(&self, token: &str, meta: DeliveryMeta) -> Result {
        meta.check()?;
        self.update_links(|app, db| {
            let device = db.device(token)?.id.clone();
            let scope = app.delivery_scope()?;
            if let Some(existing) = db.orders.iter().rev().find(|r| {
                r.item.device_id == device
                    && r.scope == scope
                    && r.item.direction == "to_host"
                    && r.item.file == meta
                    && r.item.expires > now()
                    && matches!(r.item.state.as_str(), "waiting" | "accepted" | "received")
            }) {
                return Ok(json!(existing.item));
            }
            db.can_offer(&device, meta.bytes)?;
            let item = Delivery::new(&device, meta, false)?;
            let outcome = json!(item);
            db.orders.push(Order {
                item,
                scope,
                source: String::new(),
                grant: String::new(),
                checkpoint: digest([]),
                saved_name: String::new(),
            });
            Ok(outcome)
        })
    }
    pub fn delivery_for_device(&self, token: &str) -> Result {
        let profile = self.link_profile()?;
        profile.links(false, |db| {
            let device = db.device(token)?;
            let scope = profile.delivery_scope()?;
            let items = db
                .orders
                .iter()
                .rev()
                .filter(|o| {
                    o.item.device_id == device.id && o.scope == scope && o.item.state != "draft"
                })
                .map(|o| &o.item)
                .collect::<Vec<_>>();
            Ok(json!({"items":items}))
        })
    }
    pub fn delivery_device_decide(&self, token: &str, id: &str, verb: &str, sha: &str) -> Result {
        self.update_links(|app, db| {
            let order = db.same_device(app, token, id)?;
            order.item.decide(true, verb, sha)?;
            Ok(json!(order.item))
        })
    }
    pub fn delivery_pull(&self, token: &str, id: &str, offset: u64, sha: &str) -> Result<Vec<u8>> {
        self.update_links(|app, db| {
            let order = db.same_device(app, token, id)?;
            let item = &mut order.item;
            if !item.active()
                || item.direction != "to_phone"
                || item.state != "accepted"
                || offset > item.offset
                || offset >= item.file.bytes
                || !offset.is_multiple_of(DELIVERY_CHUNK as u64)
                || item.file.sha256 != sha
            {
                return Err(denied());
            }
            let mut file = app.offline_export(&order.source, false)?;
            if file.sha256 != sha || file.name != item.file.name || file.bytes != item.file.bytes {
                return Err(invalid());
            }
            let size = (file.bytes - offset).min(DELIVERY_CHUNK as u64);
            file.file.seek(SeekFrom::Start(offset))?;
            let mut out = vec![0; size as usize];
            file.file.read_exact(&mut out)?;
            item.offset = item.offset.max(offset + size);
            Ok(out)
        })
    }
    pub fn delivery_push(
        &self,
        token: &str,
        id: &str,
        offset: u64,
        sha: &str,
        bytes: &[u8],
    ) -> Result {
        self.update_links(|app, db| {
            let order = db.same_device(app, token, id)?;
            let item = &mut order.item;
            if !item.active()
                || item.direction != "to_host"
                || item.state != "accepted"
                || item.file.sha256 != sha
            {
                return Err(denied());
            }
            let complete = append(app, item, &mut order.checkpoint, false, offset, bytes)?;
            if complete {
                let content =
                    storage::read_private(&app.paths.root.join(cache(id, false)), DELIVERY_MAX)?;
                item.file.matches(&content)?;
                let client = Client::connect(app, false)?;
                let stored = client.store_registered(&item.file.name, &content)?;
                order.saved_name = string(&stored["name"]);
                order.source = string(&stored["offline_id"]);
                item.state = "received".into();
            }
            Ok(json!(item))
        })
    }
}

fn append(
    core: &Core,
    item: &mut Delivery,
    checkpoint: &mut String,
    phone: bool,
    offset: u64,
    bytes: &[u8],
) -> Result<bool> {
    item.file.check()?;
    if item.offset != offset
        || offset >= item.file.bytes
        || bytes.len() as u64 != (item.file.bytes - offset).min(DELIVERY_CHUNK as u64)
    {
        return Err(invalid());
    }
    let name = cache(&item.delivery_id, phone);
    let mut file = storage::private_rw(&core.paths.root.join(&name))?;
    if file.metadata()?.len() < offset {
        return Err(invalid());
    }
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    let mut previous = offset;
    while previous > 0 {
        let n = previous.min(buf.len() as u64) as usize;
        file.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        previous -= n as u64;
    }
    if format!("{:x}", hash.clone().finalize()) != *checkpoint {
        return Err(invalid());
    }
    if offset == 0 {
        item.file.validate_head(bytes)?;
    }
    hash.update(bytes);
    let current = format!("{:x}", hash.finalize());
    let complete = offset + bytes.len() as u64 == item.file.bytes;
    if complete && current != item.file.sha256 {
        return Err(invalid());
    }
    file.set_len(offset)?;
    file.write_all(bytes)?;
    file.sync_data()?;
    *checkpoint = current;
    item.offset += bytes.len() as u64;
    Ok(complete)
}

impl Core {
    fn paired_update<T>(
        &self,
        remote: &Remote,
        op: impl FnOnce(&Core, &mut Database) -> Result<T>,
    ) -> Result<T> {
        self.update_links(|app, db| {
            if app.companion()?.as_ref() != Some(remote) {
                return Err(invalid());
            }
            op(app, db)
        })
    }

    /// The companion may work without a platform account. Temporary receipts are isolated
    /// by the local profile and the pinned remote pairing, not by platform credentials.
    pub fn delivery_local(&self, remote: &Remote, online: Option<&[Delivery]>) -> Result {
        self.paired_update(remote, |app, db| {
            let current = pairing(app, remote)?;
            db.receipts.retain(|r| {
                if r.pairing != current {
                    return false;
                }
                if r.item.state == "received" {
                    return true;
                }
                online.is_none_or(|items| {
                    items.iter().any(|v| {
                        v.delivery_id == r.item.delivery_id
                            && v.state == "accepted"
                            && v.file == r.item.file
                    })
                })
            });
            Ok(
                json!({"items":online.unwrap_or_default(),"online":online.is_some(),
                "receipts":db.receipts.iter().rev().map(Receipt::summary).collect::<Vec<_>>()}),
            )
        })
    }

    pub fn delivery_begin(&self, remote: &Remote, mut view: Delivery) -> Result<Delivery> {
        view.validate(remote)?;
        if view.direction != "to_phone" || view.state != "accepted" || !view.active() {
            return Err(stale());
        }
        self.paired_update(remote, |app, db| {
            let current = pairing(app, remote)?;
            if let Some(old) = db
                .receipts
                .iter()
                .find(|r| r.item.delivery_id == view.delivery_id)
            {
                if old.pairing != current || old.item.file != view.file {
                    return Err(invalid());
                }
                return Ok(old.item.clone());
            }
            require(
                db.receipts.len() < 8
                    && db
                        .receipts
                        .iter()
                        .map(|r| r.item.file.bytes)
                        .fold(0u64, u64::saturating_add)
                        .saturating_add(view.file.bytes)
                        <= 128 * MIB,
                "LIMIT",
                "接收区已满，请先导出并清理临时副本。",
            )?;
            view.offset = 0;
            db.receipts.push(Receipt {
                item: view.clone(),
                checkpoint: digest([]),
                pairing: current,
                keep_until: view.expires,
                offline_id: String::new(),
                saved_name: String::new(),
            });
            Ok(view)
        })
    }

    pub fn delivery_chunk(
        &self,
        remote: &Remote,
        id: &str,
        offset: u64,
        bytes: &[u8],
    ) -> Result<Delivery> {
        self.paired_update(remote, |app, db| {
            let binding = pairing(app, remote)?;
            let r = db
                .receipts
                .iter_mut()
                .find(|r| r.item.delivery_id == id && r.pairing == binding && r.item.active())
                .ok_or_else(stale)?;
            if append(app, &mut r.item, &mut r.checkpoint, true, offset, bytes)? {
                r.item.state = "received".into();
                r.keep_until = now() + KEEP;
            }
            Ok(r.item.clone())
        })
    }

    pub fn delivery_saved(&self, remote: &Remote, id: &str) -> Result<OfflineFile> {
        self.paired_update(remote, |app, db| {
            let binding = pairing(app, remote)?;
            let r = db
                .receipts
                .iter()
                .find(|r| {
                    r.item.delivery_id == id && r.item.state == "received" && r.pairing == binding
                })
                .ok_or_else(stale)?;
            let mut f = storage::private_read(&app.paths.root.join(cache(id, true)))?;
            let meta = &r.item.file;
            meta.check()?;
            let mut hash = Sha256::new();
            require(
                f.metadata()?.len() == meta.bytes
                    && std::io::copy(&mut f, &mut hash)? == meta.bytes
                    && format!("{:x}", hash.finalize()) == meta.sha256,
                "BAD_DIGEST",
                "接收文件发生变化。",
            )?;
            f.rewind()?;
            Ok(OfflineFile {
                file: f,
                name: meta.name.clone(),
                sha256: meta.sha256.clone(),
                bytes: meta.bytes,
            })
        })
    }

    pub fn delivery_keep(&self, remote: &Remote, id: &str) -> Result {
        self.paired_update(remote, |app, db| {
            let binding = pairing(app, remote)?;
            let receipt = db
                .receipts
                .iter_mut()
                .find(|r| {
                    r.item.delivery_id == id && r.pairing == binding && r.item.state == "received"
                })
                .ok_or_else(stale)?;
            let client = Client::connect(app, false)?;
            if !receipt.offline_id.is_empty() {
                return Ok(receipt.summary());
            }
            let content =
                storage::read_private(&app.paths.root.join(cache(id, true)), DELIVERY_MAX)?;
            receipt.item.file.matches(&content)?;
            let item = client.store_registered(&receipt.item.file.name, &content)?;
            receipt.offline_id = string(&item["offline_id"]);
            receipt.saved_name = string(&item["name"]);
            Ok(receipt.summary())
        })
    }
    pub fn delivery_clear(&self, remote: &Remote, id: &str) -> Result {
        self.paired_update(remote, |app, db| {
            let binding = pairing(app, remote)?;
            let i = db
                .receipts
                .iter()
                .position(|r| r.item.delivery_id == id && r.pairing == binding)
                .ok_or_else(stale)?;
            db.receipts.remove(i);
            Ok(json!({"cleared":true}))
        })
    }
}

#[cfg(test)]
mod tests;
