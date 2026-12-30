use super::*;
use std::{io::Cursor, sync::atomic::Ordering::SeqCst};
const SIGN: &str = "SIGNIN:aid=53&enc=testvalue";
const JOIN: &str = "https://mooc1.chaoxing.com/addcourse/pcqrcodemiddleview?inviteCode=24681357";
const LIVE: &str = "https://zhibo.chaoxing.com/80000001";
const COURSE: &str =
    "https://mooc1.chaoxing.com/visit/stucoursemiddle?courseid=11&clazzid=21&cpi=300&enc=untrusted";
const PAIR: &str =
    "axxt://pair?url=https%3A%2F%2F192.168.10.9%3A6987&key=private-key&cert=private-cert";
fn good(c: &Core, tool: &str, v: Value) -> Value {
    let out = c.call(tool, v);
    assert_eq!(out["ok"], true, "{tool} {out}");
    out["data"].clone()
}
fn safe(v: &Value) {
    let out = v.to_string();
    for marker in [
        "https://",
        "SIGNIN:",
        "24681357",
        "testvalue",
        "untrusted",
        "80000001",
        "private-key",
        "private-cert",
        "192.168.10.9",
    ] {
        assert!(!out.contains(marker), "unexpected private field");
    }
}
fn image(payload: &str, count: u32) -> Vec<u8> {
    let qr = qrcode::QrCode::new(payload).unwrap();
    let side = qr.width() + 8;
    let w = side as u32 * 8;
    let pixels = image::GrayImage::from_fn(w * count, w, |x, y| {
        let i = (x as usize / 8) % side;
        let j = y as usize / 8;
        let in_code = (4..side - 4).contains(&i) && (4..side - 4).contains(&j);
        image::Luma([if in_code && qr[(i - 4, j - 4)] == qrcode::Color::Dark {
            0
        } else {
            255
        }])
    });
    let mut bytes = Cursor::new(vec![]);
    pixels
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}
#[test]
fn scan_classifies_without_a_session_or_wire_and_never_echoes_secrets() {
    let temp = tempfile::tempdir().unwrap();
    let core =
        Core::new(crate::Paths::new(temp.path().join("app"), temp.path().join("files")).unwrap());
    let book = format!("https://book.chaoxing.com/ebook/detail_8{:040x}.html", 1);
    for (raw, kind) in [
        (SIGN, "checkin"),
        (JOIN, "invitation"),
        (
            "https://mooc1.chaoxing.com/addcourse/pcqrcodemiddleview?inviteCode=24681357&enc=private-key&checkEnc=1",
            "protected_invitation",
        ),
        ("24681357", "invitation_candidate"),
        (PAIR, "pair"),
        (LIVE, "live"),
        (COURSE, "course"),
        (&book, "book"),
        (
            "https://passport2.chaoxing.com/login?uuid=private-key",
            "login",
        ),
        (
            "https://pan-yz.cldisk.com/download/downloadFileV2?encryptedId=private-key",
            "drive",
        ),
        ("https://untrusted.example/?enc=private-key", "unknown"),
        (
            "https://mobilelearn.chaoxing.com/widget/sign/e?id=53&enc=testvalue",
            "checkin",
        ),
        (
            "https://mobilelearn.chaoxing.com.evil.invalid/widget/sign/e?id=53&enc=testvalue",
            "unknown",
        ),
    ] {
        let found = good(&core, "scan", json!({"text":raw}));
        assert_eq!(found["kind"], kind);
        assert_eq!(found["network_requested"], false);
        assert!(found["scan_ref"].is_null());
        safe(&found);
    }
    for input in [
        json!({}),
        json!({"text":SIGN,"qr_file":"a.png"}),
        json!({"qr_file":"../x.png"}),
        json!({"text":format!("{SIGN}&activeId=55")}),
        json!({"text":format!("{JOIN}&inviteCode=0000")}),
        json!({"text":format!("{COURSE}&classid=22")}),
        json!({"text":"SIGNIN:aid=53&enc="}),
    ] {
        let r = core.call("scan", input);
        assert_eq!(r["ok"], false);
        safe(&r);
    }
}
#[test]
fn matches_only_existing_student_activities_without_opening_or_writing() {
    let (c, wire) = Core::simulated().unwrap();
    for (raw, kind, aid) in [
        (SIGN, "checkin", "53"),
        (LIVE, "live", "8701"),
        (COURSE, "course", ""),
    ] {
        let r = good(&c, "scan_matches", json!({"text":raw,"limit":1}));
        assert_eq!(r["view"], kind);
        assert_eq!(r["items"][0]["course"]["key"], "11:21", "{r}");
        if !aid.is_empty() {
            assert_eq!(r["items"][0]["id"], aid);
        }
        safe(&r);
    }
    let r = good(
        &c,
        "scan_matches",
        json!({"text":"SIGNIN:aid=50&enc=testvalue","course":"11:21"}),
    );
    assert_eq!(r["items"], json!([]));
    let r = good(
        &c,
        "scan_matches",
        json!({"text":format!("{SIGN}&courseId=12&classId=22")}),
    );
    assert_eq!(r["items"], json!([]));
    assert_eq!(
        c.call("scan_matches", json!({"text":format!("{SIGN}&uid=999")}))["error"]["code"],
        "ACCOUNT_CHANGED"
    );
    assert_eq!(c.call("scan_matches", json!({"text":PAIR}))["ok"], false);
    assert_eq!(wire.writes.load(SeqCst), 0);
}

#[test]
fn canonical_lesson_shares_need_a_separate_user_preview() {
    let (c, w) = Core::simulated().unwrap();
    let short = good(&c, "scan", json!({"text":"PA19"}));
    assert_eq!(short["sync_candidate"], true);
    assert_eq!(short["kind"], "invitation_candidate");
    let protected = format!("{JOIN}&enc=private-key&checkEnc=1");
    assert_eq!(
        c.call("scan_invitation", json!({"text":protected}))["ok"],
        false
    );
    for raw in [
        LIVE,
        "https://x.chaoxing.com/PA19",
        "https://appswh.chaoxing.com/vclass/page/view/room_9",
    ] {
        let scan = good(&c, "scan", json!({"text":raw}));
        assert_eq!(scan["kind"], "live");
        let preview = good(&c, "prepare_scan_lesson", json!({"text":raw}));
        safe(&preview);
        assert_eq!(preview["action"], "liveclass");
        assert!(!preview.to_string().contains("PA19"));
        assert!(!preview.to_string().contains("room_9"));
        good(&c, "cancel", json!({"ticket":preview["ticket"]}));
    }
    for raw in [
        SIGN,
        JOIN,
        "https://x.chaoxing.com/PA19?redirect=other",
        "https://untrusted.example/PA19",
    ] {
        assert_eq!(
            c.call("prepare_scan_lesson", json!({"text":raw}))["ok"],
            false
        );
    }
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn private_capture_and_staged_qr_are_scoped_and_require_a_preview() {
    let (c, wire) = Core::simulated().unwrap();
    let core = c.account_core("primary").unwrap();
    let other = c.account_core("demo2").unwrap();
    let sign = image(SIGN, 1);
    let scan = core.scan_image(sign.clone()).unwrap();
    safe(&scan);
    let key = &scan["scan_ref"];
    assert_eq!(good(&core, "inbox", json!({}))["files"], json!([]));
    assert_eq!(
        other.call("scan_matches", json!({"scan_ref":key}))["error"]["code"],
        "STALE_SCAN"
    );
    let q = json!({"course":"11:21","activity_id":"53","scan_ref":key});
    let preview = good(&core, "prepare_checkin", q.clone());
    safe(&preview);
    assert_eq!(wire.writes.load(SeqCst), 0);
    good(&core, "cancel", json!({"ticket":preview["ticket"]}));
    core.stage_bytes("scan.png", &sign).unwrap();
    let item = good(&core, "scan", json!({"qr_file":"scan.png"}));
    safe(&item);
    assert_eq!(item["kind"], "checkin");
    let new = core.scan_image(image(JOIN, 1)).unwrap();
    assert_eq!(
        core.call("prepare_checkin", q)["error"]["code"],
        "STALE_SCAN"
    );
    let invitation = good(
        &core,
        "scan_invitation",
        json!({"scan_ref":new["scan_ref"]}),
    );
    safe(&invitation);
    let preview = good(
        &core,
        "prepare_scan_join",
        json!({"scan_ref":new["scan_ref"],"revision":invitation["revision"]}),
    );
    assert_eq!(preview["action"], "course_join");
    safe(&preview);
    assert_eq!(wire.writes.load(SeqCst), 0);
    assert!(core.scan_image(image(SIGN, 2)).is_err());
    assert!(core.scan_image(vec![0u8; 12 * 1024 * 1024 + 1]).is_err());
    assert!(core.scan_image(b"broken".to_vec()).is_err());
    good(&core, "logout", json!({}));
    assert!(capture::resolve(&core, &string(&new["scan_ref"])).is_err());
}
