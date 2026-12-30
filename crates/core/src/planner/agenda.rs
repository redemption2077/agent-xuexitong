//! A read-only projection of existing verified sources onto Beijing calendar dates.
//! Deadlines, flexible exam windows and occupied intervals have different semantics.
use super::*;
use crate::{
    catalog::{ActivityFilter, Agenda, Classroom, ExportAgenda, PlannerExport},
    courses::Course,
    schedule::local_ms,
};
use serde_json::Map;
use std::collections::BTreeMap;

const MAX_ROWS: usize = 2400;
const MAX_PAIRS: usize = 240;

struct Filter {
    from: Date,
    to: Date,
    course: String,
    search: String,
    include_done: bool,
    all_dates: bool,
}
impl Filter {
    fn new(
        from: &str,
        to: &str,
        course: &str,
        query: &str,
        include_done: bool,
        local: bool,
    ) -> Result<Self> {
        course_key(course)?;
        let all_dates = local && from.is_empty() && to.is_empty();
        let first = if from.is_empty() {
            beijing().date()
        } else {
            date(from)?
        };
        let last = if to.is_empty() {
            first + Duration::days(6)
        } else {
            date(to)?
        };
        require(
            first <= last && (local || (last - first).whole_days() < 92),
            "BAD_RANGE",
            "请核对起止日期，跨来源日程每次最多查询 92 天。",
        )?;
        require(
            query.chars().count() <= 180,
            "INVALID_INPUT",
            "搜索文字过长。",
        )?;
        Ok(Self {
            from: first,
            to: last,
            course: course.to_owned(),
            search: query.trim().to_lowercase(),
            include_done,
            all_dates,
        })
    }
    fn matches(&self, row: &Value) -> bool {
        (self.include_done || row["done"] != true)
            && (self.course.is_empty() || row["course"] == self.course)
            && (self.search.is_empty()
                || [
                    "title",
                    "notes",
                    "course",
                    "course_name",
                    "teacher",
                    "location",
                    "kind_label",
                ]
                .iter()
                .any(|k| string(&row[*k]).to_lowercase().contains(&self.search)))
    }
    fn overlaps(&self, start: Stamp, end: Option<Stamp>) -> bool {
        self.all_dates
            || (start.date() <= self.to
                && end.map_or(start.date() >= self.from, |e| e > self.from.midnight()))
    }
}

#[derive(Default)]
struct Rows {
    items: Vec<Value>,
    undated: Vec<Value>,
    errors: Vec<Value>,
    coverage: Map<String, Value>,
    next: Option<u64>,
    clipped: usize,
    unassigned: usize,
    partial: bool,
}
impl Rows {
    fn push(&mut self, filter: &Filter, mut row: Value) -> Result<()> {
        if !filter.matches(&row) {
            if !filter.course.is_empty() && row["course"] == "" && row["source"] != "local" {
                self.unassigned += 1;
            }
            return Ok(());
        }
        let start = stamp(&string(&row["start"])).ok();
        let end = stamp(&string(&row["end"])).ok();
        if let Some(start) = start
            && !filter.overlaps(start, end)
        {
            return Ok(());
        }
        if self.items.len() + self.undated.len() >= MAX_ROWS {
            self.clipped += 1;
            return Ok(());
        }
        if row["source"] != "local" {
            row["editable"] = json!(false);
            row["id"] = json!(fingerprint(&(
                &row["source"],
                &row["course"],
                &row["ref"],
                &row["start"]
            ))?);
        }
        if let Some(s) = start {
            row["start"] = json!(iso(s));
            if let Some(e) = end {
                if e <= s {
                    self.errors
                        .push(json!({"source":row["source"],"reason":"BAD_TIMES","id":row["id"]}));
                    row["end"] = json!("");
                    row["timing"] = json!("point");
                } else {
                    row["end"] = json!(iso(e));
                }
            } else {
                row["end"] = json!("");
            }
            self.items.push(row);
        } else {
            if row["source"] != "local" && row["deadline_status"] != "none" {
                self.partial = true;
            }
            self.undated.push(row);
        }
        Ok(())
    }

    fn consume(&mut self, source: Source, reply: Result) -> Result<Vec<Value>> {
        let mut data = match reply {
            Ok(v) => v,
            Err(e) if e.fatal() => return Err(e),
            Err(e) => {
                self.errors
                    .push(json!({"source":source,"reason":e.code,"message":e.message}));
                return Ok(vec![]);
            }
        };
        if data["complete"] == false {
            self.partial = true;
        }
        if let Some(next) = data["next_offset"].as_u64() {
            self.next = Some(self.next.map_or(next, |previous| previous.min(next)));
        }
        if data["unparsed"].as_u64().unwrap_or(0) > 0 {
            self.errors
                .push(json!({"source":source,"reason":"UNPARSED","count":data["unparsed"]}));
        }
        if let Some(errors) = data["errors"].as_array() {
            for err in errors {
                let mut row = err.clone();
                row["source"] = json!(source);
                self.errors.push(row);
            }
        }
        let rows = data["items"]
            .take()
            .as_array_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        if let Some(m) = data.as_object_mut() {
            m.remove("items");
            m.remove("errors");
        }
        self.coverage.insert(string(&json!(source)), data);
        Ok(rows)
    }

    fn local(&mut self, c: &Client<'_>, f: &Filter) -> Result<()> {
        for row in c.book()?.items {
            self.push(f, row.view())?;
        }
        self.coverage
            .insert("local".into(), json!({"local_only":true}));
        Ok(())
    }

    fn lessons(&mut self, c: &Client<'_>, f: &Filter) -> Result<()> {
        let courses = match c.courses() {
            Ok(v) => v,
            Err(e) if e.fatal() => return Err(e),
            Err(e) => {
                self.errors.push(
                    json!({"source":"lesson","reason":e.code,"message":"未能核对课表的课程编号。"}),
                );
                vec![]
            }
        };
        for row in self.consume(Source::Lesson, c.schedule_range(f.from, f.to))? {
            let key = lesson_course(&row, &courses);
            let when = |name: &str| format!("{}T{}", string(&row["day"]), string(&row[name]));
            if row["start"] == "" || row["end"] == "" {
                self.errors.push(json!({"source":"lesson","reason":"NO_TIMES","date":row["day"],"first":row["first"]}));
            }
            self.push(f,json!({"source":"lesson","kind_label":"上课","timing":"block",
                "title":row["name"],"course":key,"course_name":row["name"],"location":row["room"],
                "start":when("start"),"end":when("end"),"teacher":row["teacher"],"first":row["first"],"last":row["last"],
                "week":row["week"],"ref":fingerprint(&row)?,"day":row["day"]}))?;
        }
        Ok(())
    }

    fn homework(&mut self, c: &Client<'_>, f: &Filter, q: &Agenda) -> Result<()> {
        for row in self.consume(Source::Homework, c.deadlines(&q.course, q.offset, q.limit))? {
            self.push(f,json!({"source":"homework","kind_label":"作业截止","timing":"deadline",
                "title":row["title"],"course":row["course"]["key"],"course_name":row["course"]["name"],
                "teacher":row["course"]["teacher"],"start":row["deadline"],"deadline_status":row["deadline_status"],"year_estimated":row["year_estimated"],
                "ref":row["work_id"],"work_id":row["work_id"],"status":row["status"],"done":false}))?;
        }
        Ok(())
    }

    fn activities(&mut self, c: &Client<'_>, f: &Filter, q: &Agenda) -> Result<()> {
        let list = Classroom {
            course: q.course.clone(),
            ongoing: false,
            category: ActivityFilter::All,
            offset: q.offset,
            limit: q.limit,
        };
        for row in self.consume(Source::Activity, c.classroom(list))? {
            let wall = |k: &str| local_ms(&row[k]).map(|t| iso(t.date().with_time(t.time())));
            let opens = wall("starts_at");
            let due = wall("ends_at").filter(|end| opens.as_ref().is_none_or(|start| end > start));
            let live = matches!(int(&row["type_id"]), Some(17 | 51 | 56 | 64));
            let timing = match (live, opens.is_some(), due.is_some()) {
                (true, true, true) => "block",
                (_, _, true) => "deadline",
                _ => "point",
            };
            let start = if live {
                opens.as_ref().or(due.as_ref())
            } else {
                due.as_ref().or(opens.as_ref())
            };
            self.push(f,json!({"source":"activity","kind_label":row["type_name"],
                "title":row["title"],"course":row["course"]["key"],"course_name":row["course"]["name"],
                "start":start,"opens_at":opens,"live":live,
                "end":if timing=="block"{due.as_ref()}else{None},
                "deadline":if timing=="deadline"{due.as_ref()}else{None},
                "ref":row["id"],"activity_id":row["id"],"status":row["status"],"type_id":row["type_id"],
                "closed":row["status_code"]==2,"done":null,"timing":timing}))?;
        }
        Ok(())
    }

    fn exams(&mut self, c: &Client<'_>, f: &Filter) -> Result<()> {
        for row in self.consume(Source::Exam, c.exams(""))? {
            let start = stamp(&string(&row["start"])).ok();
            let end = stamp(&string(&row["end"])).ok();
            let minutes = string(&row["durationMin"])
                .trim_end_matches("分钟")
                .trim()
                .parse::<i64>()
                .ok();
            let fixed = start
                .zip(end)
                .zip(minutes)
                .is_some_and(|((s, e), m)| m > 0 && (e - s).whole_minutes() == m);
            let timing = if fixed { "block" } else { "window" };
            let key = string(&row["course_key"]);
            let done = matches!(
                row["answer"].as_str(),
                Some("已交卷" | "已交" | "已提交" | "已完成")
            );
            self.push(
                f,
                json!({"source":"exam","kind_label":"考试","timing":timing,
                "title":row["name"],"course":key,"start":row["start"],"end":row["end"],
                "ref":row["exam_key"],"exam_key":row["exam_key"],"status":row["status"],
                "answer":row["answer"],"duration_minutes":minutes,"done":done}),
            )?;
        }
        Ok(())
    }

    fn finish(mut self, f: &Filter) -> Result {
        self.items.sort_by(|a, b| {
            a["start"]
                .as_str()
                .cmp(&b["start"].as_str())
                .then_with(|| (b["timing"] == "block").cmp(&(a["timing"] == "block")))
                .then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
        });
        if self.clipped > 0 {
            self.errors
                .push(json!({"reason":"ROW_LIMIT","skipped":self.clipped}));
        }
        if self.unassigned > 0 {
            self.errors
                .push(json!({"reason":"NO_COURSE_KEY","excluded":self.unassigned}));
        }
        let (conflicts, count) = collisions(&mut self.items);
        let complete = self.errors.is_empty() && !self.partial;
        let from = (!f.all_dates).then(|| f.from.to_string());
        let to = (!f.all_dates).then(|| f.to.to_string());
        let mut counts = BTreeMap::<String, usize>::new();
        for item in &self.items {
            *counts.entry(string(&item["source"])).or_default() += 1;
        }
        Ok(
            json!({"from":from,"to":to,"timezone":"Asia/Shanghai","now":iso(current()),"items":self.items,
            "undated":self.undated,"counts":counts,"conflicts":conflicts,"conflict_count":count,
            "conflicts_truncated":count>MAX_PAIRS,"complete":complete,"errors":self.errors,"coverage":self.coverage,"next_offset":self.next}),
        )
    }
}

fn lesson_course(row: &Value, courses: &[Course]) -> String {
    let key = string(&row["course_key"]);
    if !key.is_empty() {
        return key;
    }
    // A lesson name is useful only if it identifies one course and the
    // teacher (when both fields exist) does not contradict that match.
    let mut matches = courses.iter().filter(|c| {
        c.name == row["name"]
            && (c.teacher.is_empty() || row["teacher"] == "" || c.teacher == row["teacher"])
    });
    if let Some(c) = matches.next()
        && matches.next().is_none()
    {
        return c.key.clone();
    }
    String::new()
}

fn collisions(rows: &mut [Value]) -> (Vec<Value>, usize) {
    let mut edges = Vec::new();
    let mut counts = vec![0; rows.len()];
    let mut total = 0;
    let mut blocks: Vec<usize> = vec![];
    for (i, row) in rows.iter().enumerate() {
        if row["done"] == true || row["transparent"] == true || row["closed"] == true {
            continue;
        }
        let start = row["start"].as_str().unwrap_or_default();
        blocks.retain(|&j| rows[j]["end"].as_str().is_some_and(|end| end > start));
        let busy = row["timing"] == "block" && row["end"] != "";
        for &j in &blocks {
            let previous = &rows[j];
            if !busy && previous["timing"] != "block" {
                continue;
            }
            let reason = if row["timing"] == "window" || previous["timing"] == "window" {
                "window"
            } else if busy {
                "overlap"
            } else {
                "deadline"
            };
            counts[j] += 1;
            counts[i] += 1;
            total += 1;
            if edges.len() < MAX_PAIRS {
                edges.push(
                    json!({"left":previous["id"],"right":row["id"],"type":reason,"start":start}),
                );
            }
        }
        if (busy || row["timing"] == "window") && row["end"] != "" {
            blocks.push(i);
        }
    }
    for (row, n) in rows.iter_mut().zip(counts) {
        row["conflict_count"] = json!(n);
    }
    (edges, total)
}

pub(super) fn local(c: &Client<'_>, q: PlannerEvents) -> Result {
    let f = Filter::new(&q.from, &q.to, &q.course, &q.query, q.include_done, true)?;
    let mut rows = Rows::default();
    rows.local(c, &f)?;
    let mut result = rows.finish(&f)?;
    result["local_only"] = json!(true);
    Ok(result)
}

impl Client<'_> {
    pub(crate) fn agenda(&self, q: Agenda) -> Result {
        let f = Filter::new(&q.from, &q.to, &q.course, &q.query, q.include_done, false)?;
        let sources = q.sources.iter().copied().collect::<BTreeSet<_>>();
        require(
            q.sources.len() == sources.len()
                && (1..=30).contains(&q.limit)
                && (q.course.is_empty() || q.offset == 0),
            "INVALID_INPUT",
            "请核对日程来源和课程分页。",
        )?;
        let include = |s| sources.is_empty() || sources.contains(&s);
        let mut rows = Rows::default();
        if include(Source::Local) {
            rows.local(self, &f)?;
        }
        if include(Source::Lesson) {
            rows.lessons(self, &f)?;
        }
        if include(Source::Exam) {
            rows.exams(self, &f)?;
        }
        if include(Source::Homework) {
            rows.homework(self, &f, &q)?;
        }
        if include(Source::Activity) {
            rows.activities(self, &f, &q)?;
        }
        rows.finish(&f)
    }
    pub(crate) fn export_agenda(&self, q: ExportAgenda) -> Result {
        let data = self.agenda(Agenda {
            from: q.from,
            to: q.to,
            course: q.course,
            query: q.query,
            include_done: q.include_done,
            sources: q.sources,
            offset: q.offset,
            limit: q.limit,
        })?;
        ical::export(self, data, q.inline, q.alarm_minutes)
    }
    pub(crate) fn planner_export(&self, q: PlannerExport) -> Result {
        let data = local(
            self,
            PlannerEvents {
                from: q.from,
                to: q.to,
                course: q.course,
                query: q.query,
                include_done: q.include_done,
            },
        )?;
        ical::export(self, data, q.inline, None)
    }
}
