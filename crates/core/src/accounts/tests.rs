use super::*;
use std::sync::{Arc, Barrier};

fn good(app: &Core, name: &str, args: Value) -> Value {
    let v = app.call(name, args);
    assert_eq!(v["ok"], true, "{name} {v}");
    v["data"].clone()
}

fn code(app: &Core, name: &str, args: Value) -> String {
    let v = app.call(name, args);
    assert_eq!(v["ok"], false, "{name} {v}");
    string(&v["error"]["code"])
}

fn create(app: &Core, name: &str) -> String {
    string(&good(app, "account_create", json!({"name":name}))["id"])
}

fn switch(app: &Core, id: &str) {
    assert_eq!(
        good(app, "account_switch", json!({"account_id":id}))["active_id"],
        id
    );
}

fn save_args() -> Value {
    json!({"name":"大学城","point":{"system":"gcj02","longitude":116.4,"latitude":39.9}})
}

#[test]
fn legacy_primary_stays_in_place_and_switching_never_copies_credentials() {
    let root = Core::demo().unwrap();
    // Emulate an existing installation with a session but no account registry.
    root.paths.remove(REGISTRY).unwrap();
    let original = fs::read(root.paths.root.join(SESSION)).unwrap();
    let first = good(&root, "accounts", json!({}));
    assert_eq!(first["active_id"], PRIMARY);
    assert_eq!(first["items"].as_array().unwrap().len(), 1);
    assert_eq!(first["items"][0]["account"]["name"], "林澈");
    let peer = Core {
        paths: root.paths.clone(),
        fixture: root.fixture.clone(),
    };
    let pinned = peer.account_core("").unwrap();
    let id = create(&root, "新账号");
    assert!(valid_account_id(&id));
    assert_eq!(peer.account_core("").unwrap().account_id(), PRIMARY);
    switch(&root, &id);
    assert_eq!(good(&peer, "status", json!({}))["stored_session"], false);
    assert_eq!(peer.account_core("").unwrap().account_id(), id);
    assert_eq!(good(&pinned, "status", json!({}))["account_id"], PRIMARY);
    assert_eq!(
        good(&peer, "status", json!({"account_id":PRIMARY}))["stored_session"],
        true
    );
    assert_eq!(good(&peer, "accounts", json!({}))["active_id"], id);
    let selected = peer.account_core("").unwrap();
    assert!(!selected.paths.root.join(SESSION).exists());
    assert_eq!(pinned.paths.root, root.paths.root);
    assert_eq!(pinned.paths.downloads, root.paths.downloads);
    assert_eq!(selected.host_paths().root, root.paths.root);
    assert_eq!(
        selected.paths.root,
        root.paths.root.join("profiles").join(&id)
    );
    assert_eq!(fs::read(root.paths.root.join(SESSION)).unwrap(), original);
    assert!(!root.paths.root.join("profiles/primary").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [
            &selected.paths.root,
            &selected.paths.downloads,
            &selected.paths.inbox().unwrap(),
        ] {
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        }
        assert_eq!(
            root.paths
                .root
                .join(REGISTRY)
                .metadata()
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[test]
fn two_students_can_prepare_and_finish_the_same_activity_without_reusing_tickets() {
    let app = Core::demo().unwrap();
    let one = app.account_core(PRIMARY).unwrap();
    let two = app.account_core("demo2").unwrap();
    assert_ne!(
        one.session().unwrap().identity.uid,
        two.session().unwrap().identity.uid
    );
    let args = json!({"course":"11:21","activity_id":"50"});
    let barrier = Arc::new(Barrier::new(2));
    let prepare = |profile: Core| {
        let start = barrier.clone();
        let input = args.clone();
        std::thread::spawn(move || {
            start.wait();
            let plan = good(&profile, "prepare_checkin", input);
            json!({"ticket":plan["ticket"],"target":plan["target"]})
        })
    };
    let a = prepare(one.clone());
    let b = prepare(two.clone());
    let (a, b) = (a.join().unwrap(), b.join().unwrap());
    assert_ne!(a["ticket"], b["ticket"]);
    switch(&app, "demo2");
    assert_eq!(code(&app, "confirm", a.clone()), "UNKNOWN_TICKET");
    assert_eq!(code(&one, "confirm", b.clone()), "UNKNOWN_TICKET");
    assert_eq!(good(&one, "confirm", a)["state"], "verified");
    assert_eq!(good(&two, "actions", json!({}))[0]["state"], "pending");
    assert_eq!(good(&two, "confirm", b)["state"], "verified");
    for profile in [&one, &two] {
        let rows = good(profile, "actions", json!({}));
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert_eq!(rows[0]["state"], "verified");
        assert!(!code(profile, "prepare_checkin", args.clone()).is_empty());
    }
}

#[test]
fn account_removal_requires_a_confirmed_empty_inactive_logged_out_profile() {
    let app = Core::demo().unwrap();
    let created = good(&app, "account_create", json!({"name":"甲","activate":true}));
    let id = string(&created["id"]);
    let profile = app.account_core("").unwrap();
    assert_eq!(profile.account_id(), id);
    let args = json!({"account_id":id,"name":"甲"});
    assert_eq!(
        code(&app, "account_remove", args.clone()),
        "ACCOUNT_PROTECTED"
    );
    assert_eq!(
        code(
            &app,
            "account_remove",
            json!({"account_id":PRIMARY,"name":"林澈"})
        ),
        "ACCOUNT_PROTECTED"
    );
    assert_eq!(good(&profile, "login_qr", json!({}))["demo"], true);
    switch(&app, PRIMARY);
    assert_eq!(code(&app, "account_remove", args.clone()), "ACCOUNT_IN_USE");
    good(
        &profile,
        "prepare_checkin",
        json!({"course":"11:21","activity_id":"50"}),
    );
    good(&profile, "logout", json!({}));
    good(&app, "account_rename", json!({"account_id":id,"name":"乙"}));
    assert_eq!(code(&app, "account_remove", args), "NAME_MISMATCH");
    let ready = json!({"account_id":id,"name":"乙"});
    let guard = profile.lock_account().unwrap();
    assert_eq!(code(&app, "account_remove", ready.clone()), "BUSY");
    drop(guard);
    assert_eq!(good(&app, "account_remove", ready)["removed"], true);
    assert!(!profile.paths.root.exists());
    assert_eq!(code(&profile, "login_qr", json!({})), "ACCOUNT_NOT_FOUND");
    assert!(profile.lock_account().is_err());
    assert!(!profile.paths.root.exists());
    assert!(app.account_core(&id).is_err());
}

#[test]
fn retained_files_places_and_preferences_stay_private() {
    let app = Core::demo().unwrap();
    let one = app.account_core(PRIMARY).unwrap();
    let two = app.account_core("demo2").unwrap();
    good(&two, "save_place", save_args());
    assert_eq!(good(&one, "places", json!({}))["items"], json!([]));
    good(&one, "save_place", save_args());
    good(&two, "set_term", json!({"keys":["12:22"]}));
    assert_ne!(good(&two, "term", json!({})), good(&one, "term", json!({})));
    let input = two.stage_bytes("report.txt", b"for student two").unwrap();
    let downloaded = good(&two, "download", json!({"course":"11:21","file_id":"87"}));
    assert!(Path::new(downloaded["path"].as_str().unwrap()).starts_with(&two.paths.downloads));
    assert_eq!(good(&one, "inbox", json!({}))["files"], json!([]));
    good(&two, "logout", json!({}));
    assert_eq!(
        good(&one, "places", json!({}))["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(!two.paths.root.join("places.json").exists());
    assert_eq!(
        code(
            &app,
            "account_remove",
            json!({"account_id":"demo2","name":"沈遥"})
        ),
        "ACCOUNT_NOT_EMPTY"
    );
    assert_eq!(
        fs::read(input["path"].as_str().unwrap()).unwrap(),
        b"for student two"
    );
    assert_eq!(
        fs::read(downloaded["path"].as_str().unwrap()).unwrap(),
        b"hello"
    );
    assert_eq!(good(&two, "login_qr", json!({}))["status"], "verified");
    assert_eq!(good(&two, "places", json!({}))["items"], json!([]));
}

#[test]
fn account_binding_prevents_overwrite_and_cross_profile_replacement() {
    let app = Core::demo().unwrap();
    let one = app.account_core(PRIMARY).unwrap();
    let two = app.account_core("demo2").unwrap();
    let original = one.session().unwrap();
    for tool in ["login_qr", "login_poll"] {
        assert_eq!(code(&one, tool, json!({})), "ALREADY_LOGGED_IN");
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    assert_eq!(one.browser_login().unwrap_err().code, "ALREADY_LOGGED_IN");
    assert_eq!(
        one.import_session(Path::new("/unused")).unwrap_err().code,
        "ALREADY_LOGGED_IN"
    );
    assert_eq!(one.session().unwrap().generation, original.generation);
    let new = app.account_core(&create(&app, "未登录")).unwrap();
    assert_eq!(
        new.bind_account(&original.identity).unwrap_err().code,
        "ACCOUNT_EXISTS"
    );
    good(&two, "logout", json!({}));
    assert_eq!(
        two.bind_account(&original.identity).unwrap_err().code,
        "ACCOUNT_CHANGED"
    );
    two.paths.put(SESSION, &original).unwrap();
    assert_eq!(code(&two, "profile", json!({})), "ACCOUNT_CHANGED");
    assert_eq!(code(&two, "status", json!({})), "ACCOUNT_CHANGED");
    let accounts = good(&app, "accounts", json!({}));
    assert!(accounts["items"][1]["account"].is_null());
    assert_eq!(accounts["items"][1]["error"]["code"], "ACCOUNT_CHANGED");
    let summary = accounts.to_string();
    for secret in [
        "uid",
        "cookies",
        "generation",
        "agent",
        "fid",
        "owner",
        &original.generation,
    ] {
        assert!(!summary.contains(secret), "{secret}");
    }
}

#[test]
fn independent_locks_and_concurrent_switches_never_change_pinned_requests() {
    let app = Core::demo().unwrap();
    let one = app.account_core(PRIMARY).unwrap();
    let two = app.account_core("demo2").unwrap();
    let guard = one.lock_account().unwrap();
    assert_eq!(code(&one, "save_place", save_args()), "BUSY");
    good(&two, "save_place", save_args());
    switch(&app, "demo2");
    drop(guard);
    let peer = app.clone();
    let barrier = Arc::new(Barrier::new(2));
    let b = barrier.clone();
    let writer = std::thread::spawn(move || {
        b.wait();
        for i in 0..24 {
            switch(&peer, if i % 2 == 0 { PRIMARY } else { "demo2" });
        }
    });
    barrier.wait();
    for _ in 0..48 {
        let active = good(&app, "status", json!({}));
        assert!(matches!(
            (
                active["account_id"].as_str(),
                active["account"]["name"].as_str()
            ),
            (Some(PRIMARY), Some("林澈")) | (Some("demo2"), Some("沈遥"))
        ));
        assert_eq!(good(&one, "status", json!({}))["account"]["name"], "林澈");
    }
    writer.join().unwrap();
    assert_eq!(good(&app, "status", json!({}))["account_id"], "demo2");
}

#[test]
fn invalid_registry_names_selectors_and_scoped_injection_fail_closed() {
    let app = Core::demo().unwrap();
    for name in [
        "",
        " ",
        "a\nb",
        "密码 password=123",
        "a\u{202e}b",
        &"中".repeat(41),
    ] {
        assert_eq!(
            code(&app, "account_create", json!({"name":name})),
            "INVALID_INPUT"
        );
    }
    assert_eq!(
        code(&app, "account_create", json!({"name":"林澈"})),
        "DUPLICATE_NAME"
    );
    let one = app.account_core(PRIMARY).unwrap();
    for bad in [json!(null), json!(false), json!(1), json!("")] {
        assert_eq!(
            code(&one, "logout", json!({"account_id":bad})),
            "INVALID_INPUT"
        );
    }
    assert!(one.session().is_ok());
    assert_eq!(
        one.call_scoped("status", json!({"account_id":"demo2"}))["ok"],
        false
    );
    assert_eq!(
        one.call_scoped("account_switch", json!({"account_id":"demo2"}))["ok"],
        false
    );
    assert!(app.account_core("../primary").is_err());
    assert_eq!(
        code(&app, "accounts", json!({"account_id":"demo2"})),
        "INVALID_INPUT"
    );
    for tool in crate::tools() {
        let prop = &tool.schema["properties"]["account_id"];
        if account_scoped(tool.name) {
            assert_eq!(prop["type"], "string", "{}", tool.name);
        } else if !matches!(
            tool.name,
            "account_switch" | "account_rename" | "account_remove"
        ) {
            assert!(prop.is_null(), "{}", tool.name);
        }
    }
    let mut reg = Registry::load(&app.paths).unwrap();
    reg.items[1].id = "../primary".into();
    app.paths.put(REGISTRY, &reg).unwrap();
    assert_eq!(code(&app, "status", json!({})), "BAD_STATE");
    assert_eq!(code(&one, "logout", json!({})), "BAD_STATE");
    assert!(app.paths.root.join(SESSION).exists());
}

#[cfg(unix)]
#[test]
fn profile_symlinks_and_loose_permissions_are_rejected() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let app = Core::demo().unwrap();
    let child = app.account_core("demo2").unwrap();
    let private = child.paths.root.clone();
    fs::set_permissions(&private, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        code(&app, "status", json!({"account_id":"demo2"})),
        "UNSAFE_DIR"
    );
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
    fs::rename(&private, private.with_extension("offline")).unwrap();
    symlink(&app.paths.root, &private).unwrap();
    assert_eq!(
        code(&app, "logout", json!({"account_id":"demo2"})),
        "UNSAFE_DIR"
    );
    assert!(app.paths.root.join(SESSION).exists());
    assert!(child.lock_account().is_err());
}

#[test]
fn unregistered_legacy_identity_cannot_be_duplicated_before_or_after_logout() {
    let host = Core::demo().unwrap();
    host.paths.remove(REGISTRY).unwrap();
    let legacy = host.account_core(PRIMARY).unwrap();
    let original = fs::read(legacy.paths.root.join(SESSION)).unwrap();
    let who = legacy.session().unwrap().identity;
    let other = host.account_core(&create(&host, "备用")).unwrap();
    assert_eq!(other.bind_account(&who).unwrap_err().code, "ACCOUNT_EXISTS");
    assert_eq!(fs::read(legacy.paths.root.join(SESSION)).unwrap(), original);
    assert!(
        Registry::load(&host.paths)
            .unwrap()
            .get(PRIMARY)
            .unwrap()
            .owner
            .is_none()
    );
    assert!(!other.paths.root.join(SESSION).exists());
    assert_eq!(good(&other, "login_qr", json!({}))["status"], "verified");
    assert_eq!(fs::read(legacy.paths.root.join(SESSION)).unwrap(), original);
    let third = host.account_core(&create(&host, "第三个")).unwrap();
    good(&legacy, "logout", json!({}));
    assert_eq!(third.bind_account(&who).unwrap_err().code, "ACCOUNT_EXISTS");
    assert_eq!(
        legacy
            .bind_account(&other.session().unwrap().identity)
            .unwrap_err()
            .code,
        "ACCOUNT_CHANGED"
    );
    assert_eq!(good(&legacy, "login_qr", json!({}))["status"], "verified");
    assert_eq!(legacy.session().unwrap().identity.uid, who.uid);
}

#[test]
fn removal_waits_for_readers_and_rejects_unknown_user_data() {
    let host = Core::demo().unwrap();
    let id = create(&host, "资料");
    let child = host.account_core(&id).unwrap();
    let args = json!({"account_id":id,"name":"资料"});
    let readers = child.hold_reader().unwrap();
    assert_eq!(code(&host, "account_remove", args.clone()), "BUSY");
    drop(readers);
    let database = child.paths.root.join("rust-actions.sqlite3");
    let _private = crate::storage::private_rw(&database).unwrap();
    let db = rusqlite::Connection::open(&database).unwrap();
    db.execute_batch(
        "CREATE TABLE actions(ticket TEXT); CREATE TABLE notes(body TEXT);
        INSERT INTO notes VALUES('keep');",
    )
    .unwrap();
    assert_eq!(code(&host, "account_remove", args), "ACCOUNT_NOT_EMPTY");
    assert_eq!(
        db.query_row("SELECT body FROM notes", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "keep"
    );
    assert!(database.is_file());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn a_live_desktop_window_stays_with_its_original_profile() {
    let host = Core::demo().unwrap();
    let profile = host.account_core("demo2").unwrap();
    let login = profile.session().unwrap();
    let owner = login.identity.owner().unwrap();
    let scope = fingerprint(&[&owner, &login.generation]).unwrap();
    let id = random_id().unwrap();
    let file = crate::windows::name(&id).unwrap();
    profile.paths.put(&file,&json!({
        "scope":scope,"status":"waiting_user","mode":"study","demo":false,"updated":now(),"body":{"private":true}
    })).unwrap();
    switch(&host, "demo2");
    let args = json!({"window_id":id});
    let visible = good(&host, "window_status", args.clone());
    assert_eq!(visible["status"], "waiting_user");
    assert!(visible.get("scope").is_none() && visible.get("body").is_none());
    switch(&host, PRIMARY);
    assert_eq!(code(&host, "window_status", args.clone()), "NO_WINDOW");
    assert_eq!(code(&host, "stop_window", args.clone()), "NO_WINDOW");
    assert_eq!(code(&profile, "logout", json!({})), "BUSY");
    assert_eq!(profile.session().unwrap().generation, login.generation);
    assert_eq!(
        good(&profile, "stop_window", args)["status"],
        "stop_requested"
    );
    assert!(profile.paths.root.join(format!("{file}.stop")).exists());
    assert!(!host.paths.root.join(format!("{file}.stop")).exists());
}
