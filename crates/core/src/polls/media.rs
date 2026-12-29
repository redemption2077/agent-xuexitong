//! Render only visible text and explicit classroom images. No links or raw HTML leave this module.
use super::*;
use regex::Regex;
use scraper::{ElementRef, Html};
use std::sync::LazyLock;
use url::Url;

fn hidden(el: ElementRef<'_>) -> bool {
    if matches!(
        el.value().name(),
        "script" | "style" | "noscript" | "template" | "iframe" | "svg"
    ) || el.attr("hidden").is_some()
        || el.attr("aria-hidden") == Some("true")
    {
        return true;
    }
    if let Some(style) = el.attr("style") {
        let css = style
            .split_whitespace()
            .collect::<String>()
            .to_ascii_lowercase();
        if css.contains("display:none") || css.contains("visibility:hidden") {
            return true;
        }
    }
    el.value().classes().chain(el.attr("id")).any(|s| {
        matches!(
            s.to_ascii_lowercase().replace(['-', '_'], "").as_str(),
            "hidden"
                | "hide"
                | "analysis"
                | "answerkey"
                | "teacheranswer"
                | "rightanswer"
                | "correctanswer"
                | "referenceanswer"
                | "answeranalysis"
                | "standardanswer"
        )
    })
}

/// Limit image downloads (including redirects) to static paths on credential-free hosts.
fn cdn_image(raw: &str) -> Option<Url> {
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/(?:star[34]|pic)/[a-zA-Z0-9._/-]+$").unwrap());
    // Older question markup uses http:// for the same public static resources.
    let upgraded;
    let raw = if let Some(rest) = raw.strip_prefix("http://") {
        upgraded = format!("https://{rest}");
        &upgraded
    } else {
        raw
    };
    let url = crate::net::join(MOBILE, raw, true).ok()?;
    if !matches!(
        url.host_str()?,
        "image.chaoxing.com" | "p.chaoxing.com" | "p.ananas.chaoxing.com" | "p.cldisk.com"
    ) || !PATH.is_match(url.path())
        || url.path().ends_with('/')
    {
        return None;
    }

    Some(url)
}

pub(super) struct Fragment {
    pub text: String,
    pub images: Vec<Value>,
    pub missing: bool,
}

pub(super) fn fragment(item: &Value, assets: &mut Vec<Resource>) -> Result<Fragment> {
    let html = string(&item["content"]);
    let doc = Html::parse_fragment(&html);
    let mut text = Vec::new();
    let mut images = vec![];
    let mut seen = BTreeSet::new();
    let mut missing = ["recArray", "recs", "attachments", "videos"]
        .iter()
        .any(|k| !mine::empty_media(&item[k]));
    let mut add = |raw: &str, alt: &str| -> Result<bool> {
        let Some(url) = cdn_image(raw.trim()) else {
            return Ok(false);
        };
        if !seen.insert(url.as_str().to_owned()) {
            return Ok(true);
        }
        require(
            assets.len() < 100,
            "TOO_LARGE",
            "题图过多，请在课堂页面查看。",
        )?;
        let name = if alt.trim().is_empty() || alt.contains("//") {
            "题图".to_string()
        } else {
            clean(&dom::plain(alt), 160)
        };
        let key = fingerprint(&(assets.len(), url.host_str(), url.path()))?;
        let image = Resource {
            name,
            r#ref: key[..18].to_string(),
            url: url.into(),
            downloadable: true,
        };
        images.push(json!(&image));
        assets.push(image);
        Ok(true)
    };
    let mut stack = vec![doc.root_element().children()];
    while let Some(nodes) = stack.last_mut() {
        let Some(node) = nodes.next() else {
            stack.pop();
            continue;
        };
        if let Some(s) = node.value().as_text() {
            text.extend(s.split_whitespace());
        } else if let Some(el) = ElementRef::wrap(node) {
            if hidden(el) {
                missing |= matches!(el.value().name(), "iframe" | "svg");
                continue;
            }
            match el.value().name() {
                "img" => {
                    let src = ["data-original", "data-src", "src"]
                        .iter()
                        .find_map(|k| el.attr(k).filter(|s| !s.is_empty()))
                        .unwrap_or_default();
                    missing |= !add(src, dom::attr(el, "alt"))?;
                }
                "audio" | "video" | "object" | "embed" | "canvas" => missing = true,
                _ => stack.push(node.children()),
            }
        }
    }
    for key in ["imgArray", "imgs"] {
        let Ok(items) = array(&item[key]) else {
            missing = true;
            continue;
        };
        for img in items {
            let raw = img
                .as_str()
                .or_else(|| img["url"].as_str())
                .unwrap_or_default();
            missing |= !add(raw, "")?;
        }
    }
    Ok(Fragment {
        text: text.join(" "),
        images,
        missing,
    })
}

pub(super) fn download(http: &crate::net::Http, raw: &str) -> Result<crate::net::Stream> {
    let mut url = cdn_image(raw).ok_or_else(crate::net::invalid_url)?;
    for _ in 0..=2 {
        let stream = http.get(&url).single().download()?;
        match stream.status {
            200 => return Ok(stream),
            301 | 302 | 303 | 307 | 308 => {
                let dest = stream
                    .headers
                    .get("location")
                    .and_then(|s| s.to_str().ok())
                    .ok_or_else(crate::net::invalid_url)?;
                let target = crate::net::join(url.as_str(), dest, true)?;
                url = cdn_image(target.as_str()).ok_or_else(crate::net::invalid_url)?;
            }
            _ => break,
        }
    }
    Err(err("BAD_FILE", "题图请求失败或跳转异常。"))
}
