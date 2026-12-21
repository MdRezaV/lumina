use std::collections::HashMap;
use std::error::Error as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::config_gen::node_tag;
use crate::models::{LatencyTestResult, ProxyNode};

#[derive(Deserialize)]
struct ClashDelayResponse {
    delay: Option<u32>,
}

#[derive(Deserialize)]
struct ClashErrorResponse {
    message: Option<String>,
}

#[derive(Deserialize)]
struct ClashGroupResponse {
    now: Option<String>,
}

/// Joins a reqwest error's message with every error in its `source()` chain.
pub fn reqwest_error_text(e: &reqwest::Error) -> String {
    let mut parts = vec![e.to_string()];
    let mut current: Option<&dyn std::error::Error> = e.source();
    while let Some(src) = current {
        parts.push(src.to_string());
        current = src.source();
    }
    parts.join(": ")
}

/// Convert raw sing-box / TLS / network error messages into concise user-facing diagnostics.
pub fn classify_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("x509")
        || lower.contains("certificate")
        || lower.contains("unknown authority")
        || lower.contains("bad certificate")
        || lower.contains("tls:")
        || lower.contains("handshake failure")
        || lower.contains("insecure")
        || lower.contains("verify")
    {
        return "NOT Secure (TLS cert error — enable Allow Insecure in Settings)".to_string();
    }
    if lower.contains("timeout")
        || lower.contains("timed out")
        || lower.contains("deadline exceeded")
    {
        return "Timeout".to_string();
    }
    if lower.contains("connection refused") || lower.contains("refused") {
        return "Connection refused".to_string();
    }
    if lower.contains("no such host")
        || lower.contains("dns")
        || lower.contains("lookup")
        || lower.contains("name or service not known")
        || lower.contains("failed to lookup")
    {
        return "DNS error".to_string();
    }
    if lower.contains("reset by peer")
        || lower.contains("eof")
        || lower.contains("broken pipe")
        || lower.contains("connection closed")
    {
        return "Connection reset".to_string();
    }
    if lower.contains("not found") || lower.contains("404") {
        return "Node not in active config (reconnect to apply)".to_string();
    }

    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return "Unknown error".to_string();
    }
    if collapsed.chars().count() > 120 {
        let truncated: String = collapsed.chars().take(117).collect();
        format!("{truncated}...")
    } else {
        collapsed
    }
}

/// Formats a host and port as a socket address string, bracketing IPv6 literals.
pub fn format_host_port(host: &str, port: u16) -> String {
    let trimmed = host.trim();
    if trimmed.contains(':') && !trimmed.starts_with('[') {
        format!("[{trimmed}]:{port}")
    } else {
        format!("{trimmed}:{port}")
    }
}

pub async fn test_node_tcp(server: &str, port: u16, timeout_ms: u64) -> Result<u32, String> {
    let addr = format_host_port(server, port);
    let start = Instant::now();
    match timeout(Duration::from_millis(timeout_ms), TcpStream::connect(&addr)).await {
        Ok(Ok(_stream)) => Ok(start.elapsed().as_millis().max(1) as u32),
        Ok(Err(e)) => Err(classify_error(&e.to_string())),
        Err(_) => Err("Timeout".to_string()),
    }
}

pub async fn test_node_clash_api_with_client(
    client: &reqwest::Client,
    clash_port: u16,
    tag: &str,
    timeout_ms: u64,
    test_url: &str,
    clash_secret: Option<&str>,
) -> Result<u32, String> {
    let encoded_tag = url::form_urlencoded::byte_serialize(tag.as_bytes()).collect::<String>();
    let target_url = if test_url.trim().is_empty() {
        "http://www.gstatic.com/generate_204"
    } else {
        test_url.trim()
    };
    let encoded_url =
        url::form_urlencoded::byte_serialize(target_url.as_bytes()).collect::<String>();
    let url = format!(
        "http://127.0.0.1:{clash_port}/proxies/{encoded_tag}/delay?timeout={timeout_ms}&url={encoded_url}"
    );
    let mut req = client.get(url);
    if let Some(secret) = clash_secret.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(secret);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| classify_error(&e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<ClashErrorResponse>(&text)
            .ok()
            .and_then(|e| e.message)
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| {
                if text.trim().is_empty() {
                    format!("HTTP {status}")
                } else {
                    text
                }
            });
        return Err(classify_error(&msg));
    }
    let body: ClashDelayResponse = resp
        .json()
        .await
        .map_err(|e| classify_error(&e.to_string()))?;
    body.delay
        .map(|d| d.max(1))
        .ok_or_else(|| "No latency returned by core".to_string())
}

pub async fn test_node_clash_api(
    clash_port: u16,
    tag: &str,
    timeout_ms: u64,
    test_url: &str,
) -> Result<u32, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms + 500))
        .build()
        .map_err(|e| classify_error(&e.to_string()))?;
    test_node_clash_api_with_client(&client, clash_port, tag, timeout_ms, test_url, None).await
}

pub async fn get_clash_group_now_with_secret(
    clash_port: u16,
    group: &str,
    clash_secret: Option<&str>,
) -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .ok()?;
    let encoded = url::form_urlencoded::byte_serialize(group.as_bytes()).collect::<String>();
    let url = format!("http://127.0.0.1:{clash_port}/proxies/{encoded}");
    let mut req = client.get(url);
    if let Some(secret) = clash_secret.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(secret);
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: ClashGroupResponse = resp.json().await.ok()?;
    body.now
}

pub async fn get_clash_group_now(clash_port: u16, group: &str) -> Option<String> {
    get_clash_group_now_with_secret(clash_port, group, None).await
}

const MIN_PARTIAL_BYTES: usize = 64_000;

async fn measure_download(
    mut resp: reqwest::Response,
    download_bytes: usize,
    deadline: Duration,
    stall: Duration,
) -> Result<f64, String> {
    let mut total_bytes: usize = 0;
    let start = Instant::now();
    loop {
        let remaining = deadline.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            if total_bytes >= MIN_PARTIAL_BYTES {
                break;
            }
            return Err(format!(
                "Too slow: {} KB in {:.0}s",
                total_bytes / 1000,
                start.elapsed().as_secs_f64()
            ));
        }
        let wait_for = stall.min(remaining);
        match timeout(wait_for, resp.chunk()).await {
            Ok(Ok(Some(chunk))) => {
                total_bytes += chunk.len().min(download_bytes.saturating_sub(total_bytes));
                if total_bytes >= download_bytes {
                    break;
                }
            }
            Ok(Ok(None)) => break,
            Ok(Err(e)) => {
                if total_bytes >= MIN_PARTIAL_BYTES {
                    break;
                }
                return Err(format!(
                    "Connection dropped after {} KB ({})",
                    total_bytes / 1000,
                    classify_error(&reqwest_error_text(&e))
                ));
            }
            Err(_) => {
                if stall <= remaining {
                    return Err(format!("Stalled after {} KB", total_bytes / 1000));
                }
                if total_bytes >= MIN_PARTIAL_BYTES {
                    break;
                }
                return Err(format!(
                    "Too slow: {} KB in {:.0}s",
                    total_bytes / 1000,
                    start.elapsed().as_secs_f64()
                ));
            }
        }
    }
    let secs = start.elapsed().as_secs_f64();
    if secs <= 0.0 || total_bytes == 0 {
        return Err("Empty speed test response".to_string());
    }
    let mbps = (total_bytes as f64 * 8.0) / secs / 1_000_000.0;
    Ok((mbps * 100.0).round() / 100.0)
}

pub async fn test_speed_via_http_proxy(
    http_port: u16,
    download_bytes: usize,
    timeout_secs: u64,
    download_url_template: &str,
) -> Result<f64, String> {
    let effective_timeout = Duration::from_secs(timeout_secs.clamp(5, 300));
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{http_port}"))
        .map_err(|e| classify_error(&e.to_string()))?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| classify_error(&e.to_string()))?;
    let template = if download_url_template.trim().is_empty() {
        "https://speed.cloudflare.com/__down?bytes={bytes}"
    } else {
        download_url_template.trim()
    };
    let url = template.replace("{bytes}", &download_bytes.to_string());
    let resp = timeout(effective_timeout, client.get(url).send())
        .await
        .map_err(|_| "Timeout".to_string())?
        .map_err(|e| classify_error(&reqwest_error_text(&e)))?;
    if !resp.status().is_success() {
        return Err(format!("Speed test server returned HTTP {}", resp.status()));
    }
    measure_download(
        resp,
        download_bytes,
        effective_timeout,
        Duration::from_secs(8),
    )
    .await
}

pub async fn test_upload_via_http_proxy(
    http_port: u16,
    upload_bytes: usize,
    timeout_secs: u64,
    upload_url: &str,
) -> Result<f64, String> {
    let effective_timeout = Duration::from_secs(timeout_secs.clamp(5, 300));
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{http_port}"))
        .map_err(|e| classify_error(&e.to_string()))?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| classify_error(&e.to_string()))?;
    let payload = vec![0u8; upload_bytes];
    let target_url = if upload_url.trim().is_empty() {
        "https://speed.cloudflare.com/__up"
    } else {
        upload_url.trim()
    };
    let start = Instant::now();
    let resp = timeout(effective_timeout, client.post(target_url).body(payload).send())
        .await
        .map_err(|_| "Timeout".to_string())?
        .map_err(|e| classify_error(&reqwest_error_text(&e)))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Upload test server returned HTTP {}",
            resp.status()
        ));
    }
    let secs = start.elapsed().as_secs_f64();
    if secs <= 0.0 {
        return Err("Upload test elapsed time was zero".to_string());
    }
    let mbps = (upload_bytes as f64 * 8.0) / secs / 1_000_000.0;
    Ok((mbps * 100.0).round() / 100.0)
}

pub async fn test_latency_via_http_proxy(
    http_port: u16,
    timeout_ms: u64,
    test_url: &str,
) -> Result<u32, String> {
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{http_port}"))
        .map_err(|e| classify_error(&e.to_string()))?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_millis(timeout_ms.clamp(500, 30_000)))
        .build()
        .map_err(|e| classify_error(&e.to_string()))?;
    let url = if test_url.trim().is_empty() {
        "http://www.gstatic.com/generate_204"
    } else {
        test_url.trim()
    };
    let start = Instant::now();
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| classify_error(&reqwest_error_text(&e)))?;
    if !resp.status().is_success() && resp.status().as_u16() != 204 {
        return Err(format!("HTTP {}", resp.status()));
    }
    Ok((start.elapsed().as_millis() as u32).max(1))
}

pub async fn test_all_nodes_with_secret(
    nodes: &[ProxyNode],
    clash_port: Option<u16>,
    clash_secret: Option<&str>,
    timeout_ms: u64,
    test_url: &str,
    concurrency: usize,
    retries: usize,
) -> HashMap<String, LatencyTestResult> {
    let mut results = HashMap::new();
    let mut set = JoinSet::new();
    let test_url_owned = test_url.to_string();
    let secret_owned = clash_secret.map(ToString::to_string);
    let shared_client = reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms + 500))
        .build()
        .ok();
    let sem = Arc::new(Semaphore::new(concurrency.clamp(1, 64)));
    let max_attempts = retries.clamp(1, 5);

    for node in nodes.iter().cloned() {
        let test_url_clone = test_url_owned.clone();
        let secret_clone = secret_owned.clone();
        let client_clone = shared_client.clone();
        let sem_clone = Arc::clone(&sem);
        set.spawn(async move {
            let _permit = sem_clone.acquire_owned().await;
            let mut last_res = Err("No test attempt".to_string());
            for _ in 0..max_attempts {
                let res = if let Some(port) = clash_port {
                    let tag = node_tag(&node);
                    if let Some(ref client) = client_clone {
                        test_node_clash_api_with_client(
                            client,
                            port,
                            &tag,
                            timeout_ms,
                            &test_url_clone,
                            secret_clone.as_deref(),
                        )
                        .await
                    } else {
                        test_node_clash_api(port, &tag, timeout_ms, &test_url_clone).await
                    }
                } else {
                    test_node_tcp(&node.server, node.port, timeout_ms).await
                };
                if res.is_ok() {
                    last_res = res;
                    break;
                }
                last_res = res;
            }
            let dto = match last_res {
                Ok(ms) => LatencyTestResult {
                    latency_ms: Some(ms),
                    error: None,
                },
                Err(err) => LatencyTestResult {
                    latency_ms: None,
                    error: Some(err),
                },
            };
            (node.id, dto)
        });
    }

    while let Some(res) = set.join_next().await {
        if let Ok((id, dto)) = res {
            results.insert(id, dto);
        }
    }

    results
}

pub async fn test_all_nodes(
    nodes: &[ProxyNode],
    clash_port: Option<u16>,
    timeout_ms: u64,
    test_url: &str,
    concurrency: usize,
    retries: usize,
) -> HashMap<String, LatencyTestResult> {
    test_all_nodes_with_secret(
        nodes,
        clash_port,
        None,
        timeout_ms,
        test_url,
        concurrency,
        retries,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::{classify_error, format_host_port};

    #[tokio::test]
    async fn download_stops_after_requested_size_even_if_server_keeps_streaming() {
        use std::time::Duration;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 2048];
            let received = socket.read(&mut request).await.unwrap();
            assert!(received > 0);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\n")
                .await
                .unwrap();
            socket.write_all(&vec![0u8; 8192]).await.unwrap();
            tokio::time::sleep(Duration::from_secs(3)).await;
        });
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            super::test_speed_via_http_proxy(port, 1024, 5, "http://example.com/test"),
        )
        .await
        .expect("test continued reading after its configured size");
        assert!(result.is_ok(), "{result:?}");
        server.abort();
    }

    #[test]
    fn format_host_port_brackets_ipv6() {
        assert_eq!(format_host_port("1.2.3.4", 443), "1.2.3.4:443");
        assert_eq!(format_host_port("2001:db8::1", 443), "[2001:db8::1]:443");
        assert_eq!(format_host_port("[2001:db8::1]", 443), "[2001:db8::1]:443");
    }

    #[test]
    fn classifies_tls_errors_as_not_secure() {
        assert_eq!(
            classify_error(
                "tls: failed to verify certificate: x509: certificate signed by unknown authority"
            ),
            "NOT Secure (TLS cert error — enable Allow Insecure in Settings)"
        );
    }

    #[test]
    fn classifies_timeout_refused_dns_and_generic() {
        assert_eq!(
            classify_error("context deadline exceeded (Client.Timeout)"),
            "Timeout"
        );
        assert_eq!(
            classify_error("dial tcp 1.2.3.4:443: connect: connection refused"),
            "Connection refused"
        );
        assert_eq!(
            classify_error("lookup bad.host.invalid: no such host"),
            "DNS error"
        );
        assert_eq!(
            classify_error("  some   unexpected   error  "),
            "some unexpected error"
        );
    }

    #[tokio::test]
    async fn measure_download_detects_stall() {
        use std::time::Duration;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req = [0u8; 1024];
            let _ = socket.read(&mut req).await.unwrap();
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\n")
                .await
                .unwrap();
            socket.write_all(&vec![0u8; 8192]).await.unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let client = reqwest::Client::new();
        let resp = client
            .get(format!("http://127.0.0.1:{port}/"))
            .send()
            .await
            .unwrap();
        let res = super::measure_download(
            resp,
            1_000_000,
            Duration::from_secs(2),
            Duration::from_millis(300),
        )
        .await;
        let err = res.expect_err("stalled download should error");
        assert!(err.starts_with("Stalled after"), "unexpected err: {err}");
        server.abort();
    }

    #[tokio::test]
    async fn measure_download_accepts_partial_on_slow_steady_stream() {
        use std::time::Duration;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req = [0u8; 1024];
            let _ = socket.read(&mut req).await.unwrap();
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\n")
                .await
                .unwrap();
            for _ in 0..40 {
                if socket.write_all(&vec![0u8; 16_384]).await.is_err() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });

        let client = reqwest::Client::new();
        let resp = client
            .get(format!("http://127.0.0.1:{port}/"))
            .send()
            .await
            .unwrap();
        let res = super::measure_download(
            resp,
            1_000_000,
            Duration::from_secs(1),
            Duration::from_millis(500),
        )
        .await;
        let mbps = res.expect("slow steady stream should return partial mbps");
        assert!(mbps > 0.0, "expected positive mbps, got {mbps}");
        server.abort();
    }

    #[tokio::test]
    async fn reqwest_error_text_includes_source_chain() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);

        let err = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/"))
            .send()
            .await
            .unwrap_err();
        let text = super::reqwest_error_text(&err);
        assert!(!text.is_empty());
        assert_eq!(classify_error(&text), "Connection refused");
    }
}
