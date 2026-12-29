use super::*;
use crate::{classroom::timestamp, dom};

// Response variants use both numeric and string flags. An unrecognised value
// for a verification requirement must not silently disable that requirement.
fn flag(value: &Value) -> Option<bool> {
    if value.is_null() || value.as_str().is_some_and(|s| s.trim().is_empty()) {
        return None;
    }
    match string(value).trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "1.0" => Some(true),
        "false" | "0" | "0.0" => Some(false),
        _ => None,
    }
}

fn range(value: &Value) -> Result<Option<f64>> {
    if value.is_null() || value.as_str().is_some_and(|s| s.trim().is_empty()) {
        return Ok(None);
    }
    match string(value).trim().parse::<f64>() {
        Ok(0.0 | -1.0) => Ok(None),
        Ok(n) if n.is_finite() && n > 0.0 => Ok(Some(n)),
        _ => Err(err(
            "UNKNOWN_RANGE",
            "未能识别位置要求，请在官方客户端核实。",
        )),
    }
}

pub(super) fn details(row: &Value, c: &Course, aid: &str, d: &Value) -> Result {
    let kind = int(&row["type_id"]).ok_or_else(unknown)?;
    require(
        matches!(kind, 2 | 54 | 74) && d.as_object().is_some_and(|m| !m.is_empty()),
        "NOT_SIGN",
        "请选择签到或签退活动。",
    )?;
    check_detail(c, aid, d)?;
    let listed = string(&row["subtype"]);
    let sub = string(&d["otherId"]);
    let sub = if sub.is_empty() { &listed } else { &sub };
    require(
        (listed.is_empty() || &listed == sub)
            && (d["id"].is_null() || string(&d["id"]) == aid)
            && (d["activeType"].is_null() || int(&d["activeType"]) == Some(kind))
            && (d["status"].is_null() || int(&d["status"]) == int(&row["status_code"])),
        "ACTIVITY_CHANGED",
        "签到类型或状态已变化，请重新读取。",
    )?;
    let photo = flag(&d["ifphoto"]);
    let alt_photo = flag(&d["ifPhoto"]);
    require(
        photo.is_none() || alt_photo.is_none() || photo == alt_photo,
        "ACTIVITY_CHANGED",
        "拍照要求不一致，请重新核实。",
    )?;
    let mode = match sub.as_str() {
        "0" => match photo.or(alt_photo) {
            Some(true) => "photo",
            Some(false) => "normal",
            _ => "unknown",
        },
        "2" => "qr",
        "3" => "gesture",
        "4" => "location",
        "5" => "code",
        _ => "unknown",
    };
    let mut flags = vec![];
    let mut unknown_flag = false;
    let mut has = |keys: &[&str]| {
        keys.iter().any(|k| {
            let value = &d[*k];
            flag(value).unwrap_or_else(|| {
                unknown_flag |=
                    !value.is_null() && !value.as_str().is_some_and(|s| s.trim().is_empty());
                false
            })
        })
    };
    if has(&[
        "ifFace",
        "ifface",
        "isFace",
        "needFace",
        "openCheckFaceFlag",
    ]) {
        flags.push("人脸核验");
    }
    if has(&["ifBluetooth", "needBluetooth"]) {
        flags.push("蓝牙核验");
    }
    if has(&["ifNeedVCode", "showVCode", "needVerify"]) {
        flags.push("现场验证");
    }
    if has(&[
        "openCheckWeChatFlag",
        "openPreventCheatFlag",
        "ifSignLimit",
        "isScanSign",
    ]) {
        flags.push("设备核验");
    }
    if has(&["ifphoto", "ifPhoto"]) && mode != "photo" {
        flags.push("组合拍照验证");
    }
    let location_range = range(&d["locationRange"]);
    if location_range.is_err() {
        flags.push("未识别的位置范围");
    }
    let location = mode == "location"
        || has(&[
            "ifLocation",
            "ifopenAddress",
            "locationCheck",
            "isLocation",
            "needLocation",
        ])
        || matches!(location_range, Ok(Some(_)));
    let deleted = has(&["isdelete", "isDelete"]);
    if mode == "unknown" || unknown_flag {
        flags.push("未识别的现场要求");
    }
    let official = !flags.is_empty();
    if location {
        flags.push("现场定位");
    }
    let action = if kind == 74 { "签退" } else { "签到" };
    // Both surfaces must be open. Preserve exact milliseconds for confirmation
    // and device binding even when the displayed times share the same minute.
    let starts = [&row["starts_at"], &d["startTime"], &d["starttime"]]
        .into_iter()
        .filter_map(timestamp)
        .max();
    let ends = [&row["ends_at"], &d["endTime"], &d["endtime"]]
        .into_iter()
        .filter_map(timestamp)
        .min();
    let mut v = json!({"course":c.key,"id":aid,"activity":aid,"type_id":kind,"title":row["title"],
        "action":action,"mode":mode,"status":row["status"],"status_code":row["status_code"],
        "starts":display_time(&json!(starts)),"ends":display_time(&json!(ends)),"starts_at":starts,"ends_at":ends,
        "requires_device":!flags.is_empty(),"requirements":flags,
        "location_required":location,"official_required":official,
        "follow_up":if kind!=74&&truth(&d["openSignOutFlag"]){json!({"kind":"签退","time":display_time(&d["signOutPublishTimeStamp"])})}else{Value::Null}});
    if let Ok(Some(radius)) = location_range {
        v["location_range"] = json!(radius);
    }
    if deleted {
        v["deleted"] = json!(true);
        v["status"] = json!("已删除");
    }
    if mode == "qr" {
        v["rotating"] = json!(
            ["ifrefreshewm", "ifRefreshEwm"]
                .iter()
                .any(|k| flag(&d[*k]) == Some(true))
        );
    }
    Ok(v)
}
pub(super) fn eligible(info: &Value) -> Result<()> {
    require(info["deleted"] != true, "CLOSED", "该活动已删除。")?;
    check_open(info)?;
    require(
        info["official_required"] == false,
        "OFFICIAL_REQUIRED",
        "本次活动需要现场验证，请按活动要求在本人设备完成。",
    )?;
    require(
        info["record_checked"] == true
            && (info["record"].is_null() || info["record"]["status_code"] == 0),
        "ALREADY_OR_UNKNOWN",
        "已存在考勤记录或未能核实，请核对后再操作。",
    )
}

/// Check the visible prompt before redeeming a position or uploading a photo.
/// A generic HTTP 200 error page is not a request for attendance materials.
pub(super) fn preflight(status: u16, page: &str, aid: &str) -> Result<()> {
    let official = || err("OFFICIAL_REQUIRED", "请在现场通过官方客户端核实当前要求。");
    if status != 200 {
        return Err(official());
    }
    require(
        serde_json::from_str::<Value>(page).is_err(),
        "UNKNOWN_PAGE",
        "预检没有返回课堂页面，未发送现场材料。",
    )?;
    let doc = scraper::Html::parse_document(page);
    let text = dom::one(&doc, "body")
        .split_whitespace()
        .collect::<String>();
    let mentions = |words: &[&str]| words.iter().any(|s| text.contains(s));
    if mentions(&[
        "开启定位",
        "开启位置服务",
        "完成验证",
        "人脸识别",
        "人脸核验",
        "人脸验证",
        "人脸认证",
        "打开学习通",
        "请在学习通",
        "请使用学习通",
        "请用学习通",
        "请在客户端",
        "请先验证",
        "蓝牙验证",
        "蓝牙核验",
        "验证设备",
        "设备验证",
        "设备核验",
        "验证码",
        "请先登录",
    ]) {
        return Err(official());
    }
    require(
        !mentions(&["二维码已过期", "二维码已失效", "请重新扫码"]),
        "QR_EXPIRED",
        "请重新读取现场二维码。",
    )?;
    require(
        !mentions(&[
            "签到已结束",
            "签退已结束",
            "活动已结束",
            "活动已删除",
            "活动不存在",
            "活动已过期",
            "尚未开始",
        ]),
        "CLOSED",
        "活动已关闭或尚未开始。",
    )?;
    require(
        !mentions(&["已签到", "已签退", "签到成功", "签退成功"]),
        "ALREADY_OR_UNKNOWN",
        "预检页显示已有考勤记录，请先核实。",
    )?;
    require(
        mentions(&["签到", "签退"])
            && !mentions(&[
                "系统繁忙",
                "系统异常",
                "请求失败",
                "访问异常",
                "签到失败",
                "签退失败",
            ]),
        "UNKNOWN_PAGE",
        "未能识别签到或签退预检页，未发送现场材料。",
    )?;
    for field in doc.select(&dom::sel("input[value]")) {
        if ["id", "name"].iter().any(|key| {
            matches!(
                dom::attr(field, key),
                "activeId" | "activeid" | "activePrimaryId"
            )
        }) {
            let actual = dom::attr(field, "value").trim();
            require(
                actual.is_empty() || actual == aid,
                "ACTIVITY_CHANGED",
                "预检页的活动编号不匹配，请重新读取。",
            )?;
        }
    }
    Ok(())
}
