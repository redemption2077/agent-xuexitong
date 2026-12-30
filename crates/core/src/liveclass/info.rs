//! Read-only chapter metadata. Status codes here are different from the activity feed.
use super::*;
use serde_json::Map;

const BASE: &str = "https://mooc1-2.chaoxing.com/ananas";
const REFERER: &str = "https://mooc1-2.chaoxing.com/ananas/modules/live/index.html";

fn number(card: &Value) -> Result<String> {
    let direct = string(&card["_live_id"]);
    let job = string(&card["job_id"]);
    let found = if direct.is_empty() || direct == "0" {
        job.strip_prefix("live-").unwrap_or_default()
    } else {
        &direct
    };
    require(
        is_id(found) && !found.starts_with('0'),
        "LIVE_ID_MISSING",
        "直播卡片未提供可识别的房间编号。",
    )?;
    Ok(found.to_owned())
}

fn check_success(raw: &Value) -> Result<()> {
    require(
        raw.is_object()
            && ["result", "success", "status"]
                .iter()
                .all(|key| raw.get(*key).is_none_or(truth)),
        "NO_LIVE_INFO",
        "目前无法读取直播信息。",
    )
}

fn summary(
    raw: &Value,
    c: &Course,
    ch: &str,
    uid: &str,
    room: &str,
    job: &str,
) -> Result<Map<String, Value>> {
    check_success(raw)?;
    let detail = &raw["temp"]["data"];
    require(detail.is_object(), "NO_LIVE_INFO", "直播状态暂不可用。")?;
    for (keys, want) in [
        (&["courseId", "courseid"][..], c.id.as_str()),
        (&["classId", "clazzId", "clazzid"], c.class.as_str()),
        (&["knowledgeid", "knowledgeId"], ch),
        (&["liveId", "liveid"], room),
        (&["jobid", "jobId"], job),
    ] {
        for key in keys {
            if let Some(value) = detail.get(*key).filter(|v| !v.is_null() && *v != "") {
                require(
                    string(value) == want,
                    "CHAPTER_CHANGED",
                    "直播和当前课程、房间或任务信息不一致。",
                )?;
            }
        }
    }
    // User identity on the response envelope, when supplied, must be the viewer.
    // Stream authors in temp.data are not the viewer.
    for key in ["userid", "userId", "puid"] {
        if let Some(value) = raw.get(key).filter(|v| !v.is_null()) {
            require(
                string(value) == uid,
                "ACCOUNT_CHANGED",
                "直播观看记录与当前账号不一致。",
            )?;
        }
    }
    let (phase, status, replay) = match (int(&detail["liveStatus"]), int(&detail["ifReview"])) {
        (Some(0), _) => ("upcoming", "未开始", None),
        (Some(1), _) => ("live", "直播中", None),
        (Some(4), Some(0)) => ("replay", "可回放", Some(true)),
        (Some(4), Some(1)) => ("no_replay", "未开放回看", Some(false)),
        (Some(4), _) => ("ended", "已结束", None),
        _ => ("unknown", "状态待核实", None),
    };
    let duration = int(&detail["duration"]).filter(|s| *s > 0);
    let watched = int(&detail["playbackTimelong"])
        .or_else(|| int(&detail["timeLong"]))
        .filter(|ms| *ms >= 0)
        .map(|ms| ms / 1000);
    let percent = detail["percentValue"]
        .as_f64()
        .or_else(|| detail["percentValue"].as_str()?.parse().ok())
        .filter(|n| (0.0..=100.0).contains(n));
    let mut data = Map::new();
    let title = clean(
        &dom::plain(detail["title"].as_str().unwrap_or_default()),
        180,
    );
    if !title.is_empty() {
        data.insert("title".into(), json!(title));
    }
    data.insert("phase".into(), json!(phase));
    data.insert("status".into(), json!(status));
    data.insert("replay_allowed".into(), json!(replay));
    data.insert("duration_seconds".into(), json!(duration));
    data.insert("watched_seconds".into(), json!(watched));
    data.insert("percent".into(), json!(percent));
    data.insert(
        "can_open".into(),
        json!(!matches!(phase, "no_replay" | "upcoming")),
    );
    if let Some(note) = match phase {
        "no_replay" => Some("本场直播已结束，发布人未开放回看。"),
        "upcoming" => Some("直播尚未开始，请在开播后刷新。"),
        "ended" => Some("本场直播已结束，回看权限请在章节原页确认。"),
        _ => None,
    } {
        data.insert("guide".into(), json!(note));
    }
    Ok(data)
}

fn info_json(plan: crate::net::Plan<'_>) -> Result {
    let response = plan.single().send()?;
    require(
        response.status == 200,
        "NO_LIVE_INFO",
        "直播信息发生跳转，不能据此判断观看状态。",
    )?;
    response.json()
}

impl Client<'_> {
    pub(super) fn live_metadata(
        &self,
        c: &Course,
        ch: &str,
        card: &Value,
    ) -> Result<(Map<String, Value>, String)> {
        let mut room = number(card)?;
        let job = string(&card["_live_job"]);
        require(
            job.len() <= 180
                && job
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._:".contains(&b)),
            "LIVE_ID_MISSING",
            "无法安全识别直播任务编号。",
        )?;
        let get = |path: &str| {
            self.http
                .get(format!("{BASE}/live/{path}"))
                .header("Referer", REFERER)
                .header("X-Requested-With", "XMLHttpRequest")
        };
        if room.len() < 16 {
            let old = info_json(get("getnewliveid").query(&[("oliveid", &room)]))?;
            check_success(&old)?;
            let converted = string(&old["newLiveId"]);
            require(
                is_id(&converted) && !converted.starts_with('0'),
                "NO_LIVE_INFO",
                "无法核对旧版直播编号。",
            )?;
            room = converted;
        }
        let raw = info_json(get("liveinfo").query(&[
            ("liveid", room.as_str()),
            ("userid", self.who.uid.as_str()),
            ("clazzid", &c.class),
            ("knowledgeid", ch),
            ("courseid", &c.id),
            ("jobid", &job),
            ("ut", "s"),
        ]))?;
        Ok((summary(&raw, c, ch, &self.who.uid, &room, &job)?, room))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_permission_does_not_come_from_ended_or_watched_time() {
        let c = Course {
            key: "11:21".into(),
            id: "11".into(),
            class: "21".into(),
            cpi: "300".into(),
            name: "示例".into(),
            teacher: String::new(),
        };
        let parse = |raw: &Value| summary(raw, &c, "102", "101", "42", "live-42");
        for (code, flag, phase, allowed) in [
            (0, 0, "upcoming", false),
            (1, 1, "live", true),
            (4, 0, "replay", true),
            (4, 1, "no_replay", false),
            (4, 2, "ended", true),
            (8, 0, "unknown", true),
        ] {
            let raw = json!({"status":true,"temp":{"data":{"liveId":42,"liveStatus":code,"ifReview":flag,"percentValue":100,"playbackTimelong":8700,"viewUrl":"private"}}});
            let parsed = parse(&raw).unwrap();
            assert_eq!(parsed["phase"], phase);
            assert_eq!(parsed["can_open"], allowed);
            assert_eq!(parsed["watched_seconds"], 8);
            assert!(!json!(parsed).to_string().contains("private"));
        }
        for bad in [
            json!({"status":false,"temp":{"data":{"liveStatus":1}}}),
            json!({"userid":"202","temp":{"data":{"liveId":42}}}),
            json!({"temp":{"data":{"liveId":"43"}}}),
            json!({"temp":{"data":{"clazzId":22}}}),
            json!({"temp":{"data":{"knowledgeId":103}}}),
            json!({"temp":{"data":{"jobId":"other"}}}),
        ] {
            assert!(parse(&bad).is_err());
        }
        let parsed = parse(&json!({"temp":{"data":{"percentValue":120,"timeLong":-1}}})).unwrap();
        assert!(parsed["watched_seconds"].is_null() && parsed["percent"].is_null());
    }
}
