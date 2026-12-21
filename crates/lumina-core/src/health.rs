//! The live sing-box data plane carries probes through the same outbound
//! instances used by traffic. Health and selection belong to one core run.
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use futures::{stream, StreamExt};
use reqwest::{Client, Proxy, Url};
use serde_json::{json, Value};
use tokio::sync::{Mutex, Notify, Semaphore};
use tokio::task::JoinSet;

use crate::core_manager::{push_log, EventSender, SharedCore};
use crate::graph::{GraphNodeData, RoutingGraph};
use crate::models::{AppSettings, GroupPick, LogLevel, ProxyGroup};

const PROBE_INBOUND: &str = "lumina-health";
const TIMEOUT: Duration = Duration::from_millis(1400);
const FAILURE_RETRY: Duration = Duration::from_secs(1);
const FRESH: Duration = Duration::from_secs(15);
const BACKUPS: usize = 2;
const LARGE_POOL: usize = 24;
const FAILURE_SCAN_BUDGET: usize = 3;
const PER_CORE_CONCURRENCY: usize = 6;
static ACTIVE_SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(12));
static DISCOVERY_SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(8));
static BENCHMARK_SLOTS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(1));

#[derive(Clone)]
pub(crate) struct HealthContext {
    pub groups: Arc<Mutex<Vec<ProxyGroup>>>,
    pub graph: Arc<Mutex<RoutingGraph>>,
    pub settings: Arc<Mutex<AppSettings>>,
    pub manual_benchmark_running: Arc<AtomicBool>,
}

#[derive(Clone, PartialEq)]
struct BenchmarkPolicy {
    pick: GroupPick,
    interval: Duration,
    size: usize,
    limit: usize,
    timeout: Duration,
    url: String,
}

async fn benchmark_policies(context: &HealthContext) -> HashMap<String, BenchmarkPolicy> {
    let groups = context.groups.lock().await.clone();
    let settings = context.settings.lock().await.clone();
    let mut policies = HashMap::new();
    for group in groups {
        if group.auto.pick == GroupPick::Latency {
            continue;
        }
        let upload = group.auto.pick == GroupPick::UploadSpeed;
        let policy = BenchmarkPolicy {
            pick: group.auto.pick,
            interval: Duration::from_secs(
                u64::from(group.auto.speed_test_interval_hours.clamp(1, 168)) * 3600,
            ),
            size: settings.speed_test_size_mb.clamp(1, 50) as usize * 1_000_000,
            limit: settings.speed_test_limit as usize,
            timeout: Duration::from_secs(u64::from(settings.speed_test_timeout_secs.clamp(5, 300))),
            url: if upload {
                settings.speed_test_upload_url.clone()
            } else {
                settings.speed_test_download_url.clone()
            },
        };
        policies.insert(format!("group-{}", group.id), policy.clone());
        policies.insert(format!("bal-{}", group.id), policy.clone());
    }
    let graph = context.graph.lock().await;
    for node in &graph.nodes {
        if let GraphNodeData::Group {
            group_id: Some(id), ..
        } = &node.data
        {
            if let Some(policy) = policies.get(&format!("group-{id}")).cloned() {
                policies.insert(format!("group-node-{}", node.id), policy.clone());
                policies.insert(format!("xgroup-{}", node.id), policy);
            }
        }
    }
    policies
}

async fn benchmark(
    port: u16,
    password: &str,
    member: usize,
    policy: &BenchmarkPolicy,
) -> Option<f64> {
    let _permit = BENCHMARK_SLOTS.acquire().await.ok()?;
    let proxy = Proxy::all(format!("http://127.0.0.1:{port}"))
        .ok()?
        .basic_auth(&member.to_string(), password);
    let client = Client::builder()
        .proxy(proxy)
        .timeout(policy.timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let upload = policy.pick == GroupPick::UploadSpeed;
    let target = policy.url.replace("{bytes}", &policy.size.to_string());
    let started = Instant::now();
    let mut response = if upload {
        client
            .post(target)
            .body(vec![0; policy.size])
            .send()
            .await
            .ok()?
    } else {
        client.get(target).send().await.ok()?
    };
    if !response.status().is_success() {
        return None;
    }
    let mut total = if upload { policy.size } else { 0 };
    while !upload && total < policy.size {
        let Some(chunk) = response.chunk().await.ok()? else {
            break;
        };
        total += chunk.len().min(policy.size - total);
    }
    if total < policy.size {
        return None;
    }
    Some(total as f64 * 8.0 / started.elapsed().as_secs_f64().max(0.001) / 1_000_000.0)
}

struct Group {
    tag: String,
    url: Url,
    members: Vec<usize>,
    dependencies: HashSet<String>,
    cursor: usize,
    active: Option<usize>,
    last_switch: Option<Instant>,
    full_path_known: bool,
    path_selections: Vec<(String, String)>,
    best_answer: bool,
    tolerance_ms: u32,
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
struct PathSuffix<'a> {
    hops: Vec<&'a Value>,
    selections: Vec<(String, String)>,
}

fn fixed_suffix<'a>(
    root: &'a str,
    group: &str,
    index: &HashMap<&'a str, &'a Value>,
) -> Option<PathSuffix<'a>> {
    let mut current = root;
    let mut suffix = Vec::new();
    let mut selections = Vec::new();
    let mut visited = HashSet::new();
    while visited.insert(current) {
        if current == group {
            suffix.reverse();
            return Some(PathSuffix {
                hops: suffix,
                selections,
            });
        }
        let outbound = index.get(current)?;
        match outbound["type"].as_str()? {
            "selector" => {
                let selected = outbound["default"].as_str()?;
                selections.push((current.to_string(), selected.to_string()));
                current = selected;
            }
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
    /// Adds authenticated, fail-closed probe routes to Xray automatic Groups.
    pub(crate) fn attach_xray(config: &mut Value) -> Result<Option<Self>, String> {
        let Some(balancers) = config["routing"]["balancers"].as_array() else {
            return Ok(None);
        };
        let Some(outbounds) = config["outbounds"].as_array() else {
            return Ok(None);
        };
        let test_url = config["observatory"]["probeURL"]
            .as_str()
            .unwrap_or("https://www.gstatic.com/generate_204");
        let url = Url::parse(test_url)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some())
            .ok_or("The connectivity check URL must be an HTTP or HTTPS URL.")?;
        let routed_balancers: HashSet<_> = config["routing"]["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|rule| rule["balancerTag"].as_str())
            .collect();
        let outbound_by_tag: HashMap<&str, &Value> = outbounds
            .iter()
            .filter_map(|out| Some((out["tag"].as_str()?, out)))
            .collect();
        let mut inbound_to_balancer: HashMap<&str, &str> = HashMap::new();
        for rule in config["routing"]["rules"].as_array().into_iter().flatten() {
            let Some(bal) = rule["balancerTag"].as_str() else {
                continue;
            };
            for inbound in rule["inboundTag"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                inbound_to_balancer.insert(inbound, bal);
            }
        }
        let balancer_selectors: HashMap<&str, Vec<&str>> = balancers
            .iter()
            .filter_map(|bal| {
                let tag = bal["tag"].as_str()?;
                let prefixes: Vec<_> = bal["selector"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|p| !p.is_empty())
                    .collect();
                Some((tag, prefixes))
            })
            .collect();
        let mut groups = Vec::new();
        let mut tags = Vec::new();
        for balancer in balancers {
            let Some(tag) = balancer["tag"].as_str() else {
                continue;
            };
            if !routed_balancers.contains(tag)
                || !(tag.starts_with("xgroup-") || tag.starts_with("bal-"))
                || balancer["strategy"]["type"] != "leastPing"
                || balancer["fallbackTag"] != "block"
            {
                continue;
            }
            let selectors: Vec<_> = balancer["selector"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|prefix| !prefix.is_empty())
                .collect();
            if selectors.is_empty() {
                continue;
            }
            let members: Vec<_> = outbounds
                .iter()
                .filter_map(|outbound| {
                    let tag = outbound["tag"].as_str()?;
                    if !selectors.iter().any(|prefix| tag.starts_with(prefix)) {
                        return None;
                    }
                    Some((tag, outbound["protocol"].as_str()))
                })
                .collect();
            if members.len() < 2
                || members.iter().any(|(_, protocol)| {
                    protocol
                        .is_none_or(|protocol| matches!(protocol, "freedom" | "blackhole" | "dns"))
                })
            {
                continue;
            }
            let mut deps = HashSet::new();
            let mut visited_outbounds = HashSet::new();
            let mut pending: Vec<&str> = members.iter().map(|(m, _)| *m).collect();
            while let Some(cur_tag) = pending.pop() {
                if !visited_outbounds.insert(cur_tag) {
                    continue;
                }
                let Some(out) = outbound_by_tag.get(cur_tag) else {
                    continue;
                };
                if out["protocol"] == "loopback" {
                    if let Some(inbound) = out["settings"]["inboundTag"].as_str() {
                        if let Some(&upstream_bal) = inbound_to_balancer.get(inbound) {
                            if upstream_bal != tag {
                                deps.insert(upstream_bal.to_string());
                                if let Some(prefixes) = balancer_selectors.get(upstream_bal) {
                                    for (cand_tag, _) in &outbound_by_tag {
                                        if prefixes.iter().any(|p| cand_tag.starts_with(p)) {
                                            pending.push(*cand_tag);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(dialer) = out["streamSettings"]["sockopt"]["dialerProxy"].as_str() {
                    pending.push(dialer);
                }
            }
            let members = members
                .into_iter()
                .map(|(member, _)| {
                    let id = tags.len();
                    tags.push(member.to_string());
                    id
                })
                .collect();
            let best_answer = tag.starts_with("bal-") || tag.starts_with("xgroup-");
            groups.push(Group {
                tag: tag.to_string(),
                url: url.clone(),
                members,
                dependencies: deps,
                cursor: 0,
                active: None,
                last_switch: None,
                full_path_known: true,
                path_selections: Vec::new(),
                best_answer,
                tolerance_ms: 50,
            });
        }
        if groups.is_empty() {
            return Ok(None);
        }
        // supervise() owns path probing for every managed balancer. Leaving
        // Xray's built-in observatory active would duplicate every probe,
        // including hundreds of concurrent probes for large subscriptions.
        if let Some(obs) = config.get_mut("observatory").and_then(Value::as_object_mut) {
            obs.insert(
                "subjectSelector".to_string(),
                json!(["lumina-unused-observatory-"]),
            );
        }
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))
            .and_then(|socket| socket.local_addr())
            .map_err(|error| format!("Could not allocate the private health listener: {error}"))?
            .port();
        let password = uuid::Uuid::new_v4().to_string();
        let mut accounts = Vec::with_capacity(tags.len());
        let mut rules = Vec::with_capacity(tags.len() + 1);
        for (id, tag) in tags.iter().enumerate() {
            let user = id.to_string();
            accounts.push(json!({ "user": user, "pass": password }));
            rules.push(json!({ "type": "field", "inboundTag": [PROBE_INBOUND], "user": [user], "outboundTag": tag }));
        }
        rules.push(
            json!({ "type": "field", "inboundTag": [PROBE_INBOUND], "outboundTag": "block" }),
        );
        config["routing"]["rules"]
            .as_array_mut()
            .ok_or("Missing Xray routing rules")?
            .splice(..0, rules);
        config["inbounds"]
            .as_array_mut()
            .ok_or("Missing Xray inbounds")?
            .push(json!({
                "tag": PROBE_INBOUND, "listen": "127.0.0.1", "port": port,
                "protocol": "http", "settings": { "accounts": accounts }
            }));
        let services = config["api"]["services"]
            .as_array_mut()
            .ok_or("Missing Xray API services")?;
        if !services.iter().any(|service| service == "RoutingService") {
            services.push(json!("RoutingService"));
        }
        Ok(Some(Self {
            groups,
            tags,
            port,
            password,
        }))
    }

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
            suffixes.sort_by_key(|suffix| suffix.hops.len());
            let full_path_known = !suffixes.is_empty();
            let PathSuffix {
                hops: suffix,
                selections: path_selections,
            } = suffixes.pop().unwrap_or_else(|| PathSuffix {
                hops: Vec::new(),
                selections: Vec::new(),
            });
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
            let tolerance_ms = out["tolerance"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(50);
            groups.push(Group {
                tag: tag.to_string(),
                url,
                members,
                dependencies: chain_dependencies,
                cursor: 0,
                active: None,
                last_switch: None,
                full_path_known,
                path_selections,
                best_answer: tag == "auto" || tag.starts_with("group-"),
                tolerance_ms,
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
    speed: Option<(Instant, GroupPick, f64)>,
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

fn compare_candidates(
    a: &Evidence,
    b: &Evidence,
    policy: Option<&BenchmarkPolicy>,
) -> std::cmp::Ordering {
    let score = |e: &Evidence| {
        let Some(policy) = policy.filter(|policy| policy.pick != GroupPick::Latency) else {
            return e.score();
        };
        let penalty = e
            .speed
            .as_ref()
            .filter(|(at, pick, _)| *pick == policy.pick && at.elapsed() <= policy.interval * 2)
            .map_or(250.0, |(_, _, mbps)| 250.0 / mbps.max(0.1).sqrt());
        e.score() + penalty
    };
    score(a).total_cmp(&score(b))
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

enum ControlBackend {
    SingBox {
        client: Client,
        port: u16,
        secret: String,
    },
    Xray(crate::xray_control::XrayControl),
}

pub(crate) struct Control {
    backend: ControlBackend,
}

impl Control {
    pub(crate) fn new(port: u16, secret: String) -> Self {
        let client = Client::builder()
            .no_proxy()
            .timeout(TIMEOUT)
            .build()
            .expect("static local controller client options");
        Self {
            backend: ControlBackend::SingBox {
                client,
                port,
                secret,
            },
        }
    }

    pub(crate) fn new_xray(port: u16) -> Self {
        Self {
            backend: ControlBackend::Xray(crate::xray_control::XrayControl::new(port)),
        }
    }

    fn sing_box_url(port: u16, group: &str) -> Url {
        let mut url =
            Url::parse(&format!("http://127.0.0.1:{port}/proxies/")).expect("loopback URL");
        url.path_segments_mut()
            .expect("HTTP URL")
            .pop_if_empty()
            .push(group);
        url
    }

    pub(crate) async fn current(&self, group: &str) -> Option<String> {
        match &self.backend {
            ControlBackend::Xray(control) => control.current(group).await,
            ControlBackend::SingBox {
                client,
                port,
                secret,
            } => {
                let selected = client
                    .get(Self::sing_box_url(*port, group))
                    .bearer_auth(secret)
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
        }
    }

    fn supports_unselected(&self) -> bool {
        matches!(self.backend, ControlBackend::Xray(_))
    }

    async fn known_unselected(&self, group: &str) -> bool {
        match &self.backend {
            ControlBackend::Xray(control) => {
                matches!(control.current_state(group).await, Some(None))
            }
            ControlBackend::SingBox { .. } => false,
        }
    }

    pub(crate) async fn change(&self, group: &str, member: &str) -> bool {
        match &self.backend {
            ControlBackend::Xray(control) => control.change(group, member).await,
            ControlBackend::SingBox {
                client,
                port,
                secret,
            } => client
                .put(Self::sing_box_url(*port, group))
                .bearer_auth(secret)
                .json(&json!({ "name": member }))
                .send()
                .await
                .is_ok_and(|response| response.status().is_success()),
        }
    }
}

pub(crate) async fn supervise(
    mut plan: HealthPlan,
    control: Control,
    activity: Arc<Notify>,
    core: SharedCore,
    events: EventSender,
) {
    let (lifecycle, context) = {
        let state = core.lock().await;
        (state.lifecycle_lock.clone(), state.health_context.clone())
    };
    let mut benchmarks: JoinSet<(usize, usize, GroupPick, Option<f64>)> = JoinSet::new();
    let mut next_benchmark: HashMap<String, Instant> = HashMap::new();
    let mut benchmark_cursor: HashMap<String, usize> = HashMap::new();
    let mut benchmark_cycles: HashMap<String, (Instant, HashSet<usize>)> = HashMap::new();
    let mut active_benchmark: Option<usize> = None;
    let mut previous_policies: HashMap<String, BenchmarkPolicy> = HashMap::new();
    let mut next_scan: HashMap<String, Instant> = HashMap::new();
    let mut stalled = false;
    // A tag can be shared by groups using different probe destinations.
    let mut history: Vec<HashMap<usize, Evidence>> =
        (0..plan.groups.len()).map(|_| HashMap::new()).collect();
    loop {
        while let Some(result) = benchmarks.try_join_next() {
            let active = active_benchmark.take();
            match result {
                Ok((group_id, member, pick, Some(speed))) => {
                    history[group_id].entry(member).or_default().speed =
                        Some((Instant::now(), pick, speed));
                }
                Ok((group_id, _, _, None)) => {
                    next_benchmark.insert(
                        plan.groups[group_id].tag.clone(),
                        Instant::now() + Duration::from_secs(30),
                    );
                }
                Err(_) => {
                    if let Some(id) = active {
                        next_benchmark.remove(&plan.groups[id].tag);
                        benchmark_cycles.remove(&plan.groups[id].tag);
                    }
                }
            }
        }
        let (policies, settings_tolerance_ms, settings_interval_secs) = match &context {
            Some(context) => {
                let s = context.settings.lock().await;
                let tol = s.url_test_tolerance_ms;
                let interval = u64::from(s.url_test_interval_secs);
                drop(s);
                (benchmark_policies(context).await, Some(tol), Some(interval))
            }
            None => (HashMap::new(), None, None),
        };
        for (id, group) in plan.groups.iter().enumerate() {
            if previous_policies.get(&group.tag) != policies.get(&group.tag) {
                next_benchmark.remove(&group.tag);
                benchmark_cycles.remove(&group.tag);
                for evidence in history[id].values_mut() {
                    evidence.speed = None;
                }
                if active_benchmark == Some(id) {
                    benchmarks.abort_all();
                }
            }
        }
        previous_policies = policies.clone();
        let mut active_tests = Vec::new();
        let mut backups = Vec::new();
        let selectors: HashSet<_> = plan
            .groups
            .iter()
            .flat_map(|group| {
                std::iter::once(group.tag.clone())
                    .chain(group.path_selections.iter().map(|(tag, _)| tag.clone()))
            })
            .collect();
        let selections: HashMap<_, _> = stream::iter(selectors)
            .map(|tag| {
                let control = &control;
                async move {
                    let selected = control.current(&tag).await;
                    (tag, selected)
                }
            })
            .buffer_unordered(PER_CORE_CONCURRENCY)
            .collect()
            .await;
        let mut changed = HashSet::new();
        let mut observed_choices = Vec::new();
        let mut initial_xray_choices = Vec::new();
        for (id, group) in plan.groups.iter_mut().enumerate() {
            let active = selections
                .get(&group.tag)
                .and_then(Option::as_ref)
                .and_then(|selected| {
                    group
                        .members
                        .iter()
                        .copied()
                        .find(|&member| plan.tags[member] == *selected)
                });
            if group.active != active {
                changed.insert(group.tag.clone());
                if let Some(member) = active {
                    observed_choices.push((group.tag.clone(), plan.tags[member].clone()));
                    if group.active.is_none() && control.supports_unselected() {
                        initial_xray_choices.push((group.tag.clone(), plan.tags[member].clone()));
                    }
                }
                // Candidate membership excludes the active member. A cycle
                // started under the previous selection cannot count toward
                // the new selection's limit or defer untested standbys until
                // the next (possibly hours-long) interval.
                benchmark_cycles.remove(&group.tag);
                next_benchmark.remove(&group.tag);
                if active_benchmark == Some(id) {
                    benchmarks.abort_all();
                }
            }
            group.active = active;
        }
        if !observed_choices.is_empty() {
            let mut state = core.lock().await;
            for (tag, member) in observed_choices {
                state.live_choices.insert(tag, member);
            }
            for (tag, member) in initial_xray_choices {
                push_log(
                    &mut state,
                    Some(&events),
                    LogLevel::Info,
                    "health",
                    format!("{tag} active member {member}"),
                );
            }
        }
        let mut path_validity = Vec::with_capacity(plan.groups.len());
        for (id, group) in plan.groups.iter().enumerate() {
            let valid = group.full_path_known
                && group.path_selections.iter().all(|(tag, expected)| {
                    selections.get(tag).and_then(Option::as_ref) == Some(expected)
                });
            if !valid {
                for evidence in history[id].values_mut() {
                    evidence.speed = None;
                }
                if active_benchmark == Some(id) {
                    benchmarks.abort_all();
                }
                next_benchmark.remove(&group.tag);
                benchmark_cycles.remove(&group.tag);
            }
            path_validity.push(valid);
        }
        for (group, evidence) in plan.groups.iter().zip(&mut history) {
            if !group.dependencies.is_disjoint(&changed) {
                evidence.clear();
                benchmarks.abort_all();
                next_benchmark.remove(&group.tag);
                benchmark_cycles.remove(&group.tag);
            }
        }
        let now = Instant::now();
        // Honor the configured URL-test cadence. Healthy checks stay slow so
        // idle sessions do not burn metered proxy traffic.
        let healthy_interval =
            Duration::from_secs(settings_interval_secs.unwrap_or(15).clamp(15, 300));
        let scan_interval = healthy_interval;
        for (id, (group, evidence)) in plan.groups.iter_mut().zip(&history).enumerate() {
            let active = group.active;
            let Some(active) = active else {
                if !control.supports_unselected() {
                    continue;
                }
                let batch = if group.best_answer {
                    group.members.len().min(12)
                } else {
                    group.members.len().min(4)
                };
                for _ in 0..batch {
                    let member = group.members[group.cursor];
                    group.cursor = (group.cursor + 1) % group.members.len();
                    if evidence
                        .get(&member)
                        .is_none_or(|sample| sample.due(Duration::from_secs(2)))
                    {
                        backups.push((id, member));
                    }
                }
                continue;
            };
            let active_sample = evidence.get(&active);
            let active_interval = if active_sample.is_some_and(|sample| sample.failures > 0) {
                FAILURE_RETRY
            } else {
                healthy_interval
            };
            if active_sample.is_none_or(|sample| {
                sample.due(active_interval) || (stalled && sample.due(FAILURE_RETRY))
            }) {
                active_tests.push((id, active));
            }
            let suspect = active_sample.is_some_and(|sample| sample.failures > 0);
            let mut priority = Vec::new();
            if suspect {
                // The idle scan interval can exceed FRESH. Historical successes
                // decide which paths to recheck, never which path may win.
                // Only verified results from this round can trigger a switch.
                let policy = policies.get(&group.tag);
                priority.extend(group.members.iter().copied().filter(|member| {
                    *member != active
                        && evidence.get(member).is_some_and(|sample| {
                            sample.failures == 0
                                && sample.sample.is_some()
                                && sample.due(FAILURE_RETRY)
                        })
                }));
                priority.sort_by(|a, b| compare_candidates(&evidence[a], &evidence[b], policy));
                priority.truncate(BACKUPS);
                active_tests.extend(priority.iter().map(|&member| (id, member)));
            }
            // Probe the active path continuously, but only discover promising
            // standbys at a bounded rate. Without this pace, a large profile
            // can keep the supervisor probing new servers every tick forever.
            let warming_up =
                group.best_answer && evidence.len() < group.members.len().min(LARGE_POOL);
            let scan_due = next_scan.get(&group.tag).is_none_or(|due| *due <= now);
            let budget = if warming_up {
                12
            } else if suspect {
                FAILURE_SCAN_BUDGET
            } else if scan_due {
                1
            } else {
                0
            };
            if budget == 0 {
                continue;
            }
            if !warming_up {
                next_scan.insert(group.tag.clone(), now + scan_interval);
            }
            let mut scheduled = 0;
            for _ in 0..group.members.len() {
                let member = group.members[group.cursor];
                group.cursor = (group.cursor + 1) % group.members.len();
                if member == active
                    || priority.contains(&member)
                    || evidence.get(&member).is_some_and(|sample| {
                        let backoff = if sample.failures > 0 {
                            Duration::from_secs(2 << sample.failures.min(7))
                        } else if suspect {
                            // A failed active path needs a verified standby now,
                            // not after the normal discovery interval.
                            Duration::ZERO
                        } else {
                            scan_interval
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
        stalled = false;
        let mut any_switched = false;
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
                let evidence = &history[id];
                let Some(current) = group.active else {
                    let best = group
                        .members
                        .iter()
                        .copied()
                        .filter(|member| {
                            verified.contains(&(id, *member))
                                && evidence.get(member).is_some_and(Evidence::fresh)
                        })
                        .min_by(|a, b| {
                            compare_candidates(&evidence[a], &evidence[b], policies.get(&group.tag))
                        });
                    let Some(best) = best else { continue };
                    let Ok(_operation) = lifecycle.try_lock() else {
                        continue;
                    };
                    if control.known_unselected(&group.tag).await
                        && control.change(&group.tag, &plan.tags[best]).await
                    {
                        group.active = Some(best);
                        group.last_switch = Some(Instant::now());
                        switched.insert(group.tag.clone());
                        let mut state = core.lock().await;
                        state
                            .live_choices
                            .insert(group.tag.clone(), plan.tags[best].clone());
                        push_log(
                            &mut state,
                            Some(&events),
                            LogLevel::Info,
                            "health",
                            format!("{} selected verified member {}", group.tag, plan.tags[best]),
                        );
                    }
                    continue;
                };
                let Some(current_sample) = evidence.get(&current) else {
                    continue;
                };
                let failures = current_sample.failures;
                let cooling_down = group.last_switch.is_some_and(|last| last.elapsed() < FRESH);
                let unverified_failure =
                    group.best_answer && current_sample.latency == 0.0 && failures >= 1;
                let failover_needed =
                    unverified_failure || failures >= if cooling_down { 3 } else { 2 };

                let (best, switch_reason) = if failover_needed {
                    let best = group
                        .members
                        .iter()
                        .copied()
                        .filter(|member| {
                            *member != current
                                && verified.contains(&(id, *member))
                                && evidence.get(member).is_some_and(Evidence::fresh)
                        })
                        .min_by(|a, b| {
                            compare_candidates(&evidence[a], &evidence[b], policies.get(&group.tag))
                        });
                    (
                        best,
                        format!("after {failures} failed HTTP probes"),
                    )
                } else if !active
                    && group.best_answer
                    && failures == 0
                    && current_sample.latency > 0.0
                    && group
                        .last_switch
                        .is_none_or(|last| last.elapsed() >= FRESH)
                {
                    let tolerance =
                        f64::from(settings_tolerance_ms.unwrap_or(group.tolerance_ms));
                    let best = group
                        .members
                        .iter()
                        .copied()
                        .filter(|member| {
                            *member != current
                                && evidence.get(member).is_some_and(|sample| {
                                    sample.failures == 0
                                        && sample.latency > 0.0
                                        && sample
                                            .sample
                                            .is_some_and(|at| at.elapsed() <= FRESH * 2)
                                })
                        })
                        .min_by(|a, b| {
                            compare_candidates(&evidence[a], &evidence[b], policies.get(&group.tag))
                        })
                        .filter(|best| {
                            evidence[best].score() + tolerance < current_sample.score()
                        });
                    let reason = best
                        .map(|b| {
                            format!(
                                "for lower latency ({:.0} ms vs {:.0} ms)",
                                evidence[&b].score(),
                                current_sample.score()
                            )
                        })
                        .unwrap_or_default();
                    (best, reason)
                } else {
                    (None, String::new())
                };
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
                    push_log(
                        &mut state,
                        Some(&events),
                        LogLevel::Info,
                        "health",
                        format!(
                            "{} switched from {} to {} {} (switch took {} ms)",
                            group.tag,
                            current_tag,
                            next_tag,
                            switch_reason,
                            started.elapsed().as_millis()
                        ),
                    );
                }
            }
            if !switched.is_empty() {
                any_switched = true;
                for (group, evidence) in plan.groups.iter().zip(&mut history) {
                    if !group.dependencies.is_disjoint(&switched) {
                        evidence.clear();
                        benchmarks.abort_all();
                        next_benchmark.remove(&group.tag);
                        benchmark_cycles.remove(&group.tag);
                    }
                }
                if active {
                    break;
                }
            }
        }
        let max_active_failures = plan
            .groups
            .iter()
            .zip(&history)
            .filter_map(|(group, evidence)| {
                let member = group.active?;
                Some(evidence.get(&member).map_or(0, |sample| sample.failures))
            })
            .max()
            .unwrap_or(0);
        let suspect = max_active_failures > 0;
        let manual_benchmark = context
            .as_ref()
            .is_some_and(|context| context.manual_benchmark_running.load(Ordering::Relaxed));
        if suspect || manual_benchmark {
            benchmarks.abort_all();
        }
        if !suspect && !manual_benchmark && benchmarks.is_empty() {
            for (id, group) in plan.groups.iter().enumerate() {
                let Some(policy) = policies.get(&group.tag) else {
                    continue;
                };
                if !path_validity[id]
                    || policy.pick == GroupPick::Latency
                    || next_benchmark
                        .get(&group.tag)
                        .is_some_and(|due| *due > Instant::now())
                {
                    continue;
                }
                let per_round = if policy.limit == 0 {
                    group.members.len().saturating_sub(1)
                } else {
                    policy.limit.min(group.members.len().saturating_sub(1))
                }
                .max(1);
                let cycle = benchmark_cycles
                    .entry(group.tag.clone())
                    .or_insert_with(|| (Instant::now(), HashSet::new()));
                if cycle.0.elapsed() >= policy.interval {
                    *cycle = (Instant::now(), HashSet::new());
                }
                let candidates: Vec<_> = group
                    .members
                    .iter()
                    .copied()
                    .filter(|member| {
                        *member != group.active.unwrap_or(usize::MAX)
                            && !cycle.1.contains(member)
                            && history[id].get(member).is_some_and(|sample| {
                                sample.failures == 0
                                    && sample.sample.is_some_and(|at| {
                                        at.elapsed() <= scan_interval.max(FRESH)
                                    })
                            })
                    })
                    .collect();
                if candidates.is_empty() {
                    continue;
                }
                let cursor = benchmark_cursor.entry(group.tag.clone()).or_default();
                let member = candidates[*cursor % candidates.len()];
                *cursor = cursor.wrapping_add(1);
                cycle.1.insert(member);
                let spacing = if cycle.1.len() >= per_round {
                    benchmark_cycles.remove(&group.tag);
                    policy.interval
                } else {
                    Duration::from_secs(30)
                };
                next_benchmark.insert(group.tag.clone(), Instant::now() + spacing);
                let (port, password, policy) = (plan.port, plan.password.clone(), policy.clone());
                active_benchmark = Some(id);
                benchmarks.spawn(async move {
                    let result = benchmark(port, &password, member, &policy).await;
                    (id, member, policy.pick, result)
                });
                break;
            }
        }
        if !any_switched {
            let warming_up = plan.groups.iter().zip(&history).any(|(group, evidence)| {
                group.best_answer && evidence.len() < group.members.len().min(LARGE_POOL)
            });
            let delay = if suspect {
                // Retry a failed active path quickly, then back off so an
                // outage cannot turn recovery into a continuous scan.
                Duration::from_secs(1u64 << max_active_failures.saturating_sub(1).min(4))
            } else if warming_up {
                Duration::from_millis(200)
            } else {
                healthy_interval
            };
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = activity.notified() => { stalled = true; }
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

    async fn fixture_vless(
        mode: Arc<AtomicU8>,
        speed: Option<(Duration, Arc<std::sync::atomic::AtomicUsize>)>,
    ) -> (u16, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mode = Arc::clone(&mode);
                let speed = speed.clone();
                tokio::spawn(async move {
                    let read = async {
                        let mut header = [0u8; 18];
                        socket.read_exact(&mut header).await.ok()?;
                        let mut addons = vec![0; header[17] as usize];
                        socket.read_exact(&mut addons).await.ok()?;
                        let mut target = [0u8; 4];
                        socket.read_exact(&mut target).await.ok()?;
                        let address_len = match target[3] {
                            1 => 4,
                            2 => usize::from(socket.read_u8().await.ok()?),
                            3 => 16,
                            _ => return None,
                        };
                        let mut address = vec![0; address_len];
                        socket.read_exact(&mut address).await.ok()?;
                        let mut request = Vec::new();
                        while let Ok(byte) = socket.read_u8().await {
                            request.push(byte);
                            if request.ends_with(b"\r\n\r\n") || request.len() > 8192 {
                                break;
                            }
                        }
                        Some(String::from_utf8_lossy(&request).contains("/__down"))
                    };
                    let Some(is_speed) = tokio::time::timeout(Duration::from_secs(2), read)
                        .await
                        .ok()
                        .flatten()
                    else {
                        return;
                    };
                    if mode.load(Ordering::Relaxed) == 1 {
                        tokio::time::sleep(Duration::from_secs(12)).await;
                        return;
                    }
                    if let Some((delay, count)) = speed.filter(|_| is_speed) {
                        tokio::time::sleep(delay).await;
                        if socket.write_all(b"\x00\x00HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\nConnection: close\r\n\r\n").await.is_ok()
                            && socket.write_all(&vec![0; 1_000_000]).await.is_ok() {
                            count.fetch_add(1, Ordering::Relaxed);
                        }
                    } else {
                        let _ = socket
                            .write_all(
                                b"\x00\x00HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n",
                            )
                            .await;
                    }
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

    fn speed_policy(pick: GroupPick) -> BenchmarkPolicy {
        BenchmarkPolicy {
            pick,
            interval: Duration::from_secs(3600),
            size: 1024,
            limit: 10,
            timeout: Duration::from_secs(2),
            url: "http://example.invalid/test?bytes={bytes}".into(),
        }
    }

    #[test]
    fn recovery_preference_uses_fresh_path_speed_and_health() {
        let mut low_latency = Evidence::default();
        low_latency.record(Some(Duration::from_millis(40)));
        low_latency.speed = Some((Instant::now(), GroupPick::Speed, 1.0));
        let mut high_speed = Evidence::default();
        high_speed.record(Some(Duration::from_millis(100)));
        high_speed.speed = Some((Instant::now(), GroupPick::Speed, 100.0));
        assert!(compare_candidates(
            &low_latency,
            &high_speed,
            Some(&speed_policy(GroupPick::Latency))
        )
        .is_lt());
        assert!(compare_candidates(
            &high_speed,
            &low_latency,
            Some(&speed_policy(GroupPick::Speed))
        )
        .is_lt());
        high_speed.loss = 0.5;
        assert!(compare_candidates(
            &low_latency,
            &high_speed,
            Some(&speed_policy(GroupPick::Speed))
        )
        .is_lt());
        high_speed.loss = 0.0;
        high_speed.speed = Some((
            Instant::now() - Duration::from_secs(7201),
            GroupPick::Speed,
            100.0,
        ));
        low_latency.speed = None;
        assert!(compare_candidates(
            &low_latency,
            &high_speed,
            Some(&speed_policy(GroupPick::Speed))
        )
        .is_lt());
    }

    #[tokio::test]
    async fn path_benchmark_uses_member_auth_size_and_timeout() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut header = Vec::new();
            while let Ok(byte) = socket.read_u8().await {
                header.push(byte);
                if header.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8(header).unwrap();
            assert!(request.contains("bytes=1024"));
            assert!(request
                .to_lowercase()
                .contains("proxy-authorization: basic"));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1024\r\n\r\n")
                .await
                .unwrap();
            socket.write_all(&vec![1; 1024]).await.unwrap();
        });
        assert!(
            benchmark(port, "secret", 7, &speed_policy(GroupPick::Speed))
                .await
                .is_some()
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn path_benchmark_respects_the_request_timeout() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (_socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(2)).await;
        });
        let mut policy = speed_policy(GroupPick::Speed);
        policy.timeout = Duration::from_millis(100);
        let started = Instant::now();
        assert!(benchmark(port, "secret", 7, &policy).await.is_none());
        assert!(started.elapsed() < Duration::from_secs(1));
        server.abort();
    }

    async fn speed_proxy(
        delay: Duration,
        count: Arc<std::sync::atomic::AtomicUsize>,
    ) -> (u16, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let count = count.clone();
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    for _ in 0..2 {
                        request.clear();
                        while let Ok(byte) = socket.read_u8().await {
                            request.push(byte);
                            if request.ends_with(b"\r\n\r\n") || request.len() > 8192 {
                                break;
                            }
                        }
                        if !request.starts_with(b"CONNECT ") {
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
                    if String::from_utf8_lossy(&request).contains("/__down") {
                        tokio::time::sleep(delay).await;
                        if socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\nConnection: close\r\n\r\n").await.is_ok()
                            && socket.write_all(&vec![0; 1_000_000]).await.is_ok() {
                            count.fetch_add(1, Ordering::Relaxed);
                        }
                    } else {
                        let _ = socket
                            .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                            .await;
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

    #[test]
    fn large_xray_groups_leave_probing_to_the_paced_supervisor() {
        let members: Vec<_> = (0..64)
            .map(|id| format!("xgroup-test-member-{id}"))
            .collect();
        let mut outbounds: Vec<_> = members
            .iter()
            .map(|tag| {
                json!({
                    "tag": tag, "protocol": "http",
                    "settings": { "servers": [{ "address": "127.0.0.1", "port": 8080 }] }
                })
            })
            .collect();
        outbounds.push(json!({ "tag": "api", "protocol": "freedom", "settings": {} }));
        outbounds.push(json!({ "tag": "block", "protocol": "blackhole", "settings": {} }));
        let mut config = json!({
            "api": { "tag": "api", "services": ["StatsService"] },
            "inbounds": [],
            "outbounds": outbounds,
            "observatory": {
                "subjectSelector": ["xgroup-test-member-"],
                "probeURL": "http://fixture.invalid/generate_204",
                "probeInterval": "60s",
                "enableConcurrency": true
            },
            "routing": {
                "rules": [{ "type": "field", "network": "tcp,udp", "balancerTag": "xgroup-test" }],
                "balancers": [{
                    "tag": "xgroup-test", "selector": ["xgroup-test-member-"],
                    "fallbackTag": "block", "strategy": { "type": "leastPing" }
                }]
            }
        });
        let plan = HealthPlan::attach_xray(&mut config).unwrap().unwrap();
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.groups[0].members.len(), 64);
        assert!(plan.groups[0].best_answer);
        assert_eq!(
            config["observatory"]["subjectSelector"],
            json!(["lumina-unused-observatory-"])
        );
    }

    #[tokio::test]
    async fn sing_box_prefers_a_measured_fast_healthy_standby() {
        use std::sync::atomic::{AtomicBool, AtomicUsize};
        let Some(bin) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            return;
        };
        let primary = Arc::new(AtomicU8::new(0));
        let (primary_port, primary_task) = fixture_proxy(primary.clone()).await;
        let slow_count = Arc::new(AtomicUsize::new(0));
        let fast_count = Arc::new(AtomicUsize::new(0));
        let (slow, slow_task) = speed_proxy(Duration::from_millis(500), slow_count.clone()).await;
        let (fast, fast_task) = speed_proxy(Duration::from_millis(5), fast_count.clone()).await;
        let public = free_port();
        let mut api = free_port();
        while api == public {
            api = free_port();
        }
        let data =
            std::env::temp_dir().join(format!("lumina-speed-recovery-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&data).unwrap();
        let config = json!({
            "log": { "level": "error" },
            "inbounds": [{ "type": "mixed", "listen": "127.0.0.1", "listen_port": public, "tag": "mixed-in" }],
            "outbounds": [
                { "type": "http", "server": "127.0.0.1", "server_port": primary_port, "tag": "primary" },
                { "type": "http", "server": "127.0.0.1", "server_port": slow, "tag": "slow" },
                { "type": "http", "server": "127.0.0.1", "server_port": fast, "tag": "fast" },
                { "type": "urltest", "outbounds": ["primary", "slow", "fast"], "tag": "group-test",
                  "url": "http://fixture.invalid/generate_204", "interval": "60s" }
            ],
            "route": { "rules": [], "final": "group-test" },
            "experimental": { "clash_api": { "external_controller": format!("127.0.0.1:{api}") } }
        });
        let settings = AppSettings {
            clash_api_port: api,
            custom_core_path: Some(bin.to_string_lossy().into()),
            speed_test_size_mb: 1,
            speed_test_limit: 2,
            speed_test_download_url: "http://fixture.invalid/__down?bytes={bytes}".into(),
            url_test_interval_secs: 15,
            ..Default::default()
        };
        let group = ProxyGroup {
            id: "test".into(),
            auto: crate::models::GroupAutoPolicy {
                pick: GroupPick::Speed,
                ..Default::default()
            },
            ..Default::default()
        };
        let core: SharedCore = Arc::new(Mutex::new(CoreState::default()));
        core.lock().await.health_context = Some(HealthContext {
            groups: Arc::new(Mutex::new(vec![group])),
            graph: Arc::new(Mutex::new(RoutingGraph::default())),
            settings: Arc::new(Mutex::new(settings.clone())),
            manual_benchmark_running: Arc::new(AtomicBool::new(false)),
        });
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
        // Benchmarks are deliberately spaced by 30 seconds and share one
        // process-wide permit with the other real-core integration tests.
        let benchmark_wait = tokio::time::timeout(Duration::from_secs(75), async {
            while slow_count.load(Ordering::Relaxed) == 0 || fast_count.load(Ordering::Relaxed) == 0
            {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await;
        assert!(
            benchmark_wait.is_ok(),
            "both standby paths should be benchmarked: slow={}, fast={}, logs={:?}",
            slow_count.load(Ordering::Relaxed),
            fast_count.load(Ordering::Relaxed),
            core.lock().await.logs
        );
        tokio::time::sleep(Duration::from_secs(3)).await;
        primary.store(1, Ordering::Relaxed);
        tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                if controller.current("group-test").await.as_deref() == Some("fast") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("expected the measured fast standby");
        stop_core(&core, &events, None).await.unwrap();
        for task in [primary_task, slow_task, fast_task] {
            task.abort();
        }
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn xray_prefers_a_measured_fast_healthy_standby() {
        use std::sync::atomic::AtomicUsize;
        let Some(bin) = std::env::var_os("LUMINA_TEST_XRAY") else {
            return;
        };
        let failure = Arc::new(AtomicU8::new(0));
        let (primary, primary_task) = fixture_proxy(failure.clone()).await;
        let slow_count = Arc::new(AtomicUsize::new(0));
        let fast_count = Arc::new(AtomicUsize::new(0));
        let (slow, slow_task) = speed_proxy(Duration::from_millis(500), slow_count.clone()).await;
        let (fast, fast_task) = speed_proxy(Duration::from_millis(5), fast_count.clone()).await;
        let public = free_port();
        let mut api = free_port();
        while api == public {
            api = free_port();
        }
        let folder =
            std::env::temp_dir().join(format!("lumina-xray-speed-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let proxy = |tag, port| json!({ "tag": tag, "protocol": "http", "settings": { "servers": [{ "address": "127.0.0.1", "port": port }] } });
        let config = json!({
            "log": { "loglevel": "error" }, "api": { "tag": "api", "services": ["StatsService"] }, "stats": {},
            "inbounds": [
                { "tag": "api", "listen": "127.0.0.1", "port": api, "protocol": "dokodemo-door", "settings": { "address": "127.0.0.1" } },
                { "tag": "http-in", "listen": "127.0.0.1", "port": public, "protocol": "http", "settings": {} }
            ],
            "outbounds": [proxy("g-id-primary", primary), proxy("g-id-slow", slow), proxy("g-id-fast", fast),
                { "tag": "api", "protocol": "freedom", "settings": {} }, { "tag": "block", "protocol": "blackhole", "settings": {} }],
            "observatory": { "subjectSelector": ["g-id-"], "probeURL": "http://fixture.invalid/generate_204", "probeInterval": "60s", "enableConcurrency": true },
            "routing": { "rules": [ { "type": "field", "inboundTag": ["api"], "outboundTag": "api" },
                { "type": "field", "network": "tcp,udp", "balancerTag": "bal-id" } ],
                "balancers": [{ "tag": "bal-id", "selector": ["g-id-"], "fallbackTag": "block", "strategy": { "type": "leastPing" } }] }
        });
        let settings = AppSettings {
            core_type: crate::models::CoreType::Xray,
            clash_api_port: api,
            custom_xray_path: Some(bin.to_string_lossy().into()),
            speed_test_size_mb: 1,
            speed_test_limit: 2,
            speed_test_download_url: "http://fixture.invalid/__down?bytes={bytes}".into(),
            url_test_interval_secs: 15,
            ..Default::default()
        };
        let group = ProxyGroup {
            id: "id".into(),
            auto: crate::models::GroupAutoPolicy {
                pick: GroupPick::Speed,
                ..Default::default()
            },
            ..Default::default()
        };
        let core: SharedCore = Arc::new(Mutex::new(CoreState::default()));
        core.lock().await.health_context = Some(HealthContext {
            groups: Arc::new(Mutex::new(vec![group])),
            graph: Arc::new(Mutex::new(RoutingGraph::default())),
            settings: Arc::new(Mutex::new(settings.clone())),
            manual_benchmark_running: Arc::new(AtomicBool::new(false)),
        });
        let (events, _) = tokio::sync::broadcast::channel(64);
        start_core(
            &core,
            &events,
            &folder,
            &settings,
            config,
            "fixture".into(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let controller = Control::new_xray(api);
        assert!(controller.change("bal-id", "g-id-primary").await);
        // Benchmarks are deliberately spaced by 30 seconds and share one
        // process-wide permit with the other real-core integration tests.
        let benchmark_wait = tokio::time::timeout(Duration::from_secs(75), async {
            while slow_count.load(Ordering::Relaxed) == 0 || fast_count.load(Ordering::Relaxed) == 0
            {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await;
        assert!(
            benchmark_wait.is_ok(),
            "both standby paths should be benchmarked: slow={}, fast={}, logs={:?}",
            slow_count.load(Ordering::Relaxed),
            fast_count.load(Ordering::Relaxed),
            core.lock().await.logs
        );
        tokio::time::sleep(Duration::from_secs(3)).await;
        failure.store(1, Ordering::Relaxed);
        tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                if controller.current("bal-id").await.as_deref() == Some("g-id-fast") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("expected the measured fast standby");
        stop_core(&core, &events, None).await.unwrap();
        for task in [primary_task, slow_task, fast_task] {
            task.abort();
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn pattcore_prefers_a_measured_fast_healthy_standby() {
        use std::sync::atomic::AtomicUsize;
        let Some(bin) = std::env::var_os("LUMINA_TEST_PATTCORE") else {
            return;
        };
        let failure = Arc::new(AtomicU8::new(0));
        let (primary, primary_task) = fixture_vless(failure.clone(), None).await;
        let slow_count = Arc::new(AtomicUsize::new(0));
        let fast_count = Arc::new(AtomicUsize::new(0));
        let (slow, slow_task) = fixture_vless(
            Arc::new(AtomicU8::new(0)),
            Some((Duration::from_millis(500), slow_count.clone())),
        )
        .await;
        let (fast, fast_task) = fixture_vless(
            Arc::new(AtomicU8::new(0)),
            Some((Duration::from_millis(5), fast_count.clone())),
        )
        .await;
        let public = free_port();
        let mut api = free_port();
        while api == public {
            api = free_port();
        }
        let folder =
            std::env::temp_dir().join(format!("lumina-patt-speed-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let proxy = |tag, port| {
            json!({
                "tag": tag, "protocol": "vless",
                "settings": { "address": "127.0.0.1", "port": port, "id": "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80", "encryption": "none",
                    "vnext": [{ "address": "127.0.0.1", "port": port, "users": [{ "id": "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80", "encryption": "none" }] }] },
                "streamSettings": { "network": "tcp", "security": "none" }
            })
        };
        let config = json!({
            "log": { "loglevel": "error" }, "api": { "tag": "api", "services": ["StatsService"] }, "stats": {},
            "inbounds": [
                { "tag": "api", "listen": "127.0.0.1", "port": api, "protocol": "dokodemo-door", "settings": { "address": "127.0.0.1" } },
                { "tag": "http-in", "listen": "127.0.0.1", "port": public, "protocol": "http", "settings": {} }
            ],
            "outbounds": [proxy("g-id-primary", primary), proxy("g-id-slow", slow), proxy("g-id-fast", fast),
                { "tag": "api", "protocol": "freedom", "settings": {} }, { "tag": "block", "protocol": "blackhole", "settings": {} }],
            "observatory": { "subjectSelector": ["g-id-"], "probeURL": "http://fixture.invalid/generate_204", "probeInterval": "60s", "enableConcurrency": true },
            "routing": { "rules": [ { "type": "field", "inboundTag": ["api"], "outboundTag": "api" },
                { "type": "field", "network": "tcp,udp", "balancerTag": "bal-id" } ],
                "balancers": [{ "tag": "bal-id", "selector": ["g-id-"], "fallbackTag": "block", "strategy": { "type": "leastPing" } }] }
        });
        let settings = AppSettings {
            core_type: crate::models::CoreType::PattCore,
            clash_api_port: api,
            custom_pattcore_path: Some(bin.to_string_lossy().into()),
            speed_test_size_mb: 1,
            speed_test_limit: 2,
            speed_test_download_url: "http://fixture.invalid/__down?bytes={bytes}".into(),
            url_test_interval_secs: 15,
            ..Default::default()
        };
        let group = ProxyGroup {
            id: "id".into(),
            auto: crate::models::GroupAutoPolicy {
                pick: GroupPick::Speed,
                ..Default::default()
            },
            ..Default::default()
        };
        let core: SharedCore = Arc::new(Mutex::new(CoreState::default()));
        core.lock().await.health_context = Some(HealthContext {
            groups: Arc::new(Mutex::new(vec![group])),
            graph: Arc::new(Mutex::new(RoutingGraph::default())),
            settings: Arc::new(Mutex::new(settings.clone())),
            manual_benchmark_running: Arc::new(AtomicBool::new(false)),
        });
        let (events, _) = tokio::sync::broadcast::channel(64);
        start_core(
            &core,
            &events,
            &folder,
            &settings,
            config,
            "fixture".into(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let controller = Control::new_xray(api);
        assert!(controller.change("bal-id", "g-id-primary").await);
        // Benchmarks are deliberately spaced by 30 seconds and share one
        // process-wide permit with the other real-core integration tests.
        let benchmark_wait = tokio::time::timeout(Duration::from_secs(75), async {
            while slow_count.load(Ordering::Relaxed) == 0 || fast_count.load(Ordering::Relaxed) == 0
            {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await;
        assert!(
            benchmark_wait.is_ok(),
            "both standby paths should be benchmarked: slow={}, fast={}, logs={:?}",
            slow_count.load(Ordering::Relaxed),
            fast_count.load(Ordering::Relaxed),
            core.lock().await.logs
        );
        tokio::time::sleep(Duration::from_secs(3)).await;
        failure.store(1, Ordering::Relaxed);
        tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                if controller.current("bal-id").await.as_deref() == Some("g-id-fast") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("expected the measured fast standby");
        stop_core(&core, &events, None).await.unwrap();
        for task in [primary_task, slow_task, fast_task] {
            task.abort();
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn xray_private_probes_and_live_balancer_control_are_isolated() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_XRAY") else {
            return;
        };
        let (good, good_task) = fixture_proxy(Arc::new(AtomicU8::new(0))).await;
        let (bad, bad_task) = fixture_proxy(Arc::new(AtomicU8::new(2))).await;
        let api = free_port();
        let folder =
            std::env::temp_dir().join(format!("lumina-xray-probes-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let mut config = json!({
            "log": { "loglevel": "error" },
            "api": { "tag": "api", "services": ["StatsService"] }, "stats": {},
            "inbounds": [{ "tag": "api", "listen": "127.0.0.1", "port": api,
                "protocol": "dokodemo-door", "settings": { "address": "127.0.0.1" } }],
            "outbounds": [
                { "tag": "g-id-good", "protocol": "http", "settings": { "servers": [{ "address": "127.0.0.1", "port": good }] } },
                { "tag": "g-id-bad", "protocol": "http", "settings": { "servers": [{ "address": "127.0.0.1", "port": bad }] } },
                { "tag": "api", "protocol": "freedom", "settings": {} },
                { "tag": "block", "protocol": "blackhole", "settings": {} }
            ],
            "observatory": { "subjectSelector": ["g-id-"], "probeURL": "http://fixture.invalid/generate_204", "probeInterval": "60s", "enableConcurrency": true },
            "routing": { "rules": [
                { "type": "field", "inboundTag": ["api"], "outboundTag": "api" },
                { "type": "field", "network": "tcp,udp", "balancerTag": "bal-id" }
            ], "balancers": [{ "tag": "bal-id", "selector": ["g-id-"], "fallbackTag": "block", "strategy": { "type": "leastPing" } }] }
        });
        let plan = HealthPlan::attach_xray(&mut config).unwrap().unwrap();
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.tags.len(), 2);
        let path = folder.join("config.json");
        std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        let mut child = tokio::process::Command::new(bin)
            .arg("run")
            .arg("-c")
            .arg(&path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                if TcpStream::connect(("127.0.0.1", plan.port)).await.is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .unwrap();
        let url = Url::parse("http://fixture.invalid/generate_204").unwrap();
        let good_member = plan.tags.iter().position(|tag| tag == "g-id-good").unwrap();
        let bad_member = plan.tags.iter().position(|tag| tag == "g-id-bad").unwrap();
        assert!(probe(plan.port, &plan.password, good_member, &url, false)
            .await
            .is_some());
        assert!(probe(plan.port, &plan.password, bad_member, &url, false)
            .await
            .is_none());
        assert!(probe(plan.port, "wrong-password", good_member, &url, false)
            .await
            .is_none());
        let control = Control::new_xray(api);
        let pid = child.id();
        assert!(control.change("bal-id", "g-id-good").await);
        assert_eq!(
            control.current("bal-id").await.as_deref(),
            Some("g-id-good")
        );
        assert_eq!(child.id(), pid);
        child.kill().await.unwrap();
        child.wait().await.unwrap();
        good_task.abort();
        bad_task.abort();
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn pattcore_recovers_a_vless_failure_without_restarting() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_PATTCORE") else {
            return;
        };
        let failure = Arc::new(AtomicU8::new(0));
        let (primary, primary_task) = fixture_vless(failure.clone(), None).await;
        let (backup, backup_task) = fixture_vless(Arc::new(AtomicU8::new(0)), None).await;
        let public = free_port();
        let mut api = free_port();
        while api == public {
            api = free_port()
        }
        let folder =
            std::env::temp_dir().join(format!("lumina-patt-recovery-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let proxy = |tag, port| {
            json!({
                "tag": tag, "protocol": "vless",
                "settings": { "address": "127.0.0.1", "port": port, "id": "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80", "encryption": "none",
                    "vnext": [{ "address": "127.0.0.1", "port": port, "users": [{ "id": "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80", "encryption": "none" }] }] },
                "streamSettings": { "network": "tcp", "security": "none" }
            })
        };
        let config = json!({
            "log": { "loglevel": "error" }, "api": { "tag": "api", "services": ["StatsService"] }, "stats": {},
            "inbounds": [
                { "tag": "api", "listen": "127.0.0.1", "port": api, "protocol": "dokodemo-door", "settings": { "address": "127.0.0.1" } },
                { "tag": "http-in", "listen": "127.0.0.1", "port": public, "protocol": "http", "settings": {} }
            ],
            "outbounds": [proxy("g-id-primary", primary), proxy("g-id-backup", backup),
                { "tag": "api", "protocol": "freedom", "settings": {} }, { "tag": "block", "protocol": "blackhole", "settings": {} }],
            "observatory": { "subjectSelector": ["g-id-"], "probeURL": "http://fixture.invalid/generate_204", "probeInterval": "60s", "enableConcurrency": true },
            "routing": { "rules": [ { "type": "field", "inboundTag": ["api"], "outboundTag": "api" },
                { "type": "field", "network": "tcp,udp", "balancerTag": "bal-id" } ],
                "balancers": [{ "tag": "bal-id", "selector": ["g-id-"], "fallbackTag": "block", "strategy": { "type": "leastPing" } }] }
        });
        let settings = AppSettings {
            core_type: crate::models::CoreType::PattCore,
            clash_api_port: api,
            custom_pattcore_path: Some(bin.to_string_lossy().into()),
            ..Default::default()
        };
        let core: SharedCore = Arc::new(Mutex::new(CoreState::default()));
        let (events, _) = tokio::sync::broadcast::channel(64);
        start_core(
            &core,
            &events,
            &folder,
            &settings,
            config,
            "fixture".into(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let controller = Control::new_xray(api);
        assert!(controller.change("bal-id", "g-id-primary").await);
        let client = Client::builder()
            .proxy(Proxy::all(format!("http://127.0.0.1:{public}")).unwrap())
            .timeout(Duration::from_millis(350))
            .pool_max_idle_per_host(0)
            .build()
            .unwrap();
        let request = || client.get("http://fixture.invalid/generate_204").send();
        assert_eq!(request().await.unwrap().status().as_u16(), 204);
        let pid = core.lock().await.child.as_ref().unwrap().id();
        crate::core_manager::switch_xray_configured_group(&core, &["bal-id".into()], "backup")
            .await
            .unwrap();
        assert_eq!(
            controller.current("bal-id").await.as_deref(),
            Some("g-id-backup")
        );
        crate::core_manager::switch_xray_configured_group(&core, &["bal-id".into()], "primary")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_secs(3)).await;
        failure.store(1, Ordering::Relaxed);
        let failed_at = Instant::now();
        assert!(request().await.is_err());
        tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                if request()
                    .await
                    .is_ok_and(|response| response.status().as_u16() == 204)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(75)).await;
            }
        })
        .await
        .expect("PattCore should switch to the healthy standby");
        assert_eq!(
            controller.current("bal-id").await.as_deref(),
            Some("g-id-backup")
        );
        assert_eq!(core.lock().await.child.as_ref().unwrap().id(), pid);
        eprintln!(
            "PattCore VLESS silent failure recovered in {} ms",
            failed_at.elapsed().as_millis()
        );
        stop_core(&core, &events, None).await.unwrap();
        primary_task.abort();
        backup_task.abort();
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn xray_recovers_a_silent_failure_without_restarting() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_XRAY") else {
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
        let folder =
            std::env::temp_dir().join(format!("lumina-xray-recovery-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let config = json!({
            "log": { "loglevel": "error" }, "api": { "tag": "api", "services": ["StatsService"] }, "stats": {},
            "inbounds": [
                { "tag": "api", "listen": "127.0.0.1", "port": api, "protocol": "dokodemo-door", "settings": { "address": "127.0.0.1" } },
                { "tag": "http-in", "listen": "127.0.0.1", "port": public, "protocol": "http", "settings": {} }
            ],
            "outbounds": [
                { "tag": "g-id-primary", "protocol": "http", "settings": { "servers": [{ "address": "127.0.0.1", "port": primary }] } },
                { "tag": "g-id-backup", "protocol": "http", "settings": { "servers": [{ "address": "127.0.0.1", "port": backup }] } },
                { "tag": "api", "protocol": "freedom", "settings": {} },
                { "tag": "block", "protocol": "blackhole", "settings": {} }
            ],
            "observatory": { "subjectSelector": ["g-id-"], "probeURL": "http://fixture.invalid/generate_204", "probeInterval": "60s", "enableConcurrency": true },
            "routing": { "rules": [
                { "type": "field", "inboundTag": ["api"], "outboundTag": "api" },
                { "type": "field", "network": "tcp,udp", "balancerTag": "bal-id" }
            ], "balancers": [{ "tag": "bal-id", "selector": ["g-id-"], "fallbackTag": "block", "strategy": { "type": "leastPing" } }] }
        });
        let settings = AppSettings {
            core_type: crate::models::CoreType::Xray,
            clash_api_port: api,
            custom_xray_path: Some(bin.to_string_lossy().into()),
            ..Default::default()
        };
        let core: SharedCore = Arc::new(Mutex::new(CoreState::default()));
        let (events, _) = tokio::sync::broadcast::channel(64);
        start_core(
            &core,
            &events,
            &folder,
            &settings,
            config,
            "fixture".into(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let controller = Control::new_xray(api);
        assert!(controller.change("bal-id", "g-id-primary").await);
        let pid = core.lock().await.child.as_ref().unwrap().id();
        crate::core_manager::switch_xray_configured_group(&core, &["bal-id".into()], "backup")
            .await
            .unwrap();
        assert_eq!(
            controller.current("bal-id").await.as_deref(),
            Some("g-id-backup")
        );
        assert_eq!(core.lock().await.child.as_ref().unwrap().id(), pid);
        crate::core_manager::switch_xray_configured_group(&core, &["bal-id".into()], "primary")
            .await
            .unwrap();
        let client = Client::builder()
            .proxy(Proxy::all(format!("http://127.0.0.1:{public}")).unwrap())
            .timeout(Duration::from_millis(350))
            .pool_max_idle_per_host(0)
            .build()
            .unwrap();
        let request = || client.get("http://fixture.invalid/generate_204").send();
        assert_eq!(request().await.unwrap().status().as_u16(), 204);
        let pid = core.lock().await.child.as_ref().unwrap().id();
        tokio::time::sleep(Duration::from_secs(3)).await;
        failure.store(1, Ordering::Relaxed);
        let failed_at = Instant::now();
        assert!(request().await.is_err());
        tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                if request()
                    .await
                    .is_ok_and(|response| response.status().as_u16() == 204)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(75)).await;
            }
        })
        .await
        .expect("Xray should switch to the healthy standby");
        assert_eq!(
            controller.current("bal-id").await.as_deref(),
            Some("g-id-backup")
        );
        assert_eq!(core.lock().await.child.as_ref().unwrap().id(), pid);
        eprintln!(
            "Xray silent failure recovered in {} ms",
            failed_at.elapsed().as_millis()
        );
        stop_core(&core, &events, None).await.unwrap();
        primary_task.abort();
        backup_task.abort();
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn sing_box_speed_probe_traverses_the_fixed_exit() {
        use std::sync::atomic::AtomicBool;
        let Some(bin) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            return;
        };
        let exit_listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let exit_port = exit_listener.local_addr().unwrap().port();
        let exit_task = tokio::spawn(async move {
            while let Ok((mut socket, _)) = exit_listener.accept().await {
                tokio::spawn(async move {
                    for _ in 0..2 {
                        let mut header = Vec::new();
                        while let Ok(byte) = socket.read_u8().await {
                            header.push(byte);
                            if header.ends_with(b"\r\n\r\n") || header.len() > 8192 {
                                break;
                            }
                        }
                        if !header.starts_with(b"CONNECT ") {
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
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 1024\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    let _ = socket.write_all(&vec![1; 1024]).await;
                });
            }
        });
        let stalled = Arc::new(AtomicBool::new(false));
        let (entry_port, entry_task) = fixture_forwarder(exit_port, stalled.clone()).await;
        let mut config = json!({
            "log": { "level": "error" }, "inbounds": [],
            "outbounds": [
                { "type": "http", "server": "127.0.0.1", "server_port": entry_port, "tag": "entry-server" },
                { "type": "urltest", "outbounds": ["entry-server"], "tag": "entry", "url": "http://fixture.invalid/generate_204" },
                { "type": "http", "server": "127.0.0.1", "server_port": exit_port, "tag": "exit", "detour": "entry" }
            ],
            "route": { "rules": [], "final": "exit" }
        });
        let plan = HealthPlan::attach(&mut config).unwrap().unwrap();
        let group = plan
            .groups
            .iter()
            .find(|group| group.tag == "entry")
            .unwrap();
        assert!(group.full_path_known);
        let member = group.members[0];
        let folder =
            std::env::temp_dir().join(format!("lumina-path-speed-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("config.json");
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
                if TcpStream::connect(("127.0.0.1", plan.port)).await.is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .unwrap();
        let mut policy = speed_policy(GroupPick::Speed);
        policy.timeout = Duration::from_millis(700);
        assert!(benchmark(plan.port, &plan.password, member, &policy)
            .await
            .is_some());
        stalled.store(true, Ordering::Relaxed);
        assert!(benchmark(plan.port, &plan.password, member, &policy)
            .await
            .is_none());
        child.kill().await.unwrap();
        child.wait().await.unwrap();
        exit_task.abort();
        entry_task.abort();
        std::fs::remove_dir_all(folder).unwrap();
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
        tokio::time::timeout(Duration::from_secs(25), async {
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
        tokio::time::timeout(Duration::from_secs(25), async {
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
        tokio::time::timeout(Duration::from_secs(25), async {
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

    #[tokio::test]
    async fn sing_box_auto_switches_to_fastest_healthy_server() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            return;
        };
        let slow_mode = Arc::new(AtomicU8::new(3)); // 80ms delay + 204
        let fast_mode = Arc::new(AtomicU8::new(0)); // immediate 204
        let (slow_port, slow_task) = fixture_proxy(slow_mode).await;
        let (fast_port, fast_task) = fixture_proxy(fast_mode).await;
        let public = free_port();
        let mut api = free_port();
        while api == public {
            api = free_port();
        }
        let data = std::env::temp_dir().join(format!("lumina-auto-best-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&data).unwrap();
        let config = json!({
            "log": { "level": "error" },
            "inbounds": [{ "type": "mixed", "listen": "127.0.0.1", "listen_port": public, "tag": "mixed-in" }],
            "outbounds": [
                { "type": "http", "server": "127.0.0.1", "server_port": slow_port, "tag": "node-slow" },
                { "type": "http", "server": "127.0.0.1", "server_port": fast_port, "tag": "node-fast" },
                { "type": "selector", "outbounds": ["auto", "node-slow", "node-fast"], "tag": "proxy", "default": "auto" },
                { "type": "urltest", "outbounds": ["node-slow", "node-fast"], "tag": "auto",
                  "url": "http://fixture.invalid/generate_204", "interval": "60s", "tolerance": 20 }
            ],
            "route": { "rules": [], "final": "proxy" },
            "experimental": { "clash_api": { "external_controller": format!("127.0.0.1:{api}") } }
        });
        let settings = AppSettings {
            clash_api_port: api,
            custom_core_path: Some(bin.to_string_lossy().into()),
            url_test_tolerance_ms: 20,
            ..Default::default()
        };
        let core: SharedCore = Arc::new(Mutex::new(CoreState::default()));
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
        let control = Control::new(api, core.lock().await.clash_secret.clone().unwrap());
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                if control.current("auto").await.as_deref() == Some("node-fast") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("auto should switch from healthy slow node to fastest node");
        stop_core(&core, &events, None).await.unwrap();
        slow_task.abort();
        fast_task.abort();
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn xray_auto_balancer_switches_to_fastest_healthy_server() {
        let Some(bin) = std::env::var_os("LUMINA_TEST_XRAY") else {
            return;
        };
        let slow_mode = Arc::new(AtomicU8::new(3)); // 80ms delay + 204
        let fast_mode = Arc::new(AtomicU8::new(0)); // immediate 204
        let (slow_port, slow_task) = fixture_proxy(slow_mode).await;
        let (fast_port, fast_task) = fixture_proxy(fast_mode).await;
        let public = free_port();
        let mut api = free_port();
        while api == public {
            api = free_port();
        }
        let folder =
            std::env::temp_dir().join(format!("lumina-xray-auto-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let config = json!({
            "log": { "loglevel": "error" }, "api": { "tag": "api", "services": ["StatsService"] }, "stats": {},
            "inbounds": [
                { "tag": "api", "listen": "127.0.0.1", "port": api, "protocol": "dokodemo-door", "settings": { "address": "127.0.0.1" } },
                { "tag": "http-in", "listen": "127.0.0.1", "port": public, "protocol": "http", "settings": {} }
            ],
            "outbounds": [
                { "tag": "g-auto-slow", "protocol": "http", "settings": { "servers": [{ "address": "127.0.0.1", "port": slow_port }] } },
                { "tag": "g-auto-fast", "protocol": "http", "settings": { "servers": [{ "address": "127.0.0.1", "port": fast_port }] } },
                { "tag": "api", "protocol": "freedom", "settings": {} },
                { "tag": "block", "protocol": "blackhole", "settings": {} }
            ],
            "observatory": { "subjectSelector": ["lumina-unused-observatory-"], "probeURL": "http://fixture.invalid/generate_204", "probeInterval": "60s", "enableConcurrency": true },
            "routing": {
                "rules": [
                    { "type": "field", "inboundTag": ["api"], "outboundTag": "api" },
                    { "type": "field", "network": "tcp,udp", "balancerTag": "bal-auto" }
                ],
                "balancers": [{ "tag": "bal-auto", "selector": ["g-auto-"], "fallbackTag": "block", "strategy": { "type": "leastPing" } }]
            }
        });
        let settings = AppSettings {
            core_type: crate::models::CoreType::Xray,
            clash_api_port: api,
            custom_xray_path: Some(bin.to_string_lossy().into()),
            url_test_tolerance_ms: 20,
            ..Default::default()
        };
        let core: SharedCore = Arc::new(Mutex::new(CoreState::default()));
        let (events, _) = tokio::sync::broadcast::channel(64);
        start_core(
            &core,
            &events,
            &folder,
            &settings,
            config,
            "fixture".into(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let control = Control::new_xray(api);
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                if control.current("bal-auto").await.as_deref() == Some("g-auto-fast") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("xray bal-auto should pick the fastest healthy server");
        stop_core(&core, &events, None).await.unwrap();
        slow_task.abort();
        fast_task.abort();
        std::fs::remove_dir_all(folder).unwrap();
    }
}
