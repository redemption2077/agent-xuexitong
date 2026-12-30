use super::*;
use crate::net::{Stream, Wire};
use reqwest::{blocking::Request, header::HeaderMap};
use std::{
    collections::VecDeque,
    io::Cursor,
    sync::{Arc, Mutex},
};

fn ok(c: &Core, name: &str, args: Value) -> Value {
    let r = c.call(name, args);
    assert_eq!(r["ok"], true, "{name}: {r}");
    r["data"].clone()
}
struct Replies {
    original: Arc<dyn Wire>,
    exchanges: Mutex<Vec<(String, HeaderMap)>>,
    queue: Mutex<VecDeque<Stream>>,
}
impl Wire for Replies {
    fn exchange(&self, r: Request) -> Result<Stream> {
        if !matches!(
            r.url().path(),
            "/coursedata/downloadData" | "/download/downloadFileV2" | "/notes.txt"
        ) {
            return self.original.exchange(r);
        }
        self.exchanges
            .lock()
            .unwrap()
            .push((r.url().path().into(), r.headers().clone()));
        self.queue.lock().unwrap().pop_front().ok_or_else(unknown)
    }
}
fn response(status: u16, bytes: &[u8], len: usize, tag: &str, range: &str) -> Stream {
    let mut headers = HeaderMap::new();
    if len > 0 {
        headers.insert("content-length", len.into());
    }
    if !tag.is_empty() {
        headers.insert("etag", tag.parse().unwrap());
    }
    if !range.is_empty() {
        headers.insert("content-range", range.parse().unwrap());
    }
    Stream {
        status,
        headers,
        body: Box::new(Cursor::new(bytes.to_vec())),
    }
}
fn with_responses(replies: Vec<Stream>) -> (Core, Arc<Replies>) {
    let mut app = Core::demo().unwrap();
    let fake = Arc::new(Replies {
        original: app.fixture.take().unwrap(),
        exchanges: Mutex::new(vec![]),
        queue: Mutex::new(replies.into()),
    });
    app.fixture = Some(fake.clone());
    (app, fake)
}
fn request_download(app: &Core) -> Value {
    app.call("download", json!({"course":"11:21","file_id":"87"}))
}
fn interrupted(app: &Core) -> String {
    let error = request_download(app);
    assert_eq!(error["error"]["code"], "INCOMPLETE", "{error}");
    let row = &error["error"]["details"];
    assert_eq!(row["state"], "interrupted");
    string(&row["offline_id"])
}
const V1: &str = r#""demo-opaque-v1""#;
const V2: &str = r#""demo-opaque-v2""#;

#[test]
fn verified_resume_after_redirect_does_not_send_platform_credentials() {
    let mut redirect = response(302, b"", 0, "", "");
    redirect.headers.insert(
        "location",
        "https://doc.chaoxingcdn.com/notes.txt".parse().unwrap(),
    );
    let (app, wire) = with_responses(vec![
        response(200, b"abc", 6, V1, ""),
        redirect,
        response(206, b"def", 3, V1, "bytes 3-5/6"),
    ]);
    let ticket = interrupted(&app);
    assert!(!ticket.is_empty());
    assert!(app.offline_export(&ticket, false).is_err());
    let list = ok(&app, "offline_files", json!({"filter":"interrupted"}));
    assert_eq!(list["items"][0]["bytes"], 3);
    assert_eq!(list["items"][0]["resumable"], true);
    assert!(!list.to_string().contains("demo-opaque"));
    let record = ok(&app, "offline_resume", json!({"offline_id":ticket}));
    assert_eq!(record["offline_id"], ticket);
    assert_eq!(record["resumed_bytes"], 3);
    assert_eq!(record["sha256"], digest("abcdef"));
    assert_eq!(
        ok(&app, "offline_read", json!({"offline_id":ticket}))["text"],
        "abcdef"
    );
    let requests = wire.exchanges.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(!requests[0].1.contains_key("range"));
    for (_, h) in &requests[1..] {
        assert_eq!(h["range"], "bytes=3-");
        assert_eq!(h["if-range"], V1);
        assert_eq!(h["accept-encoding"], "identity");
    }
    let last = &requests[2].1;
    for name in ["cookie", "referer", "authorization"] {
        assert!(!last.contains_key(name));
    }
    assert_eq!(fs::read_dir(&app.paths.downloads).unwrap().count(), 1);
}

#[test]
fn drive_rechecks_listing_before_resuming_and_never_duplicates_old_bytes() {
    let (app, wire) = with_responses(vec![
        response(200, b"he", 5, V1, ""),
        response(206, b"llo", 3, V1, "bytes 2-4/5"),
    ]);
    let args = json!({"file_id":"91"});
    let err = app.call("drive_download", args.clone());
    assert_eq!(err["error"]["code"], "INCOMPLETE", "{err}");
    let saved = ok(&app, "drive_download", args);
    assert_eq!(saved["resumed_bytes"], 2);
    assert_eq!(saved["sha256"], digest("hello"));
    assert_eq!(wire.exchanges.lock().unwrap()[1].1["range"], "bytes=2-");
}

#[test]
fn stale_etag_ranges_and_mutated_partial_fail_closed_then_explicit_restart_works() {
    let (app, wire) = with_responses(vec![
        response(200, b"abc", 6, V1, ""),
        response(206, b"def", 3, V2, "bytes 3-5/6"),
        response(206, b"def", 3, V1, "bytes 2-4/6"),
        response(206, b"def", 3, V1, "bytes 3-5/9"),
        response(206, b"def", 1, V1, "bytes 3-5/6"),
        response(200, b"123456", 6, V2, ""),
    ]);
    let ticket = interrupted(&app);
    for _ in 0..4 {
        let failure = app.call("offline_resume", json!({"offline_id":ticket}));
        assert_eq!(failure["error"]["code"], "BAD_RANGE", "{failure}");
    }
    let path = app.paths.downloads.join(format!(".axxt-{ticket}.part"));
    assert_eq!(fs::read(&path).unwrap(), b"abc");
    fs::write(&path, b"xxx").unwrap();
    assert_eq!(
        app.call("offline_resume", json!({"offline_id":ticket}))["error"]["code"],
        "OFFLINE_CHANGED"
    );
    let new = ok(
        &app,
        "offline_resume",
        json!({"offline_id":ticket,"restart":true}),
    );
    assert_eq!(new["sha256"], digest("123456"));
    assert_eq!(new["resumed_bytes"], 0);
    assert!(
        !wire
            .exchanges
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .contains_key("range")
    );
    assert!(!path.exists());
}

#[test]
fn ignored_ranges_and_weak_validators_never_splice_versions() {
    for tag in [V1, "", r#"W/"weak""#] {
        let (app, wire) = with_responses(vec![
            response(200, b"abc", 6, tag, ""),
            response(200, b"new", 3, V2, ""),
        ]);
        let id = interrupted(&app);
        let new = ok(&app, "offline_resume", json!({"offline_id":id}));
        assert_eq!(new["sha256"], digest("new"));
        assert_eq!(new["resumed_bytes"], 0);
        assert_eq!(
            wire.exchanges.lock().unwrap()[1].1.contains_key("range"),
            tag == V1
        );
    }
}

#[test]
fn blocked_responses_are_never_published() {
    for res in [
        response(200, b"<!doctype html><title>please sign in", 0, "", ""),
        response(206, b"abc", 3, V1, "bytes 0-2/3"),
        response(200, b"x", MAX_DOWNLOAD as usize + 1, V1, ""),
        response(200, b"x", 1, V1, "bytes 0-0/1"),
        response(403, b"verification", 0, "", ""),
    ] {
        let (app, _) = with_responses(vec![res]);
        assert_eq!(request_download(&app)["ok"], false);
        assert_eq!(ok(&app, "offline_files", json!({}))["total"], 0);
        assert!(
            !app.paths.downloads.exists()
                || fs::read_dir(&app.paths.downloads).unwrap().count() == 0
        );
    }
}

#[test]
fn local_text_reading_progress_filters_and_inbox_are_profile_bound() {
    let text = format!(
        "{}春日和风\n{}",
        "A".repeat(PAGE_BYTES as usize - 1),
        "微光".repeat(200)
    );
    let (app, _) = with_responses(vec![response(200, text.as_bytes(), text.len(), "", "")]);
    let row = request_download(&app);
    let id = &row["data"]["offline_id"];
    let page = ok(&app, "offline_read", json!({"offline_id":id,"page":0}));
    assert_eq!(page["pages"], 2);
    assert!(string(&page["text"]).ends_with('春'));
    let update = ok(
        &app,
        "offline_mark",
        json!({"offline_id":id,"page":1,"favorite":true,"note":"阶段复习"}),
    );
    assert_eq!(update["favorite"], true);
    let next = ok(&app, "offline_read", json!({"offline_id":id}));
    assert_eq!(
        format!("{}{}", string(&page["text"]), string(&next["text"])),
        text
    );
    assert_eq!(
        ok(
            &app,
            "offline_files",
            json!({"query":"复习","filter":"favorite"})
        )["total"],
        1
    );
    let staged = ok(&app, "offline_stage", json!({"offline_id":id}));
    assert_eq!(staged["uploaded"], false);
    assert_eq!(staged["name"], "课程讲义.txt");
    let again = ok(&app, "offline_stage", json!({"offline_id":id}));
    assert!(
        again["name"]
            .as_str()
            .is_some_and(|s| s.ends_with("-课程讲义.txt"))
    );
    assert_eq!(
        ok(&app, "inbox", json!({}))["files"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(staged["sha256"], digest(&text));
    ok(&app, "account_switch", json!({"account_id":"demo2"}));
    assert_eq!(ok(&app, "offline_files", json!({}))["all"], 0);
    assert_eq!(ok(&app, "inbox", json!({}))["files"], json!([]));
    assert!(app.offline_export(id.as_str().unwrap(), false).is_err());
    assert_eq!(
        app.call("offline_read", json!({"offline_id":id}))["error"]["code"],
        "NOT_FOUND"
    );
    assert_eq!(
        ok(
            &app,
            "offline_read",
            json!({"account_id":"primary","offline_id":id})
        )["page"],
        1
    );
}

#[test]
fn removal_requires_fresh_confirmation_and_never_deletes_replacement_files() {
    let app = Core::demo().unwrap();
    let d = request_download(&app);
    assert_eq!(d["ok"], true, "{d}");
    let id = &d["data"]["offline_id"];
    let path = Path::new(d["data"]["path"].as_str().unwrap());
    let choose = json!({"offline_id":id});
    let p = ok(&app, "offline_remove", choose.clone());
    assert!(path.exists());
    assert_eq!(p["state"], "awaiting_confirmation");
    let bad = app.call(
        "offline_remove",
        json!({"offline_id":id,"confirmation":p["confirmation"],"forget_only":true}),
    );
    assert_eq!(bad["error"]["code"], "STALE");
    fs::write(path, b"other").unwrap();
    assert!(app.offline_export(id.as_str().unwrap(), false).is_err());
    let wrong = app.call(
        "offline_remove",
        json!({"offline_id":id,"confirmation":p["confirmation"]}),
    );
    assert_eq!(wrong["error"]["code"], "OFFLINE_CHANGED");
    assert_eq!(fs::read(path).unwrap(), b"other");
    let forget = ok(
        &app,
        "offline_remove",
        json!({"offline_id":id,"forget_only":true}),
    );
    let done = ok(
        &app,
        "offline_remove",
        json!({"offline_id":id,"forget_only":true,"confirmation":forget["confirmation"]}),
    );
    assert_eq!(done["deleted_file"], false);
    assert!(path.exists());
    let record = request_download(&app);
    assert_ne!(d["data"]["path"], record["data"]["path"]);
    let next = &record["data"]["offline_id"];
    let p = ok(&app, "offline_remove", json!({"offline_id":next}));
    let q = json!({"offline_id":next,"confirmation":p["confirmation"]});
    assert_eq!(ok(&app, "offline_remove", q.clone())["deleted_file"], true);
    assert_eq!(app.call("offline_remove", q)["ok"], false);
    assert_eq!(fs::read(path).unwrap(), b"other");
}

#[test]
fn only_private_legacy_downloads_can_be_explicitly_adopted() {
    let app = Core::demo().unwrap();
    let dir = &app.paths.downloads;
    let record = storage::store(dir, "notes.md", &b"offline"[..], 40, None).unwrap();
    storage::store(dir, "operator.json", &b"private"[..], 40, None).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(record["path"].as_str().unwrap(), dir.join("external.txt")).unwrap();
    let existing = app.offline_existing().unwrap();
    assert_eq!(existing["items"].as_array().unwrap().len(), 1);
    let key = existing["items"][0]["candidate_id"].as_str().unwrap();
    assert!(app.offline_adopt("../operator.json").is_err());
    assert!(
        app.account_core("demo2")
            .unwrap()
            .offline_adopt(key)
            .is_err()
    );
    let saved = app.offline_adopt(key).unwrap();
    assert!(app.offline_adopt(key).is_err());
    let id = saved["offline_id"].as_str().unwrap();
    assert_eq!(
        ok(&app, "offline_read", json!({"offline_id":id}))["text"],
        "offline"
    );
    assert!(app.offline_export("../operator.json", false).is_err());
    assert!(app.offline_export(id, true).is_err());
    fs::hard_link(dir.join("notes.md"), dir.join("alias.md")).unwrap();
    #[cfg(unix)]
    assert!(app.offline_export(id, false).is_err());
}

#[test]
fn logout_never_grants_access_to_stored_files() {
    let app = Core::demo().unwrap();
    let d = request_download(&app);
    let id = d["data"]["offline_id"].as_str().unwrap();
    assert!(app.offline_export(id, false).is_ok());
    ok(&app, "logout", json!({}));
    assert!(app.offline_export(id, false).is_err());
    assert_eq!(
        app.call("offline_files", json!({}))["error"]["code"],
        "LOGIN_REQUIRED"
    );
    assert!(Path::new(d["data"]["path"].as_str().unwrap()).exists());
}

fn package(rows: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in rows {
        let options =
            zip::write::SimpleFileOptions::default().compression_method(if *name == "mimetype" {
                zip::CompressionMethod::Stored
            } else {
                zip::CompressionMethod::Deflated
            });
        writer.start_file(*name, options).unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}
fn add(app: &Core, name: &str, bytes: &[u8]) -> String {
    let core = app.account_core("primary").unwrap();
    let client = Client::connect(&core, false).unwrap();
    let saved = client.store_registered(name, bytes).unwrap();
    assert_eq!(saved["name"], name);
    string(&saved["offline_id"])
}
#[test]
fn epub_spine_order_bookmarks_and_folders_preserve_the_original() {
    let core = Core::demo().unwrap();
    let data = package(&[
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="OEBPS/package.opf"/></rootfiles></container>"#,
        ),
        (
            "OEBPS/package.opf",
            r#"<package><manifest><item id="b" media-type="application/xhtml+xml" href="text/b.xhtml"/><item id="a" media-type="application/xhtml+xml" href="text/a.xhtml"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#,
        ),
        (
            "OEBPS/text/b.xhtml",
            "<html><body><h1>第二章</h1><p>溪流。</p></body></html>",
        ),
        (
            "OEBPS/text/a.xhtml",
            r#"<html><body><h1>第一章</h1><p>林间<em>晨雾</em>。</p><script>untrusted()</script><img src="https://example.invalid/pixel"/><div hidden="hidden">hidden</div></body></html>"#,
        ),
    ]);
    let id = add(&core, "文学选读.epub", &data);
    let q = json!({"offline_id":id});
    let first = ok(&core, "offline_read", q.clone());
    assert_eq!(first["pages"], 2);
    assert_eq!(first["chapter"], "第一章");
    assert_eq!(first["text"], "第一章\n林间晨雾。");
    assert_eq!(first["outline"][1]["page"], 1);
    assert_eq!(
        core.call(
            "offline_folder",
            json!({"action":"create","name":"../test"})
        )["ok"],
        false
    );
    ok(
        &core,
        "offline_folder",
        json!({"action":"create","name":"文学"}),
    );
    ok(
        &core,
        "offline_mark",
        json!({"offline_id":id,"folder":"文学","page":1}),
    );
    assert_eq!(ok(&core, "offline_read", q.clone())["chapter"], "第二章");
    assert_eq!(
        core.call("offline_folder", json!({"action":"remove","name":"文学"}))["error"]["code"],
        "NOT_EMPTY"
    );
    ok(
        &core,
        "offline_folder",
        json!({"action":"rename","name":"文学","new_name":"散文"}),
    );
    let renamed = ok(&core, "offline_files", json!({"folder":"散文"}));
    assert_eq!(renamed["total"], 1);
    assert_eq!(renamed["items"][0]["folder"], "散文");
    assert_eq!(ok(&core, "offline_files", json!({"folder":""}))["total"], 0);
    let mark = ok(
        &core,
        "offline_bookmark",
        json!({"offline_id":id,"page":0,"title":"写景","excerpt":"林间晨雾"}),
    );
    assert_eq!(
        ok(&core, "offline_files", json!({"query":"晨雾"}))["total"],
        1
    );
    assert_eq!(
        core.call(
            "offline_bookmark",
            json!({"offline_id":id,"page":1,"title":"错页","excerpt":"晨雾"})
        )["ok"],
        false
    );
    assert_eq!(
        ok(&core, "offline_bookmarks", q.clone())["items"][0]["title"],
        "写景"
    );
    assert_eq!(
        core.call(
            "offline_bookmarks",
            json!({"offline_id":id,"account_id":"demo2"})
        )["ok"],
        false
    );
    ok(
        &core,
        "offline_unbookmark",
        json!({"offline_id":id,"bookmark_id":mark["bookmark_id"],"title":"写景"}),
    );
    assert_eq!(ok(&core, "offline_bookmarks", q)["items"], json!([]));
    ok(&core, "offline_mark", json!({"offline_id":id,"folder":""}));
    ok(
        &core,
        "offline_folder",
        json!({"action":"remove","name":"散文"}),
    );
    assert_eq!(
        fs::read(core.paths.downloads.join("文学选读.epub")).unwrap(),
        data
    );
}

#[test]
fn office_documents_render_visible_text_in_presentation_and_workbook_order() {
    let app = Core::demo().unwrap();
    let docx = package(&[(
        "word/document.xml",
        r#"<w:document xmlns:w="urn:word"><w:body><w:p><w:r><w:t>第一段</w:t></w:r></w:p><w:p><w:del><w:t>删除的文字</w:t></w:del><w:r><w:t>第二段</w:t></w:r></w:p></w:body></w:document>"#,
    )]);
    let id = add(&app, "示例.docx", &docx);
    assert_eq!(
        ok(&app, "offline_read", json!({"offline_id":id}))["text"],
        "第一段\n第二段"
    );
    let pptx = package(&[
        (
            "ppt/presentation.xml",
            r#"<p:presentation xmlns:p="urn:p" xmlns:r="https://example.invalid/relationships"><p:sldIdLst><p:sldId r:id="s2"/><p:sldId r:id="s1"/></p:sldIdLst></p:presentation>"#,
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships><Relationship Id="s1" Type="urn:p/slide" Target="slides/slide1.xml"/><Relationship Id="s2" Type="urn:p/slide" Target="slides/slide2.xml"/></Relationships>"#,
        ),
        ("ppt/slides/slide1.xml", "<sld><p><t>结束</t></p></sld>"),
        ("ppt/slides/slide2.xml", "<sld><p><t>开场</t></p></sld>"),
    ]);
    let id = add(&app, "示例.pptx", &pptx);
    assert_eq!(
        ok(&app, "offline_read", json!({"offline_id":id}))["text"],
        "开场"
    );
    assert_eq!(
        ok(&app, "offline_read", json!({"offline_id":id,"page":1}))["text"],
        "结束"
    );
    let xlsx = package(&[
        (
            "xl/workbook.xml",
            r#"<workbook xmlns:r="https://example.invalid/relationships"><sheets><sheet name="周二" r:id="tue"/><sheet name="隐藏" r:id="hidden" state="hidden"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="tue" Type="urn:x/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        (
            "xl/sharedStrings.xml",
            "<sst><si><t>色彩与构成</t></si></sst>",
        ),
        (
            "xl/worksheets/sheet1.xml",
            r#"<worksheet><sheetData><row><c r="A1" t="s"><v>0</v></c><c r="C1"><f>1+1</f><v>2</v></c></row><row hidden="1"><c><v>99</v></c></row></sheetData></worksheet>"#,
        ),
    ]);
    let id = add(&app, "学生课程表.xlsx", &xlsx);
    let x = ok(&app, "offline_read", json!({"offline_id":id}));
    assert_eq!(x["chapter"], "周二");
    assert_eq!(x["omitted_sections"], 1);
    assert_eq!(x["text"], "A1 色彩与构成\tC1 2\t\n");
}
#[test]
fn document_reader_refuses_protected_entries_dtd_cross_origin_and_oversized_expansion() {
    let app = Core::demo().unwrap();
    let read = |name: &str, data: Vec<u8>| {
        let id = add(&app, name, &data);
        let result = app.call("offline_read", json!({"offline_id":id}));
        assert_eq!(result["ok"], false);
        string(&result["error"]["code"])
    };
    let encrypted = package(&[
        ("mimetype", "application/epub+zip"),
        ("META-INF/encryption.xml", "<encryption/>"),
    ]);
    assert_eq!(read("受限.epub", encrypted), "PROTECTED_DOCUMENT");
    let dtd = package(&[(
        "word/document.xml",
        r#"<!DOCTYPE root [<!ENTITY test "text">]><root><body><t>&test;</t></body></root>"#,
    )]);
    assert_eq!(read("禁用.docx", dtd), "DOCUMENT_FORMAT");
    let remote = package(&[
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            r#"<container><rootfile full-path="book.opf"/></container>"#,
        ),
        (
            "book.opf",
            r#"<package><manifest><item id="a" media-type="application/xhtml+xml" href="https://example.invalid/a.xhtml"/></manifest><spine><itemref idref="a"/></spine></package>"#,
        ),
    ]);
    assert_eq!(read("外链.epub", remote), "DOCUMENT_FORMAT");
    let big = package(&[("word/document.xml", &"x".repeat(4 * 1024 * 1024 + 1))]);
    assert_eq!(read("过大.docx", big), "DOCUMENT_LIMIT");
}

#[test]
fn invalid_replacement_responses_preserve_resume_progress_and_uncommitted_tail_is_discarded() {
    let (app, _) = with_responses(vec![
        response(200, b"abc", 6, V1, ""),
        response(200, b"<html>login", 0, "", ""),
        response(206, b"def", 3, V1, "bytes 3-5/6"),
    ]);
    let id = interrupted(&app);
    let prior = app.paths.downloads.join(format!(".axxt-{id}.part"));
    let q = json!({"offline_id":id});
    assert_eq!(
        app.call("offline_resume", q.clone())["error"]["code"],
        "NOT_FILE"
    );
    assert_eq!(fs::read(&prior).unwrap(), b"abc");
    // Simulate a crash after the data write but before the next durable checkpoint.
    fs::write(&prior, b"abcX").unwrap();
    assert_eq!(
        ok(&app, "offline_files", json!({}))["items"][0]["resumable"],
        true
    );
    let result = ok(&app, "offline_resume", q);
    assert_eq!(result["resumed_bytes"], 3);
    assert_eq!(result["sha256"], digest("abcdef"));
    assert_eq!(
        fs::read(result["path"].as_str().unwrap()).unwrap(),
        b"abcdef"
    );
}

#[test]
fn redownloading_a_missing_file_never_reassigns_its_id() {
    let app = Core::demo().unwrap();
    let old = request_download(&app);
    let key = old["data"]["offline_id"].as_str().unwrap();
    let old_name = old["data"]["path"].as_str().unwrap();
    fs::remove_file(old_name).unwrap();
    let current = request_download(&app);
    assert_ne!(current["data"]["offline_id"], key);
    assert_ne!(current["data"]["path"], old_name);
    assert!(app.offline_export(key, false).is_err());
    assert_eq!(
        ok(&app, "offline_files", json!({"filter":"missing"}))["total"],
        1
    );
    let new = current["data"]["offline_id"].as_str().unwrap();
    assert!(app.offline_export(new, false).is_ok());
}

#[test]
fn network_disconnect_before_first_kilobyte_keeps_bytes_and_strong_validator() {
    struct Broken {
        delivered: bool,
    }
    impl Read for Broken {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            if self.delivered {
                return Err(std::io::ErrorKind::ConnectionReset.into());
            }
            self.delivered = true;
            bytes[..2].copy_from_slice(b"AB");
            Ok(2)
        }
    }
    let mut early = response(200, b"", 4, V1, "");
    early.body = Box::new(Broken { delivered: false });
    let (app, _) = with_responses(vec![early, response(206, b"CD", 2, V1, "bytes 2-3/4")]);
    let id = interrupted(&app);
    let r = ok(&app, "offline_resume", json!({"offline_id":id}));
    assert_eq!(r["resumed_bytes"], 2);
    assert_eq!(r["sha256"], digest("ABCD"));
}

#[test]
fn download_budget_rejects_announced_overflow_and_counts_consumed_bytes_on_failure() {
    let (app, wire) = with_responses(vec![
        response(200, b"abcdefghijkl", 12, V1, ""),
        response(200, &vec![0x65; 5000], 0, "", ""),
        response(200, b"abc", 6, V1, ""),
        response(206, b"def", 3, V1, "bytes 3-5/6"),
    ]);
    let core = app.account_core("primary").unwrap();
    let c = Client::connect(&core, false).unwrap();
    let get = |remaining: &mut u64, key: &str| {
        let plan = c
            .http
            .get("https://mooc1.chaoxing.com/coursedata/downloadData");
        c.save_offline_budget(
            plan,
            Source::Course {
                course: "11:21".into(),
                folder: String::new(),
                file_id: key.into(),
            },
            "lecture.txt",
            None,
            false,
            remaining,
        )
    };
    let mut quota = 10;
    assert_eq!(get(&mut quota, "1").unwrap_err().code, "DOWNLOAD_BUDGET");
    assert_eq!(quota, 10);
    assert_eq!(ok(&app, "offline_files", json!({}))["total"], 0);
    let mut quota = 1703;
    let failure = get(&mut quota, "2").unwrap_err();
    assert_eq!(failure.code, "DOWNLOAD_BUDGET");
    assert_eq!(quota, 0);
    assert_eq!(failure.details["bytes"], 1703);
    assert_eq!(get(&mut quota, "3").unwrap_err().code, "DOWNLOAD_BUDGET");
    assert_eq!(wire.exchanges.lock().unwrap().len(), 2);
    let mut quota = 6;
    assert_eq!(get(&mut quota, "3").unwrap_err().code, "INCOMPLETE");
    assert_eq!(quota, 3);
    let res = get(&mut quota, "3").unwrap();
    assert_eq!(res["resumed_bytes"], 3);
    assert_eq!(res["sha256"], digest("abcdef"));
    assert_eq!(quota, 0);
}
