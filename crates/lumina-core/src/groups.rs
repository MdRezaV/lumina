use std::collections::{HashMap, HashSet};

use rand::seq::SliceRandom;
use sha2::{Digest, Sha256};

use crate::config_gen::node_tag;
use crate::models::{
    GroupCandidate, GroupKind, GroupPick, GroupPlan, GroupServerView, GroupView, Profile,
    ProxyGroup, ProxyNode, ServerRef,
};

/// Stable identity of a server. Subscription refreshes hand out new node ids
/// every time, but the fingerprint of a server stays the same, so a group
/// keeps its server across updates.
pub fn node_fingerprint(node: &ProxyNode) -> String {
    let mut hasher = Sha256::new();
    for field in [
        node.protocol.as_str(),
        node.server.as_str(),
        &node.port.to_string(),
        node.uuid_or_password.as_str(),
        node.transport.network.as_str(),
        node.transport.path.as_deref().unwrap_or(""),
        node.transport.host.as_deref().unwrap_or(""),
        node.transport.service_name.as_deref().unwrap_or(""),
        if node.tls.enabled { "1" } else { "0" },
        node.tls.server_name.as_deref().unwrap_or(""),
        node.tls.reality_public_key.as_deref().unwrap_or(""),
        node.tls.reality_short_id.as_deref().unwrap_or(""),
        node.flow.as_deref().unwrap_or(""),
        node.method.as_deref().unwrap_or(""),
        node.obfs.as_deref().unwrap_or(""),
    ] {
        hasher.update(field.as_bytes());
        hasher.update(b"|");
    }
    hex::encode(&hasher.finalize()[..16])
}

fn cmp_name_ci(a: &str, b: &str) -> std::cmp::Ordering {
    for (ca, cb) in a
        .chars()
        .flat_map(char::to_lowercase)
        .zip(b.chars().flat_map(char::to_lowercase))
    {
        match ca.cmp(&cb) {
            std::cmp::Ordering::Equal => continue,
            non_eq => return non_eq,
        }
    }
    a.chars().count().cmp(&b.chars().count())
}

fn norm_speed(v: Option<f64>) -> f64 {
    match v {
        Some(x) if x.is_finite() && x > 0.0 => x,
        _ => 0.0,
    }
}

/// Tag of the outbound that carries a group inside the core configuration.
pub fn group_tag(group_id: &str) -> String {
    format!("group-{group_id}")
}

/// Every node of every profile, indexed by profile id and fingerprint.
pub fn fingerprint_index(profiles: &[Profile]) -> HashMap<String, HashMap<String, ProxyNode>> {
    let mut index: HashMap<String, HashMap<String, ProxyNode>> = HashMap::new();
    for profile in profiles {
        let mut by_fingerprint = HashMap::new();
        for node in &profile.nodes {
            by_fingerprint.insert(node_fingerprint(node), node.clone());
        }
        index.insert(profile.id.clone(), by_fingerprint);
    }
    index
}

/// The servers of a group: the ones of the subscriptions it follows.
fn followed_servers(group: &ProxyGroup, profiles: &[Profile]) -> Vec<(ServerRef, ProxyNode)> {
    let profile_ids: HashSet<&str> = group.profile_ids.iter().map(String::as_str).collect();
    let mut seen: HashSet<ServerRef> = HashSet::new();
    let mut servers: Vec<(ServerRef, ProxyNode)> = Vec::new();
    for profile in profiles {
        if !profile_ids.contains(profile.id.as_str()) {
            continue;
        }
        for node in &profile.nodes {
            let server_ref = ServerRef {
                profile_id: profile.id.clone(),
                fingerprint: node_fingerprint(node),
            };
            if seen.insert(server_ref.clone()) {
                servers.push((server_ref, node.clone()));
            }
        }
    }
    // Fastest first, the servers that never answered last.
    servers.sort_by(|(_, a), (_, b)| {
        a.latency_ms
            .unwrap_or(u32::MAX)
            .cmp(&b.latency_ms.unwrap_or(u32::MAX))
            .then_with(|| cmp_name_ci(&a.name, &b.name))
    });
    servers
}

/// The servers that carry the traffic, once the policy has had its say.
pub fn group_kept_servers(
    group: &ProxyGroup,
    servers: &[(ServerRef, ProxyNode)],
) -> Vec<(ServerRef, ProxyNode)> {
    if !group.auto.enabled {
        return servers.to_vec();
    }
    // Nothing was measured yet: keep everything until the first test run.
    if !servers.iter().any(|(_, node)| node.latency_ms.is_some()) {
        return servers.to_vec();
    }
    let cap = group.auto.max_latency_ms;
    let mut kept: Vec<(ServerRef, ProxyNode)> = servers
        .iter()
        .filter(|(_, node)| {
            node.latency_ms
                .map(|ms| cap == 0 || ms <= cap)
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    kept = rank_servers(group, &kept);
    if group.auto.max_members > 0 && kept.len() > group.auto.max_members as usize {
        kept.truncate(group.auto.max_members as usize);
    }
    kept
}

/// The servers of a group and the ones that carry the traffic.
pub struct GroupServers {
    pub all: Vec<(ServerRef, ProxyNode)>,
    pub kept: Vec<(ServerRef, ProxyNode)>,
}

pub fn group_servers(group: &ProxyGroup, profiles: &[Profile]) -> GroupServers {
    let all = followed_servers(group, profiles);
    let kept = group_kept_servers(group, &all);
    GroupServers { all, kept }
}

/// The servers a test run measures. A group can measure a part of its
/// servers only; they are drawn at random when the group says so, so the
/// same servers are not always the ones that get measured.
pub fn pick_test_servers(
    servers: &[(ServerRef, ProxyNode)],
    limit: u32,
    random: bool,
) -> (Vec<(ServerRef, ProxyNode)>, usize) {
    let total = servers.len();
    let limit = limit as usize;
    if limit == 0 || total <= limit {
        return (servers.to_vec(), total);
    }
    let mut picked = servers.to_vec();
    if random {
        picked.shuffle(&mut rand::thread_rng());
    }
    picked.truncate(limit);
    (picked, total)
}

/// The servers of a group, best first: the rule of the group decides whether
/// that is the fastest answer or the fastest download.
pub fn rank_servers(
    group: &ProxyGroup,
    servers: &[(ServerRef, ProxyNode)],
) -> Vec<(ServerRef, ProxyNode)> {
    let mut ranked = servers.to_vec();
    match group.auto.pick {
        GroupPick::Latency => ranked.sort_by(|(_, a), (_, b)| {
            a.latency_ms
                .unwrap_or(u32::MAX)
                .cmp(&b.latency_ms.unwrap_or(u32::MAX))
                .then_with(|| cmp_name_ci(&a.name, &b.name))
        }),
        GroupPick::Speed => ranked.sort_by(|(_, a), (_, b)| {
            norm_speed(b.speed_mbps)
                .total_cmp(&norm_speed(a.speed_mbps))
                .then_with(|| {
                    a.latency_ms
                        .unwrap_or(u32::MAX)
                        .cmp(&b.latency_ms.unwrap_or(u32::MAX))
                })
                .then_with(|| cmp_name_ci(&a.name, &b.name))
        }),
        GroupPick::UploadSpeed => ranked.sort_by(|(_, a), (_, b)| {
            norm_speed(b.upload_mbps)
                .total_cmp(&norm_speed(a.upload_mbps))
                .then_with(|| {
                    a.latency_ms
                        .unwrap_or(u32::MAX)
                        .cmp(&b.latency_ms.unwrap_or(u32::MAX))
                })
                .then_with(|| cmp_name_ci(&a.name, &b.name))
        }),
    }
    ranked
}

/// The best-ranked server in a group, preferring `kept` servers and falling
/// back to responsive or all servers when `kept` is empty.
pub fn best_group_server(group: &ProxyGroup, servers: &GroupServers) -> Option<ServerRef> {
    if !servers.kept.is_empty() {
        return rank_servers(group, &servers.kept)
            .into_iter()
            .next()
            .map(|(r, _)| r);
    }
    if servers.all.is_empty() {
        return None;
    }
    let responsive: Vec<(ServerRef, ProxyNode)> = servers
        .all
        .iter()
        .filter(|(_, n)| {
            n.latency_ms.is_some() || n.speed_mbps.is_some() || n.upload_mbps.is_some()
        })
        .cloned()
        .collect();
    let fallback = if responsive.is_empty() {
        &servers.all
    } else {
        &responsive
    };
    rank_servers(group, fallback)
        .into_iter()
        .next()
        .map(|(r, _)| r)
}

/// The server a group points at.
pub fn group_chosen_node(
    group: &ProxyGroup,
    servers: &[(ServerRef, ProxyNode)],
) -> Option<ProxyNode> {
    if group.manual_override {
        if let Some(fp) = group.active_fingerprint.as_ref() {
            if let Some((_, node)) = servers.iter().find(|(r, _)| &r.fingerprint == fp) {
                return Some(node.clone());
            }
        }
    }
    let kept = group_kept_servers(group, servers);
    let (candidates, already_ranked) = if kept.is_empty() && !servers.is_empty() {
        let responsive: Vec<(ServerRef, ProxyNode)> = servers
            .iter()
            .filter(|(_, n)| n.latency_ms.is_some())
            .cloned()
            .collect();
        let fallback = if responsive.is_empty() {
            servers.to_vec()
        } else {
            responsive
        };
        (rank_servers(group, &fallback), true)
    } else {
        (
            kept,
            group.auto.enabled && servers.iter().any(|(_, n)| n.latency_ms.is_some()),
        )
    };
    let current = group
        .active_fingerprint
        .as_ref()
        .and_then(|fp| candidates.iter().find(|(r, _)| &r.fingerprint == fp))
        .map(|(_, node)| node.clone());
    let ranked = if already_ranked {
        candidates
    } else {
        rank_servers(group, &candidates)
    };
    match group.kind {
        // The user decides.
        GroupKind::Select => current.or_else(|| ranked.first().map(|(_, n)| n.clone())),
        // The best server wins, every time.
        GroupKind::UrlTest => ranked.first().map(|(_, n)| n.clone()),
        // The current server stays as long as it works, then the next one.
        GroupKind::Fallback => current.or_else(|| ranked.first().map(|(_, n)| n.clone())),
    }
}

/// The groups with their servers, ready to be turned into core outbounds.
pub fn build_group_plans(groups: &[ProxyGroup], profiles: &[Profile]) -> Vec<GroupPlan> {
    let mut plans = Vec::new();
    for group in groups {
        if !group.enabled {
            continue;
        }
        let servers = group_servers(group, profiles);
        // Every server of the subscriptions stays in the group: a test run
        // only decides which one carries the traffic, so the running
        // configuration never has to change.
        let default_tag = group_chosen_node(group, &servers.all);
        let members: Vec<ProxyNode> = servers.all.into_iter().map(|(_, node)| node).collect();
        if members.is_empty() {
            continue;
        }
        let default_tag = default_tag
            .map(|node| node_tag(&node))
            .or_else(|| members.first().map(node_tag));
        plans.push(GroupPlan {
            id: group.id.clone(),
            name: group.name.clone(),
            kind: group.kind.clone(),
            members,
            default_tag,
            managed: group.auto.enabled || group.manual_override,
        });
    }
    plans
}

/// The server a group starts on: the one it points at.
pub fn group_primary_node(members: &[ProxyNode], group: &ProxyGroup) -> Option<ProxyNode> {
    let servers: Vec<(ServerRef, ProxyNode)> = members
        .iter()
        .map(|node| {
            (
                ServerRef {
                    profile_id: String::new(),
                    fingerprint: node_fingerprint(node),
                },
                node.clone(),
            )
        })
        .collect();
    group_chosen_node(group, &servers)
}

/// A server of a group, seen right after a test run.
#[derive(Debug, Clone)]
pub struct PolicyNode {
    pub server: ServerRef,
    pub healthy: bool,
    pub latency_ms: Option<u32>,
}

/// What a policy run does with the servers of a group.
#[derive(Debug, Clone, Default)]
pub struct PolicyPlan {
    /// The healthy servers under the latency cap, fastest first.
    pub keep: Vec<ServerRef>,
    /// The servers that did not answer.
    pub failed: Vec<ServerRef>,
    /// False when nothing answered at all: the network is probably down and
    /// the group must be left alone.
    pub sane: bool,
}

/// Decides which servers of a group stay in it after a test run.
pub fn plan_group(nodes: &[PolicyNode], max_latency_ms: u32, max_members: u32) -> PolicyPlan {
    let sane = nodes.iter().any(|n| n.healthy);
    let failed = if sane {
        nodes
            .iter()
            .filter(|n| !n.healthy)
            .map(|n| n.server.clone())
            .collect()
    } else {
        Vec::new()
    };

    let mut healthy: Vec<&PolicyNode> = nodes
        .iter()
        .filter(|n| n.healthy)
        .filter(|n| n.healthy && n.latency_ms.is_some())
        .filter(|n| max_latency_ms == 0 || n.latency_ms.unwrap_or(u32::MAX) <= max_latency_ms)
        .collect();
    healthy.sort_by(|a, b| {
        a.latency_ms
            .unwrap_or(u32::MAX)
            .cmp(&b.latency_ms.unwrap_or(u32::MAX))
    });

    let mut keep: Vec<ServerRef> = healthy.into_iter().map(|n| n.server.clone()).collect();
    if max_members > 0 && keep.len() > max_members as usize {
        keep.truncate(max_members as usize);
    }

    PolicyPlan { keep, failed, sane }
}

/// The groups as the UI sees them, with every server resolved.
pub fn build_group_views(
    groups: &[ProxyGroup],
    profiles: &[Profile],
    running: &HashSet<String>,
    active_group_id: Option<&str>,
) -> Vec<GroupView> {
    let profile_names: HashMap<&str, &str> = profiles
        .iter()
        .map(|p| (p.id.as_str(), p.name.as_str()))
        .collect();

    groups
        .iter()
        .map(|group| {
            let servers = group_servers(group, profiles);
            let kept: HashSet<&ServerRef> = servers.kept.iter().map(|(r, _)| r).collect();
            let ranked_all = rank_servers(group, &servers.all);

            let group_servers: Vec<GroupServerView> = ranked_all
                .iter()
                .map(|(server_ref, node)| GroupServerView {
                    profile_id: server_ref.profile_id.clone(),
                    profile_name: profile_names
                        .get(server_ref.profile_id.as_str())
                        .copied()
                        .unwrap_or("Unknown profile")
                        .to_string(),
                    node_id: node.id.clone(),
                    fingerprint: server_ref.fingerprint.clone(),
                    name: node.name.clone(),
                    server: node.server.clone(),
                    port: node.port,
                    protocol: node.protocol.clone(),
                    latency_ms: node.latency_ms,
                    speed_mbps: node.speed_mbps,
                    upload_mbps: node.upload_mbps,
                    country_code: node.country_code.clone(),
                    last_error: node.last_error.clone(),
                    in_group: kept.contains(server_ref),
                    active: group
                        .active_fingerprint
                        .as_ref()
                        .map(|fp| fp == &server_ref.fingerprint)
                        .unwrap_or(false),
                })
                .collect();

            GroupView {
                group: group.clone(),
                servers: group_servers,
                running: running.contains(&group.id),
                is_active: active_group_id == Some(group.id.as_str()),
                needs_reconnect: false,
            }
        })
        .collect()
}

/// The servers of the subscriptions, ready to be picked.
pub fn list_candidates(
    profiles: &[Profile],
    query: Option<&str>,
    profile_id: Option<&str>,
    limit: usize,
) -> Vec<GroupCandidate> {
    let needle = query.unwrap_or("").trim().to_lowercase();
    let mut candidates = Vec::new();
    for profile in profiles {
        if let Some(filter) = profile_id {
            if !filter.is_empty() && profile.id != filter {
                continue;
            }
        }
        for node in &profile.nodes {
            if !needle.is_empty()
                && !node.name.to_lowercase().contains(&needle)
                && !node.server.to_lowercase().contains(&needle)
                && !node.protocol.as_str().contains(&needle)
            {
                continue;
            }
            candidates.push(GroupCandidate {
                profile_id: profile.id.clone(),
                profile_name: profile.name.clone(),
                fingerprint: node_fingerprint(node),
                node_id: node.id.clone(),
                name: node.name.clone(),
                server: node.server.clone(),
                port: node.port,
                protocol: node.protocol.clone(),
                country_code: node.country_code.clone(),
                latency_ms: node.latency_ms,
            });
        }
    }
    candidates.sort_by_key(|a| a.name.to_lowercase());
    candidates.truncate(limit);
    candidates
}

/// The tag of a server inside the core configuration.
pub fn server_tag(node: &ProxyNode) -> String {
    node_tag(node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        GroupAutoPolicy, GroupPick, ProxyProtocol, TlsSettings, TransportSettings,
    };

    fn node(id: &str, server: &str, port: u16) -> ProxyNode {
        ProxyNode {
            id: id.into(),
            name: format!("node {id}"),
            protocol: ProxyProtocol::Vless,
            server: server.into(),
            port,
            uuid_or_password: format!("uuid-{id}"),
            method: None,
            flow: None,
            obfs: None,
            obfs_password: None,
            congestion_control: None,
            transport: TransportSettings {
                network: "tcp".into(),
                ..Default::default()
            },
            tls: TlsSettings::default(),
            raw_uri: String::new(),
            latency_ms: None,
            speed_mbps: None,
            upload_mbps: None,
            last_error: None,
            country_code: None,
        }
    }

    fn profile(id: &str, nodes: Vec<ProxyNode>) -> Profile {
        Profile {
            id: id.into(),
            name: format!("profile {id}"),
            url: None,
            nodes,
            active_node_id: None,
            subscription_info: None,
            last_updated: "2026-12-04T00:00:00Z".into(),
            auto_update_hours: 0,
        }
    }

    fn group(profiles: Vec<&str>) -> ProxyGroup {
        ProxyGroup {
            id: "g1".into(),
            name: "Group".into(),
            profile_ids: profiles.into_iter().map(String::from).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn fingerprint_survives_a_new_node_id() {
        let a = node("id-1", "1.2.3.4", 443);
        let mut b = node("id-2", "1.2.3.4", 443);
        b.uuid_or_password = a.uuid_or_password.clone();
        assert_eq!(node_fingerprint(&a), node_fingerprint(&b));
    }

    #[test]
    fn a_group_takes_its_servers_from_the_subscriptions_it_follows() {
        let profiles = vec![
            profile("p1", vec![node("n1", "1.2.3.4", 443)]),
            profile("p2", vec![node("n2", "5.6.7.8", 443)]),
        ];
        let servers = group_servers(&group(vec!["p2"]), &profiles);
        assert_eq!(servers.all.len(), 1);
        assert_eq!(servers.all[0].1.id, "n2");
    }

    #[test]
    fn the_policy_drops_the_slow_and_the_dead_servers() {
        let mut fast = node("n1", "1.2.3.4", 443);
        fast.latency_ms = Some(80);
        let mut slow = node("n2", "5.6.7.8", 443);
        slow.latency_ms = Some(2000);
        let dead = node("n3", "9.9.9.9", 443);
        let profiles = vec![profile("p1", vec![fast, slow, dead])];

        let mut g = group(vec!["p1"]);
        g.auto.enabled = true;
        g.auto.max_latency_ms = 800;

        let servers = group_servers(&g, &profiles);
        assert_eq!(servers.all.len(), 3);
        assert_eq!(servers.kept.len(), 1);
        assert_eq!(servers.kept[0].1.id, "n1");
    }

    #[test]
    fn a_group_without_measurements_keeps_everything() {
        let profiles = vec![profile("p1", vec![node("n1", "1.2.3.4", 443)])];
        let mut g = group(vec!["p1"]);
        g.auto.enabled = true;
        let servers = group_servers(&g, &profiles);
        assert_eq!(servers.kept.len(), 1);
    }

    #[test]
    fn plan_keeps_the_fastest_healthy_servers() {
        let servers: Vec<ServerRef> = ["a", "b", "c"]
            .iter()
            .map(|id| ServerRef {
                profile_id: "p1".into(),
                fingerprint: id.to_string(),
            })
            .collect();
        let nodes = vec![
            PolicyNode {
                server: servers[0].clone(),
                healthy: true,
                latency_ms: Some(300),
            },
            PolicyNode {
                server: servers[1].clone(),
                healthy: true,
                latency_ms: Some(120),
            },
            PolicyNode {
                server: servers[2].clone(),
                healthy: false,
                latency_ms: None,
            },
        ];

        let plan = plan_group(&nodes, 800, 0);
        assert!(plan.sane);
        assert_eq!(plan.keep.len(), 2);
        assert_eq!(plan.keep[0], servers[1]);
        assert_eq!(plan.failed, vec![servers[2].clone()]);
    }

    #[test]
    fn plan_keeps_everything_when_nothing_answered() {
        let server = ServerRef {
            profile_id: "p1".into(),
            fingerprint: "a".into(),
        };
        let nodes = vec![PolicyNode {
            server,
            healthy: false,
            latency_ms: None,
        }];
        let plan = plan_group(&nodes, 800, 0);
        assert!(!plan.sane);
        assert!(plan.failed.is_empty());
        assert!(plan.keep.is_empty());
    }

    fn group_with(kind: GroupKind, pick: GroupPick) -> ProxyGroup {
        ProxyGroup {
            id: "g1".into(),
            name: "Group".into(),
            kind,
            profile_ids: vec!["p1".into()],
            auto: GroupAutoPolicy {
                enabled: true,
                pick,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn node_with(id: &str, latency: Option<u32>, speed: Option<f64>) -> ProxyNode {
        let mut node = node(id, "1.2.3.4", 443);
        node.latency_ms = latency;
        node.speed_mbps = speed;
        node
    }

    #[test]
    fn a_group_keeps_every_server_of_its_subscriptions() {
        let profiles = vec![profile(
            "p1",
            vec![node("n1", "1.2.3.4", 443), node("n2", "5.6.7.8", 443)],
        )];
        let group = group_with(GroupKind::UrlTest, GroupPick::Latency);
        let plans = build_group_plans(std::slice::from_ref(&group), &profiles);
        assert_eq!(plans[0].members.len(), 2);
    }

    #[test]
    fn the_fastest_answer_wins() {
        let group = group_with(GroupKind::UrlTest, GroupPick::Latency);
        let servers = vec![
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "a".into(),
                },
                node_with("n1", Some(300), None),
            ),
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "b".into(),
                },
                node_with("n2", Some(120), None),
            ),
        ];
        let chosen = group_chosen_node(&group, &servers).unwrap();
        assert_eq!(chosen.id, "n2");
    }

    #[test]
    fn the_fastest_download_wins() {
        let group = group_with(GroupKind::UrlTest, GroupPick::Speed);
        let servers = vec![
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "a".into(),
                },
                node_with("n1", Some(120), Some(5.0)),
            ),
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "b".into(),
                },
                node_with("n2", Some(300), Some(50.0)),
            ),
        ];
        let chosen = group_chosen_node(&group, &servers).unwrap();
        assert_eq!(chosen.id, "n2");
    }

    #[test]
    fn a_fallback_keeps_the_server_that_works() {
        let mut group = group_with(GroupKind::Fallback, GroupPick::Speed);
        group.active_fingerprint = Some("a".into());
        let servers = vec![
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "a".into(),
                },
                node_with("n1", Some(120), Some(5.0)),
            ),
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "b".into(),
                },
                node_with("n2", Some(60), Some(50.0)),
            ),
        ];
        // The current server still works: it stays.
        let chosen = group_chosen_node(&group, &servers).unwrap();
        assert_eq!(chosen.id, "n1");

        // It stops working: the next one takes over.
        let broken = vec![
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "a".into(),
                },
                node_with("n1", None, None),
            ),
            servers[1].clone(),
        ];
        let chosen = group_chosen_node(&group, &broken).unwrap();
        assert_eq!(chosen.id, "n2");
    }

    #[test]
    fn an_auto_group_jumps_to_the_best_server() {
        let mut group = group_with(GroupKind::UrlTest, GroupPick::Speed);
        group.active_fingerprint = Some("a".into());
        let servers = vec![
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "a".into(),
                },
                node_with("n1", Some(120), Some(5.0)),
            ),
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "b".into(),
                },
                node_with("n2", Some(60), Some(50.0)),
            ),
        ];
        let chosen = group_chosen_node(&group, &servers).unwrap();
        assert_eq!(chosen.id, "n2");
    }

    fn many_servers(count: usize) -> Vec<(ServerRef, ProxyNode)> {
        (0..count)
            .map(|i| {
                (
                    ServerRef {
                        profile_id: "p1".into(),
                        fingerprint: format!("f{i}"),
                    },
                    node(&format!("n{i}"), "10.0.0.1", 443),
                )
            })
            .collect()
    }

    #[test]
    fn every_server_is_measured_when_there_is_no_limit() {
        let servers = many_servers(18);
        let (picked, total) = pick_test_servers(&servers, 0, false);
        assert_eq!(picked.len(), 18);
        assert_eq!(total, 18);
    }

    #[test]
    fn the_first_servers_are_measured_when_the_pick_is_not_random() {
        let servers = many_servers(18);
        let (picked, total) = pick_test_servers(&servers, 5, false);
        assert_eq!(total, 18);
        assert_eq!(picked.len(), 5);
        let ids: Vec<&str> = picked.iter().map(|(_, n)| n.id.as_str()).collect();
        assert_eq!(ids, vec!["n0", "n1", "n2", "n3", "n4"]);
    }

    #[test]
    fn a_random_pick_draws_other_servers() {
        let servers = many_servers(40);
        let mut drawn: Vec<Vec<String>> = Vec::new();
        for _ in 0..12 {
            let (picked, total) = pick_test_servers(&servers, 5, true);
            assert_eq!(total, 40);
            assert_eq!(picked.len(), 5);
            let mut ids: Vec<String> = picked.iter().map(|(_, n)| n.id.clone()).collect();
            ids.sort();
            drawn.push(ids);
        }
        // Twelve draws of five servers out of forty cannot all be the same.
        let first = &drawn[0];
        assert!(
            drawn.iter().any(|ids| ids != first),
            "the random pick always drew the same servers"
        );
    }

    #[test]
    fn a_limit_above_the_number_of_servers_keeps_them_all() {
        let servers = many_servers(4);
        let (picked, total) = pick_test_servers(&servers, 9, true);
        assert_eq!(picked.len(), 4);
        assert_eq!(total, 4);
    }

    #[test]
    fn upload_speed_pick_prefers_fastest_upload() {
        let mut slow = node("slow", "slow.example.com", 443);
        slow.latency_ms = Some(40);
        slow.speed_mbps = Some(100.0);
        slow.upload_mbps = Some(12.0);

        let mut fast_up = node("fast", "fast.example.com", 443);
        fast_up.latency_ms = Some(120);
        fast_up.speed_mbps = Some(30.0);
        fast_up.upload_mbps = Some(95.0);

        let group = group_with(GroupKind::UrlTest, GroupPick::UploadSpeed);
        let servers = vec![
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: node_fingerprint(&slow),
                },
                slow,
            ),
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: node_fingerprint(&fast_up),
                },
                fast_up,
            ),
        ];
        let chosen = group_chosen_node(&group, &servers).unwrap();
        assert_eq!(chosen.id, "fast");
    }

    #[test]
    fn chosen_node_falls_back_when_all_servers_exceed_max_latency() {
        let mut group = group_with(GroupKind::UrlTest, GroupPick::Latency);
        group.auto.enabled = true;
        group.auto.max_latency_ms = 1000;
        let servers = vec![
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "a".into(),
                },
                node_with("slow", Some(2200), None),
            ),
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "b".into(),
                },
                node_with("faster", Some(2100), None),
            ),
        ];
        assert!(group_kept_servers(&group, &servers).is_empty());
        let chosen = group_chosen_node(&group, &servers).unwrap();
        assert_eq!(chosen.id, "faster");
    }

    #[test]
    fn manual_override_holds_until_cleared() {
        let mut group = group_with(GroupKind::UrlTest, GroupPick::Latency);
        group.auto.enabled = true;
        group.auto.max_latency_ms = 500;
        group.active_fingerprint = Some("slow".into());
        group.manual_override = true;

        let servers = vec![
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "slow".into(),
                },
                node_with("slow", Some(1200), None),
            ),
            (
                ServerRef {
                    profile_id: "p1".into(),
                    fingerprint: "fast".into(),
                },
                node_with("fast", Some(80), None),
            ),
        ];

        // Even though "slow" exceeds max_latency_ms and "fast" is faster,
        // manual_override keeps the user's chosen server active.
        let chosen = group_chosen_node(&group, &servers).unwrap();
        assert_eq!(chosen.id, "slow");

        // Once the next update clears manual_override, the best server wins.
        group.manual_override = false;
        let chosen = group_chosen_node(&group, &servers).unwrap();
        assert_eq!(chosen.id, "fast");
    }

    #[test]
    fn best_group_server_prefers_kept_and_falls_back_to_responsive() {
        let mut group = group_with(GroupKind::UrlTest, GroupPick::Latency);
        group.auto.enabled = true;
        group.auto.max_latency_ms = 500;

        let fast = node_with("fast", Some(90), None);
        let slow = node_with("slow", Some(900), None);
        let dead = node_with("dead", None, None);

        // Normal case: kept is non-empty.
        let profiles = vec![profile(
            "p1",
            vec![slow.clone(), fast.clone(), dead.clone()],
        )];
        let gs = group_servers(&group, &profiles);
        let best = best_group_server(&group, &gs).unwrap();
        assert_eq!(best.fingerprint, node_fingerprint(&fast));

        // Fallback case: all servers exceed max_latency_ms so kept is empty.
        let slower = node_with("slower", Some(1500), None);
        let profiles_filtered = vec![profile("p1", vec![slower.clone(), slow.clone(), dead])];
        let gs_filtered = group_servers(&group, &profiles_filtered);
        assert!(gs_filtered.kept.is_empty());
        let best_filtered = best_group_server(&group, &gs_filtered).unwrap();
        assert_eq!(best_filtered.fingerprint, node_fingerprint(&slow));
    }
}
