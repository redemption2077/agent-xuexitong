//! The LAN listener exposes only /link endpoints. The QR includes a one-time grant and
//! the certificate for this specific private IP. The phone never receives operator credentials.
pub(crate) mod delivery;
use crate::{ACCOUNT_HEADER, Account, App, account_header, fault, ok, response};
use axum::{
    Json, Router,
    body::{Bytes, to_bytes},
    extract::{FromRequestParts, Path, Request, State},
    http::{HeaderMap, StatusCode, request::Parts},
    response::{IntoResponse, Response},
    routing::post,
};
use axxt_core::{Core, LinkCertificate, Problem, Remote, Result, valid_account_id};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::Cursor,
    net::{Ipv4Addr, SocketAddrV4, TcpListener},
    time::Duration,
};
use tokio::sync::Semaphore;
use url::Url;

pub const LIMIT: usize = 50 * 1024 * 1024;
fn bad() -> Problem {
    Problem::new("PAIRING", "配对信息无效、已使用或连接已失效。")
}
fn network() -> Problem {
    Problem::new("OFFLINE", "无法联系主机。请检查连接地址、证书和网络。")
}
fn require(flag: bool) -> Result<()> {
    if flag { Ok(()) } else { Err(bad()) }
}
fn valid_host(raw: &str) -> Result<Url> {
    let url = Url::parse(raw).map_err(|_| bad())?;
    require(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/",
    )?;
    Ok(url)
}
fn link_client(root: &str, cert: &str) -> Result<reqwest::Client> {
    let url = valid_host(root)?;
    let mut builder = reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(80))
        .connect_timeout(Duration::from_secs(7));
    if !cert.is_empty() {
        let ip = url
            .host_str()
            .ok_or_else(bad)?
            .parse::<Ipv4Addr>()
            .map_err(|_| bad())?;
        require(ip.is_private() || ip.is_loopback())?;
        let der = B64.decode(cert).map_err(|_| bad())?;
        let pin = reqwest::Certificate::from_der(&der).map_err(|_| bad())?;
        builder = builder
            .tls_built_in_root_certs(false)
            .add_root_certificate(pin);
    }
    builder.build().map_err(|_| network())
}
// The remote profile comes from the invitation, never the host's current selection.
// Existing installations without this header were paired to the original profile.
struct LinkAccount(Core, String);
impl FromRequestParts<Core> for LinkAccount {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        host: &Core,
    ) -> std::result::Result<Self, Response> {
        let headers = &parts.headers;
        if headers.contains_key("origin") {
            return Err(StatusCode::FORBIDDEN.into_response());
        }
        let mut credentials = headers.get_all("authorization").iter();
        let token = credentials
            .next()
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .filter(|s| s.len() == 32 && credentials.next().is_none())
            .ok_or_else(|| StatusCode::UNAUTHORIZED.into_response())?;
        let core = account_header(headers)
            .and_then(|id| {
                host.link_account(
                    id.unwrap_or("primary"),
                    token,
                    parts.uri.path() == "/link/enroll",
                )
            })
            .map_err(|_| StatusCode::FORBIDDEN.into_response())?;
        Ok(Self(core, token.to_owned()))
    }
}
pub fn filename(h: &HeaderMap) -> Result<String> {
    h.get("x-axxt-file")
        .and_then(|n| n.to_str().ok())
        .and_then(|s| B64.decode(s).ok())
        .and_then(|v| String::from_utf8(v).ok())
        .ok_or_else(|| Problem::new("BAD_FILE", "文件名无效。"))
}
#[derive(Deserialize)]
struct Enroll {
    name: String,
}
async fn enroll(LinkAccount(c, token): LinkAccount, Json(data): Json<Enroll>) -> Response {
    response(c.enroll(&token, &data.name))
}
async fn pending(LinkAccount(c, token): LinkAccount) -> Response {
    response(c.pending(&token))
}
async fn drop_device(LinkAccount(c, token): LinkAccount) -> Response {
    response(c.unpair(&token))
}
async fn receive(
    LinkAccount(c, token): LinkAccount,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    static UPLOAD: Semaphore = Semaphore::const_new(2);
    if !c.pending(&token).ok().is_some_and(|r| {
        r["items"]
            .as_array()
            .is_some_and(|a| a.iter().any(|t| t["request_id"] == id))
    }) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if req
        .headers()
        .get("x-axxt-decline")
        .is_some_and(|h| h == "1")
    {
        return response(c.fulfill(&token, &id, None));
    }
    let Ok(guard) = UPLOAD.try_acquire() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    if req
        .headers()
        .get("x-axxt-location")
        .is_some_and(|h| h == "1")
    {
        let Ok(Ok(bytes)) =
            tokio::time::timeout(Duration::from_secs(8), to_bytes(req.into_body(), 2048)).await
        else {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        };
        return response(
            tokio::task::spawn_blocking(move || {
                let _guard = guard;
                c.fulfill_location(Some(&token), &id, &bytes)
            })
            .await
            .unwrap_or_else(|_| Err(bad())),
        );
    }
    let Ok(name) = filename(req.headers()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Ok(Ok(bytes)) =
        tokio::time::timeout(Duration::from_secs(80), to_bytes(req.into_body(), LIMIT)).await
    else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    response(
        tokio::task::spawn_blocking(move || {
            let _permit = guard;
            c.fulfill(&token, &id, Some((&name, &bytes)))
        })
        .await
        .unwrap_or_else(|_| Err(bad())),
    )
}
pub fn routes(core: Core) -> Router {
    Router::new()
        .merge(delivery::peer_routes())
        .route("/link/enroll", post(enroll))
        .route("/link/pending", post(pending))
        .route("/link/unpair", post(drop_device))
        .route("/link/answer/{id}", post(receive))
        .with_state(core)
}

#[derive(Clone)]
pub struct Endpoint {
    pub origin: String,
    cert: String,
}
impl Endpoint {
    pub fn remote(url: &str) -> Result<Self> {
        Ok(Self {
            origin: valid_host(url)?.origin().ascii_serialization(),
            cert: String::new(),
        })
    }
    pub async fn lan(core: &Core, addr: SocketAddrV4) -> Result<Self> {
        require(addr.ip().is_private() || addr.ip().is_loopback())?;
        let listener = TcpListener::bind(addr).map_err(|_| {
            Problem::new("PAIR_BIND", "无法监听该局域网地址，请核对电脑地址和端口。")
        })?;
        let local = listener.local_addr()?;
        let host = local.ip().to_string();
        let key = core.certificate(&host, || {
            let pair = rcgen::generate_simple_self_signed(vec![host.clone()]).map_err(|_| bad())?;
            Ok(LinkCertificate {
                address: host.clone(),
                certificate: B64.encode(pair.cert.der()),
                private_key: B64.encode(pair.signing_key.serialize_der()),
            })
        })?;
        let config = axum_server::tls_rustls::RustlsConfig::from_der(
            vec![B64.decode(&key.certificate).map_err(|_| bad())?],
            B64.decode(key.private_key).map_err(|_| bad())?,
        )
        .await?;
        let server = axum_server::from_tcp_rustls(listener, config)?;
        let api = routes(core.clone());
        tokio::spawn(async move {
            if server.serve(api.into_make_service()).await.is_err() {
                eprintln!("设备协助监听已退出。");
            }
        });
        Ok(Self {
            origin: format!("https://{local}"),
            cert: key.certificate,
        })
    }
    fn ticket(&self, core: &Core) -> Result<String> {
        let core = core.account_core(core.account_id())?;
        let mut url = Url::parse("axxt://pair").map_err(|_| bad())?;
        url.query_pairs_mut().extend_pairs([
            ("url", self.origin.as_str()),
            ("account_id", core.account_id()),
            ("key", &core.invite()?),
            ("cert", &self.cert),
        ]);
        Ok(url.into())
    }
}

#[derive(Deserialize)]
pub struct HostInput {
    address: Option<String>,
}
pub async fn invite(
    State(app): State<App>,
    Account(core): Account,
    Json(input): Json<HostInput>,
) -> Response {
    let mut endpoint = app.links.lock().await;
    if endpoint.is_none() {
        let Ok(addr) = input
            .address
            .as_deref()
            .unwrap_or("")
            .parse::<SocketAddrV4>()
        else {
            return fault("PAIR_BIND", "请指定电脑的局域网 IPv4 地址和端口。");
        };
        if !addr.ip().is_private() || addr.port() < 1024 {
            return fault("PAIR_BIND", "只能绑定本机局域网地址和非特权端口。");
        }
        match Endpoint::lan(&app.service.core, addr).await {
            Ok(v) => *endpoint = Some(v),
            Err(e) => return response(Err(e)),
        }
    }
    let Some(host) = endpoint.as_ref() else {
        return response(Err(bad()));
    };
    let ticket = match host.ticket(&core) {
        Ok(s) => s,
        Err(e) => return response(Err(e)),
    };
    let Ok(qr) = qrcode::QrCode::new(ticket.as_bytes()) else {
        return response(Err(bad()));
    };
    let image = qr
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(616, 616)
        .build();
    ok(
        json!({"qr":base64::engine::general_purpose::STANDARD.encode(image),"pairing":ticket,"expires_in":180,"host":host.origin}),
    )
}
pub async fn revoke(Account(core): Account, Path(id): Path<String>) -> Response {
    response(core.revoke(&id))
}
pub async fn cancel(Account(core): Account) -> Response {
    response(core.cancel_invite().map(|_| json!({"cancelled":true})))
}

struct Pairing {
    url: String,
    certificate: String,
    key: String,
    account_id: String,
}
fn parse_invite(raw: &str) -> Result<Pairing> {
    require(raw.len() <= 4096)?;
    let url = Url::parse(raw.trim()).map_err(|_| bad())?;
    require(
        url.scheme() == "axxt"
            && url.host_str() == Some("pair")
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && url.path().is_empty(),
    )?;
    let field = |name: &str| -> Result<String> {
        let mut values = url.query_pairs().filter(|(k, _)| k == name);
        let s = values.next().ok_or_else(bad)?.1.into_owned();
        require(values.next().is_none())?;
        Ok(s)
    };
    let host = valid_host(&field("url")?)?.origin().ascii_serialization();
    let k = field("key")?;
    require(
        k.len() == 32
            && k.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)),
    )?;
    let account_id = if url.query_pairs().any(|(key, _)| key == "account_id") {
        field("account_id")?
    } else {
        "primary".into()
    };
    require(valid_account_id(&account_id))?;
    Ok(Pairing {
        url: host,
        certificate: field("cert")?,
        key: k,
        account_id,
    })
}
async fn reply(req: reqwest::RequestBuilder) -> Result {
    let mut r = req.send().await.map_err(|_| network())?;
    if r.status() == StatusCode::FORBIDDEN || r.status() == StatusCode::UNAUTHORIZED {
        return Err(bad());
    }
    if !r.status().is_success() {
        return Err(network());
    }
    let mut bytes = vec![];
    while let Some(b) = r.chunk().await.map_err(|_| network())? {
        if bytes.len() + b.len() > 1024 * 1024 {
            return Err(bad());
        }
        bytes.extend(b);
    }
    let mut value: Value = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    require(value["ok"] == true)?;
    Ok(value["data"].take())
}
pub async fn connect(core: &Core, raw: &str, name: &str) -> Result {
    let core = core.account_core(core.account_id())?;
    let Pairing {
        url,
        certificate,
        key,
        account_id,
    } = parse_invite(raw)?;
    require(core.companion()?.is_none())?;
    let client = link_client(&url, &certificate)?;
    let grant = reply(
        client
            .post(format!("{url}/link/enroll"))
            .header(ACCOUNT_HEADER, account_id.as_str())
            .bearer_auth(key)
            .json(&json!({"name":name})),
    )
    .await?;
    let get = |k: &str| {
        grant[k]
            .as_str()
            .filter(|t| t.len() == 32)
            .map(str::to_owned)
            .ok_or_else(bad)
    };
    let cfg = Remote {
        account_id,
        url,
        certificate,
        device_id: get("device_id")?,
        name: name.into(),
        token: get("token")?,
    };
    if let Err(e) = core.save_companion(&cfg) {
        // The local profile may have been removed or paired elsewhere during enrollment.
        let _ = reply(
            client
                .post(format!("{}/link/unpair", cfg.url))
                .header(ACCOUNT_HEADER, cfg.account_id.as_str())
                .bearer_auth(&cfg.token),
        )
        .await;
        return Err(e);
    }
    Ok(json!({"connected":true,"host":cfg.url,"name":name,"account_id":cfg.account_id}))
}
#[derive(Deserialize)]
pub struct Join {
    pairing: String,
    name: String,
}
pub async fn join(Account(core): Account, Json(data): Json<Join>) -> Response {
    if core.is_demo() {
        return fault("DEMO_ONLY", "请退出演示模式再连接到其他主机。");
    }
    response(connect(&core, &data.pairing, &data.name).await)
}
fn remote(c: &Core, path: &str) -> Result<reqwest::RequestBuilder> {
    let target = c.companion()?.ok_or_else(bad)?;
    remote_request(&target, path)
}
fn remote_request(target: &Remote, path: &str) -> Result<reqwest::RequestBuilder> {
    require(valid_account_id(&target.account_id))?;
    let client = link_client(&target.url, &target.certificate)?;
    Ok(client
        .post(format!("{}/link/{path}", target.url))
        .header(ACCOUNT_HEADER, target.account_id.as_str())
        .bearer_auth(&target.token))
}
pub async fn poll(Account(core): Account) -> Response {
    match remote(&core, "pending") {
        Ok(builder) => response(reply(builder).await),
        Err(e) => response(Err(e)),
    }
}
pub async fn forget(Account(core): Account) -> Response {
    let target = match core.companion() {
        Ok(Some(target)) => target,
        Ok(None) => return ok(json!({"removed":true,"remote_revoked":false})),
        Err(e) => return response(Err(e)),
    };
    let revoked = if let Ok(req) = remote_request(&target, "unpair") {
        reply(req).await.is_ok()
    } else {
        false
    };
    response(
        core.forget_device(&target)
            .map(|_| json!({"removed":true,"remote_revoked":revoked})),
    )
}
// A slow file selection/upload must never be forwarded to a replacement host.
pub(super) struct Destination(Core, Remote);
impl FromRequestParts<App> for Destination {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        app: &App,
    ) -> std::result::Result<Self, Response> {
        let Account(core) = Account::from_request_parts(parts, app).await?;
        let remote = core
            .companion()
            .and_then(|r| r.ok_or_else(bad))
            .map_err(|e| response(Err(e)))?;
        Ok(Self(core, remote))
    }
}
pub async fn upload(
    Destination(core, target): Destination,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if id.len() != 32
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
        return response(Err(bad()));
    }
    if !core.companion().is_ok_and(|c| c.as_ref() == Some(&target)) {
        return fault("STALE", "设备连接已改变，请刷新后重试。");
    }
    let Ok(req) = remote_request(&target, &format!("answer/{id}")) else {
        return response(Err(bad()));
    };
    let req = if headers.get("x-axxt-decline").is_some_and(|h| h == "1") {
        req.header("X-Axxt-Decline", "1")
    } else if headers.get("x-axxt-location").is_some_and(|h| h == "1") {
        if body.len() > 2048 {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        }
        req.header("X-Axxt-Location", "1").body(body)
    } else {
        let Ok(name) = filename(&headers) else {
            return response(Err(bad()));
        };
        req.header("X-Axxt-File", B64.encode(name)).body(body)
    };
    response(reply(req).await)
}
pub async fn local_position(
    Account(core): Account,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    response(
        tokio::task::spawn_blocking(move || core.fulfill_location(None, &id, &body))
            .await
            .unwrap_or_else(|_| Err(bad())),
    )
}
fn decode(bytes: Bytes) -> Result {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let img = reader
        .decode()
        .map_err(|_| bad())?
        .thumbnail(2000, 2000)
        .into_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(img);
    for grid in prepared.detect_grids() {
        if let Ok((_, pairing)) = grid.decode()
            && let Ok(target) = parse_invite(&pairing)
        {
            return Ok(json!({"pairing":pairing,"host":target.url,"account_id":target.account_id}));
        }
    }
    Err(Problem::new("QR", "未找到有效的设备配对码。"))
}
pub async fn scan(body: Bytes) -> Response {
    if body.len() > 12 * 1024 * 1024 {
        return fault("TOO_LARGE", "二维码图片请小于 12 MiB。");
    }
    response(
        tokio::task::spawn_blocking(move || decode(body))
            .await
            .unwrap_or_else(|_| Err(bad())),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn legacy_device_routes_to_primary_and_tokens_cannot_change_profiles() {
        let server = Core::demo().unwrap();
        let primary = server.account_core("primary").unwrap();
        let other = server.account_core("demo2").unwrap();
        let endpoint = Endpoint::lan(&server, SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let ticket = endpoint
            .ticket(&primary)
            .unwrap()
            .replace("&account_id=primary", "");
        let invite = parse_invite(&ticket).unwrap();
        assert_eq!(invite.account_id, "primary");
        assert_eq!(
            server.call("account_switch", json!({"account_id":"demo2"}))["ok"],
            true
        );
        let client = link_client(&invite.url, &invite.certificate).unwrap();
        let req = |path: &str, token: &str| {
            client
                .post(format!("{}/link/{path}", invite.url))
                .bearer_auth(token)
        };
        let grant = reply(req("enroll", &invite.key).json(&json!({"name":"旧客户端"})))
            .await
            .unwrap();
        let token = grant["token"].as_str().unwrap();
        let legacy: Remote = serde_json::from_value(json!({
            "url": invite.url, "certificate":invite.certificate,"name":"旧客户端",
            "device_id":grant["device_id"],"token":token
        }))
        .unwrap();
        assert_eq!(legacy.account_id, "primary");
        assert!(reply(req("pending", token)).await.is_ok());
        let other_grant = other.enroll(&other.invite().unwrap(), "另一台").unwrap();
        let other_token = other_grant["token"].as_str().unwrap();
        for path in ["pending", "unpair"] {
            assert_eq!(
                req(path, token)
                    .header(ACCOUNT_HEADER, "demo2")
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
            assert_eq!(
                req(path, other_token).send().await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
        }
        assert!(
            reply(req("pending", other_token).header(ACCOUNT_HEADER, "demo2"))
                .await
                .is_ok()
        );
        assert!(reply(req("unpair", token)).await.is_ok());
        assert!(primary.pending(token).is_err());
        assert!(other.pending(other_token).is_ok());
    }

    #[tokio::test]
    async fn secure_link() {
        let server = Core::demo().unwrap();
        let phone = Core::demo().unwrap();
        let endpoint = Endpoint::lan(&server, SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let code = endpoint.ticket(&server).unwrap();
        connect(&phone, &code, "测试平板").await.unwrap();
        assert!(
            connect(&Core::demo().unwrap(), &code, "重放")
                .await
                .is_err()
        );
        let d = reply(remote(&phone, "pending").unwrap()).await.unwrap();
        let id = d["device"]["id"].as_str().unwrap();
        let task = server.call("request_file", json!({"device_id":id,"reason":"测试回传"}));
        let key = task["data"]["request_id"].as_str().unwrap();
        let req = remote(&phone, &format!("answer/{key}"))
            .unwrap()
            .header("X-Axxt-File", B64.encode("测试.pdf"))
            .body("example");
        assert_eq!(reply(req).await.unwrap()["state"], "received");
        assert_eq!(
            server.call("inbox", json!({}))["data"]["files"][0]["bytes"],
            7
        );
        assert!(reply(remote(&phone, "../mcp").unwrap()).await.is_err());
        server.revoke(id).unwrap();
        assert!(reply(remote(&phone, "pending").unwrap()).await.is_err());
    }
}
