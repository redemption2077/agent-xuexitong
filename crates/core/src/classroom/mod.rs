//! Only resolve activities returned for the current course. List-level userStatus is not a receipt.
mod discussion;
pub(crate) mod group;
mod live;
mod rating;
#[cfg(test)]
mod tests;

use crate::{
    auth::Client,
    catalog::{ActivityFilter, Classroom},
    common::*,
    courses::Course,
    dom,
    net::MOBILE,
    schedule::time_string,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn info(kind: i64, sub: &str) -> (&'static str, &'static str, ActivityFilter) {
    use ActivityFilter::*;
    match kind {
        2 => (
            match sub {
                "0" => "普通签到",
                "2" => "二维码签到",
                "3" => "手势签到",
                "4" => "位置签到",
                "5" => "签到码签到",
                _ => "签到",
            },
            "checkin_info",
            Attendance,
        ),
        54 => ("定时签到", "checkin_info", Attendance),
        74 => ("签退", "checkin_info", Attendance),
        4 => ("抢答", "buzz", Interaction),
        5 => ("主题讨论", "discussion", Interaction),
        11 => ("选人", "pick", Interaction),
        14 => ("问卷", "poll", Interaction),
        17 => ("直播", "live_class", All),
        23 => ("评分", "rating", Interaction),
        35 => ("分组任务", "group_task", Groups),
        40 => ("PPT 课堂", "live_class", All),
        42 => ("随堂练习", "class_quiz", Practice),
        43 => ("投票", "poll", Interaction),
        45 => ("通知", "", All),
        46 => ("学生反馈", "class_form", Interaction),
        47 => ("计时器", "", All),
        49 => ("白板", "", All),
        51 => ("同步课堂", "live_class", All),
        56 => ("超星课堂", "live_class", All),
        59 => ("抽签", "", Interaction),
        64 => ("腾讯会议", "live_class", All),
        68 => ("互动练习", "class_form", Practice),
        77 => ("AI 实践", "ai_practice", Practice),
        _ => ("活动", "", All),
    }
}
pub(crate) fn timestamp(v: &Value) -> Option<i64> {
    let t = int(v)?;
    match t {
        1_000_000_000..=9_999_999_999 => Some(t * 1000),
        1_000_000_000_000..=9_999_999_999_999 => Some(t),
        _ => None,
    }
}
pub(crate) fn display_time(v: &Value) -> String {
    time_string(&json!(timestamp(v)))
}
fn activity(row: &Value) -> Result {
    let key = first(row, &["id", "activeId"]);
    id(&key)?;
    let kind = int(&row["activeType"])
        .or_else(|| int(&row["type"]))
        .ok_or_else(unknown)?;
    let sub = string(&row["otherId"]);
    let (label, reader, category) = info(kind, &sub);
    let status = int(&row["status"]).unwrap_or(-1);
    let title = clean(&dom::plain(&string(&row["nameOne"])), 200);
    let start = display_time(&row["startTime"]);
    let end = timestamp(&row["endTime"]);
    // userStatus=1 is also returned for sessions that haven't started. Never use this flag here.
    let mut item = json!({"id":key,"type_id":kind,"type_name":label,
        "title":if title.is_empty(){label}else{&title},"category":category,
        "detail_tool":(!reader.is_empty()).then_some(format!("ax_{reader}")),
        "status_code":status,"status":match status{0=>"未开始",1=>"进行中",2=>"已结束",_=>"未知"},
        "participated":null,"subtype":sub,
        "time":if start.is_empty(){clean(&dom::plain(&string(&row["nameFour"])),96)}else{start.clone()},
        "start_time":start,"end_time":display_time(&row["endTime"]),
        "starts_at":timestamp(&row["startTime"]),"ends_at":end,
        "attend_num":int(&row["attendNum"]),"release_num":int(&row["releaseNum"])});
    if matches!(kind, 45..=47 | 68) {
        item["description"] = json!(clean(
            &dom::plain(&first(row, &["content", "nameTwo"])),
            4000
        ));
    }
    if matches!(kind, 14 | 42 | 46 | 68) {
        item["_quiz_page"] = json!(string(&row["url"]));
    }
    if matches!(kind, 17 | 40 | 51)
        && let Some((_, entry)) = row["url"].as_str().and_then(crate::liveclass::shared_url)
    {
        item["_lesson_entry"] = json!(entry.as_str());
    }
    if kind == 5 {
        item["_topic"] = json!(string(&row["extraInfo"]["topicId"]));
    }
    if kind == 77 {
        item["_ai"] = row["content"].clone();
    }
    Ok(item)
}

pub(crate) fn check_detail(c: &Course, aid: &str, d: &Value) -> Result<()> {
    require(d.is_object(), "NO_DETAIL", "未找到活动详情。")?;
    for (k, expected) in [
        ("activeId", aid),
        ("activeid", aid),
        ("courseId", c.id.as_str()),
        ("courseid", &c.id),
        ("classId", &c.class),
        ("clazzId", &c.class),
        ("clazzid", &c.class),
    ] {
        let actual = string(&d[k]);
        require(
            actual.is_empty() || actual == "0" || actual == expected,
            "ACTIVITY_CHANGED",
            "活动编号、课程或班级不匹配。",
        )?;
    }
    Ok(())
}
pub(crate) fn response(data: &Value) -> Result<&Value> {
    require(
        data.get("result").is_none_or(truth) && data["data"].is_object(),
        "NO_DETAIL",
        "未能读取活动详情，请稍后刷新。",
    )?;
    Ok(&data["data"])
}
pub(crate) fn match_revision(actual: &Value, expected: &str) -> Result<()> {
    require(
        !expected.is_empty() && actual["revision"] == expected,
        "STALE",
        "活动内容已经更新，请刷新后重新核对。",
    )
}
pub(crate) fn versioned(mut data: Value) -> Result {
    data["revision"] = json!(fingerprint(&data)?);
    Ok(data)
}
pub(crate) fn plain_input(value: &str, limit: usize) -> Result<()> {
    require(
        !value.trim().is_empty()
            && value == clean(value, limit)
            && !value.contains(['<', '>', '\r']),
        "INVALID_TEXT",
        "请输入长度合适的纯文本，不含链接凭据、控制字符或标签。",
    )
}
pub(crate) fn context(c: &Course, row: &Value) -> Value {
    json!({"course":c.key,"activity":row["id"],"title":row["title"],"type_id":row["type_id"],
        "starts":row["starts_at"],"ends":row["ends_at"],"status":row["status"],"status_code":row["status_code"]})
}
pub(crate) fn ensure_new(data: &Value) -> Result<()> {
    require(
        data["participated"] == false,
        "ALREADY_OR_UNKNOWN",
        "已有参与记录或状态不确定，请先核实。",
    )
}
pub(crate) fn label(verb: &str, c: &Course, data: &Value) -> String {
    format!(
        "{verb} · {} [{}] · {} [{}]",
        c.name,
        c.key,
        string(&data["title"]),
        string(&data["activity"])
    )
}
pub(crate) fn check_open(row: &Value) -> Result<()> {
    let ms = (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64;
    require(
        row["status_code"] == 1
            && int(&row["ends_at"]).is_none_or(|n| n > ms)
            && int(&row["starts_at"]).is_none_or(|n| n <= ms),
        "CLOSED",
        "活动不在开放时段内。",
    )
}

impl Client<'_> {
    fn activity_feed(&self, c: &Course, upcoming: bool) -> Result<Vec<Value>> {
        let raw = self
            .http
            .get(format!("{MOBILE}/v2/apis/active/student/activelist"))
            .query(&[
                ("fid", "0"),
                ("courseId", &c.id),
                ("classId", &c.class),
                ("showNotStartedActive", if upcoming { "1" } else { "0" }),
            ])
            .json()?;
        if !truth(&raw["result"]) {
            return Err(unknown());
        }
        let rows = raw["data"]["activeList"].as_array().ok_or_else(unknown)?;
        // This route has no general pagination contract. Reject explicit
        // evidence of truncation before filtering, including on a write recheck.
        let meta = &raw["data"];
        require(
            ["total", "totalCount"]
                .iter()
                .all(|key| meta[*key].is_null() || int(&meta[*key]) == Some(rows.len() as i64))
                && (meta["hasMore"].is_null()
                    || matches!(string(&meta["hasMore"]).as_str(), "false" | "0")),
            "INCOMPLETE",
            "课堂列表还有未读取的记录，不能核实当前活动。",
        )?;
        // Empty-id non-interactive headers (e.g. task collections) cannot be submitted.
        let mut items = vec![];
        for row in rows {
            if first(row, &["id", "activeId"]).is_empty() && int(&row["activeType"]) == Some(0) {
                continue;
            }
            check_detail(c, &first(row, &["id", "activeId"]), row)?;
            items.push(activity(row)?)
        }
        Ok(items)
    }
    pub fn activity(&self, c: &Course, aid: &str, writing: bool) -> Result {
        id(aid)?;
        let mut rows = self
            .activity_feed(c, !writing)?
            .into_iter()
            .filter(|r| r["id"] == aid);
        let missing = || err("ACTIVITY_MISSING", "未找到该课程的唯一活动。");
        let row = rows.next().ok_or_else(missing)?;
        if rows.next().is_some() {
            return Err(missing());
        }
        if writing {
            check_open(&row)?
        }
        Ok(row)
    }
    pub(crate) fn list_for(
        &self,
        c: &Course,
        ongoing: bool,
        category: ActivityFilter,
    ) -> Result<Vec<Value>> {
        let mut rows = self.activity_feed(c, !ongoing)?;
        rows.retain(|r| {
            (!ongoing || r["status_code"] == 1)
                && (category == ActivityFilter::All || r["category"] == json!(category))
        });
        let mut seen = BTreeSet::new();
        require(
            rows.iter().all(|r| seen.insert(string(&r["id"]))),
            "AMBIGUOUS",
            "活动列表存在重复编号，请重新读取。",
        )?;
        Ok(rows)
    }
    pub fn activities(&self, course: &str, ongoing: bool) -> Result {
        let c = self.course(course)?;
        Ok(json!(self.list_for(&c, ongoing, ActivityFilter::All)?))
    }
    pub fn classroom(&self, q: Classroom) -> Result {
        let courses = if q.course.is_empty() {
            self.scoped()?
        } else {
            vec![self.course(&q.course)?]
        };
        let mut items = Vec::new();
        let mut errors = vec![];
        for (index, c) in courses.iter().skip(q.offset).take(q.limit).enumerate() {
            if index > 0 {
                self.pause(180);
            }
            match self.list_for(c, q.ongoing, q.category) {
                Ok(rows) => {
                    for mut row in rows {
                        row["course"] = json!(c);
                        items.push(row);
                    }
                }
                Err(e) if e.fatal() => return Err(e),
                Err(e) => errors.push(json!({"course":c.key,"reason":e.code})),
            }
        }
        items.sort_by_key(|a| {
            let t = int(&a["starts_at"]).unwrap_or(0);
            match int(&a["status_code"]) {
                Some(1) => (0, int(&a["ends_at"]).unwrap_or(i64::MAX), -t),
                Some(0) => (1, t, 0),
                _ => (2, -t, 0),
            }
        });
        let next = q.offset.saturating_add(q.limit);
        Ok(
            json!({"items":items,"errors":errors,"total_courses":courses.len(),"coverage":"returned_activity_lists",
            "next_offset":(next<courses.len()).then_some(next),
            "complete":errors.is_empty()&&q.offset==0&&next>=courses.len()}),
        )
    }
    pub(crate) fn typed_activity(&self, c: &Course, aid: &str, kind: i64, write: bool) -> Result {
        let row = self.activity(c, aid, write)?;
        require(
            row["type_id"] == kind,
            "WRONG_ACTIVITY",
            "请选择对应类型的课堂活动。",
        )?;
        Ok(row)
    }
    pub(crate) fn own_attend(&self, c: &Course, aid: &str, d: &Value) -> Result<Option<bool>> {
        let Some(p) = d.get("pptUserAttend") else {
            return Ok(None);
        };
        if p.is_null()
            || p == false
            || p == 0
            || p.as_array().is_some_and(Vec::is_empty)
            || p.as_object().is_some_and(|s| s.is_empty())
        {
            return Ok(Some(false));
        }
        check_detail(c, aid, p)?;
        require(
            ["uid", "puid", "userId"]
                .iter()
                .all(|k| p[*k].is_null() || p[*k] == "" || string(&p[*k]) == self.who.uid),
            "ACCOUNT_CHANGED",
            "活动参与记录与当前账号不符。",
        )?;
        Ok(if truth(&p["isdelete"]) {
            None
        } else if int(&p["status"]).is_some_and(|v| v > 0) || timestamp(&p["submittime"]).is_some()
        {
            Some(true)
        } else {
            None
        })
    }
}

pub(crate) fn check_active(c: &Course, row: &Value, active: &Value, write: bool) -> Result<()> {
    let aid = string(&row["id"]);
    check_detail(c, &aid, active)?;
    require(
        (active["id"].is_null() || string(&active["id"]) == aid)
            && (active["activeType"].is_null()
                || int(&active["activeType"]) == int(&row["type_id"])),
        "ACTIVITY_CHANGED",
        "活动类型或详情编号不符。",
    )?;
    if write {
        require(
            (active["status"].is_null() || int(&active["status"]) == Some(1))
                && timestamp(&active["endTime"]).is_none_or(|n| n > now() * 1000)
                && !truth(&active["isdelete"]),
            "CLOSED",
            "该活动已关闭。",
        )?;
    }
    Ok(())
}
