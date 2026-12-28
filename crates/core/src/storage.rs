use crate::common::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;
use sha2::{Digest, Sha256};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::{
    env,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub const MIB: u64 = 1024 * 1024;
pub const MAX_UPLOAD: u64 = 50 * MIB;
pub const MAX_DOWNLOAD: u64 = 500 * MIB;

#[derive(Clone)]
pub struct Paths {
    pub(crate) root: PathBuf,
    pub(crate) downloads: PathBuf,
}
impl Paths {
    pub fn new(root: PathBuf, downloads: PathBuf) -> Result<Self> {
        require(
            root.is_absolute() && downloads.is_absolute() && downloads != root,
            "BAD_HOME",
            "数据和下载目录须为独立的绝对路径。",
        )?;
        private_dir(&root)?;
        Ok(Self { root, downloads })
    }
    pub fn from_env() -> Result<Self> {
        let base = env::home_dir().ok_or_else(|| err("BAD_HOME", "找不到本机用户目录。"))?;
        let root = env::var_os("AXXT_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| base.join(".config/agent-xuexitong-rs"));
        let downloads = env::var_os("AXXT_DOWNLOADS")
            .map(PathBuf::from)
            .unwrap_or_else(|| base.join("Downloads/Agent-Xuexitong"));
        Self::new(root, downloads)
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub(crate) fn inbox(&self) -> Result<PathBuf> {
        let dir = self.root.join("inbox");
        private_dir(&dir)?;
        Ok(dir)
    }
    pub(crate) fn get<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let file = self.root.join(name);
        if !file.try_exists()? {
            return Ok(None);
        }
        let raw = read_private(&file, 2 * MIB)?;
        serde_json::from_slice(&raw)
            .map(Some)
            .map_err(|_| err("BAD_STATE", "本地状态格式无效，请核对数据目录。"))
    }
    pub(crate) fn put<T: Serialize>(&self, name: &str, data: &T) -> Result<()> {
        let buf = serde_json::to_vec(data).map_err(|_| bad())?;
        require(buf.len() <= 2 * MIB as usize, "TOO_LARGE", "本地状态过大。")?;
        self.write(name, &buf)
    }
    pub(crate) fn write(&self, name: &str, bytes: &[u8]) -> Result<()> {
        private_dir(&self.root)?;
        let mut tmp = NamedTempFile::new_in(&self.root)?;
        tmp.write_all(bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.root.join(name)).map_err(|e| e.error)?;
        Ok(())
    }
    pub(crate) fn remove(&self, name: &str) -> Result<()> {
        match fs::remove_file(self.root.join(name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            res => Ok(res?),
        }
    }
    pub(crate) fn lock(&self, name: &str) -> Result<File> {
        let file = private_rw(&self.root.join(name))?;
        file.try_lock()
            .map_err(|_| err("BUSY", "另一个进程正在处理请求，稍后再试。"))?;
        Ok(file)
    }
}

pub(crate) fn private_dir(path: &Path) -> Result<()> {
    require(
        path.is_absolute() && !path.is_symlink(),
        "UNSAFE_DIR",
        "数据目录不能为符号链接。",
    )?;
    let mut dir = DirBuilder::new();
    dir.recursive(true);
    #[cfg(unix)]
    dir.mode(0o700);
    dir.create(path)?;
    let info = path.symlink_metadata()?;
    require(info.is_dir(), "UNSAFE_DIR", "请使用私有目录。")?;
    #[cfg(unix)]
    require(
        info.uid() == rustix::process::geteuid().as_raw() && info.mode() & 0o077 == 0,
        "UNSAFE_DIR",
        "数据目录须归当前用户所有，权限应为 0700。",
    )?;
    Ok(())
}

fn opened(path: &Path, private: bool, write: bool) -> Result<File> {
    require(!path.is_symlink(), "UNSAFE_FILE", "不接受文件链接。")?;
    let mut opts = OpenOptions::new();
    opts.read(true).write(write).create(write);
    #[cfg(unix)]
    opts.mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let f = opts.open(path)?;
    let m = f.metadata()?;
    require(m.is_file(), "UNSAFE_FILE", "只支持普通文件。")?;
    #[cfg(unix)]
    if private {
        require(
            m.nlink() == 1
                && m.uid() == rustix::process::geteuid().as_raw()
                && m.mode() & 0o077 == 0,
            "UNSAFE_FILE",
            "需要当前账号私有的普通文件，权限应为 0600。",
        )?;
    }
    Ok(f)
}
pub(crate) fn private_rw(path: &Path) -> Result<File> {
    opened(path, true, true)
}
pub(crate) fn read_private(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    opened(path, true, false)?
        .take(limit + 1)
        .read_to_end(&mut out)?;
    require(out.len() as u64 <= limit, "TOO_LARGE", "文件超过大小限制。")?;
    Ok(out)
}
pub(crate) fn filename(raw: &str) -> Result<String> {
    let safe: String = raw
        .chars()
        .map(|c| {
            if c.is_control()
                || "/\\:*?\"<>|".contains(c)
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let safe = safe.trim_matches([' ', '.']);
    let base = safe
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    require(
        !safe.is_empty()
            && safe.len() <= 210
            && !matches!(base.as_str(), "CON" | "AUX" | "PRN" | "NUL")
            && !(1..=9).any(|n| base == format!("COM{n}") || base == format!("LPT{n}")),
        "BAD_NAME",
        "文件名为空、过长或为系统保留名称。",
    )?;
    Ok(safe.to_owned())
}
pub(crate) fn store(
    dir: &Path,
    name: &str,
    mut input: impl Read,
    limit: u64,
    expected: Option<u64>,
) -> Result {
    private_dir(dir)?;
    let name = filename(name)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    let mut size = 0u64;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        require(size <= limit, "FILE_TOO_LARGE", "文件超过允许大小。")?;
        tmp.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
    }
    require(
        size > 0 && expected.is_none_or(|n| n == size),
        "INCOMPLETE",
        "未收到完整文件，未保存。",
    )?;
    tmp.as_file().sync_all()?;
    for i in 0..10 {
        let path = if i == 0 {
            dir.join(&name)
        } else {
            dir.join(format!("{}-{name}", &random_id()?[..8]))
        };
        match tmp.persist_noclobber(&path) {
            Ok(_) => {
                return Ok(
                    json!({"path":path,"bytes":size,"sha256":format!("{:x}",hash.finalize())}),
                );
            }
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => tmp = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    Err(err("FILE_EXISTS", "无法分配新文件名。"))
}
pub(crate) fn allowed_attachment(name: &str) -> bool {
    filename(name).is_ok_and(|s| s == name)
        && matches!(
            Path::new(name)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "pdf"
                | "doc"
                | "docx"
                | "ppt"
                | "pptx"
                | "xls"
                | "xlsx"
                | "txt"
                | "csv"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "zip"
                | "rar"
                | "7z"
                | "mp3"
                | "mp4"
        )
}
pub fn stage(paths: &Paths, path: &Path) -> Result {
    let f = opened(path, false, false)?;
    let name = path.file_name().and_then(|s| s.to_str()).ok_or_else(bad)?;
    require(
        allowed_attachment(name),
        "BAD_FILE",
        "不支持该文件名或文件类型。",
    )?;
    let size = f.metadata()?.len();
    require(size <= MAX_UPLOAD, "FILE_TOO_LARGE", "附件超过 50 MiB。")?;
    let mut result = store(&paths.inbox()?, name, f, MAX_UPLOAD, Some(size))?;
    result["name"] = json!(
        Path::new(result["path"].as_str().ok_or_else(bad)?)
            .file_name()
            .and_then(|v| v.to_str())
    );
    result["uploaded"] = json!(false);
    Ok(result)
}
pub(crate) fn inbox(paths: &Paths) -> Result {
    let mut files = Vec::new();
    for entry in fs::read_dir(paths.inbox()?)? {
        let p = entry?;
        if !p.file_type()?.is_file() {
            continue;
        }
        let name = p.file_name().to_string_lossy().to_string();
        if !allowed_attachment(&name) {
            continue;
        }
        files.push(json!({"name":name,"bytes":p.metadata()?.len()}));
    }
    files.sort_by(|x, y| x["name"].as_str().cmp(&y["name"].as_str()));
    files.truncate(100);
    Ok(json!({"directory":paths.inbox()?,"files":files}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic_and_bounded() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("private");
        let a = store(&root, "x", &b"abc"[..], 3, Some(3)).unwrap();
        let b = store(&root, "x", &b"def"[..], 3, None).unwrap();
        assert_ne!(a["path"], b["path"]);
        assert_eq!(read_private(&root.join("x"), 10).unwrap(), b"abc");
        assert!(store(&root, "incomplete", &b"x"[..], 2, Some(2)).is_err());
        assert!(store(&root, "huge", &b"xyz"[..], 2, None).is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        assert!(filename("NUL.jpg").is_err());
        assert!(!filename("../foo").unwrap().contains('/'));
    }
    #[test]
    #[cfg(unix)]
    fn block_links_and_world_readable() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        let b = d.path().join("b");
        fs::write(&a, "sensitive").unwrap();
        symlink(&a, &b).unwrap();
        assert!(read_private(&b, 256).is_err());
        assert!(private_dir(&b).is_err());
        fs::set_permissions(&a, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_private(&a, 256).is_err());
    }
}
