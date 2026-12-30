use crate::{Core, tools};
use serde_json::{Value, json};
use std::{fs, sync::atomic::Ordering::SeqCst};

fn ok(c: &Core, name: &str, params: Value) -> Value {
    let out = c.call(name, params);
    assert_eq!(out["ok"], true, "{name}: {}", out["error"]);
    out["data"].clone()
}
fn fail(c: &Core, name: &str, params: Value, code: &str) {
    let out = c.call(name, params);
    assert_eq!(out["ok"], false, "{name} unexpectedly succeeded");
    assert_eq!(out["error"]["code"], code, "{name}: {}", out["error"]);
}
fn select(record: &Value) -> Value {
    json!({"note_id":record["id"],"revision":record["revision"]})
}
fn confirmation(p: &Value) -> Value {
    json!({"ticket":p["ticket"],"target":p["target"]})
}
fn cloud_input(title: &str) -> Value {
    json!({"folder_path":"demo-book-101","title":title,"body":"蓝色、灰色。\n另起一行 📑"})
}

#[test]
fn local_notes_schema_is_typed_and_offline() {
    for name in [
        "notes",
        "note",
        "save_note",
        "save_notebook",
        "remove_notebook",
        "trash_note",
        "restore_note",
        "purge_note",
        "export_notes",
    ] {
        let tool = tools().iter().find(|s| s.name == name).unwrap();
        assert!(!tool.online && tool.authenticated);
        assert_eq!(tool.schema["additionalProperties"], false);
        if name == "save_note" {
            for (field, kind) in [
                ("favorite", "boolean"),
                ("body", "string"),
                ("tags", "array"),
            ] {
                assert_eq!(tool.schema["properties"][field]["type"], kind);
            }
        }
    }
}
#[test]
fn local_notes_full_lifecycle_and_conflicts() {
    let (c, w) = Core::simulated().unwrap();
    w.wrong_id.store(true, SeqCst); // An accidental online verification would fail.
    let file = c.paths().root.join("rust-notes.sqlite3");
    assert_eq!(ok(&c, "notes", json!({}))["total"], 0);
    assert!(!file.exists());
    fail(&c, "save_note", json!({"title":"没有内容"}), "EMPTY_NOTE");
    assert!(!file.exists());
    let b = ok(&c, "save_notebook", json!({"name":"临摹"}));
    let p = ok(
        &c,
        "save_note",
        json!({"title":"花瓶","body":"浅蓝\\灯光\r\nUse RGB","tags":["蓝色","RGB"],
        "course":"11:21","course_name":"色彩与构成","notebook_id":b["id"]}),
    );
    let a = ok(
        &c,
        "save_note",
        json!({"title":"资料","reference":"https://example.invalid/book","favorite":true}),
    );
    let mut edit = select(&p);
    edit["favorite"] = json!(true);
    edit["pinned"] = json!(true);
    let edited = ok(&c, "save_note", edit.clone());
    assert_eq!(edited["body"], "浅蓝\\灯光\nUse RGB");
    assert_eq!(edited["tags"], json!(["蓝色", "RGB"]));
    fail(&c, "save_note", edit, "STALE");
    let list = ok(&c, "notes", json!({"favorites":true,"limit":1}));
    assert_eq!(list["total"], 2);
    assert_eq!(list["items"][0]["id"], p["id"]);
    assert_eq!(list["next_offset"], 1);
    assert_eq!(
        ok(&c, "notes", json!({"favorites":true,"offset":1}))["items"][0]["id"],
        a["id"]
    );
    assert_eq!(
        ok(
            &c,
            "notes",
            json!({"query":"use rgb","course":"11:21","notebook_id":b["id"],"tag":"rgb"})
        )["total"],
        1
    );
    assert_eq!(ok(&c, "notes", json!({"query":"%_"}))["total"], 0);
    let rename = ok(
        &c,
        "save_notebook",
        json!({"notebook_id":b["id"],"revision":b["revision"],"name":"练习"}),
    );
    let remove = json!({"notebook_id":rename["id"],"revision":rename["revision"],"name":"练习"});
    let r = ok(&c, "trash_note", select(&edited));
    assert_eq!(r["notebook_name"], "练习");
    assert_eq!(ok(&c, "notes", json!({"trash":true}))["total"], 1);
    assert_eq!(ok(&c, "notes", json!({}))["total"], 1);
    fail(&c, "remove_notebook", remove.clone(), "BOOK_NOT_EMPTY");
    fail(&c, "save_note", select(&r), "IN_TRASH");
    let restored = ok(&c, "restore_note", select(&r));
    assert_eq!(restored["favorite"], true);
    let mut purge = select(&restored);
    purge["title"] = json!("花瓶");
    purge["permanent"] = json!(true);
    fail(&c, "purge_note", purge.clone(), "CONFIRM_REQUIRED");
    let trash = ok(&c, "trash_note", select(&restored));
    purge["revision"] = trash["revision"].clone();
    purge["title"] = json!("其他");
    fail(&c, "purge_note", purge.clone(), "CONFIRM_REQUIRED");
    purge["title"] = trash["title"].clone();
    ok(&c, "purge_note", purge);
    ok(&c, "remove_notebook", remove);
    let trash = ok(&c, "trash_note", select(&a));
    ok(
        &c,
        "purge_note",
        json!({"note_id":a["id"],"revision":trash["revision"],"title":"资料","permanent":true}),
    );
    assert!(!file.exists());
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn local_notes_account_bound_and_retained_on_logout() {
    let c = Core::demo().unwrap();
    let a = ok(
        &c,
        "save_note",
        json!({"account_id":"demo2","title":"本账号","body":"示例内容"}),
    );
    fail(&c, "note", json!({"note_id":a["id"]}), "NOTE_MISSING");
    let other = c.account_core("demo2").unwrap();
    fs::copy(
        other.paths().root.join("rust-notes.sqlite3"),
        c.paths().root.join("rust-notes.sqlite3"),
    )
    .unwrap();
    fail(&c, "notes", json!({}), "ACCOUNT_CHANGED");
    ok(&c, "logout", json!({"account_id":"demo2"}));
    fail(&c, "notes", json!({"account_id":"demo2"}), "LOGIN_REQUIRED");
    fail(
        &c,
        "account_remove",
        json!({"account_id":"demo2","name":"沈遥"}),
        "ACCOUNT_NOT_EMPTY",
    );
    ok(&c, "login_qr", json!({"account_id":"demo2"}));
    assert_eq!(
        ok(&c, "notes", json!({"account_id":"demo2"}))["items"][0]["id"],
        a["id"]
    );
}
#[test]
fn local_notes_private_files_and_literal_export() {
    let c = Core::demo().unwrap();
    for args in [
        json!({"title":"链接","reference":"javascript:alert(1)"}),
        json!({"title":"链接","reference":"https://name:user@example.invalid/x"}),
        json!({"title":"链接","reference":"https://example.invalid/a?key=value"}),
        json!({"title":"链接","reference":"https://example.invalid/#other"}),
        json!({"title":"重复标签","body":"例","tags":["AA","aa"]}),
        json!({"title":"异常课程","body":"例","course":"../../"}),
        json!({"title":"超长正文","body":"a".repeat(50_001)}),
    ] {
        assert_eq!(c.call("save_note", args)["ok"], false);
    }
    let text = "示例\n\u{60}\u{60}\u{60}\n<img src=x>\n![图](https://example.invalid/test)";
    let a = ok(
        &c,
        "save_note",
        json!({"title":"<strong>测试</strong>","body":text,"tags":["导出"]}),
    );
    ok(&c, "save_note", json!({"title":"其他","body":"不应导出"}));
    let md = ok(&c, "export_notes", json!({"tag":"导出"}));
    let other = ok(&c, "export_notes", json!({"tag":"导出"}));
    assert_ne!(md["path"], other["path"]);
    let content = fs::read_to_string(md["path"].as_str().unwrap()).unwrap();
    assert!(content.contains("\u{60}\u{60}\u{60}\u{60}\n示例"));
    assert!(!content.contains("不应导出") && !content.contains("<strong>"));
    let out = ok(
        &c,
        "export_notes",
        json!({"format":"json","note_id":a["id"]}),
    );
    let content = fs::read(out["path"].as_str().unwrap()).unwrap();
    assert!(out["path"].as_str().unwrap().ends_with(".json"));
    assert!(out["offline_id"].is_string() && md["offline_id"].is_string());
    assert_eq!(
        serde_json::from_slice::<Value>(&content).unwrap()["items"][0]["body"],
        text
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(out["path"].as_str().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }
}
#[cfg(unix)]
#[test]
fn local_notes_refuse_symlink_and_damaged_database() {
    use std::os::unix::fs::symlink;
    let c = Core::demo().unwrap();
    let file = c.paths().root.join("rust-notes.sqlite3");
    let another = c.paths().root.join("important");
    fs::write(&another, "preserve").unwrap();
    symlink(&another, &file).unwrap();
    fail(
        &c,
        "save_note",
        json!({"title":"标题","body":"资料"}),
        "UNSAFE_FILE",
    );
    assert_eq!(fs::read_to_string(&another).unwrap(), "preserve");
    fs::remove_file(&file).unwrap();
    crate::storage::private_rw(&file).unwrap();
    fs::write(&file, "damaged library").unwrap();
    assert_eq!(
        c.call("save_note", json!({"title":"标题","body":"资料"}))["ok"],
        false
    );
    assert_eq!(fs::read_to_string(file).unwrap(), "damaged library");
}
#[test]
fn cloud_notes_scope_and_explicit_import() {
    let (c, w) = Core::simulated().unwrap();
    let root = ok(&c, "cloud_notebooks", json!({}));
    let book = &root["items"][0]["folder_path"];
    let folder = ok(&c, "cloud_notebooks", json!({"folder_path":book}));
    let nested = &folder["items"][0]["folder_path"];
    assert_eq!(
        ok(
            &c,
            "cloud_notes",
            json!({"folder_path":nested,"query":"留白"})
        )["total"],
        1
    );
    fail(
        &c,
        "cloud_notes",
        json!({"folder_path":book,"account_id":"demo2"}),
        "STALE",
    );
    for path in [
        "../other",
        "https://example.invalid",
        "demo-book-101/demo-book-101",
        "a//b",
    ] {
        fail(
            &c,
            "cloud_notebooks",
            json!({"folder_path":path}),
            "BAD_FOLDER",
        );
    }
    let request = json!({"folder_path":book,"note_id":"demo-note-101"});
    let note = ok(&c, "cloud_note", request.clone());
    fail(
        &c,
        "cloud_note",
        json!({"folder_path":nested,"note_id":"demo-note-101"}),
        "STALE",
    );
    let import = json!({"folder_path":book,"note_id":"demo-note-101","revision":note["revision"],"favorite":true});
    w.change.store(true, SeqCst);
    fail(&c, "import_cloud_note", import.clone(), "STALE");
    w.change.store(false, SeqCst);
    let local = ok(&c, "import_cloud_note", import.clone());
    assert_eq!(local["body"], note["body"]);
    assert_eq!(local["origin"]["note_id"], "demo-note-101");
    assert_eq!(local["favorite"], true);
    fail(&c, "import_cloud_note", import, "ALREADY_SAVED");
    w.bad_feed.store(true, SeqCst);
    fail(&c, "cloud_notebooks", json!({}), "NOTE_RESPONSE");
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn cloud_notes_create_verify_cancel_and_stale() {
    let (c, w) = Core::simulated().unwrap();
    let parent = "demo-book-101";
    let p = ok(
        &c,
        "prepare_cloud_notebook",
        json!({"folder_path":parent,"name":"画 & 云"}),
    );
    assert_eq!(w.writes.load(SeqCst), 0);
    let folder = ok(&c, "confirm", confirmation(&p));
    assert_eq!(folder["state"], "verified");
    let mut data = cloud_input("试画");
    data["folder_path"] = folder["folder_path"].clone();
    let p = ok(&c, "prepare_cloud_note", data.clone());
    assert_eq!(p["preview"]["body"], data["body"]);
    let row = ok(&c, "confirm", confirmation(&p));
    assert_eq!(row["state"], "verified");
    let read = ok(
        &c,
        "cloud_note",
        json!({"folder_path":folder["folder_path"],"note_id":row["id"]}),
    );
    assert_eq!(read["body"], data["body"]);
    fail(&c, "confirm", confirmation(&p), "NOT_PENDING");
    fail(&c, "prepare_cloud_note", data, "DUPLICATE");
    let p = ok(&c, "prepare_cloud_note", cloud_input("取消"));
    ok(&c, "cancel", json!({"ticket":p["ticket"]}));
    fail(&c, "confirm", confirmation(&p), "NOT_PENDING");
    let p = ok(&c, "prepare_cloud_note", cloud_input("平台变化"));
    w.change.store(true, SeqCst);
    fail(&c, "confirm", confirmation(&p), "STALE");
    assert_eq!(w.writes.load(SeqCst), 2);
}
#[test]
fn cloud_notes_uncertain_is_not_replayed() {
    for timeout in [true, false] {
        let (c, w) = Core::simulated().unwrap();
        let args = cloud_input("未核实");
        let p = ok(&c, "prepare_cloud_note", args.clone());
        w.timeout.store(timeout, SeqCst);
        w.unconfirmed.store(!timeout, SeqCst);
        fail(&c, "confirm", confirmation(&p), "UNCERTAIN");
        fail(&c, "confirm", confirmation(&p), "NOT_PENDING");
        assert_eq!(c.call("prepare_cloud_note", args)["ok"], false);
        assert_eq!(w.writes.load(SeqCst), 1);
    }
}

#[test]
fn cloud_notes_collections_are_never_write_targets() {
    let (c, w) = Core::simulated().unwrap();
    let root = ok(&c, "cloud_notebooks", json!({}));
    let path = &root["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["collection"] == true)
        .unwrap()["folder_path"];
    assert_eq!(
        ok(&c, "cloud_notes", json!({"folder_path":path}))["items"][0]["title"],
        "画册摘录"
    );
    fail(
        &c,
        "prepare_cloud_note",
        json!({"folder_path":path,"title":"标题","body":"资料"}),
        "COLLECTION_READ_ONLY",
    );
    fail(
        &c,
        "prepare_cloud_notebook",
        json!({"folder_path":path,"name":"子目录"}),
        "COLLECTION_READ_ONLY",
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn notes_share_nine_verified_sources_and_no_remote_write() {
    let (c, w) = Core::simulated().unwrap();
    let course = "11:21";
    let file = ok(&c, "materials", json!({"course":course}))["items"][0]["id"].clone();
    let downloaded = ok(&c, "download", json!({"course":course,"file_id":file}));
    let task = ok(&c, "homework", json!({"course":course}))["items"][0]["work_id"].clone();
    let msg = ok(&c, "messages", json!({"chat_id":"701"}))["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["kind"] == "text")
        .unwrap()["id"]
        .clone();
    let book = ok(&c, "book_search", json!({"query":"色彩"}))["items"][0]["book_id"].clone();
    let lecture = ok(&c, "library_lectures", json!({"channel":"daily"}))["items"][0]["id"].clone();
    let inputs = [
        json!({"kind":"course","course":course}),
        json!({"kind":"material","course":course,"file_id":file}),
        json!({"kind":"homework","course":course,"work_id":task}),
        json!({"kind":"message","chat_id":"701","message_id":msg}),
        json!({"kind":"book","book_id":book}),
        json!({"kind":"lecture","channel":"daily","id":lecture}),
        json!({"kind":"group_topic","group_id":"101","topic_id":"7001"}),
        json!({"kind":"cloud_note","folder_path":"demo-book-101","note_id":"demo-note-101"}),
        json!({"kind":"offline","offline_id":downloaded["offline_id"],"page":0}),
    ];
    for source in inputs {
        let p = ok(&c, "share_preview", json!({"source":source}));
        let raw = p.to_string();
        for name in [
            "https://",
            "chat_id",
            "sender_id",
            "message_id",
            "reader_link",
            "scard",
            "attachments",
            "uuid",
        ] {
            assert!(!raw.contains(name), "{} leaked {name}", source["kind"]);
        }
        let args = json!({"source":source,"revision":p["revision"],"excerpt":p["text"],"favorite":true,"tags":["摘编"]});
        let saved = ok(&c, "save_share", args.clone());
        assert_eq!(saved["uploaded"], false);
        assert_eq!(saved["scope"], "local");
        assert_eq!(saved["favorite"], true);
        assert_eq!(saved["tags"][0], p["label"]);
        fail(&c, "save_share", args, "ALREADY_SAVED");
    }
    assert_eq!(
        ok(&c, "notes", json!({"tag":"摘编","favorites":true}))["total"],
        9
    );
    assert_eq!(ok(&c, "notes", json!({"account_id":"demo2"}))["total"], 0);
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn notes_share_append_is_checked_for_account_source_and_destination() {
    let c = Core::demo().unwrap();
    let source = json!({"kind":"course","course":"11:21"});
    let p = ok(&c, "share_preview", json!({"source":source}));
    let r = ok(
        &c,
        "save_note",
        json!({"title":"复习","body":"保留已有文字","tags":["我的"]}),
    );
    let args = json!({"source":source,"revision":p["revision"],"excerpt":"色彩与构成","append_to":r["id"],
        "append_revision":r["revision"],"comment":"比较两次练习。","favorite":true});
    for (key, value, code) in [
        ("excerpt", "替换原文", "BAD_EXCERPT"),
        ("revision", "已改", "STALE"),
        ("account_id", "demo2", "STALE"),
        ("append_revision", "过期", "STALE"),
        (
            "comment",
            "https://example.invalid/content",
            "BAD_REFERENCE",
        ),
    ] {
        let mut check = args.clone();
        check[key] = json!(value);
        fail(&c, "save_share", check, code);
    }
    let appended = ok(&c, "save_share", args.clone());
    assert!(
        appended["body"]
            .as_str()
            .unwrap()
            .starts_with("保留已有文字\n\n")
    );
    assert!(appended["body"].as_str().unwrap().contains("> 色彩与构成"));
    assert_eq!(appended["title"], r["title"]);
    assert_eq!(appended["tags"], json!(["我的", "课程"]));
    assert!(appended["course"].as_str().unwrap().is_empty());
    fail(&c, "save_share", args, "STALE");
    fail(
        &c,
        "share_preview",
        json!({"source":{"kind":"course","course":"11:21","url":"https://example.invalid/"}}),
        "INVALID_INPUT",
    );
    fail(
        &c,
        "share_preview",
        json!({"source":{"kind":"group_topic","group_id":"101","topic_id":"7001","page":0}}),
        "BAD_PAGE",
    );
}

#[test]
fn notes_share_staging_needs_exact_order_and_latest_versions() {
    let (c, w) = Core::simulated().unwrap();
    w.wrong_id.store(true, SeqCst);
    let a = ok(
        &c,
        "save_note",
        json!({"title":"第一份","body":"先阅读 https://example.invalid/private\n再整理。","reference":"https://example.invalid/list"}),
    );
    let b = ok(
        &c,
        "save_note",
        json!({"title":"第二份","body":"根据不同场景分别记录。"}),
    );
    let mut args = json!({"name":"学习汇总.md","items":[select(&a),select(&b)]});
    let draft = ok(&c, "stage_notes", args.clone());
    assert_eq!(draft["state"], "awaiting_confirmation");
    assert_eq!(draft["filtered"], true);
    assert!(
        !draft["markdown"]
            .as_str()
            .unwrap()
            .contains("example.invalid")
    );
    assert_eq!(ok(&c, "inbox", json!({}))["total"], 0);
    args["confirmation"] = draft["confirmation"].clone();
    let mut swapped = args.clone();
    swapped["items"] = json!([select(&b), select(&a)]);
    fail(&c, "stage_notes", swapped, "STALE");
    let done = ok(&c, "stage_notes", args.clone());
    assert_eq!(done["created"], true);
    assert_eq!(done["uploaded"], false);
    let read = ok(
        &c,
        "inbox_file",
        json!({"name":done["name"],"preview":true}),
    );
    assert_eq!(read["text"], draft["markdown"]);
    fail(&c, "stage_notes", args.clone(), "FILE_EXISTS");
    args["name"] = json!("../other.md");
    fail(&c, "stage_notes", args.clone(), "INVALID_INPUT");
    args["name"] = json!("second.md");
    ok(
        &c,
        "save_note",
        json!({"note_id":a["id"],"revision":a["revision"],"body":"改动"}),
    );
    fail(&c, "stage_notes", args, "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn notes_share_private_offline_and_public_catalog_without_platform_auth() {
    let (c, w) = Core::simulated().unwrap();
    let materials = ok(&c, "materials", json!({"course":"11:21"}));
    let downloaded = ok(
        &c,
        "download",
        json!({"course":"11:21","file_id":materials["items"][0]["id"]}),
    );
    w.wrong_id.store(true, SeqCst);
    let src = json!({"kind":"offline","offline_id":downloaded["offline_id"],"page":0});
    let p = ok(&c, "share_preview", json!({"source":src}));
    assert_eq!(p["text"], "hello");
    let saved = ok(
        &c,
        "save_share",
        json!({"source":src,"revision":p["revision"],"excerpt":"hello"}),
    );
    assert!(saved["body"].as_str().unwrap().contains("第 1 页"));
    let books = ok(&c, "book_search", json!({"query":"色彩"}));
    ok(
        &c,
        "share_preview",
        json!({"source":{"kind":"book","book_id":books["items"][0]["book_id"]}}),
    );
    assert_eq!(
        c.call(
            "share_preview",
            json!({"source":{"kind":"course","course":"11:21"}})
        )["ok"],
        false
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn notes_share_file_preview_is_safe_and_must_match_exactly() {
    let c = Core::demo().unwrap();
    let r = ok(
        &c,
        "save_note",
        json!({"title":"学习摘录","body":"来源 · 资料\n\n> 纯文本 <img src=x>\n\n我的批注\n![图](https://example.invalid/x)"}),
    );
    let mut q = json!({"name":"folio.md","items":[select(&r)]});
    let p = ok(&c, "stage_notes", q.clone());
    let md = p["markdown"].as_str().unwrap();
    assert!(md.contains("**来源**") && md.contains("> 纯文本") && md.contains("**我的批注**"));
    assert!(!md.contains("<img") && !md.contains("![") && !md.contains("example.invalid"));
    q["confirmation"] = p["confirmation"].clone();
    q["name"] = json!("different.md");
    fail(&c, "stage_notes", q.clone(), "STALE");
    q["name"] = json!("file.exe");
    fail(&c, "stage_notes", q.clone(), "INVALID_INPUT");
    q["name"] = json!("folio.md");
    q["items"] = json!([select(&r), select(&r)]);
    fail(&c, "stage_notes", q, "DUPLICATE");
    assert_eq!(ok(&c, "inbox", json!({}))["total"], 0);
}
