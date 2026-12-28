//! The LAN listener exposes only /link endpoints. The QR includes a one-time grant and
//! the certificate for this specific private IP. The phone never receives operator credentials.
use crate::{App, fault, ok, response};
use axum::{
    Json, Router,
    body::{Bytes, to_bytes},
    extract::{Path, Request, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use axxt_core::{Core, LinkCertificate, Problem, Remote, Result};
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
fn bearer(h: &HeaderMap) -> Option<&str> {
    h.get("authorization")?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .filter(|s| s.len() == 32)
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
async fn enroll(State(c): State<Core>, headers: HeaderMap, Json(data): Json<Enroll>) -> Response {
    if headers.contains_key("origin") {
        return StatusCode::FORBIDDEN.into_response();
    }
    response(c.enroll(bearer(&headers).unwrap_or_default(), &data.name))
}
async fn pending(State(c): State<Core>, headers: HeaderMap) -> Response {
    if headers.contains_key("origin") {
        return StatusCode::FORBIDDEN.into_response();
    }
    response(c.pending(bearer(&headers).unwrap_or_default()))
}
async fn drop_device(State(c): State<Core>, headers: HeaderMap) -> Response {
    if headers.contains_key("origin") {
        return StatusCode::FORBIDDEN.into_response();
    }
    response(c.unpair(bearer(&headers).unwrap_or_default()))
}
async fn receive(State(c): State<Core>, Path(id): Path<String>, req: Request) -> Response {
    static UPLOAD: Semaphore = Semaphore::const_new(2);
    if req.headers().contains_key("origin") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(token) = bearer(req.headers()).map(str::to_owned) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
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
        let mut url = Url::parse("axxt://pair").map_err(|_| bad())?;
        url.query_pairs_mut().extend_pairs([
            ("url", self.origin.as_str()),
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
pub async fn invite(State(app): State<App>, Json(input): Json<HostInput>) -> Response {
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
    let ticket = match host.ticket(&app.service.core) {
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
pub async fn revoke(State(app): State<App>, Path(id): Path<String>) -> Response {
    response(app.service.core.revoke(&id))
}
pub async fn cancel(State(app): State<App>) -> Response {
    response(
        app.service
            .core
            .cancel_invite()
            .map(|_| json!({"cancelled":true})),
    )
}

fn parse_invite(raw: &str) -> Result<(String, String, String)> {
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
    Ok((host, field("cert")?, k))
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
    let (url, certificate, code) = parse_invite(raw)?;
    require(core.companion()?.is_none())?;
    let client = link_client(&url, &certificate)?;
    let grant = reply(
        client
            .post(format!("{url}/link/enroll"))
            .bearer_auth(code)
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
        url,
        certificate,
        device_id: get("device_id")?,
        name: name.into(),
        token: get("token")?,
    };
    core.save_companion(&cfg)?;
    Ok(json!({"connected":true,"host":cfg.url,"name":name}))
}
#[derive(Deserialize)]
pub struct Join {
    pairing: String,
    name: String,
}
pub async fn join(State(app): State<App>, Json(data): Json<Join>) -> Response {
    if app.service.core.is_demo() {
        return fault("DEMO_ONLY", "请退出演示模式再连接到其他主机。");
    }
    response(connect(&app.service.core, &data.pairing, &data.name).await)
}
fn remote(c: &Core, path: &str) -> Result<reqwest::RequestBuilder> {
    let target = c.companion()?.ok_or_else(bad)?;
    let client = link_client(&target.url, &target.certificate)?;
    Ok(client
        .post(format!("{}/link/{path}", target.url))
        .bearer_auth(target.token))
}
pub async fn poll(State(app): State<App>) -> Response {
    match remote(&app.service.core, "pending") {
        Ok(builder) => response(reply(builder).await),
        Err(e) => response(Err(e)),
    }
}
pub async fn forget(State(app): State<App>) -> Response {
    let core = &app.service.core;
    let revoked = if let Ok(req) = remote(core, "unpair") {
        reply(req).await.is_ok()
    } else {
        false
    };
    response(
        core.forget()
            .map(|_| json!({"removed":true,"remote_revoked":revoked})),
    )
}
pub async fn upload(
    State(app): State<App>,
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
    let Ok(req) = remote(&app.service.core, &format!("answer/{id}")) else {
        return response(Err(bad()));
    };
    let req = if headers.get("x-axxt-decline").is_some_and(|h| h == "1") {
        req.header("X-Axxt-Decline", "1")
    } else {
        let Ok(name) = filename(&headers) else {
            return response(Err(bad()));
        };
        req.header("X-Axxt-File", B64.encode(name)).body(body)
    };
    response(reply(req).await)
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
            && let Ok((host, _, _)) = parse_invite(&pairing)
        {
            return Ok(json!({"pairing":pairing,"host":host}));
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
