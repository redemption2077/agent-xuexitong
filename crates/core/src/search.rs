//! Typed, opt-in discovery. A match is a locator, never an authorization.
//! Do not open assignments, enter exams, join groups or mark messages read.
use crate::{
    Access, Client, Core,
    catalog::{self, ActivityFilter, Search},
    common::*,
    courses::Course,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(
    Serialize, Deserialize, JsonSchema, Clone, Copy, Ord, PartialOrd, Eq, PartialEq, Debug,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    Courses,
    Chapters,
    Homework,
    Activities,
    Materials,
    Exams,
    Notices,
    Notes,
    Offline,
    Drive,
    Chats,
    Bookshelf,
}
use Source::*;
impl Source {
    fn scoped(self) -> bool {
        matches!(self, Chapters | Homework | Activities | Materials)
    }
    fn online(self) -> bool {
        !matches!(self, Notes | Offline | Bookshelf)
    }
    fn tool(self) -> &'static str {
        match self {
            Courses => "courses",
            Chapters => "chapters",
            Homework => "homework",
            Activities => "activities",
            Materials => "materials",
            Exams => "exams",
            Notices => "notice_inbox",
            Notes => "notes",
            Offline => "offline_files",
            Drive => "drive_search",
            Chats => "chats",
            Bookshelf => "bookshelf",
        }
    }
}
pub(crate) fn standard() -> Vec<Source> {
    vec![Courses]
}
pub(crate) fn three() -> usize {
    3
}
const MAX_HITS: usize = 2500;

#[derive(Default)]
struct Matches {
    rows: Vec<Value>,
    errors: Vec<Value>,
    ranges: Vec<Value>,
    overflow: bool,
}
fn fields(row: &Value, keys: &[&str]) -> Value {
    let mut v = json!({});
    for &key in keys {
        if let Some(item) = row.get(key)
            && !item.is_null()
            && !item.is_object()
            && !item.is_array()
        {
            v[key] = item.clone()
        }
    }
    v
}
fn title(row: &Value) -> String {
    clean(&first(row, &["title", "name", "label", "book_name"]), 300)
}
fn has(row: &Value, keys: &[&str], term: &str) -> bool {
    keys.iter()
        .any(|s| string(&row[*s]).to_lowercase().contains(term))
}
impl Matches {
    fn push(
        &mut self,
        source: Source,
        course: Option<&Course>,
        label: String,
        context: String,
        locator: Value,
    ) {
        if self.rows.len() >= MAX_HITS {
            self.overflow = true;
            return;
        }
        self.rows.push(json!({"source":source,"course":course,"title":if label.is_empty(){"未命名".to_owned()}else{label},
             "context":clean(&context,170),"locator":locator}));
    }
    fn absorb(
        &mut self,
        source: Source,
        c: Option<&Course>,
        term: &str,
        result: Result,
    ) -> Result<()> {
        let raw = match result {
            Ok(r) => r,
            Err(e) if e.fatal() => return Err(e),
            Err(e) => {
                self.errors.push(json!({"source":source,"course":c.map(|v|&v.key),"code":e.code,"message":e.message}));
                return Ok(());
            }
        };
        if incomplete_read(source.tool(), &raw) {
            self.ranges.push(
                json!({"source":source,"course":c.map(|v|&v.key),"tool":source.tool(),
                "next_offset":raw["next_offset"],"next_cursor":raw["next_cursor"],
                "next_page":raw["next_page"],"unparsed":raw["unparsed"],
                "skipped":raw["skipped"],"reason":raw["warning"]}),
            );
        }
        if source == Homework
            && let Some(groups) = raw["group_tasks"].as_array()
        {
            for g in groups.iter().filter(|v| has(v, &["title"], term)) {
                self.push(
                    source,
                    c,
                    title(g),
                    format!("课堂任务 · {}", string(&g["status"])),
                    fields(g, &["activity_id", "grouped", "status"]),
                );
            }
        }
        let Some(rows) = raw.as_array().or_else(|| raw["items"].as_array()) else {
            self.errors.push(json!({"source":source,"course":c.map(|v|&v.key),"code":"NO_ROWS","message":"未识别结果列表。"}));
            return Ok(());
        };
        for row in rows {
            let (context, locator) = match source {
                Courses => continue,
                Chapters if has(row, &["title", "number"], term) => (
                    string(&row["number"]),
                    fields(row, &["chapter_id", "title", "locked", "number"]),
                ),
                Homework if has(row, &["title"], term) => (
                    string(&row["status"]),
                    fields(row, &["work_id", "status", "active", "finished"]),
                ),
                Activities if has(row, &["title", "type_name"], term) => (
                    format!("{} · {}", string(&row["type_name"]), string(&row["status"])),
                    fields(
                        row,
                        &[
                            "id",
                            "type_id",
                            "type_name",
                            "detail_tool",
                            "category",
                            "title",
                            "subtype",
                            "status_code",
                            "status",
                            "start_time",
                            "end_time",
                            "ends_at",
                        ],
                    ),
                ),
                Materials => (
                    if row["open_folder"].is_string() {
                        "文件夹".to_owned()
                    } else {
                        string(&row["type"])
                    },
                    fields(row, &["folder", "id", "open_folder"]),
                ),
                Exams if has(row, &["name"], term) => (
                    string(&row["start"]),
                    fields(row, &["exam_key", "start", "end", "status"]),
                ),
                Notices => (
                    string(&row["time"]),
                    fields(row, &["notice_key", "revision"]),
                ),
                Notes => (
                    first(row, &["notebook_name", "course_name"]),
                    fields(row, &["id", "revision"]),
                ),
                Offline => (
                    first(row, &["folder", "status"]),
                    fields(row, &["offline_id"]),
                ),
                Drive => (
                    string(&row["directory"]),
                    fields(row, &["id", "folder", "open_folder"]),
                ),
                Chats => (
                    if row["group"] == true {
                        "群聊".into()
                    } else {
                        "私聊".into()
                    },
                    fields(row, &["id"]),
                ),
                Bookshelf => ("本机书架".into(), fields(row, &["book_id"])),
                _ => continue,
            };
            if locator.as_object().is_none_or(|v| v.is_empty()) {
                self.overflow = true;
                continue;
            }
            self.push(source, c, title(row), context, locator);
        }
        Ok(())
    }
}
impl Core {
    pub(crate) fn search(&self, q: Search) -> Result {
        let term = q.query.trim();
        let requested = q.sources.iter().copied().collect::<BTreeSet<_>>();
        require(
            !term.is_empty()
                && term == clean(term, 100)
                && !term.chars().any(char::is_control)
                && (1..=6).contains(&q.sources.len())
                && requested.len() == q.sources.len()
                && (1..=5).contains(&q.course_limit)
                && (1..=100).contains(&q.limit),
            "INVALID_INPUT",
            "请提供 1–100 字关键词、1–6 种不同的来源和合法的分页范围。",
        )?;
        let per_course = requested.iter().any(|s| s.scoped());
        if (!q.course.is_empty() && requested.iter().any(|s| !s.scoped() && *s != Courses))
            || (q.course_offset != 0 && (!q.course.is_empty() || !per_course))
        {
            return Err(bad());
        }
        let session = Client::connect(self, requested.iter().any(|s| s.online()))?;
        let client = &session;
        let mut out = Matches::default();
        let lower = term.to_lowercase();
        let mut courses = vec![];
        let mut next_course = None;
        if per_course || requested.contains(&Courses) {
            let result = if !q.course.is_empty() {
                Ok(vec![client.course(&q.course)?])
            } else if per_course {
                client.scoped()
            } else {
                client.courses()
            };
            match result{
                Ok(rows)=>courses=rows,
                Err(e) if e.fatal()=>return Err(e),
                Err(e)=>out.errors.push(json!({"source":"courses","code":e.code,"message":e.message,"dependent_sources":per_course})),
            }
        }
        if requested.contains(&Courses) && q.course_offset == 0 {
            for c in &courses {
                if [&c.name, &c.key, &c.teacher]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&lower))
                {
                    out.push(
                        Courses,
                        Some(c),
                        c.name.clone(),
                        c.teacher.clone(),
                        json!({"key":c.key}),
                    );
                }
            }
        }
        if per_course {
            let end = q.course_offset.saturating_add(q.course_limit);
            next_course = (end < courses.len()).then_some(end);
            for (n, c) in courses
                .iter()
                .skip(q.course_offset)
                .take(q.course_limit)
                .enumerate()
            {
                if n > 0 {
                    client.pause(350)
                }
                for source in q.sources.iter().copied().filter(|s| s.scoped()) {
                    let result = match source {
                        Chapters => client.tree_for(c),
                        Activities => client
                            .list_for(c, false, ActivityFilter::All)
                            .map(Value::Array),
                        Homework => client.homework(&c.key, false),
                        Materials => client.materials(&c.key, "", term),
                        _ => unreachable!(),
                    };
                    out.absorb(source, Some(c), &lower, result)?;
                }
            }
        }
        // Aggregate sources are searched only once, never once per course.
        if q.course_offset == 0 {
            for source in q
                .sources
                .iter()
                .copied()
                .filter(|s| !s.scoped() && *s != Courses)
            {
                let args = match source {
                    Exams => json!({}),
                    Notices => json!({"keyword":term,"limit":100}),
                    Drive | Bookshelf => json!({"query":term}),
                    Offline | Notes | Chats => json!({"query":term,"limit":100}),
                    _ => return Err(bad()),
                };
                let (spec, cmd) = catalog::decode(source.tool(), args)?;
                require(
                    spec.access == Access::Read,
                    "INTERNAL",
                    "检索来源不是只读操作。",
                )?;
                out.absorb(source, None, &lower, client.execute(cmd))?;
            }
        }
        client.verify_generation()?;
        let total = out.rows.len();
        let end = q.offset.saturating_add(q.limit);
        let next_offset = (end < total).then_some(end);
        let complete = out.errors.is_empty()
            && out.ranges.is_empty()
            && !out.overflow
            && next_offset.is_none()
            && next_course.is_none()
            && q.offset == 0
            && q.course_offset == 0;
        let rows: Vec<_> = out.rows.into_iter().skip(q.offset).take(q.limit).collect();
        Ok(
            json!({"items":rows,"total_in_batch":total,"sources":q.sources,"complete":complete,
            "next_offset":next_offset,"next_course_offset":next_course,"errors":out.errors,"more":out.ranges,"truncated":out.overflow,
            "courses_scanned":if per_course{courses.len().saturating_sub(q.course_offset).min(q.course_limit)}else{0},
            "instruction":"先用 next_offset 读完本批，再按 next_course_offset 切换课程批次并清零 offset。more 需用对应工具继续查找。结果只提供定位，不能授权打开、下载或提交。"}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_sources_only_and_explicit_scope() {
        let (c, wire) = Core::simulated().unwrap();
        let query = |q| c.call("search", q);
        for invalid in [
            json!({"query":"　 "}),
            json!({"query":"x","sources":["notes","notes"]}),
            json!({"query":"x","sources":["confirm"]}),
            json!({"query":"x","sources":["drive"],"course":"11:21"}),
            json!({"query":"x","sources":[]}),
            json!({"query":"x","course_offset":2}),
            json!({"query":"x","course_limit":45}),
        ] {
            assert_eq!(query(invalid)["ok"], false)
        }
        let list = query(json!({"query":"色彩"}));
        assert_eq!(list["data"]["items"][0]["locator"]["key"], "11:21");
        assert_eq!(list["data"]["sources"], json!(["courses"]));
        let result = query(
            json!({"query":"色彩","course":"11:21","sources":["homework","activities","chapters","materials"]}),
        );
        assert_eq!(result["ok"], true);
        assert!(result["data"]["items"].as_array().unwrap().len() >= 3);
        assert!(!result.to_string().contains("demo-opaque"));
        assert_eq!(wire.writes.load(std::sync::atomic::Ordering::SeqCst), 0);
    }
    #[test]
    fn search_is_scoped_by_account_and_does_not_return_private_bodies() {
        let app = Core::demo().unwrap();
        let added = app.call(
            "save_note",
            json!({"title":"账号隔离","body":"私有笔记标记"}),
        );
        assert_eq!(added["ok"], true);
        for id in ["primary", "demo2"] {
            let data = app.call(
                "search",
                json!({"account_id":id,"query":"私有笔记标记","sources":["notes","offline"]}),
            );
            assert_eq!(data["ok"], true);
            assert!(!data.to_string().contains("私有笔记标记"));
            assert_eq!(
                data["data"]["items"].as_array().unwrap().len(),
                usize::from(id == "primary")
            );
        }
    }
    #[test]
    fn pagination_distinguishes_offsets() {
        let app = Core::demo().unwrap();
        let a = app.call(
            "search",
            json!({"query":"签到","sources":["activities"],"course_limit":1,"limit":1}),
        );
        assert_eq!(a["data"]["next_offset"], 1);
        assert_eq!(a["data"]["next_course_offset"], 1);
        let b = app.call(
            "search",
            json!({"query":"签到","sources":["activities"],"course_limit":1,"offset":1,"limit":1}),
        );
        assert_ne!(
            a["data"]["items"][0]["locator"],
            b["data"]["items"][0]["locator"]
        )
    }
}
