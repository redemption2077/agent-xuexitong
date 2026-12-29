//! Opt-in protection for the two login records. Key material stays outside the data directory.
//! No key, account identity or file path is returned by the local maintenance commands.
use crate::{
    Core,
    auth::{QR, Qr, SESSION, Session},
    common::*,
    storage::{MIB, Paths, read_private},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use zeroize::Zeroizing;

const PLAIN: &str = "private_file";
const ENCRYPTED: &str = "aes_256_gcm";
const MAX_PLAIN: u64 = 2 * MIB;

pub(crate) fn is_credential(name: &str) -> bool {
    matches!(name, SESSION | QR)
}

fn key_required() -> Problem {
    err(
        "CREDENTIAL_KEY_REQUIRED",
        "请设置 AXXT_KEY_FILE，指向原来的私有密钥文件。",
    )
}
fn invalid_key() -> Problem {
    err(
        "INVALID_CREDENTIAL_KEY",
        "AXXT_KEY_FILE 须指向独立的 32 字节私有密钥文件，请检查路径和权限。",
    )
}
fn locked() -> Problem {
    err(
        "CREDENTIAL_UNLOCK_FAILED",
        "会话验证失败，请核对密钥、账号和文件完整性。",
    )
}
fn invalid_state() -> Problem {
    err("BAD_STATE", "本地会话格式无效，请核对数据目录。")
}

// Keep the same filenames and JSON encoding. A single field identifies the version.
// The payload is nonce || ciphertext || authentication tag, all in standard Base64.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    axxt_aes256gcm_v1: String,
}

// Both legacy schemas always contain a cookie array. Reject damaged or unknown
// envelopes instead of suggesting that the operator migrate them as plaintext.
#[derive(Deserialize)]
struct Legacy {
    #[serde(rename = "cookies")]
    _cookies: serde::de::IgnoredAny,
}

enum Record {
    Plain(Zeroizing<Vec<u8>>),
    Encrypted(Envelope),
}

impl Record {
    fn format(&self) -> &'static str {
        match self {
            Self::Plain(_) => PLAIN,
            Self::Encrypted(_) => ENCRYPTED,
        }
    }

    fn decode<T: DeserializeOwned>(
        self,
        key: Option<&LessSafeKey>,
        aad: Aad<Vec<u8>>,
    ) -> Result<T> {
        let bytes = self.open(key, aad)?;
        serde_json::from_slice(&bytes).map_err(|_| invalid_state())
    }

    fn open(self, key: Option<&LessSafeKey>, aad: Aad<Vec<u8>>) -> Result<Zeroizing<Vec<u8>>> {
        match self {
            Self::Plain(bytes) => {
                require(
                    key.is_none(),
                    "CREDENTIAL_MIGRATION_REQUIRED",
                    "已设置密钥，旧会话仍为明文。请先按原配置完成扫码，在本机执行 axxt credentials encrypt 或取消密钥配置。",
                )?;
                Ok(bytes)
            }
            Self::Encrypted(data) => {
                let key = key.ok_or_else(key_required)?;
                let mut bytes = Zeroizing::new(
                    STANDARD
                        .decode(data.axxt_aes256gcm_v1)
                        .map_err(|_| locked())?,
                );
                let prefix = bytes.get(..NONCE_LEN).ok_or_else(locked)?;
                let nonce = Nonce::try_assume_unique_for_key(prefix).map_err(|_| locked())?;
                let len = key
                    .open_within(nonce, aad, &mut bytes, NONCE_LEN..)
                    .map_err(|_| locked())?
                    .len();
                require(len as u64 <= MAX_PLAIN, "TOO_LARGE", "本地会话过大。")?;
                bytes.truncate(len);
                Ok(bytes)
            }
        }
    }
}

impl Paths {
    fn key(&self) -> Result<Option<LessSafeKey>> {
        let Some(file) = &self.key_file else {
            return Ok(None);
        };
        if !file.is_absolute() {
            return Err(invalid_key());
        }
        let canonical = file.canonicalize().map_err(|_| invalid_key())?;
        let host = self.host_paths();
        if canonical.starts_with(host.root.canonicalize().map_err(|_| invalid_key())?)
            || host
                .downloads
                .canonicalize()
                .is_ok_and(|dir| canonical.starts_with(dir))
        {
            return Err(invalid_key());
        }
        let raw = Zeroizing::new(read_private(file, 32).map_err(|_| invalid_key())?);
        let key = UnboundKey::new(&AES_256_GCM, &raw).map_err(|_| invalid_key())?;
        Ok(Some(LessSafeKey::new(key)))
    }

    // The original home directory and its explicitly selected primary profile share a scope.
    // Absolute paths are intentionally excluded so restoring a backup to another host works.
    fn context(&self, name: &str) -> Aad<Vec<u8>> {
        let id = match self.account_id() {
            "" => "primary",
            id => id,
        };
        Aad::from(format!("axxt_aes256gcm_v1\0{id}\0{name}").into_bytes())
    }

    fn record(&self, name: &str) -> Result<Option<Record>> {
        let path = self.root.join(name);
        require(!path.is_symlink(), "UNSAFE_FILE", "会话文件不能为链接。")?;
        if !path.try_exists()? {
            return Ok(None);
        }
        // An envelope may expand a 2 MiB record through Base64, but neither form is unbounded.
        let bytes = Zeroizing::new(read_private(&path, 3 * MIB)?);
        let record = match serde_json::from_slice::<Envelope>(&bytes) {
            Ok(envelope) => Record::Encrypted(envelope),
            Err(_) if serde_json::from_slice::<Legacy>(&bytes).is_ok() => {
                require(
                    bytes.len() as u64 <= MAX_PLAIN,
                    "TOO_LARGE",
                    "本地会话过大。",
                )?;
                Record::Plain(bytes)
            }
            Err(_) if self.key_file.is_some() => return Err(locked()),
            Err(_) => return Err(invalid_state()),
        };
        Ok(Some(record))
    }

    pub(crate) fn read_credential<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let Some(record) = self.record(name)? else {
            return Ok(None);
        };
        record
            .decode(self.key()?.as_ref(), self.context(name))
            .map(Some)
    }

    fn seal(&self, name: &str, key: &LessSafeKey, mut bytes: Zeroizing<Vec<u8>>) -> Result<()> {
        let mut prefix = [0_u8; NONCE_LEN];
        getrandom::fill(&mut prefix).map_err(|_| err("ENTROPY", "系统随机数不可用。"))?;
        let nonce = Nonce::assume_unique_for_key(prefix);
        let tag = key
            .seal_in_place_separate_tag(nonce, self.context(name), &mut bytes)
            .map_err(|_| err("CREDENTIAL_ENCRYPT_FAILED", "无法加密登录会话。"))?;
        let payload = [prefix.as_slice(), &bytes, tag.as_ref()].concat();
        let envelope = Envelope {
            axxt_aes256gcm_v1: STANDARD.encode(payload),
        };
        let data = serde_json::to_vec(&envelope).map_err(|_| invalid_state())?;
        self.write(name, &data)
    }

    pub(crate) fn save_credential(&self, name: &str, data: Vec<u8>) -> Result<()> {
        let bytes = Zeroizing::new(data);
        let key = self.key()?;
        // Refuse accidental fallback or key changes even if a writer bypassed the login checks.
        if let Some(old) = self.record(name)? {
            old.open(key.as_ref(), self.context(name))?;
        }
        match key {
            Some(key) => self.seal(name, &key, bytes),
            None => self.write(name, &bytes),
        }
    }

    pub(crate) fn check_credential_write(&self) -> Result<()> {
        let key = self.key()?;
        if let Some(qr) = self.record(QR)? {
            qr.decode::<Qr>(key.as_ref(), self.context(QR))?;
        }
        Ok(())
    }
}

impl Core {
    // Take one local snapshot for both status surfaces. Never report an encrypted record
    // as usable based on its header alone or disclose its contents on an error.
    pub(crate) fn credential_state(&self) -> Result<(Option<Session>, Option<Qr>, Value)> {
        let paths = &self.paths;
        let session = paths.record(SESSION)?;
        let qr = paths.record(QR)?;
        let report = json!({
            "mode": if paths.key_file.is_some() { ENCRYPTED } else { PLAIN },
            "session": session.as_ref().map_or("absent", Record::format),
            "qr": qr.as_ref().map_or("absent", Record::format),
        });
        let check = || -> Result<_> {
            let key = paths.key()?;
            let session = session
                .map(|s| s.decode::<Session>(key.as_ref(), paths.context(SESSION)))
                .transpose()?;
            if let Some(s) = &session {
                self.verify_account(&s.identity)?;
            }
            let qr = qr
                .map(|q| q.decode::<Qr>(key.as_ref(), paths.context(QR)))
                .transpose()?;
            Ok((session, qr))
        };
        let (session, qr) = check().map_err(|e| e.with(report.clone()))?;
        Ok((session, qr, report))
    }

    /// Local CLI only. No environment changes, key generation, network I/O or secret arguments.
    pub fn credential_command(&self, action: &str) -> Result {
        if self.account_id().is_empty() {
            return self.account_core("")?.credential_command(action);
        }
        self.check_account()?;
        let paths = &self.paths;
        let encrypt = match action {
            "status" => return self.credential_state().map(|(_, _, report)| report),
            "encrypt" => true,
            "decrypt" => false,
            _ => return Err(bad()),
        };
        let _guard = self.lock_account()?;
        require(
            !paths.root.join(QR).try_exists()?,
            "CREDENTIAL_QR_PENDING",
            "请先使用原配置完成本次扫码，或等二维码过期后按原配置运行 status，再转换会话。",
        )?;
        let key = paths.key()?.ok_or_else(key_required)?;
        let record = paths
            .record(SESSION)?
            .ok_or_else(crate::net::login_required)?;
        let encrypted = matches!(record, Record::Encrypted(_));
        // Only this explicit local operation may read legacy plaintext in encrypted mode.
        let bytes = record.open(encrypted.then_some(&key), paths.context(SESSION))?;
        let session = serde_json::from_slice::<Session>(&bytes).map_err(|_| invalid_state())?;
        self.verify_account(&session.identity)?;
        if encrypted != encrypt {
            if encrypt {
                paths.seal(SESSION, &key, bytes)?;
            } else {
                paths.write(SESSION, &bytes)?;
            }
        }
        Ok(json!({
            "session": if encrypt { ENCRYPTED } else { PLAIN },
            "changed": encrypted != encrypt,
            "unset_key_file": !encrypt,
        }))
    }
}

#[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
mod init_key {
    use super::*;
    use rustix::{
        fs::{
            AtFlags, Mode, OFlags, RenameFlags, fchmod, mkdirat, open, openat, renameat_with,
            statat, unlinkat,
        },
        io::Errno,
    };
    use std::{
        fs::{self, File},
        io::{self, Write},
        os::unix::fs::MetadataExt,
        path::{Component, Path},
    };

    fn unsafe_path() -> Problem {
        err(
            "UNSAFE_KEY_PATH",
            "请使用本人私有目录内的绝对文件路径，避开链接、代码仓库、数据和下载目录。",
        )
    }

    fn exists() -> Problem {
        err(
            "CREDENTIAL_KEY_EXISTS",
            "目标已存在，未覆盖。请保留原密钥或另选新路径。",
        )
    }

    // Resolve each component from its already-open parent. NOFOLLOW on the final file alone
    // would still let a parent symlink redirect a new secret into another directory.
    fn private_parent(output: &Path) -> Result<File> {
        const MARKERS: &[&str] = &[".git", ".hg", ".svn", "Cargo.toml"];
        let parent = output.parent().ok_or_else(unsafe_path)?;
        if !output.is_absolute()
            || output.as_os_str().as_encoded_bytes().ends_with(b"/")
            || output.as_os_str().as_encoded_bytes().ends_with(b"/.")
            || output.components().any(|part| match part {
                Component::RootDir => false,
                Component::Normal(name) => MARKERS.iter().any(|marker| name == *marker),
                _ => true,
            })
        {
            return Err(unsafe_path());
        }
        let (root, downloads) = Paths::environment_roots()?;
        let home = std::env::home_dir().ok_or_else(unsafe_path)?;
        let locations = [
            root,
            downloads,
            home.join("Downloads"),
            home.join(".config/agent-xuexitong-rs"),
        ];
        if locations
            .iter()
            .any(|path| !path.is_absolute() || output.starts_with(path))
        {
            return Err(unsafe_path());
        }
        let mut ancestors = Vec::new();
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut dir = File::from(open("/", flags, Mode::empty()).map_err(|_| unsafe_path())?);
        for part in parent.components() {
            if let Component::Normal(name) = part {
                let next = match openat(&dir, name, flags, Mode::empty()) {
                    Err(Errno::NOENT) => {
                        match mkdirat(&dir, name, Mode::RWXU) {
                            Ok(()) | Err(Errno::EXIST) => {}
                            Err(_) => return Err(unsafe_path()),
                        }
                        openat(&dir, name, flags, Mode::empty())
                    }
                    result => result,
                };
                dir = File::from(next.map_err(|_| unsafe_path())?);
            }
            let info = dir.metadata()?;
            ancestors.push((info.dev(), info.ino()));
            if MARKERS.iter().any(|marker| {
                !matches!(
                    statat(&dir, *marker, AtFlags::SYMLINK_NOFOLLOW),
                    Err(Errno::NOENT)
                )
            }) {
                return Err(unsafe_path());
            }
        }
        // Check identifiers after creating missing directories as well, so a different
        // spelling on a case-insensitive filesystem cannot put a key in a reserved tree.
        for path in locations {
            match fs::metadata(path) {
                Ok(m) if ancestors.contains(&(m.dev(), m.ino())) => return Err(unsafe_path()),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return Err(unsafe_path()),
            }
        }
        let info = dir.metadata()?;
        if info.uid() != rustix::process::geteuid().as_raw() || info.mode() & 0o777 != 0o700 {
            return Err(unsafe_path());
        }
        Ok(dir)
    }

    pub(super) fn create(output: &Path) -> Result {
        let name = output.file_name().ok_or_else(unsafe_path)?;
        let dir = private_parent(output)?;
        match statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW) {
            Err(Errno::NOENT) => {}
            Ok(_) => return Err(exists()),
            Err(_) => return Err(unsafe_path()),
        }
        let mut bytes = Zeroizing::new([0_u8; 32]);
        getrandom::fill(&mut *bytes).map_err(|_| err("ENTROPY", "系统随机数不可用。"))?;
        let tmp = format!(".axxt-{}.key", random_id()?);
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let fd =
            openat(&dir, tmp.as_str(), flags, Mode::RUSR | Mode::WUSR).map_err(io::Error::from)?;
        let mut file = File::from(fd);
        let mut publish = || -> Result<()> {
            fchmod(&file, Mode::RUSR | Mode::WUSR).map_err(io::Error::from)?;
            file.write_all(&*bytes)?;
            file.sync_all()?;
            // Publish only a complete key. A concurrent creator always wins over replacement.
            renameat_with(&dir, tmp.as_str(), &dir, name, RenameFlags::NOREPLACE).map_err(|e| {
                if e == Errno::EXIST {
                    exists()
                } else {
                    io::Error::from(e).into()
                }
            })
        };
        if let Err(error) = publish() {
            let _ = unlinkat(&dir, tmp.as_str(), AtFlags::empty());
            return Err(error);
        }
        dir.sync_all().map_err(|_| {
            err(
                "KEY_DIRECTORY_SYNC_FAILED",
                "密钥已创建，但目录同步失败。请检查并妥善保留该文件。",
            )
        })?;
        Ok(json!({"created":true}))
    }
}

impl Core {
    /// Create one independent key without reading any existing account, registry or key.
    pub fn init_credential_key(output: &std::path::Path) -> Result {
        #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
        {
            init_key::create(output)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
        {
            let _ = output;
            Err(err(
                "CREDENTIAL_INIT_UNSUPPORTED",
                "此平台无法检查私有目录，请自行配置独立的 32 字节私有密钥文件。",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::Write,
        path::{Path, PathBuf},
    };

    const TEST_SESSION: &[u8] = br#"{
        "identity":{"uid":"104","fid":"107","name":"Synthetic Student","school":"Sample School"},
        "agent":"offline-agent","generation":"fixture-generation","saved":17,
        "cookies":[{"name":"example","value":"synthetic-cookie","domain":"chaoxing.com","path":"/"}],
        "unknown_legacy_field":true
    }"#;

    fn private_key(dir: &Path, bytes: &[u8]) -> PathBuf {
        let mut file = tempfile::NamedTempFile::new_in(dir).unwrap();
        file.write_all(bytes).unwrap();
        file.into_temp_path().keep().unwrap()
    }

    fn setup() -> (tempfile::TempDir, Core, Core) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join("data"), tmp.path().join("downloads")).unwrap();
        struct Offline;
        impl crate::net::Wire for Offline {
            fn exchange(&self, _: reqwest::blocking::Request) -> Result<crate::net::Stream> {
                panic!("a credential operation attempted a platform request")
            }
        }
        let plain = Core {
            paths,
            fixture: Some(std::sync::Arc::new(Offline)),
        };
        let mut encrypted = plain.clone();
        encrypted.paths.key_file = Some(private_key(tmp.path(), &[20; 32]));
        (tmp, plain, encrypted)
    }

    #[test]
    fn migration_is_explicit_reversible_and_bound_to_an_account_lock() {
        let (_tmp, plain, encrypted) = setup();
        let file = plain.paths.root.join(SESSION);
        plain.paths.write(SESSION, TEST_SESSION).unwrap();
        assert_eq!(plain.session().unwrap().identity.uid, "104");
        let err = encrypted.credential_command("status").unwrap_err();
        assert_eq!(err.code, "CREDENTIAL_MIGRATION_REQUIRED");
        assert_eq!(
            err.details,
            json!({"mode":ENCRYPTED,"session":PLAIN,"qr":"absent"})
        );
        assert!(encrypted.session().is_err());
        assert_eq!(fs::read(&file).unwrap(), TEST_SESSION);
        let held = plain.lock_account().unwrap();
        assert_eq!(
            encrypted.credential_command("encrypt").unwrap_err().code,
            "BUSY"
        );
        drop(held);
        assert_eq!(
            encrypted.credential_command("encrypt").unwrap()["changed"],
            true
        );
        let sealed = fs::read(&file).unwrap();
        let parsed: Envelope = serde_json::from_slice(&sealed).unwrap();
        assert!(!parsed.axxt_aes256gcm_v1.contains("synthetic-cookie"));
        assert_eq!(
            encrypted.credential_command("encrypt").unwrap()["changed"],
            false
        );
        assert_eq!(fs::read(&file).unwrap(), sealed);
        assert_eq!(encrypted.session().unwrap().agent, "offline-agent");
        assert_eq!(
            encrypted.credential_command("status").unwrap(),
            json!({
                "mode": ENCRYPTED, "session": ENCRYPTED, "qr":"absent"
            })
        );
        assert_eq!(
            encrypted.credential_command("decrypt").unwrap()["unset_key_file"],
            true
        );
        assert_eq!(fs::read(&file).unwrap(), TEST_SESSION);
        assert_eq!(
            plain.credential_command("status").unwrap()["session"],
            PLAIN
        );
        assert!(plain.session().is_ok());
        assert!(!crate::tools().iter().any(|t| t.name.contains("credential")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(fs::metadata(file).unwrap().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn no_downgrade_no_overwrite_no_secrets_in_errors() {
        let (tmp, plain, encrypted) = setup();
        let file = plain.paths.root.join(SESSION);
        let data: Session = serde_json::from_slice(TEST_SESSION).unwrap();
        encrypted.paths.put(SESSION, &data).unwrap();
        let first = fs::read(&file).unwrap();
        encrypted.paths.put(SESSION, &data).unwrap();
        let original = fs::read(&file).unwrap();
        assert_ne!(first, original);
        let mut wrong = plain.clone();
        wrong.paths.key_file = Some(private_key(tmp.path(), &[21; 32]));
        for (app, code) in [
            (&plain, "CREDENTIAL_KEY_REQUIRED"),
            (&wrong, "CREDENTIAL_UNLOCK_FAILED"),
        ] {
            for action in ["status", "encrypt", "decrypt"] {
                let error = app.credential_command(action).unwrap_err();
                assert_eq!(error.code, code);
                let text = error.response().to_string();
                for secret in [
                    "synthetic-cookie",
                    "Synthetic Student",
                    "Sample School",
                    "offline-agent",
                    "fixture-generation",
                    tmp.path().to_str().unwrap(),
                ] {
                    assert!(!text.contains(secret));
                }
            }
            assert_eq!(app.paths.put(SESSION, &data).unwrap_err().code, code);
            assert_eq!(app.call("logout", json!({}))["error"]["code"], code);
            assert_eq!(fs::read(&file).unwrap(), original);
        }
        let mut payload: Envelope = serde_json::from_slice(&original).unwrap();
        let mut bytes = STANDARD.decode(payload.axxt_aes256gcm_v1).unwrap();
        for offset in [0, NONCE_LEN, bytes.len() - 1] {
            bytes[offset] ^= 1;
            payload.axxt_aes256gcm_v1 = STANDARD.encode(&bytes);
            bytes[offset] ^= 1;
            let tampered = serde_json::to_vec(&payload).unwrap();
            encrypted.paths.write(SESSION, &tampered).unwrap();
            assert_eq!(
                encrypted.credential_command("decrypt").unwrap_err().code,
                "CREDENTIAL_UNLOCK_FAILED"
            );
            assert_eq!(fs::read(&file).unwrap(), tampered);
        }
        for malformed in [
            b"{}".as_slice(),
            br#"{"axxt_aes256gcm_v1":"AQ=="}"#,
            br#"{"axxt_aes256gcm_v1":"oops!"}"#,
        ] {
            encrypted.paths.write(SESSION, malformed).unwrap();
            assert_eq!(
                encrypted.credential_command("encrypt").unwrap_err().code,
                "CREDENTIAL_UNLOCK_FAILED"
            );
            assert_eq!(fs::read(&file).unwrap(), malformed);
        }
        encrypted.paths.write(SESSION, TEST_SESSION).unwrap();
        assert_eq!(
            encrypted.call("status", json!({}))["error"]["code"],
            "CREDENTIAL_MIGRATION_REQUIRED"
        );
    }

    #[test]
    fn profile_and_record_type_are_authenticated() {
        let (_tmp, _plain, host) = setup();
        let created = host.call(
            "account_create",
            json!({"name":"Temporary slot","activate":true}),
        );
        let id = created["data"]["id"].as_str().unwrap();
        let second = host.account_core(id).unwrap();
        let primary = host.account_core("primary").unwrap();
        let data: Session = serde_json::from_slice(TEST_SESSION).unwrap();
        primary.paths.put(SESSION, &data).unwrap();
        assert!(host.paths.get::<Session>(SESSION).unwrap().is_some());
        let sealed = fs::read(primary.paths.root.join(SESSION)).unwrap();
        second.paths.write(SESSION, &sealed).unwrap();
        assert_eq!(
            host.credential_command("status").unwrap_err().code,
            "CREDENTIAL_UNLOCK_FAILED"
        );
        assert_eq!(
            second.credential_command("decrypt").unwrap_err().code,
            "CREDENTIAL_UNLOCK_FAILED"
        );
        second.paths.remove(SESSION).unwrap();
        second.paths.put(SESSION, &data).unwrap();
        assert_eq!(
            second.credential_command("status").unwrap()["session"],
            ENCRYPTED
        );
        primary.paths.write(QR, &sealed).unwrap();
        assert_eq!(
            primary.credential_command("status").unwrap_err().code,
            "CREDENTIAL_UNLOCK_FAILED"
        );
        assert_eq!(
            primary.credential_command("decrypt").unwrap_err().code,
            "CREDENTIAL_QR_PENDING"
        );
        assert_eq!(fs::read(primary.paths.root.join(SESSION)).unwrap(), sealed);
        assert!(second.session().is_ok());
        assert_eq!(host.credential_command("decrypt").unwrap()["changed"], true);
        assert_eq!(fs::read(primary.paths.root.join(SESSION)).unwrap(), sealed);
    }

    #[test]
    fn maximum_legacy_size_round_trips_without_raising_the_plaintext_limit() {
        let (_tmp, plain, encrypted) = setup();
        let file = plain.paths.root.join(SESSION);
        let mut source = TEST_SESSION.to_vec();
        source.resize(MAX_PLAIN as usize, b' ');
        plain.paths.write(SESSION, &source).unwrap();
        encrypted.credential_command("encrypt").unwrap();
        assert!(fs::metadata(&file).unwrap().len() > MAX_PLAIN);
        assert_eq!(encrypted.session().unwrap().identity.uid, "104");
        encrypted.credential_command("decrypt").unwrap();
        assert_eq!(fs::read(&file).unwrap(), source);
        source.push(b' ');
        plain.paths.write(SESSION, &source).unwrap();
        assert_eq!(
            encrypted.credential_command("encrypt").unwrap_err().code,
            "TOO_LARGE"
        );
        assert_eq!(fs::read(file).unwrap(), source);
    }

    #[test]
    fn expired_encrypted_qr_is_removed_only_after_successful_authentication() {
        let (_tmp, plain, encrypted) = setup();
        let qr = json!({"at":now()-300, "uuid":"expired", "enc":"unused", "cookies":[], "approved":false, "ext":"png"});
        encrypted.paths.put(QR, &qr).unwrap();
        encrypted.paths.write("login-qr.png", b"dummy").unwrap();
        assert_eq!(
            plain.call("status", json!({}))["error"]["code"],
            "CREDENTIAL_KEY_REQUIRED"
        );
        assert!(plain.paths.root.join(QR).exists());
        let result = encrypted.call("status", json!({}));
        assert_eq!(result["data"]["credentials"]["qr"], "absent");
        assert_eq!(result["data"]["qr_pending"], false);
        assert!(!plain.paths.root.join(QR).exists());
        assert!(!plain.paths.root.join("login-qr.png").exists());
    }

    #[test]
    fn only_a_separate_private_32_byte_key_is_accepted() {
        let (tmp, _plain, mut app) = setup();
        let inside = private_key(app.paths.root(), &[25; 32]);
        fs::create_dir(&app.paths.downloads).unwrap();
        let download = private_key(&app.paths.downloads, &[25; 32]);
        let bad = vec![
            PathBuf::from("relative.key"),
            tmp.path().join("not-a-key"),
            private_key(tmp.path(), &[25; 31]),
            private_key(tmp.path(), &[25; 33]),
            inside,
            download,
        ];
        #[cfg(unix)]
        let bad = {
            use std::os::unix::fs::{PermissionsExt, symlink};
            let mut bad = bad;
            let key = app.paths.key_file.clone().unwrap();
            let link = tmp.path().join("link");
            symlink(&key, &link).unwrap();
            bad.push(link);
            let alias = private_key(tmp.path(), &[26; 32]);
            fs::hard_link(&alias, tmp.path().join("more-than-one")).unwrap();
            bad.push(alias);
            let public = private_key(tmp.path(), &[27; 32]);
            fs::set_permissions(&public, fs::Permissions::from_mode(0o644)).unwrap();
            bad.push(public);
            fs::set_permissions(&key, fs::Permissions::from_mode(0o400)).unwrap();
            bad
        };
        assert_eq!(app.credential_command("status").unwrap()["mode"], ENCRYPTED);
        for file in bad {
            app.paths.key_file = Some(file);
            assert_eq!(
                app.credential_command("status").unwrap_err().code,
                "INVALID_CREDENTIAL_KEY"
            );
            assert_eq!(
                app.call("login_qr", json!({}))["error"]["code"],
                "INVALID_CREDENTIAL_KEY"
            );
            assert!(!app.paths.root.join(QR).exists());
            assert!(!app.paths.root.join(SESSION).exists());
        }
    }
}
