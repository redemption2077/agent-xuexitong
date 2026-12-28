#![forbid(unsafe_code)]
mod mcp;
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
        "Agent Xuexitong {VERSION}  ·  Rust\n\n  axxt login [--no-open]      扫码登录\n  axxt mcp [--read-only]      启动 stdio MCP\n  axxt schema                 导出工具定义\n  axxt stage FILE             暂存待交文件\n  axxt import-session FILE    核实并导入本人 Python 版会话\n\n用 axxt <操作> --help 查看参数，--json 输出紧凑 JSON。"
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
fn login(core: &Core, open: bool) -> Result {
    let qr = core.call("login_qr", json!({}));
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
        let r = core.call("login_poll", json!({}));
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
fn run(args: &[String]) -> Result<Option<Value>> {
    let Some(name) = args.first().map(|s| s.replace('-', "_")) else {
        usage();
        return Ok(None);
    };
    let rest = &args[1..];
    match name.as_str() {
        "__version" | "_V" => {
            println!("axxt {VERSION}");
            return Ok(None);
        }
        "__help" | "_h" | "help" => {
            usage();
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
        "demo"
            if rest.first().is_some_and(|v| v == "mcp")
                && (rest.len() == 1 || rest == ["mcp", "--read-only"]) =>
        {
            let server = mcp::Service::new(Core::demo()?, rest.len() == 2);
            runtime()?
                .block_on(mcp::stdio(server))
                .map_err(|s| Problem::new("MCP", s))?;
            return Ok(None);
        }
        "mcp" if rest.is_empty() || rest == ["--read-only"] => {
            let server = mcp::Service::new(Core::from_env()?, !rest.is_empty());
            runtime()?
                .block_on(mcp::stdio(server))
                .map_err(|s| Problem::new("MCP", s))?;
            return Ok(None);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        "login" if rest == ["--browser"] => {
            let r = Core::from_env()?.browser_login()?;
            return Ok(Some(json!({"ok":true,"data":r})));
        }
        "login" if rest.is_empty() || rest == ["--no-open"] => {
            return login(&Core::from_env()?, rest.is_empty()).map(Some);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        "window_worker" if rest.len() == 1 => {
            Core::from_env()?.window_worker(&rest[0])?;
            return Ok(None);
        }
        "reviewed" if rest.len() == 4 => {
            let result = match (rest[0].as_str(), rest[2].as_str()) {
                ("--ticket", "--target") => Core::from_env()?.reviewed(&rest[1], &rest[3])?,
                ("--target", "--ticket") => Core::from_env()?.reviewed(&rest[3], &rest[1])?,
                _ => return Err(invalid()),
            };
            return Ok(Some(json!({"ok":true,"data":result})));
        }
        "import_session" if rest.len() == 1 => {
            let result = Core::from_env()?.import_session(Path::new(&rest[0]))?;
            return Ok(Some(json!({"ok":true,"data":result})));
        }
        "stage" if rest.len() == 1 => {
            let result = axxt_core::stage(Core::from_env()?.paths(), Path::new(&rest[0]))?;
            return Ok(Some(json!({"ok":true,"data":result})));
        }
        _ => {}
    }
    let spec = tools()
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(invalid)?;
    if rest == ["--help"] || rest == ["-h"] {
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
