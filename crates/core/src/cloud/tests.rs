use super::*;
use crate::Core;
fn call(app: &Core, name: &str, args: Value) -> Value {
    let r = app.call(name, args);
    assert_eq!(r["ok"], true, "{name} {r}");
    r["data"].clone()
}
#[test]
fn personal_drive_paths_and_search() {
    let app = Core::demo().unwrap();
    let root = call(&app, "drive", json!({}));
    assert_eq!(root["folder"], "5");
    assert_eq!(root["complete"], true);
    let found = call(&app, "drive_search", json!({"query":"练习"}));
    assert_eq!(found["items"].as_array().unwrap().len(), 2);
    assert_eq!(found["complete"], true);
    assert_eq!(found["items"][1]["folder"], "5/93");
}

use crate::net::{Stream, Wire};
use reqwest::blocking::Request;
use std::{
    io::Cursor,
    sync::{Arc, atomic::Ordering::SeqCst},
};

fn item(app: &Core, folder: &str, name: &str) -> Value {
    let list = if folder == "trash" {
        call(app, "drive_trash", json!({}))
    } else {
        call(app, "drive", json!({"folder":folder}))
    };
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("expected {name} in {list}"))
        .clone()
}
fn select(row: &Value, mut args: Value) -> Value {
    args["file_id"] = row["id"].clone();
    args["revision"] = row["revision"].clone();
    if !row["folder"].is_null() {
        args["folder"] = row["folder"].clone();
    }
    args
}
fn proof(p: &Value) -> Value {
    json!({"ticket":p["ticket"],"target":p["target"]})
}
fn commit(c: &Core, name: &str, args: Value) -> Value {
    let plan = call(c, name, args);
    assert_eq!(plan["state"], "preview");
    let result = call(c, "confirm", proof(&plan));
    assert_eq!(result["verified"], true, "{name} {result}");
    assert_eq!(result["state"], "verified");
    assert_eq!(
        c.call("confirm", proof(&plan))["error"]["code"],
        "NOT_PENDING"
    );
    result
}
fn code(c: &Core, name: &str, args: Value) -> String {
    let result = c.call(name, args);
    assert_eq!(result["ok"], false, "{name}: {result}");
    string(&result["error"]["code"])
}

#[test]
fn upload_download_move_rename_pin_stage_and_share_round_trip() {
    let (c, wire) = Core::simulated().unwrap();
    let name = "色彩 + 文字.txt";
    let data = "a\nb = 合成示例\n".as_bytes();
    c.stage_bytes(name, data).unwrap();
    let created = commit(&c, "prepare_drive_mkdir", json!({"name":"作品"}));
    let dest = item(&c, "", "作品");
    assert_eq!(dest["id"], created["file_id"]);
    let upload = commit(
        &c,
        "prepare_drive_upload",
        json!({"file":name,"folder":dest["open_folder"]}),
    );
    let row = item(&c, dest["open_folder"].as_str().unwrap(), name);
    assert_eq!(upload["file_id"], row["id"]);
    let staged = call(
        &c,
        "drive_stage",
        json!({"folder":row["folder"],"file_id":row["id"]}),
    );
    assert_eq!(staged["uploaded"], false);
    assert_ne!(staged["name"], name);
    assert_eq!(staged["sha256"], digest(data));
    assert!(staged["path"].is_null());
    assert_eq!(
        call(&c, "inbox", json!({}))["files"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    commit(
        &c,
        "prepare_drive_move",
        select(&row, json!({"destination":"5/93/95"})),
    );
    let row = item(&c, "95", name);
    commit(
        &c,
        "prepare_drive_rename",
        select(&row, json!({"new_name":"展示说明.txt"})),
    );
    let row = item(&c, "5/93/95", "展示说明.txt");
    commit(
        &c,
        "prepare_drive_pin",
        select(&row, json!({"pinned":true})),
    );
    let row = item(&c, "5/93/95", "展示说明.txt");
    assert_eq!(row["pinned"], true);
    commit(
        &c,
        "prepare_drive_pin",
        select(&row, json!({"pinned":false})),
    );
    let row = item(&c, "5/93/95", "展示说明.txt");
    assert_eq!(row["pinned"], false);
    let res = commit(
        &c,
        "prepare_drive_share",
        select(&row, json!({"confirm_name":row["name"]})),
    );
    assert!(
        res["share_link"]
            .as_str()
            .unwrap()
            .starts_with("https://pan-yz.cldisk.com/share/info/")
    );
    assert_eq!(wire.writes.load(SeqCst), 7);
    let history = call(&c, "actions", json!({})).to_string();
    assert!(!history.contains("share/info"));
    for text in [
        history,
        res.to_string(),
        row.to_string(),
        call(&c, "drive", json!({})).to_string(),
    ] {
        for secret in [
            "_token",
            "signature",
            "encrypted_id",
            "object_id",
            "puid",
            "opaque-",
            "offline-drive-",
            "class-photo",
            "offline-upload",
            "offline-list",
        ] {
            assert!(!text.contains(secret), "{secret}");
        }
    }
}

#[test]
fn trash_restore_purge_and_permanent_delete_guard() {
    let app = Core::demo().unwrap();
    let row = item(&app, "", "练习.txt");
    commit(&app, "prepare_drive_trash", select(&row, json!({})));
    let back = item(&app, "trash", "练习.txt");
    assert_ne!(back["revision"], row["revision"]);
    let mut wrong = select(&back, json!({}));
    wrong["revision"] = row["revision"].clone();
    assert_eq!(code(&app, "prepare_drive_restore", wrong), "DRIVE_CHANGED");
    commit(&app, "prepare_drive_restore", select(&back, json!({})));
    let row = item(&app, "", "练习.txt");
    commit(&app, "prepare_drive_trash", select(&row, json!({})));
    let target = item(&app, "trash", "练习.txt");
    assert_eq!(
        code(
            &app,
            "prepare_drive_purge",
            select(&target, json!({"confirm_name":"练习"}))
        ),
        "NAME_MISMATCH"
    );
    commit(
        &app,
        "prepare_drive_purge",
        select(&target, json!({"confirm_name":target["name"]})),
    );
    assert_eq!(call(&app, "drive_trash", json!({}))["items"], json!([]));
    let dir = item(&app, "", "课程笔记");
    commit(&app, "prepare_drive_trash", select(&dir, json!({})));
    let dir = item(&app, "trash", "课程笔记");
    assert_eq!(
        code(
            &app,
            "prepare_drive_purge",
            select(&dir, json!({"confirm_name":"课程笔记"}))
        ),
        "FOLDER_CONTENTS_UNKNOWN"
    );
    commit(&app, "prepare_drive_restore", select(&dir, json!({})));
    assert_eq!(item(&app, "5/93", "色彩练习.txt")["id"], "94");
}

#[test]
fn source_or_subtree_changes_invalidate_a_preview_before_the_write() {
    let (app, w) = Core::simulated().unwrap();
    let a = app.stage_bytes("报告.txt", b"abc").unwrap();
    let plan = call(&app, "prepare_drive_upload", json!({"file":"报告.txt"}));
    assert_eq!(plan["preview"]["sha256"], digest(b"abc"));
    std::fs::write(a["path"].as_str().unwrap(), b"def").unwrap();
    assert_eq!(code(&app, "confirm", proof(&plan)), "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
    let old = item(&app, "", "课程笔记");
    let trash = call(&app, "prepare_drive_trash", select(&old, json!({})));
    assert_eq!(trash["preview"]["descendants"], 2);
    commit(
        &app,
        "prepare_drive_mkdir",
        json!({"folder":"5/93/95","name":"新内容"}),
    );
    assert_eq!(code(&app, "confirm", proof(&trash)), "STALE");
    assert_eq!(w.writes.load(SeqCst), 1);
    let existing = item(&app, "", "练习.txt");
    let rename = call(
        &app,
        "prepare_drive_rename",
        select(&existing, json!({"new_name":"更新.txt"})),
    );
    commit(&app, "prepare_drive_mkdir", json!({"name":"更新.txt"}));
    assert_eq!(code(&app, "confirm", proof(&rename)), "STALE");
    assert_eq!(w.writes.load(SeqCst), 2);
}

#[test]
fn locked_owner_wrong_selector_and_unsafe_targets_do_not_mutate() {
    let (app, w) = Core::simulated().unwrap();
    let dir = item(&app, "", "课程笔记");
    let file = item(&app, "", "练习.txt");
    assert_eq!(
        code(
            &app,
            "prepare_drive_move",
            select(&dir, json!({"destination":"5/93/95"}))
        ),
        "INVALID_DESTINATION"
    );
    assert_eq!(
        code(
            &app,
            "prepare_drive_move",
            select(&dir, json!({"destination":"5"}))
        ),
        "INVALID_DESTINATION"
    );
    assert_eq!(
        code(
            &app,
            "prepare_drive_rename",
            select(&file, json!({"new_name":"../x"}))
        ),
        "BAD_NAME"
    );
    assert_eq!(
        code(
            &app,
            "prepare_drive_rename",
            select(&file, json!({"new_name":"课程笔记"}))
        ),
        "NAME_CONFLICT"
    );
    assert_eq!(
        code(&app, "prepare_drive_upload", json!({"file":"../abc.txt"})),
        "BAD_NAME"
    );
    assert_eq!(
        code(
            &app,
            "prepare_drive_share",
            select(&file, json!({"confirm_name":"错名"}))
        ),
        "NAME_MISMATCH"
    );
    assert_eq!(
        code(
            &app,
            "prepare_drive_share",
            select(&dir, json!({"confirm_name":dir["name"]}))
        ),
        "SHARE_RESTRICTED"
    );
    assert_eq!(
        code(
            &app,
            "prepare_drive_trash",
            select(&file, json!({"account_id":"demo2"}))
        ),
        "DRIVE_CHANGED"
    );
    let pending = call(&app, "prepare_drive_trash", select(&file, json!({})));
    let mut cross = proof(&pending);
    cross["account_id"] = json!("demo2");
    assert_eq!(code(&app, "confirm", cross), "UNKNOWN_TICKET");
    assert_eq!(w.writes.load(SeqCst), 0);
    assert_eq!(item(&app, "", "练习.txt")["id"], "91");
    call(&app, "cancel", json!({"ticket":pending["ticket"]}));
}

#[test]
fn uncertain_write_never_replays_and_uses_a_fresh_result_for_readback() {
    let (app, w) = Core::simulated().unwrap();
    let args = json!({"name":"待核对目录"});
    let preview = call(&app, "prepare_drive_mkdir", args.clone());
    w.unconfirmed.store(true, SeqCst);
    assert_eq!(code(&app, "confirm", proof(&preview)), "UNCERTAIN");
    assert_eq!(code(&app, "confirm", proof(&preview)), "NOT_PENDING");
    assert_eq!(code(&app, "prepare_drive_mkdir", args), "CHECK_PREVIOUS");
    assert_eq!(w.writes.load(SeqCst), 1);
    w.unconfirmed.store(false, SeqCst);
    w.timeout.store(true, SeqCst);
    let preview = call(&app, "prepare_drive_mkdir", json!({"name":"超时目录"}));
    assert_eq!(code(&app, "confirm", proof(&preview)), "UNCERTAIN");
    assert_eq!(w.writes.load(SeqCst), 2);
    assert_eq!(item(&app, "", "超时目录")["kind"], "folder");
}

struct Override {
    base: Arc<dyn Wire>,
    path: &'static str,
    reply: Vec<u8>,
}
impl Wire for Override {
    fn exchange(&self, req: Request) -> Result<Stream> {
        if req.url().path() != self.path {
            return self.base.exchange(req);
        }
        Ok(Stream {
            status: 200,
            headers: Default::default(),
            body: Box::new(Cursor::new(self.reply.clone())),
        })
    }
}
fn replace(app: &Core, path: &'static str, body: impl Into<Vec<u8>>) -> Core {
    Core {
        paths: app.paths.clone(),
        fixture: Some(Arc::new(Override {
            base: app.fixture.clone().unwrap(),
            path,
            reply: body.into(),
        })),
    }
}

#[test]
fn malformed_lists_foreign_owners_stale_versions_and_permission_flags_fail_closed() {
    let (c, w) = Core::simulated().unwrap();
    let x = json!({"id":"18446744073709551612","name":"课件.pdf","isfile":true,"filesize":"107"});
    let conflict = replace(
        &c,
        "/pcuserpan/index",
        r#"const rootdir="5";const encstr="a";const currentPuid="102";"#,
    );
    assert_eq!(code(&conflict, "drive", json!({})), "ACCOUNT_CHANGED");
    for (row, expected) in [
        (json!({"list":[x,x],"totalCount":2}), "INCOMPLETE_LIST"),
        (
            json!({"list":[{"id":"6","name":"x"}],"totalCount":1}),
            "INCOMPLETE_LIST",
        ),
        (
            json!({"list":[{"id":"6","name":"x","isfile":true,"puid":"999"}]}),
            "ACCOUNT_CHANGED",
        ),
        (json!({"success":false,"list":[]}), "CLOUD_LIST"),
        (json!({"bad":false}), "INCOMPLETE_LIST"),
    ] {
        let original = replace(&c, "/opt/listres", row.to_string());
        assert_eq!(code(&original, "drive", json!({})), expected);
    }
    let mut row = x.clone();
    row["disableOpt"] = json!(true);
    let locked = replace(
        &c,
        "/opt/listres",
        json!({"list":[row],"totalCount":1}).to_string(),
    );
    let blocked = item(&locked, "", "课件.pdf");
    assert_eq!(blocked["id"], "18446744073709551612");
    assert_eq!(
        code(&locked, "prepare_drive_trash", select(&blocked, json!({}))),
        "CLOUD_RESTRICTED"
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn upload_checks_real_name_flow_and_exact_signed_destination_before_sending() {
    let (app, w) = Core::simulated().unwrap();
    app.stage_bytes("演示资料.txt", b"synthetic file").unwrap();
    let args = json!({"file":"演示资料.txt"});
    for (path, response) in [
        (
            "/pcuserpan/checkUserCertifyAndUnit",
            json!({"result":false,"newCode":200020}),
        ),
        (
            "/opt/getLimitFlow",
            json!({"uploadFlag":false,"filesize":1_000}),
        ),
        ("/opt/getLimitFlow", json!({"uploadFlag":true,"filesize":2})),
    ] {
        let blocked = replace(&app, path, response.to_string());
        assert!(!code(&blocked, "prepare_drive_upload", args.clone()).is_empty());
    }
    for url in [
        "https://other.invalid/v2/pcuserpanUpload/uploadUserFile?puid=101&fldid=5&signature=test",
        "https://i.chaoxing.com/v2/pcuserpanUpload/uploadUserFile?puid=101&fldid=5&signature=test",
        "/opt/delres?puid=101&fldid=5&signature=test",
        "/v2/pcuserpanUpload/uploadUserFile?puid=101&fldid=5&fldid=93&signature=test",
        "/v2/pcuserpanUpload/uploadUserFile?puid=102&fldid=5&signature=test",
        "/v2/pcuserpanUpload/uploadUserFile?puid=101&fldid=93&signature=test",
        "/v2/pcuserpanUpload/uploadUserFile?puid=101&fldid=5",
    ] {
        let p = call(&app, "prepare_drive_upload", args.clone());
        let guarded = replace(
            &app,
            "/pcuserpanUpload/generateUploadUrl",
            json!({"result":true,"uploadUrl":url}).to_string(),
        );
        assert_eq!(code(&guarded, "confirm", proof(&p)), "STALE");
    }
    assert_eq!(w.writes.load(SeqCst), 0);
}

struct Pages {
    base: Arc<dyn Wire>,
    pages: Vec<Value>,
}
impl Wire for Pages {
    fn exchange(&self, req: Request) -> Result<Stream> {
        if req.url().path() != "/opt/listres" {
            return self.base.exchange(req);
        }
        let index = dom::param(req.url(), "page")?
            .unwrap()
            .parse::<usize>()
            .unwrap()
            - 1;
        let reply = &self.pages[index];
        Ok(Stream {
            status: 200,
            headers: Default::default(),
            body: Box::new(Cursor::new(reply.to_string().into_bytes())),
        })
    }
}
fn paged(app: &Core, pages: Vec<Value>) -> Core {
    Core {
        paths: app.paths.clone(),
        fixture: Some(Arc::new(Pages {
            base: app.fixture.clone().unwrap(),
            pages,
        })),
    }
}
#[test]
fn pages_require_consistent_totals_and_distinguish_truncated_or_empty_searches() {
    let (c, w) = Core::simulated().unwrap();
    let page = |start: u64, n: u64, total: u64| {
        json!({
        "totalCount":total,"list":(start..start+n).map(|id|json!({
            "id":id.to_string(),"name":format!("作品-{id}.pdf"),"isfile":true,"filesize":99,"parentId":"5","puid":"101","encryptedId":"fixture"
        })).collect::<Vec<_>>()})
    };
    let many = paged(
        &c,
        vec![
            page(1000, 100, 205),
            page(1100, 100, 205),
            page(1200, 5, 205),
        ],
    );
    let full = call(&many, "drive", json!({}));
    assert_eq!(full["complete"], true);
    assert_eq!(full["items"].as_array().unwrap().len(), 205);
    let limited = call(&many, "drive_search", json!({"query":"PDF"}));
    assert_eq!(limited["items"].as_array().unwrap().len(), 200);
    assert_eq!(limited["truncated"], true);
    assert_eq!(limited["complete"], false);
    let partial = paged(&c, vec![page(100, 1, 2), page(101, 0, 2)]);
    let first = call(&partial, "drive", json!({}));
    assert_eq!(first["complete"], false);
    assert_eq!(
        code(&partial, "prepare_drive_mkdir", json!({"name":"资料夹"})),
        "INCOMPLETE_LIST"
    );
    let shifted = paged(&c, vec![page(100, 1, 3), page(101, 1, 2)]);
    assert_eq!(code(&shifted, "drive", json!({})), "INCOMPLETE_LIST");
    let repeated = paged(&c, vec![page(100, 1, 2), page(100, 1, 2)]);
    assert_eq!(code(&repeated, "drive", json!({})), "INCOMPLETE_LIST");
    let empty = paged(&c, vec![page(100, 0, 0)]);
    let verified = call(&empty, "drive", json!({}));
    assert_eq!(verified["items"], json!([]));
    assert_eq!(verified["complete"], true);
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn auth_failures_never_look_like_an_empty_drive_or_expose_response_bodies() {
    let (c, w) = Core::simulated().unwrap();
    for (path, body, tool, expected) in [
        (
            "/pcuserpan/index",
            "<html>synthetic-private</html>",
            "drive",
            "CLOUD_INDEX",
        ),
        (
            "/recycle",
            r#"{"success":false,"msg":"synthetic-private"}"#,
            "drive_trash",
            "CLOUD_LIST",
        ),
        (
            "/pcuserpan/getCapacityInfo",
            "<html>synthetic-private</html>",
            "drive_quota",
            "QUOTA_UNKNOWN",
        ),
        (
            "/opt/listres",
            "<html>synthetic-private</html>",
            "drive",
            "INCOMPLETE_LIST",
        ),
    ] {
        let app = replace(&c, path, body);
        let response = app.call(tool, json!({}));
        assert_eq!(response["error"]["code"], expected);
        assert!(!response.to_string().contains("synthetic-private"));
        assert!(response["data"].is_null());
    }
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn ambiguous_or_missing_receipts_and_stale_local_copies_are_never_confirmed() {
    let (app, w) = Core::simulated().unwrap();
    let initial = item(&app, "", "练习.txt");
    let old = select(&initial, json!({}));
    commit(
        &app,
        "prepare_drive_rename",
        select(&initial, json!({"new_name":"更新练习.txt"})),
    );
    assert_eq!(code(&app, "drive_stage", old), "DRIVE_CHANGED");
    assert!(
        call(&app, "inbox", json!({}))["files"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let stub = replace(
        &app,
        "/opt/newRootfolder",
        r#"{"success":true,"result":false,"msg":"untrusted private"}"#,
    );
    let preview = call(&stub, "prepare_drive_mkdir", json!({"name":"未核实"}));
    let result = stub.call("confirm", proof(&preview));
    assert_eq!(result["error"]["code"], "UNCERTAIN");
    assert!(!result.to_string().contains("untrusted private"));
    let row = item(&app, "", "更新练习.txt");
    let link = call(
        &app,
        "prepare_drive_share",
        select(&row, json!({"confirm_name":row["name"]})),
    );
    let outside=replace(&app,"/share/create",json!({"result":true,"data":{"weburl":"https://example.invalid/never-opened","name":"更新练习.txt","type":"SHARE_NORMAL","begin":now()*1000,"end":now()*1000+86_400_000}}).to_string());
    let denied = outside.call("confirm", proof(&link));
    assert_eq!(denied["error"]["code"], "UNCERTAIN");
    assert!(!denied.to_string().contains("example.invalid"));
    assert_eq!(w.writes.load(SeqCst), 1);
}

#[test]
fn same_site_prefix_is_local_and_capacity_exposes_only_formatted_labels() {
    assert_eq!(visit_prefix(r#"const visitPrefix = "";"#).unwrap(), "");
    assert_eq!(
        visit_prefix(r#"const visitPrefix = "school-1/v2/";"#).unwrap(),
        "school-1/v2/"
    );
    for invalid in [
        "../opt",
        "//foreign.invalid",
        "https://another.invalid",
        "/%2f/",
        "api#fragment",
        "/x?q=1",
    ] {
        assert!(visit_prefix(&format!("const visitPrefix = '{invalid}';")).is_err());
    }
    let (app, w) = Core::simulated().unwrap();
    let result = call(&app, "drive_quota", json!({}));
    assert_eq!(result["total"], "1 GB");
    assert!(result["used"].as_str().unwrap().ends_with(" B"));
    let body = json!({"usedTotalFileSizeFormatStr":"1.6 GB", "maxCapacityFormatStr":"100GB","raw":"private-metadata"});
    let app = replace(&app, "/pcuserpan/getCapacityInfo", body.to_string());
    assert_eq!(
        call(&app, "drive_quota", json!({})),
        json!({"used":"1.6 GB","total":"100GB"})
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}
