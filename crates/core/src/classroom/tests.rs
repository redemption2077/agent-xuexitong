use super::*;

#[test]
fn feed_user_status_is_not_attendance() {
    for status in [0, 1, 2] {
        let a = activity(
            &json!({"activeId":10,"activeType":2,"status":status,"otherId":"5","userStatus":1}),
        )
        .unwrap();
        assert_eq!(a["type_name"], "签到码签到");
        assert!(a["participated"].is_null());
        assert_eq!(a["detail_tool"], "ax_checkin_info");
    }
}

use crate::Core;
use std::sync::atomic::Ordering::SeqCst;
fn good(c: &Core, name: &str, args: Value) -> Value {
    let r = c.call(name, args);
    assert_eq!(r["ok"], true, "{name} {r}");
    r["data"].clone()
}
fn args(id: &str, extra: Value) -> Value {
    let mut v = json!({"course":"11:21","activity_id":id});
    v.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    v
}
fn confirm(c: &Core, p: &Value) -> Value {
    c.call(
        "confirm",
        json!({"ticket":p["ticket"],"target":p["target"]}),
    )
}
fn once(c: &Core, p: &Value) -> Value {
    assert_eq!(p["state"], "preview");
    let result = confirm(c, p);
    assert_eq!(result["data"]["state"], "verified", "{result}");
    assert_eq!(confirm(c, p)["error"]["code"], "NOT_PENDING");
    result["data"].clone()
}
fn answers() -> Value {
    json!({"31":"B","32":["B","A"],"33":"F","34":["明度","纯度"],"35":"加大背景和标题的明度差。"})
}

#[test]
fn cross_course_filters_and_partial_reads() {
    let (c, w) = Core::simulated().unwrap();
    let all = good(&c, "classroom", json!({}));
    assert_eq!(all["total_courses"], 6);
    assert_eq!(all["complete"], true);
    assert!(
        all["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["status_code"] == 1 && a["course"]["key"] == "11:21")
    );
    let practice = good(&c, "classroom", json!({"category":"practice","limit":1}));
    assert_eq!(practice["items"][0]["detail_tool"], "ax_class_quiz");
    assert_eq!(practice["next_offset"], 1);
    assert_eq!(practice["complete"], false);
    let attendance = good(
        &c,
        "classroom",
        json!({"category":"attendance","ongoing":false}),
    );
    for id in ["58", "59", "56", "50"] {
        assert!(
            attendance["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["id"] == id)
        );
    }
    w.classroom.partial.store(true, SeqCst);
    let page = good(&c, "classroom", json!({}));
    assert_eq!(page["complete"], false);
    assert_eq!(page["errors"][0]["course"], "12:22");
    assert!(page["items"][0].is_object());
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn checkin_record_is_independent_of_signout() {
    let (c, w) = Core::simulated().unwrap();
    let read = |n| good(&c, "checkin_info", args(n, json!({})));
    let before = read("50");
    assert_eq!(before["follow_up"]["kind"], "签退");
    for (id, input) in [
        ("50", json!({})),
        ("51", json!({"code":"2468"})),
        ("52", json!({"code":"12589"})),
        ("53", json!({"qr_link":"SIGNIN:aid=53&enc=testvalue"})),
        ("54", json!({"photo_id":"92"})),
        ("56", json!({})),
        ("57", json!({})),
    ] {
        assert_eq!(read(id)["participated"], false);
        let preview = good(&c, "prepare_checkin", args(id, input.clone()));
        let encoded = preview["preview"].to_string();
        for secret in ["testvalue", "class-photo", "\"12589\"", "\"2468\""] {
            assert!(!encoded.contains(secret));
        }
        once(&c, &preview);
        assert_eq!(read(id)["participated"], true);
        assert_eq!(
            c.call("prepare_checkin", args(id, input))["error"]["code"],
            "ALREADY_OR_UNKNOWN"
        );
    }
    assert_eq!(read("56")["record"]["status"], "已签退");
    for n in ["58", "59", "70"] {
        assert_eq!(read(n)["can_prepare"], false);
        assert_eq!(c.call("prepare_checkin", args(n, json!({})))["ok"], false);
    }
    assert_eq!(w.writes.load(SeqCst), 7);
}
#[test]
fn qr_and_local_photo_are_read_only_until_confirmation() {
    let (c, w) = Core::simulated().unwrap();
    let bytes = qr_bytes("SIGNIN:aid=53&source=15&enc=testvalue");
    c.stage_bytes("code.png", &bytes).unwrap();
    let q = good(
        &c,
        "prepare_checkin",
        args("53", json!({"qr_file":"code.png"})),
    );
    assert!(!q.to_string().contains("testvalue"));
    assert_eq!(q["valid_seconds"], 20);
    assert_eq!(w.writes.load(SeqCst), 0);
    once(&c, &q);
    assert_eq!(w.classroom.uploads.load(SeqCst), 0);
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(128, 64)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    c.stage_bytes("photo.png", png.get_ref()).unwrap();
    let a = args("54", json!({"photo_file":"photo.png"}));
    let p = good(&c, "prepare_checkin", a.clone());
    std::fs::write(c.paths.inbox().unwrap().join("photo.png"), &bytes).unwrap();
    assert_eq!(confirm(&c, &p)["error"]["code"], "STALE");
    assert_eq!(w.classroom.uploads.load(SeqCst), 0);
    std::fs::write(c.paths.inbox().unwrap().join("photo.png"), png.get_ref()).unwrap();
    let p = good(&c, "prepare_checkin", a);
    assert_eq!(once(&c, &p)["photo_uploaded"], true);
    assert_eq!(w.classroom.uploads.load(SeqCst), 1);
    assert_eq!(w.writes.load(SeqCst), 2);
}
fn qr_bytes(s: &str) -> Vec<u8> {
    let q = qrcode::QrCode::new(s).unwrap();
    let size = 6 * (q.width() + 8);
    let data = image::GrayImage::from_fn(size as u32, size as u32, |x, y| {
        let x = x as usize / 6;
        let y = y as usize / 6;
        let black = x >= 4
            && x < 4 + q.width()
            && y >= 4
            && y < 4 + q.width()
            && q[(x - 4, y - 4)] == qrcode::Color::Dark;
        image::Luma([if black { 0 } else { 255 }])
    });
    let mut bytes = std::io::Cursor::new(vec![]);
    data.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}
#[test]
fn expired_or_conflicting_checkins_never_write() {
    let (c, w) = Core::simulated().unwrap();
    for (n, input) in [
        ("50", json!({"code":"1"})),
        ("51", json!({"code":"a","photo_file":"i.png"})),
        ("53", json!({"qr_link":"SIGNIN:aid=50&enc=testvalue"})),
        ("54", json!({"photo_file":"../x.png"})),
    ] {
        assert_eq!(c.call("prepare_checkin", args(n, input))["ok"], false);
    }
    let a = args("50", json!({}));
    let p = good(&c, "prepare_checkin", a.clone());
    w.classroom.tamper.store(true, SeqCst);
    assert_eq!(confirm(&c, &p)["error"]["code"], "STALE");
    assert_eq!(
        c.call("checkin_info", a)["error"]["code"],
        "ACTIVITY_CHANGED"
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn quiz_media_five_types_and_verified_answers() {
    let (c, w) = Core::simulated().unwrap();
    let q = good(&c, "class_quiz", args("62", json!({})));
    let image = &q["questions"][0]["images"][0];
    assert!(image["downloadable"] == true && !q.to_string().contains(".chaoxing.com"));
    let picture = good(
        &c,
        "classroom_image",
        args("62", json!({"revision":q["revision"],"ref":image["ref"]})),
    );
    assert_eq!(picture["mime"], "image/png");
    assert_eq!(picture["width"], 400);
    let plan = good(
        &c,
        "prepare_class_quiz",
        args("62", json!({"revision":q["revision"],"answers":answers()})),
    );
    assert_eq!(plan["preview"]["answers"]["32"], json!(["A", "B"]));
    assert_eq!(w.writes.load(SeqCst), 0);
    assert_eq!(once(&c, &plan)["answers_matched"], true);
    let done = good(&c, "class_quiz", args("62", json!({})));
    assert_eq!(done["questions"][3]["my_answer"], json!(["明度", "纯度"]));
    assert_eq!(done["writable"], false);
}
#[test]
fn quiz_and_poll_reject_invalid_and_changed_input() {
    let (c, w) = Core::simulated().unwrap();
    let q = good(&c, "class_quiz", args("62", json!({})));
    let prep = |x| {
        c.call(
            "prepare_class_quiz",
            args("62", json!({"revision":q["revision"],"answers":x})),
        )
    };
    for (id, wrong) in [
        ("31", json!("Z")),
        ("32", json!(["A", "A"])),
        ("34", json!(["只填一个"])),
        ("35", json!("")),
        ("36", json!("extra")),
    ] {
        let mut bad = answers();
        bad[id] = wrong;
        assert_eq!(prep(bad)["ok"], false);
    }
    let p = prep(answers())["data"].clone();
    w.change.store(true, SeqCst);
    assert_eq!(confirm(&c, &p)["error"]["code"], "STALE");
    assert_eq!(prep(answers())["error"]["code"], "STALE");
    assert_eq!(
        c.call(
            "prepare_poll",
            args("60", json!({"answers":{"12":["A","B"]}}))
        )["ok"],
        false
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn survey_optional_fields_and_repeated_blanks() {
    let c = Core::demo().unwrap();
    let a = args("61", json!({"answers":{"21":["C","A"],"23":"T"}}));
    let p = good(&c, "prepare_poll", a);
    assert_eq!(once(&c, &p)["answers_matched"], true);
    let v=super::super::polls::validate(&json!({"questions":[{"id":"2","type":2,"required":true,"supported":true,"blanks":["1","2"],"options":[]}]}),
      &serde_json::from_value(json!({"2":["相同","相同"]})).unwrap()).unwrap();
    assert_eq!(v["2"].len(), 2);
}
#[test]
fn buzz_is_not_pick_and_never_returns_names() {
    let (c, w) = Core::simulated().unwrap();
    let pick = good(&c, "pick", args("67", json!({})));
    assert_eq!(pick["picked"], true);
    assert_eq!(pick["selected_count"], 2);
    assert!(!pick.to_string().contains("不回传的姓名"));
    let p = good(&c, "prepare_buzz", args("65", json!({})));
    assert_eq!(once(&c, &p)["picked"], false);
    assert_eq!(
        good(&c, "buzz", args("65", json!({})))["participated"],
        true
    );
    assert_eq!(c.call("prepare_buzz", args("65", json!({})))["ok"], false);
    assert_eq!(w.writes.load(SeqCst), 1);
}

#[test]
fn rating_validates_each_limit_and_freezes_the_rubric() {
    let (c, w) = Core::simulated().unwrap();
    let read = good(&c, "rating", args("64", json!({})));
    assert_eq!(read["rubric"]["maximum"], 100);
    for scores in [
        json!([60, 41]),
        json!([61, 1]),
        json!([-1, 30]),
        json!([20]),
        json!([12.5, 22]),
    ] {
        assert_eq!(
            c.call("prepare_rating", args("64", json!({"scores":scores})))["ok"],
            false
        );
    }
    let input = args(
        "64",
        json!({"scores":[50,36],"comment":"画面构图清晰。","revision":read["revision"]}),
    );
    let p = good(&c, "prepare_rating", input.clone());
    assert_eq!(p["preview"]["total"], 86);
    w.change.store(true, SeqCst);
    assert_eq!(confirm(&c, &p)["error"]["code"], "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
    w.change.store(false, SeqCst);
    assert_eq!(
        once(&c, &good(&c, "prepare_rating", input))["score_matched"],
        true
    );
    once(
        &c,
        &good(&c, "prepare_rating", args("63", json!({"scores":[0]}))),
    );
    assert_eq!(w.writes.load(SeqCst), 2);
}
#[test]
fn discussion_only_replies_to_a_visible_bound_target() {
    let (c, w) = Core::simulated().unwrap();
    let read = |include| {
        good(
            &c,
            "discussion",
            args("66", json!({"include_class":include})),
        )
    };
    let data = read(false);
    assert_eq!(data["replies"], json!([]));
    let rows = read(true);
    assert_eq!(rows["replies"][0]["id"], "7");
    let content = "冷蓝 & 橙色的对比更明显。";
    let input = |parent: &str, text: &str| {
        args(
            "66",
            json!({"message":text,"reply_id":parent,"revision":data["revision"]}),
        )
    };
    for (parent, text) in [
        ("9", content),
        ("7", "OK"),
        ("7", "<strong>回复</strong>"),
        ("7", "cookie=secret"),
    ] {
        assert_eq!(
            c.call("prepare_discussion", input(parent, text))["ok"],
            false
        );
    }
    for parent in ["", "7"] {
        let a = input(parent, content);
        let p = good(&c, "prepare_discussion", a.clone());
        assert_eq!(p["preview"]["message"], content);
        assert!(!p.to_string().contains("demo-runtime"));
        once(&c, &p);
        assert_eq!(
            c.call("prepare_discussion", a)["error"]["code"],
            "DUPLICATE"
        );
    }
    let rows = read(false);
    assert_eq!(rows["replies"].as_array().unwrap().len(), 2);
    assert_eq!(rows["replies"][1]["parent_id"], "7");
    assert_eq!(rows["replies"][1]["content"], content);
    assert_eq!(w.writes.load(SeqCst), 2);
}
#[test]
fn stale_discussion_previews_and_unconfirmed_replies() {
    let (c, w) = Core::simulated().unwrap();
    let read = good(&c, "discussion", args("66", json!({})));
    let a = args(
        "66",
        json!({"message":"夕阳照亮了远处的天空。","revision":read["revision"]}),
    );
    let p = good(&c, "prepare_discussion", a.clone());
    w.change.store(true, SeqCst);
    assert_eq!(confirm(&c, &p)["error"]["code"], "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
    w.change.store(false, SeqCst);
    let p = good(&c, "prepare_discussion", a.clone());
    w.classroom.other_user.store(true, SeqCst);
    assert_eq!(confirm(&c, &p)["error"]["code"], "UNCERTAIN");
    assert_eq!(
        c.call("prepare_discussion", a)["error"]["code"],
        "CHECK_PREVIOUS"
    );
    assert_eq!(w.writes.load(SeqCst), 1);
}
#[test]
fn never_confuse_class_activity_types() {
    let (c, w) = Core::simulated().unwrap();
    for (name, id) in [
        ("poll", "62"),
        ("class_quiz", "60"),
        ("checkin_info", "65"),
        ("prepare_buzz", "67"),
        ("rating", "50"),
        ("discussion", "68"),
        ("group_task", "66"),
    ] {
        assert_eq!(c.call(name, args(id, json!({})))["ok"], false);
    }
    let g = good(&c, "group_task", args("68", json!({})));
    assert!(g["my_submission"].is_null());
    assert_eq!(g["team_submission"], false);
    assert_eq!(g["leader_only"], true);
    assert_eq!(g["is_leader"], true);
    assert_eq!(g["can_open"], true);
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn timeout_after_one_write_relies_on_fresh_per_user_record() {
    for (name, n, extra) in [
        ("prepare_buzz", "65", json!({})),
        ("prepare_rating", "63", json!({"scores":[70]})),
        ("prepare_checkin", "50", json!({})),
        ("prepare_poll", "60", json!({"answers":{"12":"A"}})),
    ] {
        for unknown in [true, false] {
            let (c, w) = Core::simulated().unwrap();
            let a = args(n, extra.clone());
            let p = good(&c, name, a.clone());
            w.timeout.store(true, SeqCst);
            w.unconfirmed.store(unknown, SeqCst);
            if unknown {
                assert_eq!(confirm(&c, &p)["error"]["code"], "UNCERTAIN");
                assert_eq!(c.call(name, a)["error"]["code"], "CHECK_PREVIOUS");
            } else {
                once(&c, &p);
            }
            assert_eq!(w.writes.load(SeqCst), 1);
        }
    }
}
#[test]
fn wrong_readback_is_not_success() {
    let (c, w) = Core::simulated().unwrap();
    let p = good(
        &c,
        "prepare_poll",
        args("60", json!({"answers":{"12":"A"}})),
    );
    w.classroom.mismatch.store(true, SeqCst);
    let r = confirm(&c, &p);
    assert_eq!(r["error"]["code"], "UNCERTAIN");
    assert_eq!(r["data"]["answers_matched"], false);
    assert_eq!(w.writes.load(SeqCst), 1);
}

fn sample_point() -> Value {
    json!({"system":"wgs84","longitude":116.40123,"latitude":39.91673,"address":"演示点位"})
}
fn device_point() -> Vec<u8> {
    let mut p = sample_point();
    p["source"] = json!("device");
    p["measured_at"] = json!(now());
    p["accuracy_m"] = json!(28.0);
    serde_json::to_vec(&p).unwrap()
}
#[test]
fn convert_and_save_explicit_places() {
    let c = Core::demo().unwrap();
    let converted = good(&c, "position", json!({"point":sample_point()}));
    assert_eq!(converted["wgs84"]["longitude"], sample_point()["longitude"]);
    assert_ne!(
        converted["wgs84"]["longitude"],
        converted["bd09"]["longitude"]
    );
    for system in ["gcj02", "bd09"] {
        let mut p = converted[system].clone();
        p["system"] = json!(system);
        let back = good(&c, "position", json!({"point":p}));
        for key in ["longitude", "latitude"] {
            assert!(
                (back["wgs84"][key].as_f64().unwrap() - sample_point()[key].as_f64().unwrap())
                    .abs()
                    < 0.00002
            )
        }
    }
    let input = json!({"name":"试验点","point":sample_point()});
    let p = good(&c, "save_place", input.clone());
    assert_eq!(c.call("save_place", input)["error"]["code"], "DUPLICATE");
    let list = good(&c, "places", json!({}));
    assert_eq!(list["items"][0]["name"], "试验点");
    assert!(!list.to_string().contains("116.40123"));
    let a = args("55", json!({"place_id":p["id"]}));
    let plan = good(&c, "prepare_checkin", a);
    assert!(!plan.to_string().contains("116.40123"));
    assert_eq!(
        c.call(
            "remove_place",
            json!({"name":"另一个地点","place_id":p["id"]})
        )["ok"],
        false
    );
    good(
        &c,
        "remove_place",
        json!({"name":p["name"],"place_id":p["id"]}),
    );
    assert_eq!(confirm(&c, &plan)["error"]["code"], "STALE");
    good(
        &c,
        "save_place",
        json!({"name":"试验点","point":sample_point()}),
    );
    good(&c, "logout", json!({}));
    assert!(!c.paths.root().join("places.json").exists());
}
#[test]
fn bad_or_excess_coordinates_never_reach_the_wire() {
    let (c, w) = Core::simulated().unwrap();
    for (field, value) in [
        ("longitude", json!(181)),
        ("system", json!("auto")),
        ("latitude", json!(91)),
        ("source", json!("device")),
        ("address", json!("cookie=sensitive")),
    ] {
        let mut p = sample_point();
        p[field] = value;
        assert_eq!(
            c.call("prepare_checkin", args("55", json!({"location":p})))["ok"],
            false
        )
    }
    for id in ["50", "70"] {
        assert_eq!(
            c.call(
                "prepare_checkin",
                args(id, json!({"location":sample_point()}))
            )["ok"],
            false
        );
    }
    assert_eq!(w.writes.load(SeqCst), 0);
    let p = good(
        &c,
        "prepare_checkin",
        args("55", json!({"location":sample_point()})),
    );
    assert_eq!(p["preview"]["location_source"], "手动坐标");
    once(&c, &p);
    assert!(
        !good(&c, "actions", json!({}))
            .to_string()
            .contains("116.40123")
    );
}
#[test]
fn local_device_position_can_be_redeemed_by_another_client_once() {
    let (c, w) = Core::simulated().unwrap();
    let q = good(&c, "request_location", args("55", json!({})));
    let id = q["request_id"].as_str().unwrap();
    let a = args("55", json!({"location_request":id}));
    assert_eq!(c.call("prepare_checkin", a.clone())["ok"], false);
    let mut expired = serde_json::from_slice::<Value>(&device_point()).unwrap();
    expired["measured_at"] = json!(now() - 180);
    assert!(
        c.fulfill_location(None, id, expired.to_string().as_bytes())
            .is_err()
    );
    let published = c.fulfill_location(None, id, &device_point()).unwrap();
    assert_eq!(published["state"], "received");
    assert!(c.fulfill_location(None, id, &device_point()).is_err());
    let p = good(&c, "prepare_checkin", a);
    assert!(!p.to_string().contains("116.40123"));
    let routes = std::fs::read_to_string(c.paths.root().join("paired-devices.json")).unwrap();
    assert!(!routes.contains("116.40123"));
    let other = Core {
        paths: c.paths.clone(),
        fixture: c.fixture.clone(),
    };
    once(&other, &p);
    assert_eq!(
        good(&c, "transfer_status", json!({"request_id":id}))["state"],
        "used"
    );
    assert_eq!(w.writes.load(SeqCst), 1);
}
#[test]
fn paired_location_is_bound_cancelable_and_revocable() {
    for method in ["cancel", "revoke", "success"] {
        let (c, w) = Core::simulated().unwrap();
        let one = c.enroll(&c.invite().unwrap(), "测试手机").unwrap();
        let another = c.enroll(&c.invite().unwrap(), "另一台测试机").unwrap();
        let token = one["token"].as_str().unwrap();
        let request = good(
            &c,
            "request_location",
            args("55", json!({"device_id":one["device_id"]})),
        );
        let id = request["request_id"].as_str().unwrap();
        assert!(c.fulfill_location(None, id, &device_point()).is_err());
        assert!(
            c.fulfill_location(another["token"].as_str(), id, &device_point())
                .is_err()
        );
        assert!(c.fulfill(token, id, Some(("x.pdf", b"data"))).is_err());
        c.fulfill_location(Some(token), id, &device_point())
            .unwrap();
        let p = good(
            &c,
            "prepare_checkin",
            args("55", json!({"location_request":id})),
        );
        let status = good(&c, "transfer_status", json!({"request_id":id}));
        assert!(
            !status.to_string().contains("116.40123") && !status.to_string().contains("handle")
        );
        match method {
            "revoke" => {
                c.revoke(one["device_id"].as_str().unwrap()).unwrap();
            }
            "cancel" => {
                good(&c, "cancel_transfer", json!({"request_id":id}));
            }
            _ => {
                once(&c, &p);
                continue;
            }
        }
        assert_eq!(confirm(&c, &p)["error"]["code"], "STALE");
        assert_eq!(w.writes.load(SeqCst), 0);
    }
}
