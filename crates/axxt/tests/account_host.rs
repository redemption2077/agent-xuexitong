//! Loopback only. A simulated host and temporary device exercise the public HTTP boundaries.
use axxt::{Host, Options};
use axxt_core::{Core, Paths, random_id};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

const ACCOUNT: &str = "X-Axxt-Account";

struct Local {
    root: String,
    key: String,
    http: Client,
    server: tokio::task::JoinHandle<axxt_core::Result<()>>,
}

impl Drop for Local {
    fn drop(&mut self) {
        self.server.abort();
    }
}

async fn body(request: RequestBuilder) -> Value {
    request.send().await.unwrap().json().await.unwrap()
}

async fn data(request: RequestBuilder) -> Value {
    let mut reply = body(request).await;
    assert_eq!(reply["ok"], true, "{}", reply["error"]);
    reply["data"].take()
}

impl Local {
    async fn start(core: &Core, opts: Options) -> Self {
        let key = random_id().unwrap();
        let host = Host::bind(
            core.clone(),
            "127.0.0.1:0".parse().unwrap(),
            key.clone(),
            opts,
        )
        .await
        .unwrap();
        Self {
            root: host.origin.clone(),
            key,
            http: Client::builder().no_proxy().build().unwrap(),
            server: tokio::spawn(host.run()),
        }
    }
    fn get(&self, path: &str) -> RequestBuilder {
        self.http
            .get(format!("{}{path}", self.root))
            .bearer_auth(&self.key)
    }
    fn post(&self, path: &str) -> RequestBuilder {
        self.http
            .post(format!("{}{path}", self.root))
            .bearer_auth(&self.key)
    }
    fn tool(&self, name: &str, args: Value) -> RequestBuilder {
        self.post(&format!("/api/tool/{name}")).json(&args)
    }
    fn mcp(&self, method: &str, params: Value) -> RequestBuilder {
        self.post("/mcp")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-11-25")
            .json(&json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
    }
    async fn select(&self, id: &str) {
        let result = data(self.tool("account_switch", json!({"account_id":id}))).await;
        assert_eq!(result["active_id"], id);
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[tokio::test]
async fn profile_headers_scope_info_qr_uploads_and_account_locks() {
    use std::{fs::OpenOptions, io::Write};
    let root = Core::demo().unwrap();
    let a = root.account_core("primary").unwrap();
    let b = root.account_core("demo2").unwrap();
    let server = Local::start(&root, Options::default()).await;
    assert_eq!(data(server.get("/api/info")).await["account_id"], "primary");
    server.select("demo2").await;
    let info = data(server.get("/api/info")).await;
    assert_eq!(info["account_id"], "demo2");
    assert_eq!(info["status"], b.call("status", json!({})));
    let first = data(server.get("/api/info").header(ACCOUNT, "primary")).await;
    assert_eq!(first["account_id"], "primary");
    assert_eq!(first["status"], a.call("status", json!({})));
    assert_ne!(
        first["status"]["data"]["account"],
        info["status"]["data"]["account"]
    );

    // A new login challenge belongs to an empty profile, never an unrelated active login.
    let fresh = data(server.tool("account_create", json!({"name":"空白扫码测试"}))).await;
    let empty_id = fresh["id"].as_str().unwrap();
    let empty = root.account_core(empty_id).unwrap();
    let challenge = random_id().unwrap();
    let state = json!({"at":now(),"uuid":"fake","enc":"test","cookies":[],"approved":false,"ext":"png","challenge":challenge});
    let pixel = b"\x89PNG\r\n\x1a\ndemo";
    for (name, bytes) in [
        ("rust-qr-session.json", serde_json::to_vec(&state).unwrap()),
        ("login-qr.png", pixel.to_vec()),
    ] {
        let mut opts = OpenOptions::new();
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        opts.create_new(true)
            .write(true)
            .open(empty.paths().root().join(name))
            .unwrap()
            .write_all(&bytes)
            .unwrap();
    }
    let stale = server
        .get("/api/qr")
        .header(ACCOUNT, empty_id)
        .header("X-Axxt-Challenge", random_id().unwrap());
    assert_eq!(body(stale).await["error"]["code"], "QR_CHANGED");
    assert_eq!(
        body(server.get("/api/qr").header(ACCOUNT, empty_id)).await["error"]["code"],
        "QR_CHANGED"
    );
    let image = server
        .get("/api/qr")
        .header(ACCOUNT, empty_id)
        .header("X-Axxt-Challenge", challenge)
        .send()
        .await
        .unwrap();
    assert_eq!(image.headers()["content-type"], "image/png");
    assert_eq!(image.bytes().await.unwrap().as_ref(), pixel);
    assert_eq!(body(server.get("/api/qr")).await["error"]["code"], "NO_QR");
    let upload = || {
        server
            .post("/api/stage")
            .header("X-Axxt-File", B64.encode("file.pdf"))
            .body("demo")
    };
    for id in ["", "../primary", "a_0123456789abcdef01234567"] {
        assert_eq!(body(upload().header(ACCOUNT, id)).await["ok"], false);
    }
    assert_eq!(
        body(upload().header(ACCOUNT, "primary").header(ACCOUNT, "demo2")).await["ok"],
        false
    );
    let conflict = server
        .tool("inbox", json!({"account_id":"primary"}))
        .header(ACCOUNT, "demo2");
    assert_eq!(body(conflict).await["error"]["code"], "INVALID_INPUT");
    let guard = a.lock_account().unwrap();
    assert_eq!(
        body(upload().header(ACCOUNT, "primary")).await["error"]["code"],
        "BUSY"
    );
    assert_eq!(data(upload()).await["name"], "file.pdf");
    drop(guard);
    assert_eq!(
        data(server.tool("inbox", json!({"account_id":"primary"}))).await["files"],
        json!([])
    );
    assert_eq!(
        data(server.tool("inbox", json!({}))).await["files"][0]["name"],
        "file.pdf"
    );
    assert_eq!(
        data(upload().header(ACCOUNT, "primary")).await["name"],
        "file.pdf"
    );
    assert_eq!(a.operator_key().unwrap(), b.operator_key().unwrap());
    data(server.post("/api/role").json(&true)).await;
    assert!(a.companion_mode().unwrap() && b.companion_mode().unwrap());
    assert!(!b.paths().root().join("operator.json").exists());
}

#[tokio::test]
async fn read_only_http_and_mcp_reject_writes_even_inside_batches() {
    let core = Core::demo().unwrap();
    let read = Local::start(
        &core,
        Options {
            read_only: true,
            ..Default::default()
        },
    )
    .await;
    let list = body(read.mcp("tools/list", json!({}))).await;
    let items = list["result"]["tools"].as_array().unwrap();
    assert!(
        items
            .iter()
            .all(|t| t["annotations"]["readOnlyHint"] == true)
    );
    for name in [
        "ax_accounts",
        "ax_batch_read",
        "ax_batch_status",
        "ax_offline_files",
        "ax_offline_read",
        "ax_delivery_status",
    ] {
        assert!(items.iter().any(|t| t["name"] == name));
    }
    for name in [
        "account_switch",
        "account_create",
        "account_rename",
        "account_remove",
        "batch_cancel",
        "batch_confirm",
        "batch_prepare",
        "login_qr",
        "import_session",
        "operator_key",
        "credentials",
        "offline_stage",
        "offline_remove",
        "delivery_offer",
        "delivery_decide",
    ] {
        let mcp_name = format!("ax_{name}");
        assert!(!items.iter().any(|t| t["name"] == mcp_name));
        let args = json!({"account_id":"demo2"});
        assert_eq!(
            read.tool(name, args.clone()).send().await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        let result = body(read.mcp("tools/call", json!({"name":mcp_name,"arguments":args}))).await;
        assert!(result["error"].is_object(), "{name}");
    }
    for path in [
        "/api/stage",
        "/api/role",
        "/api/invite",
        "/api/revoke/test",
        "/api/position/test",
        "/api/link/join",
        "/api/link/answer/test",
        "/api/delivery/list",
        "/api/delivery/send/test",
        "/api/delivery/propose",
        "/link/delivery/list",
        "/link/enroll",
    ] {
        assert_eq!(
            read.post(path).send().await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        read.get("/api/qr").send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    let query = json!({"items":[
        {"account_id":"primary","tool":"status","args":{}},
        {"account_id":"demo2","tool":"status","args":{}}
    ]});
    let output = data(read.tool("batch_read", query.clone())).await;
    assert_eq!(output["status"], "completed");
    assert_eq!(output["items"][1]["account_id"], "demo2");
    let rpc = body(read.mcp(
        "tools/call",
        json!({"name":"ax_batch_read","arguments":query}),
    ))
    .await;
    assert_eq!(rpc["result"]["structuredContent"]["data"], output);
    let absent = json!({"account_id":"a_0123456789abcdef01234567","tool":"status","args":{}});
    for (rows, status, is_error) in [
        (json!([absent]), "failed", true),
        (
            json!([absent,{"account_id":"primary","tool":"status","args":{}}]),
            "partial",
            false,
        ),
    ] {
        let params = json!({"items":rows});
        let http = body(read.tool("batch_read", params.clone())).await;
        assert_eq!(http["ok"], !is_error);
        assert_eq!(http["data"]["status"], status);
        assert_eq!(http["data"]["complete"], false);
        let rpc = body(read.mcp(
            "tools/call",
            json!({"name":"ax_batch_read","arguments":params}),
        ))
        .await;
        assert_eq!(rpc["result"]["isError"], is_error);
        assert_eq!(rpc["result"]["structuredContent"], http);
    }
    for name in [
        "logout",
        "account_switch",
        "batch_confirm",
        "import_session",
        "batch_read",
    ] {
        let nested = json!({"items":[{"account_id":"primary","tool":name,"args":{}}]});
        assert_eq!(
            body(read.tool("batch_read", nested.clone())).await["ok"],
            false
        );
        let rpc = body(read.mcp(
            "tools/call",
            json!({"name":"ax_batch_read","arguments":nested}),
        ))
        .await;
        assert_eq!(rpc["result"]["isError"], true);
    }
    assert_eq!(
        data(read.tool("accounts", json!({}))).await["active_id"],
        "primary"
    );
    assert_eq!(
        data(read.tool("status", json!({}))).await["stored_session"],
        true
    );

    let full = Local::start(&core, Options::default()).await;
    let list = body(full.mcp("tools/list", json!({}))).await;
    let items = list["result"]["tools"].as_array().unwrap();
    for name in [
        "ax_account_switch",
        "ax_account_remove",
        "ax_batch_prepare",
        "ax_batch_cancel",
        "ax_batch_confirm",
    ] {
        let tool = items.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], false);
        if matches!(name, "ax_batch_confirm" | "ax_account_remove") {
            assert_eq!(tool["annotations"]["destructiveHint"], true);
        }
    }
}

#[tokio::test]
async fn a_paired_device_stays_with_its_inviting_profile() {
    let core = Core::demo().unwrap();
    let host = Local::start(
        &core,
        Options {
            lan: Some("127.0.0.1:0".parse().unwrap()),
            ..Default::default()
        },
    )
    .await;
    let folder = tempfile::tempdir().unwrap();
    let device =
        Core::new(Paths::new(folder.path().join("phone"), folder.path().join("files")).unwrap());
    let phone = Local::start(&device, Options::default()).await;

    // Neither the phone's primary account nor the host's current selection is the inviter.
    let invitation = data(
        host.post("/api/invite")
            .header(ACCOUNT, "demo2")
            .json(&json!({})),
    )
    .await;
    let pairing = invitation["pairing"].as_str().unwrap();
    assert!(pairing.contains("account_id=demo2"));
    assert!(!pairing.contains(&host.key));
    let join = |s: &str| {
        phone
            .post("/api/link/join")
            .json(&json!({"pairing":s,"name":"测试手机"}))
    };
    assert_eq!(
        body(join(&pairing.replace("demo2", "primary"))).await["ok"],
        false
    );
    assert_eq!(
        body(join(&format!("{pairing}&account_id=primary"))).await["ok"],
        false
    );
    data(join(pairing)).await;
    let info = data(phone.get("/api/info")).await;
    assert_eq!(info["remote"]["account_id"], "demo2");
    let remote = device.companion().unwrap().unwrap();
    assert!(!info.to_string().contains(&remote.token));
    assert!(!info.to_string().contains(&remote.certificate));
    assert_eq!(
        data(host.tool("devices", json!({}))).await["items"],
        json!([])
    );
    let devices = data(host.tool("devices", json!({"account_id":"demo2"}))).await;
    assert_eq!(devices["items"][0]["id"], remote.device_id);
    assert!(
        !core
            .account_core("demo2")
            .unwrap()
            .paths()
            .root()
            .join("link-certificate.json")
            .exists()
    );
    host.select("demo2").await;
    let request = data(host.tool(
        "request_file",
        json!({"device_id":remote.device_id,"reason":"离线测试"}),
    ))
    .await;
    host.select("primary").await;
    let poll = || phone.post("/api/link/poll");
    let id = request["request_id"].as_str().unwrap();
    assert_eq!(data(poll()).await["items"][0]["request_id"], id);
    let revoke = || host.post(&format!("/api/revoke/{}", remote.device_id));
    assert_eq!(body(revoke()).await["error"]["code"], "NOT_FOUND");
    let answer = |id: &str| phone.post(&format!("/api/link/answer/{id}"));
    let upload = answer(id)
        .header("X-Axxt-File", B64.encode("test.pdf"))
        .body("test");
    assert_eq!(data(upload).await["state"], "received");
    assert_eq!(
        data(host.tool("inbox", json!({}))).await["files"],
        json!([])
    );
    assert_eq!(
        data(host.tool("inbox", json!({"account_id":"demo2"}))).await["files"][0]["name"],
        "test.pdf"
    );

    let location = |device: &str| {
        host.tool(
            "request_location",
            json!({
                "account_id":"demo2","course":"11:21","activity_id":"55","device_id":device
            }),
        )
    };
    let point = json!({"source":"device","system":"wgs84","longitude":116.40123,"latitude":39.91673,"accuracy_m":25,"measured_at":now()});
    let on_host = data(location("")).await;
    let on_phone = data(location(&remote.device_id)).await;
    let local_id = on_host["request_id"].as_str().unwrap();
    let phone_id = on_phone["request_id"].as_str().unwrap();
    let publish = |id: &str| host.post(&format!("/api/position/{id}")).json(&point);
    let share = |id: &str| answer(id).header("X-Axxt-Location", "1").json(&point);
    assert_eq!(body(share(local_id)).await["ok"], false);
    assert_eq!(body(publish(local_id)).await["ok"], false);
    assert_eq!(
        body(publish(phone_id).header(ACCOUNT, "demo2")).await["ok"],
        false
    );
    assert_eq!(
        data(publish(local_id).header(ACCOUNT, "demo2")).await["state"],
        "received"
    );
    assert_eq!(data(share(phone_id)).await["state"], "received");
    assert_eq!(body(share(phone_id)).await["ok"], false);
    assert!(
        !data(host.tool("transfer_status", json!({"account_id":"demo2"})))
            .await
            .to_string()
            .contains("116.40123")
    );
    assert_eq!(
        data(revoke().header(ACCOUNT, "demo2")).await["revoked"],
        true
    );
    assert_eq!(body(poll()).await["ok"], false);
    assert_eq!(
        data(phone.post("/api/link/forget")).await["remote_revoked"],
        false
    );
    assert!(device.companion().unwrap().is_none());
}

#[tokio::test]
async fn delayed_upload_pins_the_account_before_reading_the_body() {
    use std::time::Duration;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
    };
    let core = Core::demo().unwrap();
    let host = Local::start(&core, Options::default()).await;
    let address = host.root.trim_start_matches("http://");
    let mut socket = TcpStream::connect(address).await.unwrap();
    // Hyper sends this interim response when Axum begins extracting bytes, after Account.
    let headers = format!(
        "POST /api/stage HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nX-Axxt-File: {}\r\nContent-Length: 4\r\nExpect: 100-continue\r\nConnection: close\r\n\r\n",
        host.key,
        B64.encode("original.pdf")
    );
    socket.write_all(headers.as_bytes()).await.unwrap();
    let mut interim = [0u8; 25];
    tokio::time::timeout(Duration::from_secs(5), socket.read_exact(&mut interim))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
    host.select("demo2").await;
    socket.write_all(b"data").await.unwrap();
    let mut response = String::new();
    tokio::time::timeout(Duration::from_secs(5), socket.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(response.starts_with("HTTP/1.1 200"));
    assert_eq!(
        data(host.tool("inbox", json!({}))).await["files"],
        json!([])
    );
    assert_eq!(
        data(host.tool("inbox", json!({"account_id":"primary"}))).await["files"][0]["name"],
        "original.pdf"
    );
}

#[tokio::test]
async fn mcp_batches_stay_bound_and_return_structured_errors() {
    let core = Core::demo().unwrap();
    let host = Local::start(&core, Options::default()).await;
    let call = |name: &str, args: Value| {
        host.mcp(
            "tools/call",
            json!({
                "name":format!("ax_{name}"),"arguments":args
            }),
        )
    };
    let mut revisions = serde_json::Map::new();
    for account in ["primary", "demo2"] {
        let r = body(call(
            "assignment",
            json!({"account_id":account,"course":"11:21","work_id":"81","open_form":true}),
        ))
        .await;
        let rev = &r["result"]["structuredContent"]["data"]["revision"];
        assert!(rev.is_string());
        revisions.insert(account.to_string(), rev.clone());
    }
    assert_ne!(revisions["primary"], revisions["demo2"]);
    let item = |account: &str| {
        let revision = revisions.get(account).unwrap_or(&revisions["primary"]);
        json!({
            "account_id":account,"tool":"prepare_homework",
            "args":{"course":"11:21","work_id":"81","revision":revision,"mode":"submit","answers":{"41":"B","42":"演示"}}
        })
    };
    let invalid = body(call(
        "batch_prepare",
        json!({"items":[item("primary"),item("a_0123456789abcdef01234567")]}),
    ))
    .await;
    assert_eq!(invalid["result"]["isError"], true);
    assert_eq!(
        invalid["result"]["structuredContent"]["data"]["status"],
        "failed"
    );
    let preview = body(call(
        "batch_prepare",
        json!({"items":[item("primary"),item("demo2")]}),
    ))
    .await;
    let batch = &preview["result"]["structuredContent"]["data"];
    assert_eq!(batch["status"], "pending");
    assert!(
        batch["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["preview"].get("ticket").is_none())
    );
    host.select("demo2").await;
    let approve = json!({"batch_id":batch["batch_id"],"target":batch["target"]});
    let response = body(call("batch_confirm", approve.clone())).await;
    let receipt = &response["result"]["structuredContent"]["data"];
    assert_eq!(receipt["status"], "completed");
    for (index, id) in ["primary", "demo2"].iter().enumerate() {
        assert_eq!(receipt["items"][index]["account_id"], *id);
        assert_eq!(receipt["items"][index]["status"], "verified");
    }
    assert_eq!(
        body(call("batch_confirm", approve)).await["result"]["isError"],
        true
    );
}

#[tokio::test]
async fn switching_away_from_an_unavailable_default_never_falls_back_silently() {
    let core = Core::demo().unwrap();
    let host = Local::start(&core, Options::default()).await;
    host.select("demo2").await;
    let profile = core.account_core("demo2").unwrap();
    let path = profile.paths().root();
    std::fs::rename(path, path.with_file_name("offline")).unwrap();
    assert_eq!(body(host.tool("status", json!({}))).await["ok"], false);
    assert_eq!(
        data(host.tool("accounts", json!({}))).await["active_id"],
        "demo2"
    );
    assert_eq!(
        data(host.tool("status", json!({"account_id":"primary"}))).await["stored_session"],
        true
    );
    host.select("primary").await;
    assert_eq!(data(host.get("/api/info")).await["account_id"], "primary");
    assert!(!path.exists());
}

#[path = "account_host/delivery.rs"]
mod delivery;
