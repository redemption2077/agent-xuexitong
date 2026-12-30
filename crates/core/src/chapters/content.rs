//! Count only the body of the card. Navigation, note links and the empty
//! page illustration live outside normal course content and are not assets.
use super::*;
use crate::forms::visible;
use scraper::ElementRef;

pub(super) struct Evidence {
    pub summary: Option<Value>,
    pub empty: bool,
    pub id: Option<String>,
    pub signature: Option<String>,
}

pub(super) fn collect(doc: &Html, page: usize) -> Result<Evidence> {
    let selector = sel("#pageDiv.ans-cc");
    let mut bodies = doc.select(&selector).filter(|e| visible::shown(*e));
    let body = bodies.next();
    require(
        bodies.next().is_none(),
        "CARDS_CHANGED",
        "当前任务页存在多个正文区域。",
    )?;
    let empty = doc
        .select(&sel(".nullpage,.noData,.empty-state,.nodata,p"))
        .filter(|n| {
            visible::shown(*n)
                && (n.value().classes().any(|s| s == "nullpage")
                    || !n
                        .ancestors()
                        .filter_map(ElementRef::wrap)
                        .any(|p| Some(p) == body))
        })
        .map(visible::text_of)
        .any(|s| {
            matches!(
                s.trim_end_matches(['。', '!', '！']),
                "暂无任务点" | "暂无内容" | "暂无章节内容" | "该章节无内容" | "没有任务点"
            )
        });
    let ids = doc
        .select(&sel("input#cardId"))
        .map(|n| attr(n, "value"))
        .filter(|v| !v.is_empty())
        .collect::<BTreeSet<_>>();
    require(ids.len() <= 1, "CARDS_CHANGED", "页面卡片归属不明确。")?;
    let id = ids.first().map(digest);
    let mut signature = None;
    let summary = if let Some(body) = body.filter(|_| !empty) {
        let count = |selector: &'static str| {
            body.select(&sel(selector))
                .filter(|e| visible::shown(*e))
                .count()
        };
        let text = visible::text_of(body);
        let images = count("img");
        let links = count("a[href]");
        let frames = count("iframe");
        let media = count("video,audio");
        if !text.is_empty() || images + links + frames + media > 0 {
            signature = Some(fingerprint(&(&text, images, links, frames, media))?);
        }
        Some(
            json!({"page":page,"has_text":!text.is_empty(),"image_count":images,"link_count":links,"frame_count":frames,"media_count":media}),
        )
    } else {
        None
    };
    Ok(Evidence {
        summary,
        empty,
        id,
        signature,
    })
}

// A page may initialize mArg with a string first. Accept one object with
// a typed attachment list, never a text example within the lesson itself.
pub(super) fn arguments(doc: &Html, html: &str) -> Result<Option<Value>> {
    static ARG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bmArg\s*=\s*").unwrap());
    let mut scripts = doc
        .select(&sel("script:not([src])"))
        .filter(|s| {
            !s.ancestors()
                .filter_map(ElementRef::wrap)
                .any(|el| el.attr("id") == Some("pageDiv") || el.value().name() == "template")
        })
        .map(|s| s.text().collect::<String>())
        .collect::<Vec<_>>();
    if scripts.is_empty() && html.trim_start().starts_with("mArg") {
        scripts.push(html.to_owned())
    }
    let mut found = None;
    let mut count = 0;
    for script in &scripts {
        for prefix in ARG.find_iter(script) {
            count += 1;
            require(count <= 32, "CARDS_CHANGED", "任务点数据重复出现。")?;
            let mut reader = serde_json::Deserializer::from_str(&script[prefix.end()..]);
            let Ok(data) = Value::deserialize(&mut reader) else {
                continue;
            };
            if !data.is_object() || data.get("attachments").is_none() {
                continue;
            }
            require(
                found.is_none() && data["attachments"].is_array(),
                "CARDS_CHANGED",
                "任务附件列表冲突或格式不明。",
            )?;
            found = Some(data);
        }
    }
    Ok(found)
}
