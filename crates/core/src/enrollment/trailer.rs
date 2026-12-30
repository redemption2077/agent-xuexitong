//! Only the public course cover's HTML5 promotional player, never chapter media.
use super::*;
use crate::{
    Core, dom,
    net::{AGENT, Http},
};
use regex::Regex;
use scraper::Html;
use std::sync::LazyLock;
use url::Url;

pub(super) const SITE: &str = "https://www.xueyinonline.com";

pub(super) fn public_course_id(raw: &str) -> Result<&str> {
    require(
        is_id(raw) && raw.len() <= 18 && !raw.starts_with('0'),
        "INVALID_INPUT",
        "需提供课程广场返回的学银课程编号。",
    )?;
    Ok(raw)
}

pub(super) fn fetch_page(http: &Http, id: &str) -> Result<Html> {
    public_course_id(id)?;
    let response = http.public_get(&format!("{SITE}/detail/{id}"))?;
    let doc = Html::parse_document(response.text()?);
    let selector = dom::sel("input#courseId");
    let mut ids = doc.select(&selector);
    require(
        ids.next().and_then(|field| field.attr("value")) == Some(id)
            && ids.next().is_none()
            && doc
                .select(&dom::sel("input[type=password]"))
                .next()
                .is_none()
            && !doc
                .select(&dom::sel("input#userId"))
                .any(|field| !dom::attr(field, "value").is_empty()),
        "COURSE_UNVERIFIED",
        "未取得匹配的匿名公开课程页。",
    )?;
    Ok(doc)
}

fn unavailable() -> Problem {
    err(
        "NO_PUBLIC_TRAILER",
        "未找到可公开播放的课程介绍短片，请在官方页面核对。",
    )
}

fn source(raw: &str) -> Result<Url> {
    static URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^https://s2\.cldisk\.com/sv-w[0-9]{1,3}/video/(?:[a-f0-9]{2}/){3}[a-f0-9]{32}/sd\.mp4(?:\?at_=[0-9]{13}&ak_=[a-f0-9]{32}&ad_=[a-f0-9]{32})?$"
    ).unwrap()
    });
    require(
        URL.is_match(raw),
        "NO_PUBLIC_TRAILER",
        "公开短片的播放来源无法核实。",
    )?;
    Url::parse(raw).map_err(|_| unavailable())
}

pub(super) fn from_page(doc: &Html) -> Result<Url> {
    static MEDIA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"(?s)\bsources\s*:\s*\[\s*\{\s*src\s*:\s*['"]([^'"\s]{1,500})['"]\s*,\s*type\s*:\s*['"]video/mp4['"]"#
    ).unwrap()
    });
    let mut found = None;
    for script in doc.select(&dom::sel(
        ".front_page_top_video #reader > script:not([src])",
    )) {
        // Read the original script text. Re-serializing it as HTML would convert '&'
        // separators inside a server-issued playback address into '&amp;'.
        let script = script.text().collect::<String>();
        if !script.contains("videojs('html5player'") && !script.contains("videojs(\"html5player\"")
        {
            continue;
        }
        for fields in MEDIA.captures_iter(&script) {
            if found.is_some() {
                return Err(unavailable());
            }
            found = Some(source(&fields[1])?);
        }
    }
    found.ok_or_else(unavailable)
}

impl Core {
    pub(crate) fn public_course_http(&self) -> Result<Http> {
        Http::new(&[], AGENT, self.wire()?)
    }
    /// Internal host handoff only. Do not expose the transient CDN URL in tool output,
    /// logs, redirects or a browser. The host serves an isolated demo clip in demo mode.
    pub fn course_trailer(&self, id: &str) -> Result<Url> {
        let http = self.public_course_http()?;
        from_page(&fetch_page(&http, id)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_anonymous_banner_media_is_supported() {
        let media =
            "https://s2.cldisk.com/sv-w7/video/ab/cd/ef/0123456789abcdef0123456789abcdef/sd.mp4";
        assert!(source(media).is_ok());
        for raw in [
            format!("{media}?uid=1"),
            format!("{media}?at_=1&token=x"),
            media.replace("s2.cldisk.com", "s2.cldisk.com@elsewhere.invalid"),
            media.replace("https:", "http:"),
            media.replace("sd.mp4", "download.mp4"),
            media.replace("ab/cd", "../cd"),
        ] {
            assert!(source(&raw).is_err());
        }
        let player = format!(
            r#"<div id="reader"><script>videojs('html5player', {{sources:[{{src:'{media}',type:'video/mp4'}}]}})</script></div>"#
        );
        assert!(from_page(&Html::parse_document(&player)).is_err());
        let cover = format!("<div class='front_page_top_video'>{player}</div>");
        assert!(from_page(&Html::parse_document(&cover)).is_ok());
        assert!(from_page(&Html::parse_document(&format!("{cover}{cover}"))).is_err());
    }
}

#[cfg(test)]
#[test]
fn server_issued_parameters_are_not_html_reencoded_or_fabricated() {
    let sample = "https://s2.cldisk.com/sv-w7/video/ab/cd/ef/0123456789abcdef0123456789abcdef/sd.mp4?at_=1234567890123&ak_=00000000000000000000000000000000&ad_=11111111111111111111111111111111";
    let player = format!(
        r#"<div class="front_page_top_video"><div id="reader"><script type="text/javascript">
        videojs('html5player', {{ sources: [{{src:'{sample}', type : "video/mp4"}}] }})
        </script></div></div>"#
    );
    assert_eq!(
        from_page(&Html::parse_document(&player)).unwrap().as_str(),
        sample
    );
    let bad = player.replace("&ad_=", "&uid=");
    assert!(from_page(&Html::parse_document(&bad)).is_err());
}
