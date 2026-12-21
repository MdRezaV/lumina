use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::stream::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};

use crate::models::{
    AppSettings, ChainConfig, GroupAutoPolicy, GroupKind, LuminaEvent, RouteRule, Setup,
    SpeedTestDirection,
};
use crate::runtime::LuminaRuntime;

const COOKIE_NAME: &str = "lumina_session";

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub remember: bool,
}

#[derive(Deserialize)]
pub struct SetPasswordRequest {
    pub username: String,
    pub password: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisableAuthRequest {
    pub current_password: Option<String>,
}

#[derive(Deserialize)]
pub struct CommandRequest {
    pub cmd: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Deserialize)]
pub struct EventsQuery {
    pub token: Option<String>,
}

#[derive(Serialize)]
struct ApiResponse<T: Serialize> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

fn ok_json<T: Serialize>(data: T) -> Response {
    Json(ApiResponse {
        ok: true,
        data: Some(data),
        error: None,
    })
    .into_response()
}

fn err_json(status: StatusCode, msg: impl Into<String>) -> Response {
    (
        status,
        Json(ApiResponse::<Value> {
            ok: false,
            data: None,
            error: Some(msg.into()),
        }),
    )
        .into_response()
}

fn extract_token(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    if let Some(auth_val) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(bearer) = auth_val
            .strip_prefix("Bearer ")
            .or_else(|| auth_val.strip_prefix("bearer "))
        {
            let trimmed = bearer.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix(&format!("{COOKIE_NAME}=")) {
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    query_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// The address the request came from. The X-Forwarded-For header is not
/// trusted: Lumina runs no reverse proxy, so the header is under the control
/// of the caller and would let anyone reset the lockout of a failed login.
fn client_ip(addr: SocketAddr) -> IpAddr {
    addr.ip()
}

fn check_auth(
    rt: &LuminaRuntime,
    addr: SocketAddr,
    headers: &HeaderMap,
    query_token: Option<&str>,
) -> Result<Option<String>, Response> {
    // A service that listens on the network without a password would hand the
    // whole proxy configuration to anyone who can reach it. The loopback
    // interface is the machine itself, so it is left alone.
    if !addr.ip().is_loopback() && !rt.auth.is_enabled() {
        return Err(err_json(
            StatusCode::UNAUTHORIZED,
            "Remote access requires the login password to be enabled.",
        ));
    }
    let token = extract_token(headers, query_token);
    if !rt.auth.is_enabled() {
        return Ok(token);
    }
    match token.as_deref().and_then(|t| rt.auth.verify_token(t)) {
        Some(_) => Ok(token),
        None => Err(err_json(
            StatusCode::UNAUTHORIZED,
            "Authentication required.",
        )),
    }
}

async fn health() -> Response {
    ok_json(json!({ "status": "ok" }))
}

async fn auth_status(State(rt): State<Arc<LuminaRuntime>>, headers: HeaderMap) -> Response {
    let token = extract_token(&headers, None);
    ok_json(rt.auth.status(token.as_deref()))
}

async fn auth_login(
    State(rt): State<Arc<LuminaRuntime>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Response {
    let ip = client_ip(addr);
    match rt
        .auth
        .login(ip, &req.username, &req.password, req.remember)
        .await
    {
        Ok(res) => {
            let is_https = headers
                .get("x-forwarded-proto")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.eq_ignore_ascii_case("https"))
                .unwrap_or(false);
            let secure_attr = if is_https { "; Secure" } else { "" };
            let cookie = format!(
                "{COOKIE_NAME}={}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}{}",
                res.token, res.max_age_secs, secure_attr
            );
            let mut resp = ok_json(&res);
            if let Ok(val) = HeaderValue::from_str(&cookie) {
                resp.headers_mut().insert(header::SET_COOKIE, val);
            }
            resp
        }
        Err(msg) => {
            let status = if msg.contains("Locked") || msg.contains("Too many") {
                StatusCode::TOO_MANY_REQUESTS
            } else {
                StatusCode::UNAUTHORIZED
            };
            err_json(status, msg)
        }
    }
}

async fn auth_logout(
    State(rt): State<Arc<LuminaRuntime>>,
    headers: HeaderMap,
    Json(_body): Json<Value>,
) -> Response {
    if let Some(tok) = extract_token(&headers, None) {
        let _ = rt.auth.logout(&tok);
    }
    let clear_cookie = format!("{COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0");
    let mut resp = ok_json(json!({ "loggedOut": true }));
    if let Ok(val) = HeaderValue::from_str(&clear_cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    resp
}

async fn auth_set_password(
    State(rt): State<Arc<LuminaRuntime>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<SetPasswordRequest>,
) -> Response {
    if let Err(resp) = check_auth(&rt, addr, &headers, None) {
        return resp;
    }
    // The password hash is deliberately slow, so it does not run on the
    // worker that also serves the rest of the service.
    let username = req.username;
    let password = req.password;
    let result =
        match tokio::task::spawn_blocking(move || rt.auth.set_password(&username, &password)).await
        {
            Ok(result) => result,
            Err(e) => {
                return err_json(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Password task failed: {e}"),
                )
            }
        };
    match result {
        Ok(()) => ok_json(json!({ "enabled": true })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn auth_change_password(
    State(rt): State<Arc<LuminaRuntime>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<ChangePasswordRequest>,
) -> Response {
    let token = match check_auth(&rt, addr, &headers, None) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let current_password = req.current_password;
    let new_password = req.new_password;
    let keep = token.clone();
    let result = match tokio::task::spawn_blocking(move || {
        rt.auth
            .change_password(&current_password, &new_password, keep.as_deref())
    })
    .await
    {
        Ok(result) => result,
        Err(e) => {
            return err_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Password task failed: {e}"),
            )
        }
    };
    match result {
        Ok(()) => ok_json(json!({ "changed": true })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn auth_disable(
    State(rt): State<Arc<LuminaRuntime>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<DisableAuthRequest>,
) -> Response {
    if let Err(resp) = check_auth(&rt, addr, &headers, None) {
        return resp;
    }
    let Some(pwd) = req.current_password.as_deref().filter(|p| !p.is_empty()) else {
        return err_json(StatusCode::BAD_REQUEST, "Current password is required.");
    };
    let password = pwd.to_string();
    let result = match tokio::task::spawn_blocking(move || rt.auth.disable(&password)).await {
        Ok(result) => result,
        Err(e) => {
            return err_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Password task failed: {e}"),
            )
        }
    };
    match result {
        Ok(()) => ok_json(json!({ "enabled": false })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

fn string_list(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn str_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .ok_or_else(|| format!("Missing string argument '{key}'"))
}

async fn handle_command(
    State(rt): State<Arc<LuminaRuntime>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<CommandRequest>,
) -> Response {
    if let Err(resp) = check_auth(&rt, addr, &headers, None) {
        return resp;
    }

    let args = &req.args;
    let res: Result<Value, String> = match req.cmd.as_str() {
        "get_bootstrap_state" => rt
            .get_bootstrap_state()
            .await
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        "add_profile_from_content" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match str_arg(args, "content") {
                Ok(content) => rt
                    .add_profile_from_content(name, content)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(e),
            }
        }
        "add_profile_from_url" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match str_arg(args, "url") {
                Ok(url) => rt
                    .add_profile_from_url(name, url)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(e),
            }
        }
        "update_profile_subscription" => match str_arg(args, "profileId") {
            Ok(id) => rt
                .update_profile_subscription(id)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            Err(e) => Err(e),
        },
        "update_profile_meta" => match (str_arg(args, "profileId"), str_arg(args, "name")) {
            (Ok(id), Ok(name)) => {
                let url = args
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let auto_update_hours = args
                    .get("autoUpdateHours")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as u32);
                rt.update_profile_meta(id, name, url, auto_update_hours)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
            }
            (Err(e), _) | (_, Err(e)) => Err(e),
        },
        "delete_profile" => match str_arg(args, "profileId") {
            Ok(id) => rt.delete_profile(id).await.map(|_| Value::Null),
            Err(e) => Err(e),
        },
        "set_active_profile" => match str_arg(args, "profileId") {
            Ok(id) => rt.set_active_profile(id).await.map(|_| Value::Null),
            Err(e) => Err(e),
        },
        "select_proxy_node" => match (str_arg(args, "profileId"), str_arg(args, "nodeId")) {
            (Ok(pid), Ok(nid)) => rt.select_proxy_node(pid, nid).await.map(|_| Value::Null),
            (Err(e), _) | (_, Err(e)) => Err(e),
        },
        "test_node_latency" => match (str_arg(args, "profileId"), str_arg(args, "nodeId")) {
            (Ok(pid), Ok(nid)) => rt
                .test_node_latency(pid, nid)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            (Err(e), _) | (_, Err(e)) => Err(e),
        },
        "website_monitor" if args["action"] == "history" => {
            match serde_json::from_value(args["history"].clone()) {
                Ok(request) => rt
                    .website_monitor
                    .history(request)
                    .await
                    .and_then(|history| {
                        serde_json::to_value(history).map_err(|error| error.to_string())
                    }),
                Err(error) => Err(format!("Invalid monitor history request: {error}")),
            }
        }
        "website_monitor" => {
            use crate::monitor_state::{MonitorConfig, MonitorMode};
            let action = args.get("action").and_then(Value::as_str).unwrap_or("get");
            let operation = match action {
                "get" => Ok(()),
                "stop" => rt.website_monitor.stop().await,
                "configure" | "start" | "check" => {
                    let mode = match action {
                        "start" => MonitorMode::Repeat,
                        "check" => MonitorMode::Once,
                        _ => MonitorMode::Idle,
                    };
                    match serde_json::from_value::<MonitorConfig>(args["config"].clone()) {
                        Ok(config) => rt.website_monitor.configure(config, mode).await,
                        Err(error) => Err(format!("Invalid monitor settings: {error}")),
                    }
                }
                _ => Err("Unknown monitoring action.".into()),
            };
            match operation {
                Ok(()) => rt.website_monitor.snapshot().await.and_then(|snapshot| {
                    serde_json::to_value(snapshot).map_err(|error| error.to_string())
                }),
                Err(error) => Err(error),
            }
        }
        "test_setup_latency" if args.get("websiteUrl").is_some() => {
            match str_arg(args, "websiteUrl") {
                Ok(website) => rt
                    .probe_website(&website, string_list(args, "setupIds"))
                    .await
                    .and_then(|value| {
                        serde_json::to_value(value).map_err(|error| error.to_string())
                    }),
                Err(error) => Err(error),
            }
        }
        "test_setup_latency" => match str_arg(args, "setupId") {
            Ok(id) => rt
                .test_setup_latency(&id)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            Err(e) => Err(e),
        },
        "test_all_latencies" => match str_arg(args, "profileId") {
            Ok(pid) => rt
                .test_all_latencies(pid)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            Err(e) => Err(e),
        },
        "test_node_speed" => match (str_arg(args, "profileId"), str_arg(args, "nodeId")) {
            (Ok(pid), Ok(nid)) => rt
                .test_node_speed(pid, nid)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            (Err(e), _) | (_, Err(e)) => Err(e),
        },
        "start_speed_test" => {
            let pid = str_arg(args, "profileId");
            let node_ids: Result<Vec<String>, String> = serde_json::from_value(
                args.get("nodeIds").cloned().unwrap_or(Value::Array(vec![])),
            )
            .map_err(|e| e.to_string());
            let dir: Result<SpeedTestDirection, String> =
                serde_json::from_value(args.get("direction").cloned().unwrap_or(json!("download")))
                    .map_err(|e| e.to_string());
            let size_mb = args.get("sizeMb").and_then(|v| v.as_u64()).unwrap_or(5) as u32;
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as u32;
            match (pid, node_ids, dir) {
                (Ok(p), Ok(n), Ok(d)) => rt
                    .start_speed_test(p, n, d, size_mb, limit)
                    .await
                    .map(|_| Value::Null),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => Err(e),
            }
        }
        "cancel_speed_test" => {
            rt.cancel_speed_test();
            Ok(Value::Null)
        }
        "get_active_auto_node" => rt
            .get_active_auto_node()
            .await
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        "connect" => rt.connect().await.map(|_| Value::Null),
        "disconnect" => rt.disconnect().await.map(|_| Value::Null),
        "save_settings" => {
            let parsed: Result<AppSettings, String> =
                serde_json::from_value(args.get("settings").cloned().unwrap_or(Value::Null))
                    .map_err(|e| e.to_string());
            match parsed {
                Ok(s) => {
                    let touches_custom_paths = s
                        .custom_core_path
                        .as_deref()
                        .is_some_and(|p| !p.trim().is_empty())
                        || s.custom_xray_path
                            .as_deref()
                            .is_some_and(|p| !p.trim().is_empty())
                        || s.custom_pattcore_path
                            .as_deref()
                            .is_some_and(|p| !p.trim().is_empty())
                        || s.custom_leaf_path
                            .as_deref()
                            .is_some_and(|p| !p.trim().is_empty())
                        || s.custom_mihomo_path
                            .as_deref()
                            .is_some_and(|p| !p.trim().is_empty())
                        || s.custom_concord_path
                            .as_deref()
                            .is_some_and(|p| !p.trim().is_empty());
                    if touches_custom_paths && !addr.ip().is_loopback() && !rt.auth.is_enabled() {
                        Err("Modifying custom core paths from a remote address requires authentication to be enabled.".to_string())
                    } else {
                        rt.save_settings(s)
                            .await
                            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
                    }
                }
                Err(e) => Err(e),
            }
        }
        "save_route_rules" => {
            // The rules belong to a setup. The one that is not given is the
            // default setup.
            let parsed: Result<Vec<RouteRule>, String> =
                serde_json::from_value(args.get("rules").cloned().unwrap_or(Value::Array(vec![])))
                    .map_err(|e| e.to_string());
            match parsed {
                Ok(r) => {
                    let setup_id = match args.get("setupId").and_then(|v| v.as_str()) {
                        Some(id) => Ok(id.to_string()),
                        None => rt
                            .default_setup()
                            .await
                            .map(|s| s.id)
                            .ok_or_else(|| "Setup not found.".to_string()),
                    };
                    match setup_id {
                        Ok(id) => rt
                            .save_setup_rules(id, r)
                            .await
                            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                        Err(e) => Err(e),
                    }
                }
                Err(e) => Err(e),
            }
        }
        "get_setups" => serde_json::to_value(rt.setup_views().await).map_err(|e| e.to_string()),
        "create_setup" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mixed_port = args
                .get("mixedPort")
                .and_then(|v| v.as_u64())
                .and_then(|v| u16::try_from(v).ok())
                .filter(|p| *p > 0);
            let http_port = args
                .get("httpPort")
                .and_then(|v| v.as_u64())
                .and_then(|v| u16::try_from(v).ok())
                .filter(|p| *p > 0);
            rt.create_setup(name, mixed_port, http_port)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "update_setup" => {
            let parsed: Result<Setup, String> =
                serde_json::from_value(args.get("setup").cloned().unwrap_or(Value::Null))
                    .map_err(|e| e.to_string());
            match parsed {
                Ok(s) => rt
                    .update_setup(s)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(e),
            }
        }
        "set_default_setup" => match str_arg(args, "setupId") {
            Ok(id) => rt
                .set_default_setup(id)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            Err(e) => Err(e),
        },
        "delete_setup" => match str_arg(args, "setupId") {
            Ok(id) => rt.delete_setup(id).await.map(|_| Value::Null),
            Err(e) => Err(e),
        },
        "connect_setup" => match str_arg(args, "setupId") {
            Ok(id) => rt.connect_setup(&id).await.map(|_| Value::Null),
            Err(e) => Err(e),
        },
        "disconnect_setup" => match str_arg(args, "setupId") {
            Ok(id) => rt.disconnect_setup(&id).await.map(|_| Value::Null),
            Err(e) => Err(e),
        },
        "export_setup_config" => match str_arg(args, "setupId") {
            Ok(id) => rt.export_setup_config(&id).await.map(Value::String),
            Err(e) => Err(e),
        },
        "clear_logs" => rt.clear_logs().await.map(|_| Value::Null),
        "get_groups" => serde_json::to_value(rt.group_views().await).map_err(|e| e.to_string()),
        "get_graph" => {
            let graph = rt.get_editor_graph().await;
            serde_json::to_value(graph).map_err(|e| e.to_string())
        }
        "save_graph" => {
            let graph: Result<crate::graph::RoutingGraph, String> = args
                .get("graph")
                .cloned()
                .ok_or_else(|| "Missing argument: graph".to_string())
                .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
            let apply = args.get("apply").and_then(|v| v.as_bool()).unwrap_or(false);
            match graph {
                Ok(g) => rt
                    .save_graph(g, apply)
                    .await
                    .and_then(|res| serde_json::to_value(res).map_err(|e| e.to_string())),
                Err(e) => Err(e),
            }
        }
        "reset_graph" => rt
            .reset_graph()
            .await
            .and_then(|res| serde_json::to_value(res).map_err(|e| e.to_string())),
        "create_group" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let kind = args
                .get("kind")
                .and_then(|v| v.as_str())
                .map(GroupKind::from_str)
                .unwrap_or_default();
            let profile_ids = string_list(args, "profileIds");
            rt.create_group(name, kind, profile_ids)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "update_group" => {
            let group_id = str_arg(args, "groupId");
            let name = args.get("name").and_then(|v| v.as_str()).map(String::from);
            let kind = args
                .get("kind")
                .and_then(|v| v.as_str())
                .map(GroupKind::from_str);
            let enabled = args.get("enabled").and_then(|v| v.as_bool());
            match group_id {
                Ok(id) => rt
                    .update_group(id, name, kind, enabled)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(e),
            }
        }
        "delete_group" => match str_arg(args, "groupId") {
            Ok(id) => rt.delete_group(id).await.map(|_| Value::Null),
            Err(e) => Err(e),
        },
        "set_group_profiles" => {
            let group_id = str_arg(args, "groupId");
            let profile_ids = string_list(args, "profileIds");
            match group_id {
                Ok(id) => rt
                    .set_group_profiles(id, profile_ids)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(e),
            }
        }
        "select_group_member" => match (str_arg(args, "groupId"), str_arg(args, "fingerprint")) {
            (Ok(group_id), Ok(fingerprint)) => rt
                .select_group_member(group_id, fingerprint)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            (Err(e), _) | (_, Err(e)) => Err(e),
        },
        "set_active_group" => {
            let group_id = args
                .get("groupId")
                .and_then(|v| v.as_str())
                .map(String::from)
                .filter(|id| !id.trim().is_empty());
            rt.set_active_group(group_id).await.map(|_| Value::Null)
        }
        "save_group_policy" => {
            let group_id = str_arg(args, "groupId");
            let policy: Result<GroupAutoPolicy, String> =
                serde_json::from_value(args.get("policy").cloned().unwrap_or(Value::Null))
                    .map_err(|e| e.to_string());
            match (group_id, policy) {
                (Ok(group_id), Ok(policy)) => rt
                    .save_group_policy(group_id, policy)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "save_group_chain" => {
            let group_id = str_arg(args, "groupId");
            let chain: Result<ChainConfig, String> =
                serde_json::from_value(args.get("chain").cloned().unwrap_or(Value::Null))
                    .map_err(|e| e.to_string());
            match (group_id, chain) {
                (Ok(group_id), Ok(chain)) => rt
                    .save_group_chain(group_id, chain)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "run_group_policy" => {
            let group_id = str_arg(args, "groupId");
            let refresh = args
                .get("refresh")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match group_id {
                Ok(id) => rt.run_group_policy(&id, refresh).await.map(Value::String),
                Err(e) => Err(e),
            }
        }
        "cancel_group_policy" => match str_arg(args, "groupId") {
            Ok(id) => {
                rt.cancel_group_policy(&id).await;
                Ok(Value::Null)
            }
            Err(e) => Err(e),
        },
        "start_group_speed_test" => {
            let group_id = str_arg(args, "groupId");
            let dir: Result<SpeedTestDirection, String> =
                serde_json::from_value(args.get("direction").cloned().unwrap_or(json!("download")))
                    .map_err(|e| e.to_string());
            let size_mb = args.get("sizeMb").and_then(|v| v.as_u64()).unwrap_or(5) as u32;
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as u32;
            match (group_id, dir) {
                (Ok(id), Ok(dir)) => rt
                    .start_group_speed_test(id, dir, size_mb, limit)
                    .await
                    .map(|_| Value::Null),
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "get_core_info" => {
            serde_json::to_value(rt.get_core_info().await).map_err(|e| e.to_string())
        }
        "download_core" => {
            let core_type: Option<crate::models::CoreType> = args
                .get("coreType")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok());
            let tag: Option<String> = args
                .get("tag")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            rt.download_core(core_type, tag)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "export_active_singbox_config" => {
            // The default setup, unless another one is asked for.
            let setup_id = match args.get("setupId").and_then(|v| v.as_str()) {
                Some(id) => Ok(id.to_string()),
                None => rt
                    .default_setup()
                    .await
                    .map(|s| s.id)
                    .ok_or_else(|| "Setup not found.".to_string()),
            };
            match setup_id {
                Ok(id) => rt.export_setup_config(&id).await.map(Value::String),
                Err(e) => Err(e),
            }
        }
        "register_warp_account" => rt
            .register_warp_account()
            .await
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        "get_service_status" => {
            serde_json::to_value(rt.get_service_status()).map_err(|e| e.to_string())
        }
        "set_start_on_boot" => {
            let enabled = args
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            rt.set_start_on_boot(enabled)
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "get_connections" => {
            let setup_id = args
                .get("setupId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            rt.get_connections(setup_id)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "close_connection" => {
            let setup_id = args
                .get("setupId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            match str_arg(args, "connectionId") {
                Ok(connection_id) => rt
                    .close_connection(setup_id, connection_id)
                    .await
                    .map(|_| Value::Null),
                Err(e) => Err(e),
            }
        }
        "close_all_connections" => {
            let setup_id = args
                .get("setupId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            rt.close_all_connections(setup_id)
                .await
                .map(|_| Value::Null)
        }
        "test_route" => {
            let setup_id = args
                .get("setupId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let port = args
                .get("port")
                .and_then(|v| v.as_u64())
                .and_then(|p| u16::try_from(p).ok())
                .filter(|p| *p > 0);
            match str_arg(args, "query") {
                Ok(query) => rt
                    .test_route(setup_id, query, port)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(e),
            }
        }
        "run_leak_test" => {
            let setup_id = args
                .get("setupId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            rt.run_leak_test(setup_id)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "get_lan_share_info" => {
            let setup_id = args
                .get("setupId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            rt.get_lan_share_info(setup_id)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "get_kill_switch_status" => {
            serde_json::to_value(rt.get_kill_switch_status().await).map_err(|e| e.to_string())
        }
        "set_kill_switch" => {
            let enabled = args
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            rt.set_kill_switch(enabled)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "export_backup" => rt
            .export_backup()
            .await
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        "import_backup" => {
            let bundle_val = args.get("bundle").cloned().unwrap_or(Value::Null);
            match serde_json::from_value::<crate::models::BackupBundle>(bundle_val) {
                Ok(bundle) => rt
                    .import_backup(bundle)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid backup bundle: {e}")),
            }
        }
        "get_current_network" => {
            serde_json::to_value(rt.get_current_network().await).map_err(|e| e.to_string())
        }
        "get_node_reliability" => {
            serde_json::to_value(rt.get_node_reliability().await).map_err(|e| e.to_string())
        }
        "check_core_update" => {
            let core_type = args
                .get("coreType")
                .cloned()
                .and_then(|v| serde_json::from_value::<crate::models::CoreType>(v).ok());
            rt.check_core_update(core_type)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "upgrade_core" => {
            let core_type = args
                .get("coreType")
                .cloned()
                .and_then(|v| serde_json::from_value::<crate::models::CoreType>(v).ok());
            rt.upgrade_core(core_type)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        other => Err(format!("Unknown command: {other}")),
    };

    match res {
        Ok(data) => ok_json(data),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

fn resync_event(skipped: u64) -> Event {
    Event::default()
        .event("resync")
        .data(json!({ "skipped": skipped }).to_string())
}

async fn sse_events(
    State(rt): State<Arc<LuminaRuntime>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<EventsQuery>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Response> {
    check_auth(&rt, addr, &headers, query.token.as_deref())?;
    let rx = rt.events.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => {
            let name = match &ev {
                LuminaEvent::Status(_) => "status",
                LuminaEvent::Stats(_) => "stats",
                LuminaEvent::Log(_) => "log",
                LuminaEvent::SpeedProgress(_) => "speed-progress",
                LuminaEvent::Resync => return Some(Ok(resync_event(0))),
            };
            let json = serde_json::to_string(&ev).unwrap_or_default();
            Some(Ok(Event::default().event(name).data(json)))
        }
        Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(skipped)) => {
            Some(Ok(resync_event(skipped)))
        }
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

pub fn build_router(rt: Arc<LuminaRuntime>, web_dir: Option<PathBuf>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin([
            HeaderValue::from_static("http://localhost:1420"),
            HeaderValue::from_static("http://127.0.0.1:1420"),
            HeaderValue::from_static("tauri://localhost"),
            HeaderValue::from_static("https://tauri.localhost"),
        ])
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
        .allow_credentials(true);

    let mut router = Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/status", get(auth_status))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/auth/set-password", post(auth_set_password))
        .route("/api/auth/change-password", post(auth_change_password))
        .route("/api/auth/disable", post(auth_disable))
        .route("/api/command", post(handle_command))
        .route("/api/events", get(sse_events))
        .layer(cors)
        .with_state(rt);

    if let Some(dir) = web_dir {
        if dir.is_dir() {
            let index = dir.join("index.html");
            let serve = ServeDir::new(dir).not_found_service(ServeFile::new(index));
            router = router.fallback_service(serve);
        }
    }

    router
}

pub async fn serve_http(
    rt: Arc<LuminaRuntime>,
    bind: IpAddr,
    port: u16,
    web_dir: Option<PathBuf>,
) -> Result<(), String> {
    // A service that listens on the network without a password would hand the
    // whole proxy configuration to anyone who can reach it, so it refuses to
    // start in that state.
    if !bind.is_loopback() && !rt.auth.is_enabled() {
        return Err(format!(
            "Refusing to listen on {bind} without a login password. Set one first, or bind to 127.0.0.1."
        ));
    }
    let mut shutdown_rx = rt.shutdown_tx.subscribe();
    let addr = SocketAddr::new(bind, port);
    let router = build_router(rt, web_dir);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("Failed to bind {addr}: {e}"))?;
    eprintln!("luminad listening on http://{addr}");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        while !*shutdown_rx.borrow() {
            if shutdown_rx.changed().await.is_err() {
                break;
            }
        }
    })
    .await
    .map_err(|e| format!("HTTP server error: {e}"))
}

pub fn default_bind_addr() -> IpAddr {
    IpAddr::V4(Ipv4Addr::LOCALHOST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::LuminaRuntime;
    use std::fs;
    use std::net::Ipv4Addr;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lumina-server-test-{name}-{}",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn runtime(name: &str) -> (LuminaRuntime, PathBuf) {
        let dir = temp_dir(name);
        let rt = LuminaRuntime::init(dir.clone()).expect("runtime");
        (rt, dir)
    }

    fn addr(ip: std::net::IpAddr) -> SocketAddr {
        SocketAddr::new(ip, 17420)
    }

    #[test]
    fn the_forwarded_header_does_not_change_the_address_of_the_caller() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", HeaderValue::from_static("203.0.113.7"));
        let peer = addr(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));
        // The header is under the control of the caller, so it must not
        // decide who the caller is.
        assert_eq!(client_ip(peer), std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));
    }

    #[test]
    fn a_remote_caller_without_a_password_is_refused() {
        let (rt, dir) = runtime("remote");
        let remote = addr(std::net::IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)));
        let response = check_auth(&rt, remote, &HeaderMap::new(), None)
            .expect_err("a remote caller must be refused");
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_machine_itself_is_allowed_without_a_password() {
        let (rt, dir) = runtime("loopback");
        let local = addr(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert!(check_auth(&rt, local, &HeaderMap::new(), None).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_password_is_needed_once_it_is_set() {
        let (rt, dir) = runtime("password");
        rt.auth.set_password("admin", "secret1234").unwrap();

        let local = addr(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));
        let refused = check_auth(&rt, local, &HeaderMap::new(), None)
            .expect_err("a caller without a token must be refused");
        assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);

        let session = rt
            .auth
            .login(
                std::net::IpAddr::V4(Ipv4Addr::LOCALHOST),
                "admin",
                "secret1234",
                false,
            )
            .await
            .unwrap();

        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", session.token)).unwrap(),
        );
        assert!(check_auth(&rt, local, &headers, None).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }
}
