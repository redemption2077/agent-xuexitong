//! Only carry forward the trailing file blocks produced by this client's own editor.
//! Rebuild each element from a verified static URL and escaped label. Never repost raw page HTML.
use super::*;

#[derive(Serialize)]
pub(crate) struct SavedFile {
    pub name: String,
    pub image: bool,
    #[serde(skip)]
    pub markup: String,
}
pub(crate) fn markup(url: &Url, name: &str, image: bool) -> Result<String> {
    static STATIC: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^/(?:star[34]|pic|download|upload-ans)/[a-zA-Z0-9_./-]+$").unwrap()
    });
    net::safe(url.as_str(), true)?;
    let trusted = match url.host_str() {
        Some("mooc1.chaoxing.com") => url.path().starts_with("/upload-ans/"),
        Some("d0.cldisk.com") => url.path().starts_with("/download/"),
        Some(
            "p.chaoxing.com" | "p.ananas.chaoxing.com" | "image.chaoxing.com" | "p.cldisk.com",
        ) => image,
        _ => false,
    };
    require(
        trusted
            && STATIC.is_match(url.path())
            && !url.path().ends_with('/')
            && crate::storage::allowed_attachment(name)
            && clean(name, 200) == name,
        "BAD_ATTACHMENT",
        "未能核实答卷附件的来源或文件名。",
    )?;
    let href = html_escape::encode_double_quoted_attribute(url.as_str());
    let label = html_escape::encode_double_quoted_attribute(name);
    Ok(if image {
        format!(r#"<p><img src="{href}" alt="{label}"></p>"#)
    } else {
        format!(r#"<p><a href="{href}" target="_blank" rel="noopener">{label}</a></p>"#)
    })
}

pub(crate) fn split(raw: &str) -> Option<(String, Vec<SavedFile>)> {
    static FILE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)<p>\s*(?:<a href="([^"]+)" target="_blank" rel="noopener">([^<]+)</a>|<img src="([^"]+)" alt="([^"]+)"\s*/?>)\s*</p>\s*$"#).unwrap()
    });
    let unwrapped;
    let mut body = raw.trim();
    if body.starts_with('[') {
        unwrapped = serde_json::from_str::<Value>(body).ok()?;
        let rows = unwrapped.as_array()?;
        if rows.is_empty() {
            return Some((String::new(), vec![]));
        }
        if rows.len() != 1 || rows[0].as_object()?.len() != 1 {
            return None;
        }
        body = rows[0]["answer"].as_str()?.trim();
    }
    let mut saved = vec![];
    while let Some(captures) = FILE.captures(body) {
        if saved.len() >= 10 {
            return None;
        }
        let image = captures.get(3).is_some();
        let index = if image { 3 } else { 1 };
        let raw = dom::unescape(&captures[index]);
        let link = net::safe(&raw, true).ok()?;
        let name = dom::unescape(&captures[index + 1]);
        let markup = markup(&link, &name, image).ok()?;
        saved.push(SavedFile {
            name,
            image,
            markup,
        });
        body = body[..captures.get(0)?.start()].trim_end();
    }
    saved.reverse();
    Some((body.to_owned(), saved))
}
