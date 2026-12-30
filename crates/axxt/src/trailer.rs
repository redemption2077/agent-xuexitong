//! Short-lived playback of anonymous public course introductions. The HTML
//! player never receives the upstream URL, operator key or account cookies.
use super::{Account, App, fault, ok, response};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use axxt_core::random_id;
use serde_json::json;
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};
use url::Url;

const TTL: Duration = Duration::from_secs(15 * 60);
const MAX_BYTES: u64 = 256 * 1024 * 1024;
// Six-second, silent, locally drawn demo. Regenerate with scripts/render-demo-trailer.cjs.
const DEMO: &[u8] = include_bytes!("geometry.mp4");
static LOOKUPS: Semaphore = Semaphore::const_new(3);
#[derive(Clone)]
enum Clip {
    Demo,
    Public(Url),
}
#[derive(Clone)]
pub(super) struct Players {
    clips: Arc<Mutex<HashMap<String, (Instant, Clip)>>>,
    players: Arc<Semaphore>,
}
impl Default for Players {
    fn default() -> Self {
        Self {
            clips: Arc::default(),
            players: Arc::new(Semaphore::new(6)),
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    course_id: String,
}
pub(super) async fn start(
    State(app): State<App>,
    Account(core): Account,
    Json(sel): Json<Selection>,
) -> Response {
    let Ok(permit) = LOOKUPS.try_acquire() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let clip = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let url = core.course_trailer(&sel.course_id)?;
        Ok(if core.is_demo() {
            Clip::Demo
        } else {
            Clip::Public(url)
        })
    })
    .await;
    let (clip, id) = match (clip, random_id()) {
        (Ok(Ok(c)), Ok(id)) => (c, id),
        (Ok(Err(e)), _) | (_, Err(e)) => return response(Err(e)),
        _ => return fault("TRAILER", "未能核实课程介绍。"),
    };
    let mut clips = app.players.clips.lock().await;
    clips.retain(|_, (until, _)| *until > Instant::now());
    if clips.len() >= 64 {
        return fault("PLAYER_LIMIT", "同时打开的介绍短片过多，请稍后再试。");
    }
    clips.insert(id.clone(), (Instant::now() + TTL, clip));
    ok(json!({"path":format!("/api/trailer/watch/{id}"),"expires_in":TTL.as_secs()}))
}

pub(super) fn routes(players: Players) -> Router {
    Router::new()
        .route("/api/trailer/watch/{id}", get(watch))
        .with_state(players)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Range {
    From(u64, Option<u64>),
    Last(u64),
}
fn digits(s: &str) -> Option<u64> {
    (!s.is_empty() && s.as_bytes().iter().all(u8::is_ascii_digit))
        .then(|| s.parse().ok())
        .flatten()
}
impl Range {
    fn parse(raw: &str) -> Option<Self> {
        let (first, last) = raw.strip_prefix("bytes=")?.split_once('-')?;
        if first.is_empty() {
            return digits(last).filter(|n| *n > 0).map(Self::Last);
        }
        let start = digits(first)?;
        if last.is_empty() {
            return Some(Self::From(start, None));
        }
        digits(last)
            .filter(|end| *end >= start)
            .map(|end| Self::From(start, Some(end)))
    }
    fn bounds(self, len: u64) -> Option<(u64, u64)> {
        if len == 0 {
            return None;
        }
        match self {
            Self::From(start, end) if start < len => {
                Some((start, end.unwrap_or(len - 1).min(len - 1)))
            }
            Self::Last(n) => Some((len.saturating_sub(n), len - 1)),
            _ => None,
        }
    }
    fn valid_response(self, header: &str, size: u64) -> bool {
        let Some((span, len)) = header
            .strip_prefix("bytes ")
            .and_then(|s| s.split_once('/'))
        else {
            return false;
        };
        let Some((a, b)) = span.split_once('-') else {
            return false;
        };
        let (Some(a), Some(b), Some(len)) = (digits(a), digits(b), digits(len)) else {
            return false;
        };
        len <= MAX_BYTES && self.bounds(len) == Some((a, b)) && size == b - a + 1
    }
}
fn media(status: StatusCode, len: u64, range: Option<&str>, body: Body) -> Response {
    let mut reply = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, len)
        .header("cross-origin-resource-policy", "same-origin");
    if let Some(r) = range {
        reply = reply.header(header::CONTENT_RANGE, r);
    }
    reply
        .body(body)
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}
fn demo(range: Option<Range>) -> Response {
    let total = DEMO.len() as u64;
    if let Some(range) = range {
        let Some((a, b)) = range.bounds(total) else {
            return (
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{total}"))],
            )
                .into_response();
        };
        media(
            StatusCode::PARTIAL_CONTENT,
            b - a + 1,
            Some(&format!("bytes {a}-{b}/{total}")),
            Body::from(&DEMO[a as usize..=b as usize]),
        )
    } else {
        media(StatusCode::OK, total, None, Body::from(DEMO))
    }
}
async fn watch(
    State(players): State<Players>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if headers
        .get("sec-fetch-site")
        .is_some_and(|v| v != "same-origin" && v != "none")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let clip = {
        let mut clips = players.clips.lock().await;
        clips.retain(|_, (until, _)| *until > Instant::now());
        let Some((_, clip)) = clips.get(&id) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        clip.clone()
    };
    let mut ranges = headers.get_all(header::RANGE).iter();
    let raw = ranges.next();
    let range = raw.and_then(|v| v.to_str().ok()).and_then(Range::parse);
    if ranges.next().is_some() || (raw.is_some() && range.is_none()) {
        return StatusCode::RANGE_NOT_SATISFIABLE.into_response();
    }
    let Clip::Public(url) = clip else {
        return demo(range);
    };
    if url.scheme() != "https"
        || url.host_str() != Some("s2.cldisk.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    let Ok(permit) = players.players.try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let Ok(http) = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(30))
        .build()
    else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    // No caller-controlled URL, cookie, referer or other headers reach the CDN.
    let mut fetch = http
        .get(url)
        .header(header::ACCEPT, "video/mp4")
        .header(header::ACCEPT_ENCODING, "identity");
    if let Some(raw) = raw {
        fetch = fetch.header(header::RANGE, raw.clone());
    }
    let Ok(res) = fetch.send().await else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let status = res.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        return status.into_response();
    }
    let Some(len) = res.content_length().filter(|n| (1..=MAX_BYTES).contains(n)) else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    if !res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("video/mp4"))
    {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    let content_range = res
        .headers()
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    match (status, range, &content_range) {
        (StatusCode::OK, None, None) => {}
        (StatusCode::PARTIAL_CONTENT, Some(r), Some(content)) if r.valid_response(content, len) => {
        }
        _ => return StatusCode::BAD_GATEWAY.into_response(),
    }
    let stream =
        futures_util::stream::unfold((res, permit, len), |(mut res, permit, left)| async move {
            if left == 0 {
                return None;
            }
            match res.chunk().await {
                Ok(Some(b)) if b.len() as u64 <= left => {
                    let rest = left - b.len() as u64;
                    Some((Ok(b), (res, permit, rest)))
                }
                _ => Some((Err(std::io::Error::other("短片流中断")), (res, permit, 0))),
            }
        });
    media(
        status,
        len,
        content_range.as_deref(),
        Body::from_stream(stream),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_complete_byte_range_can_reach_the_course_clip() {
        for bad in [
            "bytes=+1-3",
            "bytes=--1",
            "bytes=-0",
            "bytes=9-2",
            "bytes=0-2,4-6",
            "words=1-2",
            "bytes=1-18446744073709551616",
            "bytes=-",
        ] {
            assert!(Range::parse(bad).is_none())
        }
        let r = Range::parse("bytes=2-5").unwrap();
        assert!(r.valid_response("bytes 2-5/10", 4));
        assert!(!r.valid_response("bytes 2-5/10", 5));
        assert!(!r.valid_response("bytes 2-5/4294967296", 4));
        assert!(!r.valid_response("bytes 2-9/10", 8));
        assert!(!r.valid_response("bytes 3-1/10", 2));
        assert_eq!(Range::parse("bytes=-2").unwrap().bounds(10), Some((8, 9)));
        assert_eq!(Range::parse("bytes=9-").unwrap().bounds(10), Some((9, 9)));
        assert_eq!(Range::parse("bytes=10-").unwrap().bounds(10), None);
    }

    #[tokio::test]
    async fn demo_playback_uses_short_lived_local_handles_and_no_remote_traffic() {
        use crate::{Host, Options};
        let key = random_id().unwrap();
        let service = Host::bind(
            axxt_core::Core::demo().unwrap(),
            "127.0.0.1:0".parse().unwrap(),
            key.clone(),
            Options::default(),
        )
        .await
        .unwrap();
        let root = service.origin.clone();
        let server = tokio::spawn(service.run());
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let start = || c.post(format!("{root}/api/trailer/start"));
        let args = json!({"course_id":"61001"});
        assert_eq!(
            start().json(&args).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        assert!(
            !start()
                .bearer_auth(&key)
                .json(&json!({"course_id":"61001","url":"https://invalid/"}))
                .send()
                .await
                .unwrap()
                .status()
                .is_success()
        );
        let blob = start()
            .bearer_auth(&key)
            .json(&args)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(!blob.contains(&key) && !blob.contains("cldisk") && !blob.contains("demo-token"));
        let data = serde_json::from_str::<serde_json::Value>(&blob).unwrap();
        let url = format!("{}{}", root, data["data"]["path"].as_str().unwrap());
        let get = || c.get(&url);
        assert_eq!(
            get()
                .header("Sec-Fetch-Site", "cross-site")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let partial = get().header("Range", "bytes=4-7").send().await.unwrap();
        assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(partial.bytes().await.unwrap().as_ref(), b"ftyp");
        assert_eq!(
            get()
                .header("Range", "bytes=0-1,5-7")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::RANGE_NOT_SATISFIABLE
        );
        assert_eq!(
            &get().send().await.unwrap().bytes().await.unwrap()[..],
            DEMO
        );
        server.abort();
    }
}
