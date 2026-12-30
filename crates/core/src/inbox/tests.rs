use super::*;
fn call(c: &Core, name: &str, args: Value) -> Value {
    let reply = c.call(name, args);
    assert_eq!(reply["ok"], true, "{name} {reply}");
    reply["data"].clone()
}
#[test]
fn direct_text_stays_local_and_can_be_copied_as_offline_material() {
    let c = Core::demo().unwrap();
    let text = "第一行\r\n第二行\n";
    let file = call(
        &c,
        "inbox_create_text",
        json!({"name":"备忘.md","text":text}),
    );
    assert_eq!(file["uploaded"], false);
    assert_eq!(file["sha256"], digest(text));
    let query = json!({"name":"备忘.md","revision":file["revision"]});
    let summary = call(&c, "inbox_file", query.clone());
    assert_eq!(summary["kind"], "text");
    assert!(summary["text"].is_null());
    let preview = call(&c, "inbox_file", json!({"name":"备忘.md","preview":true}));
    assert_eq!(preview["text"], text.replace("\r\n", "\n"));
    assert_eq!(preview["normalized_line_endings"], true);
    assert_eq!(preview["redacted"], false);
    assert_eq!(
        fs::read(c.paths.inbox().unwrap().join("备忘.md")).unwrap(),
        text.as_bytes()
    );
    let offline = call(&c, "inbox_to_offline", query);
    assert!(offline["offline_id"].is_string());
    assert_eq!(offline["source_kept"], true);
    assert_eq!(offline["sha256"], file["sha256"]);
    assert_eq!(
        call(&c, "inbox", json!({}))["files"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

fn error(c: &Core, name: &str, args: Value) -> String {
    let out = c.call(name, args);
    assert_eq!(out["ok"], false, "expected {name} error");
    string(&out["error"]["code"])
}
fn create(c: &Core, name: &str, text: &str) -> Value {
    call(c, "inbox_create_text", json!({"name":name,"text":text}))
}
fn select(file: &Value) -> Value {
    json!({"name":file["name"],"revision":file["revision"]})
}
fn remove(c: &Core, entry: &Value) -> Value {
    let mut args = select(entry);
    let preview = call(c, "inbox_remove", args.clone());
    assert_eq!(preview["state"], "awaiting_confirmation");
    args["confirmation"] = preview["confirmation"].clone();
    args
}

#[test]
fn no_host_paths_binary_payloads_or_silent_overwrites() {
    let c = Core::demo().unwrap();
    for name in [
        "../attempt.md",
        "/tmp/outside.txt",
        "nested/a.md",
        "nul.txt",
        "..\\unsafe.txt",
        "hidden.html",
        ".file.md",
        " spaced.md",
        "fake.pdf",
    ] {
        assert_eq!(
            error(&c, "inbox_create_text", json!({"name":name,"text":"x"})),
            "BAD_FILE"
        );
    }
    for text in ["", "abc\0x", &"a".repeat(MAX_TEXT + 1)] {
        assert_eq!(
            error(
                &c,
                "inbox_create_text",
                json!({"name":"test.txt","text":text})
            ),
            "BAD_TEXT"
        );
    }
    let old = create(&c, "测试.txt", "original");
    assert_eq!(
        error(
            &c,
            "inbox_create_text",
            json!({"name":"测试.txt","text":"replace"})
        ),
        "FILE_EXISTS"
    );
    let alt = create(&c, "第二份.txt", "different");
    let mut req = select(&old);
    req["new_name"] = alt["name"].clone();
    assert_eq!(error(&c, "inbox_rename", req.clone()), "FILE_EXISTS");
    req["new_name"] = json!("第二份.pdf");
    assert_eq!(error(&c, "inbox_rename", req.clone()), "EXTENSION_CHANGED");
    req["new_name"] = json!("../第二份.txt");
    assert_eq!(error(&c, "inbox_rename", req.clone()), "BAD_FILE");
    req["new_name"] = json!("第三份.txt");
    let new = call(&c, "inbox_rename", req);
    assert_eq!(new["sha256"], old["sha256"]);
    assert_ne!(new["revision"], old["revision"]);
    assert_eq!(error(&c, "inbox_file", select(&old)), "FILE_MISSING");
    assert_eq!(
        call(&c, "inbox_file", select(&alt))["sha256"],
        digest("different")
    );
    assert_eq!(
        error(&c, "inbox_file", json!({"name":"../accounts.json"})),
        "BAD_FILE"
    );
}

#[test]
fn text_pages_are_utf8_aligned_and_do_not_execute_or_change_the_staged_file() {
    let c = Core::demo().unwrap();
    let body = format!(
        "{}\r\n{}🗂️\n<img src=x>\n",
        "a".repeat(PAGE - 1),
        "纸".repeat(PAGE / 2)
    );
    let file = create(&c, "中文.md", &body);
    let mut req = select(&file);
    req["preview"] = json!(true);
    let mut joined = String::new();
    let mut count = 0;
    loop {
        let chunk = call(&c, "inbox_file", req.clone());
        joined.push_str(chunk["text"].as_str().unwrap());
        count += 1;
        if chunk["complete"] == true {
            break;
        }
        req["offset"] = chunk["next_offset"].clone();
    }
    assert!(count > 2);
    assert_eq!(joined, body.replace("\r\n", "\n"));
    assert_eq!(file["sha256"], digest(&body));
    req["offset"] = json!(PAGE + 2);
    assert_eq!(error(&c, "inbox_file", req.clone()), "INVALID_OFFSET");
    req.as_object_mut().unwrap().remove("revision");
    assert_eq!(error(&c, "inbox_file", req), "MISSING_REVISION");
    c.stage_bytes("编码.csv", b"invalid\xff").unwrap();
    assert_eq!(
        error(&c, "inbox_file", json!({"name":"编码.csv","preview":true})),
        "INVALID_UTF8"
    );
    let sensitive = create(&c, "日志.txt", "token=synthetic-private");
    let preview = call(&c, "inbox_file", json!({"name":"日志.txt","preview":true}));
    assert_eq!(preview["redacted"], true);
    assert!(!preview.to_string().contains("synthetic-private"));
    assert_eq!(preview["sha256"], sensitive["sha256"]);
}

#[test]
fn metadata_only_listing_has_stable_pages_and_keeps_long_duplicate_names_accessible() {
    let app = Core::demo().unwrap();
    for i in 0..105 {
        create(&app, &format!("资料-{i:03}.txt"), "test");
    }
    let first = call(&app, "inbox", json!({}));
    assert_eq!(first["files"].as_array().unwrap().len(), 100);
    assert_eq!(first["next_offset"], 100);
    assert_eq!(first["total"], 105);
    let second = call(&app, "inbox", json!({"offset":100}));
    assert_eq!(second["files"][0]["name"], "资料-100.txt");
    assert_eq!(second["files"].as_array().unwrap().len(), 5);
    assert_eq!(second["complete"], true);
    let subset = call(&app, "inbox", json!({"limit":2,"query":"-10"}));
    assert_eq!(subset["files"].as_array().unwrap().len(), 2);
    assert_eq!(subset["total"], 5);
    assert_eq!(error(&app, "inbox", json!({"limit":101})), "INVALID_INPUT");
    let long = format!("{}.md", "图".repeat(69));
    app.stage_bytes(&long, b"first").unwrap();
    let second = app.stage_bytes(&long, b"second").unwrap();
    let name = second["name"].as_str().unwrap();
    assert!(name.len() <= 210 && name.ends_with(".md"));
    assert_eq!(
        call(&app, "inbox_file", json!({"name":name}))["sha256"],
        digest("second")
    );
}

#[test]
fn deletion_is_approved_for_only_one_unchanged_copy_in_one_profile() {
    let c = Core::demo().unwrap();
    let a = create(&c, "本地.txt", "one");
    let b = create(&c.account_core("demo2").unwrap(), "本地.txt", "one");
    let loc = c.paths.inbox().unwrap().join("本地.txt");
    let mut pending = remove(&c, &a);
    assert!(loc.exists());
    assert_ne!(a["revision"], b["revision"]);
    let mut other = select(&b);
    other["account_id"] = json!("demo2");
    other["confirmation"] = pending["confirmation"].clone();
    assert_eq!(error(&c, "inbox_remove", other), "STALE");
    pending["cancel"] = json!(true);
    assert_eq!(
        call(&c, "inbox_remove", pending.clone())["state"],
        "cancelled"
    );
    pending["cancel"] = json!(false);
    assert_eq!(error(&c, "inbox_remove", pending), "STALE");
    let pending = remove(&c, &a);
    fs::write(&loc, b"two").unwrap();
    assert_eq!(error(&c, "inbox_remove", pending), "INBOX_CHANGED");
    let current = call(&c, "inbox_file", json!({"name":"本地.txt"}));
    let pending = remove(&c, &current);
    let mut tmp = tempfile::NamedTempFile::new_in(loc.parent().unwrap()).unwrap();
    tmp.write_all(b"two").unwrap();
    tmp.persist(&loc).unwrap();
    assert_eq!(error(&c, "inbox_remove", pending), "INBOX_CHANGED");
    let current = call(&c, "inbox_file", json!({"name":"本地.txt"}));
    let first = remove(&c, &current);
    let second = remove(&c, &current);
    assert_eq!(error(&c, "inbox_remove", first), "STALE");
    assert_eq!(call(&c, "inbox_remove", second.clone())["removed"], true);
    assert!(!loc.exists());
    assert_eq!(error(&c, "inbox_remove", second), "FILE_MISSING");
    assert_eq!(
        call(&c.account_core("demo2").unwrap(), "inbox_file", select(&b))["sha256"],
        digest("one")
    );
}

#[test]
fn logout_retains_staged_data_then_local_cleanup_permits_removing_an_empty_profile() {
    let c = Core::demo().unwrap();
    let other = c.account_core("demo2").unwrap();
    let a = create(&other, "草稿.md", "无真实数据");
    let old = remove(&other, &a);
    call(&other, "logout", json!({}));
    let remove_account = json!({"account_id":"demo2","name":"沈遥"});
    assert_eq!(
        error(&c, "account_remove", remove_account.clone()),
        "ACCOUNT_NOT_EMPTY"
    );
    assert_eq!(error(&other, "inbox_remove", old), "STALE");
    let cleanup = remove(&other, &a);
    assert_eq!(call(&other, "inbox_remove", cleanup)["removed"], true);
    assert_eq!(call(&c, "account_remove", remove_account)["removed"], true);
    assert!(c.account_core("demo2").is_err());
}
#[test]
fn expiry_and_previews_never_authorize_a_different_kind_of_write() {
    let c = Core::demo().unwrap();
    let a = create(&c, "甲.txt", "private-fixture-only");
    let req = remove(&c, &a);
    assert_eq!(
        error(
            &c,
            "confirm",
            json!({"ticket":req["confirmation"],"target":"待交副本"})
        ),
        "UNKNOWN_TICKET"
    );
    assert_eq!(call(&c, "actions", json!({})), json!([]));
    c.transact(|tx| {
        let (ticket, body, label): (String, Option<String>, String) = tx.query_row(
            "SELECT ticket,body,label FROM actions WHERE owner=?1",
            [OWNER],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        assert_ne!(req["confirmation"], ticket);
        assert!(body.is_none());
        assert_eq!(label, "待交副本");
        tx.execute("UPDATE actions SET expires=0 WHERE owner=?1", [OWNER])?;
        Ok(())
    })
    .unwrap();
    assert_eq!(error(&c, "inbox_remove", req), "STALE");
    assert_eq!(call(&c, "inbox_file", select(&a))["sha256"], a["sha256"]);
}

#[test]
fn a_changed_attachment_never_reuses_a_homework_or_drive_preview() {
    let (c, w) = Core::simulated().unwrap();
    let a = create(&c, "说明.txt", "first");
    let upload = call(&c, "prepare_drive_upload", json!({"file":"说明.txt"}));
    let work = call(
        &c,
        "prepare_homework",
        json!({"course":"11:21","work_id":"81","revision":call(&c,"assignment",json!({"course":"11:21","work_id":"81","open_form":true}))["revision"],"answers":{"41":"A"},"files":{"42":"说明.txt"}}),
    );
    let cleanup = remove(&c, &a);
    call(&c, "inbox_remove", cleanup);
    create(&c, "说明.txt", "other");
    for old in [upload, work] {
        assert_eq!(
            error(
                &c,
                "confirm",
                json!({"ticket":old["ticket"],"target":old["target"]})
            ),
            "STALE"
        );
    }
    assert_eq!(w.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn image_preview_is_only_safe_reencoded_png_and_never_follows_disguised_content() {
    use base64::Engine as _;
    use std::io::Cursor;
    let app = Core::demo().unwrap();
    let image = image::RgbImage::from_pixel(42, 31, image::Rgb([35, 95, 148]));
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let mut data = png.into_inner();
    data.extend_from_slice(b"synthetic-hidden-metadata");
    app.stage_bytes("图.png", &data).unwrap();
    let view = call(&app, "inbox_image", json!({"name":"图.png"}));
    let raw = base64::engine::general_purpose::STANDARD
        .decode(view["base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(view["mime"], "image/png");
    assert_eq!(
        (view["width"].as_u64(), view["height"].as_u64()),
        (Some(42), Some(31))
    );
    assert!(!String::from_utf8_lossy(&raw).contains("synthetic-hidden-metadata"));
    assert!(image::load_from_memory(&raw).is_ok());
    app.stage_bytes("错图.jpg", &data).unwrap();
    app.stage_bytes("伪图.png", b"<svg onload='alert(1)'/>")
        .unwrap();
    for name in ["错图.jpg", "伪图.png"] {
        assert_eq!(error(&app, "inbox_image", json!({"name":name})), "BAD_FILE");
    }
    assert_eq!(
        error(
            &app,
            "inbox_image",
            json!({"name":"图.png","revision":"old"})
        ),
        "INBOX_CHANGED"
    );
}

#[cfg(unix)]
#[test]
fn hostile_links_and_mutable_public_files_are_never_previewed_or_removed() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let c = Core::demo().unwrap();
    let dir = c.paths.inbox().unwrap();
    let file = create(&c, "资料.txt", "fixture");
    let approval = remove(&c, &file);
    let src = dir.join("资料.txt");
    let other = dir.join("另一份.txt");
    fs::rename(&src, &other).unwrap();
    symlink(&other, &src).unwrap();
    assert_eq!(error(&c, "inbox_remove", approval), "UNSAFE_FILE");
    assert_eq!(
        error(&c, "inbox_file", json!({"name":"资料.txt","preview":true})),
        "UNSAFE_FILE"
    );
    fs::remove_file(&src).unwrap();
    fs::hard_link(&other, &src).unwrap();
    assert_eq!(
        error(&c, "inbox_file", json!({"name":"资料.txt"})),
        "UNSAFE_FILE"
    );
    fs::remove_file(&src).unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        error(&c, "inbox_file", json!({"name":"另一份.txt"})),
        "UNSAFE_FILE"
    );
    let items = call(&c, "inbox", json!({}));
    assert_eq!(items["skipped"], 1);
    assert_eq!(items["files"], json!([]));
    assert_eq!(fs::read(&other).unwrap(), b"fixture");
}
