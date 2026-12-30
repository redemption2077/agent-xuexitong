//! Resolve only entry points visible on the enrolled course's task page. A teacher-provided link
//! in question content cannot choose the destination or change an answer record.
use super::*;
use crate::forms::visible;

pub(super) fn next(page: &Response, c: &Course, item: &Work, open: bool) -> Result<Option<Url>> {
    let review = item.finished();
    let cover = page.url.path().ends_with("/task") || page.url.path().ends_with("/prompt");
    if !cover || !(review || open && item.active()) {
        return Ok(None);
    }
    let doc = Html::parse_document(page.text()?);
    let suffix = if review { "/view" } else { "/dowork" };
    let mut links = BTreeSet::new();
    let mut add = |raw: &str| -> Result<()> {
        if !raw.split('?').next().is_some_and(|p| p.ends_with(suffix)) {
            return Ok(());
        }
        let url = join(page.url.as_str(), raw, false)?;
        check_url(&url, c, &item.work_id)?;
        check_record(&item.url, &url)?;
        links.insert(url);
        Ok(())
    };
    for link in doc
        .select(&sel("a[href],button[data-url],a[data-url]"))
        .filter(|n| visible::shown(*n) && !visible::inside_question(*n))
    {
        let label = visible::text_of(link);
        if (review
            && ["查看", "详情", "批阅", "答卷"]
                .iter()
                .any(|s| label.contains(s)))
            || (!review
                && ["作答", "做作业", "开始答题", "继续答题"]
                    .iter()
                    .any(|s| label.contains(s)))
        {
            add(link.attr("data-url").unwrap_or_else(|| attr(link, "href")))?;
        }
    }
    if review {
        static VIEW: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?m)^\s*function\s+viewWork\s*\(\s*\)\s*\{\s*(?:window\.)?location\.href\s*=\s*["']([^"']+)["']\s*;?\s*\}"#).unwrap()
        });
        for node in doc.select(&sel("head>script:not([src]),body>script:not([src])")) {
            for cap in VIEW.captures_iter(&node.text().collect::<String>()) {
                add(&dom::unescape(&cap[1]))?;
            }
        }
    }
    require(
        links.len() <= 1,
        "TARGET_CHANGED",
        "作业存在多个入口，请在原页面核实。",
    )?;
    Ok(links.pop_first())
}

pub(super) fn check_record(base: &Url, current: &Url) -> Result<()> {
    let record = |url: &Url| -> Result<Option<String>> {
        let a = dom::param(url, "answerid")?.filter(|s| !s.is_empty() && s != "0");
        let b = dom::param(url, "workanswerid")?.filter(|s| !s.is_empty() && s != "0");
        require(
            a.as_ref().zip(b.as_ref()).is_none_or(|(x, y)| x == y),
            "TARGET_CHANGED",
            "作答记录编号存在冲突。",
        )?;
        let id = a.or(b);
        require(
            id.as_ref().is_none_or(|s| is_id(s)),
            "TARGET_CHANGED",
            "作答记录编号无效。",
        )?;
        Ok(id)
    };
    require(
        record(base)?
            .zip(record(current)?)
            .is_none_or(|(a, b)| a == b),
        "TARGET_CHANGED",
        "作答记录已变化。",
    )
}

pub(super) fn window(raw: &str) -> Result<String> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"互评时间\s*[:：]\s*((?:\d{4}-)?\d{1,2}-\d{1,2}\s+\d{1,2}:\d{2}\s*至\s*(?:\d{4}-)?\d{1,2}-\d{1,2}\s+\d{1,2}:\d{2})").unwrap()
    });
    let doc = Html::parse_document(raw);
    let windows = doc
        .select(&sel(".hpInfo"))
        .filter(|n| visible::shown(*n))
        .filter_map(|n| {
            TIME.captures(&visible::text_of(n))
                .map(|cap| cap[1].to_string())
        })
        .collect::<BTreeSet<_>>();
    require(
        windows.len() <= 1,
        "AMBIGUOUS",
        "出现多个互评时间段，请核对原页面。",
    )?;
    Ok(windows.into_iter().next().unwrap_or_default())
}
