//! RFC 5545 interchange. The importer consumes text only. No links, attachments,
//! attendee lists or executable alarm actions are followed, forwarded or stored.
mod parse;
use super::*;
use crate::schedule::{calendar_stamp, escaped, fold};
use base64::{Engine as _, engine::general_purpose::STANDARD};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CalendarText {
    /// 用户选择的 UTF-8 iCalendar 文件正文，最多 256 KiB。
    text: String,
}

struct Imported {
    event: Event,
    done: bool,
    origin: Option<String>,
}
#[derive(Default)]
struct Parsed {
    rows: Vec<Imported>,
    warnings: Vec<Value>,
    skipped: usize,
    ignored: usize,
}

fn export_uid(c: &Client<'_>, id: &Value) -> Result<String> {
    Ok(format!("{}@axxt", fingerprint(&("planner", &c.owner, id))?))
}

pub(super) fn import(c: &Client<'_>, q: PlannerImport) -> Result {
    let mut book = c.book()?;
    let text = q.calendar.text;
    require(
        text.len() <= 256 * 1024,
        "INPUT_LIMIT",
        "日历文件超过 256 KiB，请拆分导入。",
    )?;
    let t = now();
    let issued = if q.target.is_empty() { t } else { q.issued_at };
    let target = fingerprint(&("ical/v1", &c.scope, &book, digest(&text), issued))?;
    if !q.target.is_empty() {
        require(
            (0..600).contains(&t.saturating_sub(issued)) && q.target == target,
            "STALE",
            "登录、日程、导入内容或有效期有变化，请重新预览。",
        )?;
    }
    let parsed = parse::calendar(&text)?;
    let mut seen = BTreeSet::new();
    let mut origins = BTreeSet::new();
    for e in &book.items {
        seen.insert(fingerprint(&e.event)?);
        if let Some(origin) = &e.origin {
            origins.insert(origin.clone());
        }
        origins.insert(digest(export_uid(c, &json!(e.id))?));
    }
    let mut duplicates = 0;
    let mut changed = 0;
    let mut preview = vec![];
    for row in parsed.rows {
        let same_content = seen.contains(&fingerprint(&row.event)?);
        let known = row.origin.as_ref().is_some_and(|key| origins.contains(key));
        if same_content || known {
            if known && !same_content {
                changed += 1;
            } else {
                duplicates += 1;
            }
            continue;
        }
        let mut display = json!(row.event);
        display["done"] = json!(row.done);
        preview.push(display);
        let mut entry = Entry::new(row.event)?;
        entry.done = row.done;
        if let Some(origin) = row.origin {
            origins.insert(origin.clone());
            entry.origin = Some(origin);
        }
        seen.insert(fingerprint(&entry.event)?);
        require(
            book.items.len() < MAX_EVENTS,
            "PLANNER_LIMIT",
            "导入后会超过 1000 项，请先整理本机日程。",
        )?;
        book.items.push(entry);
    }
    require(
        serde_json::to_vec(&book).map_err(|_| bad())?.len() <= 2 * 1024 * 1024,
        "PLANNER_LIMIT",
        "导入后日程文件过大，请减少重复项或备注。",
    )?;
    let mut result = json!({"local_only":true,"count":preview.len(),"duplicates":duplicates,
        "changed":changed,"skipped":parsed.skipped,"warnings":parsed.warnings,"ignored":parsed.ignored,
        "account_id":c.app.account_id(),"account_name":c.app.account_name()});
    if q.target.is_empty() {
        if preview.is_empty() {
            result["state"] = json!("nothing");
        } else {
            result["state"] = json!("preview");
            result["target"] = json!(target);
            result["issued_at"] = json!(issued);
            result["expires_at"] = json!(issued + 600);
        }
        result["items"] = json!(preview);
    } else {
        require(!preview.is_empty(), "NOT_PENDING", "没有新的可导入事项。")?;
        c.store_book(&book)?;
        result["state"] = json!("imported");
    }
    Ok(result)
}

fn calendar_time(name: &str, t: Stamp, all_day: bool) -> String {
    if all_day {
        format!(
            "{name};VALUE=DATE:{}",
            t.date().to_string().replace('-', "")
        )
    } else {
        format!("{name}:{}", calendar_stamp(t.assume_offset(china())))
    }
}

fn component(
    c: &Client<'_>,
    row: &Value,
    dtstamp: &str,
    alarm_minutes: Option<u32>,
) -> Result<String> {
    let local = row["source"] == "local";
    let all_day = row["all_day"] == true;
    let start = stamp(&string(&row["start"])).ok();
    let end = stamp(&string(&row["end"])).ok();
    let kind = if start.is_some() { "VEVENT" } else { "VTODO" };
    let mut lines = vec![
        format!("BEGIN:{kind}"),
        format!("UID:{}", export_uid(c, &row["id"])?),
        format!("DTSTAMP:{dtstamp}"),
        "CLASS:PRIVATE".into(),
    ];
    if let Some(s) = start {
        lines.push(calendar_time("DTSTART", s, all_day));
    }
    if let Some(e) = end {
        lines.push(calendar_time("DTEND", e, all_day));
    }
    let title = if local {
        string(&row["title"])
    } else {
        format!("{} · {}", string(&row["kind_label"]), string(&row["title"]))
    };
    let notes = if local {
        string(&row["notes"])
    } else {
        ["course_name", "teacher", "status"]
            .iter()
            .map(|k| string(&row[*k]))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    };
    for (name, value) in [
        ("SUMMARY", title.clone()),
        ("DESCRIPTION", notes),
        ("LOCATION", string(&row["location"])),
    ] {
        if !value.is_empty() {
            lines.push(format!("{name}:{}", escaped(&clean(&value, 3000))));
        }
    }
    if !string(&row["course"]).is_empty() && course_key(&string(&row["course"])).is_ok() {
        lines.push(format!("X-AXXT-COURSE:{}", string(&row["course"])));
    }
    if local {
        lines.push(format!("X-AXXT-KIND:{}", string(&row["kind"])));
    }
    if row["done"] == true {
        lines.push(
            if kind == "VTODO" {
                "STATUS:COMPLETED"
            } else {
                "X-AXXT-DONE:TRUE"
            }
            .into(),
        );
    }
    if start.is_some()
        && (row["transparent"] == true || row["timing"] == "window" || row["done"] == true)
    {
        lines.push("TRANSP:TRANSPARENT".into());
    }
    let trigger = if local {
        stamp(&string(&row["remind_at"]))
            .ok()
            .zip(start)
            .map(|(t, s)| {
                if t <= s && row["snoozed_until"].is_null() {
                    format!("TRIGGER:-PT{}M", (s - t).whole_minutes())
                } else {
                    format!(
                        "TRIGGER;VALUE=DATE-TIME:{}",
                        calendar_stamp(t.assume_offset(china()))
                    )
                }
            })
    } else {
        alarm_minutes
            .filter(|_| row["done"] != true && row["closed"] != true)
            .map(|m| format!("TRIGGER:-PT{m}M"))
    };
    if let Some(trigger) = trigger {
        lines.extend([
            "BEGIN:VALARM".to_owned(),
            "ACTION:DISPLAY".to_owned(),
            trigger,
            format!("DESCRIPTION:{}", escaped(&clean(&title, 200))),
            "END:VALARM".to_owned(),
        ]);
    }
    lines.push(format!("END:{kind}"));
    Ok(lines.iter().map(|s| fold(s)).collect())
}

pub(super) fn export(c: &Client<'_>, data: Value, inline: bool, alarm: Option<u32>) -> Result {
    require(
        alarm.is_none_or(|v| v <= MAX_ALARM),
        "BAD_REMINDER",
        "请核对提前提醒的分钟数。",
    )?;
    let mut text = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Agent Xuexitong//Planner//ZH\r\nCALSCALE:GREGORIAN\r\n",
    );
    let dtstamp = calendar_stamp(time::OffsetDateTime::now_utc());
    let mut seen = BTreeSet::new();
    let mut skipped = 0;
    for row in ["items", "undated"]
        .iter()
        .filter_map(|key| data[*key].as_array())
        .flatten()
    {
        if row["source"] != "local" && stamp(&string(&row["start"])).is_err() {
            skipped += 1;
            continue;
        }
        if seen.insert(string(&row["id"])) {
            text.push_str(&component(c, row, &dtstamp, alarm)?);
        }
    }
    text.push_str("END:VCALENDAR\r\n");
    require(!seen.is_empty(), "EMPTY", "当前范围没有可导出的日程。")?;
    require(
        text.len() <= 4 * 1024 * 1024,
        "OUTPUT_LIMIT",
        "日历过大，请减少日期范围。",
    )?;
    c.verify_generation()?;
    let file = "日程与待办.ics";
    let mut result = if inline {
        // Fixed-size independent blocks remain below the public string limit.
        let chunks = text
            .as_bytes()
            .chunks(36 * 1024)
            .map(|chunk| STANDARD.encode(chunk))
            .collect::<Vec<_>>();
        json!({"name":file,"bytes":text.len(),"chunks":chunks,"encoding":"base64"})
    } else {
        c.store_registered(file, text.as_bytes())?
    };
    result["events"] = json!(seen.len());
    result["skipped"] = json!(skipped);
    result["complete"] = json!(data["complete"] == true && skipped == 0);
    result["errors"] = data["errors"].clone();
    result["next_offset"] = data["next_offset"].clone();
    Ok(result)
}
