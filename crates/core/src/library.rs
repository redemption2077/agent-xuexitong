//! Anonymous public catalog at book.chaoxing.com. The reader, including any
//! access checks, remains on the official site. No book contents are downloaded.
use crate::{
    Core,
    catalog::BookSearch,
    common::*,
    dom,
    net::{AGENT, Http},
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use regex::Regex;
use schemars::JsonSchema;
use scraper::{ElementRef, Html};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::LazyLock};
use url::Url;

mod lectures;
mod shelf;
pub(crate) use lectures::LectureChannel;
pub(crate) use shelf::{BookChange, LoanChange};
#[cfg(test)]
mod tests;

const ROOT: &str = "https://book.chaoxing.com";
const SIZE: usize = 10;
const LAST: usize = 200;
#[derive(Default, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BookField {
    #[default]
    All,
    Name,
    Author,
}
pub(crate) fn first_page() -> usize {
    1
}
fn book_id(s: &str) -> Result<&str> {
    require(
        s.len() == 41
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "INVALID_BOOK",
        "请使用超星读书返回的完整书目编号。",
    )?;
    Ok(s)
}
fn compact(s: &str, max: usize) -> String {
    clean(&s.split_whitespace().collect::<Vec<_>>().join(" "), max)
}
fn text(el: ElementRef<'_>, selector: &'static str, max: usize) -> String {
    el.select(&dom::sel(selector))
        .next()
        .map_or_else(String::new, |n| compact(&dom::text(n), max))
}
fn link(el: ElementRef<'_>) -> Result<(String, String)> {
    let href = dom::attr(el, "href");
    let id = href
        .strip_prefix("/ebook/detail_")
        .and_then(|s| s.strip_suffix(".html"))
        .ok_or_else(unknown)?;
    let title = compact(dom::attr(el, "title"), 220);
    require(!title.is_empty(), "UNKNOWN_PAGE", "缺少完整书名。")?;
    Ok((book_id(id)?.into(), title))
}
fn category_id(s: &str) -> bool {
    (2..=12).contains(&s.len())
        && s.len().is_multiple_of(2)
        && s.bytes().all(|c| c.is_ascii_digit())
}
fn categories(doc: &Html, home: bool) -> Vec<Value> {
    let selector = if home {
        "a.All_text"
    } else {
        ".Categ_left_nav li > a"
    };
    let mut seen = HashSet::new();
    doc.select(&dom::sel(selector))
        .filter_map(|a| {
            let href = dom::attr(a, "href").strip_prefix("/search/keyword_")?;
            let id = href.rsplit_once("/fenleiID_")?.1.split('/').next()?;
            if !category_id(id) || !seen.insert(id) {
                return None;
            }
            let name = a
                .children()
                .filter_map(|n| n.value().as_text())
                .map(|t| t.text.as_ref())
                .collect::<String>();
            let name = compact(&name, 80);
            let count = text(a, "span", 16).parse::<usize>().ok();
            (!name.is_empty()).then(|| json!({"category":id, "name":name,"count":count}))
        })
        .take(64)
        .collect()
}

fn home(doc: &Html) -> Result {
    let mut items = vec![];
    let mut seen = HashSet::new();
    for row in doc.select(&dom::sel(".good_text")).take(24) {
        let (id, title) = link(row.select(&dom::sel("h3 a")).next().ok_or_else(unknown)?)?;
        if seen.insert(id.clone()) {
            items.push(json!({"book_id":id,"title":title,"author":text(row,"p",128),"summary":text(row,"div.text",240)}));
        }
    }
    let categories = categories(doc, true);
    require(
        !categories.is_empty() && !items.is_empty(),
        "UNKNOWN_PAGE",
        "未识别超星读书分类和推荐书目。",
    )?;
    Ok(json!({"source":"超星读书","items":items,"categories":categories}))
}

fn search_path(q: &BookSearch) -> Result<String> {
    let query = q.query.trim();
    require(
        (1..=LAST).contains(&q.page)
            && (!query.is_empty() || !q.category.is_empty())
            && !matches!(query, "." | "..")
            && query == clean(query, 80)
            && !query.chars().any(char::is_control)
            && !query.contains(['/', '\\', '<', '>'])
            && (q.category.is_empty() || category_id(&q.category))
            && (!query.is_empty() || q.field == BookField::All),
        "INVALID_INPUT",
        "请输入书名、作者或选择一个分类。关键词最多 80 字，页码为 1 至 200。",
    )?;
    let keyword = utf8_percent_encode(query, NON_ALPHANUMERIC);
    let field = match q.field {
        BookField::All if query.is_empty() => "01",
        BookField::All => "all",
        BookField::Name => "name",
        BookField::Author => "author",
    };
    if q.page == 1 && q.category.is_empty() && !q.published_first {
        return Ok(format!("/search/{field}/{keyword}/bookList1_.html"));
    }
    let category = if q.category.is_empty() {
        "0"
    } else {
        q.category.as_str()
    };
    let sort = if q.published_first {
        "publishedDate"
    } else {
        ""
    };
    Ok(format!(
        "/search/keyword_{keyword}/fenleiID_{category}/field_{field}/sortName_{sort}/nPage_{}/size_10.html",
        q.page
    ))
}

fn result_row(row: ElementRef<'_>) -> Result {
    let (id, title) = link(
        row.select(&dom::sel(".tit a[title]"))
            .next()
            .ok_or_else(unknown)?,
    )?;
    let author = text(row, "p.name span", 128);
    let meta = text(row, "p.name", 340);
    let mut fields = meta.rsplitn(3, '/').map(str::trim);
    let pages = fields
        .next()
        .and_then(|s| s.strip_suffix('页'))
        .and_then(|n| n.trim().parse::<u32>().ok())
        .filter(|n| *n > 0);
    let published = fields.next().unwrap_or_default();
    let summary = text(row, ".list_right > p.text", 360);
    let prefix = format!("/ebook/read_{id}_");
    let hits: Vec<_> = row
        .select(&dom::sel(".list_right > p.text a"))
        .filter_map(|a| {
            let n = dom::attr(a, "href")
                .strip_prefix(&prefix)?
                .strip_suffix(".html")?
                .parse::<u32>()
                .ok()?;
            (n > 0 && pages.is_none_or(|p| n <= p))
                .then(|| json!({"page":n,"heading":compact(&dom::text(a),100)}))
        })
        .take(8)
        .collect();
    Ok(
        json!({"book_id":id,"title":title,"author":author,"published":published,"pages":pages,"summary":summary,"matches":hits}),
    )
}

fn search(doc: &Html, q: &BookSearch) -> Result {
    let query = q.query.trim();
    let no_results = dom::one(doc, "dl.soty dt");
    if no_results.contains("没有找到与")
        && no_results.contains("相关的图书")
        && dom::one(doc, "dl.soty dt span") == query
        && q.page == 1
        && !query.is_empty()
    {
        // The zero-result page also contains unrelated recommended books.
        return Ok(
            json!({"source":"超星读书","query":query,"page":1,"total":0,"items":[],"categories":[],"next_page":null,"complete":true,"truncated":false}),
        );
    }
    static PAGER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?s)\.pager\(\s*\{\s*totalNum\s*:\s*([0-9]+),\s*pageSize\s*:\s*10,\s*maxPageSize\s*:\s*200,\s*currentPage\s*:\s*([0-9]+),"
    ).unwrap()
    });
    let pages: Vec<_> = doc
        .select(&dom::sel("script:not([src])"))
        .filter_map(|s| {
            let code = s.text().collect::<String>();
            let cap = PAGER.captures(&code)?;
            Some((cap[1].parse::<usize>().ok()?, cap[2].parse::<usize>().ok()?))
        })
        .collect();
    let &[(total, page)] = pages.as_slice() else {
        return Err(unknown());
    };
    let heading = dom::one(doc, ".results dt");
    require(
        page == q.page
            && heading.ends_with(&format!("共获得{total}条结果"))
            && dom::one(doc, ".results dt a") == query,
        "RESULT_CHANGED",
        "返回的关键词或页码与请求不一致。",
    )?;
    let mut items = vec![];
    let mut seen = HashSet::new();
    for row in doc.select(&dom::sel(".box_left > ul.list > li")) {
        let item = result_row(row)?;
        require(
            items.len() < SIZE && seen.insert(string(&item["book_id"])),
            "UNKNOWN_PAGE",
            "书目重复或分页格式改变。",
        )?;
        items.push(item)
    }
    let expected = total.saturating_sub((page - 1) * SIZE).min(SIZE);
    require(
        !items.is_empty() && items.len() == expected,
        "INCOMPLETE",
        "检索返回的书目数与分页信息不符，请重新查询。",
    )?;
    let next = (page < LAST && page * SIZE < total).then_some(page + 1);
    Ok(
        json!({"source":"超星读书","query":query,"category":q.category,"field":q.field,"page":page,
        "items":items,"total":total,"next_page":next,"complete":page==1&&next.is_none(),
        "truncated":total>LAST*SIZE,"categories":categories(doc,false)}),
    )
}

fn detail(doc: &Html, id: &str) -> Result {
    let title = compact(&dom::one(doc, ".box_title h1"), 220);
    let mut record = json!({"book_id":id,"title":title,"source":"超星读书",
        "summary":compact(&dom::one(doc,".partOrAll .abut_top"),1600),"pages":null,"trial":null});
    for row in doc.select(&dom::sel(".bokts_list ul.text01 li")) {
        let raw = dom::text(row);
        let Some((label, value)) = raw.split_once('：') else {
            continue;
        };
        let value = compact(value, 160);
        match label.trim() {
            "作者" => record["author"] = json!(value),
            "出版日期" => record["published"] = json!(value),
            "出版社" => record["publisher"] = json!(value),
            "页数" => {
                record["pages"] = json!(
                    value
                        .trim_end_matches('页')
                        .trim()
                        .parse::<u32>()
                        .ok()
                        .filter(|n| *n > 0)
                )
            }
            "所属分类" => record["category"] = json!(value),
            "ISBN" => record["isbn"] = json!(value),
            _ => {}
        }
    }
    require(
        !title.is_empty() && (record["author"].is_string() || record["publisher"].is_string()),
        "UNKNOWN_PAGE",
        "未识别完整书目。",
    )?;
    for a in doc.select(&dom::sel(".coll_top a.shidu")) {
        let label = compact(&dom::text(a), 40);
        if !label.starts_with("试读")
            && !matches!(
                label.as_str(),
                "阅读" | "在线阅读" | "免费阅读" | "全文阅读"
            )
        {
            continue;
        }
        require(
            dom::attr(a, "href") == format!("/ebook/read_{id}.html") && record["trial"].is_null(),
            "BOOK_CHANGED",
            "阅读入口不唯一或与书目不符。",
        )?;
        let pages = label
            .strip_prefix("试读")
            .and_then(|s| s.strip_suffix('页'))
            .and_then(|s| s.trim().parse::<u32>().ok());
        record["trial"] = json!({"label":label,"pages":pages});
    }
    record["revision"] = json!(fingerprint(&record)?);
    Ok(record)
}

fn reader(doc: &Html, id: &str, title: &str) -> Result<()> {
    let (matched, name) = link(
        doc.select(&dom::sel(".breadMap h1 a"))
            .next()
            .ok_or_else(unknown)?,
    )?;
    let frames = doc
        .select(&dom::sel("#preIfr iframe#ifr"))
        .collect::<Vec<_>>();
    let valid = matches!(frames.as_slice(), [f] if Url::parse(dom::attr(*f,"src")).is_ok_and(|url|
        url.scheme()=="https" && url.host_str()==Some("readsvr.sslibrary.com") && url.port().is_none()
        && url.username().is_empty() && url.password().is_none() && url.path().starts_with("/n/readsvr/book/chaoxing/")));
    require(
        matched == id && name == title && valid,
        "READER_UNAVAILABLE",
        "无法核实该书的官方阅读器，请在超星读书确认当前权限。",
    )
}

impl Core {
    fn anonymous_http(&self) -> Result<Http> {
        Http::new(&[], AGENT, self.wire()?)
    }
    fn public_book_page(&self, path: &str) -> Result<Html> {
        let response = self
            .anonymous_http()?
            .public_get(&format!("{ROOT}{path}"))?;
        let doc = Html::parse_document(response.text()?);
        let title = dom::one(&doc, "title");
        require(
            !["安全验证", "访问验证", "验证码", "用户登录", "超星登录"]
                .iter()
                .any(|s| title.contains(s))
                && doc
                    .select(&dom::sel("input[type=password]"))
                    .next()
                    .is_none(),
            "VERIFICATION",
            "请在官方站点核对当前访问要求。",
        )?;
        Ok(doc)
    }
    pub(crate) fn library_catalog(&self) -> Result {
        home(&self.public_book_page("/")?)
    }
    pub(crate) fn book_search(&self, q: BookSearch) -> Result {
        search(&self.public_book_page(&search_path(&q)?)?, &q)
    }
    pub(crate) fn book_detail(&self, id: &str) -> Result {
        let path = format!("/ebook/detail_{}.html", book_id(id)?);
        detail(&self.public_book_page(&path)?, id)
    }
    fn current_book(&self, id: &str, revision: &str) -> Result {
        let info = self.book_detail(id)?;
        require(
            info["revision"] == revision,
            "STALE",
            "书目或阅读权限已变，请重新打开详情。",
        )?;
        Ok(info)
    }
    pub(crate) fn book_trial(&self, id: &str, revision: &str) -> Result {
        let info = self.current_book(id, revision)?;
        require(
            info["trial"].is_object(),
            "NO_TRIAL",
            "该书当前没有可识别的公开阅读入口。",
        )?;
        let path = format!("/ebook/read_{id}.html");
        reader(&self.public_book_page(&path)?, id, &string(&info["title"]))?;
        // Only the public, canonical landing page may leave this module, never the internal frame.
        Ok(
            json!({"book_id":id,"title":info["title"],"trial":info["trial"],"demo":self.is_demo(),
            "reader_link":(!self.is_demo()).then(||format!("{ROOT}{path}")),
            "message":"已核对阅读入口，可读页数和访问权限以超星阅读器为准。未记录阅读进度。"}),
        )
    }
}
