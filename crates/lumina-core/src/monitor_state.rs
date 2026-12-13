use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Local, Offset, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use crate::monitor_history::{self, HistoryRequest, MonitorHistory, RETENTION_MS};
use crate::runtime::LuminaRuntime;
use crate::website_monitor::{parse_website, WebsiteProbe};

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
pub(crate) struct MonitorRound {
    pub time: i64,
    pub results: Vec<WebsiteProbe>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setup_ids: Vec<String>,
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
    last_at: Option<i64>,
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

fn next_scheduled_check(now: i64, interval: u32) -> i64 {
    let period = i64::from(interval) * 1000;
    let offset = Local.timestamp_millis_opt(now).single().map_or(0, |time| {
        i64::from(time.offset().fix().local_minus_utc()) * 1000
    });
    let phase = if interval == 60 { 30_000 } else { 0 };
    let local = now + offset;
    local - (local - phase).rem_euclid(period) + period - offset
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
                let mut conn = Connection::open(path).map_err(|error| error.to_string())?;
                monitor_history::initialize(&mut conn, now_ms())
                    .map_err(|error| error.to_string())?;
                *guard = Some(conn);
            }
            action(guard.as_mut().expect("database initialized"))
        })
        .await
        .map_err(|error| format!("Monitoring database unavailable: {error}"))?
    }

    pub(crate) async fn snapshot(&self) -> Result<MonitorSnapshot, String> {
        let checking = self.checking.load(Ordering::Relaxed);
        self.with_db(move |database| {
            let state = load_state(database)?;
            let latest = database.query_row(
                "SELECT id, time FROM rounds WHERE website = ?1 AND time >= ?2 ORDER BY id DESC LIMIT 1",
                params![state.config.url, now_ms() - RETENTION_MS],
                |row| Ok((row.get(0)?, row.get(1)?)),
            ).optional().map_err(|error| error.to_string())?;
            let (history_id, last_at) = latest.map_or((0, None), |(id, time)| (id, Some(time)));
            Ok(MonitorSnapshot {
                config: state.config,
                mode: state.mode,
                checking: checking && state.mode != MonitorMode::Idle,
                next_at: state.next_at,
                error: state.error,
                history_id,
                last_at,
            })
        }).await
    }

    pub(crate) async fn history(&self, request: HistoryRequest) -> Result<MonitorHistory, String> {
        self.with_db(move |database| {
            let state = load_state(database)?;
            monitor_history::load(database, &state.config, request, now_ms())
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
            state.next_at = match mode {
                MonitorMode::Repeat => Some(next_scheduled_check(now_ms(), state.config.interval)),
                MonitorMode::Once => Some(now_ms()),
                MonitorMode::Idle => None,
            };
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
            let gap_from = state.next_at.filter(|due| {
                state.mode == MonitorMode::Repeat && round.time.saturating_sub(*due) >= period
            });
            state.next_at = if state.mode == MonitorMode::Repeat {
                Some(next_scheduled_check(
                    now_ms().max(round.time),
                    state.config.interval,
                ))
            } else {
                state.mode = MonitorMode::Idle;
                None
            };
            let payload = serde_json::to_string(&round).map_err(|error| error.to_string())?;
            tx.execute(
                "INSERT INTO rounds (website, time, gap_from, payload) VALUES (?1, ?2, ?3, ?4)",
                params![state.config.url, round.time, gap_from, payload],
            )
            .map_err(|error| error.to_string())?;
            write_state(&tx, &state)?;
            tx.commit().map_err(|error| error.to_string())
        })
        .await
    }

    pub(crate) async fn run(&self, runtime: &LuminaRuntime) {
        let mut shutdown = runtime.shutdown_tx.subscribe();
        let mut maintenance_at = 0;
        while !*shutdown.borrow() {
            let maintain = now_ms() >= maintenance_at;
            let state = match self
                .with_db(move |database| {
                    if maintain {
                        monitor_history::prune(database, now_ms())
                            .map_err(|error| error.to_string())?;
                    }
                    load_state(database)
                })
                .await
            {
                Ok(state) => state,
                Err(error) => {
                    eprintln!("Website monitor database: {error}");
                    tokio::select! {
                        _ = shutdown.changed() => break,
                        _ = tokio::time::sleep(Duration::from_secs(15)) => continue,
                    }
                }
            };
            if maintain {
                maintenance_at = now_ms() + 60 * 60 * 1000;
            }
            let Some(due) = state.next_at else {
                tokio::select! {
                    _ = shutdown.changed() => break,
                    _ = self.changed.notified() => continue,
                    _ = tokio::time::sleep(Duration::from_secs(3600)) => continue,
                }
            };
            let remaining = due.saturating_sub(now_ms());
            if remaining > 0 {
                tokio::select! {
                    _ = shutdown.changed() => break,
                    _ = self.changed.notified() => continue,
                    _ = tokio::time::sleep(Duration::from_millis(remaining.min(5_000) as u64)) => continue,
                }
            }

            self.checking.store(true, Ordering::Relaxed);
            let time = now_ms();
            let result = tokio::select! {
                biased;
                _ = shutdown.changed() => None,
                _ = self.changed.notified() => None,
                result = runtime.probe_website(&state.config.url, state.config.setup_ids.clone()) => Some(result),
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
                            time,
                            results,
                            error,
                            setup_ids: state.config.setup_ids,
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

    #[test]
    fn recurring_checks_align_to_clock_boundaries() {
        let sample = 1_734_567_890_123_i64;
        let offset = i64::from(
            Local
                .timestamp_millis_opt(sample)
                .single()
                .unwrap()
                .offset()
                .fix()
                .local_minus_utc(),
        ) * 1000;
        for (interval, phase) in [(15, 0), (30, 0), (60, 30_000), (120, 0), (300, 0)] {
            let next = next_scheduled_check(sample, interval);
            assert!(next > sample && next <= sample + i64::from(interval) * 1000);
            assert_eq!(
                (next + offset - phase).rem_euclid(i64::from(interval) * 1000),
                0
            );
            assert_eq!(
                next_scheduled_check(next, interval),
                next + i64::from(interval) * 1000
            );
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
        first
            .website_monitor
            .with_db(|database| {
                let mut state = load_state(database)?;
                state.next_at = Some(now_ms());
                write_state(database, &state)
            })
            .await
            .unwrap();
        let first_worker = tokio::spawn(Arc::clone(&first).website_monitor_worker());
        async fn await_rounds(runtime: &LuminaRuntime, amount: usize) -> MonitorSnapshot {
            tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    let snapshot = runtime.website_monitor.snapshot().await.unwrap();
                    if snapshot.history_id >= amount as i64 {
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
        first.shutdown_tx.send(true).unwrap();
        first_worker.await.unwrap();
        drop(first);

        let restarted = Arc::new(LuminaRuntime::init(folder.clone()).unwrap());
        let restored = restarted.website_monitor.snapshot().await.unwrap();
        assert_eq!(restored.config.setup_ids, [setup_id]);
        assert_eq!(restored.config.interval, 30);
        assert_eq!(restored.mode, MonitorMode::Repeat);
        assert_eq!(restored.history_id, 1);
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
        let snapshot = reopened.snapshot().await.unwrap();
        assert_eq!(snapshot.mode, MonitorMode::Idle);
        assert_eq!(snapshot.history_id, 2);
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
                    time: now_ms(),
                    results: Vec::new(),
                    error: None,
                    setup_ids: Vec::new(),
                },
            )
            .await
            .unwrap();
        let snapshot = monitor.snapshot().await.unwrap();
        assert_eq!(snapshot.mode, MonitorMode::Idle);
        assert_eq!(snapshot.history_id, 0);
        drop(monitor);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
