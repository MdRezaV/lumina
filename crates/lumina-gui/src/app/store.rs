//! The state of the interface.
//!
//! One entity holds everything the pages read: the state of the service,
//! the live counters, the page that is open and the theme. The pages ask
//! the store to do things; the store talks to the service and tells the
//! pages what changed.

use gpui::{Context, FocusHandle, SharedString};
use lumina_core::models::{
    ActiveConnectionsSnapshot, AppSettings, AuthStatus, BootstrapState, LanShareInfo,
    LeakTestResult, LogEntry, LuminaEvent, RouteTestResult, SpeedTestProgress, TrafficStats,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use serde_json::Value;
use std::collections::HashMap;

use crate::app::api::{spawn_event_stream, ApiClient, DEFAULT_SERVER_URL};
use crate::app::desktop::{Handover, SingleInstance};
use crate::app::nav::NavTab;
use crate::theme::{Theme, ThemeKind};

/// A service the user has connected to before.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedDaemonHost {
    pub id: String,
    pub name: String,
    pub url: String,
}

/// The kind of a message the interface shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// A message the interface shows for a moment.
#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
}

/// The state the pages keep between the frames.
///
/// Every page has a few values of its own: the text of a search field, the
/// choice of a menu, the filter that is on. They live here, so the pages
/// share one place to look for them.
#[derive(Debug, Clone, Default)]
pub struct PageState {
    // Proxies
    pub proxy_search: String,
    pub proxy_country: String,
    pub proxy_protocol: String,
    pub proxy_sort: String,
    pub proxy_keep_all: bool,
    pub proxy_resting: bool,
    pub proxy_init_settings: bool,
    // Profiles
    pub profile_name: String,
    pub profile_url: String,
    pub profile_selected: Option<String>,
    // Setups
    pub setup_name: String,
    pub setup_selected: Option<String>,
    // Routing
    pub route_query: String,
    // Connections
    pub connection_search: String,
    // Monitoring
    pub monitor_url: String,
    // Logs
    pub log_level: String,
    pub log_search: String,
    pub log_init_settings: bool,
    /// The menu that is open, if one is.
    pub open_menu: Option<String>,
}

/// What target a SpeedTestModal runs against.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SpeedTestScope {
    #[default]
    All,
    Group(String),
    Single(String),
}

/// The places the user can type into.
///
/// The handles live as long as the interface, so a field keeps the focus
/// between the frames.
pub struct FocusHandles {
    pub proxy_search: FocusHandle,
    pub profile_name: FocusHandle,
    pub profile_url: FocusHandle,
    pub setup_name: FocusHandle,
    pub route_query: FocusHandle,
    pub connection_search: FocusHandle,
    pub monitor_url: FocusHandle,
    pub log_search: FocusHandle,
    pub command_query: FocusHandle,
    pub add_profile_name: FocusHandle,
    pub add_profile_url: FocusHandle,
    pub speed_test_size_mb: FocusHandle,
    pub speed_test_limit_mbps: FocusHandle,
    pub host_name: FocusHandle,
    pub host_url: FocusHandle,
    pub login_username: FocusHandle,
    pub login_password: FocusHandle,
    pub offline_url_draft: FocusHandle,
}

impl FocusHandles {
    fn new(cx: &mut Context<Store>) -> Self {
        Self {
            proxy_search: cx.focus_handle(),
            profile_name: cx.focus_handle(),
            profile_url: cx.focus_handle(),
            setup_name: cx.focus_handle(),
            route_query: cx.focus_handle(),
            connection_search: cx.focus_handle(),
            monitor_url: cx.focus_handle(),
            log_search: cx.focus_handle(),
            command_query: cx.focus_handle(),
            add_profile_name: cx.focus_handle(),
            add_profile_url: cx.focus_handle(),
            speed_test_size_mb: cx.focus_handle(),
            speed_test_limit_mbps: cx.focus_handle(),
            host_name: cx.focus_handle(),
            host_url: cx.focus_handle(),
            login_username: cx.focus_handle(),
            login_password: cx.focus_handle(),
            offline_url_draft: cx.focus_handle(),
        }
    }
}

/// The state of the interface.
pub struct Store {
    pub theme: Theme,
    pub theme_kind: ThemeKind,
    pub tab: NavTab,
    pub loading: bool,
    pub reachable: bool,
    pub auth: Option<AuthStatus>,
    pub bootstrap: Option<BootstrapState>,
    pub traffic: TrafficStats,
    pub down_history: Vec<f64>,
    pub up_history: Vec<f64>,
    pub logs: Vec<LogEntry>,
    pub speed: Option<SpeedTestProgress>,
    pub server_url: String,
    pub hosts: Vec<SavedDaemonHost>,
    pub toast: Option<Toast>,
    pub client: ApiClient,
    /// The values the pages keep for themselves.
    pub page: PageState,
    /// The places the user can type into.
    pub focus: FocusHandles,
    /// The live connections of the core, when the page asked for them.
    pub connections: Option<ActiveConnectionsSnapshot>,
    /// The answer of the last route test.
    pub route_result: Option<RouteTestResult>,
    /// The answer of the last leak test.
    pub leak_result: Option<LeakTestResult>,
    /// What the machine shares with the local network.
    pub lan_share: Option<LanShareInfo>,
    // Modal & shell overlays
    pub command_palette_open: bool,
    pub command_query: String,
    pub command_cursor: usize,
    pub add_profile_open: bool,
    pub add_profile_name: String,
    pub add_profile_url: String,
    pub add_profile_busy: bool,
    pub add_profile_error: Option<String>,
    pub leak_test_open: bool,
    pub leak_test_busy: bool,
    pub leak_test_error: Option<String>,
    pub lan_share_open: bool,
    pub lan_share_busy: bool,
    pub speed_test_modal_open: bool,
    pub speed_test_direction: String,
    pub speed_test_size_mb: String,
    pub speed_test_limit_mbps: String,
    pub speed_test_scope: SpeedTestScope,
    pub speed_test_open_select: Option<String>,
    pub host_switcher_open: bool,
    pub host_manager_open: bool,
    pub host_name: String,
    pub host_url: String,
    pub login_username: String,
    pub login_password: String,
    pub login_remember: bool,
    pub login_show_pw: bool,
    pub login_busy: bool,
    pub login_error: Option<String>,
    pub offline_url_draft: String,
    pub offline_busy: bool,
    /// Another launch asked for the window to come forward.
    ///
    /// It is a flag and not a field of the state, so the window can be
    /// brought forward without waking the whole interface.
    pub show_requested: std::sync::atomic::AtomicBool,
    events: Option<async_channel::Receiver<LuminaEvent>>,
    toast_seq: u64,
}

impl Store {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let server_url = load_active_server_url().unwrap_or_else(|| DEFAULT_SERVER_URL.to_string());
        let hosts = load_hosts(&server_url);
        let theme_kind = ThemeKind::Dark;
        let page = PageState {
            proxy_country: "all".to_string(),
            proxy_protocol: "all".to_string(),
            proxy_sort: "default".to_string(),
            log_level: "all".to_string(),
            ..PageState::default()
        };
        let mut client = ApiClient::new(&server_url);
        client.set_token(load_token(&server_url));
        Self {
            theme: Theme::dark(),
            theme_kind,
            tab: NavTab::Home,
            loading: true,
            reachable: false,
            auth: None,
            bootstrap: None,
            traffic: TrafficStats::default(),
            down_history: vec![0.0; 24],
            up_history: vec![0.0; 24],
            logs: Vec::new(),
            speed: None,
            server_url: server_url.clone(),
            hosts,
            toast: None,
            client,
            page,
            focus: FocusHandles::new(cx),
            connections: None,
            route_result: None,
            leak_result: None,
            lan_share: None,
            command_palette_open: false,
            command_query: String::new(),
            command_cursor: 0,
            add_profile_open: false,
            add_profile_name: String::new(),
            add_profile_url: String::new(),
            add_profile_busy: false,
            add_profile_error: None,
            leak_test_open: false,
            leak_test_busy: false,
            leak_test_error: None,
            lan_share_open: false,
            lan_share_busy: false,
            speed_test_modal_open: false,
            speed_test_direction: "download".to_string(),
            speed_test_size_mb: "10".to_string(),
            speed_test_limit_mbps: "100".to_string(),
            speed_test_scope: SpeedTestScope::All,
            speed_test_open_select: None,
            host_switcher_open: false,
            host_manager_open: false,
            host_name: String::new(),
            host_url: String::new(),
            login_username: String::new(),
            login_password: String::new(),
            login_remember: true,
            login_show_pw: false,
            login_busy: false,
            login_error: None,
            offline_url_draft: server_url,
            offline_busy: false,
            show_requested: std::sync::atomic::AtomicBool::new(false),
            events: None,
            toast_seq: 0,
        }
    }

    /// Keeps one client at a time and takes the links of the machine.
    ///
    /// A second launch hands its message over to the client that is
    /// already running, instead of opening a second window.
    pub fn start_desktop(&mut self, cx: &mut Context<Self>) {
        let (sender, receiver) = async_channel::unbounded();
        if let Some(instance) = SingleInstance::take() {
            instance.listen(move |message| {
                let _ = sender.send_blocking(message);
            });
        }

        let feed = receiver.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            while let Ok(message) = feed.recv().await {
                this.update(cx, |store, cx| {
                    match message {
                        Handover::Show => {
                            store
                                .show_requested
                                .store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        Handover::Link(link) => {
                            // The link is what the machine handed over, so it
                            // is ready to be added as a subscription.
                            store.add_profile_url = link.clone();
                            store.add_profile_open = true;
                            store.page.profile_url = link;
                            store.tab = crate::app::nav::NavTab::Profiles;
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Runs one command of the service and reads the state again.
    ///
    /// The service answers with what it did; the interface then reads the
    /// state, so the pages always show what the service really holds.
    pub fn command<T: DeserializeOwned + Send + 'static>(
        &mut self,
        cmd: &str,
        args: Value,
        cx: &mut Context<Self>,
    ) {
        self.fetch::<T, _>(cmd, args, |_store, _answer| {}, cx);
    }

    /// Runs work on this machine, away from the thread of the interface.
    ///
    /// The service of the machine is a program of this machine, so it is
    /// called directly. The call touches the system, so it is made on a
    /// thread of its own.
    pub fn local<T: Send + 'static, F: FnOnce() -> T + Send + 'static>(
        &mut self,
        work: F,
        apply: impl FnOnce(&mut Store, T) + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx.background_executor().spawn(async move { work() }).await;
            this.update(cx, |store, cx| {
                apply(store, result);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs one command of the service and keeps what it answered.
    pub fn fetch<
        T: DeserializeOwned + Send + 'static,
        F: FnOnce(&mut Store, T) + Send + 'static,
    >(
        &mut self,
        cmd: &str,
        args: Value,
        apply: F,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let this = cx.entity();
        let cmd = cmd.to_string();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { client.command::<T>(&cmd, args) })
                .await;
            this.update(cx, |store, cx| {
                match result {
                    Ok(answer) => {
                        apply(store, answer);
                        store.refresh(cx);
                    }
                    Err(error) => store.toast(error.message, ToastKind::Error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The settings of the service, when they are known.
    pub fn settings(&self) -> Option<&AppSettings> {
        self.bootstrap.as_ref().map(|state| &state.settings)
    }

    /// The state of the tunnel, when it is known.
    pub fn status(&self) -> &str {
        match &self.bootstrap {
            Some(state) => crate::app::format::status_str(&state.connection.status),
            None => "disconnected",
        }
    }

    /// Reads the service and starts the live feed.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        let client = self.client.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let auth = client.get::<AuthStatus>("/api/auth/status");
                    let bootstrap = match &auth {
                        Ok(status) if status.enabled && !status.authenticated => None,
                        Ok(_) => Some(
                            client.command::<BootstrapState>("get_bootstrap_state", json!({})),
                        ),
                        Err(_) => None,
                    };
                    (auth, bootstrap)
                })
                .await;
            this.update(cx, |store, cx| {
                match result {
                    (Ok(auth), Some(Ok(bootstrap))) => {
                        store.auth = Some(auth);
                        store.reachable = true;
                        store.apply_bootstrap(bootstrap);
                        store.loading = false;
                    }
                    (Ok(auth), None) => {
                        store.auth = Some(auth);
                        store.reachable = true;
                        store.bootstrap = None;
                        store.loading = false;
                    }
                    _ => {
                        store.reachable = false;
                        store.loading = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads the service again, keeping the current page.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result =
                cx.background_executor()
                    .spawn(async move {
                        client.command::<BootstrapState>("get_bootstrap_state", json!({}))
                    })
                    .await;
            this.update(cx, |store, cx| {
                if let Ok(bootstrap) = result {
                    store.reachable = true;
                    store.apply_bootstrap(bootstrap);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Takes the state of the service into the interface.
    pub fn apply_bootstrap(&mut self, bootstrap: BootstrapState) {
        self.logs = bootstrap.logs.clone();
        self.theme_kind =
            ThemeKind::from_str(crate::app::format::theme_str(&bootstrap.settings.theme));
        self.theme = Theme::resolve(self.theme_kind, prefers_dark());
        if !self.page.proxy_init_settings {
            self.page.proxy_resting = bootstrap.settings.show_resting_proxies;
            self.page.proxy_init_settings = true;
        }
        if !self.page.log_init_settings {
            if !bootstrap.settings.log_level_filter.is_empty() {
                self.page.log_level = bootstrap.settings.log_level_filter.clone();
            }
            self.page.log_init_settings = true;
        }
        self.bootstrap = Some(bootstrap);
    }

    /// Opens the live feed of the service.
    pub fn start_events(&mut self, cx: &mut Context<Self>) {
        if self.events.is_some() {
            return;
        }
        let (sender, receiver) = async_channel::unbounded();
        let _handle = spawn_event_stream(
            self.server_url.clone(),
            self.client.token().map(|token| token.to_string()),
            sender,
        );
        let feed = receiver.clone();
        self.events = Some(receiver);

        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            while let Ok(event) = feed.recv().await {
                this.update(cx, |store, cx| {
                    store.apply_event(event);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Takes one event from the service.
    pub fn apply_event(&mut self, event: LuminaEvent) {
        match event {
            LuminaEvent::Status(status) => {
                if let Some(bootstrap) = &mut self.bootstrap {
                    bootstrap.connection = status;
                }
            }
            LuminaEvent::Stats(stats) => {
                self.down_history.push(stats.down_speed as f64);
                if self.down_history.len() > 40 {
                    let drop = self.down_history.len() - 40;
                    self.down_history.drain(..drop);
                }
                self.up_history.push(stats.up_speed as f64);
                if self.up_history.len() > 40 {
                    let drop = self.up_history.len() - 40;
                    self.up_history.drain(..drop);
                }
                self.traffic = stats;
            }
            LuminaEvent::Log(entry) => {
                self.logs.push(entry);
                let cap = self
                    .settings()
                    .map(|s| s.log_buffer_size)
                    .unwrap_or(500)
                    .clamp(100, 5000) as usize;
                if self.logs.len() > cap {
                    let drop = self.logs.len() - cap;
                    self.logs.drain(..drop);
                }
            }
            LuminaEvent::SpeedProgress(progress) => self.speed = Some(progress),
        }
    }

    /// Opens another page.
    pub fn set_tab(&mut self, tab: NavTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        cx.notify();
    }

    /// Opens or closes the tunnel.
    pub fn toggle_tunnel(&mut self, cx: &mut Context<Self>) {
        let connected = self.status() == "connected";
        let client = self.client.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if connected {
                        client.command::<()>("disconnect", json!({}))
                    } else {
                        client.command::<()>("connect", json!({}))
                    }
                })
                .await;
            this.update(cx, |store, cx| {
                match result {
                    Ok(_) => {}
                    Err(error) => store.toast(error.message, ToastKind::Error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves the settings of the service.
    pub fn save_settings(&mut self, settings: AppSettings, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    client.command::<AppSettings>("save_settings", json!({ "settings": settings }))
                })
                .await;
            this.update(cx, |store, cx| {
                match result {
                    Ok(saved) => {
                        store.theme_kind =
                            ThemeKind::from_str(crate::app::format::theme_str(&saved.theme));
                        store.theme = Theme::resolve(store.theme_kind, prefers_dark());
                        if let Some(bootstrap) = &mut store.bootstrap {
                            bootstrap.settings = saved;
                        }
                        store.toast("Settings saved".to_string(), ToastKind::Success);
                    }
                    Err(error) => store.toast(error.message, ToastKind::Error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Points the interface at another service.
    pub fn set_server_url(&mut self, url: &str, cx: &mut Context<Self>) {
        let next = url.trim().trim_end_matches('/').to_string();
        if next.is_empty() || next == self.server_url {
            return;
        }
        self.server_url = next.clone();
        self.offline_url_draft = next.clone();
        self.client.set_base(&next);
        self.client.set_token(load_token(&next));
        self.events = None;
        self.connections = None;
        self.lan_share = None;
        self.route_result = None;
        self.leak_result = None;
        save_active_server_url(&next);
        if !self.hosts.iter().any(|h| h.url == next) {
            self.hosts.push(SavedDaemonHost {
                id: uuid_ish(&next),
                name: host_label_from_url(&next),
                url: next,
            });
        }
        self.save_hosts();
        self.load(cx);
        self.start_events(cx);
    }

    /// Adds a named daemon host and saves it.
    pub fn add_host(&mut self, name: &str, url: &str, cx: &mut Context<Self>) {
        let url = url.trim().trim_end_matches('/').to_string();
        if url.is_empty() {
            return;
        }
        let name = if name.trim().is_empty() {
            host_label_from_url(&url)
        } else {
            name.trim().to_string()
        };
        if let Some(existing) = self.hosts.iter_mut().find(|h| h.url == url) {
            existing.name = name;
        } else {
            self.hosts.push(SavedDaemonHost {
                id: uuid_ish(&url),
                name,
                url: url.clone(),
            });
        }
        self.save_hosts();
        self.host_name.clear();
        self.host_url.clear();
        self.set_server_url(&url, cx);
    }

    /// Removes a saved daemon host (unless it is the only host).
    pub fn remove_host(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.hosts.len() <= 1 {
            return;
        }
        let removing_active = self
            .hosts
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.url == self.server_url)
            .unwrap_or(false);
        self.hosts.retain(|h| h.id != id);
        self.save_hosts();
        if removing_active {
            if let Some(first) = self.hosts.first().cloned() {
                self.set_server_url(&first.url, cx);
                return;
            }
        }
        cx.notify();
    }

    /// Authenticates against the active daemon.
    pub fn login(&mut self, cx: &mut Context<Self>) {
        if self.login_busy {
            return;
        }
        self.login_busy = true;
        self.login_error = None;
        let client = self.client.clone();
        let server_url = self.server_url.clone();
        let username = self.login_username.clone();
        let password = self.login_password.clone();
        let remember = self.login_remember;
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    client.post::<Value>(
                        "/api/auth/login",
                        json!({
                            "username": username,
                            "password": password,
                            "remember": remember,
                        }),
                    )
                })
                .await;
            this.update(cx, |store, cx| {
                store.login_busy = false;
                match result {
                    Ok(value) => {
                        let token = value
                            .get("token")
                            .and_then(Value::as_str)
                            .map(|s| s.to_string());
                        if let Some(tok) = &token {
                            store.client.set_token(Some(tok.clone()));
                            if remember {
                                save_token(&server_url, Some(tok));
                            }
                        }
                        store.login_password.clear();
                        store.events = None;
                        store.load(cx);
                        store.start_events(cx);
                    }
                    Err(err) => {
                        store.login_error = Some(err.message);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Signs out of the active daemon.
    pub fn logout(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let server_url = self.server_url.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move { client.post::<Value>("/api/auth/logout", json!({})) })
                .await;
            this.update(cx, |store, cx| {
                store.client.set_token(None);
                save_token(&server_url, None);
                store.bootstrap = None;
                store.load(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts the local daemon service via systemd/platform helper and reloads.
    pub fn start_local_service(&mut self, cx: &mut Context<Self>) {
        if self.offline_busy {
            return;
        }
        self.offline_busy = true;
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { crate::app::service::start().map(|_| ()) })
                .await;
            this.update(cx, |store, cx| {
                store.offline_busy = false;
                match result {
                    Ok(()) => {
                        store.load(cx);
                    }
                    Err(err) => store.toast_auto(err, ToastKind::Error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Submits the Add Profile modal (subscription URL or raw config/URI).
    pub fn submit_add_profile(&mut self, cx: &mut Context<Self>) {
        if self.add_profile_busy {
            return;
        }
        let raw = self.add_profile_url.trim().to_string();
        if raw.is_empty() {
            self.add_profile_error = Some("Paste a subscription URL or link first.".to_string());
            cx.notify();
            return;
        }
        let name = self.add_profile_name.trim().to_string();
        let is_url = raw.starts_with("http://") || raw.starts_with("https://");
        self.add_profile_busy = true;
        self.add_profile_error = None;
        let client = self.client.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if is_url {
                        client.command::<Value>(
                            "add_profile_from_url",
                            json!({
                                "url": raw,
                                "name": if name.is_empty() { Value::Null } else { json!(name) },
                            }),
                        )
                    } else {
                        client.command::<Value>(
                            "add_profile_from_content",
                            json!({
                                "name": if name.is_empty() { "Imported profile" } else { &name },
                                "content": raw,
                            }),
                        )
                    }
                })
                .await;
            this.update(cx, |store, cx| {
                store.add_profile_busy = false;
                match result {
                    Ok(_) => {
                        store.add_profile_open = false;
                        store.add_profile_name.clear();
                        store.add_profile_url.clear();
                        store.add_profile_error = None;
                        store.toast_auto("Profile added".to_string(), ToastKind::Success, cx);
                        store.refresh(cx);
                    }
                    Err(err) => {
                        store.add_profile_error = Some(err.message);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs the leak test and updates `leak_result`.
    pub fn run_leak_test(&mut self, cx: &mut Context<Self>) {
        self.leak_test_open = true;
        self.leak_test_busy = true;
        self.leak_test_error = None;
        let client = self.client.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { client.command::<LeakTestResult>("run_leak_test", json!({})) })
                .await;
            this.update(cx, |store, cx| {
                store.leak_test_busy = false;
                match result {
                    Ok(res) => store.leak_result = Some(res),
                    Err(err) => store.leak_test_error = Some(err.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Fetches LAN share details and opens the LAN Share modal.
    pub fn open_lan_share(&mut self, cx: &mut Context<Self>) {
        self.lan_share_open = true;
        self.lan_share_busy = true;
        let client = self.client.clone();
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { client.command::<LanShareInfo>("get_lan_share_info", json!({})) })
                .await;
            this.update(cx, |store, cx| {
                store.lan_share_busy = false;
                if let Ok(info) = result {
                    store.lan_share = Some(info);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows a message for a moment (and clears it automatically if `cx` is passed via `toast_auto`).
    pub fn toast(&mut self, message: String, kind: ToastKind) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        self.toast = Some(Toast { message, kind });
    }

    /// Shows a toast and auto-dismisses it after 3.5s.
    pub fn toast_auto(&mut self, message: String, kind: ToastKind, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast = Some(Toast { message, kind });
        let this = cx.entity();
        cx.spawn(async move |_this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(3500))
                .await;
            let _ = this.update(cx, |store, cx| {
                if store.toast_seq == seq {
                    store.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn save_hosts(&self) {
        if let Some(dir) = dirs::config_dir() {
            let path = dir.join("lumina").join("hosts.json");
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(text) = serde_json::to_string_pretty(&self.hosts) {
                let _ = std::fs::write(path, text);
            }
        }
    }
}

fn uuid_ish(seed: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in seed.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("host-{:016x}", hash)
}

fn host_label_from_url(url: &str) -> String {
    url.trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("Remote")
        .to_string()
}

fn load_active_server_url() -> Option<String> {
    let dir = dirs::config_dir()?;
    let text = std::fs::read_to_string(dir.join("lumina").join("active_host.txt")).ok()?;
    let trimmed = text.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn save_active_server_url(url: &str) {
    if let Some(dir) = dirs::config_dir() {
        let path = dir.join("lumina").join("active_host.txt");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, url);
    }
}

fn load_token(server_url: &str) -> Option<String> {
    let dir = dirs::config_dir()?;
    let text = std::fs::read_to_string(dir.join("lumina").join("tokens.json")).ok()?;
    let map: HashMap<String, String> = serde_json::from_str(&text).ok()?;
    map.get(server_url).cloned()
}

fn save_token(server_url: &str, token: Option<&str>) {
    let Some(dir) = dirs::config_dir() else {
        return;
    };
    let path = dir.join("lumina").join("tokens.json");
    let mut map: HashMap<String, String> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    match token {
        Some(t) if !t.is_empty() => {
            map.insert(server_url.to_string(), t.to_string());
        }
        _ => {
            map.remove(server_url);
        }
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = std::fs::write(path, json);
    }
}

/// Reads the services the user has connected to before.
fn load_hosts(active: &str) -> Vec<SavedDaemonHost> {
    let mut hosts = Vec::new();
    if let Some(dir) = dirs::config_dir() {
        let path = dir.join("lumina").join("hosts.json");
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(saved) = serde_json::from_str::<Vec<SavedDaemonHost>>(&text) {
                hosts = saved;
            }
        }
    }
    if !hosts.iter().any(|host| host.url == active) {
        hosts.insert(
            0,
            SavedDaemonHost {
                id: "local".to_string(),
                name: "Local".to_string(),
                url: active.to_string(),
            },
        );
    }
    hosts
}

/// Whether the desktop asks for a dark interface.
pub fn prefers_dark() -> bool {
    std::env::var("LUMINA_THEME_DARK")
        .map(|value| value != "0")
        .unwrap_or(true)
}

/// The name of the service the interface talks to.
pub fn service_name(url: &str) -> SharedString {
    SharedString::from(url)
}
