use super::*;
use crate::{Core, storage};
use std::{io::Cursor, sync::atomic::Ordering::SeqCst};

fn ok(app: &Core, tool: &str, args: Value) -> Value {
    let r = app.call(tool, args);
    assert_eq!(r["ok"], true, "{tool}: {}", r["error"]["code"]);
    r["data"].clone()
}
fn error(app: &Core, tool: &str, args: Value) -> String {
    let r = app.call(tool, args);
    assert_eq!(r["ok"], false, "{tool} unexpectedly succeeded");
    string(&r["error"]["code"])
}
fn ticket(v: &Value) -> Value {
    json!({"ticket":v["ticket"],"target":v["target"]})
}
fn center(app: &Core) -> Value {
    ok(app, "profile_center", json!({}))
}
fn privacy(app: &Core) -> Value {
    ok(app, "profile_privacy", json!({}))["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["code"] == "4")
        .unwrap()
        .clone()
}
fn photo(color: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(140, 95, image::Rgb(color));
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}
#[test]
fn only_platform_ids_are_opt_in_and_profiles_never_accept_subjects() {
    let root = Core::demo().unwrap();
    let brief = ok(&root, "profile", json!({}));
    assert_eq!(
        brief,
        json!({"verified":true,"name":"林澈","school":"示例学院"})
    );
    let ids = ok(&root, "profile", json!({"include_ids":true}));
    assert_eq!(ids["uid"], "101");
    assert_eq!(ids["fid"], "102");
    for tool in [
        "profile",
        "profile_center",
        "profile_avatar",
        "profile_privacy",
        "prepare_profile_window",
    ] {
        for bad in [
            json!({"uid":"201"}),
            json!({"puid":"201"}),
            json!({"password":"x"}),
        ] {
            assert_eq!(error(&root, tool, bad), "INVALID_INPUT");
        }
    }
    let data = center(&root);
    assert_eq!(data["institutions"][0]["current"], true);
    assert_eq!(data["platform_logins"][0]["device"], "iPad");
    assert_eq!(data["local_session"]["protection"], "private_file");
    assert_eq!(data["platform"]["name"], "林澈");
    let value = data.to_string();
    for secret in [
        "\"uid\"",
        "\"fid\"",
        "service_id",
        "puid",
        "NOT-RETURNED",
        "IGNORED-DEMO-FIELD",
        "cookies",
        "token",
        "password",
    ] {
        assert!(!value.contains(secret));
    }
    let other = ok(&root, "profile_center", json!({"account_id":"demo2"}));
    assert_eq!(other["institutions"].as_array().unwrap().len(), 2);
    assert_eq!(other["institutions"][1]["current"], false);
    assert_eq!(other["platform"]["name"], "沈遥");
}
#[test]
fn unsafe_profile_text_is_not_displayed_or_submitted() {
    let (root, wire) = Core::simulated().unwrap();
    let data = center(&root);
    for sensitive in [
        "example@example.invalid",
        "123 456 789 01",
        "证件号 12345",
        "pwd token=hidden",
        "https://example.invalid/",
        "<script>",
        "test\nexample",
        &"x".repeat(125),
    ] {
        assert!(safe_text(sensitive, 120).is_none());
        let result = root.call(
            "prepare_profile_bio",
            json!({"bio":sensitive,"revision":data["platform"]["bio_revision"]}),
        );
        assert_eq!(result["error"]["code"], "INVALID_INPUT");
        assert!(!result.to_string().contains(sensitive));
    }
    wire.profile.lock().unwrap().bio = "do-not-show@example.invalid".into();
    assert!(center(&root)["platform"]["bio"].is_null());
    assert_eq!(wire.writes.load(SeqCst), 0);
}
#[test]
fn remote_identity_must_match_and_missing_data_disables_mutations() {
    let (root, wire) = Core::simulated().unwrap();
    wire.profile.lock().unwrap().wrong_user = true;
    assert_eq!(
        error(&root, "profile_center", json!({})),
        "ACCOUNT_UNVERIFIED"
    );
    assert_eq!(
        error(&root, "profile_privacy", json!({})),
        "ACCOUNT_UNVERIFIED"
    );
    wire.profile.lock().unwrap().wrong_user = false;
    wire.profile.lock().unwrap().missing = true;
    let partial = center(&root);
    assert_eq!(partial["platform"]["name"], "林澈");
    assert_eq!(partial["can_prepare_avatar"], false);
    assert!(partial["platform"]["bio_revision"].is_null());
    assert_eq!(partial["issues"][0]["part"], "personal");
    assert_eq!(wire.writes.load(SeqCst), 0);
}
#[test]
fn biography_changes_are_single_use_and_never_rename_local_profiles() {
    let (app, wire) = Core::simulated().unwrap();
    ok(
        &app,
        "account_rename",
        json!({"account_id":"primary","name":"宿舍电脑"}),
    );
    let old = center(&app);
    assert_eq!(old["local_alias"], "宿舍电脑");
    let args = json!({"bio":"喜欢做木工","revision":old["platform"]["bio_revision"]});
    let plan = ok(&app, "prepare_profile_bio", args.clone());
    assert_eq!(plan["preview"]["after"], "喜欢做木工");
    assert_eq!(wire.writes.load(SeqCst), 0);
    let other = app.account_core("demo2").unwrap();
    assert_eq!(error(&other, "confirm", ticket(&plan)), "UNKNOWN_TICKET");
    assert_eq!(ok(&app, "confirm", ticket(&plan))["state"], "verified");
    assert_eq!(center(&app)["local_alias"], "宿舍电脑");
    assert_eq!(center(&app)["platform"]["name"], "林澈");
    assert_eq!(center(&app)["platform"]["bio"], "喜欢做木工");
    assert_ne!(center(&other)["platform"]["bio"], "喜欢做木工");
    assert_eq!(error(&app, "confirm", ticket(&plan)), "NOT_PENDING");
    assert_eq!(wire.writes.load(SeqCst), 1);
}
#[test]
fn visibility_toggle_rechecks_the_switch_and_never_retries() {
    let (app, wire) = Core::simulated().unwrap();
    let old = privacy(&app);
    let args = json!({"code":old["code"],"enabled":false,"revision":old["revision"]});
    let plan = ok(&app, "prepare_profile_privacy", args.clone());
    wire.profile
        .lock()
        .unwrap()
        .switches
        .insert("4".into(), false);
    assert_eq!(error(&app, "confirm", ticket(&plan)), "STALE");
    assert_eq!(wire.writes.load(SeqCst), 0);
    wire.profile
        .lock()
        .unwrap()
        .switches
        .insert("4".into(), true);
    let plan = ok(&app, "prepare_profile_privacy", args.clone());
    wire.timeout.store(true, SeqCst);
    assert_eq!(ok(&app, "confirm", ticket(&plan))["state"], "verified");
    assert_eq!(privacy(&app)["enabled"], false);
    assert_eq!(error(&app, "confirm", ticket(&plan)), "NOT_PENDING");
    assert_eq!(wire.writes.load(SeqCst), 1);
    assert_eq!(
        error(
            &app,
            "prepare_profile_privacy",
            json!({"code":"999","enabled":true,"revision":"bogus"})
        ),
        "INVALID_INPUT"
    );
}
#[test]
fn avatar_crop_and_upload_are_bound_to_file_content_and_identity() {
    let (app, wire) = Core::simulated().unwrap();
    let initial = ok(&app, "profile_avatar", json!({}));
    assert_eq!(initial["mime"], "image/png");
    assert_eq!(initial["width"], 100);
    assert!(initial.get("url").is_none());
    app.stage_bytes("student.png", &photo([255, 123, 0]))
        .unwrap();
    let args = json!({"file":"student.png"});
    let plan = ok(&app, "prepare_profile_avatar", args.clone());
    assert_eq!(plan["preview"]["width"], 95);
    assert!(
        plan["preview"]["preview_png"]
            .as_str()
            .is_some_and(|s| s.len() > 40)
    );
    assert_eq!(wire.writes.load(SeqCst), 0);
    let path = app.paths.inbox().unwrap().join("student.png");
    std::fs::write(&path, photo([0, 20, 235])).unwrap();
    assert_eq!(error(&app, "confirm", ticket(&plan)), "STALE");
    assert_eq!(wire.writes.load(SeqCst), 0);
    let plan = ok(&app, "prepare_profile_avatar", args);
    assert_eq!(ok(&app, "confirm", ticket(&plan))["state"], "verified");
    let after = ok(&app, "profile_avatar", json!({}));
    assert_eq!(after["width"], 95);
    assert_ne!(after["base64"], initial["base64"]);
    assert_eq!(wire.writes.load(SeqCst), 1);
    assert_eq!(
        error(
            &app,
            "prepare_profile_avatar",
            json!({"file":"../student.png"})
        ),
        "BAD_FILE"
    );
    assert_eq!(
        storage::read_private(&path, 1024 * 1024).unwrap(),
        photo([0, 20, 235])
    );
}
#[test]
fn absent_readback_blocks_replay_and_refusal_is_not_success() {
    let (app, wire) = Core::simulated().unwrap();
    let args = json!({"bio":"体验阅读","revision":center(&app)["platform"]["bio_revision"]});
    let plan = ok(&app, "prepare_profile_bio", args.clone());
    wire.profile.lock().unwrap().deny = true;
    assert_eq!(error(&app, "confirm", ticket(&plan)), "REJECTED");
    wire.profile.lock().unwrap().deny = false;
    wire.unconfirmed.store(true, SeqCst);
    let plan = ok(&app, "prepare_profile_bio", args.clone());
    assert_eq!(error(&app, "confirm", ticket(&plan)), "UNCERTAIN");
    assert_eq!(error(&app, "prepare_profile_bio", args), "CHECK_PREVIOUS");
    assert_eq!(wire.writes.load(SeqCst), 2);
}
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "ios",
    target_os = "android"
))]
#[test]
fn account_window_can_only_be_controlled_by_the_signing_student() {
    let (app, wire) = Core::simulated().unwrap();
    let plan = ok(&app, "prepare_profile_window", json!({}));
    assert_eq!(plan["preview"]["max_minutes"], 15);
    let result = ok(&app, "confirm", ticket(&plan));
    assert_eq!(result["state"], "opened");
    let window = &result["window_id"];
    assert_eq!(center(&app)["official_window"]["window_id"], *window);
    assert_eq!(
        error(
            &app,
            "stop_window",
            json!({"account_id":"demo2","window_id":window})
        ),
        "NO_WINDOW"
    );
    assert_eq!(error(&app, "logout", json!({})), "BUSY");
    ok(&app, "stop_window", json!({"window_id":window}));
    assert!(center(&app)["official_window"].is_null());
    assert_eq!(wire.writes.load(SeqCst), 0);
}
