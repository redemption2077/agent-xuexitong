//! Exercise the local CLI across real process restarts, using only isolated, synthetic files.
use serde_json::{Value, json};
use std::{fs, io::Write, process::Command};

#[test]
fn credential_cli_resolves_one_account_and_never_prints_its_contents() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("account");
    let key = tmp
        .path()
        .canonicalize()
        .unwrap()
        .join("secrets/session.key");
    #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
    {
        fs::create_dir(key.parent().unwrap()).unwrap();
        let mut fixture = tempfile::NamedTempFile::new_in(key.parent().unwrap()).unwrap();
        fixture.write_all(&[33; 32]).unwrap();
        fixture.persist(&key).unwrap();
    }
    let run = |enabled: bool, args: &[&str]| -> Value {
        let mut command = Command::new(env!("CARGO_BIN_EXE_axxt"));
        command
            .env_clear()
            .env("HOME", tmp.path())
            .env("USERPROFILE", tmp.path())
            .env("AXXT_HOME", &root)
            .env("AXXT_DOWNLOADS", tmp.path().join("downloads"))
            .current_dir(tmp.path());
        if enabled {
            command.env("AXXT_KEY_FILE", &key);
        }
        let output = command.args(args).arg("--json").output().unwrap();
        assert!(output.stderr.is_empty());
        let text = std::str::from_utf8(&output.stdout).unwrap();
        let result: Value = serde_json::from_str(text).unwrap();
        assert_eq!(result["ok"], output.status.success());
        for secret in [
            "unpublished-label",
            "local-test-name",
            "test-agent",
            "not-an-option",
            "isolated-session",
            tmp.path().to_str().unwrap(),
        ] {
            assert!(!text.contains(secret));
        }
        result
    };

    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
    assert_eq!(
        run(
            false,
            &["credentials", "init-key", "--output", key.to_str().unwrap()]
        )["data"],
        json!({"created":true})
    );
    assert_eq!(
        run(false, &["credentials", "status"])["data"],
        json!({"mode":"private_file","session":"absent","qr":"absent"})
    );
    let created = run(
        false,
        &["account-create", "--activate", "--name", "Temporary"],
    );
    let id = created["data"]["id"].as_str().unwrap();
    let file = root.join("profiles").join(id).join("rust-session.json");
    let mut fixture = tempfile::NamedTempFile::new_in(file.parent().unwrap()).unwrap();
    let original = br#"{"identity":{"uid":"123","fid":"321","name":"local-test-name","school":"unpublished-label"},"cookies":[],"agent":"test-agent","generation":"isolated-session","saved":17}"#;
    fixture.write_all(original).unwrap();
    fixture.persist(&file).unwrap();

    let required = run(true, &["credentials", "status"]);
    assert_eq!(required["error"]["code"], "CREDENTIAL_MIGRATION_REQUIRED");
    assert_eq!(fs::read(&file).unwrap(), original);
    assert_eq!(
        run(true, &["credentials", "encrypt", "--account-id", id])["data"]["changed"],
        true
    );
    assert_eq!(
        run(true, &["credentials", "status", "--account-id", "primary"])["data"]["session"],
        "absent"
    );
    assert_eq!(
        run(true, &["credentials", "status"])["data"]["session"],
        "aes_256_gcm"
    );
    assert_eq!(
        run(false, &["credentials", "status"])["error"]["code"],
        "CREDENTIAL_KEY_REQUIRED"
    );
    assert_eq!(
        run(true, &["credentials", "encrypt", "--key", "not-an-option"])["error"]["code"],
        "INVALID_INPUT"
    );
    assert!(!String::from_utf8_lossy(&fs::read(&file).unwrap()).contains("local-test-name"));
    assert_eq!(
        run(true, &["credentials", "decrypt"])["data"]["changed"],
        true
    );
    assert_eq!(
        run(false, &["credentials", "status"])["data"]["session"],
        "private_file"
    );
    assert_eq!(fs::read(&file).unwrap(), original);
}

#[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
mod init_key {
    use super::*;
    use std::{
        os::unix::fs::{MetadataExt, PermissionsExt, symlink},
        path::Path,
        process::{Output, Stdio},
    };

    fn command(home: &Path, output: &Path) -> Command {
        let mut cli = Command::new(env!("CARGO_BIN_EXE_axxt"));
        cli.env_clear()
            .env("HOME", home)
            .env("AXXT_HOME", home.join("data"))
            .env("AXXT_DOWNLOADS", home.join("received"))
            // Even an invalid configured key must not be read by the generator.
            .env("AXXT_KEY_FILE", home.join("missing.key"))
            .current_dir(home)
            .args(["credentials", "init-key", "--output"])
            .arg(output)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cli
    }

    fn result(home: &Path, output: Output) -> Value {
        assert!(output.stderr.is_empty());
        let text = std::str::from_utf8(&output.stdout).unwrap();
        assert!(!text.contains(home.to_str().unwrap()));
        let data: Value = serde_json::from_str(text).unwrap();
        assert_eq!(data["ok"], output.status.success());
        if output.status.success() {
            assert!(data == json!({"ok":true,"data":{"created":true}}));
        }
        data
    }

    #[test]
    fn concurrent_init_has_one_winner_and_does_not_touch_any_session() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let folder = home.join(".config/axxt-secrets");
        let file = folder.join("session.key");
        let children: Vec<_> = (0..6)
            .map(|_| command(&home, &file).arg("--json").spawn().unwrap())
            .collect();
        let mut created = 0;
        for process in children {
            let data = result(&home, process.wait_with_output().unwrap());
            if data["ok"] == true {
                created += 1;
            } else {
                assert_eq!(data["error"]["code"], "CREDENTIAL_KEY_EXISTS");
            }
        }
        assert_eq!(created, 1);
        assert_eq!(fs::metadata(&folder).unwrap().mode() & 0o777, 0o700);
        let meta = fs::metadata(&file).unwrap();
        assert_eq!(meta.mode() & 0o777, 0o600);
        assert_eq!(meta.len(), 32);
        assert_eq!(meta.nlink(), 1);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        let first = fs::read(&file).unwrap();
        let existing = result(&home, command(&home, &file).output().unwrap());
        assert_eq!(existing["error"]["code"], "CREDENTIAL_KEY_EXISTS");
        assert!(fs::read(&file).unwrap() == first);
        assert_eq!(meta.ino(), fs::metadata(&file).unwrap().ino());
        let second = folder.join("second.key");
        result(&home, command(&home, &second).output().unwrap());
        assert!(fs::read(second).unwrap() != first);
        assert!(!home.join("data").exists());
        assert!(!home.join("received").exists());
    }

    #[test]
    fn init_rejects_links_public_directories_repositories_and_account_locations() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let secret = home.join("private");
        fs::create_dir(&secret).unwrap();
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o700)).unwrap();
        let loose = home.join("public");
        fs::create_dir(&loose).unwrap();
        fs::set_permissions(&loose, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&secret, home.join("aliased")).unwrap();
        symlink(home.join("absent"), secret.join("dangling.key")).unwrap();
        fs::write(secret.join("existing.key"), b"unchanged").unwrap();
        symlink(secret.join("existing.key"), secret.join("alias.key")).unwrap();
        let repository = home.join("worktree");
        fs::create_dir(&repository).unwrap();
        fs::write(repository.join(".git"), b"marker").unwrap();
        for name in [
            "data/hidden.key",
            "received/new/hidden.key",
            "Downloads/hidden.key",
            "public/hidden.key",
            "aliased/new/hidden.key",
            "private/../private/hidden.key",
            "worktree/keys/hidden.key",
        ] {
            let file = home.join(name);
            let data = result(&home, command(&home, &file).output().unwrap());
            assert_eq!(data["error"]["code"], "UNSAFE_KEY_PATH");
            assert!(!file.exists());
        }
        for name in ["alias.key", "dangling.key"] {
            let link = secret.join(name);
            let data = result(&home, command(&home, &link).output().unwrap());
            assert_eq!(data["error"]["code"], "CREDENTIAL_KEY_EXISTS");
            assert!(link.is_symlink());
        }
        let relative = result(
            &home,
            command(&home, Path::new("relative.key")).output().unwrap(),
        );
        assert_eq!(relative["error"]["code"], "UNSAFE_KEY_PATH");
        let typed = secret.join("rejected.key");
        for extra in [
            ["--account-id", "primary"],
            ["--key", "not-an-option"],
            ["--output", "other"],
        ] {
            let r = result(&home, command(&home, &typed).args(extra).output().unwrap());
            assert_eq!(r["error"]["code"], "INVALID_INPUT");
        }
        assert!(!typed.exists());
        assert!(!home.join("absent").exists());
        assert!(!secret.join("new").exists());
        assert!(!home.join("data").exists());
        assert!(!home.join("received").exists());
        assert!(!home.join("Downloads").exists());
        assert!(!repository.join("keys").exists());
        assert_eq!(fs::read(secret.join("existing.key")).unwrap(), b"unchanged");
    }
}
