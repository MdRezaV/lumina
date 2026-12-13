use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{de::DeserializeOwned, Serialize};

use crate::models::{
    AppSettings, AppliedProxy, PersistedState, Profile, ProxyGroup, RouteRule, Setup,
};

/// Atomically writes `content` to `target` using a unique temporary file,
/// `0o600` permissions on Unix, and `sync_all()` before renaming.
pub fn write_atomic_bytes(target: &Path, content: &[u8]) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| format!("Invalid target path {}", target.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("Failed to ensure parent dir: {e}"))?;
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data");
    let tmp = parent.join(format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4()));

    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let mut file = opts
        .open(&tmp)
        .map_err(|e| format!("Failed to create temp file {}: {e}", tmp.display()))?;
    if let Err(e) = file.write_all(content).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to write temp file {}: {e}", tmp.display()));
    }
    drop(file);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(&tmp);
            return Err(format!(
                "Failed to set permissions on {}: {e}",
                tmp.display()
            ));
        }
    }

    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to commit file {}: {e}", target.display()));
    }
    Ok(())
}

pub struct Storage {
    base_dir: PathBuf,
}

impl Storage {
    pub fn new(base_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&base_dir)
            .map_err(|e| format!("Failed to create app data dir {}: {e}", base_dir.display()))?;
        Ok(Self { base_dir })
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    fn read_json_or_default<T: DeserializeOwned + Default>(&self, file_name: &str) -> T {
        let path = self.base_dir.join(file_name);
        match fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str::<T>(&content) {
                Ok(parsed) => parsed,
                Err(e) => {
                    eprintln!(
                        "lumina: failed to parse {}: {e}; backing up corrupt file",
                        path.display()
                    );
                    let ts = chrono::Utc::now().timestamp();
                    let backup = self.base_dir.join(format!("{file_name}.corrupt.{ts}"));
                    let _ = fs::rename(&path, &backup);
                    T::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => T::default(),
            Err(e) => {
                eprintln!("lumina: failed to read {}: {e}", path.display());
                T::default()
            }
        }
    }

    fn write_json_atomic<T: Serialize + ?Sized>(
        &self,
        file_name: &str,
        value: &T,
    ) -> Result<(), String> {
        fs::create_dir_all(&self.base_dir)
            .map_err(|e| format!("Failed to ensure app data dir: {e}"))?;
        let target = self.base_dir.join(file_name);
        let json = serde_json::to_string_pretty(value)
            .map_err(|e| format!("Failed to serialize {file_name}: {e}"))?;
        write_atomic_bytes(&target, json.as_bytes())
    }

    pub fn load_profiles(&self) -> Vec<Profile> {
        self.read_json_or_default("profiles.json")
    }

    pub fn save_profiles(&self, profiles: &[Profile]) -> Result<(), String> {
        self.write_json_atomic("profiles.json", &profiles)
    }

    pub fn load_settings(&self) -> AppSettings {
        self.read_json_or_default("settings.json")
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        self.write_json_atomic("settings.json", settings)
    }

    pub fn load_rules(&self) -> Vec<RouteRule> {
        self.read_json_or_default("rules.json")
    }

    pub fn save_rules(&self, rules: &[RouteRule]) -> Result<(), String> {
        self.write_json_atomic("rules.json", &rules)
    }

    /// The setups of the machine. A machine without any setup gets one, so
    /// there is always something to connect.
    pub fn load_setups(&self) -> Vec<Setup> {
        let setups = self.read_json_or_default::<Vec<Setup>>("setups.json");
        if setups.is_empty() {
            return Vec::new();
        }
        setups
    }

    pub fn save_setups(&self, setups: &[Setup]) -> Result<(), String> {
        self.write_json_atomic("setups.json", &setups)
    }

    /// The address Lumina put into the system proxy of the operating
    /// system. It is kept in a file of its own, so the proxy of Lumina can be
    /// given back even after the service has restarted.
    pub fn load_applied_proxy(&self) -> Option<AppliedProxy> {
        self.read_json_or_default("applied_proxy.json")
    }

    pub fn save_applied_proxy(&self, proxy: Option<&AppliedProxy>) -> Result<(), String> {
        self.write_json_atomic("applied_proxy.json", &proxy)
    }

    pub fn load_state(&self) -> PersistedState {
        self.read_json_or_default("state.json")
    }

    pub fn save_state(&self, state: &PersistedState) -> Result<(), String> {
        self.write_json_atomic("state.json", state)
    }

    pub fn load_groups(&self) -> Vec<ProxyGroup> {
        let path = self.base_dir.join("groups.json");
        let Ok(content) = fs::read_to_string(&path) else {
            return Vec::new();
        };
        let Ok(mut raw) = serde_json::from_str::<Vec<serde_json::Value>>(&content) else {
            return Vec::new();
        };
        for group in raw.iter_mut() {
            migrate_group(group);
        }
        serde_json::from_value(serde_json::Value::Array(raw)).unwrap_or_default()
    }

    pub fn save_groups(&self, groups: &[ProxyGroup]) -> Result<(), String> {
        self.write_json_atomic("groups.json", groups)
    }

    pub fn load_graph(&self) -> Option<crate::graph::RoutingGraph> {
        let path = self.base_dir.join("graph.json");
        let content = fs::read_to_string(&path).ok()?;
        serde_json::from_str(&content).ok()
    }

    pub fn save_graph(&self, graph: &crate::graph::RoutingGraph) -> Result<(), String> {
        self.write_json_atomic("graph.json", graph)
    }

    pub fn load_graph_draft(&self) -> Option<crate::graph::RoutingGraph> {
        let content = fs::read(self.base_dir.join("graph-draft.json")).ok()?;
        serde_json::from_slice(&content).ok()
    }

    pub fn save_graph_draft(&self, graph: &crate::graph::RoutingGraph) -> Result<(), String> {
        self.write_json_atomic("graph-draft.json", graph)
    }

    pub fn clear_graph_draft(&self) -> Result<(), String> {
        match fs::remove_file(self.base_dir.join("graph-draft.json")) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("Could not clear the canvas draft: {error}")),
        }
    }

    pub fn load_telemetry(
        &self,
    ) -> std::collections::HashMap<String, crate::models::NodeReliability> {
        let path = self.base_dir.join("telemetry.json");
        let Ok(content) = fs::read_to_string(&path) else {
            return std::collections::HashMap::new();
        };
        serde_json::from_str(&content).unwrap_or_default()
    }

    pub fn save_telemetry(
        &self,
        telemetry: &std::collections::HashMap<String, crate::models::NodeReliability>,
    ) -> Result<(), String> {
        self.write_json_atomic("telemetry.json", telemetry)
    }
}

/// Groups used to hold a list of servers; they now follow subscriptions. The
/// subscriptions the old servers came from become the subscriptions of the
/// group, so nothing is lost on the way.
fn migrate_group(group: &mut serde_json::Value) {
    let follows_subscriptions = group
        .get("profileIds")
        .and_then(|value| value.as_array())
        .map(|list| !list.is_empty())
        .unwrap_or(false);
    if follows_subscriptions {
        return;
    }

    let mut profile_ids: Vec<String> = Vec::new();
    let remember = |id: &str, list: &mut Vec<String>| {
        if !list.iter().any(|known| known == id) {
            list.push(id.to_string());
        }
    };

    if let Some(members) = group.get("members").and_then(|value| value.as_array()) {
        for member in members {
            if let Some(id) = member.get("profileId").and_then(|value| value.as_str()) {
                remember(id, &mut profile_ids);
            }
        }
    }
    if profile_ids.is_empty() {
        if let Some(list) = group
            .get("auto")
            .and_then(|auto| auto.get("profileIds"))
            .and_then(|value| value.as_array())
        {
            for id in list.iter().filter_map(|value| value.as_str()) {
                remember(id, &mut profile_ids);
            }
        }
    }

    if !profile_ids.is_empty() {
        group["profileIds"] = serde_json::Value::Array(
            profile_ids
                .into_iter()
                .map(serde_json::Value::String)
                .collect(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::Storage;
    use crate::models::{AppSettings, ProxySortBy};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("lumina-storage-test-{name}-{nanos}"))
    }
    #[test]
    fn saves_and_loads_settings_and_partial_json_compat() {
        let dir = temp_dir("settings");
        let storage = Storage::new(dir.clone()).unwrap();

        let settings = AppSettings {
            proxy_sort_by: ProxySortBy::Latency,
            proxy_protocol_filter: "vless".to_string(),
            show_resting_proxies: true,
            log_level_filter: "warn".to_string(),
            auto_connect: true,
            ..Default::default()
        };
        storage.save_settings(&settings).unwrap();

        let loaded = storage.load_settings();
        assert_eq!(loaded.proxy_sort_by, ProxySortBy::Latency);
        assert_eq!(loaded.proxy_protocol_filter, "vless");
        assert!(loaded.show_resting_proxies);
        assert_eq!(loaded.log_level_filter, "warn");
        assert!(loaded.auto_connect);

        // Older partial settings.json missing new fields should still preserve existing ones.
        fs::write(
            dir.join("settings.json"),
            r#"{"theme":"black","mixedPort":23456,"allowInsecure":false}"#,
        )
        .unwrap();
        let partial = storage.load_settings();
        assert_eq!(partial.mixed_port, 23456);
        assert!(!partial.allow_insecure);
        assert_eq!(partial.proxy_sort_by, ProxySortBy::Default);
        assert_eq!(partial.proxy_protocol_filter, "all");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_groups_that_stored_their_servers() {
        let dir = temp_dir("groups");
        let storage = Storage::new(dir.clone()).unwrap();

        // A group written by the old build: a list of servers, no subscription.
        fs::write(
            dir.join("groups.json"),
            r#"[{
                "id": "g1",
                "name": "AUTO",
                "kind": "fallback",
                "members": [
                    {"profileId": "p1", "fingerprint": "a"},
                    {"profileId": "p1", "fingerprint": "b"},
                    {"profileId": "p2", "fingerprint": "c"}
                ],
                "activeFingerprint": "a",
                "auto": {"enabled": true, "profileIds": ["p9"], "updateHours": 6,
                         "testMinutes": 60, "maxLatencyMs": 800, "maxMembers": 0,
                         "removeFailed": true},
                "enabled": true
            }]"#,
        )
        .unwrap();

        let groups = storage.load_groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0].profile_ids,
            vec!["p1".to_string(), "p2".to_string()]
        );
        assert_eq!(groups[0].active_fingerprint.as_deref(), Some("a"));
        assert!(groups[0].auto.enabled);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_the_subscriptions_a_group_already_follows() {
        let dir = temp_dir("groups-keep");
        let storage = Storage::new(dir.clone()).unwrap();
        fs::write(
            dir.join("groups.json"),
            r#"[{"id":"g1","name":"G","kind":"urlTest","profileIds":["p7"],"members":[],
                 "auto":{"enabled":false,"updateHours":6,"testMinutes":60,
                         "maxLatencyMs":800,"maxMembers":0},"enabled":true}]"#,
        )
        .unwrap();
        let groups = storage.load_groups();
        assert_eq!(groups[0].profile_ids, vec!["p7".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }
}
