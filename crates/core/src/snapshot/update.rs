//! Only this module contacts the platform. Every caller supplies an explicit
//! source list, and all per-course reads use verified class keys.
use super::*;
use crate::{
    catalog::{SnapshotUpdate, View},
    courses::Course,
    schedule::{beijing, iso},
    work::{self, Work},
};

#[derive(Default)]
struct Projection {
    rows: Vec<Row>,
    gaps: BTreeMap<String, usize>,
}
impl Projection {
    fn gap(&mut self, code: &str) {
        *self.gaps.entry(code.to_owned()).or_default() += 1;
    }
}

#[derive(Default)]
struct Report {
    outcomes: Vec<Value>,
    saved: usize,
    changed: bool,
    incomplete: bool,
    used: usize,
}
impl Report {
    fn accept(
        &mut self,
        cache: &mut Cache,
        scope: Scope,
        result: Result<Projection>,
    ) -> Result<()> {
        let id = scope.id();
        let ts = now();
        let prior = cache.parts.get(&id);
        let previous_size = prior
            .map(|p| serde_json::to_vec(p).map(|v| v.len()))
            .transpose()
            .map_err(|_| bad())?
            .unwrap_or(0);
        let mut outcome = json!(scope);
        outcome["part_id"] = json!(id);
        outcome["attempted_at"] = json!(ts);
        let next = result.and_then(|projection| {
            require(
                projection.rows.len() <= MAX_ROWS
                    && (prior.is_some() || cache.parts.len() < MAX_PARTS),
                "SNAPSHOT_LIMIT",
                "快照范围过多，请先清理旧范围。",
            )?;
            outcome["gaps"] = json!(projection.gaps);
            if !projection.gaps.is_empty() {
                self.incomplete = true;
                // A partial refresh never replaces an older record, even
                // when the new server response claims zero items.
                if prior.is_some() || projection.rows.is_empty() {
                    return Err(err("INCOMPLETE", "本次未能完整核实该范围。"));
                }
            }
            let part = Part {
                scope,
                captured_at: ts,
                rows: projection.rows,
                gaps: projection.gaps,
                failed: None,
            };
            let size = serde_json::to_vec(&part).map_err(|_| bad())?.len();
            let total = self.used.saturating_sub(previous_size) + size + id.len() + 4;
            require(
                total <= MAX_SIZE as usize - 64 * 1024,
                "SNAPSHOT_LIMIT",
                "本机快照容量不足，请先清理旧范围。",
            )?;
            self.used = total;
            Ok(part)
        });
        match next {
            Ok(part) => {
                outcome["state"] = json!(if part.gaps.is_empty() {
                    "saved"
                } else {
                    "partial"
                });
                outcome["count"] = json!(part.rows.len());
                outcome["captured_at"] = json!(ts);
                cache.parts.insert(id, part);
                self.saved += 1;
                self.changed = true;
            }
            Err(e) if e.fatal() => return Err(e),
            Err(e) => {
                self.incomplete = true;
                outcome["reason"] = json!(e.code);
                outcome["message"] = json!(e.message);
                if let Some(old) = cache.parts.get_mut(&id) {
                    old.failed = Some(Failure {
                        attempted_at: ts,
                        reason: e.code.into(),
                    });
                    outcome["state"] = json!("retained");
                    outcome["count"] = json!(old.rows.len());
                    outcome["captured_at"] = json!(old.captured_at);
                    self.changed = true;
                } else {
                    outcome["state"] = json!("failed");
                }
            }
        }
        self.outcomes.push(outcome);
        Ok(())
    }
}

impl SnapshotUpdate {
    pub(crate) fn validate(&self) -> Result<()> {
        let distinct = |keys: &[String]| keys.iter().collect::<BTreeSet<_>>().len() == keys.len();
        let needs_courses = self.sources.iter().any(|s| s.per_course());
        require(
            !self.sources.is_empty()
                && self.sources.iter().collect::<BTreeSet<_>>().len() == self.sources.len(),
            "INVALID_INPUT",
            "请明确选择要写入的范围，不重复选择。",
        )?;
        require(
            needs_courses != self.courses.is_empty()
                && self.courses.len() <= 12
                && self.courses.iter().all(|s| course_key(s))
                && distinct(&self.courses),
            "INVALID_INPUT",
            "章节、普通作业或截止时间需显式选择 1–12 个不重复的课程 key。",
        )?;
        require(
            (self.sources.contains(&Schedule) || self.weeks.is_empty() && !self.all_weeks)
                && (!self.all_weeks || self.weeks.is_empty())
                && self.weeks.iter().all(|n| (1..=36).contains(n))
                && self.weeks.iter().collect::<BTreeSet<_>>().len() == self.weeks.len(),
            "INVALID_INPUT",
            "请选择不重复的 1–36 周或单独指定整个学期。",
        )
    }
}

fn directory(courses: &[Course]) -> Projection {
    let rows = courses
        .iter()
        .map(|c| Row::Course {
            course: c.key.clone(),
            title: title(&c.name),
            teacher: safe(&c.teacher, 100),
        })
        .collect();
    Projection {
        rows,
        ..Default::default()
    }
}
fn chapters(tree: Value) -> Result<Projection> {
    let mut result = Projection::default();
    if tree["complete"] != true {
        result.gap("CHAPTERS_INCOMPLETE");
    }
    for item in tree["items"].as_array().ok_or_else(unknown)? {
        result.rows.push(Row::Chapter {
            number: safe(&string(&item["number"]), 30),
            title: title(&string(&item["title"])),
            locked: item["locked"].as_bool().ok_or_else(unknown)?,
        });
    }
    Ok(result)
}
fn works(list: &[Work]) -> Projection {
    let rows = list
        .iter()
        .map(|item| Row::Work {
            title: title(&item.title),
            status: safe(&item.status, 40),
            finished: item.finished(),
        })
        .collect();
    Projection {
        rows,
        ..Default::default()
    }
}
fn exams(data: Value) -> Result<Projection> {
    let mut result = Projection::default();
    if let Some(count) = data["unparsed"].as_u64().filter(|&v| v > 0) {
        result.gaps.insert("UNPARSED".into(), count as usize);
    }
    for exam in data["items"].as_array().ok_or_else(unknown)? {
        let key = string(&exam["course_key"]);
        let duration = string(&exam["durationMin"])
            .trim()
            .trim_end_matches("分钟")
            .trim()
            .parse::<u32>()
            .ok();
        result.rows.push(Row::Exam {
            title: title(&string(&exam["name"])),
            course: if course_key(&key) { key } else { String::new() },
            start: safe(&string(&exam["start"]), 20),
            end: exam["end"].as_str().map(|s| safe(s, 20)),
            duration_minutes: duration,
            status: safe(&string(&exam["status"]), 40),
        });
    }
    Ok(result)
}
fn timetable(scope: &mut Scope, data: Value) -> Result<Projection> {
    let week = data["week"].as_u64().ok_or_else(unknown)? as usize;
    let max = data["max_week"].as_u64().ok_or_else(unknown)? as usize;
    require(
        (1..=max.min(36)).contains(&week),
        "BAD_WEEK",
        "该周超出当前学期范围。",
    )?;
    scope.week = week;
    scope.semester_start = data["semester_start"]
        .as_str()
        .filter(|s| day(s))
        .map(str::to_owned);
    let mut result = Projection::default();
    if scope.semester_start.is_none() {
        result.gap("NO_DATES");
    }
    for r in data["lessons"].as_array().ok_or_else(unknown)? {
        let key = string(&r["course_key"]);
        let d = string(&r["day"]);
        let start = safe(&string(&r["start"]), 5);
        let end = safe(&string(&r["end"]), 5);
        if !day(&d) || start.is_empty() || end.is_empty() {
            result.gap("NO_TIMES");
        }
        result.rows.push(Row::Lesson {
            course: if course_key(&key) { key } else { String::new() },
            title: title(&string(&r["name"])),
            teacher: safe(&string(&r["teacher"]), 100),
            room: safe(&string(&r["room"]), 120),
            day: if day(&d) { d } else { String::new() },
            weekday: r["weekday"].as_u64().ok_or_else(unknown)? as u8,
            first: r["first"].as_u64().ok_or_else(unknown)? as u16,
            last: r["last"].as_u64().ok_or_else(unknown)? as u16,
            start,
            end,
        });
    }
    Ok(result)
}

impl Client<'_> {
    fn snapshot_due(&self, c: &Course, list: &[Work], remaining: &mut usize) -> Result<Projection> {
        let mut result = Projection::default();
        for row in list.iter().filter(|r| !r.finished()) {
            // The normal read path refuses timed forms and unsafe redirects.
            let detail = if *remaining == 0 {
                Err(err("DETAIL_LIMIT", "本次最多查询 40 项作业的截止时间。"))
            } else {
                if *remaining != 40 {
                    self.pause(250);
                }
                *remaining -= 1;
                self.work_page(c, row, false)
                    .and_then(|page| Ok(work::detail(page.text()?)))
            };
            let (deadline, estimated) = match detail {
                Ok(d) => {
                    let (time, estimated) =
                        work::due_time(&string(&d["deadline"]), beijing().date());
                    if time.is_none() {
                        result.gap("TIME_UNKNOWN");
                    }
                    (time.map(iso), estimated)
                }
                Err(e) if e.fatal() => return Err(e),
                Err(e) => {
                    result.gap(e.code);
                    (None, false)
                }
            };
            result.rows.push(Row::Deadline {
                title: title(&row.title),
                status: safe(&row.status, 40),
                deadline,
                year_estimated: estimated,
            });
        }
        Ok(result)
    }

    fn snapshot_weeks(
        &self,
        q: &SnapshotUpdate,
        cache: &mut Cache,
        report: &mut Report,
    ) -> Result<()> {
        let mut weeks = q.weeks.clone();
        let mut current = 0;
        let mut first = None;
        if weeks.is_empty() {
            match self.schedule(0, View::Week) {
                Ok(v) => {
                    current = v["week"].as_u64().unwrap_or_default() as usize;
                    if q.all_weeks {
                        let max = v["max_week"].as_u64().unwrap_or_default().min(36) as usize;
                        weeks = (1..=max).collect();
                    } else {
                        weeks.push(current);
                    }
                    first = Some(v);
                }
                Err(e) => {
                    let mut scope = Scope::new(Schedule);
                    scope.week = cache.current_week.unwrap_or_default();
                    return report.accept(cache, scope, Err(e));
                }
            }
        }
        let mut term = None;
        for (index, week) in weeks.into_iter().enumerate() {
            if index > 0 {
                self.pause(160);
            }
            let mut scope = Scope::new(Schedule);
            scope.week = week;
            let data = if week == current && first.is_some() {
                first.take().ok_or_else(unknown)
            } else {
                self.schedule(week, View::Week)
            };
            let result = data
                .and_then(|data| timetable(&mut scope, data))
                .and_then(|result| {
                    if let Some(prior) = &term {
                        require(
                            prior == &scope.semester_start,
                            "TERM_CHANGED",
                            "学期基准已变化，未覆盖原周次。",
                        )?;
                    } else {
                        term = Some(scope.semester_start.clone());
                    }
                    Ok(result)
                });
            report.accept(cache, scope, result)?;
            if week == current && cache.parts.contains_key(&Schedule.id("", week)) {
                cache.current_week = Some(week);
            }
        }
        Ok(())
    }

    pub(crate) fn snapshot_update(&self, q: SnapshotUpdate) -> Result {
        q.validate()?;
        let mut cache = self.load_cache()?;
        let mut report = Report {
            used: serde_json::to_vec(&cache).map_err(|_| bad())?.len(),
            ..Default::default()
        };
        let selected = |s| q.sources.contains(&s);
        if selected(Schedule) {
            self.snapshot_weeks(&q, &mut cache, &mut report)?;
        }
        if selected(Exams) {
            report.accept(
                &mut cache,
                Scope::new(Exams),
                self.exams("").and_then(exams),
            )?;
        }
        if selected(Courses) || !q.courses.is_empty() {
            let all = self.courses();
            if selected(Courses) {
                let result = all
                    .as_ref()
                    .map(|list| directory(list))
                    .map_err(Clone::clone);
                report.accept(&mut cache, Scope::new(Courses), result)?;
            }
            let mut remaining = 40;
            for (i, key) in q.courses.iter().enumerate() {
                if i > 0 {
                    self.pause(300);
                }
                let course = all.as_ref().map_err(Clone::clone).and_then(|list| {
                    list.iter()
                        .find(|c| c.key == *key)
                        .ok_or_else(|| err("COURSE_MISSING", "当前账号没有该课程。"))
                });
                let scope = |source| Scope {
                    source,
                    course: key.clone(),
                    course_name: course.as_ref().map(|c| title(&c.name)).unwrap_or_default(),
                    week: 0,
                    semester_start: None,
                };
                if selected(Chapters) {
                    let section = course
                        .clone()
                        .and_then(|c| self.tree_for(c))
                        .and_then(chapters);
                    report.accept(&mut cache, scope(Chapters), section)?;
                }
                if selected(Homework) || selected(Deadlines) {
                    let list = course.clone().and_then(|c| self.work_list(c));
                    if selected(Homework) {
                        let projection =
                            list.as_ref().map(|list| works(list)).map_err(Clone::clone);
                        report.accept(&mut cache, scope(Homework), projection)?;
                    }
                    if selected(Deadlines) {
                        let projection = course.clone().and_then(|c| {
                            list.and_then(|items| self.snapshot_due(c, &items, &mut remaining))
                        });
                        report.accept(&mut cache, scope(Deadlines), projection)?;
                    }
                }
            }
        }
        if report.changed {
            self.store_cache(&mut cache)?;
        }
        let state = if report.saved == 0 {
            "failed"
        } else if report.incomplete {
            "partial"
        } else {
            "saved"
        };
        Ok(
            json!({"state":state,"local_only":true,"historical":true,"warning":WARNING,
            "captured":report.saved,"complete":!report.incomplete && report.saved>0,
            "items":report.outcomes,"revision":cache.revision,"platform_changed":false}),
        )
    }
}
