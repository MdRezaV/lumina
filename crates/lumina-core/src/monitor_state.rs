use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use crate::runtime::LuminaRuntime;
use crate::website_monitor::{parse_website, WebsiteProbe};

const HISTORY_LIMIT: i64 = 120;
const RETAINED_ROUNDS: i64 = 2000;
const SETUP_LIMIT: usize = 64;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MonitorConfig {
    pub url: String,
    pub interval: u32,
    pub setup_ids: Vec<String>,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            interval: 30,
            setup_ids: Vec::new(),
        }
    }
}

impl MonitorConfig {
    fn validated(mut self, require_target: bool) -> Result<Self, String> {
        if !(15..=300).contains(&self.interval) {
            return Err("Choose a monitoring interval between 15 and 300 seconds.".into());
        }
        let mut seen = HashSet::new();
        self.setup_ids.retain(|id| seen.insert(id.clone()));
        if self.setup_ids.len() > SETUP_LIMIT || (require_target && self.setup_ids.is_empty()) {
            return Err("Choose between 1 and 64 Setups.".into());
        }
        if require_target || !self.url.trim().is_empty() {
            self.url = parse_website(&self.url)?.to_string();
        } else {
            self.url.clear();
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum MonitorMode {
    #[default]
    Idle,
    Once,
    Repeat,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredMonitor {
    config: MonitorConfig,
    mode: MonitorMode,
    revision: u64,
    next_at: Option<i64>,
    error: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct MonitorRound {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<i64>,
    time: i64,
    results: Vec<WebsiteProbe>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MonitorSnapshot {
    config: MonitorConfig,
    mode: MonitorMode,
    checking: bool,
    next_at: Option<i64>,
    error: Option<String>,
    history_id: i64,
    rounds: Option<Vec<MonitorRound>>,
}

pub(crate) struct WebsiteMonitor {
    path: PathBuf,
    database: Arc<Mutex<Option<Connection>>>,
    changed: Notify,
    checking: AtomicBool,
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

fn load_state(database: &Connection) -> Result<StoredMonitor, String> {
    let payload: Option<String> = database
        .query_row("SELECT payload FROM monitor WHERE id = 1", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|error| error.to_string())?;
    payload.map_or_else(
        || Ok(StoredMonitor::default()),
        |payload| serde_json::from_str(&payload).map_err(|error| error.to_string()),
    )
}

fn write_state(database: &Connection, state: &StoredMonitor) -> Result<(), String> {
    let payload = serde_json::to_string(state).map_err(|error| error.to_string())?;
    database
        .execute(
            "INSERT INTO monitor (id, payload) VALUES (1, ?1)
         ON CONFLICT(id) DO UPDATE SET payload = excluded.payload",
            [payload],
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

impl WebsiteMonitor {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            database: Arc::new(Mutex::new(None)),
            changed: Notify::new(),
            checking: AtomicBool::new(false),
        }
    }

    async fn with_db<T: Send + 'static>(
        &self,
        action: impl FnOnce(&mut Connection) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let path = self.path.clone();
        let database = Arc::clone(&self.database);
        tokio::task::spawn_blocking(move || {
            let mut guard = database.lock().map_err(|error| error.to_string())?;
            if guard.is_none() {
                // URLs and observations may contain private information.
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create(true).truncate(false);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                options.open(&path).map_err(|error| error.to_string())?;
                let conn = Connection::open(path).map_err(|error| error.to_string())?;
                conn.execute_batch(
                    "
                    CREATE TABLE IF NOT EXISTS monitor (
                        id INTEGER PRIMARY KEY CHECK (id = 1),
                        payload TEXT NOT NULL
                    );
                    CREATE TABLE IF NOT EXISTS rounds (
                        id INTEGER PRIMARY KEY,
                        website TEXT NOT NULL,
                        payload TEXT NOT NULL
                    );
                    CREATE INDEX IF NOT EXISTS rounds_website ON rounds(website, id);
                ",
                )
                .map_err(|error| error.to_string())?;
                *guard = Some(conn);
            }
            action(guard.as_mut().expect("database initialized"))
        })
        .await
        .map_err(|error| format!("Monitoring database unavailable: {error}"))?
    }

    pub(crate) async fn snapshot(
        &self,
        known_history: Option<i64>,
    ) -> Result<MonitorSnapshot, String> {
        let checking = self.checking.load(Ordering::Relaxed);
        self.with_db(move |database| {
            let state = load_state(database)?;
            let history_id: i64 = database
                .query_row(
                    "SELECT COALESCE(MAX(id), 0) FROM rounds WHERE website = ?1",
                    [&state.config.url],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            let rounds = if known_history == Some(history_id) {
                None
            } else {
                let mut query = database.prepare(
                    "SELECT id, payload FROM rounds WHERE website = ?1 ORDER BY id DESC LIMIT ?2"
                ).map_err(|error| error.to_string())?;
                let rows = query
                    .query_map(params![state.config.url, HISTORY_LIMIT], |row| {
                        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(|error| error.to_string())?;
                let mut rounds = Vec::with_capacity(HISTORY_LIMIT as usize);
                for row in rows {
                    let (id, payload) = row.map_err(|error| error.to_string())?;
                    let mut round: MonitorRound =
                        serde_json::from_str(&payload).map_err(|error| error.to_string())?;
                    round.id = Some(id);
                    rounds.push(round);
                }
                rounds.reverse();
                Some(rounds)
            };
            Ok(MonitorSnapshot {
                config: state.config,
                mode: state.mode,
                checking: checking && state.mode != MonitorMode::Idle,
                next_at: state.next_at,
                error: state.error,
                history_id,
                rounds,
            })
        })
        .await
    }

    pub(crate) async fn configure(
        &self,
        config: MonitorConfig,
        mode: MonitorMode,
    ) -> Result<(), String> {
        let config = config.validated(mode != MonitorMode::Idle)?;
        self.with_db(move |database| {
            let mut state = load_state(database)?;
            if state.mode != MonitorMode::Idle {
                return Err("Stop the current check before changing the monitor.".into());
            }
            if state.config.url != config.url || mode != MonitorMode::Idle {
                state.error = None;
            }
            state.config = config;
            state.mode = mode;
            state.next_at = (mode != MonitorMode::Idle).then(now_ms);
            state.revision += 1;
            write_state(database, &state)
        })
        .await?;
        self.changed.notify_one();
        Ok(())
    }

    pub(crate) async fn stop(&self) -> Result<(), String> {
        self.with_db(|database| {
            let mut state = load_state(database)?;
            state.mode = MonitorMode::Idle;
            state.next_at = None;
            state.revision += 1;
            write_state(database, &state)
        })
        .await?;
        self.changed.notify_one();
        Ok(())
    }

    async fn save_round(&self, revision: u64, round: MonitorRound) -> Result<(), String> {
        self.with_db(move |database| {
            let tx = database.transaction().map_err(|error| error.to_string())?;
            let mut state = load_state(&tx)?;
            if state.revision != revision || state.mode == MonitorMode::Idle {
                return Ok(());
            }
            state.error.clone_from(&round.error);
            let period = i64::from(state.config.interval) * 1000;
            let elapsed = now_ms().saturating_sub(round.time).max(0);
            state.next_at = if state.mode == MonitorMode::Repeat {
                Some(round.time + period * (1 + elapsed / period))
            } else {
                state.mode = MonitorMode::Idle;
                None
            };
            let payload = serde_json::to_string(&round).map_err(|error| error.to_string())?;
            tx.execute(
                "INSERT INTO rounds (website, payload) VALUES (?1, ?2)",
                params![state.config.url, payload],
            ).map_err(|error| error.to_string())?;
            tx.execute(
                "DELETE FROM rounds WHERE id < (SELECT id FROM rounds ORDER BY id DESC LIMIT 1 OFFSET ?1)",
                [RETAINED_ROUNDS - 1],
            ).map_err(|error| error.to_string())?;
            write_state(&tx, &state)?;
            tx.commit().map_err(|error| error.to_string())
        }).await
    }

    pub(crate) async fn run(&self, runtime: &LuminaRuntime) {
        let mut shutdown = runtime.shutdown_tx.subscribe();
        while !*shutdown.borrow() {
            let state = match self.with_db(|database| load_state(database)).await {
                Ok(state) => state,
                Err(error) => {
                    eprintln!("Website monitor database: {error}");
                    tokio::select! {
                        _ = shutdown.changed() => break,
                        _ = tokio::time::sleep(Duration::from_secs(15)) => continue,
                    }
                }
            };
            let Some(due) = state.next_at else {
                tokio::select! {
                    _ = shutdown.changed() => break,
                    _ = self.changed.notified() => continue,
                }
            };
            let remaining = due.saturating_sub(now_ms());
            if remaining > 0 {
                tokio::select! {
                    _ = shutdown.changed() => break,
                    _ = self.changed.notified() => continue,
                    _ = tokio::time::sleep(Duration::from_millis(remaining as u64)) => continue,
                }
            }

            self.checking.store(true, Ordering::Relaxed);
            let time = now_ms();
            let result = tokio::select! {
                biased;
                _ = shutdown.changed() => None,
                _ = self.changed.notified() => None,
                result = runtime.probe_website(&state.config.url, state.config.setup_ids) => Some(result),
            };
            self.checking.store(false, Ordering::Relaxed);
            if let Some(result) = result {
                let (results, error) = match result {
                    Ok(results) => (results, None),
                    Err(error) => (Vec::new(), Some(error)),
                };
                if let Err(error) = self
                    .save_round(
                        state.revision,
                        MonitorRound {
                            id: None,
                            time,
                            results,
                            error,
                        },
                    )
                    .await
                {
                    eprintln!("Website monitor save: {error}");
                    tokio::select! {
                        _ = shutdown.changed() => break,
                        _ = tokio::time::sleep(Duration::from_secs(15)) => {}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(setup_id: String) -> MonitorConfig {
        MonitorConfig {
            url: "http://192.0.2.1/check".into(),
            interval: 30,
            setup_ids: vec![setup_id],
        }
    }

    #[tokio::test]
    async fn the_daemon_resumes_a_saved_monitor_and_appends_to_history() {
        let folder = std::env::temp_dir().join(format!("lumina-monitor-{}", uuid::Uuid::new_v4()));
        let first = Arc::new(LuminaRuntime::init(folder.clone()).unwrap());
        let setup_id = first
            .create_setup("Monitor fixture".into(), None, None)
            .await
            .unwrap()
            .setup
            .id;
        let settings = config(setup_id.clone());
        first
            .website_monitor
            .configure(settings.clone(), MonitorMode::Repeat)
            .await
            .unwrap();
        let first_worker = tokio::spawn(Arc::clone(&first).website_monitor_worker());
        async fn await_rounds(runtime: &LuminaRuntime, amount: usize) -> MonitorSnapshot {
            tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    let snapshot = runtime.website_monitor.snapshot(None).await.unwrap();
                    if snapshot.rounds.as_ref().unwrap().len() >= amount {
                        break snapshot;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap()
        }
        let first_snapshot = await_rounds(&first, 1).await;
        assert_eq!(first_snapshot.mode, MonitorMode::Repeat);
        assert!(first
            .website_monitor
            .snapshot(Some(first_snapshot.history_id))
            .await
            .unwrap()
            .rounds
            .is_none());
        first.shutdown_tx.send(true).unwrap();
        first_worker.await.unwrap();
        drop(first);

        let restarted = Arc::new(LuminaRuntime::init(folder.clone()).unwrap());
        let restored = restarted.website_monitor.snapshot(None).await.unwrap();
        assert_eq!(restored.config.setup_ids, [setup_id]);
        assert_eq!(restored.config.interval, 30);
        assert_eq!(restored.mode, MonitorMode::Repeat);
        assert_eq!(restored.rounds.unwrap().len(), 1);
        restarted
            .website_monitor
            .with_db(|database| {
                let mut state = load_state(database)?;
                state.next_at = Some(now_ms() - 30_000);
                write_state(database, &state)
            })
            .await
            .unwrap();
        let second_worker = tokio::spawn(Arc::clone(&restarted).website_monitor_worker());
        let second_snapshot = await_rounds(&restarted, 2).await;
        assert_eq!(second_snapshot.mode, MonitorMode::Repeat);
        restarted.website_monitor.stop().await.unwrap();
        restarted.shutdown_tx.send(true).unwrap();
        second_worker.await.unwrap();
        drop(restarted);

        let reopened = WebsiteMonitor::new(folder.join("monitoring.sqlite3"));
        let snapshot = reopened.snapshot(None).await.unwrap();
        assert_eq!(snapshot.mode, MonitorMode::Idle);
        assert_eq!(snapshot.rounds.unwrap().len(), 2);
        drop(reopened);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn a_stopped_run_cannot_write_a_late_round() {
        let folder = std::env::temp_dir().join(format!("lumina-monitor-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let monitor = WebsiteMonitor::new(folder.join("monitoring.sqlite3"));
        monitor
            .configure(config("endpoint".into()), MonitorMode::Once)
            .await
            .unwrap();
        let revision = monitor
            .with_db(|database| Ok(load_state(database)?.revision))
            .await
            .unwrap();
        monitor.stop().await.unwrap();
        monitor
            .save_round(
                revision,
                MonitorRound {
                    id: None,
                    time: now_ms(),
                    results: Vec::new(),
                    error: None,
                },
            )
            .await
            .unwrap();
        let snapshot = monitor.snapshot(None).await.unwrap();
        assert_eq!(snapshot.mode, MonitorMode::Idle);
        assert!(snapshot.rounds.unwrap().is_empty());
        drop(monitor);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
