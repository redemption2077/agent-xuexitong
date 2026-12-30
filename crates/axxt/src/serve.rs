use axxt::{Host, Options};
use axxt_core::{Core, Problem, Result, random_id};
use std::{
    io::{self, Write},
    net::SocketAddr,
};

const HELP: &str = "axxt ui [--demo] [--print-url] [--read-only] [--lan 192.168.1.20:6177]\naxxt serve [--listen 127.0.0.1:6176] [--public-origin https://host.example] [--read-only] [--compact-mcp]\n\nui 默认启动本机临时端口。--print-url 只输出带临时密钥的本机链接，请勿公开。\nserve 通过 axxt access-key 在终端内查看访问密钥，外网访问请使用 HTTPS 反向代理。";
pub async fn start(ui: bool, rest: &[String]) -> Result<()> {
    #[cfg(target_os = "macos")]
    let browser = "/usr/bin/open";
    #[cfg(not(target_os = "macos"))]
    let browser = "xdg-open";
    start_with_browser(ui, rest, browser.as_ref()).await
}

async fn start_with_browser(ui: bool, rest: &[String], browser: &std::ffi::OsStr) -> Result<()> {
    let open_failed = || {
        Problem::new(
            "OPEN_FAILED",
            "无法打开浏览器，请在原命令末尾加 --print-url，保留演示或只读选项。",
        )
    };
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
    let mut opener = None;
    if ui {
        let url = host.private_url();
        if show {
            println!("{url}");
            io::stdout().flush()?;
        } else {
            // xdg-open may wait for the browser itself. Serve the page while
            // it is open and still propagate a launcher failure to the CLI.
            let mut child = std::process::Command::new(browser)
                .arg(&url)
                .spawn()
                .map_err(|_| open_failed())?;
            let (tx, rx) = tokio::sync::oneshot::channel();
            // A blocked opener must not delay Tokio shutdown on Ctrl+C.
            std::thread::Builder::new()
                .name("desktop-opener".into())
                .spawn(move || {
                    let _ = tx.send(child.wait().is_ok_and(|s| s.success()));
                })?;
            opener = Some(rx);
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
    let serving = async {
        tokio::select! { result=host.run()=>result, signal=stop=>Ok(signal?) }
    };
    tokio::pin!(serving);
    if let Some(opened) = opener {
        tokio::select! {
            result = &mut serving => return result,
            result = opened => if !result.unwrap_or(false) { return Err(open_failed()); },
        }
    }
    serving.await
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

    #[tokio::test]
    async fn missing_or_failed_opener_reports_the_safe_fallback() {
        let root = tempfile::tempdir().unwrap();
        let opener = root.path().join("failed-opener");
        for exists in [false, true] {
            if exists {
                fs::write(&opener, "#!/bin/sh\nexit 1\n").unwrap();
                fs::set_permissions(&opener, fs::Permissions::from_mode(0o700)).unwrap();
            }
            let r = tokio::time::timeout(
                Duration::from_secs(5),
                start_with_browser(
                    true,
                    &["--demo".into(), "--read-only".into()],
                    opener.as_os_str(),
                ),
            )
            .await
            .unwrap()
            .unwrap_err();
            assert_eq!(r.code, "OPEN_FAILED");
            assert!(r.message.contains("--print-url"));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn demo_serves_requests_while_the_desktop_opener_is_still_running() {
        let root = tempfile::tempdir().unwrap();
        let opener = root.path().join("open-fixture");
        fs::write(
            &opener,
            r#"#!/bin/sh
printf '%s' "${1%%#*}" > "$0.origin"
while test -f "$0" && ! test -f "$0.done"; do /bin/sleep 0.05; done
exit 0
"#,
        )
        .unwrap();
        fs::set_permissions(&opener, fs::Permissions::from_mode(0o700)).unwrap();
        let task = tokio::spawn(async move {
            start_with_browser(true, &["--demo".into()], opener.as_os_str()).await
        });
        let origin = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Ok(s) = fs::read_to_string(root.path().join("open-fixture.origin"))
                    && s.starts_with("http://127.0.0.1:")
                    && s.ends_with('/')
                {
                    break s;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let response = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap()
            .get(format!("{origin}health"))
            .send()
            .await;
        fs::write(root.path().join("open-fixture.done"), "").unwrap();
        task.abort();
        let _ = task.await;
        assert_eq!(response.unwrap().status(), 200);
    }
}
