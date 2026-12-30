use super::*;
const TARGET: &str = "X-Axxt-Target";

#[tokio::test]
async fn delivery_uses_pinned_tls_and_an_unlogged_companion_in_both_directions() {
    let server = Core::demo().unwrap();
    let host = Local::start(
        &server,
        Options {
            lan: Some("127.0.0.1:0".parse().unwrap()),
            ..Default::default()
        },
    )
    .await;
    let temp = tempfile::tempdir().unwrap();
    let device =
        Core::new(Paths::new(temp.path().join("account"), temp.path().join("downloads")).unwrap());
    let phone = Local::start(&device, Options::default()).await;
    let ticket = data(
        host.post("/api/invite")
            .header(ACCOUNT, "demo2")
            .json(&json!({})),
    )
    .await;
    data(
        phone
            .post("/api/link/join")
            .json(&json!({"name":"手机","pairing":ticket["pairing"]})),
    )
    .await;
    let remote = device.companion().unwrap().unwrap();
    assert_eq!(remote.account_id, "demo2");
    let local = |path: &str| {
        phone
            .post(&format!("/api/delivery/{path}"))
            .header(ACCOUNT, "primary")
            .header(TARGET, &remote.device_id)
    };
    assert_eq!(body(phone.post("/api/delivery/list")).await["ok"], false);
    assert_eq!(
        body(local("list").header(TARGET, "wrong")).await["ok"],
        false
    );
    let document = data(host.tool(
        "download",
        json!({"account_id":"demo2","course":"11:21","file_id":"87"}),
    ))
    .await;
    let mut args = json!({"account_id":"demo2","device_id":remote.device_id,"offline_id":document["offline_id"]});
    let preview = data(host.tool("delivery_offer", args.clone())).await;
    assert_eq!(data(local("list")).await["items"], json!([]));
    args["confirmation"] = preview["confirmation"].clone();
    let offer = data(host.tool("delivery_offer", args)).await;
    let id = offer["delivery_id"].as_str().unwrap();
    let queue = data(local("list")).await;
    assert_eq!(queue["items"][0], offer);
    assert!(!queue.to_string().contains(&remote.token));
    assert!(!queue.to_string().contains(&host.key));
    assert!(
        !queue
            .to_string()
            .contains(document["offline_id"].as_str().unwrap())
    );
    let get = || {
        phone
            .get(&format!("/api/delivery/file/{id}"))
            .header(ACCOUNT, "primary")
            .header(TARGET, &remote.device_id)
    };
    assert_eq!(body(get()).await["ok"], false);
    let accepted = data(local(&format!("receive/{id}")).json(&offer["file"])).await;
    assert_eq!(accepted["confirmed"], true);
    assert_eq!(accepted["delivery"]["state"], "received");
    let record = data(local("list")).await;
    assert_eq!(record["receipts"][0]["offset"], 5);
    assert_eq!(
        body(local(&format!("keep/{id}"))).await["error"]["code"],
        "LOGIN_REQUIRED"
    );
    assert_eq!(
        get().send().await.unwrap().bytes().await.unwrap().as_ref(),
        b"hello"
    );
    assert_eq!(
        data(host.tool("delivery_status", json!({}))).await["items"],
        json!([])
    );
    assert_eq!(
        data(host.tool(
            "delivery_status",
            json!({"account_id":"demo2","delivery_id":id})
        ))
        .await["state"],
        "received"
    );

    // Reuse a basename, including Chinese UTF-8. More than one part crosses the TLS boundary.
    let payload = vec![b'k'; axxt_core::DELIVERY_CHUNK + 33];
    let attachment = |operation: &str| {
        local(operation)
            .header("X-Axxt-File", B64.encode("课程讲义.txt"))
            .body(payload.clone())
    };
    let descriptor = data(attachment("inspect")).await;
    let offer = data(local("propose").json(&descriptor)).await;
    let request = offer["delivery_id"].as_str().unwrap();
    let send = || attachment(&format!("send/{request}"));
    assert_eq!(body(send()).await["ok"], false);
    let decision = json!({"account_id":"demo2","delivery_id":request,"decision":"accept","sha256":descriptor["sha256"]});
    data(host.tool("delivery_decide", decision)).await;
    assert_eq!(
        body(
            local(&format!("send/{request}"))
                .header("X-Axxt-File", B64.encode("课程讲义.txt"))
                .body("wrong")
        )
        .await["ok"],
        false
    );
    assert_eq!(data(send()).await["state"], "received");
    assert_eq!(data(send()).await["state"], "received");
    let items = data(host.tool("offline_files", json!({"account_id":"demo2"}))).await;
    assert_eq!(items["total"], 2);
    let outcome = data(host.tool(
        "delivery_status",
        json!({"account_id":"demo2","delivery_id":request}),
    ))
    .await;
    assert_eq!(outcome["file"]["sha256"], descriptor["sha256"]);
    assert!(
        outcome["saved_name"]
            .as_str()
            .unwrap()
            .ends_with("-课程讲义.txt")
    );
    assert_eq!(
        data(host.tool("offline_files", json!({}))).await["total"],
        0
    );
    let private = host
        .get(&format!(
            "/api/offline/{}",
            outcome["offline_id"].as_str().unwrap()
        ))
        .header(ACCOUNT, "demo2");
    assert_eq!(
        private
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .as_ref(),
        payload
    );
    assert_eq!(data(local(&format!("clear/{id}"))).await["cleared"], true);
    assert_eq!(body(get()).await["ok"], false);
    data(phone.post("/api/link/forget").header(ACCOUNT, "primary")).await;
    assert_eq!(body(local("list")).await["ok"], false);
    assert_eq!(
        data(host.tool("devices", json!({"account_id":"demo2"}))).await["items"],
        json!([])
    );
}
