//! Only per-account digests, flags and times are persisted. The official read
//! state is never overwritten by a local mark. No background worker is installed.
use super::*;
use crate::catalog::NoticeLocal;
use std::collections::BTreeMap;

const STATE: &str = "notice-state.json";
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mark {
    Read,
    Unread,
    ClearRead,
    Star,
    Unstar,
    Remind,
    Dismiss,
    Clear,
}
#[derive(Default, Serialize, Deserialize)]
struct Entry {
    starred: bool,
    read: Option<bool>,
    remind_at: Option<i64>,
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct State {
    owner: String,
    flags: BTreeMap<String, Entry>,
    latest: BTreeMap<String, String>,
    checked_at: Option<i64>,
}
impl State {
    pub fn meta(&self, key: &str) -> Value {
        let Some(e) = self.flags.get(key) else {
            return json!({"starred":false,"read":null,"remind_at":null,"due":false});
        };
        json!({"starred":e.starred,"read":e.read,"remind_at":e.remind_at,
            "due":e.remind_at.is_some_and(|t|t<=now())})
    }
    pub fn summary(&self) -> Value {
        let due = self
            .flags
            .values()
            .filter(|e| e.remind_at.is_some_and(|t| t <= now()))
            .count();
        let next = self
            .flags
            .values()
            .filter_map(|e| e.remind_at)
            .filter(|t| *t > now())
            .min();
        json!({"due":due,"next_reminder":next,"last_update":self.checked_at,
            "starred":self.flags.values().filter(|e|e.starred).count()})
    }
}
impl Client<'_> {
    pub(super) fn notice_state(&self) -> Result<State> {
        let previous: Option<State> = self.app.paths.get(STATE)?;
        Ok(previous
            .filter(|d| d.owner == self.owner)
            .unwrap_or_else(|| State {
                owner: self.owner.clone(),
                ..State::default()
            }))
    }
    pub(crate) fn notice_local(&self, q: NoticeLocal) -> Result {
        valid_key(&q.notice_key)?;
        require(
            q.remind_at.is_some() == (q.mark == Mark::Remind)
                && q.remind_at
                    .is_none_or(|v| (now()..=now() + 366 * 86400).contains(&v)),
            "BAD_REMINDER",
            "提醒时间需在接下来一年内，使用 Unix 秒。",
        )?;
        let mut s = self.notice_state()?;
        let key = q.notice_key;
        if !matches!(
            q.mark,
            Mark::Clear | Mark::Dismiss | Mark::ClearRead | Mark::Unstar
        ) {
            self.locate_notice(&key)?;
        } else {
            require(
                s.flags.contains_key(&key),
                "NOT_FOUND",
                "此通知没有本机标记。",
            )?;
        }
        let e = s.flags.entry(key.clone()).or_default();
        match q.mark {
            Mark::Read => e.read = Some(true),
            Mark::Unread => e.read = Some(false),
            Mark::ClearRead => e.read = None,
            Mark::Star => e.starred = true,
            Mark::Unstar => e.starred = false,
            Mark::Remind => e.remind_at = q.remind_at,
            Mark::Dismiss => e.remind_at = None,
            Mark::Clear => *e = Entry::default(),
        }
        if !e.starred && e.read.is_none() && e.remind_at.is_none() {
            s.flags.remove(&key);
        }
        require(
            s.flags.len() <= 2048,
            "LIMIT",
            "本机标注较多，请先清理不用的标注。",
        )?;
        self.verify_generation()?;
        self.app.paths.put(STATE, &s)?;
        Ok(json!({"notice_key":key,"local":s.meta(&key),"platform_changed":false}))
    }
    pub(crate) fn notice_reminders(&self) -> Result {
        let s = self.notice_state()?;
        let mut rows = s
            .flags
            .iter()
            .filter_map(|(key, e)| e.remind_at.map(|t| (t, key)))
            .collect::<Vec<_>>();
        rows.sort();
        let items = rows
            .into_iter()
            .map(|(time, key)| json!({"notice_key":key,"remind_at":time,"due":time<=now()}))
            .collect::<Vec<_>>();
        Ok(json!({"items":items,"summary":s.summary(),"local_only":true}))
    }
    pub(crate) fn notice_updates(&self) -> Result {
        let (rows, complete) = self.recent_notices(100)?;
        let mut s = self.notice_state()?;
        let baseline = s.checked_at.is_none();
        let mut changes = vec![];
        let mut latest = BTreeMap::new();
        for n in rows {
            let kind = match s.latest.get(&n.key) {
                None if !baseline => Some("first_seen"),
                Some(previous) if previous != &n.revision => Some("updated"),
                _ => None,
            };
            if let Some(change) = kind {
                let mut item = n.summary(180);
                item["change"] = json!(change);
                item["local"] = s.meta(&n.key);
                changes.push(item);
            }
            latest.insert(n.key, n.revision);
        }
        let previous = s.checked_at;
        s.latest = latest;
        s.checked_at = Some(now());
        self.verify_generation()?;
        self.app.paths.put(STATE, &s)?;
        Ok(
            json!({"items":changes,"baseline":baseline,"previous":previous,"checked_at":s.checked_at,
            "scanned":s.latest.len(),"complete":complete,"local_summary":s.summary(),"platform_changed":false}),
        )
    }
}
