//! Personal calendar and reminders. All changes are local to one bound profile.
//! The dispatcher holds the profile lock for every mutation, including imports.
mod agenda;
mod ical;
pub(crate) use ical::CalendarText;
#[cfg(test)]
mod tests;

use crate::{
    Client,
    catalog::{
        PlannerEvents, PlannerImport, PlannerMark, PlannerReminders, PlannerRemove, PlannerSave,
    },
    common::*,
    schedule::{beijing, china},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use time::{Date, Duration, PrimitiveDateTime as Stamp, Time};

const FILE: &str = "planner.json";
const MAX_EVENTS: usize = 1_000;
const MAX_ALARM: u32 = 60 * 24 * 30;

pub(crate) fn one() -> usize {
    1
}
pub(crate) fn one_day() -> usize {
    24
}

fn date_error() -> Problem {
    err(
        "BAD_DATE",
        "请使用有效的公历日期和北京时间，格式为 YYYY-MM-DD 或 YYYY-MM-DDTHH:MM。",
    )
}

fn date(s: &str) -> Result<Date> {
    if !s.is_ascii() || s.len() != 10 || &s[4..5] != "-" || &s[7..8] != "-" {
        return Err(date_error());
    }
    let year = s[..4].parse::<i32>().map_err(|_| date_error())?;
    let month = s[5..7].parse::<u8>().map_err(|_| date_error())?;
    let day = s[8..].parse::<u8>().map_err(|_| date_error())?;
    if !(1900..=2200).contains(&year) {
        return Err(date_error());
    }
    let d = Date::from_calendar_date(year, month.try_into().map_err(|_| date_error())?, day)
        .map_err(|_| date_error())?;
    if d.to_string() != s {
        return Err(date_error());
    }
    Ok(d)
}

fn stamp(s: &str) -> Result<Stamp> {
    if !s.is_ascii()
        || !matches!(s.len(), 16 | 19)
        || !matches!(&s[10..11], "T" | " ")
        || &s[13..14] != ":"
        || (s.len() == 19 && &s[16..17] != ":")
    {
        return Err(date_error());
    }
    let parse = |v: &str| -> Result<u8> {
        if !v.bytes().all(|b| b.is_ascii_digit()) {
            return Err(date_error());
        }
        v.parse().map_err(|_| date_error())
    };
    let t = Time::from_hms(
        parse(&s[11..13])?,
        parse(&s[14..16])?,
        if s.len() == 19 { parse(&s[17..])? } else { 0 },
    )
    .map_err(|_| date_error())?;
    Ok(date(&s[..10])?.with_time(t))
}

fn iso(t: Stamp) -> String {
    format!(
        "{}T{:02}:{:02}:{:02}",
        t.date(),
        t.hour(),
        t.minute(),
        t.second()
    )
}
fn current() -> Stamp {
    let now = beijing();
    now.date()
        .with_time(now.time())
        .replace_nanosecond(0)
        .expect("whole second")
}

fn course_key(s: &str) -> Result<()> {
    require(
        s.is_empty() || s.split_once(':').is_some_and(|(a, b)| is_id(a) && is_id(b)),
        "BAD_COURSE",
        "请用 courses 返回的完整课程 key，例如 11:21。",
    )
}

#[derive(
    Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    Lesson,
    Homework,
    Exam,
    Activity,
    Local,
}

#[derive(Serialize, Deserialize, JsonSchema, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    #[default]
    Event,
    Todo,
    Lesson,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mark {
    Done,
    Reopen,
    Snooze,
    Dismiss,
    Restore,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Event {
    #[schemars(length(min = 1, max = 180))]
    title: String,
    /// 北京时间 YYYY-MM-DDTHH:MM 或全天 YYYY-MM-DD。无日期待办可留空。
    #[serde(default)]
    start: String,
    /// 结束时刻不含在日程内。全天事项指结束日的次日。
    #[serde(default)]
    end: String,
    #[serde(default)]
    kind: Kind,
    #[serde(default)]
    all_day: bool,
    #[serde(default)]
    location: String,
    #[serde(default)]
    notes: String,
    /// 可选的课程与班级复合编号，例如 11:21。
    #[serde(default)]
    course: String,
    /// 提前提醒的分钟数，零为准时，省略为不提醒。
    #[serde(default)]
    #[schemars(range(max = 43200))]
    reminder_minutes: Option<u32>,
    /// 不占用时间，不参加冲突检查。
    #[serde(default)]
    transparent: bool,
}

impl Event {
    fn normalize(mut self) -> Result<Self> {
        for (value, max, multiline) in [
            (&self.title, 180, false),
            (&self.location, 240, false),
            (&self.notes, 3000, true),
        ] {
            require(
                value == &clean(value, max)
                    && value
                        .chars()
                        .all(|c| !c.is_control() || multiline && c == '\n'),
                "INVALID_TEXT",
                "请检查文字长度、控制字符和包含私密参数的链接。",
            )?;
        }
        self.title = self.title.trim().to_owned();
        require(!self.title.is_empty(), "INVALID_TEXT", "请填写事项标题。")?;
        course_key(&self.course)?;
        require(
            self.reminder_minutes.is_none_or(|v| v <= MAX_ALARM),
            "BAD_REMINDER",
            "提醒时间只能在开始前 30 天内。",
        )?;
        if self.start.is_empty() {
            require(
                self.kind == Kind::Todo
                    && self.end.is_empty()
                    && !self.all_day
                    && self.reminder_minutes.is_none(),
                "NO_TIMES",
                "只有未设置提醒的待办可以不填日期。",
            )?;
            return Ok(self);
        }
        let parse = |s: &str| {
            if self.all_day && s.len() == 10 {
                date(s).map(|d| d.midnight())
            } else {
                stamp(s)
            }
        };
        let start = parse(&self.start)?;
        let end = if !self.end.is_empty() {
            Some(parse(&self.end)?)
        } else if self.all_day {
            Some(start + Duration::DAY)
        } else {
            None
        };
        require(
            !self.all_day
                || start.time() == Time::MIDNIGHT
                    && end.is_some_and(|e| e.time() == Time::MIDNIGHT),
            "BAD_DATE",
            "全天事项只填写日期。",
        )?;
        require(
            end.is_none_or(|e| e > start && e.year() <= 2200)
                && (self.kind != Kind::Lesson || end.is_some()),
            "BAD_RANGE",
            "结束时间须晚于开始时间，上课安排须填写下课时间。",
        )?;
        self.start = iso(start);
        self.end = end.map(iso).unwrap_or_default();
        Ok(self)
    }
    fn shifted(&self, delta: Duration) -> Result<Self> {
        let mut event = self.clone();
        for s in [&mut event.start, &mut event.end] {
            if !s.is_empty() {
                *s = iso(stamp(s)?.checked_add(delta).ok_or_else(date_error)?);
            }
        }
        event.normalize()
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    revision: String,
    event: Event,
    done: bool,
    dismissed: bool,
    snoozed_until: Option<String>,
    // Hash of an imported UID and occurrence. Never store organizers or raw invitations.
    origin: Option<String>,
}
impl Entry {
    fn new(event: Event) -> Result<Self> {
        Ok(Self {
            id: random_id()?,
            revision: random_id()?,
            event,
            done: false,
            dismissed: false,
            snoozed_until: None,
            origin: None,
        })
    }
    fn alarm(&self) -> Option<Stamp> {
        if self.done || self.dismissed {
            return None;
        }
        let minutes = self.event.reminder_minutes?;
        if let Some(until) = &self.snoozed_until {
            return stamp(until).ok();
        }
        stamp(&self.event.start)
            .ok()?
            .checked_sub(Duration::minutes(i64::from(minutes)))
    }
    fn view(&self) -> Value {
        let mut v = json!(self.event);
        v["id"] = json!(self.id);
        v["revision"] = json!(self.revision);
        v["source"] = json!(Source::Local);
        v["editable"] = json!(true);
        v["done"] = json!(self.done);
        v["dismissed"] = json!(self.dismissed);
        v["imported"] = json!(self.origin.is_some());
        v["remind_at"] = json!(self.alarm().map(iso));
        v["snoozed_until"] = json!(self.snoozed_until);
        v["timing"] = json!(if self.event.kind == Kind::Todo {
            "deadline"
        } else if self.event.end.is_empty() {
            "point"
        } else {
            "block"
        });
        v["status"] = json!(if self.done {
            "已完成"
        } else if self.event.kind == Kind::Todo {
            "待办"
        } else {
            "已安排"
        });
        v
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Book {
    owner: String,
    items: Vec<Entry>,
}

impl Book {
    fn index(&self, id: &str, revision: &str) -> Result<usize> {
        self.items
            .iter()
            .position(|e| e.id == id && e.revision == revision)
            .ok_or_else(|| err("STALE", "该事项已更新或删除，请刷新后重新核对。"))
    }
    fn append(&mut self, e: Entry) -> Result<()> {
        require(
            self.items.len() < MAX_EVENTS,
            "PLANNER_LIMIT",
            "本机日程已达 1000 项上限。",
        )?;
        require(
            !self.items.iter().any(|i| i.event == e.event),
            "DUPLICATE",
            "本机已有相同日程，未重复添加。",
        )?;
        self.items.push(e);
        Ok(())
    }
}

impl Client<'_> {
    fn book(&self) -> Result<Book> {
        let p = &self.app.paths;
        require(
            !p.root().join(FILE).is_symlink(),
            "UNSAFE_FILE",
            "日程文件不能为符号链接。",
        )?;
        let data = p.get::<Book>(FILE)?.unwrap_or_else(|| Book {
            owner: self.owner.clone(),
            items: vec![],
        });
        require(
            data.owner == self.owner,
            "ACCOUNT_CHANGED",
            "本地日程不属于当前登录身份。",
        )?;
        let mut ids = BTreeSet::new();
        require(
            data.items.len() <= MAX_EVENTS
                && data.items.iter().all(|e| {
                    !e.id.is_empty()
                        && !e.revision.is_empty()
                        && ids.insert(&e.id)
                        && e.snoozed_until.as_deref().is_none_or(|t| stamp(t).is_ok())
                        && e.event
                            .clone()
                            .normalize()
                            .is_ok_and(|normalized| normalized == e.event)
                }),
            "BAD_STATE",
            "本机日程文件有误，未做修改。",
        )?;
        Ok(data)
    }
    fn store_book(&self, b: &Book) -> Result<()> {
        self.verify_generation()?;
        if b.items.is_empty() {
            self.app.paths.remove(FILE)?;
        } else {
            self.app.paths.put(FILE, b)?;
        }
        require(
            &self.book()? == b,
            "UNCERTAIN",
            "未能核对保存结果，请重新读取本机日程。",
        )
    }

    pub(crate) fn planner_save(&self, q: PlannerSave) -> Result {
        let event = q.event.normalize()?;
        let mut book = self.book()?;
        require(
            (1..=52).contains(&q.repeat_count) && (1..=4).contains(&q.interval_weeks),
            "BAD_REPEAT",
            "可以每隔 1–4 周重复，最多 52 次。",
        )?;
        let mut saved = vec![];
        if q.id.is_empty() {
            require(
                q.revision.is_empty() && (q.repeat_count == 1 || !event.start.is_empty()),
                "INVALID_INPUT",
                "新增不要指定旧版本，重复日程必须有日期。",
            )?;
            for i in 0..q.repeat_count {
                let copy = event.shifted(Duration::weeks((i * q.interval_weeks) as i64))?;
                let entry = Entry::new(copy)?;
                saved.push(entry.view());
                book.append(entry)?;
            }
        } else {
            require(
                q.repeat_count == 1,
                "BAD_REPEAT",
                "修改只适用于指定的单项。",
            )?;
            let index = book.index(&q.id, &q.revision)?;
            require(
                !book.items.iter().any(|e| e.id != q.id && e.event == event),
                "DUPLICATE",
                "本机已有相同日程。",
            )?;
            let entry = &mut book.items[index];
            if entry.event.start != event.start
                || entry.event.reminder_minutes != event.reminder_minutes
            {
                entry.snoozed_until = None;
                entry.dismissed = false;
            }
            entry.event = event;
            entry.revision = random_id()?;
            saved.push(entry.view());
        }
        self.store_book(&book)?;
        Ok(json!({"local_only":true,"state":"saved","count":saved.len(),"items":saved}))
    }

    pub(crate) fn planner_mark(&self, q: PlannerMark) -> Result {
        let mut book = self.book()?;
        let index = book.index(&q.id, &q.revision)?;
        let entry = &mut book.items[index];
        match q.action {
            Mark::Done => entry.done = true,
            Mark::Reopen => entry.done = false,
            Mark::Restore => {
                require(
                    !entry.done && entry.dismissed && entry.event.reminder_minutes.is_some(),
                    "NO_REMINDER",
                    "该事项没有可恢复的提醒。",
                )?;
                entry.dismissed = false;
                entry.snoozed_until = None;
            }
            Mark::Dismiss | Mark::Snooze => {
                require(
                    entry.alarm().is_some(),
                    "NO_REMINDER",
                    "该事项没有待处理的提醒。",
                )?;
                if matches!(q.action, Mark::Dismiss) {
                    entry.dismissed = true;
                    entry.snoozed_until = None;
                } else {
                    require(
                        (1..=10080).contains(&q.minutes),
                        "BAD_REMINDER",
                        "延后时间须为 1 分钟至 7 天。",
                    )?;
                    entry.snoozed_until =
                        Some(iso(current() + Duration::minutes(q.minutes as i64)));
                }
            }
        }
        entry.revision = random_id()?;
        let value = entry.view();
        self.store_book(&book)?;
        Ok(json!({"local_only":true,"state":"updated","item":value}))
    }

    pub(crate) fn planner_remove(&self, q: PlannerRemove) -> Result {
        let mut book = self.book()?;
        let i = book.index(&q.id, &q.revision)?;
        require(
            book.items[i].event.title == q.title,
            "TARGET_CHANGED",
            "请核对要删除的事项标题。",
        )?;
        book.items.remove(i);
        self.store_book(&book)?;
        Ok(json!({"local_only":true,"state":"removed","id":q.id}))
    }

    pub(crate) fn planner_reminders(&self, q: PlannerReminders) -> Result {
        let t = current();
        let end = t + Duration::hours(q.hours as i64);
        let mut reminders = self
            .book()?
            .items
            .into_iter()
            .filter_map(|e| Some((e.alarm()?, e)))
            .filter(|(at, _)| *at <= end)
            .collect::<Vec<_>>();
        reminders.sort_by_key(|(at, _)| *at);
        let split = reminders.partition_point(|(at, _)| *at <= t);
        let due = reminders[..split]
            .iter()
            .rev()
            .take(q.limit)
            .map(|(_, e)| e.view())
            .collect::<Vec<_>>();
        let upcoming = reminders[split..]
            .iter()
            .take(q.limit)
            .map(|(_, e)| e.view())
            .collect::<Vec<_>>();
        Ok(
            json!({"local_only":true,"now":iso(t),"due_count":split,"upcoming_count":reminders.len()-split,
            "due":due,"upcoming":upcoming,"complete":reminders.len()-split<=q.limit && split<=q.limit}),
        )
    }

    pub(crate) fn planner_events(&self, q: PlannerEvents) -> Result {
        agenda::local(self, q)
    }

    pub(crate) fn planner_import(&self, q: PlannerImport) -> Result {
        ical::import(self, q)
    }
}

// This projection is deliberately content-free. Enabling notifications is a
// per-device user gesture and is never exposed as an MCP or CLI write.
impl Client<'_> {
    pub(crate) fn planner_alerts(&self, planner: bool, notices: bool) -> Result {
        let now = now();
        let mut slots = BTreeSet::new();
        if planner {
            for entry in self.book()?.items {
                if let Some(t) = entry.alarm() {
                    slots.insert((t.assume_offset(china()).unix_timestamp(), "planner"));
                }
            }
        }
        if notices {
            let list = self.notice_reminders()?;
            for notice in list["items"].as_array().ok_or_else(unknown)? {
                if let Some(t) = int(&notice["remind_at"]) {
                    slots.insert((t, "notice"));
                }
            }
        }
        let mut items = vec![];
        let mut recent = vec![];
        let mut total = 0;
        for (at, kind) in slots {
            if at > now && at <= now + 604800 {
                total += 1;
                if items.len() < 32 {
                    items.push(json!({"at":at,"kind":kind}));
                }
            } else if (now - 86400..=now).contains(&at) {
                // A delayed system alarm may still be pending. Retain it
                // only while the original reminder is still active.
                recent.push(json!({"at":at,"kind":kind}));
            }
        }
        recent.reverse();
        recent.truncate(32);
        let scope_id = fingerprint(&("local-alerts-v1", self.app.account_id(), &self.scope))?;
        Ok(
            json!({"scope_id":scope_id,"local_only":true,"now":now,"items":items,"total":total,
            "recent":recent,"complete":total==items.len()}),
        )
    }
}
