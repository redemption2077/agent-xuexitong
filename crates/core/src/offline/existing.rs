//! Only the authenticated operator may adopt a pre-index download, by opaque identity
//! and explicit selection. No client-supplied filename becomes a filesystem path.
use super::*;
use crate::net::Plan;

struct Candidate {
    key: String,
    name: String,
    bytes: u64,
    modified: u64,
}

impl Library {
    fn candidates(&self, app: &Core) -> Result<(Vec<Candidate>, bool)> {
        let folder = &app.paths.downloads;
        let default = std::env::home_dir().map(|home| home.join("Downloads/Agent-Xuexitong"));
        // Custom download destinations may contain files unrelated to this application.
        let standard = if app.account_id() == "primary" {
            default.as_ref() == Some(folder)
                || (app.paths.root.file_name().is_some_and(|n| n == "account")
                    && app
                        .paths
                        .root
                        .parent()
                        .is_some_and(|p| p.join("downloads") == *folder))
                || (app.is_demo()
                    && app
                        .paths
                        .root
                        .parent()
                        .is_some_and(|p| p.join("files") == *folder))
        } else {
            *folder == app.paths.root.join("downloads")
        };
        require(
            standard,
            "CUSTOM_FOLDER",
            "自定义下载目录不自动扫描。新下载仍会登记到离线资料。",
        )?;
        if !folder.try_exists()? {
            return Ok((vec![], false));
        }
        storage::private_dir(folder)?;
        let names = self.items.iter().map(|r| &r.name).collect::<HashSet<_>>();
        let mut result = vec![];
        let mut truncated = false;
        for (index, entry) in fs::read_dir(folder)?.enumerate() {
            if index >= 5000 || result.len() >= 200 {
                truncated = true;
                break;
            }
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if names.contains(&name)
                || !entry.file_type()?.is_file()
                || !allowed(&name)
                || matches!(extension(&name).as_str(), "bin" | "json")
                || name.starts_with("login-qr.")
            {
                continue;
            }
            let Ok(file) = storage::private_read(&entry.path()) else {
                continue;
            };
            let metadata = file.metadata()?;
            let bytes = metadata.len();
            if !(1..=MAX_DOWNLOAD).contains(&bytes) {
                continue;
            }
            let modified = metadata
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            let key = fingerprint(&(
                &self.owner,
                &self.account_id,
                &name,
                bytes,
                modified.as_nanos().to_string(),
            ))?;
            result.push(Candidate {
                key,
                name,
                bytes,
                modified: modified.as_secs(),
            });
        }
        result.sort_by_key(|c| std::cmp::Reverse(c.modified));
        Ok((result, truncated))
    }

    fn register(&mut self, app: &Core, name: String, bytes: u64, sha256: String) -> Result {
        self.room()?;
        require(
            !self.items.iter().any(|r| !r.pending && r.name == name),
            "OFFLINE_EXISTS",
            "这个文件已经在离线资料中。",
        )?;
        let mut r = Record::new(Source::Local, name)?;
        r.bytes = bytes;
        r.total = Some(bytes);
        r.sha256 = sha256;
        let output = r.view(app);
        self.items.push(r);
        self.save(app)?;
        Ok(output)
    }
}

impl Client<'_> {
    pub(crate) fn store_registered(&self, name: &str, bytes: &[u8]) -> Result {
        self.store_offline_copy(name, bytes, 32 * MIB)
    }
    pub(crate) fn register_inbox_copy(&self, name: &str, bytes: &[u8]) -> Result {
        require(
            storage::allowed_attachment(name),
            "BAD_FILE",
            "待交文件名称或类型不受支持。",
        )?;
        self.store_offline_copy(name, bytes, MAX_UPLOAD)
    }
    fn store_offline_copy(&self, name: &str, bytes: &[u8], maximum: u64) -> Result {
        require(
            bytes.len() as u64 <= maximum,
            "FILE_TOO_LARGE",
            "文件超过当前操作允许的大小。",
        )?;
        let db = self.offline_index()?;
        db.room()?;
        let name = if extension(name) == "json" {
            name.to_string()
        } else {
            crate::files::download_name(name, "application/octet-stream")?
        };
        require(allowed(&name), "BAD_NAME", "文件名称无法安全保存。")?;
        let name = db.reserved_name(&name)?;
        crate::files::validate_prefix(&bytes[..bytes.len().min(1024)])?;
        let saved = storage::store(
            &self.app.paths.downloads,
            &name,
            bytes,
            maximum,
            Some(bytes.len() as u64),
        )?;
        self.register_download(db, saved)
    }

    // Also used by attachment handlers. The caller has already revalidated the source.
    pub(crate) fn download_registered(
        &self,
        plan: Plan<'_>,
        name: &str,
        expected: Option<u64>,
    ) -> Result {
        let db = self.offline_index()?;
        db.room()?;
        let name = db.reserved_name(name)?;
        let saved = crate::files::download(plan, &self.app.paths.downloads, &name, expected)?;
        self.register_download(db, saved)
    }
    fn register_download(&self, mut db: Library, saved: Value) -> Result {
        let path = Path::new(saved["path"].as_str().ok_or_else(bad)?);
        let basename = path.file_name().and_then(|s| s.to_str()).ok_or_else(bad)?;
        self.verify_generation()?;
        let mut result = db.register(
            self.app,
            basename.to_owned(),
            saved["bytes"].as_u64().ok_or_else(bad)?,
            string(&saved["sha256"]),
        )?;
        result["path"] = json!(path);
        Ok(result)
    }
}

impl Core {
    pub fn offline_existing(&self) -> Result {
        let app = self.account_core(self.account_id())?;
        let _guard = app.hold_reader()?;
        let session = app.session()?;
        let db = Library::load(&app, &session.identity.owner()?)?;
        let (files, truncated) = db.candidates(&app)?;
        let items=files.into_iter().map(|f|json!({"candidate_id":f.key,"name":f.name,"bytes":f.bytes,"modified":f.modified})).collect::<Vec<_>>();
        require(
            app.session()?.generation == session.generation,
            "ACCOUNT_CHANGED",
            "登录已变更，请刷新。",
        )?;
        Ok(json!({"items":items,"truncated":truncated}))
    }
    pub fn offline_adopt(&self, key: &str) -> Result {
        let app = self.account_core(self.account_id())?;
        let _guard = app.lock_account()?;
        let session = app.session()?;
        let mut db = Library::load(&app, &session.identity.owner()?)?;
        let candidate = db
            .candidates(&app)?
            .0
            .into_iter()
            .find(|c| c.key == key)
            .ok_or_else(changed)?;
        let mut file = storage::private_read(&app.paths.downloads.join(&candidate.name))?;
        require(
            file.metadata()?.len() == candidate.bytes,
            "OFFLINE_CHANGED",
            "文件已发生变化，请重新选择。",
        )?;
        let hash = checksum(&mut file, candidate.bytes)?;
        require(
            app.session()?.generation == session.generation,
            "ACCOUNT_CHANGED",
            "登录已变更，请刷新。",
        )?;
        db.register(&app, candidate.name, candidate.bytes, hash)
    }
}
