//! The per-user attendance register has its own state codes. The generic feed does not.
use super::*;
use crate::classroom::display_time;
use std::collections::BTreeSet;

fn date(value: &Value) -> Option<String> {
    let stamp = display_time(value);
    if !stamp.is_empty() {
        return Some(stamp);
    }
    let raw = value.as_str()?.trim();
    if raw.is_empty() || raw == "0" || raw == "-1" || raw == "--" {
        return None;
    }
    // Localized strings (including month/day without year) are display data, never timestamps.
    (raw.len() <= 48 && raw.bytes().any(|s| s.is_ascii_digit())).then(|| clean(raw, 48))
}
fn state(code: i64) -> (&'static str, Option<bool>) {
    match code {
        0 => ("未签到", Some(false)),
        1 => ("已签到", Some(true)),
        2 => ("教师代签", Some(true)),
        4 => ("请假", None),
        5 => ("缺勤", Some(false)),
        7 => ("病假", None),
        8 => ("事假", None),
        9 => ("迟到", Some(true)),
        10 => ("早退", None),
        11 => ("已过期", Some(false)),
        12 => ("公假", None),
        _ => ("待核实", None),
    }
}
fn record_state(code: i64, kind: Option<i64>) -> (&'static str, Option<bool>) {
    match (kind, code) {
        (Some(74), 0) => ("未签退", Some(false)),
        (Some(74), 1) => ("已签退", Some(true)),
        // "Late" is a check-in result. It does not attest to a sign-out.
        (Some(74), 9) => ("待核实", None),
        _ => state(code),
    }
}

fn check_owner(record: &Value, uid: &str) -> Result<()> {
    require(
        ["puid", "uid", "userId"]
            .iter()
            .all(|key| record[*key].is_null() || string(&record[*key]) == uid),
        "ACCOUNT_CHANGED",
        "记录与本人不匹配。",
    )
}
fn decode(c: &Course, uid: &str, data: &Value) -> Result {
    let data = crate::classroom::response(data)?;
    check_owner(data, uid)?;
    let records = data["list"].as_array().ok_or_else(unknown)?;
    let total = int(&data["total"]).and_then(|n| usize::try_from(n).ok());
    let mut seen = BTreeSet::new();
    let mut items = vec![];
    let mut counts = BTreeMap::<&str, usize>::new();
    for rec in records {
        let aid = first(rec, &["activeid", "activeId"]);
        id(&aid)?;
        crate::classroom::check_detail(c, &aid, rec)?;
        check_owner(rec, uid)?;
        require(
            seen.insert(aid.clone()),
            "AMBIGUOUS",
            "考勤列表中同一活动出现多次。",
        )?;
        let code = int(&rec["userStatus"]).unwrap_or(-1);
        let kind = int(&rec["activeType"]);
        require(
            rec["activeType"].is_null() || kind.is_some(),
            "UNKNOWN_PAGE",
            "无法识别考勤记录类型。",
        )?;
        let (label, joined) = record_state(code, kind);
        *counts.entry(label).or_default() += 1;
        items.push(
            json!({"activity_id":aid,"title":clean(&crate::dom::plain(&string(&rec["name"])),200),
            "type_id":kind,"status_code":code,"status":label,"participated":joined,
            "started":date(&rec["starttime"]),"submitted_at":date(&rec["submittime"])}),
        );
    }
    Ok(
        json!({"course":c.key,"items":items,"counts":counts,"total":total,"complete":total==Some(items.len())}),
    )
}
impl Client<'_> {
    pub(crate) fn attendance(&self, c: &Course) -> Result {
        let origin = url::Url::parse_with_params(
            &format!("{MOBILE}/page/active/stuActiveList"),
            [("courseId", &c.id), ("classId", &c.class), ("cpi", &c.cpi)],
        )
        .map_err(|_| bad())?;
        let res = self
            .http
            .get(format!("{MOBILE}/v2/apis/signStat/getActiveList"))
            .query(&[
                ("classId", c.class.as_str()),
                ("courseId", &c.id),
                ("puid", &self.who.uid),
                ("duid", ""),
                ("denc", ""),
                ("pageSize", "9999"),
            ])
            .header("Referer", origin.as_str())
            .single()
            .json()?;
        decode(c, &self.who.uid, &res)
    }
    pub(super) fn record(&self, c: &Course, info: &Value) -> Result {
        let data = self.attendance(c)?;
        let row = data["items"]
            .as_array()
            .and_then(|rows| rows.iter().find(|a| a["activity_id"] == info["id"]));
        if let Some(row) = row {
            require(
                row["type_id"].is_null() || row["type_id"] == info["type_id"],
                "ACTIVITY_CHANGED",
                "本人考勤记录与当前活动类型不符。",
            )?;
            let mut record = row.clone();
            if row["type_id"].is_null() {
                let (label, joined) = record_state(
                    int(&row["status_code"]).ok_or_else(unknown)?,
                    int(&info["type_id"]),
                );
                record["status"] = json!(label);
                record["participated"] = json!(joined);
            }
            return Ok(record);
        }
        require(
            data["complete"] == true,
            "INCOMPLETE_LIST",
            "考勤列表不完整，找不到该活动的本人记录。",
        )?;
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leave_and_manual_are_distinct() {
        assert_eq!(state(2), ("教师代签", Some(true)));
        assert_eq!(state(7), ("病假", None));
        assert_eq!(state(70), ("待核实", None));
        assert_eq!(
            date(&json!("2026-08-31 19:30:28")).as_deref(),
            Some("2026-08-31 19:30:28")
        );
    }

    #[test]
    fn register_preserves_signout_and_checks_explicit_owner_aliases() {
        let c = Course {
            key: "11:21".into(),
            id: "11".into(),
            class: "21".into(),
            cpi: "300".into(),
            name: "示例".into(),
            teacher: String::new(),
        };
        let mut data = json!({"result":1,"data":{"puid":201,"total":"3","list":[
            {"activeid":"55","userStatus":"9","activeType":2,"uid":"201","starttime":"02-28 12:30"},
            {"activeId":56,"userStatus":0,"activeType":"74","userId":201},
            {"activeid":57,"userStatus":9,"activeType":74}
        ]}});
        let view = decode(&c, "201", &data).unwrap();
        assert_eq!(view["complete"], true);
        assert_eq!(view["counts"]["未签退"], 1);
        assert_eq!(view["items"][0]["started"], "02-28 12:30");
        assert_eq!(view["items"][0]["participated"], true);
        assert!(view["items"][2]["participated"].is_null());
        data["data"]["list"][0]["userId"] = json!("202");
        assert_eq!(
            decode(&c, "201", &data).unwrap_err().code,
            "ACCOUNT_CHANGED"
        );
    }
}

// REAL_REDACTED. The same personal register can contain teacher-recorded
// check-ins and rows without any userStatus or submission timestamp.
#[test]
fn missing_fields_are_unknown_even_in_a_complete_attendance_register() {
    let c = Course {
        key: "11:21".into(),
        id: "11".into(),
        class: "21".into(),
        cpi: "22".into(),
        name: "示例".into(),
        teacher: String::new(),
    };
    let body = json!({"result":1,"data":{"page":1,"pageNum":1,"pageSize":20,"total":3,"list":[
        {"activeid":51,"activeType":2,"userStatus":1,"submittime":"01-01 12:00"},
        {"activeid":52,"activeType":2,"userStatus":2,"submittime":"01-01 12:01"},
        {"activeid":53,"activeType":2}
    ]}});
    let v = decode(&c, "101", &body).unwrap();
    assert_eq!(v["complete"], true);
    assert_eq!(v["counts"], json!({"已签到":1,"教师代签":1,"待核实":1}));
    assert_eq!(v["items"][1]["participated"], true);
    assert!(v["items"][2]["participated"].is_null());
    assert!(v["items"][2]["submitted_at"].is_null());
}
