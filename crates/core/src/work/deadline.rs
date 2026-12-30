//! Only an explicit platform label can establish a deadline or the absence of one.
use super::*;
use time::{Month, Time};

#[derive(PartialEq, Eq, Clone, Copy)]
struct Stamp {
    year: Option<i32>,
    month: Month,
    day: u8,
    time: Time,
    seconds: bool,
}

impl Stamp {
    fn prefix(s: &str) -> Option<(Self, &str)> {
        static DATE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?x)^
            (?:([0-9]{4})\s*[-./年]\s*)?
            ([0-9]{1,2})\s*[-./月]\s*([0-9]{1,2})
            (?:\s*日\s*|\s*[T，,]\s*|\s+)
            ([0-9]{1,2})\s*(?:[:：]\s*([0-9]{2})(?:\s*[:：]\s*([0-9]{2}))?
            |时\s*([0-9]{2})\s*分(?:\s*([0-9]{2})\s*秒)?)",
            )
            .unwrap()
        });
        let c = DATE.captures(s.trim_start())?;
        let rest = &s.trim_start()[c.get(0)?.end()..];
        // Never silently take the valid prefix of a malformed time or a zoned timestamp.
        if rest.starts_with(|ch: char| ch.is_ascii_alphanumeric() || "+:：".contains(ch))
            || rest
                .strip_prefix('.')
                .is_some_and(|s| s.starts_with(|ch: char| ch.is_ascii_digit()))
            || rest.trim_start().starts_with([':', '：'])
        {
            return None;
        }
        let year = c.get(1).map(|v| v.as_str().parse()).transpose().ok()?;
        let month = c[2].parse::<u8>().ok()?.try_into().ok()?;
        let day = c[3].parse().ok()?;
        Date::from_calendar_date(year.unwrap_or(2000), month, day).ok()?;
        if year == Some(0) {
            return None;
        }
        let minute = c.get(5).or_else(|| c.get(7))?.as_str().parse().ok()?;
        let second = c
            .get(6)
            .or_else(|| c.get(8))
            .map(|v| v.as_str().parse())
            .transpose()
            .ok()?;
        let time = Time::from_hms(c[4].parse().ok()?, minute, second.unwrap_or(0)).ok()?;
        Some((
            Self {
                year,
                month,
                day,
                time,
                seconds: second.is_some(),
            },
            rest,
        ))
    }
    fn canonical(self) -> String {
        let year = self.year.map_or_else(String::new, |y| format!("{y:04}-"));
        let seconds = if self.seconds {
            format!(":{:02}", self.time.second())
        } else {
            String::new()
        };
        format!(
            "{year}{:02}-{:02} {:02}:{:02}{seconds}",
            self.month as u8,
            self.day,
            self.time.hour(),
            self.time.minute()
        )
    }
    fn in_year(self, year: i32) -> Option<PrimitiveDateTime> {
        Some(
            Date::from_calendar_date(year, self.month, self.day)
                .ok()?
                .with_time(self.time),
        )
    }
}

pub(super) fn due_time(s: &str, today: Date) -> (Option<PrimitiveDateTime>, bool) {
    let Some((stamp, "")) = Stamp::prefix(s.trim()) else {
        return (None, false);
    };
    if let Some(year) = stamp.year {
        return (stamp.in_year(year), false);
    }
    let year = today.year();
    let d = (year - 1..=year + 1)
        .filter_map(|y| stamp.in_year(y))
        .min_by_key(|d| (d.date() - today).whole_days().abs());
    (d, d.is_some())
}

fn unlimited(s: &str) -> bool {
    static NONE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^(?:不限(?:制)?(?:时间)?|无(?:截止时间|期限)?|未设置|不限制|长期有效|永久有效)(?:$|[\s,，。;；)）])"
    ).unwrap()
    });
    NONE.is_match(s.trim_start())
}

pub(super) fn extract(body: &str, detail: &mut Value) {
    static LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(无截止时间|不设截止时间|(?:作答|答题|提交)时间|(?:提交|作答|作业)?截[止至](?:时间|日期)?|结束时间)\s*[:：]?\s*"
    ).unwrap()
    });
    static UNTIL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^\s*(?:至|到|~|～|—+|–|--?|to)\s*").unwrap());
    static ZONE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(?:[+-][0-9]{2}:?[0-9]{2}|(?:GMT|UTC|Z)\b)").unwrap()
    });
    let mut start = None;
    let mut end = None;
    let mut none = false;
    detail["deadline_status"] = json!("unknown");
    for label in LABEL.captures_iter(body) {
        let mut value = &body[label.get(0).unwrap().end()..];
        match &label[1] {
            "无截止时间" | "不设截止时间" => {
                none = true;
                continue;
            }
            "作答时间" | "答题时间" | "提交时间" => {
                // A single answer timestamp or duration is not a deadline.
                if unlimited(value) && &label[1] != "提交时间" {
                    none = true;
                    continue;
                }
                let Some((left, tail)) = Stamp::prefix(value) else {
                    continue;
                };
                let Some(sep) = UNTIL.find(tail) else {
                    continue;
                };
                start = Some(left);
                value = &tail[sep.end()..];
            }
            _ => {}
        }
        if unlimited(value) {
            none = true;
            continue;
        }
        let Some((right, tail)) = Stamp::prefix(value) else {
            return;
        };
        if ZONE.is_match(tail)
            || end.is_some_and(|prior: Stamp| {
                Stamp {
                    seconds: right.seconds,
                    ..prior
                } != right
            })
        {
            return;
        }
        end = Some(right);
    }
    detail["start_time"] = json!(start.map(Stamp::canonical));
    match (none, end) {
        (true, None) => detail["deadline_status"] = json!("none"),
        (false, Some(right)) => {
            if let Some(left) = start
                && let (Some(a), Some(b)) = (left.year, right.year)
                && right.in_year(b) < left.in_year(a)
            {
                return;
            }
            detail["deadline"] = json!(right.canonical());
            detail["deadline_status"] = json!("known");
        }
        _ => {}
    }
}

/// Ok(None) means explicitly unlimited. Missing, conflicting, invalid, and
/// inaccessible values are errors, so callers retain the row and report a gap.
pub(crate) fn read_due(raw: &str, today: Date) -> Result<(Option<String>, bool)> {
    let detail = crate::forms::visible::details(&Html::parse_document(raw));
    if detail["deadline_status"] == "none" {
        return Ok((None, false));
    }
    let raw_end = string(&detail["deadline"]);
    let (mut due, mut estimated) = due_time(&raw_end, today);
    if let Some(start) = detail["start_time"].as_str()
        && let Some((left, "")) = Stamp::prefix(start)
        && let Some(year) = left.year
        && let Some((right, "")) = Stamp::prefix(&raw_end)
        && right.year.is_none()
    {
        let next = (right.month as u8, right.day) < (left.month as u8, left.day);
        due = right
            .in_year(year + i32::from(next))
            .filter(|d| Some(*d) >= left.in_year(year));
        estimated = true;
    }
    let time = due.ok_or_else(|| err("TIME_UNKNOWN", "作业截止时间未能读取，请核对原页面。"))?;
    Ok((Some(iso(time)), estimated))
}
