//! Only a disposable, authenticated loopback host. No platform requests.
use axxt::{Host, Options};
use axxt_core::{Core, random_id};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};

#[tokio::test]
async fn appearance_is_local_private_and_never_an_agent_tool() {
    let app = Core::demo().unwrap();
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let token = random_id().unwrap();
    let settings =
        json!({"theme":"dark","size":"large","spacing":"wide","reduce_motion":true,"touch":true});
    for (options, enabled) in [
        (Options::default(), true),
        (
            Options {
                embedded: true,
                ..Default::default()
            },
            true,
        ),
        (
            Options {
                read_only: true,
                ..Default::default()
            },
            false,
        ),
        (
            Options {
                container: true,
                ..Default::default()
            },
            false,
        ),
        (
            Options {
                public_origin: Some("https://appearance-test.invalid".to_string()),
                ..Default::default()
            },
            false,
        ),
    ] {
        let host = Host::bind(
            app.clone(),
            "127.0.0.1:0".parse().unwrap(),
            token.clone(),
            options,
        )
        .await
        .unwrap();
        let root = format!("http://{}", host.address);
        let url = format!("{root}/api/appearance");
        let server = tokio::spawn(host.run());
        let get = || client.get(&url).bearer_auth(&token);
        let post = || client.post(&url).bearer_auth(&token);
        if enabled {
            assert_eq!(
                client.get(&url).send().await.unwrap().status(),
                StatusCode::UNAUTHORIZED
            );
            assert_eq!(
                post()
                    .header("Origin", "https://untrusted.invalid")
                    .json(&settings)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
            let initial = get().send().await.unwrap().json::<Value>().await.unwrap();
            assert_eq!(initial["data"]["theme"], "system");
            let saved = post()
                .json(&settings)
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap();
            assert_eq!(saved["data"], settings);
            let second = get()
                .header("X-Axxt-Account", "demo2")
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap();
            assert_eq!(second, saved);
            let invalid = post()
                .json(&json!({"theme":"red","unrelated":true}))
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap();
            assert_eq!(invalid["error"]["code"], "INVALID_INPUT");
            assert_eq!(
                post()
                    .json(&json!({"extra":"x".repeat(700)}))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::PAYLOAD_TOO_LARGE
            );
            assert_eq!(app.appearance(None).unwrap(), settings);
            assert_eq!(
                client
                    .post(format!("{root}/api/tool/appearance"))
                    .bearer_auth(&token)
                    .json(&settings)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
            assert_eq!(
                post()
                    .json(&initial["data"])
                    .send()
                    .await
                    .unwrap()
                    .json::<Value>()
                    .await
                    .unwrap(),
                initial
            );
        } else {
            assert_eq!(get().send().await.unwrap().status(), StatusCode::NOT_FOUND);
            assert_eq!(
                post().json(&settings).send().await.unwrap().status(),
                StatusCode::NOT_FOUND
            );
        }
        assert!(!app.paths().root().join("appearance.json").exists());
        server.abort();
    }
    assert!(!axxt_core::tools().iter().any(|v| v.name == "appearance"));
}
