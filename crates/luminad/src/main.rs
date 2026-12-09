use std::io::{self, BufRead, IsTerminal, Write};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use lumina_core::auth::AuthManager;
use lumina_core::server::{default_bind_addr, serve_http};
use lumina_core::service::{
    default_data_dir, disable_on_boot, enable_on_boot, install_unit, restart_service,
    service_status, start_service, stop_service, DEFAULT_CONTROL_PORT,
};
use lumina_core::LuminaRuntime;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("serve");
    let rest = if args.is_empty() {
        Vec::new()
    } else {
        args[1..].to_vec()
    };

    let res = match cmd {
        "serve" => serve(&rest).await,
        "status" => print_status(),
        "start" => start_service(),
        "stop" => stop_service(),
        "restart" => restart_service(),
        "enable" => enable_on_boot(),
        "disable" => disable_on_boot(),
        "install-unit" => install_unit().map(|p| println!("Installed unit: {}", p.display())),
        "set-password" => set_password_cli(&rest),
        "clear-password" => clear_password_cli(),
        "version" | "--version" | "-V" => {
            println!("luminad {VERSION}");
            Ok(())
        }
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => Err(format!(
            "Unknown command '{other}'. Try: serve, status, start, stop, restart, enable, disable, install-unit, set-password, clear-password"
        )),
    };

    if let Err(err) = res {
        eprintln!("luminad: {err}");
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "luminad {VERSION} — Lumina background proxy service\n\
         \n\
         Usage: luminad <command> [options]\n\
         \n\
         Commands:\n  \
           serve           Run the service in the foreground (default)\n  \
           status          Print systemd user service status\n  \
           start           Start the systemd user service\n  \
           stop            Stop the systemd user service\n  \
           restart         Restart the systemd user service\n  \
           enable          Enable start-on-boot for luminad.service\n  \
           disable         Disable start-on-boot for luminad.service\n  \
           install-unit    Write ~/.config/systemd/user/luminad.service\n  \
           set-password    Configure login username & password\n  \
           clear-password  Disable login authentication\n  \
           version         Print version"
    );
}

fn print_status() -> Result<(), String> {
    let st = service_status();
    println!(
        "installed={} active={} enabled={} url={}",
        st.installed, st.active, st.enabled, st.control_url
    );
    Ok(())
}

async fn serve(args: &[String]) -> Result<(), String> {
    let mut bind: IpAddr = std::env::var("LUMINA_BIND")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or_else(default_bind_addr);
    let mut port: u16 = std::env::var("LUMINA_PORT")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_CONTROL_PORT);
    let mut web_dir: Option<PathBuf> = std::env::var("LUMINA_WEB_DIR")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_dir());

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bind" if i + 1 < args.len() => {
                bind = args[i + 1]
                    .parse()
                    .map_err(|_| format!("Invalid IP for --bind: {}", args[i + 1]))?;
                i += 2;
            }
            "--port" if i + 1 < args.len() => {
                port = args[i + 1]
                    .parse()
                    .map_err(|_| format!("Invalid port for --port: {}", args[i + 1]))?;
                i += 2;
            }
            "--web-dir" if i + 1 < args.len() => {
                web_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            _ => i += 1,
        }
    }

    if web_dir.is_none() {
        let local_dist = PathBuf::from("dist");
        if local_dist.is_dir() {
            web_dir = Some(local_dist);
        }
    }

    let rt = Arc::new(LuminaRuntime::init(default_data_dir())?);
    tokio::spawn({
        let rt = Arc::clone(&rt);
        async move {
            rt.maybe_auto_connect_on_startup().await;
        }
    });
    // Keeps the OS proxy pointed at the tunnel while the connection is up,
    // even when the desktop session starts after the service.
    tokio::spawn({
        let rt = Arc::clone(&rt);
        async move {
            rt.system_proxy_watchdog().await;
        }
    });
    // Keeps the automatic groups healthy: test their servers, drop the dead
    // ones and keep the fastest under the latency cap.
    tokio::spawn({
        let rt = Arc::clone(&rt);
        async move {
            rt.group_auto_worker().await;
        }
    });
    let rt_shutdown = Arc::clone(&rt);

    #[cfg(unix)]
    let shutdown_signal = async {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = signal(SignalKind::terminate()).ok();
        match sigterm {
            Some(ref mut s) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = s.recv() => {}
                }
            }
            None => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    };

    #[cfg(not(unix))]
    let shutdown_signal = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    let server_fut = serve_http(rt, bind, port, web_dir);
    tokio::pin!(server_fut);

    tokio::select! {
        res = &mut server_fut => res,
        _ = shutdown_signal => {
            eprintln!("luminad: shutting down...");
            // Signal HTTP server and background workers, then wait for graceful HTTP drain.
            let _ = rt_shutdown.shutdown().await;
            let _ = tokio::time::timeout(std::time::Duration::from_secs(3), server_fut).await;
            Ok(())
        }
    }
}

fn prompt_line(label: &str) -> Result<String, String> {
    print!("{label}");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    Ok(line.trim().to_string())
}

fn set_password_cli(args: &[String]) -> Result<(), String> {
    let auth = AuthManager::new(default_data_dir())?;
    let username = if let Some(u) = args.first() {
        u.clone()
    } else if io::stdin().is_terminal() {
        let u = prompt_line("Username [admin]: ")?;
        if u.is_empty() {
            "admin".to_string()
        } else {
            u
        }
    } else {
        "admin".to_string()
    };

    let password = if let Some(p) = args.get(1) {
        p.clone()
    } else {
        prompt_line("Password (min 8 chars): ")?
    };

    auth.set_password(&username, &password)?;
    println!("Login password configured for user '{username}'.");
    Ok(())
}

fn clear_password_cli() -> Result<(), String> {
    let auth = AuthManager::new(default_data_dir())?;
    auth.disable_unchecked()?;
    println!("Login authentication disabled.");
    Ok(())
}
