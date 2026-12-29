use super::*;
use crate::{
    Core,
    demo::Campus,
    net::{Stream, Wire},
};
use reqwest::blocking::Request;
use std::{
    io::Cursor,
    sync::{Arc, atomic::Ordering::SeqCst},
};

#[test]
fn qr_binding() {
    let url = "https://mobilelearn.chaoxing.com/a?activeId=11&enc=123456";
    assert!(qr_input(url, "22").is_err());
    assert!(qr_input(&format!("{url}&enc=123456"), "11").is_err());
    assert!(qr_input(url, "11").is_ok());
    assert!(qr_input("SIGNIN:aid=13&enc=abcd1234", "13").is_ok());
    for raw in [
        "SIGNIN:aid=13&aid=13&enc=abcd1234",
        "SIGNIN:aid=13&activeid=14&enc=abcd1234",
        "SIGNIN:aid=13&enc=",
        "https://example.org/?id=13&enc=abcd1234",
        "http://mobilelearn.chaoxing.com/a?id=13&enc=abcd1234",
    ] {
        assert!(qr_input(raw, "13").is_err())
    }
}
fn course() -> Course {
    Course {
        key: "1:2".into(),
        id: "1".into(),
        class: "2".into(),
        cpi: "3".into(),
        name: "课程".into(),
        teacher: "".into(),
    }
}

#[test]
fn required_device() {
    let c = course();
    let row = json!({"type_id":2,"subtype":"0"});
    for field in [
        "ifFace",
        "ifBluetooth",
        "locationRange",
        "needVerify",
        "ifNeedVCode",
        "openCheckFaceFlag",
        "openPreventCheatFlag",
        "ifopenAddress",
    ] {
        assert_eq!(
            details(&row, &c, "12", &json!({"ifphoto":false,field:1})).unwrap()["requires_device"],
            true
        );
    }
    assert_eq!(
        details(
            &row,
            &c,
            "12",
            &json!({"id":12,"clazzid":2,"courseId":null,"ifphoto":0})
        )
        .unwrap()["mode"],
        "normal"
    );
    assert!(details(&row, &c, "12", &json!({"classId":"4","ifphoto":0})).is_err());
}

#[test]
fn exact_detail_window_and_deleted_activities() {
    let c = course();
    let t = now() * 1000;
    let row = json!({"type_id":2,"subtype":"0","status_code":1,
        "starts_at":t-90_000,"ends_at":t+60_000});
    let detail = |start: Value, end: Value, deleted: bool| {
        let mut v = details(
            &row,
            &c,
            "12",
            &json!({"ifphoto":0,"clazzid":2,"courseId":null,
            "startTime":null,"starttime":start,"endTime":0,"endtime":end,"isdelete":deleted}),
        )
        .unwrap();
        v["record_checked"] = json!(true);
        v
    };
    let v = detail(json!(t - 55_678), json!((t + 12_345).to_string()), false);
    assert_eq!(v["starts_at"], t - 55_678);
    assert_eq!(v["ends_at"], t + 12_345);
    assert!(eligible(&v).is_ok());
    let fallback = detail(json!(0), json!(""), false);
    assert_eq!(fallback["starts_at"], row["starts_at"]);
    assert_eq!(fallback["ends_at"], row["ends_at"]);
    for blocked in [
        detail(json!(t + 60_000), Value::Null, false),
        detail(Value::Null, json!(t - 1), false),
        detail(json!(0), json!(0), true),
    ] {
        assert_eq!(eligible(&blocked).unwrap_err().code, "CLOSED");
    }
}

#[test]
fn location_requirements_and_ambiguous_flags() {
    let c = course();
    let row = json!({"type_id":2,"subtype":"0"});
    let lookup = |value| details(&row, &c, "12", &value).unwrap();
    let one = lookup(json!({"ifphoto":0,"locationRange":"100.0"}));
    assert_eq!(one["location_range"], 100.0);
    assert_eq!(one["official_required"], false);
    assert_eq!(one["location_required"], true);
    assert_eq!(one, lookup(json!({"ifphoto":0,"locationRange":100})));
    assert_ne!(one, lookup(json!({"ifphoto":0,"locationRange":10})));
    for absent in [json!("-1.0"), json!("0.00"), Value::Null] {
        assert_eq!(
            lookup(json!({"ifphoto":0, "locationRange":absent}))["location_required"],
            false
        );
    }
    for requirement in [
        json!({"ifphoto":0, "openCheckFaceFlag":"TRUE"}),
        json!({"ifphoto":0, "ifBluetooth":"unknown"}),
        json!({"ifphoto":0, "locationRange":"NaN"}),
    ] {
        assert_eq!(lookup(requirement)["official_required"], true);
    }
    assert!(details(&row, &c, "12", &json!({"ifphoto":0,"ifPhoto":1})).is_err());
}

#[test]
fn preflight_requires_a_matching_visible_prompt() {
    for html in [
        "请确认课堂签到",
        "<title>课堂签到</title><main>请确认签退</main>",
        "<script>人脸核验</script><input name='activeId' value='12'><button>签到</button>",
    ] {
        preflight(200, html, "12").unwrap();
    }
    for (html, expected) in [
        ("<title>课堂签到</title><main>请重试</main>", "UNKNOWN_PAGE"),
        ("签到系统繁忙", "UNKNOWN_PAGE"),
        (r#"{"result":0,"msg":"不允许签到"}"#, "UNKNOWN_PAGE"),
        ("请在学习通客户端签到", "OFFICIAL_REQUIRED"),
        ("签到二维码已过期", "QR_EXPIRED"),
        (
            "<main>请完<span>成验</span>证后签到</main>",
            "OFFICIAL_REQUIRED",
        ),
        ("签退已结束", "CLOSED"),
        ("已签退", "ALREADY_OR_UNKNOWN"),
        (
            "签到<input id='activePrimaryId' value='15'>",
            "ACTIVITY_CHANGED",
        ),
    ] {
        assert_eq!(preflight(200, html, "12").unwrap_err().code, expected);
    }
    assert!(preflight(302, "请确认签到", "12").is_err());
}

// Modify a synthetic reply after the regular demo transport checks the
// request. The mock is installed even when the injected operation fails.
type Rewrite = fn(&Campus, &str, &mut Stream) -> Result<()>;
struct Fixture(Arc<Campus>, Rewrite);
impl Wire for Fixture {
    fn exchange(&self, req: Request) -> Result<Stream> {
        let path = req.url().path().to_owned();
        let mut reply = self.0.exchange(req)?;
        self.1(&self.0, &path, &mut reply)?;
        Ok(reply)
    }
}
fn scripted(rewrite: Rewrite) -> (Core, Arc<Campus>) {
    let (mut c, w) = Core::simulated().unwrap();
    c.fixture = Some(Arc::new(Fixture(w.clone(), rewrite)));
    (c, w)
}
fn args(id: &str) -> Value {
    json!({"course":"11:21","activity_id":id})
}
fn confirm(c: &Core, args: Value) -> Value {
    let p = c.call("prepare_checkin", args);
    assert_eq!(p["ok"], true, "{p}");
    c.call(
        "confirm",
        json!({"ticket":p["data"]["ticket"],"target":p["data"]["target"]}),
    )
}

#[test]
fn official_preflight_does_not_redeem_a_position() {
    let (c, w) = scripted(|w, path, reply| {
        if path == "/newsign/preSign" && !w.change.load(SeqCst) {
            reply.body = Box::new(Cursor::new("课堂签到需要人脸核验"));
        }
        Ok(())
    });
    let q = c.call("request_location", args("55"));
    let id = q["data"]["request_id"].as_str().unwrap();
    let point = json!({"system":"wgs84","longitude":116.40123,"latitude":39.91673,
        "source":"device","accuracy_m":25.0,"measured_at":now()});
    c.fulfill_location(None, id, point.to_string().as_bytes())
        .unwrap();
    let mut a = args("55");
    a["location_request"] = json!(id);
    let blocked = confirm(&c, a.clone());
    assert_eq!(blocked["data"]["code"], "OFFICIAL_REQUIRED");
    assert_eq!(w.writes.load(SeqCst), 0);
    assert_eq!(
        c.call("transfer_status", json!({"request_id":id}))["data"]["state"],
        "received"
    );
    w.change.store(true, SeqCst);
    assert_eq!(confirm(&c, a)["data"]["state"], "verified");
    assert_eq!(w.writes.load(SeqCst), 1);
}

#[test]
fn same_id_checkin_does_not_confirm_a_signout() {
    let (c, w) = scripted(|w, path, reply| {
        if path == "/v2/apis/signStat/getActiveList" && w.writes.load(SeqCst) > 0 {
            let response = json!({"result":1,"data":{"total":1,"list":[
                {"activeid":56,"activeType":2,"userStatus":1}
            ]}});
            reply.body = Box::new(Cursor::new(response.to_string()));
        }
        Ok(())
    });
    let info = c.call("checkin_info", args("56"));
    assert_eq!(info["data"]["record"]["status"], "未签退");
    let result = confirm(&c, args("56"));
    assert_eq!(result["data"]["state"], "uncertain");
    assert_eq!(result["data"]["code"], "ACTIVITY_CHANGED");
    assert_eq!(result["data"]["verified"], false);
    assert_eq!(w.writes.load(SeqCst), 1);
}

#[test]
fn secondary_profile_uses_its_own_attendance() {
    let c = Core::demo().unwrap();
    let second = c.account_core("demo2").unwrap();
    assert_eq!(confirm(&second, args("50"))["data"]["state"], "verified");
    let read = |core: &Core| core.call("checkin_info", args("50"))["data"].clone();
    assert_eq!(read(&second)["participated"], true);
    assert_eq!(read(&c)["participated"], false);
}

#[test]
fn narrowed_location_range_invalidates_preview_without_sending_coordinates() {
    let (c, w) = scripted(|w, path, reply| {
        if path == "/v2/apis/active/getPPTActiveInfo" {
            let mut response: Value = serde_json::from_reader(&mut reply.body).unwrap();
            response["data"]["locationRange"] = json!(if w.change.load(SeqCst) { 10 } else { 100 });
            reply.body = Box::new(Cursor::new(response.to_string()));
        }
        Ok(())
    });
    let mut a = args("55");
    a["location"] =
        json!({"source":"map","system":"gcj02","longitude":116.4123456,"latitude":39.9765432});
    let preview = c.call("prepare_checkin", a);
    let p = &preview["data"];
    assert_eq!(p["preview"]["location_range"], 100.0);
    assert_eq!(p["preview"]["location_source"], "地图选点");
    w.change.store(true, SeqCst);
    let result = c.call(
        "confirm",
        json!({"ticket":p["ticket"],"target":p["target"]}),
    );
    assert_eq!(result["error"]["code"], "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
    let history = c.call("actions", json!({}));
    assert_eq!(history["data"][0]["state"], "stale");
    for value in [result, history] {
        assert!(!value.to_string().contains("116.4123456"));
        assert!(!value.to_string().contains("39.9765432"));
    }
}

#[test]
fn attendance_receipts_do_not_expose_inputs() {
    let c = Core::demo().unwrap();
    for (id, field, input) in [
        ("51", "code", "2468"),
        ("52", "code", "12589"),
        ("53", "qr_link", "SIGNIN:aid=53&enc=testvalue"),
        ("54", "photo_id", "92"),
    ] {
        let mut a = args(id);
        a[field] = json!(input);
        let result = confirm(&c, a);
        assert_eq!(result["data"]["state"], "verified");
        let actions = c.call("actions", json!({}));
        assert_eq!(actions["ok"], true);
        for secret in [r#""2468""#, r#""12589""#, "testvalue", "class-photo"] {
            assert!(!result.to_string().contains(secret));
            assert!(!actions.to_string().contains(secret));
        }
    }
}

#[test]
fn photos_distinguish_blocked_upload_from_unconfirmed_attendance() {
    fn stage(c: &Core) -> Value {
        let mut photo = Cursor::new(Vec::new());
        image::RgbImage::new(8, 8)
            .write_to(&mut photo, image::ImageFormat::Png)
            .unwrap();
        c.stage_bytes("pic.png", photo.get_ref()).unwrap();
        let mut a = args("54");
        a["photo_file"] = json!("pic.png");
        a
    }
    let (c, w) = scripted(|_, path, reply| {
        if path == "/api/token/uservalid" {
            reply.body = Box::new(Cursor::new(r#"{"_token":"not-a-token","result":0}"#));
        }
        Ok(())
    });
    let denied = confirm(&c, stage(&c));
    assert_eq!(denied["data"]["code"], "UPLOAD_FAILED");
    assert_eq!(w.classroom.uploads.load(SeqCst), 0);
    assert_eq!(w.writes.load(SeqCst), 0);

    let (c, w) = scripted(|_, path, reply| {
        if path == "/upload" {
            reply.body = Box::new(Cursor::new(r#"{"objectId":"one","objectid":"two"}"#));
        }
        Ok(())
    });
    let uploaded = confirm(&c, stage(&c));
    assert_eq!(uploaded["data"]["phase"], "photo_upload");
    assert_eq!(uploaded["data"]["checkin_sent"], false);
    assert_eq!(w.classroom.uploads.load(SeqCst), 1);
    assert_eq!(w.writes.load(SeqCst), 0);

    let (c, w) = scripted(|w, path, _| {
        if path == "/v2/apis/signStat/getActiveList" && w.writes.load(SeqCst) > 0 {
            return Err(unknown());
        }
        Ok(())
    });
    let unresolved = confirm(&c, stage(&c));
    assert_eq!(unresolved["data"]["phase"], "attendance");
    assert_eq!(unresolved["data"]["state"], "uncertain");
    assert_eq!(unresolved["data"]["photo_uploaded"], true);
    assert_eq!(w.classroom.uploads.load(SeqCst), 1);
    assert_eq!(w.writes.load(SeqCst), 1);
}
