//! Offline teaching lab. All responses are synthetic; this wire cannot connect to a host.
mod classroom;
mod cloud;
mod community;
mod coursework;
mod enrollment;
mod enrollment_public;
mod forum;
mod insights;
mod library;
mod liveclass;
mod notes;
mod notices;
mod plans;
mod profile;
mod study;
use crate::{
    Core,
    common::*,
    net::{Override, SavedCookie, Stream, Wire},
    schedule::china,
    storage::Paths,
};
use reqwest::{
    blocking::Request,
    header::{HeaderMap, HeaderValue},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::Cursor,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
};
use time::Duration;

pub(crate) struct Campus {
    pub _dir: Arc<tempfile::TempDir>,
    root: PathBuf,
    uid: u32,
    name: String,
    profiles: Mutex<HashMap<String, Arc<Campus>>>,
    pub submitted: AtomicBool,
    pub study_passed: AtomicBool,
    forum: forum::Lab,
    pub writes: AtomicUsize,
    pub change: AtomicBool,
    pub timeout: AtomicBool,
    pub unconfirmed: AtomicBool,
    pub bad_feed: AtomicBool,
    pub wrong_id: AtomicBool,
    pub classroom: classroom::Lab,
    im: crate::messages::demo::Model,
    cloud: cloud::Lab,
    pub enrollment: Mutex<enrollment::Lab>,
    pub profile: Mutex<profile::Lab>,
    notes: notes::Lab,
    community: community::Lab,
    notices: notices::Lab,
    quiz: AtomicBool,
    coursework: coursework::Lab,
}
impl Campus {
    fn new(dir: Arc<tempfile::TempDir>, root: PathBuf, uid: u32, name: String) -> Self {
        Self {
            _dir: dir,
            root,
            uid,
            name,
            profiles: Mutex::new(HashMap::new()),
            submitted: false.into(),
            study_passed: false.into(),
            forum: forum::Lab::default(),
            writes: 0.into(),
            change: false.into(),
            timeout: false.into(),
            unconfirmed: false.into(),
            bad_feed: false.into(),
            wrong_id: false.into(),
            classroom: classroom::Lab::default(),
            im: crate::messages::demo::Model::default(),
            cloud: cloud::Lab::default(),
            enrollment: Mutex::default(),
            profile: Mutex::default(),
            notes: notes::Lab::default(),
            community: community::Lab::default(),
            notices: notices::Lab::default(),
            quiz: false.into(),
            coursework: coursework::Lab::default(),
        }
    }
    fn seed(&self, core: &Core) -> Result<()> {
        let who = Identity {
            uid: self.uid.to_string(),
            fid: "102".into(),
            name: self.name.clone(),
            school: "示例学院".into(),
        };
        core.bind_account(&who)?;
        core.paths.put(
            "rust-session.json",
            &json!({"identity":who,"agent":"axxt-offline","generation":random_id()?,
            "saved":now(),"cookies":self.demo_cookies()}),
        )
    }
}
impl Core {
    pub fn demo() -> Result<Self> {
        Ok(Self::simulated()?.0)
    }
    pub(crate) fn simulated() -> Result<(Self, Arc<Campus>)> {
        let tmp = Arc::new(tempfile::tempdir()?);
        let paths = Paths::new(tmp.path().join("sandbox"), tmp.path().join("files"))?;
        let wire = Arc::new(Campus::new(
            tmp.clone(),
            paths.root.clone(),
            101,
            "林澈".into(),
        ));
        let app = Core {
            paths,
            fixture: Some(wire.clone()),
        };
        app.demo_profiles()?;
        wire.seed(&app.account_core("primary")?)?;
        let scoped = app.account_core("demo2")?;
        let second = Arc::new(Campus::new(
            tmp,
            scoped.paths.root.clone(),
            201,
            "沈遥".into(),
        ));
        second.seed(&scoped)?;
        wire.profiles
            .lock()
            .map_err(|_| bad())?
            .insert("demo2".into(), second);
        Ok((app, wire))
    }
    pub fn is_demo(&self) -> bool {
        self.fixture.is_some()
    }
}
fn stream(data: impl Into<Vec<u8>>) -> Stream {
    Stream {
        status: 200,
        body: Box::new(Cursor::new(data.into())),
        headers: HeaderMap::new(),
    }
}
fn redirect(location: &str) -> Result<Stream> {
    let mut reply = stream("redirect");
    reply.status = 302;
    reply.headers.insert(
        "Location",
        HeaderValue::from_str(location).map_err(|_| bad())?,
    );
    Ok(reply)
}
fn timetable() -> Value {
    let day = crate::schedule::beijing().date();
    let monday = day
        .checked_sub(Duration::days(
            day.weekday().number_days_from_monday().into(),
        ))
        .unwrap();
    let ms = monday.midnight().assume_offset(china()).unix_timestamp() * 1000;
    json!({"result":1,"data":{"curriculum":{"maxWeek":3,"currentWeek":1,"firstWeekDate":ms,
        "lessonTimeConfigArray":["8:15-9:00","9:15-10:00","10:15-11:00","14:00-14:45","15:00-15:45"]},
        "lessonArray":[
            {"name":"色彩与构成","teacherName":"林老师","location":"艺术楼 301","dayOfWeek":day.weekday().number_from_monday(),"beginNumber":1,"length":2},
            {"name":"现代文学选读","teacherName":"沈老师","location":"文科楼 203","dayOfWeek":day.weekday().number_from_monday(),"beginNumber":3},
            {"name":"高等数学","teacherName":"陈老师","location":"教学楼 105","dayOfWeek":day.weekday().number_from_monday(),"beginNumber":4,"length":2}]}})
}
impl Wire for Campus {
    fn demo_im_step(&self, input: &Value) -> Result {
        self.im.step(self, self.uid, input)
    }
    fn for_account(&self, id: &str) -> Result<Override> {
        if matches!(id, "" | "primary") {
            return Ok(None);
        }
        let mut profiles = self.profiles.lock().map_err(|_| bad())?;
        let index = profiles.len() as u32 + 1;
        let entry = profiles.entry(id.to_owned()).or_insert_with(|| {
            Arc::new(Campus::new(
                self._dir.clone(),
                self.root.join("profiles").join(id),
                1000 + index,
                format!("演示同学 {index}"),
            ))
        });
        Ok(Some(entry.clone()))
    }
    fn demo_cookies(&self) -> Option<Vec<SavedCookie>> {
        Some(
            [("_uid", self.uid.to_string()), ("fid", "102".into())]
                .into_iter()
                .map(|(name, value)| SavedCookie {
                    name: name.into(),
                    value,
                    domain: "chaoxing.com".into(),
                    path: "/".into(),
                    host_only: false,
                    http_only: false,
                    expires: None,
                })
                .collect(),
        )
    }
    fn demo_group_button(&self, input: &Value) -> Result {
        self.classroom.group_button(self, input)
    }
    fn demo_notice_action(&self, input: &Value) -> Result {
        self.notices.step(self, input)
    }
    fn exchange(&self, req: Request) -> Result<Stream> {
        let url = req.url();
        if forum::handles(&req) {
            return self.forum.exchange(self, &req);
        }
        if matches!(
            url.host_str(),
            Some("photo.chaoxing.com" | "useryd.chaoxing.com")
        ) || (url.host_str() == Some("learn.chaoxing.com")
            && matches!(
                url.path(),
                "/apis/user/updateUser"
                    | "/apis/user/uploadhead"
                    | "/apis/user/getUserRights"
                    | "/apis/user/updateUserRights"
            ))
        {
            return self.profile.lock().map_err(|_| bad())?.exchange(self, req);
        }
        if matches!(
            (url.host_str(), url.path()),
            (Some("stat2-ans.chaoxing.com"), "/study-knowledge/index")
                | (Some("mobilelearn.chaoxing.com"), "/v2/apis/active/getData")
                | (
                    Some("mooc2-ans.chaoxing.com"),
                    "/mooc2-ans/coursetopic/topicdetailsmiddle"
                )
                | (Some("task.chaoxing.com"), _)
        ) {
            return plans::exchange(self, &req);
        }
        if url.host_str() == Some("stat2-ans.chaoxing.com") {
            return insights::exchange(self, &req);
        }
        if matches!(
            url.host_str(),
            Some(
                "a1-vip6.easemob.com"
                    | "a3-vip6.easemob.com"
                    | "im.chaoxing.com"
                    | "contactsyd.chaoxing.com"
                    | "structureyd.chaoxing.com"
            )
        ) || url.path() == "/apis/user/getUserImToken"
            || url.path().starts_with("/apis/im/")
        {
            return self.im.exchange(self, self.uid, &req);
        }
        if matches!(
            url.host_str(),
            Some("www.xueyinonline.com" | "xxk.chaoxing.com")
        ) {
            return enrollment_public::lookup(&req);
        }
        if url.host_str() == Some("book.chaoxing.com") {
            return library::exchange(&req);
        }
        if url.host_str() == Some("ssvideo.superlib.com") {
            return library::lectures(&req);
        }
        if matches!(
            url.host_str(),
            Some("groupyd.chaoxing.com" | "groupyd2.chaoxing.com")
        ) {
            return self.community.exchange(self, &req);
        }
        if url.host_str() == Some("noteyd.chaoxing.com") {
            return self.notes.exchange(self, &req);
        }
        let path = url.path();
        let arg = |k: &str| {
            url.query_pairs()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default()
        };
        let today = crate::schedule::beijing().date();
        let tomorrow = today.next_day().unwrap();
        let reply=match path{
            "/mooc/accountManage"=>profile::page(self),
            "/mooc2-ans/visit/courselistdata"|"/mooc2-ans/mycourse/stu-job-info"|"/mycourse/backclazzdata"|"/addcourse/pcqrcodemiddleview"|
            "/mooc-ans/teachingClassPhoneManage/phone/participateCls"|"/mycourse/moveTop"|"/mycourse/leftSlip"|
            "/mycourse/batchMove"|"/mycourse/createCataLog"|"/mycourse/cataLogReName"=>
                return self.enrollment.lock().map_err(|_|bad())?.exchange(self,&req),
            "/visit/stucoursemiddle"=>r#"<input id="workEnc" value="demo"><input id="enc" value="demo"><input id="openc" value="demo">"#.into(),
            "/pc/curriculum/getMyLessons"=>timetable().to_string(),
            "/pc/notice/getNoticeList" if self.bad_feed.load(SeqCst)=>return Err(unknown()),
            "/pc/notice/getNoticeList"=>return self.notices.list(self,&req),
            "/download/downloadFileV2" if arg("demo")=="notice"=>return Ok(notices::Lab::file()),
            "/mooc2-ans/mycourse/coursenotices"=>r#"<ul class=course-details><li><span class=label>课程公告：</span><div class=right-box>本周请准备一份小组练习。</div></li></ul>"#.into(),
            "/mooc2-ans/wrongque/page"=>format!(r#"<input id="stuId" value="{}">"#,self.uid),
            "/mooc2-ans/wrongque/data"=>r#"<div class="wrong-item"><b class="type">判断</b><p class="stem">蓝色通常属于冷色。</p><span class="answer">对</span></div>"#.into(),
            "/exam-ans/exam/test/examcode/examlist"=>{
                let done=self.root.join("demo-exam-completed").is_file();
                let response=if done{"已交卷"}else{"未答"};
                let review=if done{"<button>查看试卷</button>"}else{""};
                let grade=crate::storage::read_private(&self.root.join("demo-exam-completed"),64).ok()
                    .and_then(|bytes|String::from_utf8(bytes).ok()).unwrap_or_else(||"—".into());
                let grade=html_escape::encode_text(&grade);
                format!(r#"<table><tr class="dataTr"><td>1</td><td>色彩基础 · 单元练习</td><td>{today} 00:00 至 {tomorrow} 23:59</td><td>60</td><td>进行中</td><td>{response}</td><td>{grade}</td><td>在线</td><td>{review}</td></tr></table>"#)
            },
            "/mooc2/work/list"|"/mooc2/work/task"|"/mooc2/work/dowork"|"/mooc2/work/view"|"/mooc2/work/eval-list"|
            "/mooc-ans/api/work"|"/mooc-ans/work/doHomeWorkNew"|"/mooc-ans/work/view"|"/mooc-ans/work/addStudentWorkNewWeb"|
            "/mooc-ans/work/task-list"|"/mooc-ans/work/phone/eval-list"|"/mooc-ans/work/phone/evalMark"|
            "/mooc-ans/work/phone/evalMark-submit"|"/download/work-notes"=>return self.coursework.request(self,&req),
            "/mooc2-ans/mycourse/studentcourse"=>self.study_tree(&arg("courseid")),
            "/mooc-ans/knowledge/cards"=>self.study_cards(arg)?,
            "/ananas/live/liveinfo"=>self.live_detail(&req)?,
            "/upload-ans/ueditorupload/attachment"|"/upload-ans/ueditorupload/upload"=>json!({"state":"SUCCESS","url":"https://d0.cldisk.com/download/demo-uploaded"}).to_string(),
            "/mooc2-ans/coursedata/stu-datalist"=>r#"<dt onclick="toOpen('课程讲义.txt','txt',87,'x', 'x','x',1,1,'x','demo',false)">"#.into(),
            "/coursedata/downloadData"=>"hello".into(),
            _ if url.host_str()==Some("pan-yz.chaoxing.com") && !matches!(path,"/api/token/uservalid"|"/upload") => return self.cloud.exchange(self, req),
            _=>return self.classroom.exchange(self,&req)
        };
        Ok(stream(reply))
    }
}
