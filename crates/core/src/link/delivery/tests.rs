use super::*;
use std::fs;
fn good(app: &Core, op: &str, args: Value) -> Value {
    let r = app.call(op, args);
    assert_eq!(r["ok"], true, "{op}: {r}");
    r["data"].clone()
}
fn pair(host: &Core, phone: &Core) -> Remote {
    let grant = host.enroll(&host.invite().unwrap(), "合成设备").unwrap();
    let remote = Remote {
        account_id: host.account_id().to_owned(),
        url: "https://example.invalid".to_owned(),
        name: "合成设备".to_owned(),
        device_id: string(&grant["device_id"]),
        token: string(&grant["token"]),
        certificate: String::new(),
    };
    phone.save_companion(&remote).unwrap();
    remote
}
fn offer(host: &Core, remote: &Remote, offline_id: &str) -> Delivery {
    let mut args = json!({"offline_id":offline_id,"device_id":remote.device_id});
    let preview = good(host, "delivery_offer", args.clone());
    assert_eq!(preview["state"], "awaiting_confirmation");
    assert_eq!(
        host.delivery_for_device(&remote.token).unwrap()["items"],
        json!([])
    );
    args["confirmation"] = preview["confirmation"].clone();
    let response = good(host, "delivery_offer", args.clone());
    assert_eq!(host.call("delivery_offer", args)["ok"], false);
    serde_json::from_value(response).unwrap()
}
fn decide(host: &Core, item: &Delivery, decision: &str) -> Value {
    good(
        host,
        "delivery_decide",
        json!({"delivery_id":item.delivery_id,"decision":decision,"sha256":item.file.sha256}),
    )
}
fn checked(id: &str, token: &str, host: &Core, sha: &str) -> Delivery {
    serde_json::from_value(
        host.delivery_device_decide(token, id, "accept", sha)
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn phone_receives_only_its_offer_and_resumes_after_reopening() {
    let root = Core::demo().unwrap();
    let host = root.account_core("demo2").unwrap();
    let phone = Core::demo().unwrap().account_core("primary").unwrap();
    let peer = pair(&host, &phone);
    let foreign = pair(&host, &Core::demo().unwrap());
    let mut payload = vec![b'z'; DELIVERY_CHUNK + 37];
    payload[..4].copy_from_slice(b"book");
    let client = Client::connect(&host, false).unwrap();
    let saved = client.store_registered("摘录.txt", &payload).unwrap();
    let source = string(&saved["offline_id"]);
    let item = offer(&host, &peer, &source);
    let (id, sha) = (&item.delivery_id, &item.file.sha256);
    assert_eq!(item.state, "waiting");
    assert!(host.delivery_pull(&peer.token, id, 0, sha).is_err());
    assert!(
        host.delivery_device_decide(&foreign.token, id, "accept", sha)
            .is_err()
    );
    assert!(
        root.delivery_device_decide(&peer.token, id, "accept", sha)
            .is_err()
    );
    assert_eq!(
        host.delivery_for_device(&foreign.token).unwrap()["items"],
        json!([])
    );
    let list = host.delivery_for_device(&peer.token).unwrap();
    assert!(!list.to_string().contains(&source));
    assert!(!list.to_string().contains(&peer.token));
    assert!(!list.to_string().contains("offline_id"));
    let accepted = checked(id, &peer.token, &host, sha);
    let start = phone.delivery_begin(&peer, accepted.clone()).unwrap();
    assert_eq!(start.offset, 0);
    assert!(host.delivery_pull(&foreign.token, id, 0, sha).is_err());
    assert!(
        host.delivery_device_decide(&peer.token, id, "ack", sha)
            .is_err()
    );
    let first = host.delivery_pull(&peer.token, id, 0, sha).unwrap();
    assert!(phone.delivery_chunk(&peer, id, 1, &first).is_err());
    phone.delivery_chunk(&peer, id, 0, &first).unwrap();
    assert!(phone.delivery_saved(&peer, id).is_err());
    let reopened = phone.account_core("primary").unwrap();
    let offset = reopened.delivery_begin(&peer, accepted).unwrap().offset;
    assert_eq!(offset, DELIVERY_CHUNK as u64);
    let next = host.delivery_pull(&peer.token, id, offset, sha).unwrap();
    assert!(
        reopened
            .delivery_chunk(&peer, id, offset, &[b'x'; 37])
            .is_err()
    );
    let received = reopened.delivery_chunk(&peer, id, offset, &next).unwrap();
    assert_eq!(received.state, "received");
    assert_eq!(
        host.delivery_device_decide(&peer.token, id, "ack", sha)
            .unwrap()["state"],
        "received"
    );
    assert!(host.delivery_pull(&peer.token, id, 0, sha).is_err());
    let mut bytes = Vec::new();
    reopened
        .delivery_saved(&peer, id)
        .unwrap()
        .file
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(bytes, payload);
    let kept = reopened.delivery_keep(&peer, id).unwrap();
    assert_eq!(
        reopened.delivery_keep(&peer, id).unwrap()["offline_id"],
        kept["offline_id"]
    );
    assert_eq!(good(&reopened, "offline_files", json!({}))["total"], 1);
    let path = phone.paths.root.join(cache(id, true));
    assert!(path.exists());
    reopened.forget_device(&peer).unwrap();
    assert!(!path.exists());
    assert!(reopened.delivery_saved(&peer, id).is_err());
    assert_eq!(good(&reopened, "offline_files", json!({}))["total"], 1);
}

#[test]
fn explicit_host_acceptance_disallows_foreign_uploads_and_boundaries_are_resumable() {
    let host = Core::demo().unwrap().account_core("primary").unwrap();
    let peer = pair(&host, &Core::demo().unwrap());
    let foreign = pair(&host, &Core::demo().unwrap());
    let text = vec![b'x'; DELIVERY_CHUNK + 2];
    let file = DeliveryMeta::selected("材料.md".into(), &text).unwrap();
    let proposal = host.delivery_propose(&peer.token, file.clone()).unwrap();
    assert_eq!(
        host.delivery_propose(&peer.token, file.clone()).unwrap(),
        proposal
    );
    let item: Delivery = serde_json::from_value(proposal).unwrap();
    let (id, sha) = (&item.delivery_id, &file.sha256);
    let (first, last) = text.split_at(DELIVERY_CHUNK);
    assert!(host.delivery_push(&peer.token, id, 0, sha, first).is_err());
    assert!(
        host.delivery_device_decide(&peer.token, id, "accept", sha)
            .is_err()
    );
    assert_eq!(decide(&host, &item, "accept")["state"], "accepted");
    assert!(
        host.delivery_push(&foreign.token, id, 0, sha, first)
            .is_err()
    );
    assert!(host.delivery_push(&peer.token, id, 0, sha, last).is_err());
    assert!(
        host.delivery_push(&peer.token, id, 0, "other", first)
            .is_err()
    );
    let progress = host.delivery_push(&peer.token, id, 0, sha, first).unwrap();
    assert_eq!(progress["offset"], DELIVERY_CHUNK);
    assert!(host.delivery_push(&peer.token, id, 0, sha, first).is_err());
    assert_eq!(good(&host, "offline_files", json!({}))["total"], 0);
    let reopened = host.account_core("primary").unwrap();
    let ptr = host.paths.root.join(cache(id, false));
    assert!(ptr.exists());
    assert!(
        reopened
            .delivery_push(&peer.token, id, DELIVERY_CHUNK as u64, sha, b"xx0")
            .is_err()
    );
    let done = reopened
        .delivery_push(&peer.token, id, DELIVERY_CHUNK as u64, sha, last)
        .unwrap();
    assert_eq!(done["state"], "received");
    assert!(!ptr.exists());
    assert!(
        reopened
            .delivery_push(&peer.token, id, DELIVERY_CHUNK as u64, sha, last)
            .is_err()
    );
    let saved = good(&host, "delivery_status", json!({"delivery_id":id}));
    assert_eq!(saved["saved_name"], "材料.md");
    assert_eq!(
        host.offline_export(saved["offline_id"].as_str().unwrap(), false)
            .unwrap()
            .sha256,
        *sha
    );
    assert_eq!(good(&host, "offline_files", json!({}))["total"], 1);
}

#[test]
fn cancellation_expiration_and_revocation_close_and_clean_transfers() {
    for case in ["decline", "cancel", "revoke", "expire", "logout"] {
        let host = Core::demo().unwrap().account_core("primary").unwrap();
        let peer = pair(&host, &Core::demo().unwrap());
        let bytes = vec![b'a'; DELIVERY_CHUNK + 1];
        let meta = DeliveryMeta::selected("教材.txt".into(), &bytes).unwrap();
        let item: Delivery =
            serde_json::from_value(host.delivery_propose(&peer.token, meta).unwrap()).unwrap();
        let (id, sha) = (&item.delivery_id, &item.file.sha256);
        decide(&host, &item, "accept");
        host.delivery_push(&peer.token, id, 0, sha, &bytes[..DELIVERY_CHUNK])
            .unwrap();
        let path = host.paths.root.join(cache(id, false));
        assert!(path.exists());
        match case {
            "decline" => assert_eq!(decide(&host, &item, "decline")["state"], "declined"),
            "cancel" => assert_eq!(
                host.delivery_device_decide(&peer.token, id, "cancel", sha)
                    .unwrap()["state"],
                "cancelled"
            ),
            "revoke" => {
                host.revoke(&peer.device_id).unwrap();
            }
            "logout" => {
                good(&host, "logout", json!({}));
            }
            _ => {
                host.links(true, |db| {
                    db.orders[0].item.expires = now() - 1;
                    Ok(())
                })
                .unwrap();
                host.cancel_invite().unwrap();
                assert_eq!(
                    good(&host, "delivery_status", json!({"delivery_id":id}))["state"],
                    "expired"
                );
            }
        }
        assert!(!path.exists(), "{case}");
        assert!(
            host.delivery_push(&peer.token, id, DELIVERY_CHUNK as u64, sha, b"a")
                .is_err()
        );
    }
}

#[test]
fn changed_or_unsafe_local_material_cannot_be_shared() {
    for name in [
        "../private.txt",
        "secret.key",
        "../a.pdf",
        ".hidden.txt",
        "test.html",
        "operator.json",
    ] {
        assert!(DeliveryMeta::selected(name.into(), b"example").is_err());
    }
    assert!(DeliveryMeta::selected("oops.txt".into(), b"<html>login").is_err());
    assert!(DeliveryMeta::selected("伪装.pdf".into(), b"MZ-not-a-pdf").is_err());
    assert!(DeliveryMeta::selected("伪装.png".into(), b"<svg>test</svg>").is_err());
    assert!(DeliveryMeta::selected("伪装.txt".into(), b"\x7fELF").is_err());
    let host = Core::demo().unwrap().account_core("primary").unwrap();
    let peer = pair(&host, &Core::demo().unwrap());
    let row = good(&host, "download", json!({"course":"11:21","file_id":"87"}));
    let item = offer(&host, &peer, &string(&row["offline_id"]));
    let id = &item.delivery_id;
    checked(id, &peer.token, &host, &item.file.sha256);
    fs::write(row["path"].as_str().unwrap(), b"other").unwrap();
    assert!(
        host.delivery_pull(&peer.token, id, 0, &item.file.sha256)
            .is_err()
    );
    assert_eq!(decide(&host, &item, "cancel")["state"], "cancelled");
}

#[test]
fn transferred_epub_can_be_kept_under_another_local_identity_and_read_offline() {
    use std::io::Cursor;
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in [
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            r#"<container><rootfile full-path="book.opf"/></container>"#,
        ),
        (
            "book.opf",
            r#"<package><manifest><item id="page" href="text.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="page"/></spine></package>"#,
        ),
        (
            "text.xhtml",
            "<html><body><h1>随笔</h1><p>沿山路向北。</p></body></html>",
        ),
    ] {
        writer
            .start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
        writer.write_all(text.as_bytes()).unwrap();
    }
    let bytes = writer.finish().unwrap().into_inner();
    let host = Core::demo().unwrap().account_core("primary").unwrap();
    let peer_app = Core::demo().unwrap();
    let phone = peer_app.account_core("demo2").unwrap();
    let remote = pair(&host, &phone);
    let c = Client::connect(&host, false).unwrap();
    let row = c.store_registered("山间随笔.epub", &bytes).unwrap();
    let item = offer(&host, &remote, &string(&row["offline_id"]));
    let (id, sha) = (&item.delivery_id, &item.file.sha256);
    phone
        .delivery_begin(&remote, checked(id, &remote.token, &host, sha))
        .unwrap();
    let data = host.delivery_pull(&remote.token, id, 0, sha).unwrap();
    phone.delivery_chunk(&remote, id, 0, &data).unwrap();
    assert!(peer_app.delivery_saved(&remote, id).is_err());
    assert!(peer_app.delivery_keep(&remote, id).is_err());
    let saved = phone.delivery_keep(&remote, id).unwrap();
    assert_eq!(
        good(
            &phone,
            "offline_read",
            json!({"offline_id":saved["offline_id"]})
        )["text"],
        "随笔\n沿山路向北。"
    );
    phone
        .links(true, |db| {
            db.receipts[0].keep_until = now() - 1;
            Ok(())
        })
        .unwrap();
    assert!(phone.delivery_saved(&remote, id).is_err());
    phone.delivery_local(&remote, None).unwrap();
    assert!(!phone.paths.root.join(cache(id, true)).exists());
    assert_eq!(good(&phone, "offline_files", json!({}))["total"], 1);
}
