//! Only explicitly staged, private files in the resolved account's inbox are addressable.
//! No operation takes a directory or source path. Logout intentionally keeps this inbox.
#[cfg(test)]
mod tests;

use crate::{
    Core,
    auth::Client,
    common::*,
    storage::{self, MAX_UPLOAD, MIB},
};
use rusqlite::params;
use serde_json::{Value, json};
use std::{
    fs::{self, Metadata},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const MAX_TEXT: usize = 256 * 1024;
const PAGE: usize = 16 * 1024;
const TIMEOUT: i64 = 180;
// Real action owners are 64 hexadecimal characters. This separate local slot cannot
// match an online confirm ticket, and does not create sidecars after the last removal.
const OWNER: &str = "inbox-local";

fn stale() -> Problem {
    err(
        "INBOX_CHANGED",
        "待交副本已变更，请重新查看文件并核对摘要。",
    )
}
fn check_name(name: &str) -> Result<()> {
    require(
        storage::allowed_attachment(name) && clean(name, 210) == name,
        "BAD_FILE",
        "请使用当前账号待交文件的完整名称，不能传入路径。",
    )
}
fn ext(name: &str) -> String {
    name.rsplit_once('.')
        .map_or_else(String::new, |(_, suffix)| suffix.to_ascii_lowercase())
}
fn kind(name: &str) -> &'static str {
    match ext(name).as_str() {
        "txt" | "md" | "csv" => "text",
        "png" | "jpg" | "jpeg" => "image",
        _ => "metadata",
    }
}
fn stamp(meta: &Metadata) -> Result<String> {
    require(meta.is_file(), "UNSAFE_FILE", "只支持普通文件。")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        require(
            meta.nlink() == 1
                && meta.uid() == rustix::process::geteuid().as_raw()
                && meta.mode() & 0o077 == 0,
            "UNSAFE_FILE",
            "待交文件需要归本人独占，不能是链接。",
        )?;
        fingerprint(&(
            meta.dev(),
            meta.ino(),
            meta.len(),
            meta.ctime(),
            meta.ctime_nsec(),
            meta.mtime(),
            meta.mtime_nsec(),
        ))
    }
    #[cfg(not(unix))]
    {
        fingerprint(&(meta.len(), meta.modified()?, meta.created().ok()))
    }
}

struct Snapshot {
    name: String,
    path: PathBuf,
    stamp: String,
    bytes: Vec<u8>,
    hash: String,
    revision: String,
    modified: Option<u64>,
}

impl Snapshot {
    fn open(app: &Core, name: &str) -> Result<Self> {
        check_name(name)?;
        let dir = app.paths.inbox()?;
        let path = dir.join(name);
        let mut found = false;
        for entry in fs::read_dir(&dir)? {
            if entry?.file_name() == name {
                found = true;
                break;
            }
        }
        require(
            found,
            "FILE_MISSING",
            "在当前账号的待交目录中没有找到指定文件。",
        )?;
        let mut source = storage::private_read(&path)?;
        let meta = source.metadata()?;
        let identity = stamp(&meta)?;
        require(
            meta.len() <= MAX_UPLOAD,
            "FILE_TOO_LARGE",
            "待交文件超过 50 MiB。",
        )?;
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        Read::by_ref(&mut source)
            .take(MAX_UPLOAD + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 != meta.len() || stamp(&source.metadata()?)? != identity {
            return Err(stale());
        }
        let hash = digest(&bytes);
        let revision = fingerprint(&("inbox-v1", app.account_id(), name, &identity, &hash))?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        let file = Self {
            name: name.into(),
            path,
            stamp: identity,
            bytes,
            hash,
            revision,
            modified,
        };
        file.check_path()?;
        Ok(file)
    }

    fn check_path(&self) -> Result<()> {
        if stamp(&self.path.symlink_metadata().map_err(|_| stale())?)? != self.stamp {
            return Err(stale());
        }
        Ok(())
    }
    fn checked(app: &Core, name: &str, revision: &str) -> Result<Self> {
        let data = Self::open(app, name)?;
        if revision != data.revision {
            return Err(stale());
        }
        Ok(data)
    }
    fn summary(&self) -> Value {
        json!({"name":self.name,"bytes":self.bytes.len(),"sha256":self.hash,"revision":self.revision,
            "kind":kind(&self.name),"modified":self.modified})
    }
    fn preview_text(&self, offset: usize) -> Result {
        require(
            kind(&self.name) == "text",
            "NO_TEXT",
            "只预览 UTF-8 编码的 TXT、Markdown 或 CSV 文本。",
        )?;
        let body = std::str::from_utf8(&self.bytes)
            .ok()
            .filter(|s| !s.contains('\0'))
            .ok_or_else(|| err("INVALID_UTF8", "文件不是可预览的 UTF-8 纯文本。"))?;
        require(
            body.is_char_boundary(offset),
            "INVALID_OFFSET",
            "请使用上一页返回的 next_offset。",
        )?;
        let mut end = body.len().min(offset.saturating_add(PAGE));
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        if body.as_bytes().get(end) == Some(&b'\n') && body[..end].ends_with('\r') {
            end -= 1;
        }
        let raw = &body[offset..end];
        let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
        let preview = clean(&normalized, PAGE);
        let mut result = self.summary();
        result["text"] = json!(preview);
        result["redacted"] = json!(preview != normalized);
        result["normalized_line_endings"] = json!(normalized != raw);
        result["offset"] = json!(offset);
        result["next_offset"] = json!((end < body.len()).then_some(end));
        result["complete"] = json!(end == body.len());
        Ok(result)
    }
    fn preview_image(self) -> Result {
        require(
            self.bytes.len() as u64 <= 8 * MIB,
            "TOO_LARGE",
            "图片预览最多支持 8 MiB。",
        )?;
        let matches = matches!(
            (ext(&self.name).as_str(), image::guess_format(&self.bytes)),
            ("png", Ok(image::ImageFormat::Png)) | ("jpg" | "jpeg", Ok(image::ImageFormat::Jpeg))
        );
        require(
            matches,
            "BAD_FILE",
            "请选择内容与扩展名一致的 PNG 或 JPEG 图片。",
        )?;
        crate::polls::reencode_pixels(&self.bytes)
            .map_err(|_| err("BAD_FILE", "图片过大、已损坏或无法安全预览。"))
    }
}

impl Core {
    pub(crate) fn inbox_file(
        &self,
        name: &str,
        revision: &str,
        preview: bool,
        offset: usize,
    ) -> Result {
        let file = Snapshot::open(self, name)?;
        if !revision.is_empty() && file.revision != revision {
            return Err(stale());
        }
        if preview {
            require(
                offset == 0 || !revision.is_empty(),
                "MISSING_REVISION",
                "继续查看时请提供上一页返回的 revision。",
            )?;
            file.preview_text(offset)
        } else {
            require(
                offset == 0,
                "INVALID_OFFSET",
                "仅查看正文时允许指定页位置。",
            )?;
            Ok(file.summary())
        }
    }
    pub(crate) fn inbox_image(&self, name: &str, revision: &str) -> Result {
        let file = Snapshot::open(self, name)?;
        if !revision.is_empty() && file.revision != revision {
            return Err(stale());
        }
        file.preview_image()
    }

    pub(crate) fn inbox_create_text(&self, name: &str, text: &str) -> Result {
        check_name(name)?;
        require(
            matches!(ext(name).as_str(), "txt" | "md"),
            "BAD_FILE",
            "新建文本请使用 .txt 或 .md 扩展名。",
        )?;
        require(
            !text.is_empty()
                && text.len() <= MAX_TEXT
                && !text
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
            "BAD_TEXT",
            "请输入 1 字节至 256 KiB 的纯文本，不支持二进制内容。",
        )?;
        let dir = self.paths.inbox()?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        tmp.write_all(text.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(dir.join(name))
            .map_err(|e| match e.error.kind() {
                std::io::ErrorKind::AlreadyExists => {
                    err("FILE_EXISTS", "已有同名待交文件，请换一个名称。")
                }
                _ => e.error.into(),
            })?;
        let file = Snapshot::open(self, name)?;
        if file.bytes != text.as_bytes() {
            return Err(stale());
        }
        let mut out = file.summary();
        out["created"] = json!(true);
        out["uploaded"] = json!(false);
        Ok(out)
    }

    pub(crate) fn inbox_rename(&self, name: &str, new_name: &str, revision: &str) -> Result {
        check_name(new_name)?;
        require(name != new_name, "NO_CHANGE", "新名称与原名称相同。")?;
        let old = Snapshot::checked(self, name, revision)?;
        require(
            ext(name) == ext(new_name),
            "EXTENSION_CHANGED",
            "改名时请保留原扩展名。",
        )?;
        let dir = self.paths.inbox()?;
        old.check_path()?;
        rename_new(&dir, name, new_name)?;
        let renamed = Snapshot::open(self, new_name)?;
        if renamed.hash != old.hash {
            return Err(stale());
        }
        let mut result = renamed.summary();
        result["previous_name"] = json!(name);
        result["uploaded"] = json!(false);
        Ok(result)
    }

    pub(crate) fn inbox_remove(
        &self,
        name: &str,
        revision: &str,
        confirmation: &str,
        cancel: bool,
    ) -> Result {
        let file = Snapshot::checked(self, name, revision)?;
        let scope = self.account_id();
        let bind = |nonce: &str| fingerprint(&(OWNER, scope, name, &file.revision, nonce));
        if confirmation.is_empty() {
            require(!cancel, "INVALID_INPUT", "取消时请提供待取消的确认凭据。")?;
            let challenge = random_id()?;
            let token = bind(&challenge)?;
            let issued = now();
            let expires = issued + TIMEOUT;
            self.transact(|tx|{
                tx.execute("DELETE FROM actions WHERE owner=?1 AND scope=?2 AND kind='inbox_remove'",params![OWNER,scope])?;
                tx.execute("INSERT INTO actions(ticket,owner,scope,target,kind,label,issued,expires,state) VALUES(?1,?2,?3,?4,'inbox_remove','待交副本',?5,?6,'pending')",
                    params![token,OWNER,scope,&file.revision,issued,expires])?;
                Ok(())
            })?;
            return Ok(
                json!({"state":"awaiting_confirmation","file":file.summary(),
                "account_id":scope,"account_name":self.account_name(),"expires":expires,"confirmation":challenge,
                "instruction":"将永久删除本机当前账号的这一份待交副本，使用该副本的旧预览将失效。不会删除来源文件、云盘或离线资料，也不撤回已提交内容。"}),
            );
        }
        require(confirmation.len() == 32, "STALE", "确认凭据无效或已失效。")?;
        let key = bind(confirmation)?;
        // Claim and erase the request before removing the file. Replays can never
        // delete a replacement, even if an identical copy is staged later.
        self.transact(|tx|{
            let count=tx.execute("DELETE FROM actions WHERE ticket=?1 AND owner=?2 AND scope=?3 AND target=?4 AND kind='inbox_remove' AND state='pending' AND issued<=?5 AND expires>?5",
               params![key,OWNER,scope,&file.revision,now()])?;
            require(count==1,"STALE","确认已取消、过期或与文件不匹配。请重新核对。")
        })?;
        if cancel {
            return Ok(json!({"state":"cancelled","removed":false,"name":name}));
        }
        file.check_path()?;
        fs::remove_file(&file.path)?;
        Ok(
            json!({"state":"removed","removed":true,"name":name,"bytes":file.bytes.len(),
            "message":"已删除本机待交副本。云盘、来源文件和已提交内容没有变化。"}),
        )
    }
}

#[cfg(any(target_os = "linux", target_vendor = "apple", target_os = "android"))]
fn rename_new(dir: &Path, old: &str, new: &str) -> Result<()> {
    use rustix::fs::{Mode, OFlags, RenameFlags, open, renameat_with};
    let fd = open(
        dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(std::io::Error::from)?;
    renameat_with(&fd, old, &fd, new, RenameFlags::NOREPLACE).map_err(|e| {
        if e == rustix::io::Errno::EXIST {
            err("FILE_EXISTS", "已有同名待交文件，未覆盖。")
        } else {
            std::io::Error::from(e).into()
        }
    })
}
#[cfg(not(any(target_os = "linux", target_vendor = "apple", target_os = "android")))]
fn rename_new(_dir: &Path, _old: &str, _new: &str) -> Result<()> {
    Err(err("UNSUPPORTED", "此平台不支持安全的独占改名。"))
}

impl Client<'_> {
    pub(crate) fn inbox_to_offline(&self, name: &str, revision: &str) -> Result {
        let file = Snapshot::checked(self.app, name, revision)?;
        self.verify_generation()?;
        let mut record = self.register_inbox_copy(&file.name, &file.bytes)?;
        record.as_object_mut().ok_or_else(unknown)?.remove("path");
        record["source_kept"] = json!(true);
        record["uploaded"] = json!(false);
        Ok(record)
    }
}
