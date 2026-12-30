//! Small fictional catalog. Serve the same HTML boundaries as the anonymous book site.
use super::*;
use html_escape::encode_text;
use percent_encoding::percent_decode_str;
const TITLES: &[(&str, &str, &str)] = &[
    ("色彩与光影", "周宁", "10"),
    ("海报的色彩语言", "许天", "10"),
    ("色彩写生笔记", "周宁", "10"),
    ("生活中的色彩对比", "孟桥", "10"),
    ("建筑色彩观察", "苏海", "10"),
    ("色彩与版式", "陶然", "10"),
    ("水彩的色彩层次", "林希", "10"),
    ("色彩构成手册", "陶然", "10"),
    ("传统色彩入门", "贺南", "10"),
    ("摄影色彩实践", "夏言", "10"),
    ("插画色彩实验", "苏海", "10"),
    ("色彩心理小课", "陆雨", "10"),
    ("湖畔短篇集", "罗森", "09"),
    ("微积分练习册", "薛飞", "13"),
];
fn id(i: usize) -> String {
    format!("8{:040x}", i + 1)
}
fn anchor(i: usize) -> String {
    let title = TITLES[i].0;
    format!(
        r#"<a title="{title}" href="/ebook/detail_{}.html">{title}</a>"#,
        id(i)
    )
}
fn summary(i: usize) -> &'static str {
    [
        "从清晨的窗边到傍晚的街道，观察一天里光与影的冷暖变化。",
        "用不同的底色和标题配色，比较一张海报的视觉重心。",
        "在画室和户外记录色温、明度和颜料的搭配。",
        "从蔬果、餐具与织物中寻找互补色和邻近色。",
        "用墙面、屋顶与天空的关系分析城市街景。",
        "从一本小册子的版心、插图与页眉认识配色层次。",
        "通过晕染、叠色和留白练习描绘水面的反光。",
        "用色卡记录明度、纯度和色相的渐变。",
        "比较矿物、植物与陶瓷釉料中的常见颜色。",
        "比较不同白平衡和光源下的同一幅静物。",
        "为相同的故事绘制晴天、雨夜与黄昏三个场景。",
        "从环境和文化背景理解人对色彩的不同感受。",
        "十二个短篇讲述小镇图书馆与湖边居民的故事。",
        "从切线斜率出发，练习函数变化率和面积计算。",
    ][i]
}
fn nav() -> String {
    [("10","艺术"),("09","文学"),("13","数理科学")].iter().map(|(code,name)|
        format!(r#"<li><a class="All_text" href="/search/keyword_/fenleiID_{code}/field_01/sortName_/nPage_1/size_10.html">{name}</a></li>"#)
    ).collect()
}
fn search(path: &str) -> Result<String> {
    let parts = path.split('/').collect::<Vec<_>>();
    let (key, category, field, page, sort) = match parts.as_slice() {
        ["", "search", field, key, "bookList1_.html"] => (*key, "0", *field, 1, false),
        ["", "search", key, cat, field, sort, p, "size_10.html"] => (
            key.strip_prefix("keyword_").ok_or_else(bad)?,
            cat.strip_prefix("fenleiID_").ok_or_else(bad)?,
            field.strip_prefix("field_").ok_or_else(bad)?,
            p.strip_prefix("nPage_")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|i| (1..=200).contains(i))
                .ok_or_else(bad)?,
            *sort == "sortName_publishedDate",
        ),
        _ => return Err(bad()),
    };
    let keyword = percent_decode_str(key).decode_utf8().map_err(|_| bad())?;
    let mut found: Vec<_> = TITLES
        .iter()
        .enumerate()
        .filter_map(|(i, (t, a, c))| {
            let matches = match field {
                "name" => t.contains(&*keyword),
                "author" => a.contains(&*keyword),
                _ => t.contains(&*keyword) || a.contains(&*keyword),
            };
            (matches && (category == "0" || *c == category)).then_some(i)
        })
        .collect();
    let keyword = encode_text(&keyword);
    let total = found.len();
    if total == 0 {
        return Ok(format!(
            r#"<dl class="soty"><dt>很抱歉，没有找到与“<span>{keyword}</span>”相关的图书</dt></dl>"#
        ));
    }
    if sort {
        found.reverse();
    }
    let rows=found.into_iter().skip((page-1)*10).take(10).map(|i|{
        let author=TITLES[i].1;
        format!(r#"<li><div class="list_right"><div class="tit">{}</div><p class="name"><span>{author}</span> / {} / 180页</p><p class="text">{}</p><p class="text"><a href="/ebook/read_{}_3.html">第一章</a></p></div></li>"#,anchor(i),2011+i,summary(i),id(i))
    }).collect::<String>();
    Ok(format!(
        r#"<div class="box_left"><div class="results"><dl><dt>在读书中搜索"<a>{keyword}</a>"，共获得{total}条结果</dt></dl></div><ul class="list">{rows}</ul></div>
        <div class="Categ_left_nav"><ul>{}</ul></div><script>pager.pager({{totalNum:{total},pageSize:10,maxPageSize:200,currentPage:{page},}})</script>"#,
        nav()
    ))
}
pub(super) fn exchange(req: &Request) -> Result<Stream> {
    require(
        req.method() == "GET"
            && req.url().query().is_none()
            && !req.headers().contains_key("Cookie")
            && !req.headers().contains_key("Authorization"),
        "BAD_REQUEST",
        "公开书目请求不应携带凭据。",
    )?;
    let path = req.url().path();
    if path == "/" {
        let items=(0..6).map(|i|format!(r#"<div class="good_text"><h3>{}</h3><p>{}</p><div class="text">{}</div></div>"#,anchor(i),TITLES[i].1,summary(i))).collect::<String>();
        return Ok(stream(format!("<ul>{}</ul>{items}", nav())));
    }
    if path.starts_with("/search/") {
        return Ok(stream(search(path)?));
    }
    for (i, (title, author, _)) in TITLES.iter().enumerate() {
        let key = id(i);
        if path == format!("/ebook/detail_{key}.html") {
            let trial = if i == 1 {
                String::new()
            } else {
                format!(r#"<a class="shidu" href="/ebook/read_{key}.html">试读8页</a>"#)
            };
            return Ok(stream(format!(
                r#"<div class="box_title"><h1>{title}</h1></div>
                <div class="bokts_list"><ul class="text01"><li><span>作者：</span>{author}</li><li><span>出版社：</span>示例出版社</li>
                <li><span>出版日期：</span>{}</li><li><span>页数：</span>180</li></ul></div>
                <div class="coll_top">{trial}</div><div class="partOrAll"><div class="abut_top">{}</div></div>"#,
                2011 + i,
                summary(i)
            )));
        }
        if i != 1 && path == format!("/ebook/read_{key}.html") {
            return Ok(stream(format!(
                r#"<div class="breadMap"><h1>{}</h1></div><div id="preIfr"><iframe id="ifr" src="https://readsvr.sslibrary.com/n/readsvr/book/chaoxing/example/demo.shtml?temp=never-return-reader-frame"></iframe></div>"#,
                anchor(i)
            )));
        }
    }
    Err(err("NOT_FOUND", "演示目录中没有该书。"))
}

pub(super) fn lectures(req: &Request) -> Result<Stream> {
    require(
        req.method() == "GET"
            && !req.headers().contains_key("Cookie")
            && !req.headers().contains_key("Referer")
            && !req.headers().contains_key("Authorization"),
        "BAD_REQUEST",
        "讲座请求不能携带凭据。",
    )?;
    let card = "a".repeat(32);
    let title = "从光影看色彩的冷暖";
    let speaker = json!([{"tname":"周宁","tduty":"示例学院 · 美术系"}]);
    let intro = "通过清晨和傍晚的两幅习作，比较光源与环境色对画面的影响。";
    let data = match req.url().path() {
        "/data/home/pastLectures" => json!({"pastLectureList":[
            {"sid":3000000001_i64,"rsname":title,"scard":card,"free":1,"intro":intro,"teachers":speaker,"releaseDate":"2026-09-03","videoNum":1},
            {"sid":3000000002_i64,"rsname":"古典诗词中的季节","scard":card,"free":0,"teachers":[{"tname":"陆然"}],"videoNum":2}]}),
        "/data/home/recommend/classics" => {
            json!({"classicsSeriesList":[{"sid":3000000003_i64,"sname":"《诗经》中的草木","free":0,"teachers":[{"tname":"孟莹"}],"intro":"从草木意象进入古典诗歌的世界。"}]})
        }
        "/data/home/recommend/module" => {
            json!({"recommendSeriesList":[{"sid":3000000004_i64,"rsname":"材料的第二次生命","free":0,"teachers":[{"tname":"许夏"}]}]})
        }
        "/data/home/capsules" => {
            json!({"capsuleList":[{"sid":3000000005_i64,"rsname":"天空为什么是蓝色的","free":0,"teachers":[{"tname":"宋晨"}],"videoNum":1}]})
        }
        "/data/home/microMajor" => {
            json!({"microMajors":[{"mid":10,"mtitle":"走进建筑与艺术","mintro":"从街道、建筑和公共空间认识我们的城市。","videoNum":6,"free":0}]})
        }
        "/pc/video/play"
            if req.url().query() == Some(format!("sid=3000000001&d={card}").as_str()) =>
        {
            let video = json!({"sid":3000000001_i64,"vname":title,"vintro":intro,"scard":card,"free":1,"keywords":"写生、色彩","runtime":"29 分钟","objectid":"forbidden-internal-media-id"});
            return Ok(stream(format!(
                "<html><script>const page={{\nvideoInfo: {video},\n}};</script></html>"
            )));
        }
        _ => return Err(bad()),
    };
    Ok(stream(json!({"success":true,"data":data}).to_string()))
}
