//! Authenticated local application and Streamable HTTP host.
#![forbid(unsafe_code)]
mod companion;
pub mod mcp;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, FromRequest, FromRequestParts, Path, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axxt_core::{Core, Problem, Result, VERSION, account_scoped, tools};
use companion::Endpoint;
use mcp::Service;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use serde_json::{Value, json};
use std::{
    net::{SocketAddr, SocketAddrV4, UdpSocket},
    sync::Arc,
};
use subtle::ConstantTimeEq;
use tokio::{net::TcpListener, sync::Mutex};
use url::Url;

#[derive(Clone)]
struct App {
    service: Service,
    links: Arc<Mutex<Option<Endpoint>>>,
    key: Arc<str>,
    hosts: Vec<String>,
    origins: Vec<String>,
    read_only: bool,
    embedded: bool,
    local: bool,
}

const ACCOUNT_HEADER: &str = "x-axxt-account";

fn account_header(headers: &HeaderMap) -> Result<Option<&str>> {
    let mut values = headers.get_all(ACCOUNT_HEADER).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    value
        .to_str()
        .ok()
        .filter(|v| !v.is_empty() && values.next().is_none())
        .map(Some)
        .ok_or_else(|| Problem::new("INVALID_INPUT", "请指定唯一、有效的账号编号。"))
}

// Resolve before Axum reads the request body. Even a long upload started without an
// explicit account must stay in the profile selected when its headers arrived.
struct Account(Core);
impl Account {
    fn resolve(headers: &HeaderMap, host: &Core) -> Result<Self> {
        let id = account_header(headers)?.unwrap_or(host.account_id());
        host.account_core(id).map(Self)
    }
}
impl FromRequestParts<App> for Account {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        app: &App,
    ) -> std::result::Result<Self, Response> {
        Self::resolve(&parts.headers, &app.service.core).map_err(|e| response(Err(e)))
    }
}

#[derive(Default, Clone)]
pub struct Options {
    pub read_only: bool,
    pub public_origin: Option<String>,
    pub lan: Option<SocketAddrV4>,
    pub container: bool,
    pub embedded: bool,
}
pub struct Host {
    listener: TcpListener,
    router: Router,
    pub address: SocketAddr,
    pub origin: String,
    key: String,
}
fn ok(data: Value) -> Response {
    Json(json!({"ok":true,"data":data})).into_response()
}
fn fault(code: &'static str, msg: &'static str) -> Response {
    response(Err(Problem::new(code, msg)))
}
fn response(r: Result) -> Response {
    match r {
        Ok(v) => ok(v),
        Err(e) if e.code == "FORBIDDEN" => {
            (StatusCode::FORBIDDEN, Json(e.response())).into_response()
        }
        Err(e) => Json(e.response()).into_response(),
    }
}

async fn boundary(State(app): State<App>, request: Request, next: Next) -> Response {
    let h = request.headers();
    let host = h
        .get("host")
        .and_then(|v| v.to_str().ok())
        .or_else(|| request.uri().authority().map(|v| v.as_str()));
    if !host.is_some_and(|s| app.hosts.iter().any(|v| v.eq_ignore_ascii_case(s))) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(origin) = h.get(header::ORIGIN)
        && !app
            .origins
            .iter()
            .any(|s| s.as_bytes() == origin.as_bytes())
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut res = next.run(request).await;
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'self'; script-src 'self'; connect-src 'self'; style-src 'self'; frame-ancestors 'none'; object-src 'none'; base-uri 'none'; form-action 'self'; img-src 'self' data: blob: https://tile.openstreetmap.org"));
    res
}
async fn auth(State(app): State<App>, request: Request, next: Next) -> Response {
    let got = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or("");
    if !bool::from(got.as_bytes().ct_eq(app.key.as_bytes())) {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
        )
            .into_response();
    }
    next.run(request).await
}
fn address_hint() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // Route lookup only. No datagram is sent.
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(v) if v.ip().is_private() => Some(format!("{}:6177", v.ip())),
        _ => None,
    }
}
async fn info(State(app): State<App>, Account(core): Account) -> Response {
    let items = tools()
        .iter()
        .filter(|t| app.service.enabled(t.name))
        .collect::<Vec<_>>();
    let remote = core.companion().ok().flatten().map(
        |r| json!({"url":r.url,"name":r.name,"device_id":r.device_id,"account_id":r.account_id}),
    );
    let host = app.links.lock().await.as_ref().map(|v| v.origin.clone());
    let status = app
        .service
        .invoke("status".into(), json!({"account_id":core.account_id()}))
        .await;
    ok(
        json!({"account_id":core.account_id(),"tools":items,"version":VERSION,"status":status,"demo":core.is_demo(),"read_only":app.read_only,"embedded":app.embedded,"local":app.local,"os":std::env::consts::OS,
        "companion_only":app.local&&core.companion_mode().unwrap_or(false),"remote":remote,"pair_host":host,"lan_hint":if app.local{address_hint()}else{None}}),
    )
}
async fn role(State(app): State<App>, Json(enabled): Json<bool>) -> Response {
    response(
        app.service
            .core
            .set_companion_mode(enabled)
            .map(|_| json!({"companion_only":enabled})),
    )
}
async fn call(State(app): State<App>, Path(name): Path<String>, req: Request) -> Response {
    if !app.service.enabled(&name) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Global operations and an explicit JSON account must still work when the default
    // profile is unavailable. Only use the snapshot for an implicit or header-based call.
    let explicit = req.headers().contains_key(ACCOUNT_HEADER);
    let fallback =
        account_scoped(&name).then(|| Account::resolve(req.headers(), &app.service.core));
    let Json(mut args) = match Json::<Value>::from_request(req, &app).await {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    if let Some(scope) = fallback
        && let Some(obj) = args.as_object_mut()
        && (explicit || !obj.contains_key("account_id"))
    {
        let Account(core) = match scope {
            Ok(c) => c,
            Err(e) => return response(Err(e)),
        };
        if obj
            .get("account_id")
            .is_some_and(|id| id != core.account_id())
        {
            return fault("INVALID_INPUT", "请求中的账号编号不一致。");
        }
        obj.insert("account_id".into(), json!(core.account_id()));
    }
    Json(app.service.invoke(name, args).await).into_response()
}
async fn image(Account(core): Account) -> Response {
    match core.qr_image() {
        Ok(v) => {
            let mime = if v.starts_with(b"\x89PNG") {
                "image/png"
            } else {
                "image/jpeg"
            };
            ([(header::CONTENT_TYPE, mime)], v).into_response()
        }
        Err(e) => response(Err(e)),
    }
}
async fn stage(Account(core): Account, headers: HeaderMap, body: Bytes) -> Response {
    let Ok(file) = companion::filename(&headers) else {
        return fault("BAD_FILE", "文件名无效。");
    };
    response(
        tokio::task::spawn_blocking(move || core.stage_bytes(&file, &body))
            .await
            .unwrap_or_else(|_| Err(Problem::new("IO_ERROR", "暂存失败。"))),
    )
}
fn mount(app: App, opts: &Options) -> Router {
    let mut api = Router::new()
        .route("/api/info", get(info))
        .route("/api/tool/{name}", post(call));
    if !opts.read_only {
        api = api
            .route("/api/qr", get(image))
            .route(
                "/api/position/{id}",
                post(companion::local_position).layer(DefaultBodyLimit::max(2048)),
            )
            .route(
                "/api/stage",
                post(stage).layer(DefaultBodyLimit::max(companion::LIMIT)),
            )
            .route("/api/invite", post(companion::invite))
            .route("/api/invite/cancel", post(companion::cancel))
            .route("/api/revoke/{id}", post(companion::revoke));
        if app.local {
            api = api
                .route("/api/role", post(role))
                .route("/api/link/join", post(companion::join))
                .route(
                    "/api/link/scan",
                    post(companion::scan).layer(DefaultBodyLimit::max(12 * 1024 * 1024)),
                )
                .route("/api/link/poll", post(companion::poll))
                .route("/api/link/forget", post(companion::forget))
                .route(
                    "/api/link/answer/{id}",
                    post(companion::upload).layer(DefaultBodyLimit::max(companion::LIMIT)),
                );
        }
    }
    if !opts.embedded {
        let cfg = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(1100000)
            .with_allowed_hosts(app.hosts.clone())
            .with_allowed_origins(app.origins.clone());
        let svc = app.service.clone();
        let server: StreamableHttpService<Service, LocalSessionManager> =
            StreamableHttpService::new(move || Ok(svc.clone()), Default::default(), cfg);
        api = api.route_service("/mcp", server);
    }
    let mut router = api
        .with_state(app.clone())
        .route_layer(middleware::from_fn_with_state(app.clone(), auth));
    if opts.public_origin.is_some() && !opts.read_only {
        router = router.merge(companion::routes(app.service.core.clone()));
    }
    router
        .route(
            "/",
            get(|| async { axum::response::Html(include_str!("../../../ui/index.html")) }),
        )
        .route(
            "/ui.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("../../../ui/ui.css"),
                )
            }),
        )
        .route(
            "/accounts.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("../../../ui/accounts.css"),
                )
            }),
        )
        .route(
            "/accounts.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../../../ui/accounts.js"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../../../ui/app.js"),
                )
            }),
        )
        .route(
            "/classroom.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("../../../ui/classroom.css"),
                )
            }),
        )
        .route(
            "/groups.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../../../ui/groups.js"),
                )
            }),
        )
        .route(
            "/map.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../../../ui/map.js"),
                )
            }),
        )
        .route(
            "/classroom.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../../../ui/classroom.js"),
                )
            }),
        )
        .route(
            "/exams.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../../../ui/exams.js"),
                )
            }),
        )
        .route(
            "/brand.svg",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/svg+xml")],
                    include_str!("../../../ui/brand.svg"),
                )
            }),
        )
        .route(
            "/health",
            get(|| async { Json(json!({"ok":true,"version":VERSION})) }),
        )
        .layer(middleware::from_fn_with_state(app, boundary))
}
impl Host {
    pub async fn bind(core: Core, addr: SocketAddr, key: String, opts: Options) -> Result<Self> {
        if (!addr.ip().is_loopback() && !opts.container)
            || key.len() < 32
            || (opts.lan.is_some() && (opts.public_origin.is_some() || opts.read_only))
        {
            return Err(Problem::new(
                "BAD_LISTENER",
                "主接口应绑定回环地址。局域网协作使用单独的配对地址。",
            ));
        }
        let listener = TcpListener::bind(addr).await?;
        let address = listener.local_addr()?;
        let local = format!("127.0.0.1:{}", address.port());
        let mut hosts = vec![
            local.clone(),
            format!("localhost:{}", address.port()),
            format!("[::1]:{}", address.port()),
        ];
        let mut origins = hosts
            .iter()
            .map(|s| format!("http://{s}"))
            .collect::<Vec<_>>();
        let mut origin = format!("http://{local}");
        let mut endpoint = None;
        if let Some(url) = &opts.public_origin {
            let p = Endpoint::remote(url)?;
            origin = p.origin.clone();
            let u = Url::parse(&origin)
                .map_err(|_| Problem::new("BAD_LISTENER", "HTTPS 服务地址无效。"))?;
            hosts.push(u[url::Position::BeforeHost..url::Position::AfterPort].to_owned());
            origins.push(origin.clone());
            endpoint = Some(p);
        }
        if let Some(addr) = opts.lan {
            endpoint = Some(Endpoint::lan(&core, addr).await?);
        }
        let app = App {
            service: Service::new(core, opts.read_only),
            key: key.clone().into(),
            hosts,
            origins,
            read_only: opts.read_only,
            embedded: opts.embedded,
            local: !opts.container && opts.public_origin.is_none(),
            links: Arc::new(Mutex::new(endpoint)),
        };
        Ok(Self {
            listener,
            router: mount(app, &opts),
            address,
            origin,
            key,
        })
    }
    pub fn private_url(&self) -> String {
        format!("{}/#{}", self.origin, self.key)
    }
    pub async fn run(self) -> Result<()> {
        Ok(axum::serve(self.listener, self.router).await?)
    }
}
