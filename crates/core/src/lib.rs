//! User-scoped, embeddable learning client. This crate has no dependency on any agent or UI.
#![forbid(unsafe_code)]
mod accounts;
mod auth;
mod batch;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod browser;
mod catalog;
mod common;
mod courses;
mod credentials;

mod attendance;
mod chapters;
mod classroom;
mod demo;
mod dom;
mod exam;
#[cfg(any(target_os = "android", target_os = "ios"))]
pub use native::{deliver as exam_reply, next_command as exam_request};
mod feeds;
mod files;
mod forms;
mod journal;
mod link;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod messages;
#[cfg(any(target_os = "android", target_os = "ios", test))]
mod native;
mod net;
pub use link::{LinkCertificate, Remote};
mod places;
mod polls;
#[cfg(test)]
mod scenarios;
mod schedule;
mod storage;
mod submit;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod windows;
mod work;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const INSTRUCTIONS: &str = include_str!("instructions.txt");
pub use accounts::{account_scoped, valid_account_id};
use auth::Client;
use catalog::Command;
pub use catalog::{Access, Tool, tools};
pub use common::{Problem, Result, random_id};
use common::{err, public};
use serde_json::{Value, json};
pub use storage::{Paths, stage};

#[derive(Clone)]
pub struct Core {
    paths: Paths,
    fixture: net::Override,
}
impl Core {
    pub fn new(paths: Paths) -> Self {
        Self {
            paths,
            fixture: None,
        }
    }
    pub fn from_env() -> Result<Self> {
        Ok(Self::new(Paths::from_env()?))
    }
    pub fn paths(&self) -> &Paths {
        &self.paths
    }
    pub fn call(&self, name: &str, mut args: Value) -> Value {
        if !account_scoped(name) {
            let host = self.host_core();
            if name.starts_with("batch_") {
                return host.batch_call(name, args);
            }
            return Self::response(name, host.account_command(name, args));
        }
        let selected = args.as_object_mut().and_then(|v| v.remove("account_id"));
        let id = match &selected {
            Some(Value::String(id)) if !id.is_empty() && id.len() <= 26 => id.as_str(),
            Some(_) => return common::bad().response(),
            None => self.account_id(),
        };
        match self.account_core(id) {
            Ok(scoped) => scoped.call_scoped(name, args),
            Err(e) => e.response(),
        }
    }
    /// Execute one operation on a resolved profile. Never consult the active selection here.
    pub(crate) fn call_scoped(&self, name: &str, args: Value) -> Value {
        if self.account_id().is_empty() || !account_scoped(name) {
            return common::bad().response();
        }
        Self::response(name, self.run(name, args))
    }
    fn response(name: &str, result: Result) -> Value {
        match result {
            Ok(data)
                if matches!(
                    data["state"].as_str(),
                    Some("rejected" | "uncertain" | "stale")
                ) =>
            {
                public(
                    json!({"ok":false,"error":{"code":data["state"].as_str().unwrap_or_default().to_uppercase(),
                    "message":data["message"].as_str().unwrap_or("请核对平台记录，勿重复执行。")},"data":data}),
                )
            }
            // Only freshly re-encoded, bounded pixels may bypass the string redaction length cap.
            Ok(data) if name == "classroom_image" => json!({"ok":true,"data":data}),
            Ok(data) => public(json!({"ok":true,"data":data})),
            Err(e) => e.response(),
        }
    }
    fn run(&self, name: &str, args: Value) -> Result {
        let (spec, cmd) = catalog::decode(name, args)?;
        // Session replacement, target verification and a write must not race across processes.
        let _guard = if spec.access != Access::Read {
            Some(self.lock_account()?)
        } else {
            self.hold_reader()?
        };
        use Command::*;
        match cmd {
            Position(q) => q.point.convert(),
            Devices(_) => self.devices(),
            RequestFile(q) => self.request_file(q.device_id, q.reason, &q.kind),
            TransferStatus(q) => self.transfer_status(&q.request_id, false),
            CancelTransfer(q) => self.transfer_status(&q.request_id, true),
            Status(_) => self.status(false),
            Doctor(_) => self.status(true),
            LoginQr(_) => self.start_qr(),
            LoginPoll(_) => self.poll_qr(),
            Logout(_) => self.logout(),
            Inbox(_) => storage::inbox(&self.paths),
            other => {
                let c = Client::connect(self, spec.online)?;
                let result = c.execute(other)?;
                c.verify_generation()?;
                Ok(result)
            }
        }
    }
}
impl Client<'_> {
    fn execute(&self, cmd: Command) -> Result {
        use Command::*;
        match cmd {
            Schedule(q) => self.schedule(q.week, q.view),
            ExportCalendar(_) => self.calendar(),
            Notices(q) => self.notices(&q.keyword, q.unread, q.limit),
            Announcements(q) => self.announcements(&q.course),
            Exams(q) => self.exams(&q.query),
            PrepareExamOpen(q) => self.prepare_exam_open(&q.exam_key),
            ExamPaper(q) => self.exam_paper(&q.window_id),
            PrepareExamStart(q) => {
                self.prepare_exam(&q.window_id, &q.revision, exam::Operation::Start)
            }
            PrepareExamPage(q) => self.prepare_exam(
                &q.window_id,
                &q.revision,
                exam::Operation::Page(q.direction),
            ),
            PrepareExamSave(q) => {
                self.prepare_exam(&q.window_id, &q.revision, exam::Operation::Save(q.answers))
            }
            PrepareExamSubmit(q) => self.prepare_exam(
                &q.window_id,
                &q.revision,
                exam::Operation::Submit {
                    allow_incomplete: q.allow_incomplete,
                },
            ),
            Mistakes(q) => self.mistakes(&q.course, &q.query, &q.question_type),
            Classroom(q) => self.classroom(q),
            Pick(q) => self.pick(&self.course(&q.course)?, &q.activity_id),
            Buzz(q) => self.buzz(&self.course(&q.course)?, &q.activity_id, false),
            PrepareBuzz(q) => self.prepare_buzz(&q.course, &q.activity_id),
            Rating(q) => self.rating(&self.course(&q.course)?, &q.activity_id, false),
            PrepareRating(q) => self.prepare_rating(q),
            Discussion(q) => self.discussion(&q.course, &q.activity_id, q.include_class),
            PrepareDiscussion(q) => self.prepare_discussion(q),
            GroupTask(q) => self.group_task(&self.course(&q.course)?, &q.activity_id),
            PrepareGroupOpen(q) => {
                self.prepare_group(&q.course, &q.activity_id, &q.revision, "open", "")
            }
            PrepareGroupFill(q) => {
                self.prepare_group(&q.course, &q.activity_id, &q.revision, "fill", &q.text)
            }
            PrepareGroupSubmit(q) => {
                self.prepare_group(&q.course, &q.activity_id, &q.revision, "submit", &q.text)
            }
            ClassroomImage(q) => self.classroom_image(q),
            ClassQuiz(q) => self.class_quiz(&self.course(&q.course)?, &q.activity_id),
            PrepareClassQuiz(q) => self.prepare_class_quiz(q),
            Activities(q) => self.activities(&q.course, q.ongoing),
            Homework(q) => self.homework(&q.course, q.pending),
            Deadlines(q) => self.deadlines(&q.course, q.offset, q.limit),
            Grades(q) => self.grades(&q.course, q.offset, q.limit),
            Brief(q) => self.brief(q.offset, q.limit),
            Materials(q) => self.materials(&q.course, &q.folder, &q.search),
            Download(q) => self.download_material(&q.course, &q.file_id, &q.folder),
            Drive(q) => self.pan(&q.folder),
            DriveDownload(q) => self.drive_file(&q.file_id, &q.folder),
            Chapters(q) => self.chapters(&q.course),
            Tasks(q) => self.tasks(&q.course, &q.chapter_id, q.pending),
            Progress(q) => self.progress(q.offset, q.limit),
            Actions(q) => self.actions(&q.ticket),
            Cancel(q) => self.cancel(&q.ticket),
            Confirm(q) => self.confirm(&q.ticket, &q.target),
            Places(q) => self.places(q.include_coordinates, &q.query),
            UpdatePlace(q) => self.update_place(q),
            SavePlace(q) => self.save_place(q.name, q.point),
            RemovePlace(q) => self.remove_place(&q.place_id, &q.name),
            RequestLocation(q) => self.request_location(q),
            Attendance(q) => self.attendance(&self.course(&q.course)?),
            CheckinInfo(q) => self.checkin(&self.course(&q.course)?, &q.activity_id),
            PrepareCheckin(q) => self.prepare_checkin(q),
            Poll(q) => self.poll(&self.course(&q.course)?, &q.activity_id, false),
            PreparePoll(q) => self.prepare_poll(&q.course, &q.activity_id, q.answers, &q.revision),
            Assignment(q) => self.assignment(&q.course, &q.work_id, q.open_form),
            AssignmentFile(q) => self.assignment_file(&q.course, &q.work_id, &q.r#ref, q.open_form),
            PrepareHomework(q) => self.prepare_homework(q),
            Quiz(q) => self
                .quiz_form(&self.course(&q.course)?, &q.chapter_id, &q.job_id)
                .map(|f| f.show()),
            PrepareQuiz(q) => self.prepare_quiz(q),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Chats(q) => self.chats(&q.query, q.unread),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Messages(q) => self.messages(q),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            PrepareMessage(q) => self.prepare_message(&q.chat_id, &q.message),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            PrepareWindow(q) => self.prepare_window(&q.course, &q.activity_id),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            PrepareStudy(q) => self.prepare_study(&q.course, &q.chapter_id, &q.job_id),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            WindowStatus(q) => self.window_status(&q.window_id, false),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            StopWindow(q) => self.window_status(&q.window_id, true),
            Profile(_) => {
                let mut v = json!(self.who);
                v["verified"] = json!(true);
                Ok(v)
            }
            Courses(q) => {
                let query = q.query.to_lowercase();
                Ok(json!(
                    self.courses()?
                        .into_iter()
                        .filter(|c| c.name.to_lowercase().contains(&query))
                        .collect::<Vec<_>>()
                ))
            }
            Term(_) => self.term(None),
            SetTerm(q) => self.term(Some(q.keys)),
            Accounts(_) | AccountCreate(_) | AccountSwitch(_) | AccountRename(_)
            | AccountRemove(_) | BatchRead(_) | BatchPrepare(_) | BatchConfirm(_)
            | BatchCancel(_) | BatchStatus(_) | Position(_) | Devices(_) | RequestFile(_)
            | TransferStatus(_) | CancelTransfer(_) | Status(_) | Doctor(_) | LoginQr(_)
            | LoginPoll(_) | Logout(_) | Inbox(_) => Err(err("INTERNAL", "错误的身份验证范围。")),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_before_auth() {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::new(Paths::new(dir.path().join("app"), dir.path().join("files")).unwrap());
        for (name, args) in [
            ("courses", json!({"query":5})),
            ("courses", json!({"other":""})),
            ("status", json!({"x":1})),
            ("set_term", json!({"keys":[1,2]})),
        ] {
            assert_eq!(core.call(name, args)["error"]["code"], "INVALID_INPUT");
        }
        assert_eq!(
            core.call("courses", json!({}))["error"]["code"],
            "LOGIN_REQUIRED"
        );
        assert_eq!(
            core.call("status", json!({}))["data"]["stored_session"],
            false
        );
    }
}
