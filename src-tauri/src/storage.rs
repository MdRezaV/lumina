use std::fs;
use std::path::{Path, PathBuf};

use serde::{de::DeserializeOwned, Serialize};

use crate::models::{AppSettings, PersistedState, Profile, RouteRule};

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
        if !path.exists() {
            return T::default();
        }
        match fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str::<T>(&content).unwrap_or_default(),
            Err(_) => T::default(),
        }
    }

    fn write_json_atomic<T: Serialize>(&self, file_name: &str, value: &T) -> Result<(), String> {
        fs::create_dir_all(&self.base_dir)
            .map_err(|e| format!("Failed to ensure app data dir: {e}"))?;
        let target = self.base_dir.join(file_name);
        let tmp = self.base_dir.join(format!("{file_name}.tmp"));
        let json = serde_json::to_string_pretty(value)
            .map_err(|e| format!("Failed to serialize {file_name}: {e}"))?;
        fs::write(&tmp, json)
            .map_err(|e| format!("Failed to write temp file {}: {e}", tmp.display()))?;
        fs::rename(&tmp, &target)
            .map_err(|e| format!("Failed to commit file {}: {e}", target.display()))?;
        Ok(())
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

    pub fn load_state(&self) -> PersistedState {
        self.read_json_or_default("state.json")
    }

    pub fn save_state(&self, state: &PersistedState) -> Result<(), String> {
        self.write_json_atomic("state.json", state)
    }
}
