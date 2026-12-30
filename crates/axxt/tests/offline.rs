//! The binary route is a narrow capability on top of operator authentication and a
//! pinned account. Even a valid operator cannot use a filename or old login to export.
use axxt::{Host, Options};
use axxt_core::{Core, random_id};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};

#[tokio::test]
async fn offline_export_rechecks_owner_file_integrity_and_read_only_boundary() {
    let app = Core::demo().unwrap();
    let fixture = app.clone();
    let output = tokio::task::spawn_blocking(move || {
        fixture.call("download", json!({"course":"11:21","file_id":"87"}))
    })
    .await
    .unwrap();
    let data = &output["data"];
    let id = data["offline_id"].as_str().unwrap();
    let name = std::path::Path::new(data["path"].as_str().unwrap());
    let key = random_id().unwrap();
    let client = Client::builder().no_proxy().build().unwrap();
    for read_only in [true, false] {
        let host = Host::bind(
            app.clone(),
            "127.0.0.1:0".parse().unwrap(),
            key.clone(),
            Options {
                read_only,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let origin = host.origin.clone();
        let route = format!("{origin}/api/offline/{id}");
        let task = tokio::spawn(host.run());
        let get = || client.get(&route).bearer_auth(&key);
        if read_only {
            assert_eq!(get().send().await.unwrap().status(), StatusCode::NOT_FOUND);
            assert_eq!(
                client
                    .get(format!("{origin}/api/offline-existing"))
                    .bearer_auth(&key)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::NOT_FOUND
            );
            task.abort();
            continue;
        }
        assert_eq!(
            client.get(&route).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        for request in [
            get(),
            get().header("X-Axxt-Account", "demo2"),
            get()
                .header("X-Axxt-Account", "primary")
                .header("X-Axxt-Account", "demo2"),
            client
                .get(format!("{origin}/api/offline/operator.json"))
                .bearer_auth(&key)
                .header("X-Axxt-Account", "primary"),
        ] {
            let blocked = request.send().await.unwrap().json::<Value>().await.unwrap();
            assert_eq!(blocked["ok"], false);
        }
        assert_eq!(
            app.call("account_switch", json!({"account_id":"demo2"}))["ok"],
            true
        );
        let pinned = || get().header("X-Axxt-Account", "primary");
        let res = pinned().send().await.unwrap();
        let h = res.headers();
        assert_eq!(h["content-type"], "application/octet-stream");
        assert!(
            h["content-disposition"]
                .to_str()
                .unwrap()
                .starts_with("attachment;")
        );
        assert_eq!(h["cache-control"], "no-store");
        assert_eq!(h["x-axxt-sha256"], data["sha256"].as_str().unwrap());
        assert_eq!(res.bytes().await.unwrap().as_ref(), b"hello");
        std::fs::write(name, b"other").unwrap();
        let tampered = pinned()
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(tampered["error"]["code"], "OFFLINE_CHANGED");
        std::fs::write(name, b"hello").unwrap();
        assert_eq!(
            app.call("logout", json!({"account_id":"primary"}))["ok"],
            true
        );
        let stale = pinned()
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(stale["error"]["code"], "LOGIN_REQUIRED");
        task.abort();
    }
}
