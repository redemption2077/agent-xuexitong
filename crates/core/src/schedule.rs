//! Calendar dates are computed in the school's UTC+08 time, independent of VPS locale.
use crate::{auth::Client, catalog::View, common::*};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use time::{Date, Duration, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

pub(crate) fn china() -> UtcOffset {
    UtcOffset::from_hms(8, 0, 0).expect("UTC+08")
}
pub(crate) fn beijing() -> OffsetDateTime {
    OffsetDateTime::now_utc().to_offset(china())
}
fn clock(s: &str) -> Option<Time> {
    let (h, m) = s.trim().split_once(':')?;
    if m.len() != 2 || h.len() > 2 {
        return None;
    }
    Time::from_hms(h.parse().ok()?, m.parse().ok()?, 0).ok()
}
pub(crate) fn parse_time(s: &str) -> Option<PrimitiveDateTime> {
    let mut parts = s.split_whitespace();
    let mut date = parts.next()?.split('-');
    let day = Date::from_calendar_date(
        date.next()?.parse().ok()?,
        date.next()?.parse::<u8>().ok()?.try_into().ok()?,
        date.next()?.parse().ok()?,
    )
    .ok()?;
    let tm = clock(parts.next()?)?;
    (date.next().is_none() && parts.next().is_none()).then_some(day.with_time(tm))
}
pub(crate) fn iso(t: PrimitiveDateTime) -> String {
    format!(
        "{}T{:02}:{:02}:{:02}",
        t.date(),
        t.hour(),
        t.minute(),
        t.second()
    )
}
pub(crate) fn calendar_stamp(t: OffsetDateTime) -> String {
    let v = t.to_offset(UtcOffset::UTC);
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        v.year(),
        v.month() as u8,
        v.day(),
        v.hour(),
        v.minute(),
        v.second()
    )
}
fn minute(t: Time) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}
pub(crate) fn local_ms(v: &Value) -> Option<OffsetDateTime> {
    let ms = int(v)?;
    if ms < 1_000_000_000_000 {
        return None;
    }
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .ok()?
        .checked_to_offset(china())
}
pub(crate) fn time_string(v: &Value) -> String {
    local_ms(v)
        .map(|t| format!("{} {}", t.date(), minute(t.time())))
        .unwrap_or_default()
}

#[derive(Serialize, Debug)]
struct Lesson {
    #[serde(skip_serializing_if = "String::is_empty")]
    course_key: String,
    name: String,
    day: String,
    weekday: u32,
    first: u32,
    last: u32,
    start: String,
    end: String,
    room: String,
    teacher: String,
}
#[derive(Serialize, Debug)]
struct Schedule {
    week: usize,
    lessons: Vec<Lesson>,
    #[serde(rename = "max_week")]
    max: usize,
    #[serde(skip)]
    first_date: Option<Date>,
}
fn section(t: &str) -> Option<(String, String)> {
    let (a, b) = t.split_once('-')?;
    let (start, end) = (clock(a)?, clock(b)?);
    (end > start).then(|| (minute(start), minute(end)))
}
fn parse(raw: &Value, requested: usize) -> Result<Schedule> {
    if !truth(&raw["result"]) {
        return Err(unknown());
    }
    let base = &raw["data"]["curriculum"];
    if !base.is_object() {
        return Err(unknown());
    }
    let max = int(&base["maxWeek"]).unwrap_or(25).clamp(1, 36) as usize;
    let week = if requested != 0 {
        requested
    } else {
        int(&base["realCurrentWeek"])
            .filter(|i| *i > 0)
            .or_else(|| int(&base["currentWeek"]))
            .unwrap_or(0)
            .clamp(0, 60) as usize
    };
    let sections = base["lessonTimeConfigArray"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().and_then(section))
        .collect::<Vec<_>>();
    let first_date = local_ms(&base["firstWeekDate"])
        .or_else(|| local_ms(&base["firstWeekDateReal"]))
        .map(|dt| dt.date());
    let mut lessons = vec![];
    for row in raw["data"]["lessonArray"].as_array().ok_or_else(unknown)? {
        let position = |key: &str| {
            int(&row[key])
                .filter(|i| (1..=100).contains(i))
                .map(|i| i as u32)
        };
        let weekday = position("dayOfWeek")
            .filter(|i| *i <= 7)
            .ok_or_else(unknown)?;
        let first = position("beginNumber").ok_or_else(unknown)?;
        let last = first + position("length").unwrap_or(1) - 1;
        let day = first_date
            .filter(|_| week > 0)
            .and_then(|d| {
                d.checked_add(Duration::days(
                    ((week - 1) * 7 + weekday as usize - 1) as i64,
                ))
            })
            .map(|d| d.to_string())
            .unwrap_or_default();
        let times = |i: u32| {
            sections
                .get((i - 1) as usize)
                .cloned()
                .flatten()
                .unwrap_or_default()
        };
        let course = first_nonempty(row, &["courseId", "courseid"]);
        let class = first_nonempty(row, &["classId", "clazzId", "clazzid"]);
        lessons.push(Lesson {
            course_key: if is_id(&course) && is_id(&class) {
                format!("{course}:{class}")
            } else {
                String::new()
            },
            name: first_nonempty(row, &["name", "displayCourseName"]),
            day,
            weekday,
            first,
            last,
            start: times(first).0,
            end: times(last).1,
            room: first_nonempty(row, &["location", "onlineLocation"]),
            teacher: string(&row["teacherName"]),
        });
    }
    lessons.sort_by_key(|l| (l.weekday, l.first));
    Ok(Schedule {
        week,
        lessons,
        max,
        first_date,
    })
}
fn first_nonempty(v: &Value, keys: &[&str]) -> String {
    first(v, keys)
}

impl Client<'_> {
    fn fetch_schedule(&self, week: usize) -> Result<Schedule> {
        let data = if week == 0 {
            BTreeMap::new()
        } else {
            BTreeMap::from([("week", week)])
        };
        let raw = self
            .http
            .post("https://kb.chaoxing.com/pc/curriculum/getMyLessons")
            .form(&data)
            .json()?;
        parse(&raw, week)
    }
    pub fn schedule(&self, week: usize, view: View) -> Result {
        require(
            week == 0 || view == View::Week,
            "BAD_WEEK",
            "查看今天或下一节课时请勿指定周次。",
        )?;
        let mut data = self.fetch_schedule(week)?;
        if view == View::Week {
            let mut out = json!(data);
            out["semester_start"] = json!(data.first_date.map(|d| d.to_string()));
            return Ok(out);
        }
        let now = beijing();
        if view == View::Today {
            let today = now.date().to_string();
            data.lessons.retain(|l| {
                if l.day.is_empty() {
                    l.weekday == u32::from(now.weekday().number_from_monday())
                } else {
                    l.day == today
                }
            });
            return Ok(json!({"date":today,"lessons":data.lessons}));
        }
        let current = format!("{} {}", now.date(), minute(now.time()));
        for i in 0..3 {
            for row in &data.lessons {
                require(
                    !row.day.is_empty() && !row.start.is_empty(),
                    "NO_TIMES",
                    "学校未返回完整节次时间，请查看周课表。",
                )?;
                if format!("{} {}", row.day, row.start) > current {
                    return Ok(json!({"lesson":row}));
                }
            }
            if i == 2 || data.week == 0 || data.week >= data.max {
                break;
            }
            data = self.fetch_schedule(data.week + 1)?;
        }
        Ok(json!({"lesson":null,"scope":"本周及接下来最多两周"}))
    }
    /// Fetch only weeks overlapping this Beijing date range. The platform
    /// exposes the current semester, so report uncovered dates explicitly.
    pub(crate) fn schedule_range(&self, from: Date, to: Date) -> Result {
        let current = self.fetch_schedule(0)?;
        let first = current
            .first_date
            .ok_or_else(|| err("NO_TIMES", "学校未返回学期起始日期，无法按日期查询课表。"))?;
        let last = first
            .checked_add(Duration::days((current.max * 7 - 1) as i64))
            .ok_or_else(unknown)?;
        let mut errors = vec![];
        let mut items = vec![];
        let mut weeks = vec![];
        if from < first || to > last {
            errors.push(json!({"reason":"OUTSIDE_TERM","semester_start":first.to_string(),"semester_end":last.to_string()}));
        }
        for n in 1..=current.max {
            let monday = first + Duration::weeks((n - 1) as i64);
            if monday > to || monday + Duration::days(6) < from {
                continue;
            }
            let other;
            let schedule = if n == current.week {
                &current
            } else {
                self.pause(140);
                other = match self.fetch_schedule(n) {
                    Ok(v) if v.first_date == Some(first) && v.max == current.max => v,
                    Ok(_) => {
                        errors.push(json!({"week":n,"reason":"TERM_CHANGED"}));
                        continue;
                    }
                    Err(e) if e.fatal() => return Err(e),
                    Err(e) => {
                        errors.push(json!({"week":n,"reason":e.code}));
                        continue;
                    }
                };
                &other
            };
            weeks.push(n);
            for lesson in &schedule.lessons {
                let mut row = json!(lesson);
                row["week"] = json!(n);
                items.push(row);
            }
        }
        Ok(
            json!({"items":items,"weeks":weeks,"errors":errors,"complete":errors.is_empty(),
            "semester_start":first.to_string(),"semester_end":last.to_string()}),
        )
    }

    pub fn calendar(&self) -> Result {
        let current = self.fetch_schedule(0)?;
        let mut events = BTreeSet::new();
        let mut skipped = 0;
        for i in 1..=current.max {
            let week;
            let lessons = if i == current.week {
                &current.lessons
            } else {
                week = self.fetch_schedule(i)?;
                &week.lessons
            };
            for row in lessons {
                if let Some(s) = event(row)? {
                    events.insert(s);
                } else {
                    skipped += 1;
                }
            }
        }
        require(!events.is_empty(), "NO_TIMES", "没有可导出的课程时间。")?;
        let mut ics = String::from(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Agent Xuexitong//Timetable//ZH\r\nCALSCALE:GREGORIAN\r\n",
        );
        for block in &events {
            ics.push_str(block);
        }
        ics.push_str("END:VCALENDAR\r\n");
        let mut result = self.store_registered("课表.ics", ics.as_bytes())?;
        result["events"] = json!(events.len());
        result["skipped"] = json!(skipped);
        Ok(result)
    }
}

pub(crate) fn escaped(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\\n")
        .replace(';', "\\;")
        .replace(',', "\\,")
}
pub(crate) fn fold(line: &str) -> String {
    let mut n = 0;
    let mut s = String::new();
    for c in line.chars() {
        if n + c.len_utf8() > 75 {
            s.push_str("\r\n ");
            n = 1;
        }
        s.push(c);
        n += c.len_utf8();
    }
    s.push_str("\r\n");
    s
}
fn event(row: &Lesson) -> Result<Option<String>> {
    let utc = |time: &str| {
        Some(calendar_stamp(
            parse_time(&format!("{} {time}", row.day))?.assume_offset(china()),
        ))
    };
    let (Some(start), Some(end)) = (utc(&row.start), utc(&row.end)) else {
        return Ok(None);
    };
    if end <= start {
        return Ok(None);
    }
    let uid = fingerprint(row)?;
    let mut out = String::new();
    for line in [
        "BEGIN:VEVENT".into(),
        format!("UID:{uid}@axxt"),
        format!("DTSTAMP:{}", calendar_stamp(OffsetDateTime::now_utc())),
        format!("DTSTART:{start}"),
        format!("DTEND:{end}"),
        format!("SUMMARY:{}", escaped(&row.name)),
        format!("LOCATION:{}", escaped(&row.room)),
        format!("DESCRIPTION:{}", escaped(&row.teacher)),
        "END:VEVENT".into(),
    ] {
        out.push_str(&fold(&line));
    }
    Ok(Some(out))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_layout() {
        let s=parse(&json!({"result":1,"data":{"curriculum":{"currentWeek":2,"firstWeekDate":1704038400000_i64,"lessonTimeConfigArray":["bad","8:45-9:30"]},"lessonArray":[{"name":"艺术\r\nEND:VEVENT","dayOfWeek":1,"beginNumber":2,"location":"A,B"}]}}),0).unwrap();
        assert_eq!(s.lessons[0].day, "2024-01-08");
        let e = event(&s.lessons[0]).unwrap().unwrap();
        assert!(e.contains("DTSTART:20240108T004500Z") && e.contains("艺术\\nEND:VEVENT"));
        assert_eq!(e.matches("\r\nEND:VEVENT").count(), 1);
        assert!(fold(&"汉".repeat(80)).lines().all(|s| s.len() <= 75));
    }
}
