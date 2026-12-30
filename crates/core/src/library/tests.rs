use super::*;

fn call(core: &Core, name: &str, args: Value) -> Value {
    let result = core.call(name, args);
    assert_eq!(result["ok"], true, "{name} {:?}", result["error"]);
    result["data"].clone()
}
fn fail(core: &Core, name: &str, args: Value, code: &str) {
    let result = core.call(name, args);
    assert_eq!(result["ok"], false);
    assert_eq!(result["error"]["code"], code);
}
#[test]
fn public_books_are_anonymous_and_paged() {
    let c = Core::demo().unwrap();
    call(&c, "logout", json!({}));
    let top = call(&c, "library_catalog", json!({}));
    assert_eq!(top["categories"][0]["category"], "10");
    let result = call(&c, "book_search", json!({"query":"色彩"}));
    assert_eq!(result["next_page"], 2);
    assert_eq!(result["items"][0]["matches"][0]["page"], 3);
    let page = call(&c, "book_search", json!({"query":"色彩","page":2}));
    assert!(page["next_page"].is_null());
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    let info = call(
        &c,
        "book_detail",
        json!({"book_id":top["items"][0]["book_id"]}),
    );
    let trial = call(
        &c,
        "book_trial",
        json!({"book_id":info["book_id"],"revision":info["revision"]}),
    );
    assert_eq!(trial["trial"]["pages"], 8);
    assert!(trial["reader_link"].is_null());
    assert!(!trial.to_string().contains("never-return-reader-frame"));
    fail(&c, "bookshelf", json!({}), "LOGIN_REQUIRED");
}

#[test]
fn public_links_are_bound_to_the_edition_and_host() {
    let id = "8".repeat(41);
    let page = |href: &str| {
        Html::parse_document(&format!(
            r#"
        <div class=box_title><h1>虚构书名</h1></div><div class=bokts_list>
        <ul class=text01><li><span>作者：</span>示例作者</li></ul></div>
        <div class=coll_top><a class=shidu href="{href}">试读10页</a></div>"#
        ))
    };
    assert!(detail(&page(&format!("/ebook/read_{id}.html")), &id).is_ok());
    for href in [
        "https://other.invalid/x",
        "/ebook/read_mismatch.html",
        "javascript:alert(1)",
    ] {
        assert!(detail(&page(href), &id).is_err());
    }
    let frame = |host: &str| {
        Html::parse_document(&format!(
            r#"<div class=breadMap><h1>
        <a href="/ebook/detail_{id}.html" title="虚构书名"></a></h1></div>
        <div id=preIfr><iframe id=ifr src="https://{host}/n/readsvr/book/chaoxing/example/"></iframe></div>"#
        ))
    };
    for host in [
        "readsvr.sslibrary.com.evil.invalid",
        "user@readsvr.sslibrary.com",
        "readsvr.sslibrary.com:1234",
    ] {
        assert!(reader(&frame(host), &id, "虚构书名").is_err());
    }
    assert!(reader(&frame("readsvr.sslibrary.com"), &id, "另一种版本").is_err());
}

#[test]
fn no_result_is_explicit_and_suggestions_are_not_hits() {
    let c = Core::demo().unwrap();
    for args in [
        json!({}),
        json!({"query":"../x"}),
        json!({"category":"10?x"}),
        json!({"query":"token=private"}),
        json!({"query":"色彩","page":201}),
        json!({"query":"色彩","field":"raw"}),
        json!({"query":"色彩","url":"https://other.invalid"}),
    ] {
        fail(&c, "book_search", args, "INVALID_INPUT");
    }
    for s in [
        "1",
        "../x",
        "book.chaoxing.com",
        "https://other.invalid",
        "8%2f",
    ] {
        fail(&c, "book_detail", json!({"book_id":s}), "INVALID_BOOK");
    }
    let args = json!({"query":"未收录"});
    assert_eq!(call(&c, "book_search", args.clone())["total"], 0);
    let q = serde_json::from_value::<BookSearch>(args).unwrap();
    let html = r#"<dl class="soty"><dt>没有找到与“<span>未收录</span>”相关的图书</dt></dl>
        <div class=soty_list>推荐甲</div>"#;
    assert_eq!(
        search(&Html::parse_document(html), &q).unwrap()["items"],
        json!([])
    );
    assert!(search(&Html::parse_document("<html>临时维护</html>"), &q).is_err());
    let category = call(&c, "book_search", json!({"category":"09"}));
    assert_eq!(category["items"][0]["title"], "湖畔短篇集");
    let author = call(
        &c,
        "book_search",
        json!({"query":"周宁","field":"author","published_first":true}),
    );
    assert_eq!(author["items"][0]["title"], "色彩写生笔记");
    let id = &call(&c, "library_catalog", json!({}))["items"][1]["book_id"];
    let info = call(&c, "book_detail", json!({"book_id":id}));
    assert!(info["trial"].is_null());
    fail(
        &c,
        "book_trial",
        json!({"book_id":id,"revision":info["revision"]}),
        "NO_TRIAL",
    );
    fail(
        &c,
        "book_trial",
        json!({"book_id":id,"revision":"outdated"}),
        "STALE",
    );
}

#[test]
fn local_pages_notes_and_removal_use_current_owner_and_revision() {
    let c = Core::demo().unwrap();
    let book = &call(&c, "book_search", json!({"query":"色彩"}))["items"][0];
    let id = &book["book_id"];
    let details = call(&c, "book_detail", json!({"book_id":id}));
    fail(
        &c,
        "save_book",
        json!({"book_id":id,"revision":"old"}),
        "STALE",
    );
    let args = json!({"book_id":id,"revision":details["revision"]});
    let saved = call(&c, "save_book", args.clone());
    fail(&c, "save_book", args, "DUPLICATE");
    assert_eq!(
        call(&c, "bookshelf", json!({"account_id":"demo2"}))["items"],
        json!([])
    );
    let rev = &saved["book"]["revision"];
    let make = |r: &Value, action: &str, page: u32| json!({"book_id":id,"revision":r,"action":action,"page":page});
    fail(&c, "book_update", make(rev, "progress", 181), "BAD_PAGE");
    fail(&c, "book_update", make(rev, "bookmark", 0), "BAD_PAGE");
    let mut mark = make(rev, "bookmark", 6);
    mark["note"] = json!("cookie=private");
    fail(&c, "book_update", mark.clone(), "INVALID_TEXT");
    mark["note"] = json!("光线方向");
    let x = call(&c, "book_update", mark);
    assert!(x["book"]["page"].is_null());
    assert_eq!(
        call(&c, "bookshelf", json!({"query":"光线"}))["items"][0]["book_id"],
        *id
    );
    fail(&c, "book_update", make(rev, "remove", 0), "STALE");
    let y = call(
        &c,
        "book_update",
        make(&x["book"]["revision"], "progress", 19),
    );
    let z = call(
        &c,
        "book_update",
        make(&y["book"]["revision"], "unbookmark", 6),
    );
    assert_eq!(z["book"]["bookmarks"], json!([]));
    assert_eq!(call(&c, "bookshelf", json!({}))["history"][0]["page"], 19);
    call(&c, "logout", json!({}));
    call(&c, "login_qr", json!({}));
    assert_eq!(call(&c, "bookshelf", json!({}))["items"][0]["page"], 19);
    call(&c, "book_update", make(&z["book"]["revision"], "remove", 0));
    assert_eq!(call(&c, "bookshelf", json!({}))["history"], json!([]));
    assert!(!c.paths.root().join("library.json").exists());
}

#[test]
fn loan_log_never_claims_to_renew_or_return_a_physical_copy() {
    let c = Core::demo().unwrap();
    let input =
        |d: &str| json!({"action":"add","title":"示例馆藏","library":"城北分馆","due_date":d});
    fail(&c, "library_loan", input("2025-02-29"), "BAD_DATE");
    let today = crate::schedule::beijing().date();
    let d = today.to_string();
    let loan = call(&c, "library_loan", input(&d));
    assert_eq!(loan["local_only"], true);
    fail(&c, "library_loan", input(&d), "DUPLICATE");
    let read = || call(&c, "bookshelf", json!({}))["loans"][0].clone();
    let item = read();
    assert_eq!(item["days_left"], 0);
    let op = |item: &Value, s: &str| json!({"action":s,"loan_id":item["loan_id"],"revision":item["revision"]});
    let mut adjust = op(&item, "adjust");
    adjust["due_date"] = json!(today.previous_day().unwrap().to_string());
    call(&c, "library_loan", adjust);
    assert_eq!(read()["days_left"], -1);
    fail(&c, "library_loan", op(&item, "remove"), "STALE");
    call(&c, "library_loan", op(&read(), "returned"));
    assert!(read()["returned_at"].is_number());
    assert!(read()["days_left"].is_null());
    call(&c, "library_loan", op(&read(), "remove"));
    assert!(read().is_null());
    assert!(!c.paths.root().join("library.json").exists());
}

#[test]
fn lectures_filter_only_the_requested_homepage_panel() {
    let c = Core::demo().unwrap();
    let daily = call(&c, "library_lectures", json!({"query":"周宁"}));
    assert_eq!(daily["coverage"], "homepage");
    assert_eq!(daily["listed"], 2);
    assert_eq!(daily["matched"], 1);
    let row = &daily["items"][0];
    assert_eq!(row["can_check_entry"], true);
    assert!(row.get("scard").is_none());
    let args = json!({"sid":row["id"],"revision":row["revision"]});
    let entry = call(&c, "lecture_entry", args);
    assert!(entry.get("scard").is_none());
    assert!(!entry.to_string().contains("forbidden-internal-media-id"));
    assert_eq!(entry["duration"], "29 分钟");
    fail(
        &c,
        "lecture_entry",
        json!({"sid":row["id"],"revision":"old"}),
        "STALE",
    );
    fail(
        &c,
        "lecture_entry",
        json!({"sid":"3000000002","revision":"old"}),
        "LECTURE_RESTRICTED",
    );
    fail(
        &c,
        "lecture_entry",
        json!({"sid":"3000000001&d=x","revision":"old"}),
        "INVALID_INPUT",
    );
    fail(
        &c,
        "lecture_entry",
        json!({"sid":"3000000001","revision":"old","scard":"wrong"}),
        "INVALID_INPUT",
    );
    for channel in ["classics", "highlights", "capsules", "topics"] {
        let row = &call(&c, "library_lectures", json!({"channel":channel}))["items"][0];
        assert_eq!(row["can_check_entry"], false);
        assert!(row.get("revision").is_none());
    }
}

#[test]
fn lecture_metadata_must_match_the_free_item() {
    use super::lectures::{listings, player};
    let data = json!({"success":true,"data":{"pastLectureList":[{"sid":3000000001_i64,"rsname":"讲座甲","scard":"c".repeat(32),"free":1}]}});
    let item = listings(LectureChannel::Daily, data).unwrap().remove(0);
    for (sid, name, free) in [
        (3000000001_i64, "讲座甲", 0),
        (3000000002_i64, "讲座甲", 1),
        (3000000001_i64, "另一讲座", 1),
    ] {
        let info = json!({"sid":sid,"vname":name,"free":free,"scard":"c".repeat(32)});
        let html = format!("<script>\nvideoInfo: {info},\n</script>");
        assert_eq!(player(&item, &html).unwrap_err().code, "LECTURE_CHANGED");
    }
    assert!(player(&item, "<script>\nvideoInfo: getHidden(),\n</script>").is_err());
}
