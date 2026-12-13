//! The live sing-box data plane carries probes through the same outbound
//! instances used by traffic. Health and selection belong to one core run.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use futures::{stream, StreamExt};
use reqwest::{Client, Proxy, Url};
use serde_json::{json, Value};
use tokio::sync::{Notify, Semaphore};

use crate::core_manager::{push_log, EventSender, SharedCore};
use crate::models::LogLevel;

const PROBE_INBOUND: &str = "lumina-health";
const TIMEOUT: Duration = Duration::from_millis(1400);
const HEALTHY_INTERVAL: Duration = Duration::from_secs(2);
const BACKUP_REFRESH: Duration = Duration::from_secs(6);
const FRESH: Duration = Duration::from_secs(15);
const BACKUPS: usize = 2;
const PER_CORE_CONCURRENCY: usize = 6;
static ACTIVE_SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(12));
static DISCOVERY_SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(8));

struct Group {
    tag: String,
    url: Url,
    members: Vec<usize>,
    dependencies: HashSet<String>,
    cursor: usize,
    active: Option<usize>,
    last_switch: Option<Instant>,
}

pub(crate) struct HealthPlan {
    groups: Vec<Group>,
    tags: Vec<String>,
    port: u16,
    password: String,
}

// Walk from a route's exit back through its dialers. A fixed suffix
// can be cloned with only its first detour changed, so selecting a probe
// never requires temporarily changing the production selector.
fn fixed_suffix<'a>(
    root: &'a str,
    group: &str,
    index: &HashMap<&'a str, &'a Value>,
) -> Option<Vec<&'a Value>> {
    let mut current = root;
    let mut suffix = Vec::new();
    let mut visited = HashSet::new();
    while visited.insert(current) {
        if current == group {
            suffix.reverse();
            return Some(suffix);
        }
        let outbound = index.get(current)?;
        match outbound["type"].as_str()? {
            "selector" => current = outbound["default"].as_str()?,
            "urltest" | "wireguard" => return None,
            _ => {
                suffix.push(*outbound);
                current = outbound["detour"].as_str()?;
            }
        }
    }
    None
}

fn dependencies(root: &str, index: &HashMap<&str, &Value>, found: &mut HashSet<String>) {
    let mut pending = vec![root];
    while let Some(tag) = pending.pop() {
        if !found.insert(tag.to_string()) {
            continue;
        }
        if let Some(out) = index.get(tag) {
            pending.extend(out["detour"].as_str());
            if tag == "proxy" {
                pending.extend(out["default"].as_str());
            } else {
                pending.extend(
                    out["outbounds"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str),
                );
            }
        }
    }
}

impl HealthPlan {
    pub(crate) fn attach(config: &mut Value) -> Result<Option<Self>, String> {
        let Some(outbounds) = config["outbounds"].as_array() else {
            return Ok(None);
        };
        let index: HashMap<_, _> = outbounds
            .iter()
            .chain(config["endpoints"].as_array().into_iter().flatten())
            .filter_map(|out| Some((out["tag"].as_str()?, out)))
            .collect();
        let rules = config["route"]["rules"].as_array().into_iter().flatten();
        let roots: Vec<_> = rules
            .filter_map(|rule| rule["outbound"].as_str())
            .chain(config["route"]["final"].as_str())
            .collect();
        let mut pending = roots.clone();
        let mut visited = HashSet::new();
        let mut groups = Vec::new();
        let mut tags = Vec::new();
        let mut probe_tags = Vec::new();
        let mut extra_outbounds = Vec::new();
        let mut occupied_tags: HashSet<_> = index.keys().map(|tag| tag.to_string()).collect();
        while let Some(tag) = pending.pop() {
            if !visited.insert(tag) {
                continue;
            }
            let Some(out) = index.get(tag) else { continue };
            pending.extend(out["detour"].as_str());
            let members = out["outbounds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str);
            // The Home selector exposes every configured group for explicit
            // use. Only its selected route belongs to the running Setup.
            if tag == "proxy" {
                pending.extend(out["default"].as_str());
            } else {
                pending.extend(members.clone());
            }
            if out["type"] != "urltest" {
                continue;
            }
            let raw_url = out["url"].as_str().unwrap_or_default();
            let raw_url = match raw_url {
                "" | "http://www.gstatic.com/generate_204" => {
                    "https://www.gstatic.com/generate_204"
                }
                other => other,
            };
            let url = Url::parse(raw_url)
                .ok()
                .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some())
                .ok_or_else(|| {
                    "The connectivity check URL must be an HTTP or HTTPS URL.".to_string()
                })?;
            let members: Vec<_> = members.collect();
            // Keep explicit direct/block choices under their compiled policy.
            // Automatic failover may only select proxy paths from this pool.
            if members.is_empty()
                || members.iter().any(|member| {
                    !index.get(member).is_some_and(|out| {
                        !matches!(out["type"].as_str(), Some("direct" | "block" | "dns"))
                    })
                })
            {
                continue;
            }
            let mut suffixes: Vec<_> = roots
                .iter()
                .copied()
                .filter_map(|root| fixed_suffix(root, tag, &index))
                .collect();
            suffixes.sort_by_key(Vec::len);
            let suffix = suffixes.pop().unwrap_or_default();
            let mut chain_dependencies = HashSet::new();
            let members = members
                .into_iter()
                .map(|member| {
                    dependencies(member, &index, &mut chain_dependencies);
                    let id = tags.len();
                    tags.push(member.to_string());
                    let mut detour = member.to_string();
                    for original in &suffix {
                        let mut hop = (*original).clone();
                        let mut alias =
                            format!("lumina-health-path-{id}-{}", extra_outbounds.len());
                        while !occupied_tags.insert(alias.clone()) {
                            alias.push('_');
                        }
                        hop["tag"] = json!(alias);
                        hop["detour"] = json!(detour);
                        detour = alias;
                        extra_outbounds.push(hop);
                    }
                    probe_tags.push(detour);
                    id
                })
                .collect();
            groups.push(Group {
                tag: tag.to_string(),
                url,
                members,
                dependencies: chain_dependencies,
                cursor: 0,
                active: None,
                last_switch: None,
            });
        }
        if groups.is_empty() {
            return Ok(None);
        }
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))
            .and_then(|socket| socket.local_addr())
            .map_err(|err| format!("Could not allocate the private health listener: {err}"))?
            .port();
        let password = uuid::Uuid::new_v4().to_string();
        let mut users = Vec::with_capacity(tags.len());
        let mut rules = Vec::with_capacity(tags.len() + 1);
        for (id, tag) in probe_tags.iter().enumerate() {
            let user = id.to_string();
            users.push(json!({ "username": user, "password": password }));
            rules.push(json!({ "inbound": [PROBE_INBOUND], "auth_user": [user], "outbound": tag }));
        }
        rules.push(json!({ "inbound": [PROBE_INBOUND], "action": "reject" }));
        config["route"]["rules"]
            .as_array_mut()
            .ok_or("Missing sing-box route rules")?
            .splice(..0, rules);
        config["inbounds"]
            .as_array_mut()
            .ok_or("Missing sing-box inbounds")?
            .push(json!({
                "type": "http", "tag": PROBE_INBOUND, "listen": "127.0.0.1",
                "listen_port": port, "users": users
            }));
        let group_tags: HashSet<_> = groups.iter().map(|group| group.tag.as_str()).collect();
        let outbounds = config["outbounds"].as_array_mut().expect("checked above");
        for out in outbounds.iter_mut() {
            if out["tag"]
                .as_str()
                .is_some_and(|tag| group_tags.contains(tag))
            {
                let members = out["outbounds"].take();
                let default = members[0].clone();
                let tag = out["tag"].take();
                *out = json!({
                    "type": "selector", "tag": tag, "outbounds": members, "default": default,
                    "interrupt_exist_connections": false
                });
            }
        }
        outbounds.extend(extra_outbounds);
        Ok(Some(Self {
            groups,
            tags,
            port,
            password,
        }))
    }
}

#[derive(Default)]
struct Evidence {
    sample: Option<Instant>,
    failures: u8,
    loss: f64,
    latency: f64,
    jitter: f64,
}

impl Evidence {
    fn record(&mut self, elapsed: Option<Duration>) {
        self.sample = Some(Instant::now());
        self.loss *= 0.8;
        if let Some(elapsed) = elapsed {
            let ms = elapsed.as_secs_f64() * 1000.0;
            if self.latency == 0.0 {
                self.latency = ms;
            } else {
                self.jitter = 0.8 * self.jitter + 0.2 * (self.latency - ms).abs();
                self.latency = 0.8 * self.latency + 0.2 * ms;
            }
            self.failures = 0;
        } else {
            self.loss += 0.2;
            self.failures = self.failures.saturating_add(1);
        }
    }

    fn fresh(&self) -> bool {
        self.failures == 0 && self.sample.is_some_and(|sample| sample.elapsed() <= FRESH)
    }

    fn due(&self, interval: Duration) -> bool {
        self.sample
            .is_none_or(|sample| sample.elapsed() >= interval)
    }

    fn score(&self) -> f64 {
        self.latency + 2.0 * self.jitter + 3000.0 * self.loss
    }
}

async fn probe(
    port: u16,
    password: &str,
    member: usize,
    url: &Url,
    active: bool,
) -> Option<Duration> {
    let slots = if active {
        &ACTIVE_SLOTS
    } else {
        &DISCOVERY_SLOTS
    };
    let _permit = slots.acquire().await.ok()?;
    let started = Instant::now();
    let proxy = Proxy::all(format!("http://127.0.0.1:{port}"))
        .ok()?
        .basic_auth(&member.to_string(), password);
    let response = Client::builder()
        .proxy(proxy)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(TIMEOUT)
        .build()
        .ok()?
        .get(url.clone())
        .send()
        .await
        .ok()?;
    let status = response.status();
    let healthy = if url.path().ends_with("/generate_204") {
        status == reqwest::StatusCode::NO_CONTENT
    } else {
        status.is_success()
    };
    healthy.then(|| started.elapsed())
}

#[derive(serde::Deserialize)]
struct Selection {
    now: String,
}

pub(crate) struct Control {
    client: Client,
    port: u16,
    secret: String,
}

impl Control {
    pub(crate) fn new(port: u16, secret: String) -> Self {
        let client = Client::builder()
            .no_proxy()
            .timeout(TIMEOUT)
            .build()
            .expect("static local controller client options");
        Self {
            client,
            port,
            secret,
        }
    }

    fn url(&self, group: &str) -> Url {
        let mut url =
            Url::parse(&format!("http://127.0.0.1:{}/proxies/", self.port)).expect("loopback URL");
        url.path_segments_mut()
            .expect("HTTP URL")
            .pop_if_empty()
            .push(group);
        url
    }

    pub(crate) async fn current(&self, group: &str) -> Option<String> {
        let selected = self
            .client
            .get(self.url(group))
            .bearer_auth(&self.secret)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json::<Selection>()
            .await
            .ok()?;
        Some(selected.now)
    }

    pub(crate) async fn change(&self, group: &str, member: &str) -> bool {
        self.client
            .put(self.url(group))
            .bearer_auth(&self.secret)
            .json(&json!({ "name": member }))
            .send()
            .await
            .is_ok_and(|response| response.status().is_success())
    }
}

pub(crate) async fn supervise(
    mut plan: HealthPlan,
    control: Control,
    activity: Arc<Notify>,
    core: SharedCore,
    events: EventSender,
) {
    let lifecycle = core.lock().await.lifecycle_lock.clone();
    // A tag can be shared by groups using different probe destinations.
    let mut history: Vec<HashMap<usize, Evidence>> =
        (0..plan.groups.len()).map(|_| HashMap::new()).collect();
    loop {
        let mut active_tests = Vec::new();
        let mut backups = Vec::new();
        let groups: Vec<_> = plan.groups.iter().map(|group| group.tag.clone()).collect();
        let selections: HashMap<_, _> = stream::iter(groups.into_iter().enumerate())
            .map(|(id, group)| {
                let control = &control;
                async move { (id, control.current(&group).await) }
            })
            .buffer_unordered(PER_CORE_CONCURRENCY)
            .collect()
            .await;
        let mut changed = HashSet::new();
        for (id, group) in plan.groups.iter_mut().enumerate() {
            let active = selections[&id].as_ref().and_then(|selected| {
                group
                    .members
                    .iter()
                    .copied()
                    .find(|&member| plan.tags[member] == *selected)
            });
            if group.active != active {
                changed.insert(group.tag.clone());
            }
            group.active = active;
        }
        for (group, evidence) in plan.groups.iter().zip(&mut history) {
            if !group.dependencies.is_disjoint(&changed) {
                evidence.clear();
            }
        }
        for (id, (group, evidence)) in plan.groups.iter_mut().zip(&history).enumerate() {
            let active = group.active;
            let Some(active) = active else { continue };
            active_tests.push((id, active));
            let mut fresh: Vec<_> = group
                .members
                .iter()
                .copied()
                .filter(|member| {
                    *member != active && evidence.get(member).is_some_and(Evidence::fresh)
                })
                .collect();
            fresh.sort_by(|a, b| evidence[a].score().total_cmp(&evidence[b].score()));
            let suspect = evidence
                .get(&active)
                .is_some_and(|sample| sample.failures > 0);
            for member in fresh.iter().take(BACKUPS).copied() {
                if suspect {
                    active_tests.push((id, member));
                } else if evidence[&member].due(BACKUP_REFRESH) {
                    backups.push((id, member));
                }
            }
            // Scan in order even when a candidate fails. Failed candidates
            // receive exponential backoff, and a full pool cannot monopolize
            // each tick or crowd out the active checks.
            let budget = if fresh.len() < BACKUPS { 4 } else { 1 };
            let mut scheduled = 0;
            for _ in 0..group.members.len() {
                let member = group.members[group.cursor];
                group.cursor = (group.cursor + 1) % group.members.len();
                if member == active
                    || evidence.get(&member).is_some_and(|sample| {
                        let backoff = if sample.failures == 0 {
                            FRESH
                        } else {
                            Duration::from_secs(2 << sample.failures.min(7))
                        };
                        !sample.due(backoff)
                    })
                {
                    continue;
                }
                backups.push((id, member));
                scheduled += 1;
                if scheduled == budget {
                    break;
                }
            }
        }
        for (active, targets) in [(true, active_tests), (false, backups)] {
            let mut results = stream::iter(targets)
                .map(|(id, member)| {
                    let (port, password, url) = (plan.port, &plan.password, &plan.groups[id].url);
                    async move { (id, member, probe(port, password, member, url, active).await) }
                })
                .buffer_unordered(PER_CORE_CONCURRENCY);
            let mut verified = HashSet::new();
            while let Some((id, member, elapsed)) = results.next().await {
                if elapsed.is_some() {
                    verified.insert((id, member));
                }
                history[id].entry(member).or_default().record(elapsed);
            }
            drop(results);
            // Use the already validated standby before any discovery jobs.
            let mut switched = HashSet::new();
            for (id, group) in plan.groups.iter_mut().enumerate() {
                if !group.dependencies.is_disjoint(&switched) {
                    continue;
                }
                let Some(current) = group.active else {
                    continue;
                };
                let evidence = &history[id];
                let Some(failures) = evidence.get(&current).map(|sample| sample.failures) else {
                    continue;
                };
                let cooling_down = group.last_switch.is_some_and(|last| last.elapsed() < FRESH);
                if failures < if cooling_down { 3 } else { 2 } {
                    continue;
                }
                let best = group
                    .members
                    .iter()
                    .copied()
                    .filter(|member| {
                        *member != current
                            && verified.contains(&(id, *member))
                            && evidence.get(member).is_some_and(Evidence::fresh)
                    })
                    .min_by(|a, b| evidence[a].score().total_cmp(&evidence[b].score()));
                let Some(best) = best else { continue };
                // A stop or config replacement aborts this task. Avoid sitting
                // behind a lifecycle operation holding the old credentials.
                let Ok(_operation) = lifecycle.try_lock() else {
                    continue;
                };
                let current_tag = &plan.tags[current];
                if control.current(&group.tag).await.as_ref() != Some(current_tag) {
                    continue;
                }
                let started = Instant::now();
                let next_tag = &plan.tags[best];
                if control.change(&group.tag, next_tag).await {
                    switched.insert(group.tag.clone());
                    group.active = Some(best);
                    group.last_switch = Some(Instant::now());
                    let mut state = core.lock().await;
                    state
                        .live_choices
                        .insert(group.tag.clone(), next_tag.clone());
                    push_log(&mut state, Some(&events), LogLevel::Info, "health",
                        format!("{} switched from {} to {} after {} failed HTTP probes (switch took {} ms)",
                            group.tag, current_tag, next_tag, failures, started.elapsed().as_millis()));
                }
            }
            if !switched.is_empty() {
                for (group, evidence) in plan.groups.iter().zip(&mut history) {
                    if !group.dependencies.is_disjoint(&switched) {
                        evidence.clear();
                    }
                }
                if active {
                    break;
                }
            }
        }
        let suspect = plan.groups.iter().zip(&history).any(|(group, evidence)| {
            group.active.is_some_and(|member| {
                evidence
                    .get(&member)
                    .is_some_and(|sample| sample.failures == 1)
            })
        });
        if !suspect {
            tokio::select! {
                _ = tokio::time::sleep(HEALTHY_INTERVAL) => {}
                _ = activity.notified() => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_manager::{start_core, stop_core, CoreState};
    use crate::models::AppSettings;
    use std::sync::atomic::{AtomicU8, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    async fn fixture_proxy(mode: Arc<AtomicU8>) -> (u16, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mode = Arc::clone(&mode);
                tokio::spawn(async move {
                    for _ in 0..2 {
                        let mut buf = Vec::new();
                        loop {
                            let Ok(next) = socket.read_u8().await else {
                                return;
                            };
                            buf.push(next);
                            if buf.ends_with(b"\r\n\r\n") {
                                break;
                            }
                            if buf.len() > 8192 {
                                return;
                            }
                        }
                        if !buf.starts_with(b"CONNECT ") {
                            break;
                        }
                        if socket
                            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                    let mode = mode.load(Ordering::Relaxed);
                    if matches!(mode, 2 | 3) {
                        // Give native latency selection a distinct winner
                        // during warm-up, even when it counts a 503 as a reply.
                        tokio::time::sleep(Duration::from_millis(80)).await;
                    }
                    let reply: &[u8] = match mode {
                        1 => {
                            // Remain TCP-reachable and accept the request.
                            tokio::time::sleep(Duration::from_secs(12)).await;
                            return;
                        }
                        2 => b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        _ => b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n",
                    };
                    let _ = socket.write_all(reply).await;
                });
            }
        });
        (port, task)
    }

    async fn fixture_forwarder(
        exit: u16,
        stalled: Arc<std::sync::atomic::AtomicBool>,
    ) -> (u16, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let stalled = stalled.clone();
                tokio::spawn(async move {
                    let mut header = Vec::new();
                    while let Ok(byte) = client.read_u8().await {
                        header.push(byte);
                        if header.ends_with(b"\r\n\r\n") {
                            break;
                        }
                        if header.len() > 2048 {
                            return;
                        }
                    }
                    let expected = format!("CONNECT 127.0.0.1:{exit} ");
                    if !header.starts_with(expected.as_bytes()) {
                        return;
                    }
                    if client
                        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                        .await
                        .is_err()
                    {
                        return;
                    }
                    if stalled.load(Ordering::Relaxed) {
                        tokio::time::sleep(Duration::from_secs(12)).await;
                    } else if let Ok(mut remote) = TcpStream::connect(("127.0.0.1", exit)).await {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut remote).await;
                    }
                });
            }
        });
        (port, task)
    }

    #[test]
    fn expired_and_flapping_observations_do_not_become_standby() {
        let mut evidence = Evidence::default();
        assert!(!evidence.fresh());
        evidence.record(Some(Duration::from_millis(20)));
        assert!(evidence.fresh());
        let healthy = evidence.score();
        evidence.record(None);
        assert!(!evidence.fresh());
        evidence.record(Some(Duration::from_millis(15)));
        assert!(evidence.score() > healthy);
        evidence.sample = Some(Instant::now() - FRESH - Duration::from_secs(1));
        assert!(!evidence.fresh());
    }

    #[test]
    fn large_groups_share_one_private_listener() {
        let count = 2000;
        let members: Vec<_> = (0..count).map(|id| format!("node-{id}")).collect();
        let mut outbounds: Vec<_> = members.iter().map(|tag| {
            json!({ "type": "socks", "tag": tag, "server": "127.0.0.1", "server_port": 8010 })
        }).collect();
        outbounds.push(json!({ "type": "urltest", "tag": "large", "outbounds": members }));
        let mut config = json!({
            "inbounds": [], "outbounds": outbounds, "route": { "rules": [], "final": "large" }
        });
        let plan = HealthPlan::attach(&mut config).unwrap().unwrap();
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.groups[0].members.len(), count);
        assert_eq!(config["inbounds"].as_array().unwrap().len(), 1);
        assert_eq!(
            config["route"]["rules"].as_array().unwrap().len(),
            count + 1
        );
    }

    #[tokio::test]
    async fn sing_box_checks_a_standby_through_the_fixed_exit() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            return;
        };
        let stalled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (exit, exit_task) = fixture_proxy(Arc::new(AtomicU8::new(0))).await;
        let (primary, primary_task) = fixture_forwarder(exit, stalled.clone()).await;
        let (backup, backup_task) =
            fixture_forwarder(exit, Arc::new(std::sync::atomic::AtomicBool::new(false))).await;
        let public = free_port();
        let mut api = free_port();
        while public == api {
            api = free_port()
        }
        let data = std::env::temp_dir().join(format!("lumina-two-hop-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&data).unwrap();
        let config = json!({
            "log": { "level": "error" },
            "inbounds": [{ "type": "mixed", "listen": "127.0.0.1", "listen_port": public, "tag": "mixed-in" }],
            "outbounds": [
                { "type": "http", "server": "127.0.0.1", "server_port": primary, "tag": "primary" },
                { "type": "http", "server": "127.0.0.1", "server_port": backup, "tag": "backup" },
                { "type": "urltest", "outbounds": ["primary", "backup"], "tag": "entry",
                  "url": "http://fixture.invalid/generate_204", "interval": "60s" },
                { "type": "http", "server": "127.0.0.1", "server_port": exit, "tag": "exit", "detour": "entry" }
            ],
            "route": { "rules": [], "final": "exit" },
            "experimental": { "clash_api": { "external_controller": format!("127.0.0.1:{api}") } }
        });
        let settings = AppSettings {
            clash_api_port: api,
            custom_core_path: Some(bin.to_string_lossy().into()),
            ..Default::default()
        };
        let core: SharedCore = Arc::new(tokio::sync::Mutex::new(CoreState::default()));
        let (events, _) = tokio::sync::broadcast::channel(64);
        start_core(
            &core,
            &events,
            &data,
            &settings,
            config,
            "fixture".into(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let controller = Control::new(api, core.lock().await.clash_secret.clone().unwrap());
        assert_eq!(
            controller.current("entry").await.as_deref(),
            Some("primary")
        );
        let client = Client::builder()
            .proxy(Proxy::all(format!("http://127.0.0.1:{public}")).unwrap())
            .timeout(Duration::from_millis(300))
            .pool_max_idle_per_host(0)
            .build()
            .unwrap();
        let run = || client.get("http://fixture.invalid/generate_204").send();
        assert_eq!(run().await.unwrap().status().as_u16(), 204);
        let pid = core.lock().await.child.as_ref().unwrap().id();
        tokio::time::sleep(Duration::from_millis(250)).await;
        stalled.store(true, Ordering::Relaxed);
        let failure = Instant::now();
        assert!(run().await.is_err());
        tokio::time::timeout(Duration::from_secs(7), async {
            loop {
                if run()
                    .await
                    .is_ok_and(|response| response.status().as_u16() == 204)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(75)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(controller.current("entry").await.as_deref(), Some("backup"));
        assert_eq!(core.lock().await.child.as_ref().unwrap().id(), pid);
        eprintln!(
            "two-hop fixed exit: user-visible recovery={} ms",
            failure.elapsed().as_millis()
        );
        stop_core(&core, &events, None).await.unwrap();
        for task in [exit_task, primary_task, backup_task] {
            task.abort()
        }
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn sing_box_recovers_two_groups_without_interrupting_an_unaffected_route() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            return;
        };
        let failure = Arc::new(AtomicU8::new(0));
        let (primary, primary_task) = fixture_proxy(failure.clone()).await;
        let (backup, backup_task) = fixture_proxy(Arc::new(AtomicU8::new(0))).await;
        let public = free_port();
        let mut api = free_port();
        while public == api {
            api = free_port()
        }
        let data =
            std::env::temp_dir().join(format!("lumina-simultaneous-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&data).unwrap();
        let outbounds: Vec<_> = [("one", "a.invalid"), ("two", "b.invalid")]
            .into_iter().flat_map(|(group, domain)| {
                let active = format!("{group}-active");
                let standby = format!("{group}-standby");
                [
                    json!({ "type": "http", "server": "127.0.0.1", "server_port": primary, "tag": active }),
                    json!({ "type": "http", "server": "127.0.0.1", "server_port": backup, "tag": standby }),
                    json!({ "type": "urltest", "outbounds": [active, standby], "tag": group,
                        "url": format!("http://{domain}/generate_204"), "interval": "60s" }),
                ]
            }).chain([json!({ "type": "http", "server": "127.0.0.1", "server_port": backup, "tag": "fixed" })]).collect();
        let config = json!({
            "log": { "level": "error" },
            "inbounds": [{ "type": "mixed", "listen": "127.0.0.1", "listen_port": public, "tag": "mixed-in" }],
            "outbounds": outbounds,
            "route": { "rules": [
                { "domain": ["a.invalid"], "outbound": "one" },
                { "domain": ["b.invalid"], "outbound": "two" }
            ], "final": "fixed" },
            "experimental": { "clash_api": { "external_controller": format!("127.0.0.1:{api}") } }
        });
        let settings = AppSettings {
            clash_api_port: api,
            custom_core_path: Some(bin.to_string_lossy().into()),
            ..Default::default()
        };
        let core: SharedCore = Arc::new(tokio::sync::Mutex::new(CoreState::default()));
        let (events, _) = tokio::sync::broadcast::channel(64);
        start_core(
            &core,
            &events,
            &data,
            &settings,
            config,
            "fixture".into(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let controller = Control::new(api, core.lock().await.clash_secret.clone().unwrap());
        let client = Client::builder()
            .proxy(Proxy::all(format!("http://127.0.0.1:{public}")).unwrap())
            .timeout(Duration::from_millis(300))
            .pool_max_idle_per_host(0)
            .build()
            .unwrap();
        let succeeds = |domain: &'static str| {
            let client = &client;
            async move {
                client
                    .get(format!("http://{domain}/generate_204"))
                    .send()
                    .await
                    .is_ok_and(|response| response.status().as_u16() == 204)
            }
        };
        assert!(succeeds("a.invalid").await && succeeds("b.invalid").await);
        let pid = core.lock().await.child.as_ref().unwrap().id();
        tokio::time::sleep(Duration::from_millis(300)).await;
        failure.store(1, Ordering::Relaxed);
        let failed_at = Instant::now();
        let (a, b) = tokio::join!(succeeds("a.invalid"), succeeds("b.invalid"));
        assert!(!a && !b);
        tokio::time::timeout(Duration::from_secs(7), async {
            loop {
                let (a, b, fixed) = tokio::join!(
                    succeeds("a.invalid"),
                    succeeds("b.invalid"),
                    succeeds("fixed.invalid")
                );
                assert!(fixed);
                if a && b {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(75)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            controller.current("one").await.as_deref(),
            Some("one-standby")
        );
        assert_eq!(
            controller.current("two").await.as_deref(),
            Some("two-standby")
        );
        assert_eq!(core.lock().await.child.as_ref().unwrap().id(), pid);
        eprintln!(
            "simultaneous groups: recovered in {} ms, unaffected route remained usable",
            failed_at.elapsed().as_millis()
        );
        stop_core(&core, &events, None).await.unwrap();
        primary_task.abort();
        backup_task.abort();
        std::fs::remove_dir_all(data).unwrap();
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    #[tokio::test]
    async fn sing_box_live_failover_and_apply() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            eprintln!("Set LUMINA_TEST_SING_BOX to run the real-core suite.");
            return;
        };
        let primary = Arc::new(AtomicU8::new(0));
        let (primary_port, primary_task) = fixture_proxy(primary.clone()).await;
        let (backup_port, backup_task) = fixture_proxy(Arc::new(AtomicU8::new(3))).await;
        let (bad_port, bad_task) = fixture_proxy(Arc::new(AtomicU8::new(2))).await;
        let mut ports = HashSet::new();
        while ports.len() < 4 {
            ports.insert(free_port());
        }
        let mut ports = ports.into_iter();
        let public = ports.next().unwrap();
        let api = ports.next().unwrap();
        let rollback_conflict = ports.next().unwrap();
        let baseline_api = ports.next().unwrap();
        let data = std::env::temp_dir().join(format!("lumina-health-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&data).unwrap();
        let config = json!({
            "log": { "level": "warn" },
            "inbounds": [{ "type": "mixed", "listen": "127.0.0.1", "listen_port": public, "tag": "mixed-in" }],
            "outbounds": [
                { "type": "http", "server": "127.0.0.1", "server_port": primary_port, "tag": "primary" },
                { "type": "http", "server": "127.0.0.1", "server_port": backup_port, "tag": "backup" },
                { "type": "http", "server": "127.0.0.1", "server_port": bad_port, "tag": "partial" },
                { "type": "urltest", "outbounds": ["primary", "partial", "backup"], "tag": "recovery",
                  "url": "http://fixture.invalid/generate_204", "interval": "60s", "tolerance": 1 }
            ],
            "route": { "rules": [], "final": "recovery" },
            "experimental": { "clash_api": { "external_controller": format!("127.0.0.1:{api}") } }
        });
        let settings = AppSettings {
            clash_api_port: api,
            custom_core_path: Some(bin.to_string_lossy().into()),
            ..Default::default()
        };
        let core: SharedCore = Arc::new(tokio::sync::Mutex::new(CoreState::default()));
        let (events, _) = tokio::sync::broadcast::channel(64);
        let apply = |cfg: Value| {
            start_core(
                &core,
                &events,
                &data,
                &settings,
                cfg,
                "fixture".into(),
                None,
                None,
                None,
            )
        };

        // Run the same JSON with the native URLTest and no supervisor first.
        let mut native = config.clone();
        native["experimental"]["clash_api"]["external_controller"] =
            json!(format!("127.0.0.1:{baseline_api}"));
        let native_path = data.join("baseline.json");
        std::fs::write(&native_path, serde_json::to_vec(&native).unwrap()).unwrap();
        let mut child = tokio::process::Command::new(&bin)
            .args(["run", "-c"])
            .arg(&native_path)
            .kill_on_drop(true)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let client = Client::builder()
            .proxy(Proxy::all(format!("http://127.0.0.1:{public}")).unwrap())
            .timeout(Duration::from_millis(300))
            .pool_max_idle_per_host(0)
            .build()
            .unwrap();
        let request = || client.get("http://fixture.invalid/generate_204").send();
        let baseline_control = Control::new(baseline_api, String::new());
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let ready = request()
                    .await
                    .is_ok_and(|response| response.status().as_u16() == 204);
                if ready && baseline_control.current("recovery").await.as_deref() == Some("primary")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("native URLTest should warm up on the deliberately faster primary");
        primary.store(1, Ordering::Relaxed);
        let baseline_start = Instant::now();
        let mut baseline_failures = 0;
        let mut baseline_recovered = false;
        while baseline_start.elapsed() < Duration::from_secs(7) {
            if request()
                .await
                .is_ok_and(|response| response.status().as_u16() == 204)
            {
                baseline_recovered = true;
                break;
            }
            baseline_failures += 1;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        eprintln!("native URLTest: recovered={baseline_recovered}, duration={} ms, failed requests={baseline_failures}", baseline_start.elapsed().as_millis());
        child.kill().await.unwrap();
        primary.store(0, Ordering::Relaxed);

        apply(config.clone()).await.unwrap();
        let original_pid = core.lock().await.child.as_ref().unwrap().id();
        let controller_secret = core.lock().await.clash_secret.clone().unwrap();
        let control = Control::new(api, controller_secret);
        assert_eq!(
            control.current("recovery").await.as_deref(),
            Some("primary")
        );
        // Give both standby candidates time for their first verified sample.
        tokio::time::sleep(Duration::from_millis(450)).await;

        let mut invalid = config.clone();
        invalid["outbounds"][0]["type"] = json!("not-a-protocol");
        assert!(apply(invalid).await.is_err());
        apply(config.clone()).await.unwrap();
        assert_eq!(core.lock().await.child.as_ref().unwrap().id(), original_pid);

        primary.store(1, Ordering::Relaxed);
        let failure = Instant::now();
        let mut failed_requests = 0;
        tokio::time::timeout(Duration::from_secs(7), async {
            loop {
                if request()
                    .await
                    .is_ok_and(|response| response.status().as_u16() == 204)
                {
                    break;
                }
                failed_requests += 1;
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("new requests should recover on the prevalidated outbound");
        assert_eq!(control.current("recovery").await.as_deref(), Some("backup"));
        assert_eq!(core.lock().await.child.as_ref().unwrap().id(), original_pid);
        assert!(core
            .lock()
            .await
            .logs
            .iter()
            .any(|log| log.source == "health" && log.message.contains("to backup")));
        eprintln!(
            "managed selector: user-visible recovery={} ms, failed requests={failed_requests}",
            failure.elapsed().as_millis()
        );

        primary.store(0, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(
            control.current("recovery").await.as_deref(),
            Some("backup"),
            "no automatic failback"
        );

        // A syntactically valid replacement can still fail at bind time.
        let held = TcpListener::bind(("127.0.0.1", rollback_conflict))
            .await
            .unwrap();
        let mut conflict = config.clone();
        conflict["inbounds"][0]["listen_port"] = json!(rollback_conflict);
        let error = apply(conflict).await.unwrap_err();
        assert!(
            error.contains("previous configuration was restored"),
            "{error}"
        );
        assert_eq!(request().await.unwrap().status().as_u16(), 204);
        let rollback_control = Control::new(api, core.lock().await.clash_secret.clone().unwrap());
        assert_eq!(
            rollback_control.current("recovery").await.as_deref(),
            Some("backup")
        );
        core.lock()
            .await
            .child
            .as_mut()
            .unwrap()
            .kill()
            .await
            .unwrap();
        crate::core_manager::recover_exited_core(&core, &events, &data)
            .await
            .unwrap();
        assert_eq!(request().await.unwrap().status().as_u16(), 204);
        let _ = TcpStream::connect(("127.0.0.1", public)).await.unwrap();
        drop(held);
        stop_core(&core, &events, None).await.unwrap();
        for task in [primary_task, backup_task, bad_task] {
            task.abort()
        }
        std::fs::remove_dir_all(data).unwrap();
    }
}
