//! Explicit, historical-only projections. Nothing in the online client, submission
//! journal, or classroom target resolution reads this store.
#[cfg(test)]
mod tests;
mod update;

use crate::{
    Client,
    catalog::{SnapshotRemove, SnapshotSearch},
    common::*,
    schedule::parse_time,
    storage::{MIB, read_private},
};
use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

const FILE: &str = "course-snapshot.json";
const MAX_SIZE: u64 = 8 * MIB;
const MAX_PARTS: usize = 256;
const MAX_ROWS: usize = 2500;
const WARNING: &str = "本机历史快照，未联网核实。不能作为实时状态或提交依据。";

#[derive(
    Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    Courses,
    Schedule,
    Chapters,
    Homework,
    Deadlines,
    Exams,
}
use Source::*;

impl Source {
    fn per_course(self) -> bool {
        matches!(self, Chapters | Homework | Deadlines)
    }
    fn id(self, course: &str, week: usize) -> String {
        match self {
            Courses => "courses".into(),
            Schedule => format!("schedule:{week}"),
            Chapters => format!("chapters:{course}"),
            Homework => format!("homework:{course}"),
            Deadlines => format!("deadlines:{course}"),
            Exams => "exams".into(),
        }
    }
}

fn course_key(key: &str) -> bool {
    key.split_once(':')
        .is_some_and(|(course, class)| is_id(course) && is_id(class))
}
fn safe(raw: &str, limit: usize) -> String {
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)https?://|//[^\s]+/|(?:bearer\s+|signin:|data:|javascript:|<script\b)|(?:authorization|cookie|token|password|ticket|secret|auth|jtoken|qr_link|puid|session|enc|cpi|验证码|签到码|密码|答案)\s*[:=：]|[a-z0-9_./+-]{32,}"
    ).unwrap()
    });
    if PRIVATE.is_match(raw) || raw.contains("://") || raw.chars().count() > limit {
        return "〔内容已省略〕".into();
    }
    clean(raw, limit)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn title(raw: &str) -> String {
    let s = safe(raw, 220);
    if s.is_empty() { "未命名".into() } else { s }
}
fn day(v: &str) -> bool {
    v.len() == 10
        && v.is_ascii()
        && parse_time(&format!("{v} 00:00")).is_some_and(|dt| dt.date().to_string() == v)
}

// The file contains only these typed fields. In particular there is no raw
// response, session, URL, exam key, work/activity locator or answer field.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Row {
    Course {
        course: String,
        title: String,
        teacher: String,
    },
    Lesson {
        course: String,
        title: String,
        teacher: String,
        room: String,
        day: String,
        weekday: u8,
        first: u16,
        last: u16,
        start: String,
        end: String,
    },
    Chapter {
        title: String,
        number: String,
        locked: bool,
    },
    Work {
        title: String,
        status: String,
        finished: bool,
    },
    Deadline {
        title: String,
        status: String,
        deadline: Option<String>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        deadline_status: String,
        year_estimated: bool,
    },
    Exam {
        title: String,
        course: String,
        start: String,
        end: Option<String>,
        duration_minutes: Option<u32>,
        status: String,
    },
}

impl Row {
    fn valid_for(&self, scope: &Scope) -> bool {
        matches!(
            (scope.source, self),
            (Courses, Self::Course { .. })
                | (Schedule, Self::Lesson { .. })
                | (Chapters, Self::Chapter { .. })
                | (Homework, Self::Work { .. })
                | (Deadlines, Self::Deadline { .. })
                | (Exams, Self::Exam { .. })
        )
    }

    fn key<'a>(&'a self, scope: &'a Scope) -> &'a str {
        match self {
            Self::Course { course, .. }
            | Self::Lesson { course, .. }
            | Self::Exam { course, .. } => course,
            _ => &scope.course,
        }
    }
    fn matches(&self, scope: &Scope, filter: &SnapshotSearch, keyword: &str) -> bool {
        let key = self.key(scope);
        if !filter.course.is_empty() && key != filter.course {
            return false;
        }
        if filter.pending
            && !matches!(
                self,
                Self::Work {
                    finished: false,
                    ..
                } | Self::Deadline { .. }
            )
        {
            return false;
        }
        if !filter.from.is_empty() || !filter.to.is_empty() {
            let (first, last) = match self {
                Self::Lesson { day, .. } => (day, day),
                Self::Exam { start, end, .. } => (start, end.as_ref().unwrap_or(start)),
                Self::Deadline {
                    deadline: Some(d), ..
                } => (d, d),
                _ => return false,
            };
            let Some(first) = first.get(..10) else {
                return false;
            };
            let Some(last) = last.get(..10) else {
                return false;
            };
            if !filter.from.is_empty() && last < filter.from.as_str()
                || !filter.to.is_empty() && first > filter.to.as_str()
            {
                return false;
            }
        }
        if keyword.is_empty() {
            return true;
        }
        let hit = |input: &str| input.to_lowercase().contains(keyword);
        if hit(key) || hit(&scope.course_name) {
            return true;
        }
        match self {
            Self::Course { title, teacher, .. } => hit(title) || hit(teacher),
            Self::Lesson {
                title,
                teacher,
                room,
                day,
                ..
            } => hit(title) || hit(teacher) || hit(room) || hit(day),
            Self::Chapter { title, number, .. } => hit(title) || hit(number),
            Self::Work { title, status, .. } => hit(title) || hit(status),
            Self::Deadline {
                title,
                status,
                deadline,
                ..
            } => hit(title) || hit(status) || deadline.as_deref().is_some_and(hit),
            Self::Exam {
                title,
                start,
                end,
                status,
                ..
            } => hit(title) || hit(status) || hit(start) || end.as_deref().is_some_and(hit),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Scope {
    source: Source,
    course: String,
    course_name: String,
    week: usize,
    semester_start: Option<String>,
}
impl Scope {
    fn new(source: Source) -> Self {
        Self {
            source,
            course: String::new(),
            course_name: String::new(),
            week: 0,
            semester_start: None,
        }
    }
    fn id(&self) -> String {
        self.source.id(&self.course, self.week)
    }
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Failure {
    attempted_at: i64,
    reason: String,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Part {
    scope: Scope,
    captured_at: i64,
    rows: Vec<Row>,
    gaps: BTreeMap<String, usize>,
    failed: Option<Failure>,
}
impl Part {
    fn summary(&self, t: i64) -> Value {
        let mut out = json!(self.scope);
        out["part_id"] = json!(self.scope.id());
        out["count"] = json!(self.rows.len());
        out["captured_at"] = json!(self.captured_at);
        out["age_seconds"] = json!(t.saturating_sub(self.captured_at).max(0));
        out["stale"] = json!(self.stale(t));
        out["gaps"] = json!(self.gaps);
        out["last_failure"] = json!(self.failed);
        out["complete"] = json!(self.gaps.is_empty() && self.failed.is_none());
        out
    }
    fn stale(&self, t: i64) -> bool {
        !(0..86400).contains(&t.saturating_sub(self.captured_at)) || self.failed.is_some()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Cache {
    version: u32,
    owner: String,
    revision: String,
    current_week: Option<usize>,
    parts: BTreeMap<String, Part>,
}
impl Cache {
    fn empty(owner: String) -> Self {
        Self {
            version: 1,
            owner,
            revision: String::new(),
            current_week: None,
            parts: BTreeMap::new(),
        }
    }
    fn summary(&self) -> Value {
        let t = now();
        let mut items = vec![];
        let mut courses = BTreeMap::new();
        let mut count = 0;
        for part in self.parts.values() {
            count += part.rows.len();
            if !part.scope.course.is_empty() {
                courses
                    .entry(&part.scope.course)
                    .or_insert(&part.scope.course_name);
            }
            for row in &part.rows {
                if let Row::Course { course, title, .. } = row {
                    courses.insert(course, title);
                }
            }
            items.push(part.summary(t));
        }
        items.sort_by_key(|x| std::cmp::Reverse(int(&x["captured_at"])));
        let directory = courses
            .into_iter()
            .map(|(key, name)| json!({"key":key,"name":name}))
            .collect::<Vec<_>>();
        json!({"local_only":true,"historical":true,"live":false,"warning":WARNING,"stored":!items.is_empty(),
            "revision":self.revision,"now":t,"items":items,"count":count,"courses":directory})
    }
}

impl Client<'_> {
    fn load_cache(&self) -> Result<Cache> {
        let owner = fingerprint(&("snapshot/v1", &self.owner, self.app.account_id()))?;
        let file = self.app.paths.root().join(FILE);
        require(
            !file.is_symlink(),
            "UNSAFE_FILE",
            "快照文件不能为符号链接。",
        )?;
        if !file.try_exists()? {
            return Ok(Cache::empty(owner));
        }
        let raw = read_private(&file, MAX_SIZE)?;
        let cache: Cache = serde_json::from_slice(&raw)
            .map_err(|_| err("BAD_SNAPSHOT", "快照格式无效，未读取或覆盖原文件。"))?;
        require(
            cache.owner == owner,
            "ACCOUNT_CHANGED",
            "快照不属于当前账号，未读取或修改。",
        )?;
        require(
            cache.version == 1
                && cache.revision.len() == 32
                && cache.parts.len() <= MAX_PARTS
                && cache.parts.iter().all(|(k, p)| {
                    *k == p.scope.id()
                        && p.captured_at > 0
                        && p.rows.len() <= MAX_ROWS
                        && (if p.scope.source.per_course() {
                            course_key(&p.scope.course)
                        } else {
                            p.scope.course.is_empty()
                        })
                        && (if p.scope.source == Schedule {
                            (1..=36).contains(&p.scope.week)
                        } else {
                            p.scope.week == 0
                        })
                        && p.rows.iter().all(|row| row.valid_for(&p.scope))
                }),
            "BAD_SNAPSHOT",
            "快照结构不完整，未修改原文件。",
        )?;
        Ok(cache)
    }
    fn store_cache(&self, cache: &mut Cache) -> Result<()> {
        self.verify_generation()?;
        if cache.parts.is_empty() {
            self.app.paths.remove(FILE)?;
            *cache = Cache::empty(cache.owner.clone());
        } else {
            cache.revision = random_id()?;
            let raw = serde_json::to_vec(&cache).map_err(|_| bad())?;
            require(
                raw.len() <= MAX_SIZE as usize,
                "SNAPSHOT_LIMIT",
                "快照总量超过 8 MiB，旧版仍保留。",
            )?;
            self.app.paths.write(FILE, &raw)?;
        }
        require(
            &self.load_cache()? == cache,
            "UNCERTAIN",
            "快照写入结果未核实，请先查询本机快照。",
        )
    }
    pub(crate) fn snapshot_status(&self) -> Result {
        Ok(self.load_cache()?.summary())
    }
    pub(crate) fn snapshot_search(&self, q: SnapshotSearch) -> Result {
        require(
            (q.course.is_empty() || course_key(&q.course))
                && (q.from.is_empty() || day(&q.from))
                && (q.to.is_empty() || day(&q.to))
                && (q.from.is_empty() || q.to.is_empty() || q.from <= q.to)
                && q.query.chars().count() <= 160,
            "INVALID_INPUT",
            "请核对课程 key、日期范围和检索词。",
        )?;
        let cache = self.load_cache()?;
        if !q.revision.is_empty() {
            require(
                q.revision == cache.revision,
                "STALE",
                "快照已更新，请重新从第一页读取。",
            )?;
        }
        if !q.part_id.is_empty() {
            require(
                cache.parts.contains_key(&q.part_id),
                "UNKNOWN_SNAPSHOT",
                "未找到指定的快照范围。",
            )?;
        }
        let t = now();
        let keyword = q.query.trim().to_lowercase();
        let sources = q.sources.iter().copied().collect::<BTreeSet<_>>();
        let mut coverage = vec![];
        let mut seen = BTreeSet::new();
        let mut rows = vec![];
        let mut errors = vec![];
        let mut total = 0usize;
        for (id, p) in &cache.parts {
            if !q.part_id.is_empty() && q.part_id != *id
                || !sources.is_empty() && !sources.contains(&p.scope.source)
                || !q.course.is_empty() && p.scope.source.per_course() && p.scope.course != q.course
                || q.week != 0 && p.scope.week != q.week
                || q.pending && !matches!(p.scope.source, Homework | Deadlines)
                || (!q.from.is_empty() || !q.to.is_empty())
                    && !matches!(p.scope.source, Schedule | Deadlines | Exams)
            {
                continue;
            }
            seen.insert(p.scope.source);
            let meta = p.summary(t);
            if meta["complete"] != true {
                errors.push(json!({"part_id":id,"gaps":p.gaps,"last_failure":p.failed}));
            }
            coverage.push(meta);
            for r in &p.rows {
                if !r.matches(&p.scope, &q, &keyword) {
                    continue;
                }
                if total >= q.offset && rows.len() < q.limit {
                    let mut item = json!(r);
                    item["course"] = json!(r.key(&p.scope));
                    item["course_name"] = json!(p.scope.course_name);
                    item["source"] = json!(p.scope.source);
                    item["part_id"] = json!(id);
                    item["captured_at"] = json!(p.captured_at);
                    item["week"] = json!(p.scope.week);
                    item["stale"] = json!(p.stale(t));
                    rows.push(item);
                }
                total += 1;
            }
        }
        let missing = sources.difference(&seen).collect::<Vec<_>>();
        let next = q.offset.saturating_add(rows.len());
        let complete = errors.is_empty() && missing.is_empty() && !coverage.is_empty();
        Ok(
            json!({"local_only":true,"historical":true,"live":false,"warning":WARNING,"revision":cache.revision,
            "items":rows,"coverage":coverage,"total":total,"offset":q.offset,"next_offset":(next<total).then_some(next),
            "scope_complete":complete,"complete":complete&&q.offset==0&&next>=total,"missing_sources":missing,"errors":errors}),
        )
    }

    pub(crate) fn snapshot_remove(&self, q: SnapshotRemove) -> Result {
        let mut cache = self.load_cache()?;
        require(
            !q.revision.is_empty() && q.revision == cache.revision,
            "STALE",
            "快照已变化或不存在，请重新核对。",
        )?;
        require(
            q.all == q.part_ids.is_empty(),
            "INVALID_INPUT",
            "请指定要移除的 part_ids，或单独指定 all=true。",
        )?;
        let ids = if q.all {
            cache.parts.keys().cloned().collect::<BTreeSet<_>>()
        } else {
            q.part_ids.iter().cloned().collect::<BTreeSet<_>>()
        };
        require(
            !ids.is_empty()
                && (q.all || ids.len() == q.part_ids.len())
                && ids.iter().all(|id| cache.parts.contains_key(id)),
            "UNKNOWN_SNAPSHOT",
            "快照范围重复或已不存在。",
        )?;
        let t = now();
        let issued = if q.confirmation.is_empty() {
            t
        } else {
            q.issued_at
        };
        let confirmation = fingerprint(&(
            "clear-snapshot/v1",
            &self.scope,
            &cache.revision,
            &ids,
            q.all,
            issued,
        ))?;
        let removed = ids
            .iter()
            .map(|id| cache.parts[id].rows.len())
            .sum::<usize>();
        if q.confirmation.is_empty() {
            let ranges = ids
                .iter()
                .map(|id| cache.parts[id].summary(t))
                .collect::<Vec<_>>();
            return Ok(
                json!({"local_only":true,"state":"awaiting_confirmation","items":ranges,
               "account_id":self.app.account_id(),"account_name":self.app.account_name(),
               "count":removed,"issued_at":issued,"expires_at":issued+300,"confirmation":confirmation}),
            );
        }
        require(
            (0..300).contains(&t.saturating_sub(issued)) && q.confirmation == confirmation,
            "STALE",
            "删除范围、登录或有效期已变化，请重新预览。",
        )?;
        cache.parts.retain(|id, _| !ids.contains(id));
        if cache
            .current_week
            .is_some_and(|week| !cache.parts.contains_key(&Schedule.id("", week)))
        {
            cache.current_week = None;
        }
        self.store_cache(&mut cache)?;
        Ok(
            json!({"local_only":true,"state":"removed","count":removed,"parts":ids.len(),"remaining":cache.parts.len()}),
        )
    }
}
