//! A timed exam has its own lifecycle. Neither a list query nor a preview opens a paper.
//! The official client remains responsible for its timer, eligibility and remote writes.
use crate::{
    auth::Client,
    catalog::{Answers, ExamPage},
    common::*,
    journal::Preview,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

mod controller;
mod demo;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod desktop;
mod list;
mod media;
#[cfg(any(target_os = "ios", target_os = "android", test))]
pub(crate) mod native;
mod paper;
mod result;
#[cfg(test)]
use list::list_details;
#[cfg(test)]
pub(crate) mod list_tests;

use paper::{Phase, Screen};

pub(crate) const LIST: &str = "https://mooc1-api.chaoxing.com/exam-ans/exam/test/examcode/examlist";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", content = "input", rename_all = "snake_case")]
pub(crate) enum Operation {
    Start,
    Page(ExamPage),
    Save(Answers),
    Image(media::Photo),
    Review,
    Submit { allow_incomplete: bool },
}
impl Operation {
    fn kind(&self) -> (&'static str, &'static str) {
        match self {
            Self::Image(_) => ("exam_image_upload", "上传本人作答图片"),
            Self::Review => ("exam_review_details", "查看已交试卷详情"),
            Self::Start => ("exam_start", "开始考试"),
            Self::Page(_) => ("exam_page", "切换试卷页面"),
            Self::Save(_) => ("exam_save", "填写并暂存本页答案"),
            Self::Submit { .. } => ("exam_submit", "正式交卷"),
        }
    }
}
pub(crate) fn exam_key(owner: &str, row: &Value) -> Result<String> {
    if row["_exam_id"].is_string() && row["course_key"].is_string() {
        return fingerprint(&(
            owner,
            &row["course_key"],
            &row["_exam_id"],
            &row["name"],
            &row["start"],
        ));
    }
    // Legacy read-only lists may have no target link. Never identify by row number.
    fingerprint(&(
        owner,
        &row["name"],
        &row["start"],
        &row["end"],
        &row["durationMin"],
        &row["mode"],
    ))
}

fn completed(row: &Value) -> bool {
    ["answer", "status"].iter().any(|k| {
        matches!(
            row[*k].as_str(),
            Some("已交卷" | "已提交" | "已完成" | "已批阅" | "待批阅" | "已批改" | "已交")
        )
    })
}
fn recorded(row: &Value) -> bool {
    let answer = string(&row["answer"]);
    matches!(
        answer.as_str(),
        "已提交" | "已交卷" | "已交" | "已完成" | "待批阅" | "已批阅" | "已批改"
    ) || (matches!(answer.as_str(), "" | "-" | "—")
        && matches!(
            row["status"].as_str(),
            Some("已交卷" | "已提交" | "已批阅" | "待批阅")
        ))
}
fn eligible(row: &Value) -> Result<()> {
    let state = string(&row["status"]);
    require(
        !completed(row)
            && ![
                "已结束",
                "未开始",
                "已截止",
                "未开放",
                "已关闭",
                "不可参加",
                "已过期",
                "禁止进入",
            ]
            .iter()
            .any(|t| state.contains(t)),
        "EXAM_UNAVAILABLE",
        "当前考试尚未开放、已交卷或已结束。",
    )?;
    require(
        !["监考", "人脸", "专用客户端", "锁屏", "仅限手机"]
            .iter()
            .any(|s| string(&row["mode"]).contains(s)),
        "OFFICIAL_REQUIRED",
        "这场考试需要本人使用指定的客户端或完成现场核验。",
    )?;
    require(
        row["can_open"] != false
            && matches!(state.as_str(), "进行中" | "考试中" | "已开始")
            && matches!(
                row["answer"].as_str(),
                Some(
                    "未交"
                        | "未交卷"
                        | "未提交"
                        | "未答"
                        | "未作答"
                        | "答题中"
                        | "作答中"
                        | "未参加"
                        | "未开始"
                )
            ),
        "EXAM_UNAVAILABLE",
        "未确认考试开放、作答状态或唯一入口。",
    )
}

impl Client<'_> {
    fn exam_entry(&self, key: &str, query: &str) -> Result {
        require(
            key.len() == 64 && key.bytes().all(|x| x.is_ascii_hexdigit()),
            "INVALID_INPUT",
            "请使用 exams 返回的 exam_key。",
        )?;
        let r = self.exams(query)?;
        require(
            r["complete"] == true,
            "INCOMPLETE_LIST",
            "考试列表未完整读取，不能确认唯一记录。",
        )?;
        let mut hits = r["items"]
            .as_array()
            .ok_or_else(unknown)?
            .iter()
            .filter(|i| i["exam_key"] == key);
        let row = hits
            .next()
            .ok_or_else(|| err("EXAM_MISSING", "考试已变化或不存在，请刷新考试列表。"))?;
        require(
            hits.next().is_none(),
            "EXAM_AMBIGUOUS",
            "存在多条完全相同的考试安排，不能唯一定位。",
        )?;
        Ok(row.clone())
    }
    pub fn prepare_exam_open(&self, key: &str, query: &str) -> Result {
        self.prepare_exam_entry(self.exam_entry(key, query)?, false)
    }
    fn check_exam_course(&self, row: &Value) -> Result<()> {
        if !self.app.is_demo() {
            require(
                row["course_key"].is_string() && row["_exam_id"].is_string(),
                "EXAM_AMBIGUOUS",
                "无法从官方入口同时核对课程、班级和考试编号。",
            )?;
            let course = string(&row["course_key"]);
            require(
                self.course(&course)?.key == course,
                "TARGET_CHANGED",
                "考试课程或班级与当前选课记录不符。",
            )?;
        }
        Ok(())
    }
    fn prepare_exam_entry(&self, row: Value, review: bool) -> Result {
        let key = string(&row["exam_key"]);
        self.check_exam_course(&row)?;
        if review {
            require(
                recorded(&row) && row["can_review"] == true,
                "REVIEW_UNAVAILABLE",
                "这场考试尚未开放本人的试卷回看。",
            )?;
        } else {
            eligible(&row)?;
        }
        if !self.app.is_demo() {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                crate::browser::chromium()?;
                self.app.check_windows(false)?;
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            native::preflight()?;
            #[cfg(not(any(
                target_os = "macos",
                target_os = "linux",
                target_os = "ios",
                target_os = "android"
            )))]
            return Err(err(
                "DESKTOP_REQUIRED",
                "本机没有独立考试浏览器，请使用桌面主机或官方入口。",
            ));
        }
        let mut shown = row.clone();
        shown
            .as_object_mut()
            .ok_or_else(unknown)?
            .remove("_exam_id");
        let display = json!({"exam":shown,"notice":if review{"仅打开已交的本人考试记录。试卷、分数和解析分别按教师实际开放范围显示。"}else{"确认将打开官方考试入口，可能立即计时或消耗一次作答机会。请勿同时在多个设备作答。"}});
        Preview {
            client: self,
            kind: if review {
                "exam_review_open"
            } else {
                "exam_open"
            },
            target: json!(["exam", key]),
            label: format!(
                "{} · {} · {}",
                if review {
                    "查看已交考试"
                } else {
                    "进入考试"
                },
                string(&row["name"]),
                string(&row["start"])
            ),
            payload: json!({"key":key,"query":row["name"],"snapshot":fingerprint(&row)?}),
            display,
            ttl: 90,
        }
        .save()
    }
    pub fn commit_exam_open(&self, b: &Value, review: bool) -> Result {
        let mut row = self.exam_entry(&string(&b["key"]), &string(&b["query"]))?;
        self.check_exam_course(&row)?;
        if review {
            require(
                recorded(&row) && row["can_review"] == true,
                "REVIEW_UNAVAILABLE",
                "当前无法核实回看权限。",
            )?;
        } else {
            eligible(&row)?;
        }
        require(
            fingerprint(&row)? == b["snapshot"],
            "STALE",
            "考试信息已变化，请重新核对。",
        )?;
        row["review_only"] = json!(review);
        if self.app.is_demo() {
            return demo::open(self, &row);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        return self.open_window("exam", &json!({"entry":row}));
        #[cfg(any(target_os = "ios", target_os = "android"))]
        return native::open(self, &row);
        #[cfg(not(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "ios",
            target_os = "android"
        )))]
        Err(err("DESKTOP_REQUIRED", "此端不支持独立考试窗口。"))
    }
    fn exam_view(&self, id: &str) -> Result<Screen> {
        if self.app.is_demo() {
            return demo::inspect(self, id);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        return desktop::inspect(self, id);
        #[cfg(any(target_os = "ios", target_os = "android"))]
        return native::inspect(self, id);
        #[cfg(not(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "ios",
            target_os = "android"
        )))]
        Err(err("DESKTOP_REQUIRED", "请在启动考试的主机上继续。"))
    }
    pub fn exam_paper(&self, id: &str) -> Result {
        let state = self.exam_view(id)?;
        let mut view = state.show(&self.scope)?;
        self.review_exam(&mut view)?;
        Ok(view)
    }
    pub fn prepare_exam(&self, id: &str, revision: &str, op: Operation) -> Result {
        require(
            !id.is_empty() && !revision.is_empty(),
            "INVALID_INPUT",
            "请提供本次窗口编号和页面版本。",
        )?;
        let state = self.exam_view(id)?;
        let normalized = state.validate(&self.scope, revision, op)?;
        let (kind, action) = normalized.kind();
        let display = state.review(&normalized)?;
        let label = format!("{action} · {} [{}]", state.name, &state.key[..12]);
        Preview{client:self,kind,target:json!(["exam",state.key]),label,
            payload:json!({"window":id,"key":state.key,"revision":revision,"operation":normalized}),
            display,ttl:if kind=="exam_submit"{45}else{90}}.save()
    }
    pub fn commit_exam(&self, kind: &str, b: &Value) -> Result {
        let window = string(&b["window"]);
        let revision = string(&b["revision"]);
        let state = self.exam_view(&window)?;
        let requested: Operation =
            serde_json::from_value(b["operation"].clone()).map_err(|_| bad())?;
        require(
            state.key == b["key"] && kind == requested.kind().0,
            "STALE",
            "考试目标或操作类型不匹配。",
        )?;
        let mut op = state.validate(&self.scope, &revision, requested)?;
        match &mut op {
            Operation::Start | Operation::Submit { .. } if !self.app.is_demo() => {
                let latest = self.exam_entry(&state.key, &state.name)?;
                self.check_exam_course(&latest)?;
                require(
                    !completed(&latest)
                        && matches!(
                            latest["status"].as_str(),
                            Some("进行中" | "考试中" | "已开始")
                        ),
                    "EXAM_UNAVAILABLE",
                    "当前列表无法核实仍在考试时段，或已有提交记录。",
                )?;
            }
            Operation::Image(photo) => photo.attach(self)?,
            Operation::Review => require(
                recorded(&self.exam_entry(&state.key, &state.name)?),
                "NOT_SUBMITTED",
                "请先核对本人已交卷记录。",
            )?,
            _ => {}
        }
        self.begin_write()?;
        let attempt = if self.app.is_demo() {
            demo::execute(self, &state, &op)
        } else {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                desktop::execute(self, &state, &op)
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            {
                native::execute(self, &state, &op)
            }
            #[cfg(not(any(
                target_os = "macos",
                target_os = "linux",
                target_os = "ios",
                target_os = "android"
            )))]
            {
                Err(err("DESKTOP_REQUIRED", "独立考试窗口不可用。"))
            }
        };
        let mut result = match attempt {
            Ok(r) => r,
            Err(_) if matches!(op, Operation::Submit { .. }) => {
                json!({"state":"uncertain","verified":false})
            }
            Err(e) => return Err(e),
        };
        // Only an independent record for the exact same exam verifies a formal submission.
        if matches!(op, Operation::Submit { .. })
            && result["state"] != "stale"
            && result["state"] != "rejected"
        {
            let mut fresh = self.exam_entry(&state.key, &state.name);
            // Retry a list read once on a delayed status, never a form submission.
            if !self.app.is_demo() && fresh.as_ref().is_ok_and(|row| !recorded(row)) {
                self.pause(1300);
                fresh = self.exam_entry(&state.key, &state.name);
            }
            if let Ok(row) = fresh
                && recorded(&row)
            {
                result = json!({"state":"verified","verified":true,"phase":"submitted","submission_recorded":true,"answers_matched":null,"message":"已从同一考试的列表记录核实交卷，未逐题核对服务端答案。","record":row});
            } else {
                result = json!({"state":"uncertain","verified":false,"submission_recorded":null,"answers_matched":null,"message":"尚未从考试列表核实交卷。先查看官方记录，不要重交。"});
            }
        }
        result["window_id"] = json!(state.window_id);
        Ok(result)
    }
}
#[cfg(test)]
mod tests;
