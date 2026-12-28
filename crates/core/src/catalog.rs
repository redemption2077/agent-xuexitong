//! The Rust types below define both accepted input and generated CLI/MCP JSON Schema.
use crate::common::*;
use schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    Read,
    File,
    Preview,
    Commit,
    Local,
    Session,
}
#[derive(Serialize, Debug)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub access: Access,
    pub online: bool,
    pub authenticated: bool,
    pub schema: Value,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum View {
    #[default]
    Week,
    Today,
    Next,
}
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SaveMode {
    #[default]
    Draft,
    Submit,
}
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub(crate) enum Answer {
    Text(String),
    Parts(Vec<String>),
}
pub(crate) type Answers = BTreeMap<String, Answer>;
fn default_10() -> usize {
    10
}
fn default_20() -> usize {
    20
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn default_50() -> usize {
    50
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn default_4() -> usize {
    4
}
fn schema<T: JsonSchema>() -> Value {
    let mut settings = SchemaSettings::draft2020_12();
    settings.inline_subschemas = true;
    let mut s = json!(settings.into_generator().into_root_schema_for::<T>());
    if let Some(m) = s.as_object_mut() {
        m.remove("$schema");
        m.remove("title");
        m.entry("properties").or_insert(json!({}));
    }
    s
}
impl Tool {
    fn check(&self, args: &Value) -> Result<()> {
        let obj = args.as_object().ok_or_else(bad)?;
        require(
            serde_json::to_vec(args).map_err(|_| bad())?.len() <= 1024 * 1024,
            "INPUT_LIMIT",
            "请求过大。",
        )?;
        for (name, value) in obj {
            if let Some(i) = value.as_u64() {
                let field = &self.schema["properties"][name];
                if field["minimum"].as_u64().is_some_and(|min| i < min)
                    || field["maximum"].as_u64().is_some_and(|max| i > max)
                {
                    return Err(bad().with(json!({"field":name})));
                }
            }
        }
        Ok(())
    }
}

macro_rules! catalog {
    ( $( $(#[$only:meta])* $kind:ident ($id:ident, $level:ident, $online:literal, $auth:literal, $doc:literal)
         { $( $(#[$m:meta])* $arg:ident : $ty:ty ),* $(,)? }
    )* ) => {
        $(
            $(#[$only])* #[derive(Deserialize,JsonSchema)]
            #[serde(deny_unknown_fields)]
            pub(crate) struct $kind { $( $(#[$m])* pub $arg : $ty ),* }
        )*
        pub(crate) enum Command { $( $(#[$only])* $kind($kind), )* }
        pub fn tools()->&'static [Tool]{
            static LIST:LazyLock<Vec<Tool>>=LazyLock::new(||vec![
                $( $(#[$only])* Tool{name:stringify!($id),description:$doc,access:Access::$level,online:$online,
                    authenticated:$auth, schema:schema::<$kind>()},)*
            ]);
            &LIST
        }
        pub(crate) fn decode(name:&str,args:Value)->Result<(&'static Tool,Command)>{
            let spec=tools().iter().find(|v|v.name==name).ok_or_else(||err("UNKNOWN","未知操作。"))?;
            spec.check(&args)?;
            let data=match name {
                $( $(#[$only])* stringify!($id)=>Command::$kind(serde_json::from_value(args).map_err(|_|bad())?),)*
                _=>return Err(bad())
            };
            Ok((spec,data))
        }
    };
}

fn default_file() -> String {
    "file".to_string()
}
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ExamPage {
    Next,
    Previous,
    Overview,
    Back,
}

catalog! {
    PrepareExamOpen (prepare_exam_open, Preview, true, true, "预览打开一场本人考试。exam_key 来源于 exams。确认后打开官方入口，可能开始计时。") { exam_key:String }
    ExamPaper (exam_paper, Read, false, true, "读取已打开的考试窗口，返回当前可见题目、已填答案、剩余时间、答题卡和 revision。不会开考或翻页。不传 window_id 时查找当前考试。") { #[serde(default)] window_id:String }
    PrepareExamStart (prepare_exam_start, Preview, false, true, "仅当官方说明页允许时预览开始考试。确认后可能立即计时。须本人完成阅读承诺与现场核验。") { window_id:String, revision:String }
    PrepareExamPage (prepare_exam_page, Preview, false, true, "预览翻到下一题、上一题、整卷预览或返回单题。切页可能触发平台暂存。") { window_id:String, revision:String, direction:ExamPage }
    PrepareExamSave (prepare_exam_save, Preview, false, true, "预览填写并暂存本页答案。answers 按题号映射，使用页面显示的选项字母，填空按空位传字符串数组。不会交卷。") { window_id:String, revision:String, answers:Answers }
    PrepareExamSubmit (prepare_exam_submit, Preview, false, true, "单独预览正式交卷，先核对本次 revision 和整卷答题卡。确认后可能无法修改。allow_incomplete 仅在本人明确要求带未答题提交时设置。") { window_id:String, revision:String, #[serde(default)] allow_incomplete:bool }
    Devices (devices, Read, false, false, "列出已配对的手机和平板。配对和撤销只能由用户在设备界面完成。") {}
    RequestFile (request_file, Local, false, false, "请求指定设备提供一份文件或照片。kind 为 file 或 photo，reason 说明用途。等待本人选择，文件只进入待交目录。") { device_id:String, reason:String, #[serde(default="default_file")] kind:String }
    TransferStatus (transfer_status, Read, false, false, "按编号查看设备请求，留空列出最近记录。received 表示已暂存，尚未上传学习通。") { #[serde(default)] request_id:String }
    CancelTransfer (cancel_transfer, Local, false, false, "取消自己发出的待处理文件请求。") { request_id:String }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    PrepareWindow (prepare_window, Preview, true, true, "预览打开独立官方课程窗口，便于本人处理主题讨论、现场核验、问卷或其他复杂互动。不会自动提交。") { course: String, #[serde(default)] activity_id: String }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    PrepareStudy (prepare_study, Preview, true, true, "在独立可见窗口学习。可选单个任务，否则按顺序播放至下一测验。保持原速，遇弹题请本人在窗口处理。") { course: String, chapter_id: String, #[serde(default)] job_id: String }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    WindowStatus (window_status, Read, false, true, "查询独立窗口状态及每项平台确认结果。只有 verified 列表表示已完成。") { window_id: String }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    StopWindow (stop_window, Local, false, true, "向本人指定窗口发送关闭请求。不会将未完成任务标成已完成。") { window_id: String }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Chats (chats, Read, true, true, "列出本人课程群与会话编号。读取会话列表，不逐个点击。") { #[serde(default)] query: String, #[serde(default)] unread: bool }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Messages (messages, Read, true, true, "单个会话的最近消息，支持正文、发送人编号或卡片关键词检索，anchor 指定消息编号查看上下文。") { chat_id: String, #[serde(default)] query: String, #[serde(default="default_50")] #[schemars(range(min = 1, max = 100))] limit: usize, #[serde(default)] anchor: String, #[serde(default="default_4")] #[schemars(range(min = 1, max = 20))] radius: usize }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    PrepareMessage (prepare_message, Preview, true, true, "预览发送一条指定会话的单行纯文本。实验功能，确认时会打开该会话，可能标记已读。") { chat_id: String, message: String }
    Assignment (assignment, Preview, true, true, "查看作业要求、题号、选项和附件。open_form 为真会打开作答页，可能记录开始时间。") { course: String, work_id: String, #[serde(default)] open_form: bool }
    AssignmentFile (assignment_file, File, true, true, "按 assignment 返回的 ref 下载一份教师附件或题图。仅支持页面公开给本人的直链。") { course: String, work_id: String, r#ref: String, #[serde(default)] open_form: bool }
    PrepareHomework (prepare_homework, Preview, true, true, "预览草稿或正式交卷，不上传。answers 为题号到答案的映射，填空用数组，files 为题号到待交文件名。") { course: String, work_id: String, answers: Answers, #[serde(default)] mode: SaveMode, #[serde(default)] files: Option<BTreeMap<String,String>> }
    Quiz (quiz, Preview, true, true, "打开指定章节测验并读取可见题目。平台可能记录打开时间。") { course: String, chapter_id: String, job_id: String }
    PrepareQuiz (prepare_quiz, Preview, true, true, "预览本人的章节测验答案，尚未提交。仅限指定章节的常规测验。") { course: String, chapter_id: String, job_id: String, answers: Answers }
    Actions (actions, Read, false, true, "本机近 30 条操作记录。只读，不会重新发起操作。") { #[serde(default)] ticket: String }
    Confirm (confirm, Commit, true, true, "实际执行一次。必须先展示预览并经本人同意，原样提供 ticket 和 target。未核实时不得重发。") { ticket: String, target: String }
    Cancel (cancel, Local, false, true, "取消未执行的预览，不能撤回已发出的请求。") { ticket: String }
    CheckinInfo (checkin_info, Read, true, true, "查看指定签到的当前类型和现场要求，不发出签到请求。") { course: String, activity_id: String }
    PrepareCheckin (prepare_checkin, Preview, true, true, "预览本人的单次现场签到。仅用老师给出的码、手势、当前二维码或本人现场照片。设备核验交官方端。") { course: String, activity_id: String, #[serde(default)] code: String, #[serde(default)] qr_link: String, #[serde(default)] photo_id: String, #[serde(default)] folder: String }
    Poll (poll, Read, true, true, "读取本人课程中投票或问卷的题干、选项和参与状态。") { course: String, activity_id: String }
    PreparePoll (prepare_poll, Preview, true, true, "预览自己在进行中的投票或问卷中的选择。以题号为键，多选用选项 value 数组。") { course: String, activity_id: String, answers: Answers }
    Chapters (chapters, Read, true, true, "列出课程章节、章节编号和平台报告的完成进度。") { course: String }
    Tasks (tasks, Read, true, true, "列出指定章节的视频、文档、图书和测验。unknown 也保留在待核实列表中。") { course: String, chapter_id: String, #[serde(default)] pending: bool }
    Progress (progress, Read, true, true, "跨课任务点完成情况。未返回总数或失败的条目独立标出，不计为完成。") { #[serde(default)] offset: usize, #[serde(default="default_10")] #[schemars(range(min = 1, max = 30))] limit: usize }
    Materials (materials, Read, true, true, "列出指定目录的课程资料，folder 使用斜杠分隔的目录编号。搜索会下钻最多 30 个目录。") { course: String, #[serde(default)] folder: String, #[serde(default)] search: String }
    Download (download, File, true, true, "从指定课程和目录下载一个已列出的资料，返回本地路径、大小、SHA-256。") { course: String, file_id: String, #[serde(default)] folder: String }
    Drive (drive, Read, true, true, "列出个人云盘文件和子文件夹，使用返回的文件夹编号继续浏览。") { #[serde(default)] folder: String }
    DriveDownload (drive_download, File, true, true, "下载本人云盘中小于 500 MiB 的单个文件，保存前检查长度。") { file_id: String, #[serde(default)] folder: String }
    Homework (homework, Read, true, true, "查询指定班级作业，返回稳定 work_id。查看详情或作答请使用 work_id。") { course: String, #[serde(default)] pending: bool }
    Deadlines (deadlines, Read, true, true, "未交作业截止时间。跨课程分批查询，明确返回失败课程、未知时间和下一页。") { #[serde(default)] course: String, #[serde(default)] offset: usize, #[serde(default="default_10")] #[schemars(range(min = 1, max = 30))] limit: usize }
    Grades (grades, Read, true, true, "读取已发布的作业分数。没有显示的分数保留为空，不作为零分。") { course: String, #[serde(default)] offset: usize, #[serde(default="default_10")] #[schemars(range(min = 1, max = 30))] limit: usize }
    Brief (brief, Read, true, true, "今日课程、近期未读通知和分批未交作业。部分来源失败时保留其他数据并返回原因。") { #[serde(default)] offset: usize, #[serde(default="default_10")] #[schemars(range(min = 1, max = 30))] limit: usize }
    Schedule (schedule, Read, true, true, "周课表，week 为 0 表示本周。today 和 next 按北京时间读取当天和下一节课。") { #[serde(default)] #[schemars(range(max = 36))] week: usize, #[serde(default)] view: View }
    ExportCalendar (export_calendar, File, true, true, "全学期课表保存为 iCalendar 文件，写入专用下载目录，不覆盖同名文件。") {  }
    Notices (notices, Read, true, true, "最近的个人通知，支持未读及关键词过滤，最多检索近 100 条。") { #[serde(default)] keyword: String, #[serde(default)] unread: bool, #[serde(default="default_20")] #[schemars(range(min = 1, max = 100))] limit: usize }
    Announcements (announcements, Read, true, true, "查询指定课程的公告。") { course: String }
    Exams (exams, Read, true, true, "查询考试安排、状态、已公布的成绩和 exam_key。仅查询列表，不进入考试。") { #[serde(default)] query: String }
    Mistakes (mistakes, Read, true, true, "课程错题集，可按词与题型过滤。") { course: String, #[serde(default)] query: String, #[serde(default)] question_type: String }
    Activities (activities, Read, true, true, "查看课堂签到、随堂练习、讨论、投票等活动的编号、参与状态和时间。") { course: String, #[serde(default)] ongoing: bool }
    Status (status, Read, false, false, "本机状态。未访问学习通，不代表会话仍有效。") {  }
    Doctor (doctor, Read, false, false, "检查依赖、私有目录和可选浏览器，绝不显示会话内容。") {  }
    LoginQr (login_qr, Session, true, false, "在本人设备上申请临时登录二维码。向用户展示本地路径，绝不转发二维码。") {  }
    LoginPoll (login_poll, Session, true, false, "检查一次用户扫码与手机确认状态。成功后验证并保存本机会话。") {  }
    Logout (logout, Session, false, false, "删除本机会话、选课偏好和操作记录，保留下载和待交文件。") {  }
    Profile (profile, Read, true, true, "在线核对当前登录人和学校。") {  }
    Courses (courses, Read, true, true, "课程列表，key 为课程编号和班号。后续命令优先使用 key，重名会停止。") { #[serde(default)] query: String }
    Term (term, Read, true, true, "当前跨课查询范围。本机没有选课记录时使用全部课程。") {  }
    SetTerm (set_term, Local, true, true, "按 courses 中精确的 key 设置本人本学期跨课查询范围。空数组恢复全部课程，仅修改本机。") { keys: Vec<String> }
    Inbox (inbox, Read, false, false, "列出用户用 axxt stage 选定的待交文件。不会读取个人目录或自动上传。") {  }
}
