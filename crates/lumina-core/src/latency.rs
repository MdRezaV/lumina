use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::net::TcpStream;
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::config_gen::node_tag;
use crate::models::ProxyNode;

#[derive(Deserialize)]
struct ClashDelayResponse {
    delay: Option<u32>,
}

#[derive(Deserialize)]
struct ClashGroupResponse {
    now: Option<String>,
}

pub async fn test_node_tcp(server: &str, port: u16, timeout_ms: u64) -> Option<u32> {
    let addr = format!("{server}:{port}");
    let start = Instant::now();
    match timeout(Duration::from_millis(timeout_ms), TcpStream::connect(&addr)).await {
        Ok(Ok(_stream)) => Some(start.elapsed().as_millis().max(1) as u32),
        _ => None,
    }
}

pub async fn test_node_clash_api(clash_port: u16, tag: &str, timeout_ms: u64) -> Option<u32> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms + 500))
        .build()
        .ok()?;
    let encoded_tag = url::form_urlencoded::byte_serialize(tag.as_bytes()).collect::<String>();
    let url = format!(
        "http://127.0.0.1:{clash_port}/proxies/{encoded_tag}/delay?timeout={timeout_ms}&url=http://www.gstatic.com/generate_204"
    );
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: ClashDelayResponse = resp.json().await.ok()?;
    body.delay
}

pub async fn get_clash_group_now(clash_port: u16, group: &str) -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .ok()?;
    let encoded = url::form_urlencoded::byte_serialize(group.as_bytes()).collect::<String>();
    let url = format!("http://127.0.0.1:{clash_port}/proxies/{encoded}");
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: ClashGroupResponse = resp.json().await.ok()?;
    body.now
}

pub async fn test_speed_via_http_proxy(http_port: u16, download_bytes: usize) -> Option<f64> {
    let timeout_secs = (15 + (download_bytes / 1_000_000) * 2).clamp(15, 120) as u64;
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{http_port}")).ok()?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .ok()?;
    let url = format!("https://speed.cloudflare.com/__down?bytes={download_bytes}");
    let start = Instant::now();
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    let secs = start.elapsed().as_secs_f64();
    if secs <= 0.0 || bytes.is_empty() {
        return None;
    }
    let mbps = (bytes.len() as f64 * 8.0) / secs / 1_000_000.0;
    Some((mbps * 100.0).round() / 100.0)
}

pub async fn test_upload_via_http_proxy(http_port: u16, upload_bytes: usize) -> Option<f64> {
    let timeout_secs = (15 + (upload_bytes / 1_000_000) * 2).clamp(15, 120) as u64;
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{http_port}")).ok()?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .ok()?;
    let payload = vec![0u8; upload_bytes];
    let start = Instant::now();
    let resp = client
        .post("https://speed.cloudflare.com/__up")
        .body(payload)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let secs = start.elapsed().as_secs_f64();
    if secs <= 0.0 {
        return None;
    }
    let mbps = (upload_bytes as f64 * 8.0) / secs / 1_000_000.0;
    Some((mbps * 100.0).round() / 100.0)
}

pub async fn test_all_nodes(
    nodes: &[ProxyNode],
    clash_port: Option<u16>,
    timeout_ms: u64,
) -> HashMap<String, Option<u32>> {
    let mut results = HashMap::new();
    let mut set = JoinSet::new();

    for node in nodes.iter().cloned() {
        set.spawn(async move {
            let latency = if let Some(port) = clash_port {
                let tag = node_tag(&node);
                test_node_clash_api(port, &tag, timeout_ms).await
            } else {
                test_node_tcp(&node.server, node.port, timeout_ms).await
            };
            (node.id, latency)
        });
    }

    while let Some(res) = set.join_next().await {
        if let Ok((id, latency)) = res {
            results.insert(id, latency);
        }
    }

    results
}
