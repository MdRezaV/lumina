use std::collections::{HashMap, HashSet};

use sha2::{Digest, Sha256};

use crate::config_gen::node_tag;
use crate::models::{
    GroupCandidate, GroupKind, GroupMember, GroupMemberView, GroupPlan, GroupView, Profile,
    ProxyGroup, ProxyNode,
};

/// Stable identity of a server. Subscription refreshes hand out new node ids
/// every time, but the fingerprint of a server stays the same, so groups keep
/// their members across updates.
pub fn node_fingerprint(node: &ProxyNode) -> String {
    let mut hasher = Sha256::new();
    hasher.update(node.protocol.as_str().as_bytes());
    hasher.update(b"|");
    hasher.update(node.server.as_bytes());
    hasher.update(b"|");
    hasher.update(node.port.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(node.uuid_or_password.as_bytes());
    hasher.update(b"|");
    hasher.update(node.transport.network.as_bytes());
    hasher.update(b"|");
    hasher.update(node.transport.path.clone().unwrap_or_default().as_bytes());
    hasher.update(b"|");
    hasher.update(node.tls.server_name.clone().unwrap_or_default().as_bytes());
    hex::encode(&hasher.finalize()[..16])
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

/// The members of a group that still exist in their profile.
pub fn resolve_members(
    group: &ProxyGroup,
    profiles: &[Profile],
) -> Vec<(GroupMember, ProxyNode)> {
    let index = fingerprint_index(profiles);
    let mut resolved = Vec::new();
    for member in &group.members {
        if let Some(node) = index
            .get(&member.profile_id)
            .and_then(|by_fingerprint| by_fingerprint.get(&member.fingerprint))
        {
            resolved.push((member.clone(), node.clone()));
        }
    }
    resolved
}

/// The groups with their servers, ready to be turned into core outbounds.
pub fn build_group_plans(groups: &[ProxyGroup], profiles: &[Profile]) -> Vec<GroupPlan> {
    let index = fingerprint_index(profiles);
    let mut plans = Vec::new();
    for group in groups {
        if !group.enabled {
            continue;
        }
        let mut members: Vec<ProxyNode> = Vec::new();
        for member in &group.members {
            let Some(node) = index
                .get(&member.profile_id)
                .and_then(|by_fingerprint| by_fingerprint.get(&member.fingerprint))
            else {
                continue;
            };
            if !members.iter().any(|n| n.id == node.id) {
                members.push(node.clone());
            }
        }
        if members.is_empty() {
            continue;
        }
        let default_tag = match group.kind {
            GroupKind::Select => group
                .active_fingerprint
                .as_ref()
                .and_then(|fp| members.iter().find(|n| &node_fingerprint(n) == fp))
                .map(node_tag)
                .or_else(|| members.first().map(node_tag)),
            GroupKind::UrlTest => None,
            GroupKind::Fallback => members.first().map(node_tag),
        };
        plans.push(GroupPlan {
            id: group.id.clone(),
            name: group.name.clone(),
            kind: group.kind.clone(),
            members,
            default_tag,
        });
    }
    plans
}

/// The server a group starts on: the picked one, the fastest one, or the first.
pub fn group_primary_node(plan: &GroupPlan, group: &ProxyGroup) -> Option<ProxyNode> {
    match group.kind {
        GroupKind::Select => group
            .active_fingerprint
            .as_ref()
            .and_then(|fp| plan.members.iter().find(|n| &node_fingerprint(n) == fp))
            .or_else(|| plan.members.first())
            .cloned(),
        GroupKind::UrlTest => plan
            .members
            .iter()
            .filter(|n| n.latency_ms.is_some())
            .min_by_key(|n| n.latency_ms.unwrap_or(u32::MAX))
            .or_else(|| plan.members.first())
            .cloned(),
        GroupKind::Fallback => plan.members.first().cloned(),
    }
}

/// A server of a group, seen right after a test run.
#[derive(Debug, Clone)]
pub struct PolicyNode {
    pub member: GroupMember,
    pub healthy: bool,
    pub latency_ms: Option<u32>,
}

/// What a policy run does with the servers of a group.
#[derive(Debug, Clone, Default)]
pub struct PolicyPlan {
    /// The healthy servers under the latency cap, fastest first.
    pub keep: Vec<GroupMember>,
    /// The servers that did not answer.
    pub failed: Vec<GroupMember>,
    /// False when nothing answered at all: the network is probably down and
    /// the group must be left alone.
    pub sane: bool,
}

/// Decides which servers of a group stay in it after a test run.
pub fn plan_group(
    nodes: &[PolicyNode],
    max_latency_ms: u32,
    max_members: u32,
) -> PolicyPlan {
    let sane = nodes.iter().any(|n| n.healthy);
    let failed = if sane {
        nodes
            .iter()
            .filter(|n| !n.healthy)
            .map(|n| n.member.clone())
            .collect()
    } else {
        Vec::new()
    };

    let mut healthy: Vec<&PolicyNode> = nodes
        .iter()
        .filter(|n| n.healthy)
        .filter(|n| n.latency_ms.unwrap_or(0) > 0)
        .filter(|n| max_latency_ms == 0 || n.latency_ms.unwrap_or(u32::MAX) <= max_latency_ms)
        .collect();
    healthy.sort_by(|a, b| {
        a.latency_ms
            .unwrap_or(u32::MAX)
            .cmp(&b.latency_ms.unwrap_or(u32::MAX))
    });

    let mut keep: Vec<GroupMember> = healthy.into_iter().map(|n| n.member.clone()).collect();
    if max_members > 0 && keep.len() > max_members as usize {
        keep.truncate(max_members as usize);
    }

    PolicyPlan {
        keep,
        failed,
        sane,
    }
}

/// The groups as the UI sees them, with every member resolved.
pub fn build_group_views(
    groups: &[ProxyGroup],
    profiles: &[Profile],
    running: &HashSet<String>,
    active_group_id: Option<&str>,
) -> Vec<GroupView> {
    let index = fingerprint_index(profiles);
    let profile_names: HashMap<&str, &str> = profiles
        .iter()
        .map(|p| (p.id.as_str(), p.name.as_str()))
        .collect();

    groups
        .iter()
        .map(|group| {
            let members = group
                .members
                .iter()
                .map(|member| {
                    let node = index
                        .get(&member.profile_id)
                        .and_then(|by_fingerprint| by_fingerprint.get(&member.fingerprint));
                    let active = group
                        .active_fingerprint
                        .as_ref()
                        .map(|fp| fp == &member.fingerprint)
                        .unwrap_or(false);
                    match node {
                        Some(node) => GroupMemberView {
                            profile_id: member.profile_id.clone(),
                            profile_name: profile_names
                                .get(member.profile_id.as_str())
                                .copied()
                                .unwrap_or("Unknown profile")
                                .to_string(),
                            fingerprint: member.fingerprint.clone(),
                            node_id: Some(node.id.clone()),
                            name: node.name.clone(),
                            server: node.server.clone(),
                            port: node.port,
                            protocol: node.protocol.clone(),
                            latency_ms: node.latency_ms,
                            country_code: node.country_code.clone(),
                            last_error: node.last_error.clone(),
                            missing: false,
                            active,
                        },
                        None => GroupMemberView {
                            profile_id: member.profile_id.clone(),
                            profile_name: profile_names
                                .get(member.profile_id.as_str())
                                .copied()
                                .unwrap_or("Unknown profile")
                                .to_string(),
                            fingerprint: member.fingerprint.clone(),
                            node_id: None,
                            name: "Server is gone".to_string(),
                            server: String::new(),
                            port: 0,
                            protocol: node_protocol_placeholder(),
                            latency_ms: None,
                            country_code: None,
                            last_error: Some("The subscription no longer offers this server".into()),
                            missing: true,
                            active,
                        },
                    }
                })
                .collect();

            GroupView {
                group: group.clone(),
                members,
                running: running.contains(&group.id),
                is_active: active_group_id == Some(group.id.as_str()),
            }
        })
        .collect()
}

fn node_protocol_placeholder() -> crate::models::ProxyProtocol {
    crate::models::ProxyProtocol::Vless
}

/// The servers that can be added to a group.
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
    candidates.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    candidates.truncate(limit);
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ProxyProtocol, TlsSettings, TransportSettings};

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

    #[test]
    fn fingerprint_survives_a_new_node_id() {
        let a = node("id-1", "1.2.3.4", 443);
        let mut b = node("id-2", "1.2.3.4", 443);
        b.uuid_or_password = a.uuid_or_password.clone();
        assert_eq!(node_fingerprint(&a), node_fingerprint(&b));
    }

    #[test]
    fn members_resolve_after_a_subscription_refresh() {
        let profiles = vec![profile("p1", vec![node("n1", "1.2.3.4", 443)])];
        let member = GroupMember {
            profile_id: "p1".into(),
            fingerprint: node_fingerprint(&profiles[0].nodes[0]),
        };
        let group = ProxyGroup {
            id: "g1".into(),
            name: "Group".into(),
            members: vec![member],
            ..Default::default()
        };

        // The subscription is parsed again: new ids, same server.
        let mut refreshed_node = node("n9", "1.2.3.4", 443);
        refreshed_node.uuid_or_password = profiles[0].nodes[0].uuid_or_password.clone();
        let refreshed = vec![profile("p1", vec![refreshed_node])];
        let resolved = resolve_members(&group, &refreshed);
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].1.id, "n9");
    }

    #[test]
    fn plan_keeps_the_fastest_healthy_servers() {
        let members: Vec<GroupMember> = ["a", "b", "c"]
            .iter()
            .map(|id| GroupMember {
                profile_id: "p1".into(),
                fingerprint: id.to_string(),
            })
            .collect();
        let nodes = vec![
            PolicyNode {
                member: members[0].clone(),
                healthy: true,
                latency_ms: Some(300),
            },
            PolicyNode {
                member: members[1].clone(),
                healthy: true,
                latency_ms: Some(120),
            },
            PolicyNode {
                member: members[2].clone(),
                healthy: false,
                latency_ms: None,
            },
        ];

        let plan = plan_group(&nodes, 800, 0);
        assert!(plan.sane);
        assert_eq!(plan.keep.len(), 2);
        assert_eq!(plan.keep[0], members[1]);
        assert_eq!(plan.failed, vec![members[2].clone()]);
    }

    #[test]
    fn plan_keeps_everything_when_nothing_answered() {
        let member = GroupMember {
            profile_id: "p1".into(),
            fingerprint: "a".into(),
        };
        let nodes = vec![PolicyNode {
            member,
            healthy: false,
            latency_ms: None,
        }];
        let plan = plan_group(&nodes, 800, 0);
        assert!(!plan.sane);
        assert!(plan.failed.is_empty());
        assert!(plan.keep.is_empty());
    }

    #[test]
    fn plan_drops_servers_over_the_latency_cap() {
        let member = GroupMember {
            profile_id: "p1".into(),
            fingerprint: "a".into(),
        };
        let nodes = vec![PolicyNode {
            member,
            healthy: true,
            latency_ms: Some(1500),
        }];
        let plan = plan_group(&nodes, 800, 0);
        assert!(plan.sane);
        assert!(plan.keep.is_empty());
    }
}
