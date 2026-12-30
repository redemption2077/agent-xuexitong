//! New operations use the existing device-only TLS channel. The phone sends only an
//! offer before approval. File bytes never pass through the MCP transport.
use super::*;
use axum::{extract::DefaultBodyLimit, routing::get};
use axxt_core::{DELIVERY_CHUNK, DELIVERY_MAX, Delivery, DeliveryMeta};
use serde::Serialize;

const DEVICE: &str = "x-axxt-target";
const HASH: &str = "x-axxt-sha256";
const OFFSET: &str = "x-axxt-offset";
fn changed() -> Problem {
    Problem::new(
        "TRANSFER_CHANGED",
        "文件、配对或交接状态已变化，请刷新后核对。",
    )
}
fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn check_id(id: &str) -> Result<()> {
    if valid_id(id) { Ok(()) } else { Err(changed()) }
}
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| changed())?
}
fn only<'a>(headers: &'a HeaderMap, k: &str) -> Option<&'a str> {
    let mut values = headers.get_all(k).iter();
    let v = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(v)
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    decision: String,
    sha256: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    offset: u64,
    sha256: String,
}

pub(super) fn peer_routes() -> Router<Core> {
    Router::new()
        .route("/link/delivery/list", post(peer_list))
        .route("/link/delivery/propose", post(peer_propose))
        .route("/link/delivery/{id}/decide", post(peer_decide))
        .route("/link/delivery/{id}/read", post(peer_read))
        .route("/link/delivery/{id}/write", post(peer_write))
        .layer(DefaultBodyLimit::max(4096))
}
async fn peer_list(LinkAccount(core, token): LinkAccount) -> Response {
    response(blocking(move || core.delivery_for_device(&token)).await)
}
async fn peer_propose(
    LinkAccount(core, token): LinkAccount,
    Json(file): Json<DeliveryMeta>,
) -> Response {
    response(blocking(move || core.delivery_propose(&token, file)).await)
}
async fn peer_decide(
    LinkAccount(core, token): LinkAccount,
    Path(id): Path<String>,
    Json(q): Json<Choice>,
) -> Response {
    response(
        blocking(move || core.delivery_device_decide(&token, &id, &q.decision, &q.sha256)).await,
    )
}
static PARTS: Semaphore = Semaphore::const_new(4);
async fn peer_read(
    LinkAccount(core, token): LinkAccount,
    Path(id): Path<String>,
    Json(part): Json<Part>,
) -> Response {
    let Ok(permit) = PARTS.try_acquire() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let sha = part.sha256;
    let output_hash = sha.clone();
    match blocking(move || {
        let _guard = permit;
        core.delivery_pull(&token, &id, part.offset, &sha)
    })
    .await
    {
        Ok(bytes) => Response::builder()
            .header("Content-Type", "application/octet-stream")
            .header("Cache-Control", "no-store")
            .header("X-Content-Type-Options", "nosniff")
            .header(HASH, output_hash)
            .header(OFFSET, part.offset)
            .body(axum::body::Body::from(bytes))
            .unwrap_or_else(|_| response(Err(changed()))),
        Err(e) => response(Err(e)),
    }
}
async fn peer_write(
    LinkAccount(core, token): LinkAccount,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let Some(offset) = only(request.headers(), OFFSET).and_then(|s| s.parse::<u64>().ok()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(sha) = only(request.headers(), HASH).map(str::to_owned) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Ok(permit) = PARTS.try_acquire() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let Ok(Ok(bytes)) = tokio::time::timeout(
        Duration::from_secs(30),
        to_bytes(request.into_body(), DELIVERY_CHUNK),
    )
    .await
    else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    response(
        blocking(move || {
            let _guard = permit;
            core.delivery_push(&token, &id, offset, &sha, &bytes)
        })
        .await,
    )
}

struct Paired(Core, Remote);
impl FromRequestParts<App> for Paired {
    type Rejection = Response;
    async fn from_request_parts(
        parts: &mut Parts,
        app: &App,
    ) -> std::result::Result<Self, Response> {
        let Destination(core, remote) = Destination::from_request_parts(parts, app).await?;
        if only(&parts.headers, DEVICE) != Some(&remote.device_id)
            || !parts.headers.contains_key(ACCOUNT_HEADER)
        {
            return Err(response(Err(changed())));
        }
        Ok(Self(core, remote))
    }
}

impl Paired {
    fn request(&self, path: &str) -> Result<reqwest::RequestBuilder> {
        if self.0.companion()?.as_ref() != Some(&self.1) {
            return Err(changed());
        }
        remote_request(&self.1, &format!("delivery/{path}"))
    }
    fn parse(&self, data: Value) -> Result<Delivery> {
        let view: Delivery = serde_json::from_value(data).map_err(|_| bad())?;
        view.validate(&self.1)?;
        Ok(view)
    }
    async fn entries(&self) -> Result<Vec<Delivery>> {
        let mut result = reply(self.request("list")?.timeout(Duration::from_secs(10))).await?;
        let items = std::mem::take(result["items"].as_array_mut().ok_or_else(bad)?);
        require(items.len() <= 180)?;
        items.into_iter().map(|v| self.parse(v)).collect()
    }
    async fn choose(&self, id: &str, verb: &str, sha: &str) -> Result<Delivery> {
        check_id(id)?;
        let data = reply(self.request(&format!("{id}/decide"))?.json(&Choice {
            decision: verb.into(),
            sha256: sha.into(),
        }))
        .await?;
        let v = self.parse(data)?;
        require(v.delivery_id == id && v.file.sha256 == sha)?;
        Ok(v)
    }
    async fn propose(&self, file: DeliveryMeta) -> Result {
        file.check()?;
        let item = self.parse(reply(self.request("propose")?.json(&file)).await?)?;
        require(item.file == file && item.direction == "to_host")?;
        Ok(json!(item))
    }
    async fn push(&self, id: &str, file: DeliveryMeta, bytes: Bytes) -> Result {
        check_id(id)?;
        let mut item = self
            .entries()
            .await?
            .into_iter()
            .find(|r| r.delivery_id == id && r.direction == "to_host" && r.file == file)
            .ok_or_else(changed)?;
        if item.state == "received" {
            return Ok(json!(item));
        }
        if item.state != "accepted" || item.offset >= file.bytes {
            return Err(changed());
        }
        while item.offset < file.bytes {
            let start = item.offset as usize;
            let end = (start + DELIVERY_CHUNK).min(bytes.len());
            let received = reply(
                self.request(&format!("{id}/write"))?
                    .header(OFFSET, start)
                    .header(HASH, &file.sha256)
                    .body(bytes.slice(start..end)),
            )
            .await?;
            item = self.parse(received)?;
            require(
                item.delivery_id == id
                    && item.file == file
                    && item.direction == "to_host"
                    && item.offset == end as u64
                    && item.state
                        == if end == bytes.len() {
                            "received"
                        } else {
                            "accepted"
                        },
            )?;
        }
        Ok(json!(item))
    }
    async fn receive(&self, id: &str, selected: DeliveryMeta) -> Result {
        selected.check()?;
        let offer = self.choose(id, "accept", &selected.sha256).await?;
        if offer.file != selected || offer.direction != "to_phone" || offer.state != "accepted" {
            return Err(changed());
        }
        let app = self.0.clone();
        let remote = self.1.clone();
        let mut local = blocking(move || app.delivery_begin(&remote, offer)).await?;
        while local.offset < selected.bytes {
            let offset = local.offset;
            let amount = (selected.bytes - offset).min(DELIVERY_CHUNK as u64) as usize;
            let mut answer = self
                .request(&format!("{id}/read"))?
                .json(&Part {
                    offset,
                    sha256: selected.sha256.clone(),
                })
                .send()
                .await
                .map_err(|_| network())?;
            require(
                answer.status() == StatusCode::OK
                    && only(answer.headers(), "content-type") == Some("application/octet-stream")
                    && only(answer.headers(), HASH) == Some(&selected.sha256)
                    && only(answer.headers(), OFFSET).and_then(|v| v.parse::<u64>().ok())
                        == Some(offset)
                    && answer.content_length().is_none_or(|n| n == amount as u64),
            )?;
            let mut bytes = Vec::with_capacity(amount);
            while let Some(chunk) = answer.chunk().await.map_err(|_| network())? {
                require(bytes.len() + chunk.len() <= amount)?;
                bytes.extend(chunk);
            }
            require(bytes.len() == amount)?;
            let app = self.0.clone();
            let remote = self.1.clone();
            let receipt = id.to_owned();
            local = blocking(move || app.delivery_chunk(&remote, &receipt, offset, &bytes)).await?;
        }
        // A lost acknowledgement never causes another import or another local copy.
        let confirmed = self
            .choose(id, "ack", &selected.sha256)
            .await
            .is_ok_and(|v| v.state == "received");
        Ok(json!({"delivery":local,"confirmed":confirmed}))
    }
}

pub(crate) fn local_routes() -> Router<App> {
    Router::new()
        .route("/api/delivery/list", post(list))
        .route("/api/delivery/propose", post(propose))
        .route(
            "/api/delivery/inspect",
            post(inspect).layer(DefaultBodyLimit::max(DELIVERY_MAX as usize)),
        )
        .route(
            "/api/delivery/send/{id}",
            post(send).layer(DefaultBodyLimit::max(DELIVERY_MAX as usize)),
        )
        .route("/api/delivery/receive/{id}", post(receive_offer))
        .route("/api/delivery/decide/{id}", post(decide))
        .route("/api/delivery/keep/{id}", post(keep))
        .route("/api/delivery/clear/{id}", post(clear))
        .route("/api/delivery/file/{id}", get(file))
}
async fn list(peer: Paired) -> Response {
    let rows = peer.entries().await.ok();
    response(blocking(move || peer.0.delivery_local(&peer.1, rows.as_deref())).await)
}
async fn propose(peer: Paired, Json(file): Json<DeliveryMeta>) -> Response {
    response(peer.propose(file).await)
}
async fn inspect(_peer: Paired, headers: HeaderMap, bytes: Bytes) -> Response {
    response(
        blocking(move || Ok(json!(DeliveryMeta::selected(filename(&headers)?, &bytes)?))).await,
    )
}
async fn send(peer: Paired, Path(id): Path<String>, headers: HeaderMap, bytes: Bytes) -> Response {
    let input = bytes.clone();
    let file = match blocking(move || DeliveryMeta::selected(filename(&headers)?, &input)).await {
        Ok(meta) => meta,
        Err(e) => return response(Err(e)),
    };
    response(peer.push(&id, file, bytes).await)
}
async fn receive_offer(
    peer: Paired,
    Path(id): Path<String>,
    Json(file): Json<DeliveryMeta>,
) -> Response {
    response(peer.receive(&id, file).await)
}
async fn decide(peer: Paired, Path(id): Path<String>, Json(choice): Json<Choice>) -> Response {
    if !matches!(choice.decision.as_str(), "decline" | "cancel") {
        return response(Err(changed()));
    }
    response(
        peer.choose(&id, &choice.decision, &choice.sha256)
            .await
            .map(|v| json!(v)),
    )
}
async fn keep(Paired(core, remote): Paired, Path(id): Path<String>) -> Response {
    response(blocking(move || core.delivery_keep(&remote, &id)).await)
}
async fn clear(Paired(core, remote): Paired, Path(id): Path<String>) -> Response {
    response(blocking(move || core.delivery_clear(&remote, &id)).await)
}
async fn file(Paired(core, remote): Paired, Path(id): Path<String>) -> Response {
    match blocking(move || core.delivery_saved(&remote, &id)).await {
        Ok(verified) => crate::offline::attachment(verified),
        Err(e) => response(Err(e)),
    }
}
