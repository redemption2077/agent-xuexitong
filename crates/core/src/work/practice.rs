//! Only resolve an AI practice supplied by the enrolled course's own activity feed.
//! The student enters a dedicated official page. No answer is generated or submitted.
use super::*;
const ANSWER: &str = "/mooc2-ans/ai-evaluate/v2/answer";
const CHAT: &str = "/mooc2-ans-vue/situationalDialogue";
const HOST: &str = "https://mooc2-ans.chaoxing.com";

fn parsed(v: &Value) -> Result<Value> {
    let data = match v {
        Value::Object(_) => v.clone(),
        Value::String(s) if !s.is_empty() && s.len() <= 128 * 1024 => {
            serde_json::from_str(s).map_err(|_| unknown())?
        }
        Value::Null => json!({}),
        _ => return Err(unknown()),
    };
    if data.is_object() {
        Ok(data)
    } else {
        Err(unknown())
    }
}
fn scope(c: &Course, aid: &str, v: &Value) -> Result<()> {
    for (field, want) in [
        ("courseId", &c.id[..]),
        ("courseid", &c.id),
        ("classId", &c.class),
        ("clazzId", &c.class),
        ("clazzid", &c.class),
        ("classid", &c.class),
        ("activeId", aid),
        ("cpi", &c.cpi),
    ] {
        require(
            v[field].is_null() || v[field] == "" || string(&v[field]) == want,
            "TARGET_CHANGED",
            "AI 实践与当前课程、班级或活动不符。",
        )?;
    }
    Ok(())
}
fn relation(s: &str) -> bool {
    static UUID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$").unwrap());
    UUID.is_match(s)
}
pub(crate) fn ai_practice_url(c: &Course, row: &Value) -> Result<Option<Url>> {
    if row["type_id"] != 77 {
        return Ok(None);
    }
    let aid = string(&row["id"]);
    id(&aid)?;
    let raw = parsed(&row["_ai"])?;
    let config = parsed(&raw["sourceConfig"])?;
    scope(c, &aid, &raw)?;
    scope(c, &aid, &config)?;
    let kind = int(&config["libraryType"]);
    let mut key = string(&config["publishRelationUuid"]);
    let mut path = match kind {
        Some(0) => CHAT,
        Some(1 | 2 | 4) => ANSWER,
        None if !key.is_empty() => ANSWER,
        _ => "",
    };
    if let Some(link) = raw["stuUrl"].as_str().filter(|s| !s.is_empty()) {
        let url = join(HOST, link, false)?;
        require(
            url.host_str() == Some("mooc2-ans.chaoxing.com"),
            "TARGET_CHANGED",
            "AI 实践地址不属于官方课程站点。",
        )?;
        for (k, v) in [
            ("courseid", &c.id[..]),
            ("clazzid", &c.class),
            ("classid", &c.class),
            ("activeid", &aid),
            ("cpi", &c.cpi),
        ] {
            require(
                dom::param(&url, k)?.is_none_or(|v2| v2.is_empty() || v2 == v),
                "TARGET_CHANGED",
                "AI 实践地址与当前课程不一致。",
            )?;
        }
        if let Some(uuid) = dom::param(&url, "publishRelationUuid")? {
            require(
                matches!(url.path(), ANSWER | CHAT) && (key.is_empty() || key == uuid),
                "TARGET_CHANGED",
                "AI 实践发布记录不一致。",
            )?;
            key = uuid;
        }
        if matches!(url.path(), ANSWER | CHAT) {
            require(
                kind.is_none() || path == url.path(),
                "TARGET_CHANGED",
                "AI 实践入口类型不一致。",
            )?;
            path = if url.path() == CHAT { CHAT } else { ANSWER };
        }
    }
    if key.is_empty() || path.is_empty() {
        return Ok(None);
    }
    require(
        relation(&key)
            && [&c.id, &c.class, &c.cpi]
                .iter()
                .all(|s| is_id(s) && *s != "0"),
        "NO_PRACTICE",
        "AI 实践入口信息不完整。",
    )?;
    Url::parse_with_params(
        &format!("{HOST}{path}"),
        [
            ("courseid", &c.id),
            ("clazzid", &c.class),
            ("cpi", &c.cpi),
            ("publishRelationUuid", &key),
        ],
    )
    .map(Some)
    .map_err(|_| bad())
}

fn practice_type(c: &Course, row: &Value) -> Result<Value> {
    let entry = ai_practice_url(c, row)?;
    let cfg = parsed(&parsed(&row["_ai"])?["sourceConfig"])?;
    let mode = match int(&cfg["libraryType"]) {
        Some(0) => "情境对话",
        Some(1) => "作品分析",
        Some(2) => "闯关练习",
        Some(4) => "代码练习",
        _ if entry.as_ref().is_some_and(|u| u.path() == CHAT) => "情境对话",
        _ => "AI 实践",
    };
    Ok(
        json!({"activity_id":row["id"],"title":row["title"],"status":row["status"],"mode":mode,
        "start_time":row["start_time"],"end_time":row["end_time"],"can_open":entry.is_some()&&row["status_code"]==1}),
    )
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && (0.0..=10000.).contains(n))
}
fn own_record(c: &Course, aid: &str, uid: &str, relation: &str, v: &Value) -> Result<()> {
    require(v.is_object(), "NO_PRACTICE", "未识别本人练习记录。")?;
    scope(c, aid, v)?;
    for key in ["puid", "uid", "currentPuid", "answerPuid"] {
        require(
            v[key].is_null() || v[key] == "" || string(&v[key]) == uid,
            "ACCOUNT_CHANGED",
            "练习记录与本人账号不一致。",
        )?;
    }
    require(
        v["publishRelationUuid"].is_null() || v["publishRelationUuid"] == relation,
        "TARGET_CHANGED",
        "AI 实践记录不属于该次活动。",
    )
}
fn feedback(c: &Course, aid: &str, uid: &str, relation: &str, raw: &Value) -> Result {
    require(
        ["result", "success"]
            .iter()
            .all(|k| raw.get(k).is_none_or(truth))
            && raw
                .get("status")
                .is_none_or(|v| truth(v) || int(v) == Some(200)),
        "NO_PRACTICE",
        "平台未提供可查看的 AI 实践记录。",
    )?;
    let d = &raw["data"];
    own_record(c, aid, uid, relation, d)?;
    let count = int(&d["answerCount"]).filter(|n| *n >= 0);
    let scored = int(&d["scoreCount"]).filter(|n| *n >= 0);
    let remaining = int(&d["remainAnswerCount"]).filter(|n| *n >= 0);
    let score = number(&d["answerScore"]);
    let threshold = number(&d["publishSetting"]["reachStandard"]).filter(|v| *v > 0.);
    let mut records = Vec::new();
    if let Some(rows) = d["answerRecords"].as_array() {
        require(rows.len() <= 500, "TOO_LARGE", "AI 实践记录数量过多。")?;
        for row in rows {
            own_record(c, aid, uid, relation, row)?;
            records.push(json!({"number":records.len()+1,"score":number(&row["score"]),"status_code":int(&row["status"])}));
        }
    }
    let attempt = !records.is_empty()
        || count.is_some_and(|n| n > 0)
        || scored.is_some_and(|n| n > 0)
        || !string(&d["answerUuid"]).is_empty();
    let mut extensions = BTreeSet::new();
    if let Some(rows) = d["rules"].as_array() {
        for r in rows.iter().take(48) {
            if let Some(values) = r["extensions"].as_array() {
                for s in values.iter().take(32).filter_map(Value::as_str) {
                    let ext = s.trim().trim_start_matches('.');
                    if (1..=12).contains(&ext.len())
                        && ext.bytes().all(|b| b.is_ascii_alphanumeric())
                    {
                        extensions.insert(ext.to_ascii_lowercase());
                    }
                }
            }
        }
    }
    require(
        count.is_some()
            || attempt
            || remaining.is_some()
            || scored.is_some()
            || score.is_some()
            || threshold.is_some()
            || !extensions.is_empty(),
        "NO_PRACTICE",
        "页面暂未显示本人练习信息。",
    )?;
    Ok(
        json!({"attempted":if attempt{Some(true)}else{count.map(|_|false)},"answer_count":count,"remaining":remaining,
      "score_count":scored,"score":score,"threshold":threshold,
      "meets_score":score.zip(threshold).filter(|_|attempt).map(|(a,b)|a>=b),"attempts":records,"extensions":extensions}),
    )
}
impl Client<'_> {
    pub(crate) fn ai_practice(&self, course: &str, aid: &str) -> Result {
        let c = self.course(course)?;
        if aid.is_empty() {
            let activities = self.activities(&c.key, false)?;
            let mut items = vec![];
            for row in activities
                .as_array()
                .ok_or_else(unknown)?
                .iter()
                .filter(|a| a["type_id"] == 77)
            {
                let display=practice_type(&c,row).unwrap_or_else(|_|json!({"activity_id":row["id"],"title":row["title"],
                    "mode":"AI 实践","status":row["status"],"can_open":false,"reason":"未核实学生入口。"}));
                items.push(display);
            }
            return Ok(json!({"course":c,"items":items}));
        }
        let row = self.typed_activity(&c, aid, 77, false)?;
        let mut view = practice_type(&c, &row)?;
        view["course"] = json!(c);
        let Some(entry) = ai_practice_url(&c, &row)? else {
            view["reason"] = json!("此活动没有提供可核对的学生实践入口。");
            return Ok(view);
        };
        if row["status_code"] == 0 {
            view["reason"] = json!("该实践尚未开放。");
            return Ok(view);
        }
        let relation = dom::param(&entry, "publishRelationUuid")?.ok_or_else(unknown)?;
        let response = self
            .http
            .get(format!("{HOST}{ANSWER}/load-data"))
            .query(&[
                ("courseid", c.id.as_str()),
                ("clazzid", &c.class),
                ("cpi", &c.cpi),
                ("publishRelationUuid", &relation),
                ("recordUuid", ""),
            ])
            .header("Referer", entry.as_str())
            .single()
            .send()?;
        require(
            response.status == 200,
            "NO_PRACTICE",
            "AI 实践详情入口发生变化。",
        )?;
        match feedback(&c, aid, &self.who.uid, &relation, &response.json()?) {
            Ok(record) => view["record"] = record,
            Err(e) if e.code == "NO_PRACTICE" => view["reason"] = json!(e.message),
            Err(e) => return Err(e),
        }
        Ok(view)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn practice_score_and_materials_are_not_submission_claims() {
        let (core, wire) = crate::Core::simulated().unwrap();
        let list = core.call("ai_practice", json!({"course":"11:21"}));
        assert_eq!(list["data"]["items"].as_array().unwrap().len(), 2);
        for (id, mode) in [("771", "作品分析"), ("772", "情境对话")] {
            let result = core.call("ai_practice", json!({"course":"11:21","activity_id":id}));
            assert_eq!(result["ok"], true, "{result}");
            assert_eq!(result["data"]["mode"], mode);
            assert_eq!(result["data"]["can_open"], true);
            for secret in [
                "publishRelationUuid",
                "sourceConfig",
                "00000000-1111",
                "example-private",
                "chaoxing.com",
            ] {
                assert!(!result.to_string().contains(secret));
            }
            let record = &result["data"]["record"];
            if id == "771" {
                assert_eq!(record["attempted"], true);
                assert_eq!(record["score"], 0.0);
                assert_eq!(record["meets_score"], false);
                assert_eq!(record["extensions"], json!(["jpg", "png"]));
            } else {
                assert_eq!(record["attempted"], false);
                assert!(record["meets_score"].is_null());
                assert!(record["score"].is_null());
            }
        }
        assert_eq!(
            core.call("ai_practice", json!({"course":"11:21","activity_id":"66"}))["error"]["code"],
            "WRONG_ACTIVITY"
        );
        assert_eq!(wire.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
    }
    #[test]
    fn practice_entry_cannot_escape_the_enrolled_class() {
        let c = Course {
            key: "11:21".into(),
            name: "课程".into(),
            teacher: String::new(),
            id: "11".into(),
            class: "21".into(),
            cpi: "300".into(),
        };
        let key = "00000000-1111-4222-8333-111111111111";
        let row = json!({"id":"771","type_id":77,"_ai":{"sourceConfig":{"courseId":11,"clazzId":21,"libraryType":1,"publishRelationUuid":key}}});
        let url = ai_practice_url(&c, &row).unwrap().unwrap();
        assert_eq!(url.path(), ANSWER);
        for change in [
            url.as_str().replace("clazzid=21", "clazzid=31"),
            url.as_str().replace("mooc2-ans.", "groupweb."),
            format!("{url}&courseId=11"),
            url.as_str().replace("111111111111", "111111111112"),
        ] {
            let mut altered = row.clone();
            altered["_ai"]["stuUrl"] = json!(change);
            assert!(ai_practice_url(&c, &altered).is_err());
        }
        let wrong = json!({"data":{"answerRecords":[{"puid":555,"score":100}]}});
        assert!(feedback(&c, "771", "101", key, &wrong).is_err());
    }
}
