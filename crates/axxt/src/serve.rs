use axxt::{Host, Options};
use axxt_core::{Core, Problem, Result, random_id};
use std::{
    io::{self, Write},
    net::SocketAddr,
};

const HELP: &str = "axxt ui [--demo] [--print-url] [--read-only] [--lan 192.168.1.20:6177]\naxxt serve [--listen 127.0.0.1:6176] [--public-origin https://host.example] [--read-only] [--compact-mcp]\n\nui 默认启动本机临时端口。--print-url 只输出带临时密钥的本机链接，请勿公开。\nserve 通过 axxt access-key 在终端内查看访问密钥，外网访问请使用 HTTPS 反向代理。";
pub async fn start(ui: bool, rest: &[String]) -> Result<()> {
    let usage = || Problem::new("INVALID_INPUT", HELP);
    let mut opts = Options::default();
    if !ui {
        opts.public_origin = std::env::var("AXXT_PUBLIC_ORIGIN")
            .ok()
            .filter(|s| !s.trim().is_empty());
    }
    let mut demo = false;
    let mut show = false;
    let mut listen: SocketAddr = if ui { "127.0.0.1:0" } else { "127.0.0.1:6176" }
        .parse()
        .map_err(|_| usage())?;
    let mut it = rest.iter();
    while let Some(s) = it.next() {
        match s.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--demo" if ui => demo = true,
            "--print-url" if ui => show = true,
            "--listen" => listen = it.next().ok_or_else(usage)?.parse().map_err(|_| usage())?,
            "--read-only" => opts.read_only = true,
            "--compact-mcp" => opts.compact_mcp = true,
            "--public-origin" if !ui => {
                opts.public_origin = Some(it.next().ok_or_else(usage)?.clone())
            }
            "--lan" => opts.lan = Some(it.next().ok_or_else(usage)?.parse().map_err(|_| usage())?),
            "--container" if !ui => opts.container = true,
            _ => return Err(usage()),
        }
    }
    let core = if demo {
        Core::demo()?
    } else {
        Core::from_env()?
    };
    let key = if ui {
        random_id()?
    } else {
        core.operator_key()?
    };
    let host = Host::bind(core, listen, key, opts).await?;
    if ui {
        let url = host.private_url();
        if show {
            println!("{url}");
            io::stdout().flush()?;
        } else {
            #[cfg(target_os = "macos")]
            let browser = "/usr/bin/open";
            #[cfg(not(target_os = "macos"))]
            let browser = "xdg-open";
            let opened = std::process::Command::new(browser)
                .arg(&url)
                .status()
                .is_ok_and(|s| s.success());
            if !opened {
                return Err(Problem::new(
                    "OPEN_FAILED",
                    "无法打开界面，请使用 axxt ui --print-url。",
                ));
            }
            eprintln!("界面已启动，按 Ctrl+C 退出。");
        }
    } else {
        eprintln!(
            "Agent Xuexitong · {} · MCP {}/mcp",
            host.origin, host.origin
        );
    }
    let stop = async {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let mut terminate = signal(SignalKind::terminate())?;
            tokio::select! { r=tokio::signal::ctrl_c()=>r, _=terminate.recv()=>Ok(()) }
        }
        #[cfg(not(unix))]
        tokio::signal::ctrl_c().await
    };
    tokio::select! { result=host.run()=>result, signal=stop=>Ok(signal?) }
}
