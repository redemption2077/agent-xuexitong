use super::*;
use std::collections::BTreeMap;

const MAX_IMPORT: usize = 500;
const MAX_LINE: usize = 16 * 1024;
fn invalid() -> Problem {
    err("BAD_ICAL", "请使用结构完整的 UTF-8 iCalendar 2.0 文件。")
}
fn unsupported() -> Problem {
    err("UNSUPPORTED_ICAL", "不支持此日历字段或组合，已跳过该项。")
}
fn too_many() -> Problem {
    err("IMPORT_LIMIT", "一次最多导入 500 项，重复日程请缩小范围。")
}

fn unfold(raw: &str) -> Result<Vec<String>> {
    let mut lines: Vec<String> = vec![];
    for line in raw.trim_start_matches('\u{feff}').lines() {
        if line.contains(['\0', '\r']) {
            return Err(invalid());
        }
        if line.starts_with([' ', '\t']) {
            let last = lines.last_mut().ok_or_else(invalid)?;
            last.push_str(&line[1..]);
        } else if !line.is_empty() {
            lines.push(line.to_owned());
        }
        if lines.len() > 32000 || lines.last().is_some_and(|s| s.len() > MAX_LINE) {
            return Err(invalid());
        }
    }
    Ok(lines)
}

#[derive(Default)]
struct Component {
    todo: bool,
    lines: Vec<String>,
    alarms: Vec<Vec<String>>,
}

pub(super) fn calendar(raw: &str) -> Result<Parsed> {
    let mut parsed = Parsed::default();
    let mut stack: Vec<String> = vec![];
    let (mut version, mut closed) = (false, false);
    let mut component = Component::default();
    let mut number = 0;
    for line in unfold(raw)? {
        let (name, value) = line.split_once(':').ok_or_else(invalid)?;
        if closed {
            return Err(invalid());
        }
        match name.to_ascii_uppercase().as_str() {
            "BEGIN" => {
                let kind = value.to_ascii_uppercase();
                if stack.len() >= 6
                    || !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    || (kind == "VCALENDAR") != stack.is_empty()
                {
                    return Err(invalid());
                }
                if stack.len() == 1 {
                    if matches!(kind.as_str(), "VEVENT" | "VTODO") {
                        number += 1;
                        if number > MAX_IMPORT {
                            return Err(too_many());
                        }
                        component = Component {
                            todo: kind == "VTODO",
                            ..Default::default()
                        };
                    } else if kind != "VTIMEZONE" {
                        parsed.ignored += 1;
                    }
                } else if stack.len() == 2 && matches!(stack[1].as_str(), "VEVENT" | "VTODO") {
                    if kind != "VALARM" {
                        return Err(invalid());
                    }
                    component.alarms.push(vec![]);
                }
                stack.push(kind);
            }
            "END" => {
                let kind = stack.pop().ok_or_else(invalid)?;
                if !kind.eq_ignore_ascii_case(value) {
                    return Err(invalid());
                }
                if stack.len() == 1 && matches!(kind.as_str(), "VEVENT" | "VTODO") {
                    match parse_component(&component, &mut parsed) {
                        Ok(mut rows) => {
                            if parsed.rows.len() + rows.len() > MAX_IMPORT {
                                return Err(too_many());
                            }
                            parsed.rows.append(&mut rows);
                        }
                        Err(e) if e.code == "IMPORT_LIMIT" => return Err(e),
                        Err(e) => {
                            parsed.skipped += 1;
                            parsed
                                .warnings
                                .push(json!({"index":number,"reason":e.code,"message":e.message}));
                        }
                    }
                }
                if stack.is_empty() {
                    closed = true;
                }
            }
            "VERSION" if stack.len() == 1 => {
                if version || value != "2.0" {
                    return Err(invalid());
                }
                version = true;
            }
            "METHOD" if stack.len() == 1 && !value.eq_ignore_ascii_case("PUBLISH") => {
                return Err(err(
                    "INVITATION",
                    "只接受静态日历，不处理邀请、回复或撤销请求。",
                ));
            }
            _ if stack.is_empty() => return Err(invalid()),
            _ if stack.len() == 2 && matches!(stack[1].as_str(), "VEVENT" | "VTODO") => {
                component.lines.push(line)
            }
            _ if stack.len() == 3
                && stack[2] == "VALARM"
                && matches!(stack[1].as_str(), "VEVENT" | "VTODO") =>
            {
                component.alarms.last_mut().ok_or_else(invalid)?.push(line);
            }
            _ => {}
        }
    }
    if !closed || !version || number == 0 {
        return Err(invalid());
    }
    Ok(parsed)
}

struct Property<'a> {
    name: String,
    params: BTreeMap<String, String>,
    value: &'a str,
}

impl<'a> Property<'a> {
    fn read(line: &'a str) -> Result<Self> {
        let (head, value) = line.split_once(':').ok_or_else(invalid)?;
        let mut parts = head.split(';');
        let name = parts.next().ok_or_else(invalid)?.to_ascii_uppercase();
        let mut params = BTreeMap::new();
        for part in parts {
            let (key, s) = part.split_once('=').ok_or_else(unsupported)?;
            let key = key.to_ascii_uppercase();
            if key == "ENCODING"
                || params
                    .insert(key, s.trim_matches('"').to_ascii_uppercase())
                    .is_some()
            {
                return Err(unsupported());
            }
        }
        Ok(Self {
            name,
            params,
            value,
        })
    }
    fn param(&self, key: &str) -> &str {
        self.params.get(key).map(String::as_str).unwrap_or("")
    }
    fn moment(&self, raw: &str) -> Result<Moment> {
        let all_day = match self.param("VALUE") {
            "DATE" => true,
            "" | "DATE-TIME" => false,
            _ => return Err(unsupported()),
        };
        let tz = self.param("TZID");
        if !matches!(
            tz,
            "" | "ASIA/SHANGHAI" | "ASIA/CHONGQING" | "PRC" | "UTC" | "ETC/UTC"
        ) {
            return Err(err(
                "UNSUPPORTED_TZ",
                "不支持该时区，请先将日历转成 UTC 或北京时间。",
            ));
        }
        if (raw.ends_with('Z') || all_day) && !tz.is_empty() {
            return Err(unsupported());
        }
        let utc = matches!(tz, "UTC" | "ETC/UTC") || raw.ends_with('Z');
        let native = compact(raw, all_day)?;
        let local = if utc {
            native + Duration::hours(8)
        } else {
            native
        };
        Ok(Moment {
            local,
            native,
            all_day,
        })
    }
    fn text(&self) -> Result<String> {
        let mut out = String::new();
        let mut chars = self.value.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c @ ('\\' | ';' | ',')) => out.push(c),
                _ => return Err(unsupported()),
            }
        }
        Ok(out)
    }
}

#[derive(Clone, Copy)]
struct Moment {
    local: Stamp,
    native: Stamp,
    all_day: bool,
}
fn compact(s: &str, all_day: bool) -> Result<Stamp> {
    if !s.is_ascii() || all_day && s.ends_with('Z') {
        return Err(date_error());
    }
    let s = s.strip_suffix('Z').unwrap_or(s);
    if s.len() != if all_day { 8 } else { 15 } {
        return Err(date_error());
    }
    let d = format!("{}-{}-{}", &s[0..4], &s[4..6], &s[6..8]);
    if all_day {
        return Ok(date(&d)?.midnight());
    }
    if &s[8..9] != "T" {
        return Err(date_error());
    }
    stamp(&format!("{d}T{}:{}:{}", &s[9..11], &s[11..13], &s[13..15]))
}

fn duration(raw: &str) -> Result<Duration> {
    let body = raw.strip_prefix('P').ok_or_else(unsupported)?;
    let mut seconds = 0;
    let mut time = false;
    let mut previous = 0;
    let mut digits = String::new();
    for c in body.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if c == 'T' && !time && digits.is_empty() {
            time = true;
            continue;
        }
        let n = digits.parse::<i64>().map_err(|_| unsupported())?;
        digits.clear();
        let (rank, scale) = match (time, c) {
            (false, 'W') if body.ends_with('W') => (1, 604800),
            (false, 'D') => (2, 86400),
            (true, 'H') => (3, 3600),
            (true, 'M') => (4, 60),
            (true, 'S') => (5, 1),
            _ => return Err(unsupported()),
        };
        if rank <= previous || n > 31_622_400 {
            return Err(unsupported());
        }
        seconds += n * scale;
        previous = rank;
    }
    if previous == 0 || body.ends_with('T') || !digits.is_empty() || seconds > 31_622_400 {
        return Err(unsupported());
    }
    Ok(Duration::seconds(seconds))
}

fn alarm(lines: &[String]) -> Result<u32> {
    let mut display = false;
    let mut trigger = None;
    for s in lines {
        let prop = Property::read(s)?;
        match prop.name.as_str() {
            "ACTION" if !display && prop.value.eq_ignore_ascii_case("DISPLAY") => display = true,
            "TRIGGER" if trigger.is_none() && matches!(prop.param("RELATED"), "" | "START") => {
                let span = duration(prop.value.strip_prefix('-').unwrap_or(prop.value))?;
                if (!prop.value.starts_with('-') && !span.is_zero())
                    || span.whole_seconds() % 60 != 0
                    || span.whole_minutes() > i64::from(MAX_ALARM)
                {
                    return Err(unsupported());
                }
                trigger = Some(span.whole_minutes() as u32);
            }
            "ACTION" | "TRIGGER" | "REPEAT" | "DURATION" => return Err(unsupported()),
            _ => {}
        }
    }
    if !display {
        return Err(unsupported());
    }
    trigger.ok_or_else(unsupported)
}

fn parse_component(block: &Component, parsed: &mut Parsed) -> Result<Vec<Imported>> {
    let mut fields = BTreeMap::new();
    let mut excluded = BTreeSet::new();
    for line in &block.lines {
        let name = line
            .split([';', ':'])
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        if matches!(
            name.as_str(),
            "ATTENDEE" | "ATTACH" | "ORGANIZER" | "URL" | "LINK" | "CONTACT"
        ) {
            parsed.ignored += 1;
            continue;
        }
        if matches!(name.as_str(), "RDATE" | "RECURRENCE-ID" | "EXRULE") {
            return Err(unsupported());
        }
        if !matches!(
            name.as_str(),
            "DTSTART"
                | "DTEND"
                | "DURATION"
                | "DUE"
                | "SUMMARY"
                | "DESCRIPTION"
                | "LOCATION"
                | "STATUS"
                | "UID"
                | "TRANSP"
                | "RRULE"
                | "EXDATE"
                | "X-AXXT-COURSE"
                | "X-AXXT-KIND"
                | "X-AXXT-DONE"
        ) {
            continue;
        }
        let p = Property::read(line)?;
        if name == "EXDATE" {
            for v in p.value.split(',') {
                excluded.insert(p.moment(v)?.local);
            }
        } else if fields.insert(name, p).is_some() {
            return Err(unsupported());
        }
    }
    let field = |name: &str| fields.get(name).map(|p| p.value).unwrap_or("");
    let text = |name: &str| {
        fields
            .get(name)
            .map(|p| p.text())
            .unwrap_or(Ok(String::new()))
    };
    if field("STATUS").eq_ignore_ascii_case("CANCELLED") {
        return Err(err("CANCELLED_EVENT", "已取消的日程不会导入。"));
    }
    let done = field("STATUS").eq_ignore_ascii_case("COMPLETED") || field("X-AXXT-DONE") == "TRUE";
    if fields.contains_key("DUE") && (!block.todo || fields.contains_key("DTSTART"))
        || block.todo && (fields.contains_key("DTEND") || fields.contains_key("DURATION"))
    {
        return Err(unsupported());
    }
    let start = fields
        .get("DTSTART")
        .or_else(|| fields.get("DUE"))
        .map(|p| p.moment(p.value))
        .transpose()?;
    if start.is_none() && (!block.todo || fields.contains_key("RRULE")) {
        return Err(unsupported());
    }
    let all_day = start.is_some_and(|s| s.all_day);
    let end = match (fields.get("DTEND"), fields.get("DURATION")) {
        (Some(p), None) => {
            let moment = p.moment(p.value)?;
            if moment.all_day != all_day {
                return Err(unsupported());
            }
            Some(moment.local)
        }
        (None, Some(d)) => Some(start.ok_or_else(unsupported)?.local + duration(d.value)?),
        (None, None) => None,
        _ => return Err(unsupported()),
    };
    let mut reminder = None;
    for a in &block.alarms {
        if let Ok(minutes) = alarm(a)
            && reminder.is_none()
            && start.is_some()
        {
            reminder = Some(minutes);
        } else {
            parsed.ignored += 1;
        }
    }
    let kind = if block.todo || field("X-AXXT-KIND") == "todo" {
        Kind::Todo
    } else if field("X-AXXT-KIND") == "lesson" {
        Kind::Lesson
    } else {
        Kind::Event
    };
    let event = Event {
        kind,
        title: text("SUMMARY")?,
        location: text("LOCATION")?,
        notes: text("DESCRIPTION")?,
        course: text("X-AXXT-COURSE")?,
        all_day,
        start: start.map(|d| iso(d.local)).unwrap_or_default(),
        end: end.map(iso).unwrap_or_default(),
        reminder_minutes: reminder,
        transparent: field("TRANSP").eq_ignore_ascii_case("TRANSPARENT"),
    }
    .normalize()?;
    let uid = field("UID");
    let rule = field("RRULE");
    let offsets = if rule.is_empty() {
        vec![Duration::ZERO]
    } else {
        repeat(start.ok_or_else(unsupported)?, rule)?
    };
    let mut rows = vec![];
    for delta in offsets {
        if start.is_some_and(|v| excluded.contains(&(v.local + delta))) {
            continue;
        }
        let event = event.shifted(delta)?;
        let origin = if uid.is_empty() {
            None
        } else if rule.is_empty() {
            Some(digest(uid))
        } else {
            Some(fingerprint(&(uid, &event.start))?)
        };
        rows.push(Imported {
            event,
            done,
            origin,
        });
    }
    Ok(rows)
}

// Expand bounded teaching schedules into independently editable occurrences.
// COUNT applies to the original recurrence set, before EXDATE exclusions.
fn repeat(start: Moment, rule: &str) -> Result<Vec<Duration>> {
    let mut keys = BTreeMap::new();
    for pair in rule.split(';') {
        let (k, v) = pair.split_once('=').ok_or_else(unsupported)?;
        if !matches!(
            k,
            "FREQ" | "INTERVAL" | "BYDAY" | "WKST" | "COUNT" | "UNTIL"
        ) || keys.insert(k, v).is_some()
        {
            return Err(unsupported());
        }
    }
    let weekly = match keys.get("FREQ") {
        Some(&"DAILY") => false,
        Some(&"WEEKLY") => true,
        _ => return Err(unsupported()),
    };
    if keys.get("WKST").is_some_and(|&v| v != "MO")
        || keys.contains_key("COUNT") == keys.contains_key("UNTIL")
    {
        return Err(err("UNBOUNDED_REPEAT", "重复日程需要明确次数或结束日期。"));
    }
    let n = |key: &str| {
        keys.get(key)
            .map(|s| s.parse::<usize>().map_err(|_| unsupported()))
            .transpose()
    };
    let interval = n("INTERVAL")?.unwrap_or(1);
    let count = n("COUNT")?;
    if !(1..=52).contains(&interval) || count.is_some_and(|n| !(1..=MAX_IMPORT).contains(&n)) {
        return Err(too_many());
    }
    let until = keys
        .get("UNTIL")
        .map(|s| {
            let t = compact(s, start.all_day)?;
            Ok::<_, Problem>(if s.ends_with('Z') {
                t + Duration::hours(8)
            } else {
                t
            })
        })
        .transpose()?;
    let first = start.native.weekday().number_days_from_monday() as usize;
    let mut days = BTreeSet::new();
    if let Some(values) = keys.get("BYDAY") {
        if !weekly {
            return Err(unsupported());
        }
        for day in values.split(',') {
            let i = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
                .iter()
                .position(|s| s == &day)
                .ok_or_else(unsupported)?;
            days.insert(i);
        }
        if !days.contains(&first) {
            return Err(unsupported());
        }
    } else {
        days.insert(first);
    }
    let mut offsets = vec![];
    for i in 0..=4096 {
        let delta = Duration::days(i as i64);
        if until.is_some_and(|last| start.local + delta > last) {
            return Ok(offsets);
        }
        let active = if weekly {
            ((first + i) / 7).is_multiple_of(interval) && days.contains(&((first + i) % 7))
        } else {
            i.is_multiple_of(interval)
        };
        if active {
            offsets.push(delta);
            if count == Some(offsets.len()) {
                return Ok(offsets);
            }
            if offsets.len() > MAX_IMPORT {
                return Err(too_many());
            }
        }
    }
    Err(too_many())
}
