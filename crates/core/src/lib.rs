//! User-scoped, embeddable learning client. This crate has no dependency on any agent or UI.
#![forbid(unsafe_code)]
mod accounts;
mod appearance;
mod auth;
mod batch;
mod batch_templates;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod browser;
mod catalog;
mod common;
mod courses;
mod credentials;
mod enrollment;
mod profile;

mod attendance;
mod chapters;
mod classroom;
mod cloud;
mod demo;
mod dom;
mod exam;
#[cfg(any(target_os = "android", target_os = "ios"))]
pub use native::{deliver as exam_reply, next_command as exam_request};
mod feeds;
mod files;
mod forms;
mod guide;
pub use guide::area;
mod inbox;
mod insights;
mod journal;
mod library;
mod link;
mod liveclass;
mod messages;
#[cfg(any(target_os = "android", target_os = "ios", test))]
mod native;
#[cfg(any(target_os = "android", target_os = "ios", test))]
mod signin;
#[cfg(any(target_os = "android", target_os = "ios"))]
pub use signin::{closed as login_closed, take as login_request};
mod community;
mod net;
mod notes;
mod offline;
pub use offline::OfflineFile;
mod notice;
pub use link::delivery::{DELIVERY_CHUNK, DELIVERY_MAX, Delivery, DeliveryMeta};
pub use link::{LinkCertificate, Remote};
mod places;
mod planner;
mod polls;
mod review_set;
mod scan;
#[cfg(test)]
mod scenarios;
mod schedule;
mod search;
mod snapshot;
mod storage;
mod submit;
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "ios",
    target_os = "android"
))]
mod windows;
mod work;

/// Only these tools return bounded, freshly re-encoded PNG pixels.
pub fn image_tool(name: &str) -> bool {
    matches!(
        name,
        "classroom_image"
            | "work_image"
            | "exam_image"
            | "message_image"
            | "inbox_image"
            | "profile_avatar"
    )
}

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
        if name == "guide" {
            return Self::tool_guide(args, false, false);
        }
        if !account_scoped(name) {
            let host = self.host_core();
            if name.starts_with("batch_template") {
                return Self::response(name, host.template_call(name, args));
            }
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
            Ok(data) if name == "snapshot_update" && data["state"] == "failed" => public(json!({
                "ok":false, "data":data,
                "error":{"code":"SNAPSHOT_FAILED","message":"本次没有成功更新快照，请逐项核对。"}
            })),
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
            Ok(data) if image_tool(name) => json!({"ok":true,"data":data}),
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
            Search(q) => self.search(q),
            Position(q) => q.point.convert(),
            Scan(q) => self.scan(&q.text, &q.qr_file),
            CourseCategories(_) => self.course_categories(),
            CourseSquare(q) => self.course_square(q),
            PublicCourse(q) => self.public_course(&q.course_id),
            LibraryCatalog(_) => self.library_catalog(),
            LibraryLectures(q) => self.library_lectures(q.channel, &q.query),
            LectureEntry(q) => self.lecture_entry(&q.sid, &q.revision),
            BookSearch(q) => self.book_search(q),
            BookDetail(q) => self.book_detail(&q.book_id),
            BookTrial(q) => self.book_trial(&q.book_id, &q.revision),
            SaveBook(q) => Client::connect(self, false)?.save_book(&q.book_id, &q.revision),
            Devices(_) => self.devices(),
            RequestFile(q) => self.request_file(q.device_id, q.reason, &q.kind),
            TransferStatus(q) => self.transfer_status(&q.request_id, false),
            CancelTransfer(q) => self.transfer_status(&q.request_id, true),
            Status(_) => self.status(false),
            Doctor(_) => self.status(true),
            LoginQr(q) => self.start_qr(q.renew),
            LoginCancel(q) if q.challenge.len() == 32 => self.cancel_challenge(&q.challenge),
            LoginCancel(_) => Err(common::bad()),
            LoginPoll(q) => self.poll_qr(&q.challenge),
            Logout(_) => self.logout(),
            Inbox(q) => storage::inbox(&self.paths, &q.query, q.offset, q.limit),
            InboxCreateText(q) => self.inbox_create_text(&q.name, &q.text),
            InboxFile(q) => self.inbox_file(&q.name, &q.revision, q.preview, q.offset),
            InboxImage(q) => self.inbox_image(&q.name, &q.revision),
            InboxRename(q) => self.inbox_rename(&q.name, &q.new_name, &q.revision),
            InboxRemove(q) => self.inbox_remove(&q.name, &q.revision, &q.confirmation, q.cancel),
            other => {
                // Local reading pages remain usable offline. Public catalog
                // lookups use the library's separate, anonymous transport.
                let verify = match &other {
                    SnapshotUpdate(q) => {
                        q.validate()?;
                        true
                    }
                    SharePreview(q) => q.source.verify_online(),
                    SaveShare(q) => q.source.verify_online(),
                    _ => spec.online,
                };
                let c = Client::connect(self, verify)?;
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
            SnapshotUpdate(q) => self.snapshot_update(q),
            SnapshotStatus(_) => self.snapshot_status(),
            SnapshotSearch(q) => self.snapshot_search(q),
            SnapshotRemove(q) => self.snapshot_remove(q),
            ScanMatches(q) => self.scan_matches(q),
            PrepareScanLesson(q) => self.prepare_scan_lesson(&q.text,&q.qr_file,&q.scan_ref),
            ScanInvitation(q) => self.scan_invitation(&q.text,&q.qr_file,&q.scan_ref,None),
            PrepareScanJoin(q) => self.scan_invitation(&q.text,&q.qr_file,&q.scan_ref,Some(&q.revision)),
            ExportCalendar(_) => self.calendar(),
            Agenda(q) => self.agenda(q),
            ExportAgenda(q) => self.export_agenda(q),
            PlannerEvents(q) => self.planner_events(q),
            PlannerSave(q) => self.planner_save(q),
            PlannerRemove(q) => self.planner_remove(q),
            PlannerMark(q) => self.planner_mark(q),
            PlannerReminders(q) => self.planner_reminders(q),
            PlannerAlerts(q) => self.planner_alerts(q.planner, q.notices),
            PlannerImport(q) => self.planner_import(q),
            PlannerExport(q) => self.planner_export(q),
            Notices(q) => self.notices(&q.keyword, q.unread, q.limit),
            NoticeInbox(q) => self.notice_inbox(q),
            NoticeDetail(q) => self.notice_detail(&q.notice_key),
            PrepareNotice(q) => self.prepare_notice(q),
            NoticeFile(q) => self.notice_file(q),
            NoticeLocal(q) => self.notice_local(q),
            NoticeReminders(_) => self.notice_reminders(),
            NoticeUpdates(_) => self.notice_updates(),
            CourseBulletins(q) => self.course_bulletins(q),
            Announcements(q) => self.announcements(&q.course),
            Exams(q) => self.exams(&q.query),
            CourseInsights(q) => self.course_insights(&q.course, q.details),
            ReviewSet(q) => self.review_set(q),
            ReviewCard(q) => self.review_card(q),
            ReviewPractice(q) => self.review_practice(q),
            ReviewAdd(q) => self.review_add(q),
            ReviewUpdate(q) => self.review_update(q),
            ReviewAttempt(q) => self.review_attempt(q),
            ReviewRate(q) => self.review_rate(q),
            LearningRecords(q) => self.learning_records(&q.course, q.page),
            ClassPoints(q) => self.class_points(&q.course),
            ScoreDistribution(q) => self.score_distribution(&q.course, q.category, q.page),
            PrepareExamOpen(q) => self.prepare_exam_open(&q.exam_key,&q.query),
            ExamResult(q) => self.exam_result(&q.exam_key,&q.query),
            PrepareExamReview(q) => self.prepare_exam_review(&q.exam_key, &q.query, &q.window_id, &q.revision),
            ExamImage(q) => self.exam_image(&q.window_id, &q.revision, &q.r#ref),
            PrepareExamImage(q) => {
                self.prepare_exam_image(&q.window_id, &q.revision, &q.question_id, &q.file)
            }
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
            LiveClasses(q) => self.live_classes(q),
            LiveClass(q) => self.live_class(q),
            PrepareLiveClass(q) => self.prepare_live_class(q),
            PrepareSharedLesson(q) => self.prepare_shared_lesson(q),
            Pick(q) => self.pick(&self.course(&q.course)?, &q.activity_id),
            Buzz(q) => self.buzz(&self.course(&q.course)?, &q.activity_id, false),
            PrepareBuzz(q) => self.prepare_buzz(&q.course, &q.activity_id),
            Rating(q) => self.rating(&self.course(&q.course)?, &q.activity_id, false),
            PrepareRating(q) => self.prepare_rating(q),
            Discussion(q) => self.discussion(&q.course, &q.activity_id, q.include_class),
            PrepareDiscussion(q) => self.prepare_discussion(q),
            CourseForum(q) => self.course_forum(q),
            ForumTopic(q) => self.forum_topic(q),
            PrepareForumOpen(q) => self.prepare_forum_open(q),
            PrepareForumPost(q) => self.prepare_forum_post(q),
            PrepareForumReply(q) => self.prepare_forum_reply(q),
            PrepareForumDelete(q) => self.prepare_forum_delete(q),
            PrepareForumLike(q) => self.prepare_forum_like(q),
            ForumFollow(q) => self.forum_follow(q),
            GroupTask(q) => self.group_task(&self.course(&q.course)?, &q.activity_id),
            PrepareGroupOpen(q) => {
                self.prepare_group(&q.course, &q.activity_id, &q.revision, classroom::group::Action::Open)
            }
            PrepareGroupFill(q) => {
                self.prepare_group(&q.course, &q.activity_id, &q.revision, classroom::group::Action::Fill(&q.text,&q.file))
            }
            PrepareGroupSubmit(q) => {
                self.prepare_group(&q.course, &q.activity_id, &q.revision, classroom::group::Action::Submit(&q.text,&q.file))
            }
            PrepareGroupDraft(q) => self.prepare_group(&q.course,&q.activity_id,&q.revision,classroom::group::Action::Draft(&q.text)),
            PrepareGroupJoin(q) => self.prepare_group(&q.course,&q.activity_id,&q.revision,classroom::group::Action::Join(&q.group_name)),
            PrepareGroupCreate(q) => self.prepare_group(&q.course,&q.activity_id,&q.revision,classroom::group::Action::Create(&q.group_name)),
            ClassroomImage(q) => self.classroom_image(q),
            ClassQuiz(q) => self.class_quiz(&self.course(&q.course)?, &q.activity_id),
            ClassForm(q) => self.class_form(&self.course(&q.course)?, &q.activity_id),
            PrepareClassForm(q) => self.prepare_class_form(q),
            CheckClassAnswers(q) => self.check_class_answers(q),
            PrepareClassQuiz(q) => self.prepare_class_quiz(q),
            Activities(q) => self.activities(&q.course, q.ongoing),
            Homework(q) => self.homework(&q.course, q.pending),
            Deadlines(q) => self.deadlines(&q.course, q.offset, q.limit),
            Grades(q) => self.grades(&q.course, q.offset, q.limit),
            Brief(q) => self.brief(q.offset, q.limit),
            Materials(q) => self.materials(&q.course, &q.folder, &q.search),
            Download(q) => self.download_material(&q.course, &q.file_id, &q.folder),
            Drive(q) => self.pan(&q.folder),
            DriveSearch(q) => self.drive_search(&q.folder, &q.query),
            DriveTrash(_) => self.drive_trash(),
            DriveQuota(_) => self.drive_quota(),
            DriveStage(q) => self.drive_stage(&q.folder, &q.file_id, &q.revision),
            InboxToOffline(q) => self.inbox_to_offline(&q.name, &q.revision),
            PrepareDriveMkdir(q) => self.prepare_drive(cloud::Change::Mkdir(q.name), q.folder, String::new(), String::new()),
            PrepareDriveUpload(q) => self.prepare_drive(cloud::Change::Upload(q.file), q.folder, String::new(), String::new()),
            PrepareDriveRename(q) => self.prepare_drive(cloud::Change::Rename(q.new_name), q.folder, q.file_id, q.revision),
            PrepareDriveMove(q) => self.prepare_drive(cloud::Change::Move(q.destination), q.folder, q.file_id, q.revision),
            PrepareDriveTrash(q) => self.prepare_drive(cloud::Change::Trash, q.folder, q.file_id, q.revision),
            PrepareDriveRestore(q) => self.prepare_drive(cloud::Change::Restore, String::new(), q.file_id, q.revision),
            PrepareDrivePurge(q) => self.prepare_drive(cloud::Change::Purge(q.confirm_name), String::new(), q.file_id, q.revision),
            PrepareDrivePin(q) => self.prepare_drive(cloud::Change::Pin(q.pinned), q.folder, q.file_id, q.revision),
            PrepareDriveShare(q) => self.prepare_drive(cloud::Change::Share(q.confirm_name), q.folder, q.file_id, q.revision),
            DriveDownload(q) => self.drive_file(&q.file_id, &q.folder),
            OfflineFiles(q) => self.offline_files(q),
            OfflineRead(q) => self.offline_read(&q.offline_id, q.page),
            OfflineMark(q) => self.offline_mark(q),
            DeliveryOffer(q) => self.delivery_offer(&q.device_id,&q.offline_id,&q.confirmation),
            DeliveryStatus(q) => self.delivery_status(&q.delivery_id),
            DeliveryDecide(q) => self.delivery_decide(&q.delivery_id,&q.decision,&q.sha256),
            OfflineFolder(q) => self.offline_folder(q),
            OfflineBookmarks(q) => self.offline_bookmarks(&q.offline_id),
            OfflineBookmark(q) => self.offline_bookmark(q),
            OfflineUnbookmark(q) => self.offline_unbookmark(q),
            OfflineStage(q) => self.offline_stage(&q.offline_id),
            OfflineResume(q) => self.offline_resume(&q.offline_id, q.restart),
            OfflineRemove(q) => self.offline_remove(q),
            Chapters(q) => self.chapters(&q.course),
            Tasks(q) => self.tasks(&q.course, &q.chapter_id, q.pending),
            Progress(q) => self.progress(q.offset, q.limit),
            Actions(q) => self.actions(&q.ticket),
            Cancel(q) => self.cancel(&q.ticket),
            Confirm(q) => self.confirm(&q.ticket, &q.target),
            Places(q) => self.places(q.include_coordinates, &q.query),
            Notes(q) => self.notes(q),
            SharePreview(q) => self.share_preview(&q.source),
            SaveShare(q) => self.save_share(q),
            StageNotes(q) => self.stage_notes(q),
            Note(q) => self.note(&q.note_id),
            SaveNote(q) => self.save_note(q),
            SaveNotebook(q) => self.save_notebook(q),
            RemoveNotebook(q) => self.remove_notebook(q),
            TrashNote(q) => self.trash_note(&q.note_id, &q.revision, true),
            RestoreNote(q) => self.trash_note(&q.note_id, &q.revision, false),
            PurgeNote(q) => self.purge_note(q),
            ExportNotes(q) => self.export_notes(q),
            CloudNotebooks(q) => self.cloud_notebooks(&q.folder_path),
            CloudNotes(q) => self.cloud_notes(q),
            CloudNote(q) => self.cloud_note(&q.folder_path, &q.note_id),
            ImportCloudNote(q) => self.import_cloud_note(q),
            PrepareCloudNotebook(q) => self.prepare_cloud(&q.folder_path, &q.name, None),
            PrepareCloudNote(q) => self.prepare_cloud(&q.folder_path, &q.title, Some(&q.body)),
            StudyGroups(q) => self.study_groups(q),
            GroupTopics(q) => self.group_topics(q),
            GroupTopic(q) => self.group_topic(q),
            NoteFeed(q) => self.note_feed(q),
            PrepareGroupFollow(q) => self.prepare_group_follow(q),
            PrepareGroupTopic(q) => self.prepare_group_topic(q),
            PrepareGroupReply(q) => self.prepare_group_reply(q),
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
            AssignmentFile(q) => self.assignment_file(q),
            QuizFile(q) => self.quiz_file(q),
            WorkImage(q) => self.work_image(q),
            WorkReview(q) => self.work_review(&q.course, &q.work_id),
            PeerReviews(q) => self.peer_reviews(&q.course, &q.work_id),
            StudyPlans(q) => self.study_plans(&q.course, &q.task_id),
            StudyPlanChapter(q) => self.study_plan_chapter(&q.course, &q.task_id, &q.r#ref),
            CourseGraph(q) => self.course_graph(&q.course, &q.query),
            AiPractice(q) => self.ai_practice(&q.course, &q.activity_id),
            PeerReview(q) => self.peer_review(&q.course, &q.work_id, &q.review_ref),
            PreparePeerReview(q) => self.prepare_peer_review(q),
            PrepareHomework(q) => self.prepare_homework(q),
            Quiz(q) => self
                .quiz_form(&self.course(&q.course)?, &q.chapter_id, &q.job_id)
                .map(|f| f.show()),
            PrepareQuiz(q) => self.prepare_quiz(q),
            Chats(q) => self.chats(&q.query, q.unread, q.offset, q.limit),
            Messages(q) => self.messages(q),
            MessageSearch(q) => self.message_search(q),
            MessageReceipt(q) => self.message_receipt(&q.chat_id, &q.message_id, q.before),
            MessageImage(q) => self.message_media(&q.chat_id, &q.message_id, &q.r#ref, q.before, true),
            MessageDownload(q) => self.message_media(&q.chat_id, &q.message_id, &q.r#ref, q.before, false),
            ChatGroup(q) => self.chat_group(&q.chat_id, q.page, &q.query),
            ChatContacts(q) => self.chat_contacts(q.directory, &q.query, q.page),
            PrepareChatFollow(q) => self.prepare_chat_follow(q),
            ChatSettings(q) => self.chat_settings(&q.chat_id),
            PrepareChatMute(q) => self.prepare_im_control(&q.chat_id,"chat_mute",json!({"enabled":q.enabled})),
            PrepareChatPin(q) => self.prepare_im_control(&q.chat_id,"chat_pin",json!({"enabled":q.enabled})),
            PrepareChatInvite(q) => self.prepare_im_control(&q.chat_id,"chat_invite",json!({"directory":q.directory,"query":q.query,"page":q.page,"contact_ref":q.contact_ref})),
            PrepareChatRemove(q) => self.prepare_im_control(&q.chat_id,"chat_remove",json!({"member_id":q.member_id})),
            PrepareMessageRecall(q) => self.prepare_im_control(&q.chat_id,"message_recall",json!({"message_id":q.message_id})),
            PrepareMessageReply(q) => self.prepare_message(&q.chat_id,&q.message,&q.message_id,"message_reply",&q.revision),
            MessageBookmarks(_) => self.message_bookmarks(),
            MessageBookmark(q) => self.message_bookmark(&q.chat_id,&q.message_id,q.before,q.enabled),
            PrepareMessage(q) => self.prepare_message(&q.chat_id, &q.message, "", "message", &q.revision),
            PrepareMessageFile(q) => self.prepare_message(&q.chat_id, "", &q.file, "message_file", &q.revision),
            PrepareChatRead(q) => self.prepare_message(&q.chat_id, "", "", "chat_read", &q.revision),
            PrepareChatCreate(q) => self.prepare_chat_change(None, &q.name, ""),
            PrepareChatRename(q) => self.prepare_chat_change(Some(&q.chat_id), &q.name, &q.revision),
            #[cfg(any(target_os = "macos", target_os = "linux",target_os="ios",target_os="android"))]
            PrepareWindow(q) => self.prepare_window(&q.course, &q.activity_id),
            #[cfg(any(target_os = "macos", target_os = "linux",target_os="ios",target_os="android"))]
            PrepareStudy(q) => self.prepare_study(q),
            #[cfg(any(target_os = "macos", target_os = "linux",target_os="ios",target_os="android"))]
            WindowList(_) => self.window_list(),
            #[cfg(any(target_os = "macos", target_os = "linux",target_os="ios",target_os="android"))]
            StudyCheck(q) => self.study_check(&q.window_id),
            #[cfg(any(target_os = "macos", target_os = "linux",target_os="ios",target_os="android"))]
            StudyNext(q) => self.study_next(&q.window_id,&q.job_id),
            #[cfg(any(target_os = "macos", target_os = "linux",target_os="ios",target_os="android"))]
            WindowStatus(q) => self.window_status(&q.window_id, false),
            #[cfg(any(target_os = "macos", target_os = "linux",target_os="ios",target_os="android"))]
            StopWindow(q) => self.window_status(&q.window_id, true),
            Profile(q) => self.profile_summary(q.include_ids),
            ProfileCenter(_) => self.profile_center(),
            ProfilePrivacy(_) => self.profile_privacy(),
            ProfileAvatar(_) => self.profile_avatar(),
            PrepareProfileBio(q) => self.prepare_profile(profile::Change::Bio{bio:q.bio,revision:q.revision}),
            PrepareProfileAvatar(q) => self.prepare_profile(profile::Change::Avatar{file:q.file}),
            PrepareProfilePrivacy(q) => self.prepare_profile(profile::Change::Privacy{
                code:q.code,enabled:q.enabled,revision:q.revision,
            }),
            #[cfg(any(target_os="macos",target_os="linux",target_os="ios",target_os="android"))]
            PrepareProfileWindow(_) => self.prepare_profile(profile::Change::Window),
            Courses(q) => self.list_courses(&q.query),
            CourseLibrary(q) => self.course_library(&q.query, &q.folder_id),
            CourseInfo(q) => self.course_info(&q.course),
            CourseInvitation(q) => self.course_invitation(&q.code),
            PrepareCourseJoin(q) => self.prepare_enrollment(
                enrollment::Change::Join { code: q.code }, &q.revision,
            ),
            PrepareCourseLeave(q) => self.prepare_enrollment(
                enrollment::Change::Leave { course: q.course, acknowledge_loss: q.acknowledge_loss }, &q.revision,
            ),
            PrepareCourseMove(q) => self.prepare_enrollment(
                enrollment::Change::Move { course: q.course, folder_id: q.folder_id }, &q.revision,
            ),
            PrepareCoursePin(q) => self.prepare_enrollment(
                enrollment::Change::Pin { course: q.course, pinned: q.pinned }, &q.revision,
            ),
            PrepareCourseFolder(q) => self.prepare_enrollment(
                enrollment::Change::Folder { folder_id: q.folder_id, name: q.name }, "",
            ),
            PrepareCourseArchive(q) => self.prepare_enrollment(
                enrollment::Change::Archive { course: q.course, archived: q.archived }, &q.revision,
            ),
            Term(_) => self.term(None),
            SetTerm(q) => self.term(Some(q.keys)),
            Bookshelf(q) => self.bookshelf(&q.query),
            BookUpdate(q) => self.book_update(q),
            LibraryLoan(q) => self.library_loan(q),
            CourseCategories(_) | CourseSquare(_) | PublicCourse(_)
            | LibraryCatalog(_) | BookSearch(_) | BookDetail(_) | BookTrial(_) | SaveBook(_)
            | LibraryLectures(_) | LectureEntry(_) => {
                Err(err("INTERNAL", "公开目录必须匿名访问。"))
            }
            Accounts(_) | AccountCreate(_) | AccountSwitch(_) | AccountRename(_)
            | AccountRemove(_) | BatchTemplates(_) | BatchTemplateSave(_) | BatchTemplateRemove(_)
            | BatchRead(_) | BatchPrepare(_) | BatchConfirm(_)
            | BatchCancel(_) | BatchStatus(_) | Guide(_) | Search(_) | Position(_) | Scan(_) | Devices(_) | RequestFile(_)
            | TransferStatus(_) | CancelTransfer(_) | Status(_) | Doctor(_) | LoginQr(_)
            | LoginPoll(_) | LoginCancel(_) | Logout(_) | Inbox(_) | InboxCreateText(_)
            | InboxFile(_) | InboxImage(_) | InboxRename(_) | InboxRemove(_) => Err(err("INTERNAL", "错误的身份验证范围。")),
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
