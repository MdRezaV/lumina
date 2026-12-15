//! The client of the luminad service.
//!
//! The service speaks one small protocol: a JSON envelope around every
//! answer, one command endpoint, and a stream of events for the live
//! counters. Nothing here knows about the interface.

use lumina_core::models::LuminaEvent;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;

/// Where the service lives when nothing else is said.
pub const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:17420";

/// A request that did not work.
#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ApiError {}

/// The client of one service.
#[derive(Clone)]
pub struct ApiClient {
    base: String,
    token: Option<String>,
    http: reqwest::blocking::Client,
}

impl ApiClient {
    pub fn new(base: &str) -> Self {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        Self {
            base: base.trim_end_matches('/').to_string(),
            token: None,
            http,
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// Points the client at another service.
    pub fn set_base(&mut self, base: &str) {
        let next = base.trim().trim_end_matches('/').to_string();
        if !next.is_empty() {
            self.base = next;
        }
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    /// Runs one command of the service.
    pub fn command<T: DeserializeOwned>(&self, cmd: &str, args: Value) -> Result<T, ApiError> {
        let body = json!({ "cmd": cmd, "args": args });
        self.request::<T>("/api/command", Some(body))
    }

    /// Reads one path of the service.
    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        self.request::<T>(path, None)
    }

    /// Sends a JSON POST request to one path of the service.
    pub fn post<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T, ApiError> {
        self.request::<T>(path, Some(body))
    }

    fn request<T: DeserializeOwned>(&self, path: &str, body: Option<Value>) -> Result<T, ApiError> {
        let url = format!("{}{}", self.base, path);
        let mut request = match &body {
            Some(_) => self.http.post(&url),
            None => self.http.get(&url),
        };
        if let Some(body) = &body {
            request = request.json(body);
        }
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }

        let response = request.send().map_err(|e| ApiError {
            status: 0,
            message: e.to_string(),
        })?;
        let status = response.status().as_u16();
        let text = response.text().map_err(|e| ApiError {
            status,
            message: e.to_string(),
        })?;
        let payload: Value = serde_json::from_str(&text).unwrap_or(Value::Null);

        if status == 401 {
            return Err(ApiError {
                status,
                message: "the service refused the token".to_string(),
            });
        }

        let ok = payload.get("ok").and_then(Value::as_bool).unwrap_or(false);
        if !ok {
            let message = payload
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("the request failed")
                .to_string();
            return Err(ApiError { status, message });
        }

        let data = payload.get("data").cloned().unwrap_or(Value::Null);
        serde_json::from_value(data).map_err(|e| ApiError {
            status,
            message: e.to_string(),
        })
    }
}

/// Reads the event feed of the service on its own thread and hands the
/// events over through the channel.
pub fn spawn_event_stream(
    base: String,
    token: Option<String>,
    sender: async_channel::Sender<LuminaEvent>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("lumina-events".to_string())
        .spawn(move || {
            let mut url = format!("{}/api/events", base.trim_end_matches('/'));
            if let Some(token) = &token {
                url.push_str(&format!("?token={}", token));
            }
            loop {
                let mut request = reqwest::blocking::Client::new().get(&url);
                if let Some(token) = &token {
                    request = request.bearer_auth(token);
                }
                if let Ok(response) = request.send() {
                    read_events(response, &sender)
                }
                // The service may be restarting; wait a moment and try again.
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        })
        .expect("the event thread could not be started")
}

fn read_events(
    mut response: reqwest::blocking::Response,
    sender: &async_channel::Sender<LuminaEvent>,
) {
    let mut buffer = String::new();
    let mut chunk = [0u8; 4096];
    loop {
        let read = match response.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        buffer.push_str(&String::from_utf8_lossy(&chunk[..read]));

        while let Some(pos) = buffer.find("\n\n") {
            let block = buffer[..pos].to_string();
            buffer = buffer[pos + 2..].to_string();

            let mut name = String::new();
            let mut data = String::new();
            for line in block.lines() {
                if let Some(rest) = line.strip_prefix("event:") {
                    name = rest.trim().to_string();
                } else if let Some(rest) = line.strip_prefix("data:") {
                    data = rest.trim().to_string();
                }
            }
            if name.is_empty() || data.is_empty() {
                continue;
            }
            if let Ok(event) = serde_json::from_str::<LuminaEvent>(&data) {
                let _ = sender.send_blocking(event);
            }
        }
    }
}
