//! Local, owner-bound download index. No HTTP URL, authorization parameter or absolute
//! path is accepted by the library. A file ID is only meaningful inside its own profile.
mod document;
mod existing;
mod organize;
#[cfg(test)]
mod tests;
mod transfer;

use crate::{
    Core,
    auth::Client,
    catalog::{OfflineFiles, OfflineMark, OfflineRemove},
    common::*,
    storage::{self, MAX_DOWNLOAD, MAX_UPLOAD, MIB},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const INDEX: &str = "offline-v1.json";
const MAX_RECORDS: usize = 800;
const PAGE_BYTES: u64 = 16 * 1024;
const PDF_MAX: u64 = 48 * MIB;
const IMAGE_MAX: u64 = 16 * MIB;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Source {
    Course {
        course: String,
        folder: String,
        file_id: String,
    },
    Drive {
        folder: String,
        file_id: String,
    },
    Local,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Removal {
    fingerprint: String,
    expires: i64,
    forget_only: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    offline_id: String,
    name: String,
    source: Source,
    total: Option<u64>,
    bytes: u64,
    sha256: String,
    // Stored only on unfinished transfers. Never returned by a tool or served to the UI.
    validator: Option<String>,
    pending: bool,
    updated: i64,
    favorite: bool,
    note: String,
    #[serde(default)]
    folder: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bookmarks: Vec<organize::Bookmark>,
    page: usize,
    removal: Option<Removal>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Library {
    account_id: String,
    owner: String,
    #[serde(default)]
    folders: Vec<String>,
    items: Vec<Record>,
}

/// Opened only after checking the active local session and the indexed file's digest.
pub struct OfflineFile {
    pub file: File,
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

fn changed() -> Problem {
    err(
        "OFFLINE_CHANGED",
        "本机文件缺失、被修改或不再安全。请重新下载，或仅移除这条记录。",
    )
}

fn valid_id(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn unique_name(name: &str) -> Result<String> {
    let (stem, suffix) = name.rsplit_once('.').ok_or_else(bad)?;
    let mut limit = stem.len().min(200usize.saturating_sub(suffix.len() + 1));
    while !stem.is_char_boundary(limit) {
        limit -= 1;
    }
    let renamed = format!("{}-{}.{}", &random_id()?[..8], &stem[..limit], suffix);
    require(
        allowed(&renamed),
        "BAD_NAME",
        "重名文件的名称无法安全保留。",
    )?;
    Ok(renamed)
}

fn allowed(name: &str) -> bool {
    storage::filename(name).is_ok_and(|s| s == name)
        && clean(name, 210) == name
        && (storage::allowed_attachment(name)
            || matches!(
                extension(name).as_str(),
                "md" | "webp" | "m4a" | "mov" | "ics" | "bin" | "epub" | "amr" | "wav" | "json"
            ))
}

fn hash_reader(file: &mut File, len: u64) -> Result<Sha256> {
    require(len <= MAX_DOWNLOAD, "FILE_TOO_LARGE", "文件超出下载限制。")?;
    file.rewind()?;
    let mut hash = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    let mut remaining = len;
    while remaining > 0 {
        let n = remaining.min(chunk.len() as u64) as usize;
        file.read_exact(&mut chunk[..n]).map_err(|_| changed())?;
        hash.update(&chunk[..n]);
        remaining -= n as u64;
    }
    Ok(hash)
}
fn checksum(file: &mut File, len: u64) -> Result<String> {
    Ok(format!("{:x}", hash_reader(file, len)?.finalize()))
}

impl Record {
    fn new(source: Source, name: String) -> Result<Self> {
        require(allowed(&name), "BAD_NAME", "文件名称无法安全保存。")?;
        Ok(Self {
            offline_id: random_id()?,
            name,
            source,
            total: None,
            bytes: 0,
            sha256: digest([]),
            validator: None,
            pending: false,
            updated: now(),
            favorite: false,
            note: String::new(),
            folder: String::new(),
            bookmarks: vec![],
            page: 0,
            removal: None,
        })
    }
    fn kind(&self) -> &'static str {
        if self.pending {
            return "pending";
        }
        match extension(&self.name).as_str() {
            "txt" | "md" | "csv" | "ics" | "json" => "text",
            "epub" | "docx" | "pptx" | "xlsx" if self.bytes <= document::MAX_PACKAGE => "document",
            "png" | "jpg" | "jpeg" if self.bytes <= IMAGE_MAX => "image",
            "pdf" if self.bytes <= PDF_MAX => "pdf",
            _ => "file",
        }
    }

    fn path(&self, app: &Core) -> Result<PathBuf> {
        if !valid_id(&self.offline_id) || !allowed(&self.name) {
            return Err(changed());
        }
        let name = if self.pending {
            format!(".axxt-{}.part", self.offline_id)
        } else {
            self.name.clone()
        };
        Ok(app.paths.downloads.join(name))
    }
    fn available(&self, app: &Core) -> bool {
        self.path(app)
            .and_then(|p| storage::private_read(&p))
            .and_then(|f| Ok(f.metadata()?.len()))
            .is_ok_and(|bytes| {
                bytes == self.bytes
                    || self.pending
                        && bytes > self.bytes
                        && bytes <= self.total.unwrap_or(MAX_DOWNLOAD)
            })
    }
    fn checked(&self, app: &Core) -> Result<File> {
        let mut f = storage::private_read(&self.path(app)?).map_err(|_| changed())?;
        if f.metadata()?.len() != self.bytes || checksum(&mut f, self.bytes)? != self.sha256 {
            return Err(changed());
        }
        f.rewind()?;
        Ok(f)
    }
    fn view(&self, app: &Core) -> Value {
        let present = self.available(app);
        let state = if !present {
            "missing"
        } else if self.pending {
            "interrupted"
        } else {
            "ready"
        };
        json!({
            "offline_id":self.offline_id, "name":self.name,"source":self.source,"bytes":self.bytes,
            "total":self.total, "sha256":self.sha256, "state":state, "updated":self.updated,
            "favorite":self.favorite, "note":self.note, "page":self.page, "kind":self.kind(),
            "folder":self.folder,"bookmark_count":self.bookmarks.len(),
            "pending":self.pending, "resumable":self.pending && present && self.validator.is_some() && self.bytes>0 && self.total.is_some_and(|n|self.bytes<n),
            "can_stage":!self.pending && present && self.bytes<=MAX_UPLOAD && storage::allowed_attachment(&self.name),
        })
    }
}

impl Library {
    // Keep a missing file's old ID from ever becoming a reference to a new download.
    fn reserved_name(&self, name: &str) -> Result<String> {
        if self
            .items
            .iter()
            .any(|r| !r.pending && r.name.eq_ignore_ascii_case(name))
        {
            return unique_name(name);
        }
        Ok(name.to_owned())
    }
    fn load(app: &Core, owner: &str) -> Result<Self> {
        let index = app.paths.get::<Self>(INDEX)?.unwrap_or_else(|| Self {
            account_id: app.account_id().to_string(),
            owner: owner.to_string(),
            folders: vec![],
            items: vec![],
        });
        require(
            index.owner == owner && index.account_id == app.account_id(),
            "ACCOUNT_CHANGED",
            "下载记录属于其他账号，已停止操作。",
        )?;
        let mut seen = HashSet::new();
        require(
            index.items.len() <= MAX_RECORDS
                && index.items.iter().all(|r| {
                    valid_id(&r.offline_id)
                        && seen.insert(&r.offline_id)
                        && allowed(&r.name)
                        && r.bytes <= MAX_DOWNLOAD
                        && (r.pending || (r.bytes > 0 && r.total == Some(r.bytes)))
                        && r.sha256.len() == 64
                        && r.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                        && r.total.is_none_or(|n| n <= MAX_DOWNLOAD && r.bytes <= n)
                }),
            "OFFLINE_INDEX",
            "离线资料记录异常，请检查私有目录。",
        )?;
        if app.paths.downloads.try_exists()? || app.paths.downloads.is_symlink() {
            storage::private_dir(&app.paths.downloads)?;
        }
        Ok(index)
    }
    fn save(&self, app: &Core) -> Result<()> {
        if self.items.is_empty() && self.folders.is_empty() {
            app.paths.remove(INDEX)
        } else {
            app.paths.put(INDEX, self)
        }
    }
    fn room(&self) -> Result<()> {
        require(
            self.items.len() < MAX_RECORDS,
            "OFFLINE_LIMIT",
            "离线记录已满，请先整理现有记录。",
        )
    }
    fn index(&self, key: &str) -> Result<usize> {
        self.items
            .iter()
            .position(|r| r.offline_id == key)
            .ok_or_else(|| err("NOT_FOUND", "此账号没有对应的离线文件。"))
    }
    fn get(&self, key: &str) -> Result<&Record> {
        Ok(&self.items[self.index(key)?])
    }
}

impl Client<'_> {
    fn offline_index(&self) -> Result<Library> {
        Library::load(self.app, &self.owner)
    }

    pub(crate) fn offline_files(&self, q: OfflineFiles) -> Result {
        let mut db = self.offline_index()?;
        db.items.sort_by_key(|r| std::cmp::Reverse(r.updated));
        let query = q.query.trim().to_lowercase();
        require(
            matches!(
                q.filter.as_str(),
                "" | "ready" | "interrupted" | "favorite" | "missing"
            ),
            "INVALID_INPUT",
            "请选择全部、已下载、待继续、收藏或文件缺失。",
        )?;
        let mut matched = 0;
        let mut bytes = 0u64;
        let mut paused = 0;
        let mut items = vec![];
        for row in &db.items {
            bytes += row.bytes;
            if row.pending {
                paused += 1;
            }
            if q.folder.as_ref().is_some_and(|name| &row.folder != name) {
                continue;
            }
            if !query.is_empty()
                && !row.name.to_lowercase().contains(&query)
                && !row.note.to_lowercase().contains(&query)
                && !row.folder.to_lowercase().contains(&query)
                && !row.bookmarks.iter().any(|b| b.matches(&query))
            {
                continue;
            }
            let v = row.view(self.app);
            if !(q.filter.is_empty()
                || v["state"] == q.filter
                || q.filter == "favorite" && row.favorite)
            {
                continue;
            }
            if matched >= q.offset && items.len() < q.limit {
                items.push(v);
            }
            matched += 1;
        }
        let next = q.offset.saturating_add(items.len());
        Ok(
            json!({"items":items,"total":matched,"all":db.items.len(),"bytes":bytes,"interrupted":paused,"folders":db.folder_info(),
            "next_offset":(next<matched).then_some(next),"complete":next>=matched}),
        )
    }

    pub(crate) fn offline_read(&self, key: &str, page: Option<usize>) -> Result {
        let db = self.offline_index()?;
        let record = db.get(key)?;
        let mut out = record.view(self.app);
        if record.pending || out["state"] == "missing" {
            return Ok(out);
        }
        let mut f = record.checked(self.app)?;
        out["verified"] = json!(true);
        if record.kind() == "document" {
            document::read(f, &record.name, page.unwrap_or(record.page), &mut out)?;
            return Ok(out);
        }
        if record.kind() == "text" {
            let requested = page.unwrap_or(record.page);
            let pages = record.bytes.div_ceil(PAGE_BYTES);
            require((requested as u64) < pages, "BAD_PAGE", "阅读页码超出范围。")?;
            let start = requested as u64 * PAGE_BYTES;
            f.seek(SeekFrom::Start(start))?;
            let mut bytes = vec![];
            f.take(PAGE_BYTES + 3).read_to_end(&mut bytes)?;
            // Keep any UTF-8 character whose leading byte is on the current page.
            let mut first = 0;
            if start > 0 {
                while first < 3 && bytes.get(first).is_some_and(|v| v & 0xc0 == 0x80) {
                    first += 1;
                }
            }
            let mut end = bytes.len().min(PAGE_BYTES as usize);
            while bytes.get(end).is_some_and(|v| v & 0xc0 == 0x80) {
                end += 1;
            }
            let text = std::str::from_utf8(&bytes[first..end])
                .ok()
                .filter(|s| !s.contains('\0'))
                .ok_or_else(|| {
                    err(
                        "TEXT_ENCODING",
                        "此文件不是可读的 UTF-8 文本，可导出后用其他阅读器打开。",
                    )
                })?;
            out["text"] = json!(text);
            out["page"] = json!(requested);
            out["pages"] = json!(pages);
        }
        Ok(out)
    }

    pub(crate) fn offline_mark(&self, q: OfflineMark) -> Result {
        let mut db = self.offline_index()?;
        let i = db.index(&q.offline_id)?;
        let r = &mut db.items[i];
        require(
            q.favorite.is_some() || q.note.is_some() || q.page.is_some() || q.folder.is_some(),
            "INVALID_INPUT",
            "请指定要保存的标记。",
        )?;
        if let Some(flag) = q.favorite {
            r.favorite = flag;
        }
        if let Some(folder) = q.folder {
            require(
                folder.is_empty() || db.folders.contains(&folder),
                "NO_FOLDER",
                "找不到该离线分类，请刷新。",
            )?;
            r.folder = folder;
        }
        if let Some(note) = q.note {
            require(
                note == clean(&note, 200) && !note.contains('\0'),
                "INVALID_INPUT",
                "备注最多 200 字，请勿填写敏感链接。",
            )?;
            r.note = note;
        }
        if let Some(page) = q.page {
            if r.kind() == "document" {
                self.offline_read(&q.offline_id, Some(page))?;
            }
            require(
                match r.kind() {
                    "text" => (page as u64) < r.bytes.div_ceil(PAGE_BYTES),
                    "document" => true,
                    "pdf" => page < 100_000,
                    _ => false,
                },
                "BAD_PAGE",
                "此文件没有可保存的阅读页码。",
            )?;
            r.page = page;
        }
        r.removal = None;
        db.save(self.app)?;
        Ok(db.items[i].view(self.app))
    }

    pub(crate) fn offline_stage(&self, key: &str) -> Result {
        let db = self.offline_index()?;
        let r = db.get(key)?;
        require(
            !r.pending && storage::allowed_attachment(&r.name) && r.bytes <= MAX_UPLOAD,
            "BAD_FILE",
            "只能复制完整且不超过 50 MiB 的受支持文件。",
        )?;
        let file = r.checked(self.app)?;
        let mut v = storage::store(
            &self.app.paths.inbox()?,
            &r.name,
            file,
            MAX_UPLOAD,
            Some(r.bytes),
        )?;
        v["uploaded"] = json!(false);
        let name = Path::new(v["path"].as_str().ok_or_else(bad)?)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(bad)?;
        v["name"] = json!(name);
        Ok(v)
    }

    pub(crate) fn offline_remove(&self, q: OfflineRemove) -> Result {
        let mut db = self.offline_index()?;
        let i = db.index(&q.offline_id)?;
        let r = &db.items[i];
        require(
            !q.forget_only || !r.pending || r.checked(self.app).is_err(),
            "INVALID_INPUT",
            "未完成的下载须连同临时文件一起清理。",
        )?;
        let path = r.path(self.app)?;
        if !q.forget_only {
            r.checked(self.app)?;
        }
        let bind = |token: &str| {
            fingerprint(&(
                &self.scope,
                &r.offline_id,
                &r.name,
                &r.sha256,
                q.forget_only,
                token,
            ))
        };
        if q.confirmation.is_empty() {
            let confirmation = random_id()?;
            let expires = now() + 180;
            let preview = json!({"state":"awaiting_confirmation","file":r.view(self.app),
                "forget_only":q.forget_only,"expires":expires,"confirmation":confirmation,
                "instruction":if q.forget_only{"仅移除本机记录、备注和书签，保留现有文件。"}else{"删除当前账号的本机副本、备注和书签。不会删除云盘或课程原件。"}});
            db.items[i].removal = Some(Removal {
                fingerprint: bind(&confirmation)?,
                expires,
                forget_only: q.forget_only,
            });
            db.save(self.app)?;
            return Ok(preview);
        }
        let key = bind(&q.confirmation)?;
        require(
            r.removal.as_ref().is_some_and(|v| {
                v.expires > now() && v.fingerprint == key && v.forget_only == q.forget_only
            }),
            "STALE",
            "移除确认已失效，请重新核对文件。",
        )?;
        self.verify_generation()?;
        db.items[i].removal = None;
        db.save(self.app)?;
        if !q.forget_only {
            fs::remove_file(&path)?;
            require(
                !path.try_exists()?,
                "OFFLINE_CHANGED",
                "文件发生变化，请刷新下载记录。",
            )?;
        }
        db.items.remove(i);
        db.save(self.app)?;
        Ok(json!({"removed":true,"deleted_file":!q.forget_only,"offline_id":q.offline_id}))
    }
}

impl Core {
    /// Export only a verified download. Arbitrary paths, inbox files and unfinished
    /// downloads cannot be addressed through this method.
    pub fn offline_export(&self, key: &str, preview: bool) -> Result<OfflineFile> {
        let app = self.account_core(self.account_id())?;
        let _hold = app.hold_reader()?;
        let session = app.session()?;
        let db = Library::load(&app, &session.identity.owner()?)?;
        let r = db.get(key)?;
        require(!r.pending, "INCOMPLETE", "下载未完成，暂时无法导出。")?;
        require(
            !preview || matches!(r.kind(), "image" | "pdf"),
            "NO_PREVIEW",
            "此格式或大小不支持预览。",
        )?;
        let file = r.checked(&app)?;
        require(
            app.session()?.generation == session.generation,
            "ACCOUNT_CHANGED",
            "当前身份已变更，请重新打开文件。",
        )?;
        Ok(OfflineFile {
            file,
            name: r.name.clone(),
            bytes: r.bytes,
            sha256: r.sha256.clone(),
        })
    }
}
