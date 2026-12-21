use std::path::Path;
use std::time::Duration;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::Utc;
use serde::Deserialize;
use tokio::process::Command;

use crate::models::{CoreType, WarpConfig};

#[derive(Deserialize)]
struct CfRegResponse {
    config: CfConfig,
}

#[derive(Deserialize)]
struct CfConfig {
    client_id: Option<String>,
    interface: CfInterface,
    peers: Vec<CfPeer>,
}

#[derive(Deserialize)]
struct CfInterface {
    addresses: CfAddresses,
}

#[derive(Deserialize)]
struct CfAddresses {
    v4: String,
    v6: String,
}

#[derive(Deserialize)]
struct CfPeer {
    public_key: String,
}

fn normalize_wg_key(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let bytes = STANDARD
        .decode(trimmed)
        .or_else(|_| STANDARD_NO_PAD.decode(trimmed))
        .or_else(|_| URL_SAFE.decode(trimmed))
        .or_else(|_| URL_SAFE_NO_PAD.decode(trimmed))
        .map_err(|e| format!("Invalid WireGuard key encoding: {e}"))?;
    if bytes.len() != 32 {
        return Err(format!(
            "Unexpected WireGuard key length: {} bytes",
            bytes.len()
        ));
    }
    Ok(STANDARD.encode(bytes))
}

async fn generate_wg_keypair(
    core_bin: &Path,
    core_type: &CoreType,
) -> Result<(String, String), String> {
    let args: &[&str] = match core_type {
        CoreType::SingBox => &["generate", "wg-keypair"],
        CoreType::Xray | CoreType::PattCore => &["x25519"],
        CoreType::Leaf | CoreType::Mihomo | CoreType::Concord => {
            return Err(
                "This core cannot generate WireGuard keypairs. Switch to sing-box or Xray first."
                    .to_string(),
            )
        }
    };
    let output = tokio::time::timeout(
        Duration::from_secs(10),
        Command::new(core_bin).args(args).output(),
    )
    .await
    .map_err(|_| "Keypair generation timed out.".to_string())?
    .map_err(|e| format!("Failed to run keypair generator: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Keypair generation failed: {stderr}"));
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut private_key = None;
    let mut public_key = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed
            .strip_prefix("PrivateKey:")
            .or_else(|| trimmed.strip_prefix("Private key:"))
            .or_else(|| trimmed.strip_prefix("PrivateKey ="))
        {
            private_key = Some(val.trim().to_string());
        } else if let Some(val) = trimmed
            .strip_prefix("PublicKey:")
            .or_else(|| trimmed.strip_prefix("Public key:"))
            .or_else(|| trimmed.strip_prefix("Password:"))
            .or_else(|| trimmed.strip_prefix("PublicKey ="))
        {
            public_key = Some(val.trim().to_string());
        }
    }

    match (private_key, public_key) {
        (Some(priv_k), Some(pub_k)) => Ok((normalize_wg_key(&priv_k)?, normalize_wg_key(&pub_k)?)),
        _ => Err("Could not parse keypair from core output".to_string()),
    }
}

fn ensure_cidr(addr: &str, suffix: &str) -> String {
    let trimmed = addr.trim();
    if trimmed.contains('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}{suffix}")
    }
}

pub async fn register_warp(core_bin: &Path, core_type: &CoreType) -> Result<WarpConfig, String> {
    let (private_key, public_key) = generate_wg_keypair(core_bin, core_type).await?;

    let client = reqwest::Client::builder()
        .user_agent("okhttp/3.12.1")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let tos = Utc::now().format("%Y-%m-%dT%H:%M:%S.000Z").to_string();
    let payload = serde_json::json!({
        "key": public_key,
        "install_id": "",
        "fcm_token": "",
        "tos": tos,
        "model": "PC",
        "serial_number": "",
        "type": "Android",
        "locale": "en_US"
    });

    let resp: CfRegResponse = client
        .post("https://api.cloudflareclient.com/v0a2158/reg")
        .header("CF-Client-Version", "a-6.10-2158")
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("WARP registration request failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("WARP registration rejected: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse WARP response: {e}"))?;

    let peer_public_key = resp
        .config
        .peers
        .first()
        .map(|p| p.public_key.clone())
        .ok_or_else(|| "WARP response missing peer public key".to_string())?;

    let reserved = resp
        .config
        .client_id
        .as_deref()
        .and_then(|cid| STANDARD.decode(cid.trim()).ok())
        .map(|bytes| bytes.into_iter().take(3).collect())
        .unwrap_or_default();

    Ok(WarpConfig {
        private_key,
        public_key,
        peer_public_key,
        address_v4: ensure_cidr(&resp.config.interface.addresses.v4, "/32"),
        address_v6: ensure_cidr(&resp.config.interface.addresses.v6, "/128"),
        endpoint_host: "162.159.192.1".to_string(),
        endpoint_port: 2408,
        reserved,
        mtu: 1280,
    })
}

#[cfg(test)]
mod tests {
    use super::{ensure_cidr, normalize_wg_key};

    #[test]
    fn normalizes_url_safe_unpadded_xray_keys_to_standard_padded() {
        let raw_bytes = [7u8; 32];
        let url_unpadded =
            base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, raw_bytes);
        let std_padded =
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, raw_bytes);
        assert_eq!(normalize_wg_key(&url_unpadded).unwrap(), std_padded);
        assert_eq!(normalize_wg_key(&std_padded).unwrap(), std_padded);
        assert!(normalize_wg_key("too-short").is_err());
    }

    #[test]
    fn ensure_cidr_appends_suffix_only_when_missing() {
        assert_eq!(ensure_cidr("172.16.0.2", "/32"), "172.16.0.2/32");
        assert_eq!(ensure_cidr("172.16.0.2/32", "/32"), "172.16.0.2/32");
    }
}
