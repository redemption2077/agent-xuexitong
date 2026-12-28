//! Offline teaching lab. All responses are synthetic; this wire cannot connect to a host.
use crate::{
    Core,
    common::*,
    net::{Stream, Wire},
    schedule::china,
    storage::Paths,
};
use reqwest::{
    blocking::Request,
    header::{HeaderMap, HeaderValue},
};
use serde_json::{Value, json};
use std::{
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
};
use time::Duration;

pub(crate) struct Campus {
    pub _dir: tempfile::TempDir,
    pub submitted: AtomicBool,
    pub writes: AtomicUsize,
    pub change: AtomicBool,
    pub timeout: AtomicBool,
    pub unconfirmed: AtomicBool,
    pub bad_feed: AtomicBool,
    pub wrong_id: AtomicBool,
    poll: AtomicBool,
    checkin: AtomicBool,
    quiz: AtomicBool,
}
impl Core {
    pub fn demo() -> Result<Self> {
        Ok(Self::simulated()?.0)
    }
    pub(crate) fn simulated() -> Result<(Self, Arc<Campus>)> {
        let tmp = tempfile::tempdir()?;
        let paths = Paths::new(tmp.path().join("sandbox"), tmp.path().join("files"))?;
        let wire = Arc::new(Campus {
            _dir: tmp,
            submitted: false.into(),
            writes: 0.into(),
            change: false.into(),
            timeout: false.into(),
            unconfirmed: false.into(),
            bad_feed: false.into(),
            wrong_id: false.into(),
            poll: false.into(),
            checkin: false.into(),
            quiz: false.into(),
        });
        let app = Core {
            paths,
            fixture: Some(wire.clone()),
        };
        app.paths.put("rust-session.json",&json!({"identity":{"uid":"101","fid":"102","name":"林澈","school":"示例学院"},"agent":"axxt-offline","generation":"offline-test",
            "saved":now(),"cookies":[{"name":"_uid","value":"101","domain":"chaoxing.com","path":"/"},{"name":"fid","value":"102","domain":"chaoxing.com","path":"/"}]}))?;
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
fn form(quiz: bool, changed: bool) -> String {
    let q = if changed {
        "题目已经改变"
    } else {
        "下列哪一种颜色属于冷色？"
    };
    let action = if quiz { "?jobid=task2" } else { "" };
    format!(
        r#"<form id="form1" action="/mooc-ans/work/addStudentWorkNewWeb{action}">
    <input type="hidden" id="enc_work" value="demo-opaque">
    <input type="hidden" id="totalQuestionNum" value="two">
    <input type="hidden" id="workAnswerId" value="9">
    <div class="questionLi" data="41"><h3 class="mark_name">{q}</h3>
    <input type="hidden" id="answertype41" value="0">
    <ul class="qtDetail"><li>A. 橙色</li><li>B. 蓝色</li></ul></div>
    <div class="questionLi" data="42"><h3 class="mark_name">用两句话描述你会如何搭配画面中的冷暖色。</h3>
    <input type="hidden" id="answertype42" value="4"></div>
    <script>imageUrl = ServerHost.uploadDomain + "/ueditorupload/upload?t=demo"</script></form>"#
    )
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
    fn exchange(&self, req: Request) -> Result<Stream> {
        let url = req.url();
        let path = url.path();
        let arg = |k: &str| {
            url.query_pairs()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default()
        };
        let course = arg("courseId");
        let today = crate::schedule::beijing().date();
        let tomorrow = today.next_day().unwrap();
        let reply=match path{
            "/mooc/accountManage"=>format!("<div id='uid'>{}</div><span id='messageName'>林澈</span><ul id='messageFid'><li>示例学院</li></ul>",if self.wrong_id.load(SeqCst){"999"}else{"101"}),
            "/mooc2-ans/visit/courselistdata"=>["色彩与构成","现代文学选读","高等数学","计算机基础","设计史","大学英语"].iter().zip(["林老师","沈老师","陈老师","胡老师","李老师","张老师"]).enumerate().map(|(i,(name,teacher))|format!(r#"<a href="/visit/stucoursemiddle?courseid={}&clazzid={}&cpi=300"><span class="course-name" title="{name}"></span><p class="line2 color3" title="{teacher}"></p></a>"#,11+i,21+i)).collect(),
            "/visit/stucoursemiddle"=>r#"<input id="workEnc" value="demo"><input id="enc" value="demo"><input id="openc" value="demo">"#.into(),
            "/pc/curriculum/getMyLessons"=>timetable().to_string(),
            "/pc/notice/getNoticeList" if self.bad_feed.load(SeqCst)=>return Err(unknown()),
            "/pc/notice/getNoticeList"=>json!({"status":true,"notices":{"lastPage":true,"list":[
                {"title":"写生课地点调整","isread":"0","content":"本周写生课改在艺术楼 301，请自备水彩纸。","createrName":"林老师","sendTime":format!("{today} 09:40")},
                {"title":"读书会选篇已发布","isread":"0","content":"请在课程资料中查看讨论篇目。","createrName":"沈老师","sendTime":format!("{today} 08:30")},
                {"title":"期末复习提纲","isread":"1","content":"复习提纲已上传。","createrName":"陈老师","sendTime":format!("{today} 08:10")}]}}).to_string(),
            "/mooc2-ans/mycourse/coursenotices"=>r#"<ul class=course-details><li><span class=label>课程公告：</span><div class=right-box>本周请准备一份小组练习。</div></li></ul>"#.into(),
            "/mooc2-ans/wrongque/page"=>r#"<input id="stuId" value="101">"#.into(),
            "/mooc2-ans/wrongque/data"=>r#"<div class="wrong-item"><b class="type">判断</b><p class="stem">蓝色通常属于冷色。</p><span class="answer">对</span></div>"#.into(),
            "/exam-ans/exam/test/examcode/examlist"=>{
                let done=self._dir.path().join("sandbox/demo-exam-completed").is_file();
                let response=if done{"已交卷"}else{"未答"};
                format!(r#"<table><tr class="dataTr"><td>1</td><td>色彩基础 · 单元练习</td><td>{today} 00:00 至 {tomorrow} 23:59</td><td>60</td><td>进行中</td><td>{response}</td><td>—</td><td>在线</td></tr></table>"#)
            },
            "/mooc2/work/list"=>{
                let status=if self.submitted.load(SeqCst) && course=="11" {"待批阅"}else{"未交"};
                let (name,wid)=match course.as_str(){"11"=>("冷暖色对比练习","81"),"12"=>("短篇小说读书札记","82"),"13"=>("函数与极限 · 第三次作业","83"),_=>return Ok(stream("<p>暂无作业</p>"))};
                format!(r#"<ul><li onclick="goTask(this);" data="/mooc2/work/{}?workId={wid}&amp;answerId=9&amp;courseId={course}&amp;classId={}"><p class="overHidden2 fl">{name}</p><p class="status fl">{status}</p></li></ul>"#,if course=="11"{"dowork"}else{"task"},arg("classId"))
            }
            "/mooc2/work/task"=>format!("作业详情 课程作业 题量：1 满分：100 作答时间：{today} 08:00 至 {} 20:00",if arg("workId")=="82"{today}else{tomorrow}),
            "/mooc2/work/dowork"=>form(false,self.change.load(SeqCst)),
            "/mooc2-ans/mycourse/studentcourse"=>r#"<p>已完成任务点：6 / 10</p><div class="chapter_item" id="cur101"><span class="chapterNumber">1</span><span class="articlename">色彩基础</span></div>"#.into(),
            "/mooc-ans/knowledge/cards"=>format!("mArg={};",json!({"defaults":{"knowledgeid":"101","courseid":arg("courseid"),"clazzId":arg("clazzid")},"attachments":[
                {"jobid":"task1","type":"video","job":true,"attDuration":380,"property":{"name":"光与色彩"}},
                {"jobid":"task2","type":"work","job":true,"isPassed":self.quiz.load(SeqCst),"property":{"name":"单元练习","workid":"22"}}]})),
            "/mooc-ans/api/work"=>return redirect("/mooc-ans/work/doHomeWorkNew?workId=22&workAnswerId=9"),
            "/mooc-ans/work/doHomeWorkNew"=>form(true,self.change.load(SeqCst)),
            "/mooc-ans/work/addStudentWorkNewWeb"=>{
                self.writes.fetch_add(1,SeqCst);
                let body=req.body().and_then(|r|r.as_bytes()).ok_or_else(unknown)?;
                let f=url::form_urlencoded::parse(body).collect::<std::collections::BTreeMap<_,_>>();
                require(f.contains_key("answer41")&&f.contains_key("answer42")&&f.contains_key("pyFlag"),"BAD_FORM","缺少必需的作答字段。")?;
                if !self.unconfirmed.load(SeqCst){match f["pyFlag"].as_ref(){"3"=>self.submitted.store(true,SeqCst),""=>self.quiz.store(true,SeqCst),"1"=>{},_=>return Err(bad())}}
                if self.timeout.load(SeqCst){return Err(err("NETWORK","模拟请求超时。"));}
                "success".into()
            }
            "/upload-ans/ueditorupload/attachment"|"/upload-ans/ueditorupload/upload"=>json!({"state":"SUCCESS","url":"/demo/uploaded.pdf"}).to_string(),
            "/v2/apis/active/student/activelist"=>json!({"result":1,"data":{"activeList":[
                {"id":50,"nameOne":"课堂签到","activeType":2,"otherId":0,"status":1,"userStatus":self.checkin.load(SeqCst) as i32},
                {"id":60,"nameOne":"下周讨论主题","activeType":43,"status":1,"userStatus":self.poll.load(SeqCst) as i32}]}}).to_string(),
            "/v2/apis/active/getPPTActiveInfo"=>json!({"data":{"activeId":50,"otherId":0,"ifphoto":0}}).to_string(),
            "/newsign/preSign"=>"请确认课堂签到".into(),
            "/pptSign/stuSignajax"=>{self.checkin.store(true,SeqCst);"success".into()},
            "/v2/apis/quiz/quizDetail"=>json!({"data":{"pptActive":{"id":60},"questionlist":[{"type":0,"id":12,"content":"下周讨论什么？","answer":[{"name":"A","content":"光影"},{"name":"B","content":"构图"}]}]}}).to_string(),
            "/widget/quickvote/doQuestion"=>{self.poll.store(true,SeqCst);"success".into()},
            "/mooc2-ans/coursedata/stu-datalist"=>r#"<dt onclick="toOpen('课程讲义.txt','txt',87,'x', 'x','x',1,1,'x','demo',false)">"#.into(),
            "/pcuserpan/index"=>r#"const encstr = "abc"; const rootdir = "5"; const currentPuid = "101";"#.into(),
            "/opt/listres"=>json!({"totalCount":1,"list":[{"id":91,"name":"练习.txt","isfile":1,"filesize":5,"encryptedId":"mock"}]}).to_string(),
            "/download/downloadFileV2"|"/coursedata/downloadData"=>"hello".into(),
            _=>return Err(err("DEMO_ONLY","演示数据没有此操作，未访问网络。"))
        };
        Ok(stream(reply))
    }
}
