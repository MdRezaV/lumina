//! Minimal client for the local Xray routing service.
//!
//! Xray's RoutingService uses two length-delimited protobuf messages here.
//! The controller is bound to loopback by the generated configuration.
use std::time::Duration;

use reqwest::Client;

const SERVICE: &str = "xray.app.router.command.RoutingService";
const MAX_MESSAGE: usize = 1024 * 1024;

fn write_varint(mut value: usize, output: &mut Vec<u8>) {
    while value >= 0x80 {
        output.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    output.push(value as u8);
}

fn read_varint(input: &mut &[u8]) -> Option<usize> {
    let mut value = 0usize;
    for shift in (0..usize::BITS).step_by(7) {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        value = value.checked_add(usize::from(byte & 0x7f).checked_shl(shift)?)?;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn write_string(field: u8, value: &str, output: &mut Vec<u8>) {
    output.push(field << 3 | 2);
    write_varint(value.len(), output);
    output.extend_from_slice(value.as_bytes());
}

fn fields(mut input: &[u8]) -> Option<Vec<(usize, &[u8])>> {
    let mut result = Vec::new();
    while !input.is_empty() {
        let key = read_varint(&mut input)?;
        let number = key >> 3;
        if number == 0 {
            return None;
        }
        match key & 7 {
            0 => {
                read_varint(&mut input)?;
            }
            1 => {
                input = input.get(8..)?;
            }
            2 => {
                let len = read_varint(&mut input)?;
                let (value, remaining) = input.split_at_checked(len)?;
                result.push((number, value));
                input = remaining;
            }
            5 => {
                input = input.get(4..)?;
            }
            _ => return None,
        }
    }
    Some(result)
}

fn field(input: &[u8], number: usize) -> Option<&[u8]> {
    fields(input)?
        .into_iter()
        .find_map(|(id, value)| (id == number).then_some(value))
}

fn current_target(response: &[u8]) -> Option<Option<String>> {
    let balancer = field(response, 1)?;
    let entries = fields(balancer)?;
    if let Some(override_info) = entries
        .iter()
        .find_map(|(id, value)| (*id == 5).then_some(*value))
    {
        if let Some(target) = field(override_info, 2) {
            let target = std::str::from_utf8(target).ok()?;
            if !target.is_empty() {
                return Some(Some(target.to_string()));
            }
        }
    }
    let Some(principal) = entries
        .iter()
        .find_map(|(id, value)| (*id == 6).then_some(*value))
    else {
        return Some(None);
    };
    let candidates: Vec<_> = fields(principal)?
        .into_iter()
        .filter_map(|(id, value)| (id == 1).then_some(value))
        .collect();
    if candidates.len() > 1 {
        return None;
    }
    let Some(value) = candidates.first() else {
        return Some(None);
    };
    let value = std::str::from_utf8(value).ok()?;
    Some((!value.is_empty()).then(|| value.to_string()))
}

pub(crate) struct XrayControl {
    client: Client,
    port: u16,
}

impl XrayControl {
    pub(crate) fn new(port: u16) -> Self {
        Self {
            client: Client::builder()
                .no_proxy()
                .http2_prior_knowledge()
                .timeout(Duration::from_millis(1400))
                .build()
                .expect("static local controller client options"),
            port,
        }
    }

    async fn call(&self, method: &str, message: Vec<u8>) -> Option<Vec<u8>> {
        if message.len() > MAX_MESSAGE {
            return None;
        }
        let mut frame = Vec::with_capacity(message.len() + 5);
        frame.push(0);
        frame.extend_from_slice(&(message.len() as u32).to_be_bytes());
        frame.extend_from_slice(&message);
        let response = self
            .client
            .post(format!("http://127.0.0.1:{}/{SERVICE}/{method}", self.port))
            .header("content-type", "application/grpc")
            .header("te", "trailers")
            .body(frame)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let bytes = response.bytes().await.ok()?;
        if bytes.len() < 5 || bytes.len() > MAX_MESSAGE + 5 || bytes[0] != 0 {
            return None;
        }
        let len = u32::from_be_bytes(bytes[1..5].try_into().ok()?) as usize;
        (len == bytes.len() - 5).then(|| bytes[5..].to_vec())
    }

    pub(crate) async fn current_state(&self, group: &str) -> Option<Option<String>> {
        let mut request = Vec::new();
        write_string(1, group, &mut request);
        current_target(&self.call("GetBalancerInfo", request).await?)
    }

    pub(crate) async fn current(&self, group: &str) -> Option<String> {
        self.current_state(group).await.flatten()
    }

    pub(crate) async fn change(&self, group: &str, member: &str) -> bool {
        let mut request = Vec::new();
        write_string(1, group, &mut request);
        write_string(2, member, &mut request);
        if self.call("OverrideBalancerTarget", request).await.is_none() {
            return false;
        }
        self.current(group).await.as_deref() == Some(member)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_override_and_unambiguous_principal_target() {
        let mut principal = Vec::new();
        write_string(1, "node-a", &mut principal);
        let mut balancer = Vec::new();
        balancer.push(6 << 3 | 2);
        write_varint(principal.len(), &mut balancer);
        balancer.extend(principal);
        let mut response = vec![10];
        write_varint(balancer.len(), &mut response);
        response.extend(balancer);
        assert_eq!(
            current_target(&response).flatten().as_deref(),
            Some("node-a")
        );
        assert!(current_target(&[0xff]).is_none());
    }

    // Fixed Groups can only use live selection if the routing service can
    // override a balancer with a preloaded outbound outside its default selector.
    async fn override_outside_selector(binary: std::ffi::OsString) {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let folder =
            std::env::temp_dir().join(format!("lumina-fixed-override-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("config.json");
        let config = serde_json::json!({
            "log": { "loglevel": "error" },
            "api": { "tag": "api", "services": ["RoutingService"] },
            "inbounds": [{ "tag": "api", "listen": "127.0.0.1", "port": port,
                "protocol": "dokodemo-door", "settings": { "address": "127.0.0.1" } }],
            "outbounds": [
                { "tag": "proxy-a", "protocol": "freedom", "settings": {} },
                { "tag": "proxy-b", "protocol": "freedom", "settings": {} },
                { "tag": "api", "protocol": "freedom", "settings": {} }
            ],
            "routing": { "rules": [{ "type": "field", "inboundTag": ["api"], "outboundTag": "api" }],
                "balancers": [{ "tag": "fixed", "selector": ["proxy-a"], "strategy": { "type": "random" } }] }
        });
        std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        let mut child = tokio::process::Command::new(binary)
            .arg("run")
            .arg("-c")
            .arg(&path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(4), async {
            while tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .is_err()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let controller = XrayControl::new(port);
        let pid = child.id();
        assert!(controller.change("fixed", "proxy-b").await);
        assert_eq!(
            controller.current("fixed").await.as_deref(),
            Some("proxy-b")
        );
        assert!(controller.change("fixed", "proxy-a").await);
        assert_eq!(
            controller.current("fixed").await.as_deref(),
            Some("proxy-a")
        );
        assert_eq!(child.id(), pid);
        child.kill().await.unwrap();
        child.wait().await.unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn xray_can_override_a_preloaded_outbound_outside_the_default_selector() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_XRAY") {
            override_outside_selector(binary).await;
        }
    }

    #[tokio::test]
    async fn pattcore_can_override_a_preloaded_outbound_outside_the_default_selector() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_PATTCORE") {
            override_outside_selector(binary).await;
        }
    }

    #[tokio::test]
    async fn controls_a_real_xray_balancer_without_restarting() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_XRAY") else {
            return;
        };
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let folder =
            std::env::temp_dir().join(format!("lumina-xray-control-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("config.json");
        let config = serde_json::json!({
            "log": { "loglevel": "error" },
            "api": { "tag": "api", "services": ["RoutingService"] },
            "inbounds": [{ "tag": "api", "listen": "127.0.0.1", "port": port,
                "protocol": "dokodemo-door", "settings": { "address": "127.0.0.1" } }],
            "outbounds": [
                { "tag": "proxy-a", "protocol": "freedom", "settings": {} },
                { "tag": "proxy-b", "protocol": "freedom", "settings": {} },
                { "tag": "api", "protocol": "freedom", "settings": {} }
            ],
            "routing": { "rules": [{ "type": "field", "inboundTag": ["api"], "outboundTag": "api" }],
                "balancers": [{ "tag": "fixture", "selector": ["proxy-"], "strategy": { "type": "random" } }] }
        });
        std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        let mut child = tokio::process::Command::new(bin)
            .arg("run")
            .arg("-c")
            .arg(&path)
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                if tokio::net::TcpStream::connect(("127.0.0.1", port))
                    .await
                    .is_ok()
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let controller = XrayControl::new(port);
        let pid = child.id();
        assert!(controller.change("fixture", "proxy-b").await);
        assert_eq!(
            controller.current("fixture").await.as_deref(),
            Some("proxy-b")
        );
        assert!(controller.change("fixture", "proxy-a").await);
        assert_eq!(
            controller.current("fixture").await.as_deref(),
            Some("proxy-a")
        );
        assert!(!controller.change("missing", "proxy-a").await);
        assert_eq!(child.id(), pid);
        child.kill().await.unwrap();
        child.wait().await.unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }
}
