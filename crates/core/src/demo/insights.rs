//! Synthetic student statistics. All routes terminate in this process.
use super::*;
use std::collections::BTreeMap;
pub(super) fn exchange(campus: &Campus, req: &Request) -> Result<Stream> {
    let mut p = req
        .url()
        .query_pairs()
        .into_owned()
        .collect::<BTreeMap<_, _>>();
    if let Some(body) = req.body().and_then(|b| b.as_bytes()) {
        p.extend(url::form_urlencoded::parse(body).into_owned());
    }
    let get = |name: &str| p.get(name).map_or("", String::as_str);
    let route = req.url().path();
    let uid = campus.uid;
    let course = if get("courseid").is_empty() {
        get("courseId")
    } else {
        get("courseid")
    };
    let class = if get("clazzid").is_empty() {
        get("classId")
    } else {
        get("clazzid")
    };
    let person = if get("cpi").is_empty() {
        get("personId")
    } else {
        get("cpi")
    };
    require(
        person == "300" && is_id(course) && is_id(class) && matches!(get("ut"), "s" | ""),
        "BAD_FORM",
        "演示课程与班级不匹配。",
    )?;
    let public = course != "12";
    let score = if uid == 101 { 86.5 } else { 75.0 };
    let (video, activity, work, first, second) = if uid == 101 {
        (90, 100, 82, 88, 78)
    } else {
        (70, 60, 84, 90, 80)
    };
    if route == "/study-data/index" {
        require(req.method() == "GET", "BAD_FORM", "仅允许读取学情首页。")?;
        return Ok(stream(format!(
            r#"<input id=courseid value="{course}"><input id=clazzid value="{class}">
            <input id=cpi value=300><input id=puid value="{uid}"><input id=pEnc value="demo-stat">
            <script>var jobEnc="demo-job";var showScore={public};var v=3;var isDigitalTextbook=false;
            var showSelfExam=true;var mixtureType='0';var showCxClass=true;var haveLivePlaybackTime=true;</script>"#
        )));
    }
    let path = route.strip_prefix("/stat2/").ok_or_else(bad)?;
    let post = matches!(
        path,
        "study-data/point"
            | "study-data/sign"
            | "study-data/live"
            | "study-data/cxclass"
            | "overall-score/stu-work-score-detail"
            | "overall-score/score/detail"
    );
    require(
        (post && req.method() == "POST") || (!post && req.method() == "GET"),
        "BAD_FORM",
        "演示统计请求方式错误。",
    )?;
    let referer = req
        .headers()
        .get("referer")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    require(
        referer.starts_with("https://stat2-ans.chaoxing.com/"),
        "BAD_FORM",
        "缺少演示统计页面来源。",
    )?;
    if path.starts_with("study-data/")
        || matches!(
            path,
            "overall-score/stu-score" | "mobile/study/rank" | "chapter-exam/s/tests/data"
        )
    {
        require(
            get("pEnc") == "demo-stat",
            "BAD_FORM",
            "演示统计凭据不匹配。",
        )?;
    }
    if path.starts_with("task/") {
        require(
            get("pEnc") == "demo-job",
            "BAD_FORM",
            "演示进度凭据不匹配。",
        )?;
    }
    if !public
        && (!path.starts_with("study-data/") && !path.starts_with("task/")
            || path == "study-data/score")
    {
        return Err(err("SCORE_HIDDEN", "未开放成绩。"));
    }
    let reply = match path {
        "study-data/score" if get("fromData") == "true" => {
            json!({"status":true,"data":{"score":{"score":score},"weight":{"work":25,"video":30,"test":30,"active":15}}})
        }
        "overall-score/stu-score" => {
            return Ok(stream(format!(
                r#"<div class=model><span class=num>{score}</span><p>总分</p></div>
            <script>var rows=[{{"username":I18N.Weight,"video":"30%","work":"25%","active":"15%","test":"30%"}},
            {{"username":I18N.MyPoint,"score":{score},"video":{video},"work":{work},"active":{activity},"test":80}},
            {{"username":I18N.AveragePoint,"score":"78.2","video":83,"work":75,"active":84,"test":76}}];</script>"#
            )));
        }
        "mobile/study/rank" => {
            json!({"showRank":true,"rank":if uid==101{6}else{21},"studentCount":32})
        }
        "overall-score/score/detail" if get("ut") == "s" && get("customWeightId") == "0" => {
            json!({"status":true,"popTitle":"成绩构成","data":[
            {"weightName":"课堂活动","weightValue":15,"weightScore":activity,"weightScoreDesc":"根据课堂参与和练习完成情况计分。"},
            {"weightName":"作业","weightValue":25,"weightScore":work,"weightScoreDesc":"按作业权重汇总已批阅的成绩。"}]})
        }
        "overall-score/stu-work-score-detail" => {
            json!({"details":[{"title":"冷暖色对比练习","score":first,"weightText":"40%"},{"title":"观察与构图","score":second,"weightText":"60%"}]})
        }
        "study-data/point" => {
            json!({"ponits":if uid==101{35}else{14},"totalActivityScore":35,"activityParticipationRate":"87.5%","studentList":[{"name":"不应显示的同学","score":92}]})
        }
        "study-data/job" => json!({"data":{"job":8,"publishJobNum":10,"jobPer":80}}),
        "study-data/work" => {
            json!({"data":{"finishCount":2,"receivedNum":3,"finishPer":"66.7","workScore":work}})
        }
        "study-data/test" => {
            json!({"data":{"testNum":3,"finishCount":2,"finishPer":66.7,"testAvgScore":75}})
        }
        "study-data/sign" if get("mixtureType") == "0" && p.contains_key("semesterName") => {
            json!({"attendanceCount":7,"allCount":8,"absenceCount":0,"lateCount":1,"signPer":"87.5%"})
        }
        "study-data/groupTask" => {
            json!({"data":{"taskNum":1,"publishTaskNum":2,"taskPer":50,"taskScore":88}})
        }
        "study-data/videoTest" => json!({"data":{"count":4,"finishCount":3}}),
        "study-data/ai-evaluate-stat" => {
            json!({"data":{"publishLibraryNum":3,"aiEvaluateReachCount":2,"aiEvaluatePer":66.67}})
        }
        "study-data/self-exam" => json!({"data":{"quesCount":8,"objRightPercent":"75%"}}),
        "study-data/live" => json!({"livingTime":24,"playbackTime":8}),
        "study-data/cxclass" => json!({"liveTime":30,"lookBackTime":0,"watchTimeMinutes":30}),
        "study-data/weekPv" => {
            json!({"data":{"dates":["周一","周二","周三","周四","周五","周六","周日"],"counts":[2,4,1,0,3,5,2]}})
        }
        "task/s/index" => return Ok(stream("<p>累计观看 96 分钟</p><p>累计阅读 23.5 分钟</p>")),
        "task/s/progress/detail"
            if get("pageSize") == "16" && referer.contains("/task/s/index") =>
        {
            let items = if get("page") == "1" {
                json!([{"name":"冷色与暖色","type":"视频","status":"已完成","status0":1,"intro":"12 分钟","completeTime":"2026-12-11 09:31",
                    "list":[{"watchTime":720000,"watchTimeStr":"12 分钟","width":565}]},
                    {"name":"色彩三要素测验","type":"章节测验","status":"已完成","status0":1,"workScore":{"allowScore":1,"score":80},"completeTime":"2026-12-11 09:45"}])
            } else {
                json!([{"name":"海报构图","type":"文档","status":"未完成","status0":0,
                    "list":[{"watchTime":210000,"watchTimeStr":"3.5 分钟"}]}])
            };
            json!({"data":{"results":[{"combineName":if get("page")=="1"{"第一章 · 色彩"}else{"第二章 · 构图"},
                "completePercent":if get("page")=="1"{100}else{60},"list":items}],"pageInfo":{"totalPage":2}}})
        }
        "work-stastics/stu-works" => json!({"totalPage":1,"data":[
            {"wrId":1,"title":"冷暖色对比练习","selfScore":first,"totalScore":100,"statusStr":"已批阅"},
            {"wrId":2,"title":"观察与构图","selfScore":second,"totalScore":100,"statusStr":"已批阅"},
            {"wrId":3,"title":"海报草图","selfScore":0,"totalScore":100,"statusStr":"待批阅"}]}),
        "chapter-exam/s/tests/data" => {
            json!({"data":{"pageInfo":{"totalPage":1},"results":[{"chapterName":"第一章"},
            {"workId":4,"title":"色彩三要素测验","actualScore":80,"scoreStr":"80","fullScore":100,"statusStr":"已完成"},
            {"workId":5,"title":"构图原则测验","actualScore":7,"scoreStr":"7","fullScore":10,"statusStr":"已完成"},
            {"workId":6,"title":"暂未公布","actualScore":6,"scoreStr":"*","fullScore":10,"statusStr":"已完成"}]}})
        }
        "exam-stastics/stu-exams" => {
            json!({"totalPage":1,"data":[{"wrId":8,"title":"配色原理期中考试","getScore":40,"totalScore":50,"statusStr":"已批阅"}]})
        }
        _ => return Err(unknown()),
    };
    Ok(stream(reply.to_string()))
}
