//! The memory-only QR image route must never be mounted on a public or read-only host.
use axxt::{Host, Options};
use axxt_core::{Core, random_id};
use reqwest::{Client, StatusCode};
use serde_json::Value;

#[tokio::test]
async fn scan_image_is_local_authenticated_and_bounded() {
    let http = Client::builder().no_proxy().build().unwrap();
    for mode in ["local", "readonly", "container", "public"] {
        let opts = Options {
            read_only: mode == "readonly",
            container: mode == "container",
            public_origin: (mode == "public").then(|| "https://example.org".to_string()),
            ..Options::default()
        };
        let key = random_id().unwrap();
        let host = Host::bind(
            Core::demo().unwrap(),
            "127.0.0.1:0".parse().unwrap(),
            key.clone(),
            opts,
        )
        .await
        .unwrap();
        let url = format!("http://{}/api/scan/image", host.address);
        let run = tokio::spawn(host.run());
        let request = || http.post(&url).bearer_auth(&key);
        if mode == "local" {
            assert_eq!(
                http.post(&url).send().await.unwrap().status(),
                StatusCode::UNAUTHORIZED
            );
            let body: Value = request()
                .body("not-an-image")
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(body["error"]["code"], "BAD_FILE");
            assert!(!body.to_string().contains("not-an-image"));
            let large = request()
                .body(vec![0; 12 * 1024 * 1024 + 1])
                .send()
                .await
                .unwrap();
            assert_eq!(large.status(), StatusCode::PAYLOAD_TOO_LARGE);
        } else {
            assert_eq!(
                request().send().await.unwrap().status(),
                StatusCode::NOT_FOUND
            );
        }
        run.abort();
    }
}
