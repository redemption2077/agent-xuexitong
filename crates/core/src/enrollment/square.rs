//! Public catalogs never use the learner's cookies. Course metadata is intentionally
//! separate from enrollment, teaching roles, student discussions and private course pages.
mod detail;
#[cfg(test)]
mod tests;

use super::{
    short,
    trailer::{SITE, public_course_id},
};
use crate::{
    Core,
    catalog::CourseSquare,
    common::*,
    dom::{self, attr, sel, text},
};
use regex::Regex;
use schemars::JsonSchema;
use scraper::{ElementRef, Html};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::LazyLock};
use url::Url;
const ELECTIVE: &str = "https://xxk.chaoxing.com";
const PAGE_SIZE: usize = 12;

#[derive(Deserialize, Serialize, JsonSchema, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Provider {
    #[default]
    Xueyin,
    Elective,
    English,
}
#[derive(Deserialize, Serialize, JsonSchema, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum CourseKind {
    #[default]
    All,
    Mooc,
    National,
    Provincial,
}
pub(crate) fn first_page() -> usize {
    1
}

fn malformed() -> Problem {
    err(
        "PUBLIC_CATALOG_CHANGED",
        "未识别公开课程目录，不能据此判断没有课程。",
    )
}
fn visible(el: ElementRef<'_>, selector: &'static str, limit: usize) -> String {
    el.select(&sel(selector))
        .next()
        .map(|v| short(&text(v), limit))
        .unwrap_or_default()
}
fn count(doc: &Html, selector: &'static str) -> Option<usize> {
    let selector = sel(selector);
    let mut inputs = doc.select(&selector);
    let v = attr(inputs.next()?, "value").parse().ok()?;
    inputs.next().is_none().then_some(v)
}
fn listing_url(q: &CourseSquare) -> Result<Url> {
    let page = q.page.to_string();
    let size = PAGE_SIZE.to_string();
    let query = q.query.trim();
    require(
        (1..=5000).contains(&q.page)
            && query == clean(query, 64)
            && !q.query.chars().any(char::is_control)
            && !query.contains("://"),
        "INVALID_INPUT",
        "请输入 64 个字符以内的公开课程关键词，勿填写链接或登录信息。",
    )?;
    let category = if q.category_id.is_empty() {
        "0"
    } else {
        &q.category_id
    };
    require(
        is_id(category) && category.len() <= 9,
        "INVALID_INPUT",
        "请选择 course_categories 提供的分类编号。",
    )?;
    if q.source != Provider::Xueyin || !query.is_empty() {
        require(
            category == "0" && q.kind == CourseKind::All,
            "INVALID_INPUT",
            "关键词检索与学银分类浏览分开使用。",
        )?;
    }
    let url = match q.source {
        Provider::Xueyin if query.is_empty() => {
            let kind = match q.kind {
                CourseKind::All => "0",
                CourseKind::Mooc => "1",
                CourseKind::National => "2",
                CourseKind::Provincial => "3",
            };
            Url::parse_with_params(
                &format!("{SITE}/mooc/categorycourselist"),
                [
                    ("categoryid", category),
                    ("coursetype", kind),
                    ("page", &page),
                    ("pagesize", &size),
                ],
            )
        }
        Provider::Xueyin => {
            let mut params = vec![("searchword", query), ("searchLang", "zh-CN")];
            let path = if q.page == 1 {
                "sarchresult"
            } else {
                params.push(("page", &page));
                "sarchinput"
            };
            Url::parse_with_params(&format!("{SITE}/searchapi/{path}"), params)
        }
        Provider::Elective => Url::parse_with_params(
            &format!("{ELECTIVE}/api/front/course/getCoursesByCla"),
            [
                ("id", "0"),
                ("keyword", query),
                ("curPage", &page),
                ("pageSize", &size),
            ],
        ),
        Provider::English => {
            require(
                !query.is_empty(),
                "INVALID_INPUT",
                "英文课程检索需要关键词。",
            )?;
            Url::parse_with_params(
                &format!("{SITE}/frontend/englishsearch"),
                [("key", query), ("page", &page), ("pageSize", &size)],
            )
        }
    };
    url.map_err(|_| bad())
}

struct Page {
    rows: Vec<Value>,
    pages: usize,
    total: Option<usize>,
}
impl Page {
    fn show(self, q: &CourseSquare) -> Result {
        let mut ids = BTreeSet::new();
        require(
            self.rows.len() <= 60
                && self.rows.iter().all(|row| {
                    let item = first(row, &["course_id", "elective_id"]);
                    is_id(&item)
                        && item != "0"
                        && !string(&row["name"]).is_empty()
                        && ids.insert(item)
                }),
            "PUBLIC_CATALOG_CHANGED",
            "课程编号、名称或翻页数据不完整。",
        )?;
        require(
            !self.rows.is_empty() || self.pages == 0 || q.page > self.pages,
            "PUBLIC_CATALOG_CHANGED",
            "本页未返回可识别的公开课程。",
        )?;
        let next = (q.page < self.pages && q.page < 5000).then_some(q.page + 1);
        Ok(
            json!({"source":q.source,"page":q.page,"total_pages":self.pages,"total":self.total,"next_page":next,"items":self.rows,"anonymous":true}),
        )
    }
}

fn parse_xueyin(html: &str, q: &CourseSquare) -> Result<Page> {
    let doc = Html::parse_document(html);
    let query = q.query.trim();
    let browse = query.is_empty();
    let mut rows = Vec::new();
    let selector = if browse {
        ".qExpress_padd"
    } else {
        ".resultList_item"
    };
    for item in doc.select(&sel(selector)).take(61) {
        let target = if browse {
            ".qExpress_dl dt a[href]"
        } else {
            ".resultList_title a[href]"
        };
        let link = item.select(&sel(target)).next().ok_or_else(malformed)?;
        let id = attr(link, "href")
            .strip_prefix("/detail/")
            .ok_or_else(malformed)?;
        let id = public_course_id(id).map_err(|_| malformed())?;
        let mut row = json!({"course_id":id,"name":short(&text(link),150),
            "status":visible(item,".xymogao_jindu,.qExpress_state .fl",28),
            "smart_course":item.select(&sel(".xyzh_wisdom_course_tag")).next().is_some()});
        if browse {
            let meta = visible(item, ".qExpress_dl dd", 260);
            if let Some((school, teacher)) = meta.split_once('|') {
                row["school"] = json!(school.trim());
                row["teacher"] = json!(teacher.trim());
            } else {
                row["school"] = json!(meta);
            }
            row["learners_label"] = json!(visible(item, ".qExpress_state .fr", 48));
        } else {
            for line in item.select(&sel(".resultList_ul li")) {
                let label = text(line);
                let value = visible(line, ".resultList_blue", 200);
                for (prefix, field) in [
                    ("课程层次", "level"),
                    ("学校", "school"),
                    ("教师团队", "teacher"),
                ] {
                    if label.starts_with(prefix) {
                        row[field] = json!(value);
                    }
                }
            }
        }
        rows.push(row);
    }
    if !browse && q.page == 1 {
        require(
            dom::one(&doc, "#world") == query && doc.select(&sel("#searchresult")).next().is_some(),
            "PUBLIC_CATALOG_CHANGED",
            "搜索结果没有回显本次关键词。",
        )?;
        if rows.is_empty()
            && doc
                .select(&sel("#searchresult"))
                .next()
                .is_some_and(|el| text(el).trim().is_empty())
            && html.contains("pageNum: 0")
        {
            return Ok(Page {
                rows,
                pages: 0,
                total: Some(0),
            });
        }
    }
    let pages = count(&doc, "input#totalPage").ok_or_else(malformed)?;
    let total = count(&doc, "input#totalNum");
    if browse {
        require(
            count(&doc, "input#pageNum") == Some(q.page),
            "PUBLIC_CATALOG_CHANGED",
            "返回的目录页码不一致。",
        )?;
    }
    Ok(Page { rows, pages, total })
}

fn parse_elective(html: &str, page: usize) -> Result<Page> {
    static PAGING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"curPage\s*:\s*['"]?(\d+)['"]?[^}]{0,120}?\btotal\s*:\s*['"]?(\d+)['"]?[^}]{0,120}?countPages\s*:\s*['"]?(\d+)"#
    ).unwrap()
    });
    let doc = Html::parse_document(html);
    let mut rows = Vec::new();
    for item in doc.select(&sel("li[courseid]")).take(61) {
        let id = attr(item, "courseid");
        let name = visible(item, "p.title a", 160);
        let provider = visible(item, "p.text", 180);
        rows.push(json!({"elective_id":id,"name":name,"provider":provider,
            "credit_label":visible(item,".score span",30).trim_start_matches("学分:").trim()}));
    }
    if rows.is_empty() && dom::plain(html).contains("课程更新中") {
        return Err(err(
            "CATALOG_UNAVAILABLE",
            "平台提示课程更新中，暂未返回匹配的选修课。",
        ));
    }
    let fields = PAGING.captures(html).ok_or_else(malformed)?;
    require(
        fields[1].parse::<usize>().ok() == Some(page),
        "PUBLIC_CATALOG_CHANGED",
        "选修课返回了不同页码。",
    )?;
    Ok(Page {
        rows,
        total: fields[2].parse().ok(),
        pages: fields[3].parse().map_err(|_| malformed())?,
    })
}

fn parse_english(data: &Value, page: usize) -> Result<Page> {
    require(
        data["status"] == true
            && data["page"].as_u64() == Some(page as u64)
            && data["pageSize"].as_u64() == Some(PAGE_SIZE as u64),
        "PUBLIC_CATALOG_CHANGED",
        "未取得英文课程检索结果。",
    )?;
    let total = data["total"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(malformed)?;
    let mut rows = Vec::new();
    for item in data["data"]
        .as_array()
        .ok_or_else(malformed)?
        .iter()
        .take(61)
    {
        let english = &item["englishCourse"];
        let base = &item["course"];
        let field = |key: &str, other: &str| {
            let value = string(&english[key]);
            if value.is_empty() {
                short(&string(&base[other]), 160)
            } else {
                short(&value, 160)
            }
        };
        rows.push(json!({"course_id":string(&item["courseId"]),"name":field("name","courseName"),
            "school":field("schoolname","schoolName"),"teacher":short(&string(&base["teacherName"]),150),
            "category":short(&string(&english["categoryName"]),96)}));
    }
    Ok(Page {
        rows,
        total: Some(total),
        pages: total.div_ceil(PAGE_SIZE),
    })
}

fn categories(html: &str) -> Result {
    let doc = Html::parse_document(html);
    let list = |selector| {
        doc.select(&sel(selector))
            .filter_map(|node| {
                let id = attr(node, "value");
                let name = short(&text(node), 60);
                (is_id(id) && id != "0" && !name.is_empty())
                    .then(|| json!({"id":id,"name":name,"level":attr(node,"data-value")}))
            })
            .collect::<Vec<_>>()
    };
    let levels = list("#courselevel li[value]");
    let categories = list("#coursecategory li[value]");
    require(
        !levels.is_empty() && !categories.is_empty(),
        "PUBLIC_CATALOG_CHANGED",
        "未识别学银课程分类。",
    )?;
    Ok(json!({"levels":levels,"categories":categories,"anonymous":true}))
}

impl Core {
    pub(crate) fn course_categories(&self) -> Result {
        let http = self.public_course_http()?;
        let response = http.public_get(&format!("{SITE}/mooc/courselist"))?;
        categories(response.text()?)
    }

    pub(crate) fn course_square(&self, q: CourseSquare) -> Result {
        let url = listing_url(&q)?;
        let http = self.public_course_http()?;
        let response = http.public_get(url.as_str())?;
        let result = match q.source {
            Provider::Xueyin => parse_xueyin(response.text()?, &q)?,
            Provider::English => parse_english(&response.json()?, q.page)?,
            Provider::Elective => parse_elective(response.text()?, q.page)?,
        };
        result.show(&q)
    }
}
