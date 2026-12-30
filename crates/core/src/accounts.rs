//! A root owns the account registry. A resolved Core owns one immutable directory selection.
//! The registry lock is held only for local metadata changes, never during platform requests.
use crate::{
    Core, Paths,
    auth::{QR, SESSION, Session},
    catalog::{self, Command},
    common::*,
    storage::private_dir,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::{self, File},
    path::Path,
};

const PRIMARY: &str = "primary";
const REGISTRY: &str = "accounts.json";
const REGISTRY_LOCK: &str = "accounts.lock";
// Separate from the edit lock: a reader may be checking membership while its
// caller already holds the edit lock. Only the final atomic replacement uses it.
const SNAPSHOT_LOCK: &str = "accounts-snapshot.lock";
const READERS: &str = "profile-readers.lock";

/// Account administration and batch commands always have host scope.
pub fn account_scoped(name: &str) -> bool {
    !matches!(name, "accounts" | "guide")
        && !name.starts_with("account_")
        && !name.starts_with("batch_")
}

/// Syntactic check only. Resolution also requires membership in this host's registry.
pub fn valid_account_id(id: &str) -> bool {
    matches!(id, PRIMARY | "demo2")
        || id.strip_prefix("a_").is_some_and(|s| {
            s.len() == 24
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

#[derive(Clone)]
pub(crate) struct Profile {
    host: Paths,
    id: String,
    name: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    id: String,
    name: String,
    // Stable fingerprint of the verified platform identity, never the cookie or generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    version: u8,
    active_id: String,
    items: Vec<Record>,
}
impl Default for Registry {
    fn default() -> Self {
        Self {
            version: 1,
            active_id: PRIMARY.into(),
            items: vec![Record {
                id: PRIMARY.into(),
                name: "主账号".into(),
                owner: None,
            }],
        }
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && !name.chars().any(char::is_control)
        && name == clean(name, 40)
}

impl Registry {
    fn persist(&self, host: &Paths) -> Result<()> {
        let gate = crate::storage::private_rw(&host.root.join(SNAPSHOT_LOCK))?;
        gate.lock()?;
        host.put(REGISTRY, self)
    }

    fn snapshot(host: &Paths) -> Result<Option<Self>> {
        match host.get::<Self>(REGISTRY) {
            // Consecutive atomic replacements can unlink every descriptor between
            // open and fstat. Wait for one stable generation, then reopen it through
            // all the usual ownership, link-count, size and permission checks.
            Err(e) if e.code == "BUSY" => {
                let gate = crate::storage::private_rw(&host.root.join(SNAPSHOT_LOCK))?;
                gate.lock_shared()?;
                host.get(REGISTRY)
            }
            other => other,
        }
    }

    fn load(host: &Paths) -> Result<Self> {
        require(
            !host.root.join(REGISTRY).is_symlink(),
            "UNSAFE_FILE",
            "账号清单不能为链接。",
        )?;
        let reg = Self::snapshot(host)?.unwrap_or_default();
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        let mut owners = HashSet::new();
        let valid = reg.version == 1
            && reg.items.iter().all(|item| {
                valid_account_id(&item.id)
                    && ids.insert(item.id.as_str())
                    && valid_name(&item.name)
                    && names.insert(item.name.to_lowercase())
                    && item.owner.as_ref().is_none_or(|owner| {
                        owner.len() == 64
                            && owner.bytes().all(|b| b.is_ascii_hexdigit())
                            && owners.insert(owner)
                    })
            })
            && ids.contains(PRIMARY)
            && ids.contains(reg.active_id.as_str());
        require(valid, "BAD_STATE", "账号清单无效，已停止操作。")?;
        Ok(reg)
    }

    fn get(&self, id: &str) -> Result<&Record> {
        self.items
            .iter()
            .find(|a| a.id == id)
            .ok_or_else(|| err("ACCOUNT_NOT_FOUND", "找不到指定账号，请重新查看 accounts。"))
    }

    fn name(&self, raw: &str, except: &str) -> Result<String> {
        let name = raw.trim();
        require(
            valid_name(name) && !raw.chars().any(char::is_control),
            "INVALID_INPUT",
            "账号别名应为 1–40 个字符的单行文字，请勿填写敏感内容。",
        )?;
        let normalized = name.to_lowercase();
        require(
            !self
                .items
                .iter()
                .any(|a| a.id != except && a.name.to_lowercase() == normalized),
            "DUPLICATE_NAME",
            "已有同名账号，请换一个别名。",
        )?;
        Ok(name.into())
    }
}

impl Paths {
    pub(crate) fn host_paths(&self) -> &Paths {
        self.profile.as_ref().map_or(self, |p| &p.host)
    }

    /// Empty for a host handle, otherwise the fixed local account ID.
    pub fn account_id(&self) -> &str {
        self.profile.as_ref().map_or("", |p| &p.id)
    }
}

impl Core {
    pub fn account_id(&self) -> &str {
        self.paths.account_id()
    }

    pub fn host_paths(&self) -> &Paths {
        self.paths.host_paths()
    }

    pub(crate) fn host_core(&self) -> Self {
        Self {
            paths: self.host_paths().clone(),
            fixture: self.fixture.clone(),
        }
    }

    pub(crate) fn account_name(&self) -> &str {
        self.paths.profile.as_ref().map_or("主账号", |p| &p.name)
    }

    /// Resolve the active selection once when id is empty, or pin an explicit local ID.
    pub fn account_core(&self, id: &str) -> Result<Self> {
        let registry = Registry::load(self.host_paths())?;
        self.resolve(registry.get(if id.is_empty() {
            &registry.active_id
        } else {
            id
        })?)
    }

    fn resolve(&self, item: &Record) -> Result<Self> {
        let host = self.host_paths();
        let mut paths = host.clone();
        if item.id != PRIMARY {
            let base = host.root.join("profiles");
            let root = base.join(&item.id);
            require(
                base.is_dir() && root.is_dir(),
                "BAD_STATE",
                "此账号目录缺失，已停止操作。",
            )?;
            private_dir(&base)?;
            private_dir(&root)?;
            paths.downloads = root.join("downloads");
            paths.root = root;
        }
        paths.profile = Some(Box::new(Profile {
            host: host.clone(),
            id: item.id.clone(),
            name: item.name.clone(),
        }));
        Ok(Self {
            paths,
            fixture: self.fixture.clone(),
        })
    }

    /// Call after acquiring a profile lock before storing state from a long-lived host.
    pub fn check_account(&self) -> Result<()> {
        if !self.account_id().is_empty() && self.account_id() != PRIMARY {
            self.account_core(self.account_id())?;
        }
        Ok(())
    }

    pub fn lock_account(&self) -> Result<File> {
        self.check_account()?;
        let lock = self.paths.lock("account.lock")?;
        self.check_account()?;
        Ok(lock)
    }

    // Read-only calls do not hold the writer lock. Keep a removable profile alive while
    // listing the inbox or accessing the journal, even if its owner logs out concurrently.
    pub(crate) fn hold_reader(&self) -> Result<Option<File>> {
        if self.local_id() == PRIMARY {
            return Ok(None);
        }
        self.check_account()?;
        let file = crate::storage::private_rw(&self.paths.root.join(READERS))?;
        file.try_lock_shared()
            .map_err(|_| err("BUSY", "账号正在移除，请刷新账号清单。"))?;
        self.check_account()?;
        Ok(Some(file))
    }

    fn create_profile(&self, id: &str) -> Result<()> {
        let base = self.host_paths().root.join("profiles");
        private_dir(&base)?;
        let root = base.join(id);
        require(
            !root.is_symlink() && !root.try_exists()?,
            "BAD_STATE",
            "账号目录冲突，未使用已有目录。",
        )?;
        private_dir(&root)?;
        private_dir(&root.join("downloads"))?;
        private_dir(&root.join("inbox"))
    }

    pub(crate) fn demo_profiles(&self) -> Result<()> {
        let mut registry = Registry::default();
        registry.items[0].name = "林澈".into();
        registry.items.push(Record {
            id: "demo2".into(),
            name: "沈遥".into(),
            owner: None,
        });
        self.create_profile("demo2")?;
        registry.persist(&self.paths)
    }

    fn list_accounts(&self, reg: &Registry) -> Result {
        let mut items = Vec::new();
        for item in &reg.items {
            let mut data = json!({"id":item.id,"name":item.name,"active":item.id==reg.active_id,
                "stored_session":false,"account":null,"bound":item.owner.is_some()});
            // A locked or damaged credential must not disclose its contents or hide other profiles.
            let result = self.resolve(item).and_then(|profile| {
                data["stored_session"] = json!(profile.paths.root.join(SESSION).try_exists()?);
                let session = profile.paths.get::<Session>(SESSION)?;
                data["stored_session"] = json!(session.is_some());
                if let Some(s) = session {
                    verify_binding(item, &s.identity)?;
                    data["account"] = s.identity.short();
                    data["bound"] = json!(true);
                }
                Ok(())
            });
            if let Err(e) = result {
                data["error"] = json!({"code":e.code, "message":e.message});
            }
            items.push(data);
        }
        Ok(json!({"active_id":reg.active_id, "items":items}))
    }

    pub(crate) fn account_command(&self, name: &str, args: Value) -> Result {
        let (_, command) = catalog::decode(name, args)?;
        if let Command::Accounts(_) = command {
            return self.list_accounts(&Registry::load(&self.paths)?);
        }
        let _guard = self.paths.lock(REGISTRY_LOCK)?;
        let mut reg = Registry::load(&self.paths)?;
        let result = match command {
            Command::AccountCreate(q) => {
                let name = reg.name(&q.name, "")?;
                let id = format!("a_{}", &digest(random_id()?)[..24]);
                #[cfg(any(target_os = "android", target_os = "ios"))]
                if q.activate {
                    crate::exam::native::preflight()?;
                }
                self.create_profile(&id)?;
                let record = Record {
                    id,
                    name,
                    owner: None,
                };
                if q.activate {
                    reg.active_id.clone_from(&record.id);
                }
                reg.items.push(record.clone());
                record
            }
            Command::AccountSwitch(q) => {
                let item = reg.get(&q.account_id)?.clone();
                self.resolve(&item)?;
                #[cfg(any(target_os = "android", target_os = "ios"))]
                if reg.active_id != item.id {
                    crate::exam::native::preflight()?;
                }
                reg.active_id.clone_from(&item.id);
                item
            }
            Command::AccountRename(q) => {
                let name = reg.name(&q.name, &q.account_id)?;
                let item = reg
                    .items
                    .iter_mut()
                    .find(|a| a.id == q.account_id)
                    .ok_or_else(|| err("ACCOUNT_NOT_FOUND", "找不到指定账号。"))?;
                item.name = name;
                item.clone()
            }
            Command::AccountRemove(q) => {
                let item = reg.get(&q.account_id)?.clone();
                require(
                    item.name == q.name,
                    "NAME_MISMATCH",
                    "请输入完整账号别名确认移除。",
                )?;
                require(
                    item.id != PRIMARY && item.id != reg.active_id,
                    "ACCOUNT_PROTECTED",
                    "不能移除主账号或当前账号，其他账号请先切换后再移除。",
                )?;
                let profile = self.resolve(&item)?;
                let _account = profile.lock_account()?;
                let _readers = profile.paths.lock(READERS)?;
                let _links = profile.paths.lock("links.lock")?;
                let _companion = profile.paths.lock("companion.lock")?;
                profile.require_empty()?;
                reg.items.retain(|a| a.id != item.id);
                reg.persist(&self.paths)?;
                // Never recursively delete. A late file or unknown artifact remains untouched.
                profile.remove_scaffolding();
                return Ok(
                    json!({"id":item.id, "name":item.name, "active_id":reg.active_id,"removed":true}),
                );
            }
            _ => return Err(bad()),
        };
        reg.persist(&self.paths)?;
        Ok(json!({"id":result.id, "name":result.name, "active_id":reg.active_id}))
    }

    fn require_empty(&self) -> Result<()> {
        let root = self.paths.root();
        require(
            !root.join(SESSION).try_exists()? && !root.join(QR).try_exists()?,
            "ACCOUNT_IN_USE",
            "请先退出此账号并取消登录。",
        )?;
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let name = entry.file_name();
            let ty = entry.file_type()?;
            let empty = match name.to_str() {
                Some("inbox" | "downloads") if ty.is_dir() => {
                    fs::read_dir(entry.path())?.next().is_none()
                }
                Some(
                    "account.lock" | "links.lock" | "companion.lock" | "worker.lock" | READERS,
                ) if ty.is_file() => entry.metadata()?.len() == 0,
                Some("rust-actions.sqlite3") if ty.is_file() => empty_journal(&entry.path())?,
                _ => false,
            };
            require(
                empty,
                "ACCOUNT_NOT_EMPTY",
                "此账号仍有下载、待交文件、设备或其他本机数据，未移除。",
            )?;
        }
        Ok(())
    }

    fn remove_scaffolding(&self) {
        let root = self.paths.root();
        for folder in ["inbox", "downloads"] {
            let _ = fs::remove_dir(root.join(folder));
        }
        for file in [
            "account.lock",
            READERS,
            "links.lock",
            "companion.lock",
            "worker.lock",
            "rust-actions.sqlite3",
        ] {
            let _ = fs::remove_file(root.join(file));
        }
        let _ = fs::remove_dir(root);
    }

    pub(crate) fn verify_account(&self, who: &Identity) -> Result<()> {
        let reg = Registry::load(self.host_paths())?;
        verify_binding(reg.get(self.local_id())?, who)
    }

    fn local_id(&self) -> &str {
        if self.account_id().is_empty() {
            PRIMARY
        } else {
            self.account_id()
        }
    }

    // The account lock is held by the login/logout caller. Registry locks are non-blocking,
    // and are acquired only after the identity has been verified.
    pub(crate) fn bind_account(&self, who: &Identity) -> Result<()> {
        let host = self.host_paths();
        let _guard = host.lock(REGISTRY_LOCK)?;
        let mut reg = Registry::load(host)?;
        let id = self.local_id();
        let owner = who.owner()?;
        let item = reg.get(id)?;
        verify_binding(item, who)?;
        if item.owner.is_some() {
            return Ok(());
        }
        for account in &reg.items {
            if account.id == id {
                continue;
            }
            let previous = if account.id == PRIMARY && account.owner.is_none() {
                // A pre-registry primary session stays in its original file, including encryption.
                host.get::<Session>(SESSION)?
                    .map(|s| s.identity.owner())
                    .transpose()?
            } else {
                account.owner.clone()
            };
            require(
                previous.as_ref() != Some(&owner),
                "ACCOUNT_EXISTS",
                "该身份已绑定其他本机账号，请切换到已有账号。",
            )?;
        }
        let item = reg.items.iter_mut().find(|a| a.id == id).ok_or_else(bad)?;
        item.owner = Some(owner);
        reg.persist(host)
    }
}

fn verify_binding(item: &Record, who: &Identity) -> Result<()> {
    if let Some(owner) = &item.owner {
        require(
            *owner == who.owner()?,
            "ACCOUNT_CHANGED",
            "登录身份与此账号原有身份不同，已停止操作。请切换或新建账号。",
        )?;
    }
    Ok(())
}

fn empty_journal(path: &Path) -> Result<bool> {
    use rusqlite::{Connection, OpenFlags};
    let _file = crate::storage::private_rw(path)?;
    // On macOS the parent of a temporary home may pass through /var -> /private/var.
    // Resolve that parent while keeping SQLite's no-follow check on the file itself.
    let canonical = path
        .parent()
        .ok_or_else(bad)?
        .canonicalize()?
        .join(path.file_name().ok_or_else(bad)?);
    let db = Connection::open_with_flags(
        canonical,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.execute_batch("PRAGMA trusted_schema=OFF;")?;
    let foreign_objects: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE NOT (
            (type='table' AND name='actions') OR
            (type='index' AND tbl_name='actions' AND name IN ('by_target','sqlite_autoindex_actions_1'))
        ))", [], |row| row.get(0))?;
    if foreign_objects {
        return Ok(false);
    }
    Ok(
        db.query_row("SELECT NOT EXISTS(SELECT 1 FROM actions)", [], |row| {
            row.get(0)
        })?,
    )
}

#[cfg(test)]
mod tests;
