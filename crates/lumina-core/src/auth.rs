use std::collections::HashMap;
use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::Utc;
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::AuthStatus;

/// The cost of the password hash. The stored hash is only as strong as
/// this, because the file that holds it can be copied off the machine.
const PBKDF2_ITERATIONS: u32 = 600_000;
const SESSION_SHORT_SECS: i64 = 12 * 3600;
const SESSION_REMEMBER_SECS: i64 = 30 * 24 * 3600;
const FAILURE_WINDOW_SECS: u64 = 15 * 60;
const MAX_ATTEMPTS_BEFORE_LOCK: u32 = 5;
const MAX_TRACKED_IPS: usize = 4096;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredAuth {
    pub enabled: bool,
    pub username: String,
    pub password_hash: String,
    pub salt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredSession {
    pub token_hash: String,
    pub username: String,
    pub expires_at: i64,
}

#[derive(Debug, Default)]
struct IpAttemptState {
    failures: u32,
    window_start: Option<Instant>,
    locked_until: Option<Instant>,
    lockout_count: u32,
}

#[derive(Debug, Default)]
struct BruteForceGuard {
    by_ip: HashMap<IpAddr, IpAttemptState>,
    global_failures: Vec<Instant>,
}

impl BruteForceGuard {
    fn prune(&mut self, now: Instant) {
        self.global_failures
            .retain(|t| now.duration_since(*t) < Duration::from_secs(60));
        self.by_ip.retain(|_, entry| {
            let locked = entry.locked_until.map(|u| now < u).unwrap_or(false);
            let active_window = entry
                .window_start
                .map(|w| now.duration_since(w) <= Duration::from_secs(FAILURE_WINDOW_SECS))
                .unwrap_or(false);
            locked || active_window
        });
        if self.by_ip.len() >= MAX_TRACKED_IPS {
            // Evict oldest/unlocked entries so the map stays bounded.
            let drop_keys: Vec<IpAddr> = self
                .by_ip
                .iter()
                .filter(|(_, e)| e.locked_until.map(|u| now >= u).unwrap_or(true))
                .take(self.by_ip.len() / 4 + 1)
                .map(|(k, _)| *k)
                .collect();
            for k in drop_keys {
                self.by_ip.remove(&k);
            }
        }
    }

    fn check_locked(&mut self, ip: IpAddr) -> Option<u64> {
        let now = Instant::now();
        self.prune(now);
        if self.global_failures.len() >= 60 {
            return Some(30);
        }
        if let Some(entry) = self.by_ip.get_mut(&ip) {
            if let Some(until) = entry.locked_until {
                if now < until {
                    return Some(until.duration_since(now).as_secs().max(1));
                }
                entry.locked_until = None;
                entry.failures = 0;
            }
        }
        None
    }

    fn record_failure(&mut self, ip: IpAddr) -> Option<u64> {
        let now = Instant::now();
        self.prune(now);
        self.global_failures.push(now);
        let entry = self.by_ip.entry(ip).or_default();
        if entry
            .window_start
            .map(|w| now.duration_since(w) > Duration::from_secs(FAILURE_WINDOW_SECS))
            .unwrap_or(true)
        {
            entry.window_start = Some(now);
            entry.failures = 0;
        }
        entry.failures += 1;
        if entry.failures >= MAX_ATTEMPTS_BEFORE_LOCK {
            entry.lockout_count += 1;
            let backoff = match entry.lockout_count {
                1 => 60,
                2 => 300,
                3 => 900,
                _ => 3600,
            };
            entry.locked_until = Some(now + Duration::from_secs(backoff));
            entry.failures = 0;
            return Some(backoff);
        }
        None
    }

    fn record_success(&mut self, ip: IpAddr) {
        self.by_ip.remove(&ip);
    }
}

pub struct AuthManager {
    base_dir: PathBuf,
    state: Mutex<StoredAuth>,
    sessions: Mutex<Vec<StoredSession>>,
    guard: Mutex<BruteForceGuard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginSuccess {
    pub token: String,
    pub username: String,
    pub expires_at: i64,
    pub max_age_secs: i64,
}

fn hash_password(password: &str, salt: &[u8]) -> String {
    let mut out = [0u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, PBKDF2_ITERATIONS, &mut out);
    hex::encode(out)
}

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn write_secret_file(path: &std::path::Path, content: &str) -> Result<(), String> {
    crate::storage::write_atomic_bytes(path, content.as_bytes())
}

impl AuthManager {
    /// Locks the stored credentials. A poisoned lock is recovered instead of
    /// panicking: a panic elsewhere must not turn the login into a permanent
    /// outage, and the data behind the lock is plain values.
    fn lock_state(&self) -> std::sync::MutexGuard<'_, StoredAuth> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Locks the list of sessions. See lock_state for the poisoned lock.
    fn lock_sessions(&self) -> std::sync::MutexGuard<'_, Vec<StoredSession>> {
        self.sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Locks the guard that counts failed logins. See lock_state for the
    /// poisoned lock.
    fn lock_guard(&self) -> std::sync::MutexGuard<'_, BruteForceGuard> {
        self.guard
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn new(base_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&base_dir).map_err(|e| format!("Failed to create auth dir: {e}"))?;
        let auth_path = base_dir.join("auth.json");
        let sessions_path = base_dir.join("sessions.json");

        let auth: StoredAuth = match fs::read_to_string(&auth_path) {
            Ok(s) => serde_json::from_str(&s).map_err(|e| {
                format!(
                    "Refusing to start: auth config {} is corrupted ({e})",
                    auth_path.display()
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => StoredAuth::default(),
            Err(e) => {
                return Err(format!(
                    "Refusing to start: failed to read auth config {}: {e}",
                    auth_path.display()
                ));
            }
        };

        let now = Utc::now().timestamp();
        let sessions: Vec<StoredSession> = fs::read_to_string(&sessions_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<StoredSession>>(&s).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.expires_at > now)
            .collect();

        Ok(Self {
            base_dir,
            state: Mutex::new(auth),
            sessions: Mutex::new(sessions),
            guard: Mutex::new(BruteForceGuard::default()),
        })
    }

    fn save_auth(&self, auth: &StoredAuth) -> Result<(), String> {
        let json = serde_json::to_string_pretty(auth)
            .map_err(|e| format!("Failed to serialize auth: {e}"))?;
        write_secret_file(&self.base_dir.join("auth.json"), &json)
    }

    fn save_sessions(&self, sessions: &[StoredSession]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(sessions)
            .map_err(|e| format!("Failed to serialize sessions: {e}"))?;
        write_secret_file(&self.base_dir.join("sessions.json"), &json)
    }

    pub fn is_enabled(&self) -> bool {
        // Fail closed if the state mutex is poisoned.
        self.state.lock().map(|s| s.enabled).unwrap_or(true)
    }

    pub fn status(&self, token: Option<&str>) -> AuthStatus {
        let auth = self.lock_state();
        if !auth.enabled {
            return AuthStatus {
                auth_required: false,
                authenticated: true,
                enabled: false,
                username: None,
            };
        }
        let user = token.and_then(|t| self.verify_token(t));
        AuthStatus {
            auth_required: user.is_none(),
            authenticated: user.is_some(),
            enabled: true,
            username: user,
        }
    }

    pub fn verify_token(&self, token: &str) -> Option<String> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return None;
        }
        let hashed = hash_token(trimmed);
        let now = Utc::now().timestamp();
        // The expired sessions are dropped from the list in memory only. They
        // are not written to disk here: the fsync would run under the lock
        // and stall every other request that needs the session list. The next
        // login or logout writes the pruned list anyway.
        let mut sessions = self.lock_sessions();
        sessions.retain(|s| s.expires_at > now);
        sessions
            .iter()
            .find(|s| constant_time_eq(&s.token_hash, &hashed))
            .map(|s| s.username.clone())
    }

    pub async fn login(
        &self,
        ip: IpAddr,
        username: &str,
        password: &str,
        remember: bool,
    ) -> Result<LoginSuccess, String> {
        if let Some(retry) = self.lock_guard().check_locked(ip) {
            return Err(format!(
                "Too many failed login attempts. Try again in {retry}s."
            ));
        }

        let (stored_user, stored_hash, salt_bytes) = {
            let auth = self.lock_state();
            if !auth.enabled {
                return Err("Login authentication is not enabled.".to_string());
            }
            (
                auth.username.clone(),
                auth.password_hash.clone(),
                hex::decode(&auth.salt).unwrap_or_default(),
            )
        };

        let pwd_owned = password.to_string();
        let candidate = tokio::task::spawn_blocking(move || hash_password(&pwd_owned, &salt_bytes))
            .await
            .map_err(|e| format!("Password verification failed: {e}"))?;
        let valid = stored_user == username.trim() && constant_time_eq(&stored_hash, &candidate);

        if !valid {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let lockout = self.lock_guard().record_failure(ip);
            if let Some(secs) = lockout {
                return Err(format!(
                    "Too many failed login attempts. Locked for {secs}s."
                ));
            }
            return Err("Invalid username or password.".to_string());
        }

        self.lock_guard().record_success(ip);

        let mut raw = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut raw);
        let token = hex::encode(raw);
        let ttl = if remember {
            SESSION_REMEMBER_SECS
        } else {
            SESSION_SHORT_SECS
        };
        let expires_at = Utc::now().timestamp() + ttl;

        let mut sessions = self.lock_sessions();
        let now = Utc::now().timestamp();
        sessions.retain(|s| s.expires_at > now);
        // The list is written before it is put in place, so a failed write
        // does not leave a session that the next start would forget.
        let previous = sessions.clone();
        sessions.push(StoredSession {
            token_hash: hash_token(&token),
            username: username.trim().to_string(),
            expires_at,
        });
        if let Err(err) = self.save_sessions(&sessions) {
            *sessions = previous;
            return Err(err);
        }

        Ok(LoginSuccess {
            token,
            username: username.trim().to_string(),
            expires_at,
            max_age_secs: ttl,
        })
    }

    pub fn logout(&self, token: &str) -> Result<(), String> {
        let hashed = hash_token(token.trim());
        let mut sessions = self.lock_sessions();
        let previous = sessions.clone();
        sessions.retain(|s| !constant_time_eq(&s.token_hash, &hashed));
        // The list is written before it is put in place, so a failed write
        // does not leave a token that is gone from memory but still on disk.
        if let Err(err) = self.save_sessions(&sessions) {
            *sessions = previous;
            return Err(err);
        }
        Ok(())
    }

    pub fn set_password(&self, username: &str, new_password: &str) -> Result<(), String> {
        let user = username.trim();
        if user.is_empty() {
            return Err("Username cannot be empty.".to_string());
        }
        if new_password.len() < 8 {
            return Err("Password must be at least 8 characters.".to_string());
        }
        let mut salt = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);
        let password_hash = hash_password(new_password, &salt);
        let stored = StoredAuth {
            enabled: true,
            username: user.to_string(),
            password_hash,
            salt: hex::encode(salt),
        };
        self.save_auth(&stored)?;
        *self.lock_state() = stored;
        Ok(())
    }

    pub fn change_password(
        &self,
        current_password: &str,
        new_password: &str,
        keep_token: Option<&str>,
    ) -> Result<(), String> {
        if new_password.len() < 8 {
            return Err("New password must be at least 8 characters.".to_string());
        }
        let username = {
            let auth = self.lock_state();
            if !auth.enabled {
                return Err("Login is not enabled yet.".to_string());
            }
            let salt_bytes = hex::decode(&auth.salt).unwrap_or_default();
            let candidate = hash_password(current_password, &salt_bytes);
            if !constant_time_eq(&auth.password_hash, &candidate) {
                return Err("Current password is incorrect.".to_string());
            }
            auth.username.clone()
        };

        self.set_password(&username, new_password)?;

        // Revoke all other sessions
        let keep_hash = keep_token.map(hash_token);
        let mut sessions = self.lock_sessions();
        let previous = sessions.clone();
        if let Some(kh) = keep_hash {
            sessions.retain(|s| constant_time_eq(&s.token_hash, &kh));
        } else {
            sessions.clear();
        }
        if let Err(err) = self.save_sessions(&sessions) {
            *sessions = previous;
            return Err(err);
        }
        Ok(())
    }

    pub fn disable(&self, current_password: &str) -> Result<(), String> {
        let (enabled, stored_hash, salt_bytes) = {
            let auth = self.lock_state();
            (
                auth.enabled,
                auth.password_hash.clone(),
                hex::decode(&auth.salt).unwrap_or_default(),
            )
        };
        if enabled {
            if current_password.is_empty() {
                return Err("Current password is required.".to_string());
            }
            let candidate = hash_password(current_password, &salt_bytes);
            if !constant_time_eq(&stored_hash, &candidate) {
                return Err("Current password is incorrect.".to_string());
            }
        }
        self.disable_unchecked()
    }

    /// Disables authentication without verifying the current password.
    /// Intended strictly for the local `luminad clear-password` CLI command.
    pub fn disable_unchecked(&self) -> Result<(), String> {
        let cleared = StoredAuth::default();
        self.save_auth(&cleared)?;
        *self.lock_state() = cleared;
        let mut sessions = self.lock_sessions();
        sessions.clear();
        self.save_sessions(&sessions)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn temp_auth_dir(suffix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lumina-auth-test-{suffix}-{}",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[tokio::test]
    async fn password_login_remember_and_change_work() {
        let dir = temp_auth_dir("basic");
        let mgr = AuthManager::new(dir.clone()).unwrap();
        assert!(!mgr.is_enabled());

        mgr.set_password("admin", "secret1234").unwrap();
        assert!(mgr.is_enabled());

        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let session = mgr.login(ip, "admin", "secret1234", true).await.unwrap();
        assert_eq!(mgr.verify_token(&session.token).as_deref(), Some("admin"));

        mgr.change_password("secret1234", "newsecret99", Some(&session.token))
            .unwrap();
        assert_eq!(mgr.verify_token(&session.token).as_deref(), Some("admin"));
        assert!(mgr.login(ip, "admin", "secret1234", false).await.is_err());
        assert!(mgr.login(ip, "admin", "newsecret99", false).await.is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn brute_force_locks_out_after_five_failures() {
        let dir = temp_auth_dir("bruteforce");
        let mgr = AuthManager::new(dir.clone()).unwrap();
        mgr.set_password("admin", "correcthorse").unwrap();

        let ip = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5));
        for _ in 0..4 {
            let err = mgr
                .login(ip, "admin", "wrongpass", false)
                .await
                .unwrap_err();
            assert!(err.contains("Invalid"));
        }
        let locked_err = mgr
            .login(ip, "admin", "wrongpass", false)
            .await
            .unwrap_err();
        assert!(locked_err.contains("Locked for"));

        // Even correct password is rejected while locked
        let still_locked = mgr
            .login(ip, "admin", "correcthorse", false)
            .await
            .unwrap_err();
        assert!(still_locked.contains("Too many failed"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn disable_requires_valid_password_and_corrupt_auth_fails_closed() {
        let dir = temp_auth_dir("disable-and-corrupt");
        let mgr = AuthManager::new(dir.clone()).unwrap();
        mgr.set_password("admin", "secret1234").unwrap();

        assert!(mgr.disable("").is_err());
        assert!(mgr.disable("wrongpass").is_err());
        assert!(mgr.is_enabled());
        assert!(mgr.disable("secret1234").is_ok());
        assert!(!mgr.is_enabled());

        // Corrupt auth.json must fail closed rather than defaulting to enabled=false
        fs::write(dir.join("auth.json"), "{ not valid json").unwrap();
        assert!(AuthManager::new(dir.clone()).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
