//! A small synthetic directory. Never read a real catalog or player during a demo.
use super::*;
#[derive(Clone, Copy)]
struct Public {
    id: &'static str,
    title: &'static str,
    teacher: &'static str,
    category: &'static str,
    kind: &'static str,
    topic: &'static str,
    description: &'static str,
}
const COURSES: [Public; 7] = [
    Public {
        id: "61001",
        title: "建筑里的几何",
        teacher: "顾老师",
        category: "7261",
        kind: "1",
        topic: "平面构成",
        description: "从建筑中的对称和比例认识几何原理。",
    },
    Public {
        id: "61003",
        title: "色彩与城市记忆",
        teacher: "陆老师",
        category: "7261",
        kind: "2",
        topic: "街区采色",
        description: "记录一条街道从清晨到傍晚的色彩变化，用色板重建城市记忆。",
    },
    Public {
        id: "61004",
        title: "身边的统计学",
        teacher: "何老师",
        category: "6863",
        kind: "1",
        topic: "抽样和误差",
        description: "从班级调查出发，找出数据分析中容易忽略的误差来源。",
    },
    Public {
        id: "61005",
        title: "从星空认识宇宙",
        teacher: "郑老师",
        category: "6863",
        kind: "3",
        topic: "星座与观测",
        description: "用四季星图认识太阳系和银河系，规划一次夜空观测。",
    },
    Public {
        id: "61006",
        title: "一张海报的诞生",
        teacher: "林老师",
        category: "7261",
        kind: "1",
        topic: "图形与节奏",
        description: "通过校园活动海报，学习如何组织文字、图形与留白。",
    },
    Public {
        id: "61007",
        title: "镜头语言入门",
        teacher: "许老师",
        category: "7261",
        kind: "2",
        topic: "光影与视点",
        description: "从景别和机位入手，观察镜头如何影响叙事。",
    },
    Public {
        id: "61002",
        title: "建筑里的几何 · 第一期",
        teacher: "顾老师",
        category: "7261",
        kind: "1",
        topic: "平面构成",
        description: "第一期开设记录。通过真实建筑中的窗格与铺装认识平面几何。",
    },
];

fn directory(source: &[&Public], page: usize) -> String {
    let mut out = String::new();
    for course in source.iter().skip((page - 1) * 3).take(3) {
        let state = if course.id == "61002" {
            "已结束"
        } else {
            "进行中"
        };
        let learners = course
            .id
            .parse::<usize>()
            .unwrap_or(61000)
            .saturating_sub(61000)
            * 42;
        out.push_str(&format!(r#"<div class="qExpress_padd"><dl class="qExpress_dl"><dt><a href="/detail/{}">{}</a></dt>
            <dd>示例学院 | {}</dd></dl><div class="qExpress_state"><span class="fl">{state}</span>
            <span class="fr">{learners}人已学</span></div></div>"#,course.id,course.title,course.teacher));
    }
    format!(
        r#"{out}<input id="pageNum" value="{page}"><input id="totalPage" value="{}"><input id="totalNum" value="{}">"#,
        source.len().div_ceil(3),
        source.len()
    )
}

pub(super) fn lookup(req: &Request) -> Result<Stream> {
    require(
        req.method() == "GET"
            && ["cookie", "authorization", "referer", "origin"]
                .iter()
                .all(|n| !req.headers().contains_key(*n)),
        "DEMO_ONLY",
        "公开课程请求携带多余的身份信息。",
    )?;
    let key = |name: &str| {
        req.url()
            .query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    };
    let find = |id: &str| {
        COURSES
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| err("DEMO_ONLY", "演示中没有此公开课程。"))
    };
    let reply=match req.url().path(){
        "/mooc/courselist"=>r#"<ul id="courselevel"><li value="1" data-value="C1">本科</li></ul>
            <ul id="coursecategory"><li value="7261" data-value="C1">艺术学</li><li value="6863" data-value="C1">理学</li></ul>"#.to_owned(),
        "/mooc/categorycourselist"=>{
            let page=key("page").parse::<usize>().map_err(|_|bad())?;
            require((1..=5000).contains(&page),"INVALID_INPUT","无效页码。")?;
            let source=COURSES.iter().filter(|c|
                (matches!(key("categoryid").as_str(),"0"|"1") || key("categoryid")==c.category)
                  && (key("coursetype")=="0" || key("coursetype")==c.kind)).collect::<Vec<_>>();
            directory(&source,page)
        }
        "/searchapi/sarchresult"|"/searchapi/sarchinput"=>{
            let query=key("searchword");
            let input=html_escape::encode_text(&query);
            let mut hits=COURSES.iter().filter(|c|[c.title,c.teacher,"示例学院"].iter().any(|v|v.contains(query.as_str()))).map(|c|
                format!(r#"<div class="resultList_item"><h2 class="resultList_title"><a href="/detail/{}">{}</a></h2>
                    <ul class="resultList_ul"><li>学校<span class="resultList_blue">示例学院</span></li>
                    <li>教师团队<span class="resultList_blue">{}</span></li></ul></div>"#,c.id,c.title,c.teacher)).collect::<String>();
            if !hits.is_empty(){hits.push_str(r#"<input id="totalPage" value="1">"#);}
            format!(r#"<span id="world">{input}</span><div id="searchresult">{hits}</div><script>var paging={{pageNum: 0}};</script>"#)
        }
        "/frontend/englishsearch"=>{
            let found="art geometry in architecture".contains(&key("key").to_lowercase());
            let rows=if found{json!([{"courseId":"61001","englishCourse":{"name":"Geometry in Architecture","schoolname":"Demo College","categoryName":"Art"},"course":{"teacherName":"Gu"}}])}else{json!([])};
            json!({"status":true,"total":usize::from(found),"page":1,"pageSize":12,"data":rows}).to_string()
        }
        "/api/front/course/getCoursesByCla"=>r#"<ul><li courseid="62003"><p class="title"><a>艺术与生活</a></p>
            <p class="text">示例学院 陈老师</p></li></ul><script>const page={curPage:'1',pageSize:'12',total:'1',countPages:'1'}</script>"#.to_string(),
        "/detail/61001"=>enrollment::PUBLIC_DEMO.to_owned(),
        "/detail/61002"=>r#"<input id="courseId" value="61002"><input id="courseEnc" value="demo-token">
            <h2 class="mgCard_h2">建筑里的几何</h2><dl class="mgCard_deta"><dd class="teacher">主讲教师：顾老师</dd><dd>起止日期：2026-03-01至2026-06-30</dd></dl>
            <span class="mgCard_state"><a class="current">已结束</a></span><span class="mgCard_dijiqi_name">第1期</span>"#.to_owned(),
        "/detail/introduce"|"/detail/knowledge-catalog"=>{
            let c=find(&key("courseId"))?;
            require(key("enc")=="demo-token","BAD_FORM","公开课程编号未匹配。")?;
            if req.url().path().ends_with("introduce"){
                format!(r#"<div class="xyzh_courseintr_item"><h2 class="xyzh_courseintr_title">课程介绍</h2>
                <div class="xyzh_courseintr_cont">{}</div></div>"#,c.description)
            }else{
                let section=if matches!(c.id,"61001"|"61002"){"对称与秩序"}else{"基础概念"};
                format!(r#"<div class="mkCata_item"><h2 class="mkCata_name">{}</h2>
                <ul class="mkCata_list"><li><span>1.1 {section}</span></li><li><span>1.2 案例分析</span></li></ul></div>"#,c.topic)
            }
        }
        path=>{
            let c=find(path.strip_prefix("/detail/").ok_or_else(bad)?)?;
            format!(r#"<input id="courseId" value="{}"><input id="courseEnc" value="demo-token">
            <h2 class="mgCard_h2">{}</h2><dl class="mgCard_deta"><dd class="teacher">主讲教师：{}</dd>
            <dd>起止日期：2026-09-01至2027-01-20</dd></dl>
            <span class="mgCard_state"><a class="current">进行中</a></span>"#,c.id,c.title,c.teacher)
        }
    };
    Ok(stream(reply))
}
