//! Synthetic work cover, mixed reading task, marked paper and optional peer-review window.
use super::*;
use crate::forms::Fields;

#[derive(Default)]
pub(super) struct Lab {
    answers: Mutex<HashMap<String, Fields>>,
    reading_done: AtomicBool,
}
fn escaped(raw: &str) -> String {
    html_escape::encode_double_quoted_attribute(raw).into_owned()
}
fn saved(fields: &Fields, name: &str) -> String {
    fields.get(name).map(|s| escaped(s)).unwrap_or_default()
}
fn simple(quiz: bool, changed: bool, fields: &Fields, review: bool) -> String {
    let stem = if changed {
        "题目已经改变"
    } else {
        "下列哪一种颜色属于冷色？"
    };
    let action = if quiz { "?jobid=task2" } else { "" };
    let choices = "<ul class='qtDetail'><li>A. 橙色</li><li>B. 蓝色</li></ul>";
    let second = "用两句话描述你会如何搭配画面中的冷暖色。";
    let alt = "左右两块色样";
    let image =
        format!(r#"<img alt="{alt}" src="https://image.chaoxing.com/star3/axxt-colors.png">"#);
    let file = r#"<a download="配色提示.txt" href="https://d0.cldisk.com/download/work-notes">配色提示</a>"#;
    let first = saved(fields, "answer41");
    let next = saved(fields, "answer42");
    if review {
        let text = escaped(&crate::dom::plain(
            fields.get("answer42").map_or("", String::as_str),
        ));
        return format!(
            r#"<div class="mark_info">题量：2 满分：100</div>
        <div class="questionLi" id="question41" typename="单选题"><h3 class="mark_name">{stem}{image}</h3>{choices}
        <div class="mark_answer"><span class="stuAnswerContent">{first}</span></div></div>
        <div class="questionLi" data="42" typename="简答题"><h3 class="mark_name">{second}</h3>{file}
        <div class="mark_answer"><span class="stuAnswerContent">{text}</span></div></div>"#
        );
    }
    format!(
        r#"<form id="form1" action="/mooc-ans/work/addStudentWorkNewWeb{action}">
        <input type="hidden" id="enc_work" value="demo-opaque"><input type="hidden" id="totalQuestionNum" value="two">
        <input type="hidden" id="workAnswerId" value="9">
        <div class="questionLi" data="41"><h3 class="mark_name">{stem}{image}</h3>
        <input type="hidden" id="answertype41" value="0"><input type="hidden" id="answer41" value="{first}">{choices}</div>
        <div class="questionLi" data="42"><h3 class="mark_name">{second}</h3>{file}
        <input type="hidden" id="answertype42" value="4"><textarea id="answer42">{next}</textarea></div>
        <button type="button">暂存</button>
        <script>imageUrl = ServerHost.uploadDomain + "/ueditorupload/upload?t=demo"</script></form>"#
    )
}
fn reading(fields: &Fields, review: bool) -> String {
    let first = saved(fields, "answer71");
    let left = saved(fields, "answerEditor721");
    let right = saved(fields, "answerEditor722");
    let third = saved(fields, "answer73");
    let block = r#"<div class="mark_info">题量：3 满分：100</div>"#;
    let part = "傍晚，林间最后一盏灯熄灭了。她收起书，听见窗外传来第一声蛙鸣。";
    let options = r#"<div class="answerBg"><span class="num_option" data="B">A</span><div class="answer_p">傍晚</div></div>
        <div class="answerBg"><span class="num_option" data="A">B</span><div class="answer_p">清晨</div></div>"#;
    if review {
        let raw = fields
            .get("answer71")
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .unwrap_or_default();
        let a = match raw[0]["dusk"]["answer"].as_str() {
            Some("B") => "A",
            Some("A") => "B",
            _ => "",
        };
        let b = match raw[0]["sound"]["answer"].as_bool() {
            Some(true) => "正确",
            Some(false) => "错误",
            _ => "",
        };
        return format!(
            r#"{block}<div class="questionLi" data="71" typename="阅读理解">
        <div class="reading_tit">{part}</div>
        <div class="reading_answer" itemid="dusk" qtype="0"><div class="reader_answer_tit">故事发生在什么时候？</div>{options}<span class="stuAnswerContent">{a}</span></div>
        <div class="reading_answer" itemid="sound" qtype="3"><div class="reader_answer_tit">结尾从视觉转向听觉。</div><span class="stuAnswerContent">{b}</span></div></div>
        <div class="questionLi" data="72" typename="填空题"><h3 class="mark_name">依次摘录两种意象。</h3><span class="stuAnswerContent">{left}</span><span class="stuAnswerContent">{right}</span></div>
        <div class="questionLi" data="73" typename="简答题"><h3 class="mark_name">你如何理解故事的结尾？</h3><span class="stuAnswerContent">{}</span></div>"#,
            escaped(&crate::dom::plain(
                fields.get("answer73").map_or("", String::as_str)
            ))
        );
    }
    format!(
        r#"{block}<form id="submitForm" action="/mooc-ans/work/addStudentWorkNewWeb">
      <input type="hidden" id="enc_work" value="demo-reading"><input type="hidden" id="workAnswerId" value="9"><input type="hidden" id="totalQuestionNum" value="three">
      <div class="questionLi" data="71"><h3 class="mark_name">阅读理解</h3><p>{part}</p>
        <input type="hidden" name="answertype71" value="15"><input type="hidden" name="answer71" value="{first}">
        <div class="readComprehensionQues" data="71">
          <div class="reading_answer" itemid="dusk" qtype="0"><div class="reader_answer_tit">故事发生在什么时候？</div>{options}</div>
          <div class="reading_answer" itemid="sound" qtype="3"><div class="reader_answer_tit">结尾从视觉转向听觉。</div></div>
        </div></div>
      <div class="questionLi" data="72"><h3 class="mark_name">依次摘录两种意象。</h3><input type="hidden" name="answertype72" value="2"><input type="hidden" name="tiankongsize72" value="2">
        <textarea name="answerEditor721">{left}</textarea><textarea name="answerEditor722">{right}</textarea></div>
      <div class="questionLi" data="73"><h3 class="mark_name">你如何理解故事的结尾？</h3><input type="hidden" name="answertype73" value="4">
        <textarea name="answer73">{third}</textarea></div></form>"#
    )
}
const MARKED: &str = r#"<h2 class="mark_title">色彩观察记录</h2><div class="mark_info">题量：2 满分：100</div>
  <strong class="finalScore">88 分</strong><p class="teacherComment">教师评语：观察细致，可以进一步说明明度关系。</p>
  <div class="questionLi" data="91"><h3 class="mark_name"><span class="colorShallow">（单选题）</span><span class="qtContent">哪种颜色通常偏暖？</span></h3>
  <ul class="qtDetail"><li>A. 橘红</li><li>B. 蓝灰</li></ul>
  <div class="mark_answer"><span class="stuAnswerContent">A</span><span class="rightAnswerContent">A</span>
  <p class="analysis">橘红通常带来温暖的视觉感受。</p><span class="totalScore">40</span><i aria-label="答案正确"></i></div></div>
  <div class="questionLi" data="92" typename="简答题"><h3 class="mark_name">描述一处冷暖对比。</h3>
  <div class="mark_answer"><span class="stuAnswerContent">蓝色夜幕下，窗户透出暖黄的灯光。</span>
  <div class="teacherComment">教师评语：例子贴切，注意光源的明度。</div><span class="totalScore">48</span>
  <span hidden class="rightAnswerContent">隐藏内容不能展示</span></div></div>"#;
impl Lab {
    pub(super) fn request(&self, campus: &Campus, request: &Request) -> Result<Stream> {
        let url = request.url();
        let arg = |key: &str| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default()
        };
        let course = arg("courseId");
        let class = arg("classId");
        let work = arg("workId");
        let done = campus.submitted.load(SeqCst);
        let read_done = self.reading_done.load(SeqCst);
        let quiz_done = campus.quiz.load(SeqCst);
        let mut answers = self.answers.lock().map_err(|_| bad())?;
        let change = campus.change.load(SeqCst);
        let html=match url.path(){
            "/mooc2/work/list"=>{
                let mut list=String::new();
                let mut add=|entry:&str,uid:&str,title:&str,status:&str|{
                    list.push_str(&format!(r#"<li data="/mooc2/work/{entry}?workId={uid}&amp;answerId=9&amp;courseId={course}&amp;classId={class}" onclick="goTask(this);"><p class="overHidden2 fl">{title}</p><p class="status fl">{status}</p></li>"#));
                };
                match course.as_str(){
                    "11"=>{
                        add(if done{"view"}else{"dowork"},"81","冷暖色对比练习",if done{"待批阅"}else{"未交"});
                        add("view","95","色彩观察记录","已批阅");
                        add("eval-list","95","色彩观察记录","待互评");
                    },
                    "12"=>add(if read_done{"view"}else{"task"},"82","短篇小说读书札记",if read_done{"待批阅"}else{"未交"}),
                    "13"=>add("task","83","函数与极限 · 第三次作业","未交"),
                    _=>return Ok(stream("<p>暂无作业</p>")),
                }
                format!("<ul>{list}</ul>")
            }
            "/mooc2/work/task"=>{
                let day=crate::schedule::beijing().date();
                let end=if work=="82"{day}else{day.next_day().unwrap()};
                let detail=if work=="82"{r#"<p class="workDesc">阅读短文，完成各小题并写一段读后感。</p><a href="/mooc2/work/dowork?courseId=12&amp;classId=22&amp;workId=82&amp;answerId=9">开始作答</a>"#}else{""};
                format!("<div class='mark_info'>作业详情 课程作业 题量：{} 满分：100 作答时间：{day} 08:00 至 {end} 20:00</div>{detail}",if work=="82"{3}else{1})
            }
            "/mooc-ans/work/task-list"=>r#"<input id="totalPage" value="1"><li data1="95" data="/mooc-ans/work/phone/eval-list?courseId=11&amp;classId=21&amp;workRelationId=95"><p>色彩观察记录</p><span>待互评</span></li>"#.into(),
            "/mooc-ans/work/phone/eval-list"=>{
                let mut out=String::new();
                for number in 1..=2 {
                    let state=if answers.contains_key(&format!("peer{number}")){"已评"}else{"待评"};
                    out.push_str(&format!(r#"<div><p>同学姓名不应展示</p><a onclick="goEval(this);" data="/mooc-ans/work/phone/evalMark?workAnswerId=80{number}&amp;evaluationId=60{number}&amp;index={number}">{state}</a></div>"#));
                }
                out
            }
            "/mooc-ans/work/phone/evalMark"=>{
                let n=arg("index");
                let prior=answers.get(&format!("peer{n}"));
                let ids=if n=="1"{"765"}else{"765,766"};
                let mut out=format!(r#"<form method="post" action="/mooc-ans/work/phone/evalMark-submit">
                    <input type="hidden" id="courseId" value="11"><input type="hidden" id="classId" value="21">
                    <input type="hidden" id="workAnswerId" value="80{n}"><input type="hidden" id="evaluationId" value="60{n}">
                    <input type="hidden" id="index" value="{n}"><input type="hidden" id="recordId" value="{ids}">
                    <input type="hidden" id="reviewerPuid" value="{}"><p>同学姓名不应展示</p>"#,campus.uid);
                for (i,id) in ids.split(',').enumerate(){
                    let (question,work,max)=if i==0{("举例说明画面的冷暖对比。",if change{"这是一篇更新过的文章。"}else{"远山是青蓝色，近处的树叶已转为橙红色。"},if n=="1"{100}else{60})}
                        else{("说明你在图中观察到的明度变化。","天空由亮到暗，地平线上的云层最亮。",40)};
                    let score=prior.map(|f|saved(f,&format!("score{id}"))).unwrap_or_default();
                    let comment=prior.map(|f|saved(f,&format!("comment{id}"))).unwrap_or_default();
                    out.push_str(&format!(r#"<div class="questionLi"><h3 class="mark_name">{question}</h3>
                        <div class="scoreStandard">结合具体观察给出评价。</div>
                        <p class="stuAnswerContent">{work}<span hidden>同学姓名不应展示</span></p>
                        <input type="number" name="score{id}" min="0" max="{max}" value="{score}">
                        <textarea name="comment{id}" maxlength="100" required>{comment}</textarea></div>"#));
                }
                if prior.is_none(){out.push_str("<button>提交</button>");}
                out.push_str("</form>");
                out
            }
            "/mooc-ans/work/phone/evalMark-submit"=>{
                let body=request.body().and_then(|v|v.as_bytes()).ok_or_else(bad)?;
                let fields=url::form_urlencoded::parse(body).into_owned().collect::<Fields>();
                let n=fields.get("index").ok_or_else(bad)?;
                let key=format!("peer{n}");
                require(request.method()=="POST" && !answers.contains_key(&key) && fields["workAnswerId"]==format!("80{n}")
                    && fields["evaluationId"]==format!("60{n}") && fields["tempSave"]=="false" &&
                    (n!="1" || fields["editorValue"]==format!("<p>{}</p>",html_escape::encode_text(&fields["comment765"]))),
                    "BAD_FORM","评阅对象或表单不正确。")?;
                campus.writes.fetch_add(1,SeqCst);
                if !campus.unconfirmed.load(SeqCst){answers.insert(key,fields);}
                if campus.timeout.load(SeqCst){return Err(err("NETWORK","模拟评价请求超时。"));}
                json!({"status":true}).to_string()
            }
            "/mooc2/work/eval-list"=>r#"<p class="hpInfo">互评时间：05-06 08:30 至 05-12 19:00</p><div>不应返回同学姓名</div>"#.into(),
            "/mooc-ans/api/work"=>return redirect(if quiz_done{"/mooc-ans/work/view?workId=22&workAnswerId=9"}else{"/mooc-ans/work/doHomeWorkNew?workId=22&workAnswerId=9"}),
            "/mooc2/work/view" if work=="95"=>MARKED.into(),
            "/mooc2/work/view"|"/mooc2/work/dowork"|"/mooc-ans/work/doHomeWorkNew"|"/mooc-ans/work/view"=>{
                let fields=answers.entry(work.clone()).or_default();
                let reviewed=url.path().ends_with("/view");
                if work=="82"{reading(fields,reviewed)}else{simple(work=="22",change,fields,reviewed)}
            },
            "/mooc-ans/work/addStudentWorkNewWeb"=>{
                let data=request.body().and_then(|b|b.as_bytes()).ok_or_else(unknown)?;
                let fields=url::form_urlencoded::parse(data).into_owned().collect::<Fields>();
                let id=fields.get("workRelationId").cloned().ok_or_else(bad)?;
                let flag=fields.get("pyFlag").ok_or_else(bad)?;
                let expected=if id=="82"{"71,72,73,"}else{"41,42,"};
                require(request.method()=="POST" && fields.get("answerwqbid").is_some_and(|s|s==expected) &&
                    matches!(id.as_str(),"81"|"82"|"22"), "BAD_FORM","题号或作业编号不符。")?;
                campus.writes.fetch_add(1,SeqCst);
                if !campus.unconfirmed.load(SeqCst){
                    match (id.as_str(),flag.as_str()){
                        ("22","")=>campus.quiz.store(true,SeqCst),
                        ("81","3")=>campus.submitted.store(true,SeqCst),
                        ("82","3")=>self.reading_done.store(true,SeqCst),
                        (_,"1")=>{},
                        _=>return Err(bad()),
                    }
                    answers.insert(id,fields);
                }
                if campus.timeout.load(SeqCst){return Err(err("NETWORK","模拟请求超时。"));}
                "success".into()
            },
            "/download/work-notes"=>"请注意光源与背景的冷暖关系。".into(),
            _=>return Err(unknown()),
        };
        Ok(stream(html))
    }
}
