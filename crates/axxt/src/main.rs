#![forbid(unsafe_code)]
use axxt::mcp;
mod serve;
use axxt_core::{Core, Problem, Result, Tool, VERSION, tools};
use serde_json::{Map, Value, json};
use std::{
    env,
    io::{self, Read},
    path::Path,
    process::ExitCode,
    time::Duration,
};

fn usage() {
    println!(
        "Agent Xuexitong {VERSION}  ·  用 Rust 重写学习通的开源第三方客户端\n\n  axxt ui [--demo]            本机图形界面\n  axxt serve                  自托管 Web 和 HTTP MCP\n  axxt access-key             查看本机服务密钥，仅供本人使用\n  axxt login [--renew] [--no-open | --browser]  扫码登录或浏览器登录\n  axxt mcp [--read-only] [--compact]      启动 stdio MCP\n  axxt schema                 导出工具定义\n  axxt stage FILE             暂存待交文件\n  axxt import-session FILE    核实并导入本人的兼容会话\n  axxt credentials init-key --output PATH  在私有目录新建密钥，须用绝对路径\n  axxt credentials status|encrypt|decrypt  查看或转换本机凭据保护方式\n\n用 axxt accounts 查看账号编号。单账号操作、登录、凭据查看与转换、文件暂存、会话导入及 reviewed 可追加 --account-id ID 指定账号，不改变默认账号。\n\n用 axxt <操作> --help 查看参数，--json 输出紧凑 JSON。"
    );
    for t in tools() {
        println!("  {:<22} {}", t.name.replace('_', "-"), t.description);
    }
}
fn invalid() -> Problem {
    Problem::new(
        "INVALID_INPUT",
        "命令或参数无效，使用 axxt --help 或 axxt <操作> --help。",
    )
}
fn read_stdin() -> Result<String> {
    let mut s = String::new();
    io::stdin()
        .lock()
        .take(1024 * 1024 + 1)
        .read_to_string(&mut s)?;
    if s.len() > 1024 * 1024 {
        return Err(invalid());
    }
    Ok(s)
}
fn parse(spec: &Tool, args: &[String]) -> Result {
    let fields = &spec.schema["properties"];
    let mut parsed = Map::new();
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let raw = flag.strip_prefix("--").ok_or_else(invalid)?;
        let negated = raw.starts_with("no-");
        let key = raw.strip_prefix("no-").unwrap_or(raw).replace('-', "_");
        let def = fields.get(&key).ok_or_else(invalid)?;
        if parsed.contains_key(&key) {
            return Err(invalid());
        }
        let kind = def["type"].as_str().unwrap_or("");
        let value = if kind == "boolean" {
            json!(!negated)
        } else {
            if negated {
                return Err(invalid());
            }
            let text = iter.next().ok_or_else(invalid)?;
            match kind {
                "string" => json!(text),
                "integer" => json!(text.parse::<u64>().map_err(|_| invalid())?),
                // Optional enums use type ["string", "null"]. Accept their
                // literal CLI spelling as well as the original JSON syntax.
                _ if def["enum"].as_array().is_some_and(|values| {
                    values.iter().any(|v| v.as_str() == Some(text.as_str()))
                }) =>
                {
                    json!(text)
                }
                _ => {
                    let input = if text == "-" {
                        read_stdin()?
                    } else {
                        text.clone()
                    };
                    serde_json::from_str(&input).map_err(|_| invalid())?
                }
            }
        };
        parsed.insert(key, value);
    }
    Ok(Value::Object(parsed))
}
fn login(core: &Core, open: bool, renew: bool) -> Result {
    let qr = core.call("login_qr", json!({"renew":renew}));
    if qr["ok"] != true {
        return Ok(qr);
    }
    let path = qr["data"]["path"].as_str().ok_or_else(invalid)?;
    eprintln!("请在本机打开二维码，用学习通扫码并确认。不要转发。\n{path}");
    if open {
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("/usr/bin/open")
            .arg(path)
            .status();
        #[cfg(target_os = "linux")]
        if env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some() {
            let _ = std::process::Command::new("xdg-open").arg(path).status();
        }
    }
    loop {
        std::thread::sleep(Duration::from_millis(2500));
        let r = core.call("login_poll", json!({"challenge":qr["data"]["challenge"]}));
        if !matches!(
            r["data"]["status"].as_str(),
            Some("waiting" | "confirm_on_phone")
        ) {
            return Ok(r);
        }
    }
}
fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?)
}
// Hand-written local commands share the same account selector as schema-based tools.
// Resolve before opening a browser, polling a QR challenge or reading a local input.
fn account_args(args: &[String]) -> Result<(&str, Vec<String>)> {
    let mut selected = None;
    let mut rest = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--account-id" {
            let id = iter.next().ok_or_else(invalid)?;
            if selected.is_some() || !axxt_core::valid_account_id(id) {
                return Err(invalid());
            }
            selected = Some(id.as_str());
        } else {
            rest.push(arg.clone());
        }
    }
    Ok((selected.unwrap_or_default(), rest))
}
fn run(args: &[String]) -> Result<Option<Value>> {
    let Some(name) = args.first().map(|s| s.replace('-', "_")) else {
        usage();
        return Ok(None);
    };
    let rest = &args[1..];
    let (id, local) = if matches!(
        name.as_str(),
        "login" | "window_worker" | "reviewed" | "import_session" | "stage" | "credentials"
    ) {
        if rest == ["--help"] || rest == ["-h"] {
            usage();
            return Ok(None);
        }
        let (id, args) = account_args(rest)?;
        (id, Some(args))
    } else {
        ("", None)
    };
    let rest = local.as_deref().unwrap_or(rest);
    let scoped = || Core::from_env()?.account_core(id);
    match name.as_str() {
        "__version" | "_V" => {
            println!("axxt {VERSION}");
            return Ok(None);
        }
        "__help" | "_h" | "help" => {
            usage();
            return Ok(None);
        }
        "health" if rest.is_empty() => {
            use std::{io::Write, net::TcpStream};
            let mut s =
                TcpStream::connect_timeout(&([127, 0, 0, 1], 6176).into(), Duration::from_secs(2))?;
            s.set_read_timeout(Some(Duration::from_secs(2)))?;
            s.write_all(
                b"GET /health HTTP/1.1\r\nHost: 127.0.0.1:6176\r\nConnection: close\r\n\r\n",
            )?;
            let mut buffer = String::new();
            s.take(8192).read_to_string(&mut buffer)?;
            if !buffer.starts_with("HTTP/1.1 200 ") || !buffer.contains("\"ok\":true") {
                return Err(Problem::new("OFFLINE", "本机服务未响应。"));
            }
            return Ok(Some(json!({"ok":true,"data":{"healthy":true}})));
        }
        "access_key" if rest.is_empty() => {
            println!("{}", Core::from_env()?.operator_key()?);
            return Ok(None);
        }
        "ui" | "serve" => {
            runtime()?.block_on(serve::start(name == "ui", rest))?;
            return Ok(None);
        }
        "schema" if rest.is_empty() => {
            return Ok(Some(Value::Object(
                tools()
                    .iter()
                    .map(|s| (s.name.to_string(), s.schema.clone()))
                    .collect(),
            )));
        }
        "mcp" | "demo" if name == "mcp" || rest.first().is_some_and(|v| v == "mcp") => {
            let demo = name == "demo";
            let (mut read_only, mut compact) = (false, false);
            for option in &rest[usize::from(demo)..] {
                match option.as_str() {
                    "--read-only" if !read_only => read_only = true,
                    "--compact" if !compact => compact = true,
                    _ => return Err(invalid()),
                }
            }
            let core = if demo {
                Core::demo()?
            } else {
                Core::from_env()?
            };
            let server = mcp::Service::new(core, read_only).compact(compact);
            runtime()?
                .block_on(mcp::stdio(server))
                .map_err(|s| Problem::new("MCP", s))?;
            return Ok(None);
        }
        "login" => {
            let renew = rest.iter().filter(|v| v.as_str() == "--renew").count();
            let options: Vec<_> = rest
                .iter()
                .map(String::as_str)
                .filter(|v| *v != "--renew")
                .collect();
            if renew > 1 {
                return Err(invalid());
            }
            match options.as_slice() {
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                ["--browser"] => {
                    let r = scoped()?.browser_sign_in(renew == 1)?;
                    return Ok(Some(json!({"ok":true,"data":r})));
                }
                [] | ["--no-open"] => {
                    return login(&scoped()?, options.is_empty(), renew == 1).map(Some);
                }
                _ => return Err(invalid()),
            }
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        "window_worker" if rest.len() == 1 => {
            scoped()?.window_worker(&rest[0])?;
            return Ok(None);
        }
        "reviewed" if rest.len() == 4 => {
            let result = match (rest[0].as_str(), rest[2].as_str()) {
                ("--ticket", "--target") => scoped()?.reviewed(&rest[1], &rest[3])?,
                ("--target", "--ticket") => scoped()?.reviewed(&rest[3], &rest[1])?,
                _ => return Err(invalid()),
            };
            return Ok(Some(json!({"ok":true,"data":result})));
        }
        "import_session" if rest.len() == 1 => {
            let result = scoped()?.import_session(Path::new(&rest[0]))?;
            return Ok(Some(json!({"ok":true,"data":result})));
        }
        "credentials" if rest.first().is_some_and(|s| s == "init-key") => {
            if !id.is_empty() || rest.len() != 3 || rest[1] != "--output" {
                return Err(invalid());
            }
            let result = Core::init_credential_key(Path::new(&rest[2]))?;
            return Ok(Some(json!({"ok":true,"data":result})));
        }
        "credentials" if rest.len() == 1 => {
            let result = scoped()?.credential_command(&rest[0])?;
            return Ok(Some(json!({"ok":true,"data":result})));
        }
        "stage" if rest.len() == 1 => {
            let result = axxt_core::stage(scoped()?.paths(), Path::new(&rest[0]))?;
            return Ok(Some(json!({"ok":true,"data":result})));
        }
        _ => {}
    }
    let spec = tools()
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(invalid)?;
    if rest == ["--help"] || rest == ["-h"] {
        let switches = spec.schema["properties"]
            .as_object()
            .and_then(|props| props.iter().find(|(_, field)| field["type"] == "boolean"));
        if let Some((key, _)) = switches {
            let key = key.replace('_', "-");
            println!("布尔参数直接用 --{key} 或 --no-{key}，无需再传 true 或 false。");
        }
        println!(
            "{}\n{}",
            spec.description,
            serde_json::to_string_pretty(&spec.schema).unwrap_or_default()
        );
        return Ok(None);
    }
    let params = parse(spec, rest)?;
    Ok(Some(Core::from_env()?.call(&name, params)))
}
fn main() -> ExitCode {
    let mut args: Vec<_> = env::args().skip(1).collect();
    if env::args_os()
        .next()
        .as_deref()
        .and_then(|s| Path::new(s).file_stem())
        .is_some_and(|s| s == "agent-xuexitong-mcp")
    {
        args.insert(0, "mcp".into());
    }
    let compact = args.last().is_some_and(|s| s == "--json");
    if compact {
        args.pop();
    }
    let data = match run(&args) {
        Ok(Some(v)) => v,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) if args.first().is_some_and(|s| s == "mcp") => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
        Err(e) => e.response(),
    };
    if compact {
        println!("{data}")
    } else {
        println!("{data:#}")
    };
    if data["ok"] == false {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod account_tests {
    use super::*;

    #[test]
    fn coursework_flags_carry_the_displayed_revision_and_explicit_save_mode() {
        let core = Core::demo().unwrap();
        for (name, read, fields, flags) in [
            (
                "prepare_homework",
                "assignment",
                json!({"course":"11:21","work_id":"81","open_form":true}),
                vec!["--course", "11:21", "--work-id", "81"],
            ),
            (
                "prepare_quiz",
                "quiz",
                json!({"course":"11:21","chapter_id":"101","job_id":"task2"}),
                vec![
                    "--course",
                    "11:21",
                    "--chapter-id",
                    "101",
                    "--job-id",
                    "task2",
                ],
            ),
        ] {
            let spec = tools().iter().find(|t| t.name == name).unwrap();
            let form = core.call(read, fields);
            let revision = form["data"]["revision"].as_str().unwrap();
            for mode in ["draft", "submit"] {
                let mut args: Vec<_> = flags.iter().map(|s| s.to_string()).collect();
                args.extend(
                    ["--mode", mode, "--answers", r#"{"41":"B","42":"举例。"}"#].map(String::from),
                );
                assert_eq!(
                    core.call(name, parse(spec, &args).unwrap())["error"]["code"],
                    "INVALID_INPUT"
                );
                args.extend(["--revision", revision].map(String::from));
                let plan = core.call(name, parse(spec, &args).unwrap());
                assert_eq!(plan["data"]["preview"]["revision"], revision);
                assert_eq!(
                    plan["data"]["action"],
                    if mode == "draft" {
                        "draft"
                    } else if name == "prepare_quiz" {
                        "quiz"
                    } else {
                        "submit"
                    }
                );
                assert_eq!(
                    core.call("cancel", json!({"ticket":plan["data"]["ticket"]}))["ok"],
                    true
                );
            }
        }
    }

    #[test]
    fn local_account_selection_is_explicit_and_unique() {
        let args = ["--browser", "--account-id", "primary"].map(String::from);
        assert_eq!(
            account_args(&args).unwrap(),
            ("primary", vec!["--browser".to_string()])
        );
        assert_eq!(account_args(&[]).unwrap(), ("", vec![]));
        for input in [
            vec!["--account-id"],
            vec!["--account-id", ""],
            vec!["--account-id", "../primary"],
            vec!["--account-id", "demo2", "--account-id", "primary"],
        ] {
            let args: Vec<_> = input.into_iter().map(String::from).collect();
            assert!(account_args(&args).is_err());
        }
    }
}
