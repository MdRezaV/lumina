use std::net::{IpAddr, SocketAddr};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::runtime::is_private_ip;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
static WEBSITE_PROBE_SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(8));

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WebsiteProbeStatus {
    Responding,
    HttpError,
    Unreachable,
    Disconnected,
    Busy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebsiteProbe {
    pub setup_id: String,
    pub status: WebsiteProbeStatus,
    pub latency_ms: Option<u32>,
    pub status_code: Option<u16>,
    pub error: Option<String>,
}

fn public_ip(ip: IpAddr) -> bool {
    !is_private_ip(ip) && !ip.is_multicast()
}

pub(crate) fn parse_website(raw: &str) -> Result<Url, String> {
    if raw.len() > 2048 {
        return Err("Use a website address with 2,048 characters or fewer.".into());
    }
    let mut url = Url::parse(raw.trim()).map_err(|_| "Enter a valid website address.")?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Use an HTTP or HTTPS address without embedded credentials.".into());
    }
    url.set_fragment(None);
    Ok(url)
}

pub(crate) async fn public_website(raw: &str) -> Result<Url, String> {
    let url = parse_website(raw)?;
    let public = match url.host() {
        Some(url::Host::Ipv4(ip)) => public_ip(ip.into()),
        Some(url::Host::Ipv6(ip)) => public_ip(ip.into()),
        Some(url::Host::Domain(host)) => {
            let domain = host.trim_end_matches('.');
            if !domain.contains('.')
                || domain == "localhost"
                || [".localhost", ".local", ".internal", ".home.arpa"]
                    .iter()
                    .any(|suffix| domain.ends_with(suffix))
            {
                return Err("Website checks require a public host.".into());
            }
            let addresses = tokio::time::timeout(
                Duration::from_secs(2),
                tokio::net::lookup_host((host, url.port_or_known_default().unwrap_or(80))),
            )
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or("The Lumina service could not resolve this website.")?;
            let mut addresses = addresses.peekable();
            addresses.peek().is_some() && addresses.all(|address| public_ip(address.ip()))
        }
        None => false,
    };
    if public {
        Ok(url)
    } else {
        Err("Website checks require a public host.".into())
    }
}

impl WebsiteProbe {
    fn without_response(setup_id: String, status: WebsiteProbeStatus, error: &'static str) -> Self {
        Self {
            setup_id,
            status,
            latency_ms: None,
            status_code: None,
            error: Some(error.into()),
        }
    }

    pub(crate) async fn through_setup(
        setup_id: String,
        listener: Option<SocketAddr>,
        target: Url,
    ) -> Self {
        let Some(listener) = listener else {
            return Self::without_response(
                setup_id,
                WebsiteProbeStatus::Disconnected,
                "The Setup has no running HTTP endpoint.",
            );
        };
        let Ok(_slot) = WEBSITE_PROBE_SLOTS.try_acquire() else {
            return Self::without_response(
                setup_id,
                WebsiteProbeStatus::Busy,
                "Probe limit reached. The next round will try again.",
            );
        };
        let client = reqwest::Proxy::all(format!("http://{listener}")).and_then(|proxy| {
            Client::builder()
                .proxy(proxy)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(REQUEST_TIMEOUT)
                .build()
        });
        let Ok(client) = client else {
            return Self::without_response(
                setup_id,
                WebsiteProbeStatus::Unreachable,
                "The HTTP probe could not be prepared.",
            );
        };

        let sent = Instant::now();
        match client.head(target).send().await {
            Ok(response) => {
                let status = response.status();
                let accepted = status.is_success() || status.is_redirection();
                Self {
                    setup_id,
                    status: if accepted {
                        WebsiteProbeStatus::Responding
                    } else {
                        WebsiteProbeStatus::HttpError
                    },
                    latency_ms: Some(sent.elapsed().as_millis().max(1) as u32),
                    status_code: Some(status.as_u16()),
                    error: None,
                }
            }
            Err(error) => Self::without_response(
                setup_id,
                WebsiteProbeStatus::Unreachable,
                if error.is_timeout() {
                    "The request timed out."
                } else if error.is_connect() {
                    "The endpoint could not connect to the website."
                } else {
                    "The endpoint returned no usable HTTP response."
                },
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    async fn request_head(socket: &mut TcpStream) -> String {
        let mut bytes = Vec::new();
        while let Ok(byte) = socket.read_u8().await {
            bytes.push(byte);
            if bytes.ends_with(b"\r\n\r\n") || bytes.len() >= 4096 {
                break;
            }
        }
        String::from_utf8(bytes).unwrap()
    }

    #[tokio::test]
    async fn a_probe_uses_head_and_reports_redirects_without_following_them() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut client, _) = listener.accept().await.unwrap();
            assert!(request_head(&mut client)
                .await
                .starts_with("HEAD http://192.0.2.1/check "));
            client.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/private\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await.unwrap();
            assert!(
                tokio::time::timeout(Duration::from_millis(80), listener.accept())
                    .await
                    .is_err()
            );
        });
        let target = public_website("http://192.0.2.1/check").await.unwrap();
        let result = WebsiteProbe::through_setup("fixture".into(), Some(proxy), target).await;
        assert!(matches!(result.status, WebsiteProbeStatus::Responding));
        assert_eq!(result.status_code, Some(302));
        assert!(result.latency_ms.is_some());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn rejects_local_targets_and_embedded_credentials() {
        for target in [
            "http://localhost/",
            "http://169.254.169.254/",
            "http://[::ffff:127.0.0.1]/",
            "http://printer.local/",
            "https://username:secret@example.com/",
            "file:///etc/hosts",
        ] {
            assert!(public_website(target).await.is_err(), "accepted {target}");
        }
    }

    #[tokio::test]
    async fn checks_two_live_setups_and_marks_an_offline_setup() {
        use crate::core_manager::{start_core, stop_core};
        use crate::models::AppSettings;
        use crate::runtime::LuminaRuntime;
        use serde_json::json;

        let Some(binary) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            return;
        };
        let data = std::env::temp_dir().join(format!("lumina-monitor-{}", uuid::Uuid::new_v4()));
        let runtime = LuminaRuntime::init(data.clone()).unwrap();
        let mut running = Vec::new();
        let mut fixture_tasks = Vec::new();
        let mut setup_ids = Vec::new();
        for (name, response) in [
            ("fast", "204 No Content"),
            ("error", "503 Service Unavailable"),
        ] {
            let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let upstream_port = upstream.local_addr().unwrap().port();
            fixture_tasks.push(tokio::spawn(async move {
                let (mut socket, _) = upstream.accept().await.unwrap();
                assert!(request_head(&mut socket)
                    .await
                    .starts_with("CONNECT 192.0.2.1:80 "));
                socket
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await
                    .unwrap();
                assert!(request_head(&mut socket).await.starts_with("HEAD /check "));
                socket
                    .write_all(
                        format!(
                            "HTTP/1.1 {response}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    )
                    .await
                    .unwrap();
            }));
            let setup = runtime
                .create_setup(name.into(), None, None)
                .await
                .unwrap()
                .setup;
            setup_ids.push(setup.id.clone());
            let core = runtime.core_for(&setup.id).await;
            let settings = AppSettings {
                clash_api_port: setup.clash_api_port,
                custom_core_path: Some(binary.to_string_lossy().into_owned()),
                ..Default::default()
            };
            let config = json!({
                "log": { "level": "error" },
                "inbounds": [{ "type": "http", "tag": "http-in", "listen": "127.0.0.1", "listen_port": setup.http_port }],
                "outbounds": [{ "type": "http", "tag": "fixture", "server": "127.0.0.1", "server_port": upstream_port }],
                "route": { "rules": [], "final": "fixture" },
                "experimental": { "clash_api": { "external_controller": format!("127.0.0.1:{}", setup.clash_api_port) } }
            });
            start_core(
                &core,
                &runtime.events,
                &data,
                &settings,
                config,
                "fixture".into(),
                None,
                None,
                Some(setup.id),
            )
            .await
            .unwrap();
            running.push(core);
        }
        let offline = runtime
            .create_setup("offline".into(), None, None)
            .await
            .unwrap()
            .setup;
        setup_ids.push(offline.id.clone());
        let results = runtime
            .probe_website("http://192.0.2.1/check", setup_ids.clone())
            .await
            .unwrap();
        let find = |id: &str| results.iter().find(|result| result.setup_id == id).unwrap();
        assert_eq!(find(&setup_ids[0]).status_code, Some(204));
        assert!(matches!(
            find(&setup_ids[1]).status,
            WebsiteProbeStatus::HttpError
        ));
        assert_eq!(find(&setup_ids[1]).status_code, Some(503));
        assert!(matches!(
            find(&offline.id).status,
            WebsiteProbeStatus::Disconnected
        ));
        for task in fixture_tasks {
            task.await.unwrap();
        }
        for core in running {
            stop_core(&core, &runtime.events, None).await.unwrap();
        }
        std::fs::remove_dir_all(data).unwrap();
    }
}
