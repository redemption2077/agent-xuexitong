//! Student registrations are keyed by both course and class. A course icon without
//! a student relationship must never be turned into a writable registration.
use super::*;
use crate::{courses::Course, net::ANS};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ARCHIVE: &str = "course-archive.json";
pub(super) const ROOT: &str = "-1";

#[derive(Serialize, Deserialize)]
pub(super) struct Archive {
    pub owner: String,
    pub keys: BTreeSet<String>,
}

#[derive(Clone)]
pub(super) struct Registration {
    pub course: Course,
    pub class_name: String,
    school: String,
    count: Option<i64>,
    begin: String,
    end: String,
    pub folder_id: Option<String>,
    pub pinned: Option<bool>,
    pub leave: Option<bool>,
    pub ended: Option<bool>,
    pub filed: Option<bool>,
}
impl Registration {
    fn web(course: Course) -> Self {
        Self {
            course,
            class_name: String::new(),
            school: String::new(),
            count: None,
            begin: String::new(),
            end: String::new(),
            folder_id: None,
            pinned: None,
            leave: None,
            ended: None,
            filed: None,
        }
    }
    fn parse(record: &Value, content: &Value, data: &Value) -> Result<Self> {
        let course_id = required_id(&data["id"])?;
        let class = required_id(&content["id"])?;
        let cpi = match (&record["cpi"], &content["cpi"]) {
            (Value::Null, field) | (field, Value::Null) => required_id(field)?,
            (a, b) => {
                require(
                    string(a) == string(b),
                    "COURSE_AMBIGUOUS",
                    "课程卡片和班级身份不一致。",
                )?;
                required_id(a)?
            }
        };
        let name = short(&string(&data["name"]), 128);
        require(!name.is_empty(), "UNKNOWN_PAGE", "无法确认课程名称。")?;
        let folder_id = match string(&record["cfid"]).as_str() {
            "-1" | "0" => Some(ROOT.to_owned()),
            value if is_id(value) => Some(value.to_owned()),
            _ => None,
        };
        let class_ended = int(&content["state"]);
        let course_ended = int(&data["coursestate"]);
        let ended = if class_ended.is_some_and(|n| n != 0) || course_ended.is_some_and(|n| n != 0) {
            Some(true)
        } else if class_ended == Some(0) {
            Some(false)
        } else {
            None
        };
        Ok(Self {
            course: Course {
                key: format!("{course_id}:{class}"),
                name,
                teacher: short(&first(data, &["teacherfactor", "teacherName"]), 128),
                id: course_id,
                class,
                cpi,
            },
            class_name: short(&string(&content["name"]), 128),
            school: short(&first(data, &["schools", "schoolName", "schoolname"]), 128),
            count: int(&content["studentcount"]).filter(|v| (0..=10_000_000).contains(v)),
            begin: short(&first(content, &["beginDate", "begindate"]), 48),
            end: short(&first(content, &["endDate", "enddate"]), 48),
            folder_id,
            pinned: flag(&record["topsign"]),
            leave: flag(&content["isretire"]),
            ended,
            filed: flag(content.get("isFiled").unwrap_or(&content["isfiled"])),
        })
    }
    pub fn can_leave(&self) -> bool {
        self.leave == Some(true) && self.ended == Some(false) && self.filed != Some(true)
    }
    pub fn can_pin(&self) -> bool {
        self.pinned.is_some() && self.ended == Some(false) && self.filed != Some(true)
    }
    fn summary(&self, archived: bool) -> Value {
        json!({"key":self.course.key,"name":self.course.name,"teacher":self.course.teacher,
            "archived":archived, "pinned":self.pinned})
    }
}

fn required_id(field: &Value) -> Result<String> {
    let raw = string(field);
    require(
        is_id(&raw) && raw != "0",
        "UNKNOWN_PAGE",
        "课程或班级编号无效。",
    )?;
    Ok(raw)
}

pub(super) fn flag(field: &Value) -> Option<bool> {
    match field {
        Value::Bool(b) => Some(*b),
        _ => match string(field).as_str() {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        },
    }
}

pub(super) struct Directory {
    pub rows: Vec<Registration>,
    pub folders: BTreeMap<String, String>,
    pub complete: bool,
    warning: Option<&'static str>,
    pub mobile: bool,
}
impl Directory {
    pub fn parse(value: &Value) -> Result<Self> {
        require(
            flag(&value["result"]) == Some(true),
            "COURSE_FEED",
            "平台暂未提供可核对的个人课程列表。",
        )?;
        let channels = value["channelList"].as_array().ok_or_else(unknown)?;
        let mut rows = Vec::<Registration>::new();
        let mut seen = BTreeSet::new();
        let mut folders = BTreeMap::from([(ROOT.into(), "未分类".into())]);
        let mut complete = value.get("hasMore").is_none_or(|v| flag(v) == Some(false));
        for record in channels {
            let category = string(&record["cataid"]);
            if string(&record["key"]).contains("tea")
                || !matches!(category.as_str(), "" | "100000002" | "100000017")
            {
                continue;
            }
            let Some(content) = record.get("content").filter(|v| v.is_object()) else {
                complete = false;
                continue;
            };
            if let Some(name) = content.get("folderName").and_then(Value::as_str) {
                if category == "100000002" {
                    complete = false;
                    continue;
                }
                let fid = first(record, &["catalogId", "catalogid"]);
                let fid = if fid.is_empty() {
                    string(&content["cfid"])
                } else {
                    fid
                };
                let name = short(name, 96);
                if !is_id(&fid)
                    || fid == "0"
                    || name.is_empty()
                    || (!content["cfid"].is_null() && string(&content["cfid"]) != fid)
                {
                    complete = false;
                    continue;
                }
                require(
                    folders.insert(fid, name).is_none(),
                    "COURSE_AMBIGUOUS",
                    "平台返回了重复的文件夹编号。",
                )?;
                continue;
            }
            if category == "100000017" {
                complete = false;
                continue;
            }
            // Flat course objects are teaching roles, not an enrollment. Never use a
            // teacher's course ID as a student class or infer roles from a visible title.
            let Some(courses) = content["course"]["data"].as_array() else {
                if int(&content["roletype"]) == Some(3) {
                    complete = false;
                }
                continue;
            };
            if int(&content["roletype"]) != Some(3) {
                if !matches!(int(&content["roletype"]), Some(0..=2)) {
                    complete = false;
                }
                continue;
            }
            if courses.len() != 1 {
                complete = false;
                continue;
            }
            let row = match Registration::parse(record, content, &courses[0]) {
                Ok(row) => row,
                Err(e) if e.code == "UNKNOWN_PAGE" => {
                    complete = false;
                    continue;
                }
                Err(e) => return Err(e),
            };
            require(
                seen.insert(row.course.key.clone()),
                "COURSE_AMBIGUOUS",
                "同一个班级出现多条记录，已停止操作。",
            )?;
            rows.push(row);
        }
        rows.sort_by_key(|entry| entry.pinned != Some(true));
        Ok(Self {
            rows,
            folders,
            complete,
            mobile: true,
            warning: (!complete).then_some("课程清单可能不完整，已暂停平台修改。"),
        })
    }

    fn web(rows: Vec<Course>) -> Self {
        Self {
            rows: rows.into_iter().map(Registration::web).collect(),
            folders: BTreeMap::new(),
            complete: false,
            mobile: false,
            warning: Some("仅取得网页版可见课程。文件夹、置顶和退课权限暂不可核对。"),
        }
    }
    pub fn find(&self, key: &str) -> Option<&Registration> {
        self.rows.iter().find(|r| r.course.key == key)
    }
    pub fn get(&self, key: &str) -> Result<&Registration> {
        self.find(key)
            .ok_or_else(|| err("COURSE_MISSING", "找不到这个学生班级，请刷新课程清单。"))
    }
    pub fn folder(&self, id: &str) -> Result<&str> {
        self.folders
            .get(id)
            .map(String::as_str)
            .ok_or_else(|| err("FOLDER_MISSING", "找不到个人课程文件夹，请刷新课程清单。"))
    }
    pub fn writable(&self) -> Result<()> {
        require(
            self.complete && self.mobile,
            "COURSE_INCOMPLETE",
            "未取得完整的学生课程清单，已停止平台修改。",
        )
    }
    fn source(&self) -> &'static str {
        if self.mobile {
            "student_channels"
        } else {
            "web"
        }
    }
}

impl Client<'_> {
    pub(super) fn archive(&self) -> Result<Archive> {
        let archive = self
            .app
            .paths
            .get::<Archive>(ARCHIVE)?
            .unwrap_or_else(|| Archive {
                owner: self.owner.clone(),
                keys: BTreeSet::new(),
            });
        require(
            archive.owner == self.owner,
            "ACCOUNT_CHANGED",
            "本机归档不属于当前账号。",
        )?;
        Ok(archive)
    }

    pub(super) fn student_directory(&self) -> Result<Directory> {
        let data = self
            .http
            .get(format!("{API}/mycourse/backclazzdata"))
            .query(&[("view", "json"), ("rss", "1")])
            .header("Referer", "https://i.chaoxing.com/base")
            .single()
            .send()?;
        require(
            data.status == 200,
            "COURSE_FEED",
            "个人课程接口没有返回可识别的清单。",
        )?;
        let value = data.json()?;
        self.check_course_account()?;
        Directory::parse(&value)
    }

    pub(super) fn directory(&self) -> Result<Directory> {
        match self.student_directory() {
            Ok(d) => Ok(d),
            Err(e)
                if matches!(
                    e.code,
                    "UNKNOWN_PAGE" | "NETWORK" | "HTTP_ERROR" | "COURSE_FEED" | "DEMO_ONLY"
                ) =>
            {
                self.web_courses().map(Directory::web)
            }
            Err(e) => Err(e),
        }
    }

    // The platform has two course feeds. Retain the website fallback for accounts
    // without a usable mobile feed, and never silently flatten an incomplete mobile list.
    pub(crate) fn all_student_courses(&self) -> Result<Vec<Course>> {
        let directory = self.directory()?;
        let mobile = directory.mobile;
        let complete = directory.complete;
        let mut rows = directory
            .rows
            .into_iter()
            .map(|r| r.course)
            .collect::<Vec<_>>();
        if mobile && (!complete || rows.is_empty()) {
            let mut seen: BTreeMap<String, String> = rows
                .iter()
                .map(|r| (r.key.clone(), r.cpi.clone()))
                .collect();
            let web = self.web_courses()?;
            for row in web {
                if let Some(previous) = seen.insert(row.key.clone(), row.cpi.clone()) {
                    require(
                        previous == row.cpi,
                        "COURSE_AMBIGUOUS",
                        "课程列表中的身份不一致。",
                    )?;
                } else {
                    rows.push(row);
                }
            }
        }
        Ok(rows)
    }

    pub(crate) fn list_courses(&self, query: &str) -> Result {
        let query = query.to_lowercase();
        let archived = self.archive()?.keys;
        let mut rows = Vec::new();
        for course in self.courses()? {
            if course.name.to_lowercase().contains(&query) {
                let mut data = json!(course);
                data["archived"] = json!(archived.contains(&course.key));
                rows.push(data);
            }
        }
        Ok(json!(rows))
    }

    pub(super) fn row_view(&self, d: &Directory, row: &Registration, archive: &Archive) -> Result {
        let mut data = row.summary(archive.keys.contains(&row.course.key));
        data["class_name"] = json!(row.class_name);
        data["school"] = json!(row.school);
        data["student_count"] = json!(row.count);
        data["begin_date"] = json!(row.begin);
        data["end_date"] = json!(row.end);
        data["ended"] = json!(row.ended);
        data["platform_filed"] = json!(row.filed);
        data["folder_id"] = json!(row.folder_id);
        data["folder"] = json!(row.folder_id.as_ref().and_then(|id| d.folders.get(id)));
        data["can_leave"] = json!(d.complete && row.can_leave());
        data["can_pin"] = json!(d.complete && row.can_pin());
        data["can_move"] = json!(
            d.complete
                && row
                    .folder_id
                    .as_ref()
                    .is_some_and(|id| d.folders.contains_key(id))
        );
        data["source"] = json!(d.source());
        let mut stable = data.clone();
        // Enrollment may change while this student is reading an invitation.
        stable.as_object_mut().unwrap().remove("student_count");
        data["revision"] = json!(fingerprint(&(&self.scope, stable, &row.course.cpi))?);
        Ok(data)
    }

    pub(crate) fn course_library(&self, query: &str, folder_id: &str) -> Result {
        let d = self.directory()?;
        let archive = self.archive()?;
        let query = query.trim().to_lowercase();
        if !folder_id.is_empty() {
            d.folder(folder_id)?;
        }
        let mut items = Vec::new();
        for row in &d.rows {
            if !folder_id.is_empty() && row.folder_id.as_deref() != Some(folder_id) {
                continue;
            }
            if !query.is_empty()
                && ![
                    &row.course.name,
                    &row.course.teacher,
                    &row.class_name,
                    &row.school,
                    &row.course.key,
                ]
                .iter()
                .any(|v| v.to_lowercase().contains(&query))
            {
                continue;
            }
            items.push(self.row_view(&d, row, &archive)?);
        }
        let folders=d.folders.iter().map(|(id,name)|json!({
            "id":id,"name":name,"count":d.rows.iter().filter(|row|row.folder_id.as_ref()==Some(id)).count()
        })).collect::<Vec<_>>();
        Ok(
            json!({"items":items,"folders":folders,"complete":d.complete,
            "source":d.source(),"warning":d.warning,"archive_scope":"local"}),
        )
    }
    pub(crate) fn course_info(&self, key: &str) -> Result {
        course_key(key)?;
        let d = self.directory()?;
        let row = d.get(key)?;
        let mut data = self.row_view(&d, row, &self.archive()?)?;
        let term = self.selection()?;
        data["in_term"] = json!(term.is_empty() || term.contains(&row.course.key));
        data["complete"] = json!(d.complete);
        data["warning"] = json!(d.warning);
        data["archive_scope"] = json!("local");
        if data["can_leave"] == true {
            match self.check_web_membership(row, true) {
                Err(e) if e.fatal() => return Err(e),
                Err(_) => data["can_leave"] = json!(false),
                Ok(()) => {}
            }
        }
        data["progress"] = match self.course_card_progress(&row.course) {
            Ok(progress) => progress,
            Err(e) if e.fatal() => return Err(e),
            Err(_) => Value::Null,
        };
        self.check_course_account()?;
        Ok(data)
    }

    fn course_card_progress(&self, course: &Course) -> Result {
        let binding = format!("{}_{}", course.class, course.cpi);
        let response = self
            .http
            .get(format!("{ANS}/mycourse/stu-job-info"))
            .header("Referer", &format!("{ANS}/visit/interaction"))
            .query(&[("clazzPersonStr", binding.as_str())])
            .single()
            .send()?;
        require(
            response.status == 200,
            "COURSE_FEED",
            "未取得本班任务点进度。",
        )?;
        progress(&response.json()?, course).ok_or_else(unknown)
    }

    /// An independent student-only website check is mandatory for withdrawal.
    pub(super) fn check_web_membership(&self, row: &Registration, expected: bool) -> Result<()> {
        let folder = row.folder_id.as_deref().unwrap_or(ROOT);
        let page = self
            .http
            .post(format!("{ANS}/visit/courselistdata"))
            .header("Referer", &format!("{ANS}/visit/interaction"))
            .header("X-Requested-With", "XMLHttpRequest")
            .form(&[
                ("courseType", "1"),
                ("courseFolderId", if folder == ROOT { "0" } else { folder }),
                ("query", ""),
                ("superstarClass", "0"),
                ("courseFid", &self.who.fid),
            ])
            .single()
            .send()?;
        require(
            page.status == 200,
            "COURSE_UNVERIFIED",
            "网页版课程清单未能核实班级。",
        )?;
        let html = page.text()?;
        let web = crate::courses::parse(html)?;
        let hit = web.iter().find(|c| c.key == row.course.key);
        require(
            if expected {
                hit.is_some_and(|c| c.cpi == row.course.cpi && c.name == row.course.name)
                    && withdrawal_control(html, &row.course)
            } else {
                hit.is_none()
            },
            "COURSE_UNVERIFIED",
            "两个课程清单未能相互核对，请在学习通确认。",
        )
    }
}

pub(super) fn progress(data: &Value, course: &Course) -> Option<Value> {
    let rows = data["jobArray"].as_array()?;
    if flag(&data["status"]) != Some(true) || rows.len() != 1 {
        return None;
    }
    let row = &rows[0];
    if string(&row["clazzId"]) != course.class
        || row.get("courseId").is_some_and(|v| string(v) != course.id)
        || row.get("cpi").is_some_and(|v| string(v) != course.cpi)
    {
        return None;
    }
    let finished = int(&row["jobFinishCount"])?;
    let total = int(&row["jobCount"])?;
    (total > 0 && (0..=total).contains(&finished))
        .then(|| json!({"finished":finished,"total":total}))
}

/// Require the actual student action on the exact card. A generic occurrence of
/// "退课" elsewhere in the document (navigation, another class, a script) is insufficient.
pub(super) fn withdrawal_control(html: &str, course: &Course) -> bool {
    use crate::dom::{attr, sel, text};
    let doc = scraper::Html::parse_document(html);
    let cards = sel(".learnCourse, li.course[courseid][clazzid]");
    let mut matching = doc.select(&cards).filter(|e| {
        let ids = (attr(*e, "courseid"), attr(*e, "clazzid"));
        if (!ids.0.is_empty() && ids.0 != course.id) || (!ids.1.is_empty() && ids.1 != course.class)
        {
            return false;
        }
        crate::courses::parse(&e.html()).is_ok_and(|rows| {
            rows.len() == 1 && rows[0].key == course.key && rows[0].cpi == course.cpi
        })
    });
    let Some(card) = matching.next() else {
        return false;
    };
    if matching.next().is_some() {
        return false;
    }
    let controls = sel(".quitCourseBtn,.quit-course");
    let mut buttons = card.select(&controls);
    let Some(button) = buttons.next() else {
        return false;
    };
    buttons.next().is_none()
        && matches!(text(button).as_str(), "退课" | "退出课程")
        && button.attr("disabled").is_none()
        && button.attr("hidden").is_none()
        && attr(button, "aria-disabled") != "true"
        && !attr(button, "class")
            .split_whitespace()
            .any(|s| s == "disabled")
}
