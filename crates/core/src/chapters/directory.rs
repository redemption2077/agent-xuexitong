//! A title-only chapter unit has no address. Keep it in the ordered
//! directory without manufacturing an ID or losing the flat task lookup.
use super::*;
use crate::forms::visible;
use scraper::ElementRef;
use std::collections::HashMap;

fn has(node: ElementRef<'_>, class: &str) -> bool {
    node.value().classes().any(|c| c == class)
}
fn catalog_visible(tag: ElementRef<'_>) -> bool {
    // A folded catalog_level still contains the student's published entries.
    std::iter::once(tag)
        .chain(tag.ancestors().filter_map(ElementRef::wrap))
        .all(|n| !visible::concealed(n) || has(n, "catalog_level"))
}
fn address(tag: ElementRef<'_>, course: Option<&Course>) -> Option<String> {
    static OLD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"^\s*(?:return\s+)?toOld\(\s*['"](\d+)['"]\s*,\s*['"](\d+)['"]\s*,\s*['"](\d+)['"](?:\s*,|\s*\))"#,
    ).unwrap()
    });
    let mut keys = BTreeSet::new();
    if let Some(id) = attr(tag, "id").strip_prefix("cur") {
        keys.insert(id.to_owned());
    }
    let handler = attr(tag, "onclick");
    if handler.contains("toOld") {
        let captures = OLD.captures(handler)?;
        if course.is_some_and(|c| captures[1] != c.id || captures[3] != c.class) {
            return None;
        }
        keys.insert(captures[2].to_string());
    }
    if attr(tag, "href").contains("studentstudy") {
        let url = Url::parse(MOOC).ok()?.join(attr(tag, "href")).ok()?;
        if !matches!(
            url.host_str(),
            Some("mooc1.chaoxing.com" | "mooc2-ans.chaoxing.com" | "mooc1-api.chaoxing.com")
        ) || !matches!(url.scheme(), "https" | "http")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || !url.path().ends_with("/studentstudy")
        {
            return None;
        }
        let class = dom::param(&url, "clazzid").ok()?;
        let group = dom::param(&url, "classid").ok()?;
        let subject = dom::param(&url, "courseid").ok()?;
        if class.is_some() && group.is_some() && class != group {
            return None;
        }
        if course.is_some_and(|c| {
            subject.is_some_and(|id| id != c.id) || class.or(group).is_some_and(|id| id != c.class)
        }) {
            return None;
        }
        keys.insert(dom::param(&url, "chapterid").ok()??);
    }
    if keys.len() != 1 {
        return None;
    }
    keys.pop_first().filter(|id| is_id(id))
}

fn badge(tag: ElementRef<'_>) -> Option<Option<usize>> {
    static PENDING: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\d+)个待完成任务点$").unwrap());
    let mut counts = BTreeSet::new();
    for el in tag.select(&sel(".catalog_task .bntHoverTips")) {
        if let Some(c) = PENDING.captures(&text(el).split_whitespace().collect::<String>()) {
            counts.insert(c[1].parse().ok()?);
        }
    }
    // A bare job count can include completed jobs. Only use it to check
    // consistency, not as evidence that the displayed number is pending.
    if counts.len() > 1 {
        return None;
    }
    let count = counts.pop_first();
    for input in tag.select(&sel(".knowledgeJobCount")) {
        let n = attr(input, "value").parse::<usize>().ok()?;
        if count.is_some_and(|pending| pending > n) {
            return None;
        }
    }
    Some(count)
}

fn title(tag: ElementRef<'_>) -> String {
    let t = tag
        .select(&sel(".articlename,.catalog_name [title]"))
        .next()
        .unwrap_or(tag);
    let label = t
        .attr("title")
        .or_else(|| t.attr("aria-label"))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            visible::text_of(
                tag.select(&sel(".articlename,.catalog_name"))
                    .next()
                    .unwrap_or(t),
            )
        });
    clean(label.trim(), 250)
}

pub(super) fn parse(html: &str, course: Option<&Course>) -> Result {
    static PROGRESS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"已完成任务点\s*[:：]?\s*(\d+)\s*/\s*(\d+)").unwrap());
    let doc = Html::parse_document(html);
    let mut units = Vec::new();
    let mut unit_ids = HashMap::new();
    let mut malformed = 0;
    for unit in doc
        .select(&sel(".chapter_unit"))
        .filter(|n| catalog_visible(*n))
    {
        let mut headers = unit.children().filter_map(ElementRef::wrap).filter(|n| {
            has(*n, "chapter_item")
                && !attr(*n, "id").starts_with("cur")
                && !attr(*n, "onclick").contains("toOld")
                && catalog_visible(*n)
        });
        let Some(header) = headers.next() else {
            continue;
        };
        let name = title(header);
        if name.is_empty() || headers.next().is_some() {
            malformed += 1;
            continue;
        }
        let number = header
            .select(&sel(".catalog_num,.chapterNumber"))
            .next()
            .map(text)
            .unwrap_or_default();
        unit_ids.insert(unit.id(), units.len());
        units.push(json!({"number":clean(&number,48),"title":name,"section_count":0}));
    }
    let mut items = vec![];
    let mut seen = BTreeSet::new();
    for tag in doc
        .select(&sel("a[href*='studentstudy'],.chapter_item"))
        .filter(|n| catalog_visible(*n))
    {
        let parents = tag.ancestors().filter_map(ElementRef::wrap);
        let unit_index = parents.clone().find_map(|p| unit_ids.get(&p.id()).copied());
        if unit_index.is_some()
            && tag.parent().is_some_and(|p| unit_ids.contains_key(&p.id()))
            && !attr(tag, "id").starts_with("cur")
            && !attr(tag, "onclick").contains("toOld")
            && !attr(tag, "href").contains("studentstudy")
        {
            continue;
        }
        // Some legacy items are just wrappers for a studentstudy link.
        if !attr(tag, "id").starts_with("cur")
            && !attr(tag, "onclick").contains("toOld")
            && tag.select(&sel("a[href*='studentstudy']")).next().is_some()
        {
            continue;
        }
        let Some(key) = address(tag, course) else {
            malformed += 1;
            continue;
        };
        let name = title(tag);
        if name.is_empty() || !seen.insert(key.clone()) {
            malformed += 1;
            continue;
        }
        let number = tag
            .select(&sel(".catalog_sbar,.chapterNumber"))
            .next()
            .map(text)
            .unwrap_or_default();
        let level = 1 + parents
            .filter(|p| has(*p, "catalog_level"))
            .count()
            .max(usize::from(unit_index.is_some()));
        let completed = tag
            .select(&sel(".catalog_task .bntHoverTips"))
            .any(|e| text(e).trim() == "已完成");
        let pending = badge(tag).unwrap_or_else(|| {
            malformed += 1;
            None
        });
        if completed && pending.is_some() {
            malformed += 1;
        }
        if let Some(i) = unit_index {
            let n = units[i]["section_count"].as_u64().unwrap_or_default() + 1;
            units[i]["section_count"] = json!(n);
        }
        let locked = tag.attr("aria-disabled") == Some("true")
            || visible::text_of(tag).contains("暂未开放")
            || tag.select(&sel(".bntHoverTips")).any(|hint| {
                let label = visible::text_of(hint);
                ["未解锁", "才能解锁", "尚未开放", "暂未开放"]
                    .iter()
                    .any(|s| label.contains(s))
            });
        items.push(
            json!({"chapter_id":key,"number":clean(&number,48),"title":name,"locked":locked,
           "level":level,"unit_index":unit_index,"pending_count":pending,"badge":(completed && pending.is_none()).then_some("已完成")}),
        );
    }
    let body = visible::text_of(doc.root_element());
    let mut progress = None;
    for cap in PROGRESS.captures_iter(&body) {
        match (cap[1].parse::<usize>(), cap[2].parse::<usize>()) {
            (Ok(finished), Ok(total)) if finished <= total && progress.is_none() => {
                progress = Some(json!({"finished":finished,"total":total}));
            }
            _ => {
                malformed += 1;
                progress = None;
                break;
            }
        }
    }
    let more = doc
        .select(&sel(
            ".chapter_body [rel=next],.chapter_body a,.chapter_body button",
        ))
        .any(|el| {
            visible::shown(el)
                && el.attr("disabled").is_none()
                && !has(el, "disabled")
                && (attr(el, "rel") == "next" || matches!(text(el).as_str(), "下一页" | "加载更多"))
        });
    let explicit_empty = items.is_empty()
        && units.is_empty()
        && malformed == 0
        && !more
        && progress.as_ref().is_none_or(|p| p["total"] == 0)
        && doc
            .select(&sel(
                ".nodata,.noData,.empty,.empty-state,.noContent,.chapter_body,p",
            ))
            .filter(|n| visible::shown(*n))
            .map(visible::text_of)
            .any(|s| {
                matches!(
                    s.trim_end_matches(['。', '！', '!']),
                    "暂无章节" | "暂无内容" | "还没有章节" | "没有添加章节"
                )
            });
    let directory = !items.is_empty() || !units.is_empty();
    require(
        directory || progress.is_some() || explicit_empty || malformed > 0,
        "TREE_UNKNOWN",
        "未识别到章节。",
    )?;
    let complete = (directory || explicit_empty) && malformed == 0 && !more;
    let mut tree = json!({"progress":progress,"units":units,"items":items,"complete":complete,
                "empty":explicit_empty,"unparsed":malformed,"more_pages":more});
    if !complete {
        tree["warning"] = json!(if malformed > 0 || more {
            "部分目录条目重复、归属不符或尚有分页，请从官方课程页核对。"
        } else {
            "仅取得进度，未取得可核实的章节目录。"
        });
    }
    Ok(tree)
}
