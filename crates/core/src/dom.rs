use crate::common::*;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub(crate) fn sel(s: &'static str) -> Selector {
    Selector::parse(s).expect("invalid built-in selector")
}
pub(crate) fn text(node: ElementRef<'_>) -> String {
    node.descendants()
        .filter_map(|n| {
            if !n.value().is_text()
                || n.ancestors().filter_map(ElementRef::wrap).any(|el| {
                    matches!(
                        el.value().name(),
                        "script" | "style" | "template" | "noscript"
                    )
                })
            {
                return None;
            }
            n.value().as_text().map(|t| t.text.trim())
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
pub(crate) fn plain(raw: &str) -> String {
    text(Html::parse_fragment(raw).root_element())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub(crate) fn one(root: &Html, s: &'static str) -> String {
    root.select(&sel(s)).next().map(text).unwrap_or_default()
}
pub(crate) fn attr<'a>(node: ElementRef<'a>, name: &str) -> &'a str {
    node.attr(name).unwrap_or("")
}
pub(crate) fn fields(page: &str) -> BTreeMap<String, String> {
    let doc = Html::parse_document(page);
    doc.select(&sel("input[id]"))
        .map(|e| (attr(e, "id").to_string(), attr(e, "value").to_string()))
        .collect()
}
pub(crate) fn field<'a>(map: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str> {
    map.get(name)
        .filter(|s| !s.is_empty())
        .map(String::as_str)
        .ok_or_else(unknown)
}
pub(crate) fn unescape(s: &str) -> String {
    html_escape::decode_html_entities(s).into_owned()
}
pub(crate) fn js_vars(page: &str) -> BTreeMap<String, String> {
    static VAR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)(?:\bvar\s+|\blet\s+|\bconst\s+|["'])([[:alnum:]_]+)["']?\s*[:=]\s*["']?([a-zA-Z0-9_-]+)"#).unwrap()
    });
    VAR.captures_iter(page)
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect()
}
pub(crate) fn param(url: &url::Url, name: &str) -> Result<Option<String>> {
    let mut all = url
        .query_pairs()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name));
    let x = all.next().map(|(_, v)| v.into_owned());
    require(
        all.next().is_none(),
        "TARGET_CHANGED",
        "链接中含有重复的编号。",
    )?;
    Ok(x)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strip() {
        assert_eq!(
            plain("<p>语文&nbsp;课<b>新</b><script>bad</script></p>"),
            "语文 课 新"
        );
    }
}
