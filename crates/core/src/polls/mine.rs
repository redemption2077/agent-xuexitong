//! Only inspect the signed-in learner's fields. A prepopulated widget is not a receipt.
use super::*;

pub(super) fn blank(text: &str) -> bool {
    text.chars().all(|c| {
        c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}')
    })
}
pub(super) fn empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => blank(s),
        Value::Array(items) => items.iter().all(empty),
        Value::Object(obj) => obj.is_empty(),
        _ => false,
    }
}
pub(super) fn empty_media(v: &Value) -> bool {
    v.is_null()
        || v.as_array().is_some_and(Vec::is_empty)
        || v.as_str().is_some_and(|s| blank(s) || s.trim() == "[]")
}
pub(super) fn check_owner(v: &Value, uid: &str) -> Result<()> {
    for k in ["puid", "uid", "userId", "userid"] {
        require(
            v[k].is_null() || string(&v[k]) == uid,
            "ACCOUNT_CHANGED",
            "答题记录和当前账号不匹配。",
        )?;
    }
    Ok(())
}

/// Only status 3 is affirmative. Unknown or conflicting states block writes.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Attendance {
    #[default]
    Missing,
    New,
    Submitted,
    Unclear,
}
impl Attendance {
    pub fn inspect(&mut self, c: &Course, aid: &str, uid: &str, v: &Value) -> Result<()> {
        if v.is_object() {
            check_detail(c, aid, v)?;
            check_owner(v, uid)?;
        }
        let state = if v.is_null() {
            Self::New
        } else if truth(&v["isdelete"]) || truth(&v["isDelete"]) {
            Self::Unclear
        } else {
            match int(&v["status"]) {
                Some(3) => Self::Submitted,
                Some(0)
                    if ["submittime", "submitTime"]
                        .iter()
                        .all(|k| v[k].is_null() || int(&v[k]) == Some(0)) =>
                {
                    Self::New
                }
                _ => Self::Unclear,
            }
        };
        *self = if *self == Self::Missing || *self == state {
            state
        } else {
            Self::Unclear
        };
        Ok(())
    }
}

fn own_text(v: &Value) -> String {
    let raw = string(v);
    if raw.contains('<') && raw.contains('>') {
        dom::plain(&raw)
    } else {
        raw
    }
}

fn unpack(raw: &Value, ty: i64, opts: &[Value], blanks: &[String]) -> Option<Vec<String>> {
    if empty(raw) {
        return None;
    }
    let pick = |entry: &Value| {
        if entry.is_object() {
            ["content", "answer"]
                .iter()
                .map(|k| own_text(&entry[k]))
                .find(|s| !blank(s))
                .unwrap_or_default()
        } else {
            own_text(entry)
        }
    };
    let values = if ty == 2 {
        let parts = if raw.is_object() {
            &raw["blankAnswer"]
        } else {
            raw
        };
        if let Ok(entries) = array(parts)
            && !entries.is_empty()
        {
            if entries.iter().all(|v| !string(&v["name"]).is_empty())
                && entries.len() == blanks.len()
                && blanks
                    .iter()
                    .all(|b| entries.iter().any(|v| string(&v["name"]) == *b))
            {
                blanks
                    .iter()
                    .filter_map(|b| entries.iter().find(|v| string(&v["name"]) == *b))
                    .map(pick)
                    .collect()
            } else {
                entries.iter().map(pick).collect()
            }
        } else {
            vec![pick(raw)]
        }
    } else if matches!(ty, 0 | 1 | 3 | 16) {
        let val = if raw.is_object() {
            ["myoption", "myOption", "answer", "content"]
                .iter()
                .map(|k| &raw[k])
                .find(|v| !empty(v))?
        } else {
            raw
        };
        let s = string(val);
        if s.len() > 4000 || val.as_array().is_some_and(|a| a.len() > 100) {
            return None;
        }
        let mut values = if let Some(parts) = val.as_array() {
            parts.iter().map(string).collect::<Vec<_>>()
        } else if ty == 1
            && opts
                .iter()
                .all(|o| string(&o["value"]).chars().count() == 1)
        {
            s.chars()
                .filter(|c| !c.is_whitespace() && !matches!(c, ',' | '，'))
                .map(|c| c.to_string())
                .collect()
        } else {
            vec![s]
        };
        if ty == 1 {
            values.sort_by_key(|v| opts.iter().position(|o| o["value"] == *v));
        }
        values
    } else if matches!(ty, 4 | 6) {
        vec![pick(raw)]
    } else {
        return None;
    };
    values.iter().any(|s| !blank(s)).then_some(values)
}

#[derive(Default)]
pub(super) struct Records {
    pub draft: bool,
    pub unknown: bool,
    student_answers: usize,
    known: usize,
}
impl Records {
    pub fn read(
        &mut self,
        q: &Value,
        ty: i64,
        opts: &[Value],
        blanks: &[String],
        uid: &str,
    ) -> Result<Option<Vec<String>>> {
        let mut mine = None;
        for field in ["studentAnswer", "personAnswer"] {
            let Some(v) = q.get(field) else { continue };
            check_owner(v, uid)?;
            let has_media = |item: &Value| {
                ["imgs", "recs", "imgArray", "recArray", "attachments"]
                    .iter()
                    .any(|k| !empty_media(&item[k]))
            };
            let mut media = has_media(v);
            for part in v
                .as_array()
                .or_else(|| v["blankAnswer"].as_array())
                .into_iter()
                .flatten()
            {
                check_owner(part, uid)?;
                media |= has_media(part);
            }
            if field == "studentAnswer" {
                self.known += 1;
            }
            let answer = unpack(v, ty, opts, blanks);
            self.unknown |= media;
            if media || answer.is_some() {
                self.draft |= media || (field == "personAnswer" && mine.is_none());
                if field == "studentAnswer" && answer.is_some() {
                    self.student_answers += 1;
                }
                if let Some(previous) = &mine
                    && answer.as_ref().is_some_and(|a| a != previous)
                {
                    self.unknown = true;
                }
                if mine.is_none() {
                    mine = answer;
                }
            } else if !empty(v) && !placeholder(v) {
                self.unknown = true;
            }
        }
        Ok(mine)
    }
    pub fn participated(&self, total: usize, attendance: Attendance) -> Option<bool> {
        match attendance {
            Attendance::Submitted => Some(true),
            Attendance::Unclear => None,
            _ if self.unknown || self.draft => None,
            Attendance::Missing if self.student_answers == total && total > 0 => Some(true),
            _ if self.student_answers > 0 => None,
            Attendance::New => Some(false),
            Attendance::Missing if total > 0 && self.known == total => Some(false),
            _ => None,
        }
    }
}
fn placeholder(value: &Value) -> bool {
    if empty(value) {
        return true;
    }
    match value {
        Value::Array(parts) => parts.iter().all(placeholder),
        Value::Object(map) => map.iter().all(|(k, v)| match k.as_str() {
            "name" | "puid" | "userId" | "uid" | "userid" => true,
            "blankAnswer" => placeholder(v),
            "imgs" | "recs" | "imgArray" | "recArray" | "attachments" => empty_media(v),
            "myoption" | "myOption" | "content" | "answer" => {
                empty(v)
                    || v.as_str().is_some_and(|s| {
                        s.contains('<')
                            && !s.to_ascii_lowercase().contains("<img")
                            && blank(&dom::plain(s))
                    })
            }
            _ => empty(v),
        }),
        _ => false,
    }
}
