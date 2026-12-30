//! Desktop list. Do not use positions until the table variant is known.
//! The phone task list and the desktop exam-code list have different contracts.
use super::*;
use crate::{
    dom::{attr, param, sel, text},
    forms::visible,
    net,
    schedule::{iso, parse_time},
};
use regex::Regex;
use scraper::{ElementRef, Html};
use std::sync::LazyLock;

const COLUMNS: [&str; 10] = [
    "编号",
    "考试名称",
    "考试时间",
    "考试时长（分钟）",
    "考试倒计时",
    "考试状态",
    "作答状态",
    "分数",
    "考试方式",
    "操作",
];

/// The live desktop list marks the visually displayed *row* as aria-hidden
/// and puts the accessible text on its cells. Never relax cell-level hiding.
fn list_row(e: ElementRef<'_>) -> bool {
    e.value().name() == "tr"
        && e.value().classes().any(|s| s == "dataTr")
        && attr(e, "tabindex") == "-1"
}
fn shown(e: ElementRef<'_>) -> bool {
    std::iter::once(e)
        .chain(e.ancestors().filter_map(ElementRef::wrap))
        .all(|n| {
            !visible::concealed_except_aria(n)
                && (attr(n, "aria-hidden") != "true" || list_row(n))
                && !n.value().classes().any(|s| s == "visually-hidden")
        })
}
fn contents(e: ElementRef<'_>) -> String {
    if !shown(e) {
        return String::new();
    }
    e.descendants()
        .filter_map(|n| {
            let t = n.value().as_text()?;
            n.ancestors()
                .filter_map(ElementRef::wrap)
                .take_while(|el| *el != e)
                .all(|el| {
                    !visible::concealed(el) && !el.value().classes().any(|s| s == "visually-hidden")
                })
                .then_some(t.text.trim())
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
fn cells(row: ElementRef<'_>) -> Vec<ElementRef<'_>> {
    row.children()
        .filter_map(ElementRef::wrap)
        .filter(|c| c.value().name() == "td")
        .collect()
}
fn countdown(row: ElementRef<'_>, len: usize) -> Option<bool> {
    let table = row
        .ancestors()
        .filter_map(ElementRef::wrap)
        .find(|t| t.value().name() == "table")?;
    let headers: Vec<String> = table
        .select(&sel("th"))
        .map(|t| text(t).split_whitespace().collect())
        .collect();
    if headers.is_empty() {
        return (8..=9).contains(&len).then_some(false);
    }
    if headers.len() != len {
        return None;
    }
    let present = len == COLUMNS.len();
    let expected = COLUMNS
        .into_iter()
        .filter(|k| present || *k != "考试倒计时")
        .take(len);
    ((8..=10).contains(&len) && headers.iter().map(String::as_str).eq(expected)).then_some(present)
}

fn official(path: &str) -> Option<url::Url> {
    let u = net::join(LIST, path, false).ok()?;
    (matches!(
        u.host_str(),
        Some("mooc1-api.chaoxing.com" | "mooc1.chaoxing.com")
    ) && u.path().starts_with("/exam-ans/"))
    .then_some(u)
}

fn identifier(u: &url::Url, k: &str) -> Option<String> {
    param(u, k).ok()?
}
fn numeric(u: &url::Url, k: &str) -> Option<String> {
    identifier(u, k).filter(|s| is_id(s) && !s.bytes().all(|n| n == b'0'))
}
#[derive(Eq, PartialEq)]
struct Target {
    course: String,
    exam: String,
    review: bool,
    enabled: bool,
}
/// Parse the fixed go(url, stopExam) form as data. Never execute an onclick,
/// follow its refer link or expose it to the caller.
fn destination(el: ElementRef<'_>) -> Option<Target> {
    static GO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"^go\(\s*'([^'\\\s]+)'\s*,\s*'([01])'\s*\)\s*;?$"#).unwrap());
    let onclick = attr(el, "onclick").trim();
    let href = attr(el, "href").trim();
    let (url, enabled) = if !onclick.is_empty() {
        if !inert(href) {
            return None;
        }
        let parts = GO.captures(onclick)?;
        (official(&parts[1])?, &parts[2] == "0")
    } else {
        (official(href)?, true)
    };
    let (inner, outer) = if url.path() == "/exam-ans/mycourse/transfer" {
        let course = numeric(&url, "moocId")?;
        let class = numeric(&url, "clazzid")?;
        let target = official(&identifier(&url, "refer")?)?;
        (target, Some((course, class)))
    } else {
        (url, None)
    };
    let course = numeric(&inner, "courseId")?;
    let class = numeric(&inner, "classId")?;
    if outer.is_some_and(|(a, b)| a != course || b != class) {
        return None;
    }
    let review = match inner.path() {
        "/exam-ans/exam/test/examcode/examnotes" => false,
        "/exam-ans/exam/test/look"
        | "/exam-ans/mooc2/exam/look"
        | "/exam-ans/exam/test/reVersionPaperMarkContentNew" => true,
        _ => return None,
    };
    Some(Target {
        course: format!("{course}:{class}"),
        exam: numeric(&inner, "examId")?,
        review,
        enabled,
    })
}
fn inert(href: &str) -> bool {
    matches!(
        href,
        "" | "#" | "javascript:;" | "javascript:void(0)" | "javascript:void(0);"
    )
}

pub(super) fn list_details(row: ElementRef<'_>, data: &mut Value) {
    let cols = cells(row);
    let Some(timer) = countdown(row, cols.len()) else {
        return;
    };
    let score = clean(&contents(cols[6 + usize::from(timer)]), 64);
    data["score"] = json!(if score.chars().all(|x| matches!(x, '-' | '—' | ' ')) {
        ""
    } else {
        &score
    });
    let mut reviews = 0;
    let mut openings = 0;
    let mut target = None;
    let mut conflict = false;
    for el in cols
        .last()
        .unwrap()
        .select(&sel(
            "a,button,input[type=button],[role=button],span[onclick]",
        ))
        .filter(|e| shown(*e))
    {
        if el.attr("disabled").is_some()
            || attr(el, "aria-disabled") == "true"
            || el.value().classes().any(|c| c == "disabled")
        {
            continue;
        }
        let label = el
            .attr("value")
            .map(str::to_owned)
            .unwrap_or_else(|| contents(el));
        let name = label.split_whitespace().collect::<String>();
        let review = matches!(
            name.as_str(),
            "查看试卷"
                | "试卷详情"
                | "查看试卷详情"
                | "查看答卷"
                | "查看结果"
                | "查看成绩"
                | "查看"
        );
        let enter = matches!(
            name.as_str(),
            "开始考试"
                | "进入考试"
                | "去考试"
                | "继续考试"
                | "参加考试"
                | "继续答题"
                | "开始答题"
                | "进入"
                | "开始"
                | "考试"
        );
        let to = destination(el);
        if let Some(d) = &to {
            if target
                .as_ref()
                .is_some_and(|prior: &Target| prior.course != d.course || prior.exam != d.exam)
            {
                conflict = true
            }
            if review
                && d.enabled
                && (d.review || (recorded(data) && attr(el, "onclick").trim().starts_with("go(")))
            {
                reviews += 1
            }
            if enter && !d.review && d.enabled {
                openings += 1
            }
            target = to;
        } else if !timer
            && attr(el, "onclick").is_empty()
            && inert(attr(el, "href").trim())
            && review
        {
            reviews += 1;
        } else if enter || review {
            conflict = true;
        }
    }
    if let Some(t) = target
        && !conflict
    {
        data["course_key"] = json!(t.course);
        data["_exam_id"] = json!(t.exam);
    }
    data["can_review"] = json!(!conflict && recorded(data) && reviews == 1);
    if timer || openings > 0 || conflict {
        data["can_open"] = json!(!conflict && openings == 1 && eligible(data).is_ok());
    }
}

fn parse_row(row: ElementRef<'_>) -> Option<Value> {
    static WHEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\d{4}-\d{2}-\d{2}\s+\d{1,2}:\d{2}").unwrap());
    let cols = cells(row);
    let timer = countdown(row, cols.len())?;
    let values = cols.iter().map(|el| contents(*el)).collect::<Vec<_>>();
    if values[1].is_empty() || !shown(row) {
        return None;
    }
    let mut times = WHEN
        .find_iter(&values[2])
        .map(|m| parse_time(m.as_str()).map(iso));
    let start = times.next()??;
    let end = match times.next() {
        Some(t) => Some(t?),
        None => None,
    };
    if times.next().is_some() || end.as_ref().is_some_and(|e| e < &start) {
        return None;
    }
    let i = 4 + usize::from(timer);
    let mut data = json!({"name":values[1],"start":start,"end":end,"durationMin":values[3],"status":values[i],"answer":values[i+1],"mode":values[i+3]});
    list_details(row, &mut data);
    Some(data)
}

pub(crate) fn parse_exams(page: &str, owner: &str, query: &str) -> Result {
    let doc = Html::parse_document(page);
    let mut items = Vec::new();
    let mut failed = 0;
    let mut any = false;
    for row in doc.select(&sel("tr.dataTr")) {
        any = true;
        match parse_row(row) {
            Some(mut data) if string(&data["name"]).contains(query) => {
                data["exam_key"] = json!(exam_key(owner, &data)?);
                items.push(data)
            }
            None => failed += 1,
            _ => {}
        }
    }
    if !any
        && !doc
            .select(&sel("body, .empty, p, td, .noData, .nodata, div"))
            .filter(|n| visible::shown(*n))
            .any(|n| {
                let s = visible::text_of(n);
                s.chars().count() <= 45
                    && ["暂无考试", "没有考试", "暂无相关考试", "暂无符合条件的考试"]
                        .iter()
                        .any(|v| s.contains(v))
            })
    {
        return Err(unknown());
    }
    let more = doc
        .select(&sel(
            ".page a, .page button, [onclick*='changePage('], a[rel='next']",
        ))
        .any(|n| {
            visible::shown(n)
                && n.attr("disabled").is_none()
                && attr(n, "aria-disabled") != "true"
                && !n.value().classes().any(|c| c == "disabled")
        });
    let form = Filter::read(&doc)?;
    let narrowed = form.as_ref().is_some_and(|f| !f.all || f.query != query);
    let pagination = Pagination::read(&doc)?;
    let more = pagination.is_some_and(|p| p.offset + p.size < p.total) || more;
    let mut result = json!({"items":items,"unparsed":failed,"complete":failed==0&&!more&&!narrowed,"more_pages":more});
    if narrowed {
        result["warning"] = json!("官方列表有状态或关键词筛选，未覆盖全部记录。");
    }
    Ok(result)
}

// The desktop exam list defaults to 未交. A successful submission therefore
// vanishes from the initial GET. Use the platform's own list-only search form.
struct Filter {
    action: url::Url,
    nohead: String,
    fid: String,
    all: bool,
    query: String,
}
fn form_error() -> Problem {
    err(
        "EXAM_LIST",
        "考试筛选表单未识别或状态已变化，无法覆盖已交记录。",
    )
}
impl Filter {
    fn read(doc: &Html) -> Result<Option<Self>> {
        let selector = sel("form#formdata");
        let mut forms = doc.select(&selector);
        let Some(form) = forms.next() else {
            return Ok(None);
        };
        if forms.next().is_some() || !attr(form, "method").eq_ignore_ascii_case("post") {
            return Err(form_error());
        }
        let action = net::join(LIST, attr(form, "action"), false)?;
        require(
            action.as_str().split('?').next() == Some(LIST)
                && !attr(form, "action").is_empty()
                && action.query_pairs().all(|(k, v)| {
                    matches!(k.as_ref(), "nohead" | "fid" | "edition")
                        && (v.is_empty() || is_id(&v))
                }),
            "EXAM_LIST",
            "筛选表单目标与考试列表不一致。",
        )?;
        for k in ["edition", "nohead", "fid"] {
            param(&action, k)?;
        }
        let field = |selector| {
            let selector = sel(selector);
            let mut it = form.select(&selector);
            let v = it.next().ok_or_else(form_error)?;
            if it.next().is_some() || v.attr("disabled").is_some() {
                return Err(form_error());
            }
            Ok(v)
        };
        let status = field("select[name=status]")?;
        let method = field("select[name=clientexam]")?;
        let is_all = |select: ElementRef<'_>, name: &str| -> Result<bool> {
            let options = select.select(&sel("option")).collect::<Vec<_>>();
            let selected = options
                .iter()
                .filter(|o| o.attr("selected").is_some())
                .collect::<Vec<_>>();
            if selected.len() > 1
                || options
                    .iter()
                    .filter(|o| {
                        attr(**o, "value") == "-1"
                            && o.attr("disabled").is_none()
                            && text(**o) == name
                    })
                    .count()
                    != 1
            {
                return Err(form_error());
            }
            Ok(selected
                .first()
                .copied()
                .or_else(|| options.first())
                .is_some_and(|o| attr(*o, "value") == "-1"))
        };
        let nohead = attr(field("input[name=nohead]")?, "value").to_owned();
        let fid = attr(field("input[name=fid]")?, "value").to_owned();
        field("input[name=start]")?;
        if !matches!(nohead.as_str(), "0" | "1") || (!fid.is_empty() && !is_id(&fid)) {
            return Err(form_error());
        }
        let query = attr(field("input[name=sw]")?, "value").to_owned();
        let status_all = is_all(status, "全部")?;
        let client_all = is_all(method, "选择考试方式")?;
        Ok(Some(Self {
            action,
            nohead,
            fid,
            all: status_all && client_all,
            query,
        }))
    }
    fn search(&self, c: &Client<'_>, query: &str, offset: usize) -> Result<String> {
        let res = c
            .http
            .post(self.action.as_str())
            .header("Referer", LIST)
            .form(&[
                ("start", offset.to_string().as_str()),
                ("nohead", self.nohead.as_str()),
                ("fid", self.fid.as_str()),
                ("status", "-1"),
                ("clientexam", "-1"),
                ("sw", query),
            ])
            .single()
            .send()?;
        require(
            res.status == 200,
            "EXAM_LIST",
            "考试列表筛选未返回有效页面。",
        )?;
        Ok(res.text()?.to_owned())
    }
}

#[derive(Clone, Copy)]
struct Pagination {
    offset: usize,
    size: usize,
    total: usize,
}
impl Pagination {
    fn read(doc: &Html) -> Result<Option<Self>> {
        // Read numeric arguments only. Never execute page-supplied JavaScript.
        static PAGER: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"page\.showPage\(\s*(\d+)\s*/\s*(\d+)\s*\+\s*1\s*,\s*Math\.ceil\(\s*(\d+)\s*/\s*(\d+)\s*\)"#).unwrap()
        });
        for script in doc.select(&sel("script")) {
            let body = script.text().collect::<String>();
            if !body.contains("page.showPage(") || !body.contains("changePage") {
                continue;
            }
            let m = PAGER.captures(&body).ok_or_else(form_error)?;
            let n = |i: usize| m[i].parse::<usize>().map_err(|_| form_error());
            let (offset, size, total) = (n(1)?, n(2)?, n(3)?);
            if size == 0
                || size > 500
                || size != n(4)?
                || total > 100000
                || offset > total
                || !offset.is_multiple_of(size)
            {
                return Err(form_error());
            }
            return Ok(Some(Self {
                offset,
                size,
                total,
            }));
        }
        Ok(None)
    }
}

impl Client<'_> {
    pub fn exams(&self, query: &str) -> Result {
        let query = query.trim();
        require(
            query == clean(query, 256),
            "INVALID_INPUT",
            "考试名称超过长度限制或含有敏感参数。",
        )?;
        let initial = self.http.get(LIST).single().send()?;
        require(
            initial.status == 200,
            "EXAM_LIST",
            "考试列表发生跳转，请核对登录状态。",
        )?;
        let mut html = initial.text()?.to_owned();
        let Some(form) = Filter::read(&Html::parse_document(&html))? else {
            return parse_exams(&html, &self.owner, query);
        };
        if !form.all || form.query != query {
            html = form.search(self, query, 0)?;
        }
        let mut offset = 0;
        let mut total = None;
        let mut items = Vec::new();
        let mut failed = 0;
        let mut more = false;
        let mut pages = 0;
        let mut seen = std::collections::BTreeSet::new();
        let mut gap = None;
        loop {
            let doc = Html::parse_document(&html);
            let f = Filter::read(&doc)?.ok_or_else(form_error)?;
            if !f.all || f.query != query {
                return Err(form_error());
            }
            let mut data = parse_exams(&html, &self.owner, query)?;
            let page = Pagination::read(&doc)?;
            let count = doc.select(&sel("tr.dataTr")).count();
            if let Some(p) = page
                && (offset != p.offset
                    || total.is_some_and(|t| t != p.total)
                    || count != p.size.min(p.total - p.offset))
            {
                gap = Some("PAGINATION_CHANGED");
                break;
            }
            let rows = data["items"].as_array_mut().ok_or_else(unknown)?;
            if rows.iter().any(|r| !seen.insert(string(&r["exam_key"]))) {
                gap = Some("DUPLICATE_EXAM");
            }
            items.append(rows);
            pages += 1;
            failed += data["unparsed"].as_u64().ok_or_else(unknown)?;
            more = data["more_pages"] == true;
            let Some(p) = page else {
                if offset != 0 {
                    gap = Some("PAGINATION_UNKNOWN")
                }
                break;
            };
            total = Some(p.total);
            offset += count;
            more = offset < p.total;
            if !more || gap.is_some() || pages >= 32 {
                break;
            }
            self.pause(250);
            match f.search(self, query, offset) {
                Ok(body) => html = body,
                Err(e) if e.fatal() => return Err(e),
                Err(e) => {
                    gap = Some(e.code);
                    break;
                }
            }
        }
        let mut result = json!({"items":items,"unparsed":failed,"complete":!more&&failed==0&&gap.is_none(),"more_pages":more,"pages":pages});
        if let Some(code) = gap {
            result["errors"] = json!([{"reason":code,"offset":offset}]);
        }
        Ok(result)
    }
}
