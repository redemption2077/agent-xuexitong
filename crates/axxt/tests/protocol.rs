use axxt::{Host, Options};
use axxt_core::{Core, random_id};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};

#[tokio::test]
async fn http_mcp_and_browser_are_authorized() {
    let key = random_id().unwrap();
    let server = Host::bind(
        Core::demo().unwrap(),
        "127.0.0.1:0".parse().unwrap(),
        key.clone(),
        Options {
            read_only: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let root = server.origin.clone();
    let task = tokio::spawn(server.run());
    let c = Client::builder().no_proxy().build().unwrap();
    let ui = format!("{root}/api/info");
    assert_eq!(
        c.get(&ui).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        c.get(&ui)
            .bearer_auth("wrong")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        c.get(&ui)
            .bearer_auth(&key)
            .header("Origin", "https://example.invalid")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        c.get(&ui)
            .bearer_auth(&key)
            .header("Host", "untrusted.invalid")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let result = c
        .get(&ui)
        .bearer_auth(&key)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(result["data"]["demo"], true);
    assert!(!result.to_string().contains(&key));
    assert_eq!(
        c.post(format!("{root}/api/tool/logout"))
            .bearer_auth(&key)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let endpoint = format!("{root}/mcp");
    assert_eq!(
        c.post(&endpoint).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let send = |id, method, params| {
        c.post(&endpoint)
            .bearer_auth(&key)
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-11-25")
            .json(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
    };
    let init=send(1,"initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"offline","version":"1"}})).send().await.unwrap();
    assert_eq!(init.status(), StatusCode::OK);
    let out = init.json::<Value>().await.unwrap();
    assert_eq!(
        out["result"]["serverInfo"]["name"], "agent-xuexitong",
        "{out}"
    );
    let response = send(2, "tools/list", json!({}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let items = response["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("{response}"));
    assert!(
        items
            .iter()
            .all(|v| v["annotations"]["readOnlyHint"] == true)
    );
    let courses = send(3, "tools/call", json!({"name":"ax_courses","arguments":{}}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(
        courses["result"]["structuredContent"]["data"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    task.abort();
}

#[test]
fn stdio_server_with_no_cloud() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
    };
    let mut p = Command::new(env!("CARGO_BIN_EXE_axxt"))
        .args(["demo", "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = p.stdin.take().unwrap();
    let mut output = BufReader::new(p.stdout.take().unwrap());
    let mut send = |id, method, params| {
        let mut packet = json!({"jsonrpc":"2.0","method":method,"params":params});
        if id != 0 {
            packet["id"] = json!(id);
        }
        writeln!(input, "{packet}").unwrap();
        if id == 0 {
            return Value::Null;
        }
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let r: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(r["id"], id);
        r["result"].clone()
    };
    let r = send(
        1,
        "initialize",
        json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"offline","version":"1"}}),
    );
    assert!(
        r["instructions"].as_str().unwrap().contains("不能")
            || r["instructions"].as_str().unwrap().contains("不构成授权")
    );
    send(0, "notifications/initialized", json!({}));
    let list = send(2, "tools/list", json!({}));
    let all = list["tools"].as_array().unwrap();
    assert!(all.len() >= 47);
    assert!(
        all.iter()
            .any(|t| t["name"] == "ax_confirm" && t["annotations"]["destructiveHint"] == true)
    );
    let form = send(
        30,
        "tools/call",
        json!({"name":"ax_assignment","arguments":{"course":"11:21","work_id":"81","open_form":true}}),
    );
    let revision = &form["structuredContent"]["data"]["revision"];
    assert!(revision.is_string());
    let plan = send(
        3,
        "tools/call",
        json!({"name":"ax_prepare_homework","arguments":{"course":"11:21","work_id":"81","revision":revision,"mode":"submit","answers":{"41":"B","42":"示例"}}}),
    );
    let preview = &plan["structuredContent"]["data"];
    assert_eq!(preview["state"], "preview");
    let params = json!({"name":"ax_confirm","arguments":{"ticket":preview["ticket"],"target":preview["target"]}});
    let r = send(4, "tools/call", params.clone());
    assert_eq!(r["structuredContent"]["data"]["state"], "verified");
    let r = send(5, "tools/call", params);
    assert_eq!(r["isError"], true);
    let mut seq = 6;
    let mut tool = |name: &str, arguments: Value| {
        seq += 1;
        let result = send(
            seq,
            "tools/call",
            json!({"name":format!("ax_{name}"),"arguments":arguments}),
        );
        result["structuredContent"].clone()
    };
    let exam_list = tool("exams", json!({}));
    let key = exam_list["data"]["items"][0]["exam_key"].clone();
    let mut prev = json!({});
    for (op, extra) in [
        ("open", json!({"exam_key":key})),
        ("start", json!({})),
        ("page", json!({"direction":"overview"})),
        (
            "save",
            json!({"answers":{"101":"B","102":"ABC","103":"对","104":["明度","纯度"],"105":"示例"}}),
        ),
        ("submit", json!({})),
    ] {
        let mut args = extra;
        if op != "open" {
            let paper = tool("exam_paper", json!({}));
            assert_eq!(paper["ok"], true);
            args["revision"] = paper["data"]["revision"].clone();
            args["window_id"] = paper["data"]["window_id"].clone();
        }
        let r = tool(&format!("prepare_exam_{op}"), args);
        assert_eq!(r["data"]["state"], "preview", "{op}: {r}");
        let approve = json!({"ticket":r["data"]["ticket"],"target":r["data"]["target"]});
        let done = tool("confirm", approve.clone());
        assert_eq!(done["ok"], true, "{done}");
        if op == "submit" {
            assert_eq!(done["data"]["state"], "verified");
            assert_eq!(done["data"]["record"]["answer"], "已交卷");
        }
        prev = approve;
    }
    assert_eq!(tool("confirm", prev)["error"]["code"], "NOT_PENDING");
    drop(input);
    assert!(p.wait().unwrap().success());
}
