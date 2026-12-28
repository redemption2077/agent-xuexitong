//! Read paths are not allowed to follow an assignment link into a timed attempt.
use crate::{
    auth::Client,
    catalog::View,
    common::*,
    courses::Course,
    dom::{self, attr, sel, text},
    net::*,
    schedule::china,
};
use chrono::{Datelike, NaiveDate, NaiveDateTime, Utc};
use percent_encoding::percent_decode_str;
use regex::Regex;
use scraper::Html;
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::LazyLock};
use url::Url;

#[derive(Serialize, Debug)]
pub(crate) struct Work {
    pub work_id: String,
    pub title: String,
    pub status: String,
    #[serde(skip)]
    pub url: Url,
}
impl Work {
    pub fn finished(&self) -> bool {
        matches!(
            self.status.as_str(),
            "已提交" | "已完成" | "待批阅" | "已批阅" | "已批改" | "待批改" | "已交"
        )
    }
    pub fn active(&self) -> bool {
        matches!(
            self.status.as_str(),
            "待提交"
                | "未提交"
                | "未完成"
                | "进行中"
                | "未交"
                | "待完成"
                | "待做"
                | "已打回"
                | "打回重做"
                | "待重做"
                | "未做"
        )
    }
}
fn check_url(link: &Url, c: &Course, expected: &str) -> Result<()> {
    static PATH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^/(?:mooc-ans/)?mooc2/work/(?:task|preview|view|dowork)$").unwrap()
    });
    require(
        link.host_str() == Some("mooc1.chaoxing.com") && PATH.is_match(link.path()),
        "BAD_WORK_LINK",
        "作业链接不属于已知的作业入口。",
    )?;
    for (key, want) in [
        ("courseid", c.id.as_str()),
        ("classid", &c.class),
        ("clazzid", &c.class),
        ("workid", expected),
    ] {
        let v = dom::param(link, key)?;
        require(
            v.as_deref().is_none_or(|s| s == want) && (key != "workid" || v.is_some()),
            "TARGET_CHANGED",
            "作业链接与课程或班级不匹配。",
        )?;
    }
    Ok(())
}
struct Page {
    items: Vec<Work>,
    count: Option<usize>,
    pages: usize,
}
fn parse_page(raw: &str, c: &Course) -> Result<Page> {
    static PAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bpageNum\s*:\s*(\d+)").unwrap());
    static COUNT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<span>\s*\d+\s*/\s*(\d+)\s*</span>\s*</div>\s*</div>").unwrap()
    });
    require(
        !raw.contains("没有此页面访问权限"),
        "ACCESS_DENIED",
        "无法访问该课程作业。",
    )?;
    let doc = Html::parse_document(raw);
    let count = COUNT.captures(raw).and_then(|c| c[1].parse().ok());
    let pages = doc
        .select(&sel("script"))
        .find_map(|s| {
            PAGE.captures(&s.inner_html())
                .and_then(|c| c[1].parse::<usize>().ok())
        })
        .unwrap_or(1)
        .max(1);
    require(pages <= 50, "PAGE_LIMIT", "课程作业页数过多。")?;
    let mut items = vec![];
    for task in doc.select(&sel("li[data][onclick*='goTask']")) {
        let href = attr(task, "data");
        let decoded;
        let lower = href.to_ascii_lowercase();
        let href = if lower.starts_with("https%3a") || lower.starts_with("%2f") {
            decoded = percent_decode_str(href)
                .decode_utf8()
                .map_err(|_| unknown())?;
            decoded.as_ref()
        } else {
            href
        };
        let url = join(MOOC, href, false)?;
        if url.path().ends_with("/work/eval-list") {
            continue;
        }
        let work_id = dom::param(&url, "workid")?
            .filter(|s| is_id(s))
            .ok_or_else(unknown)?;
        check_url(&url, c, &work_id)?;
        let title = task
            .select(&sel("p.overHidden2.fl"))
            .next()
            .map(text)
            .filter(|s| !s.is_empty())
            .ok_or_else(unknown)?;
        let status = task
            .select(&sel("p.status.fl"))
            .next()
            .map(text)
            .ok_or_else(unknown)?;
        items.push(Work {
            work_id,
            url,
            title,
            status,
        });
    }
    if items.is_empty()
        && count != Some(0)
        && !["暂无作业", "暂无相关作业", "暂无任何作业", "没有作业"]
            .iter()
            .any(|s| raw.contains(s))
    {
        return Err(err("INCOMPLETE_LIST", "作业列表结构异常。"));
    }
    Ok(Page {
        items,
        count,
        pages,
    })
}

pub(crate) fn detail(raw: &str) -> Value {
    static WINDOW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"作答时间\s*[:：]\s*((?:\d{4}-)?\d{1,2}-\d{1,2}\s+\d{1,2}:\d{2})\s*至\s*((?:\d{4}-)?\d{1,2}-\d{1,2}\s+\d{1,2}:\d{2})").unwrap()
    });
    static SCORE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:智能分析|得分|总评|成绩|批阅)\s*[:：]?\s*(\d+(?:\.\d+)?)\s*分").unwrap()
    });
    static SIZE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(题量|满分)\s*[:：]\s*(\d+)").unwrap());
    let body = dom::plain(raw);
    let mut d = json!({"title":null,"question_count":null,"full_score":null,"start_time":null,"deadline":null,"score":null});
    for cap in SIZE.captures_iter(&body) {
        d[if &cap[1] == "题量" {
            "question_count"
        } else {
            "full_score"
        }] = json!(cap[2].parse::<u32>().ok());
    }
    if let Some((left, _)) = body.split_once("题量")
        && let Some((_, title)) = left.rsplit_once("作业详情")
    {
        d["title"] = json!(title.trim());
    }
    if let Some(c) = WINDOW.captures(&body) {
        d["start_time"] = json!(&c[1]);
        d["deadline"] = json!(&c[2]);
    }
    if let Some(c) = SCORE.captures(&body) {
        d["score"] = json!(&c[1]);
    }
    d
}
fn due_time(s: &str, today: NaiveDate) -> (Option<NaiveDateTime>, bool) {
    fn parse(s: &str) -> Option<NaiveDateTime> {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").ok()
    }
    if s.matches('-').count() == 2 {
        return (parse(s), false);
    }
    let year = today.year();
    let d = (year - 1..=year + 1)
        .filter_map(|y| parse(&format!("{y}-{s}")))
        .min_by_key(|d| (d.date() - today).num_days().abs());
    (d, d.is_some())
}
impl Client<'_> {
    pub fn pause(&self, ms: u64) {
        if self.app.fixture.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    }
    pub fn work_list(&self, c: &Course) -> Result<Vec<Work>> {
        let fields = dom::fields(&self.course_page(c)?);
        let work_enc = dom::field(&fields, "workEnc")
            .map_err(|_| err("NO_WORK_ACCESS", "课程没有提供可用的作业入口。"))?;
        let load = |i: usize| -> Result<Page> {
            let t = (now() * 1000).to_string();
            let n = i.to_string();
            let mut args = vec![
                ("courseId", c.id.as_str()),
                ("classId", &c.class),
                ("cpi", &c.cpi),
                ("ut", "s"),
                (
                    "openc",
                    fields.get("openc").map(String::as_str).unwrap_or(""),
                ),
                ("enc", work_enc),
                ("t", &t),
                (
                    "stuenc",
                    fields.get("enc").map(String::as_str).unwrap_or(""),
                ),
                ("isdisplaytable", "2"),
            ];
            if i != 1 {
                args.push(("pageNum", &n));
            }
            let raw = self
                .http
                .get(format!("{MOOC}/mooc2/work/list"))
                .query(&args)
                .text()?;
            parse_page(&raw, c)
        };
        let mut start = load(1)?;
        for i in 2..=start.pages {
            let next = load(i)?;
            require(
                !next.items.is_empty(),
                "INCOMPLETE_LIST",
                "未能读取后续作业页。",
            )?;
            start.items.extend(next.items);
        }
        let mut ids = BTreeSet::new();
        require(
            start.items.iter().all(|r| ids.insert(&r.work_id))
                && start.count.is_none_or(|n| n == start.items.len()),
            "INCOMPLETE_LIST",
            "作业数目或唯一性无法核对。",
        )?;
        Ok(start.items)
    }
    pub fn work(&self, c: &Course, wanted: &str) -> Result<Work> {
        id(wanted)?;
        self.work_list(c)?
            .into_iter()
            .find(|r| r.work_id == wanted)
            .ok_or_else(|| err("WORK_MISSING", "当前课程中未找到指定作业。"))
    }
    pub fn work_page(&self, c: &Course, item: &Work, open: bool) -> Result<Response> {
        let mut target = item.url.clone();
        for _ in 0..4 {
            check_url(&target, c, &item.work_id)?;
            require(
                open || !target.path().ends_with("/dowork"),
                "OPEN_FORM_REQUIRED",
                "只有作答入口，需明确指定 open_form 才会打开。",
            )?;
            let r = self.http.get(target.as_str()).single().send()?;
            if r.status == 200 {
                return Ok(r);
            }
            let next = r
                .headers
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(unknown)?;
            target = join(target.as_str(), next, false)?;
        }
        Err(err("REDIRECT", "作业页面跳转次数过多。"))
    }
    pub fn homework(&self, s: &str, pending: bool) -> Result {
        let c = self.course(s)?;
        let mut rows = self.work_list(&c)?;
        if pending {
            rows.retain(|r| !r.finished());
        }
        Ok(json!({"course":c,"items":rows}))
    }
    pub fn deadlines(&self, selector: &str, offset: usize, limit: usize) -> Result {
        let list = if selector.is_empty() {
            self.scoped()?
        } else {
            vec![self.course(selector)?]
        };
        let mut rows = Vec::new();
        let mut errors = vec![];
        let today = Utc::now().with_timezone(&china()).date_naive();
        for (idx, c) in list.iter().skip(offset).take(limit).enumerate() {
            if idx > 0 {
                self.pause(350);
            }
            let works = match self.work_list(c) {
                Ok(rows) => rows,
                Err(e) if e.fatal() => return Err(e),
                Err(e) => {
                    errors.push(json!({"course":c.key,"reason":e.code}));
                    continue;
                }
            };
            for item in works.into_iter().filter(|r| !r.finished()) {
                let result = if rows.len() >= 40 {
                    Err(err("DETAIL_LIMIT", "本次最多核对 40 份作业的时间。"))
                } else {
                    if !rows.is_empty() {
                        self.pause(250);
                    }
                    self.work_page(c, &item, false)
                        .and_then(|p| Ok(detail(p.text()?)))
                };
                let (due, estimated) = match result {
                    Ok(d) => due_time(&string(&d["deadline"]), today),
                    Err(e) if e.fatal() => return Err(e),
                    Err(e) => {
                        errors.push(json!({"course":c.key,"work_id":item.work_id,"reason":e.code}));
                        (None, false)
                    }
                };
                rows.push(json!({"course":c,"work_id":item.work_id,"title":item.title,"status":item.status,"deadline":due,"year_estimated":estimated}));
            }
        }
        rows.sort_by(|a, b| {
            a["deadline"]
                .as_str()
                .unwrap_or("z")
                .cmp(b["deadline"].as_str().unwrap_or("z"))
        });
        let end = offset.saturating_add(limit);
        Ok(
            json!({"items":rows,"errors":errors,"total_courses":list.len(),"next_offset":(end<list.len()).then_some(end),"complete":errors.is_empty()&&offset==0&&end>=list.len()}),
        )
    }
    pub fn grades(&self, s: &str, offset: usize, limit: usize) -> Result {
        let c = self.course(s)?;
        let items = self
            .work_list(&c)?
            .into_iter()
            .filter(|i| matches!(i.status.as_str(), "已批改" | "已批阅" | "已完成"))
            .collect::<Vec<_>>();
        let mut rows = vec![];
        for item in items.iter().skip(offset).take(limit) {
            if !rows.is_empty() {
                self.pause(250);
            }
            let page = self.work_page(&c, item, false)?;
            let d = detail(page.text()?);
            rows.push(json!({"work_id":item.work_id,"title":item.title,"status":item.status,"score":d["score"],"maximum":d["full_score"]}));
        }
        let end = offset.saturating_add(limit);
        Ok(json!({"items":rows,"next_offset":(end<items.len()).then_some(end)}))
    }
    pub fn brief(&self, offset: usize, limit: usize) -> Result {
        let mut out = json!({"errors":{}});
        for key in ["today", "notices", "homework"] {
            let data = match key {
                "today" => self.schedule(0, View::Today),
                "notices" => self.notices("", true, 5),
                _ => self.deadlines("", offset, limit),
            };
            match data {
                Ok(v) => out[key] = v,
                Err(e) if e.fatal() => return Err(e),
                Err(e) => out["errors"][key] = json!(e.code),
            }
        }
        out["complete"] = json!(out["errors"] == json!({}) && out["homework"]["complete"] == true);
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn work_target_binding() {
        let c = Course {
            key: "1:2".into(),
            id: "1".into(),
            class: "2".into(),
            cpi: "3".into(),
            name: "示例".into(),
            teacher: "".into(),
        };
        let list = r#"<li onclick="goTask(this);" data="/mooc2/work/task?workId=9&amp;classId=2"><p class="overHidden2 fl">作业</p><p class="status fl">未提交</p></li>"#;
        assert!(parse_page(list, &c).unwrap().items[0].active());
        for changed in ["classId=3", "classId=2&classId=2", "classId=2&workid=10"] {
            assert!(parse_page(&list.replace("classId=2", changed), &c).is_err());
        }
        assert!(parse_page("<div>错误</div>", &c).is_err());
        assert!(parse_page("暂无作业", &c).unwrap().items.is_empty());
    }
    #[test]
    fn estimated_year() {
        let d = detail("作业详情 试验 题量: 5 满分: 20 作答时间：12-16 9:00 至 01-02 18:03");
        let (t, estimated) = due_time(
            d["deadline"].as_str().unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 30).unwrap(),
        );
        assert_eq!(t.unwrap().year(), 2027);
        assert!(estimated);
        assert_eq!(d["full_score"], 20);
        assert!(d["score"].is_null());
    }
}
