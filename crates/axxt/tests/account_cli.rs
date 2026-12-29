//! Local process isolation. No login, network, real user directory or environment is used.
use axxt_core::{Core, Paths};
use serde_json::{Value, json};
use std::{fs, process::Command};

#[test]
fn independent_cli_processes_share_only_selection_and_never_the_inbox() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("home");
    let files = tmp.path().join("downloads");
    let live = Core::new(Paths::new(root.clone(), files.clone()).unwrap());
    let run = |args: &[&str]| -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_axxt"))
            .env_clear()
            .env("HOME", tmp.path())
            .env("USERPROFILE", tmp.path())
            .env("AXXT_HOME", &root)
            .env("AXXT_DOWNLOADS", &files)
            .current_dir(tmp.path())
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        assert!(output.stderr.is_empty());
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["ok"], output.status.success(), "{result}");
        result
    };
    let pinned = live.account_core("").unwrap();
    let created = run(&["account-create", "--name", "第二账号", "--activate"]);
    let id = created["data"]["id"].as_str().unwrap();
    assert_eq!(live.call("status", json!({}))["data"]["account_id"], id);
    assert_eq!(
        pinned.call("status", json!({}))["data"]["account_id"],
        "primary"
    );
    assert_eq!(
        run(&["status", "--account-id", "primary"])["data"]["account_name"],
        "主账号"
    );
    assert_eq!(run(&["accounts"])["data"]["active_id"], id);
    fs::write(tmp.path().join("work.txt"), b"temporary assignment").unwrap();
    let staged = run(&["stage", "work.txt"]);
    assert_eq!(staged["data"]["uploaded"], false);
    assert_eq!(
        run(&["inbox", "--account-id", "primary"])["data"]["files"],
        json!([])
    );
    assert_eq!(run(&["inbox"])["data"]["files"][0]["name"], "work.txt");
    let holder = live.account_core(id).unwrap();
    let guard = holder.lock_account().unwrap();
    // Switching does not wait for, steal or invalidate an in-progress operation.
    assert_eq!(
        run(&["account-switch", "--account-id", "primary"])["data"]["active_id"],
        "primary"
    );
    assert_eq!(
        run(&["stage", "work.txt", "--account-id", id])["error"]["code"],
        "BUSY"
    );
    assert_eq!(run(&["stage", "work.txt"])["ok"], true);
    drop(guard);
    assert_eq!(
        run(&["account-rename", "--account-id", id, "--name", "改名"])["data"]["name"],
        "改名"
    );
    assert_eq!(
        holder.call("status", json!({}))["data"]["account_name"],
        "改名"
    );
    assert_eq!(
        run(&["account-remove", "--account-id", id, "--name", "改名"])["error"]["code"],
        "ACCOUNT_NOT_EMPTY"
    );
    assert_eq!(
        fs::read(staged["data"]["path"].as_str().unwrap()).unwrap(),
        b"temporary assignment"
    );
    assert_eq!(
        run(&["stage", "work.txt", "--account-id", "../primary"])["error"]["code"],
        "INVALID_INPUT"
    );
}
