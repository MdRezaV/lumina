use std::collections::{BTreeMap, HashMap};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::monitor_state::{MonitorConfig, MonitorRound};
use crate::website_monitor::{WebsiteProbe, WebsiteProbeStatus};

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
pub(crate) const RETENTION_MS: i64 = 167 * DAY_MS;
const MAX_BUCKETS: usize = 168;

pub(crate) fn initialize(database: &mut Connection, now: i64) -> rusqlite::Result<()> {
    let version = database.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))?;
    if version == 0 {
        let tx = database.transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS monitor (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                payload TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS rounds (
                id INTEGER PRIMARY KEY,
                website TEXT NOT NULL,
                payload TEXT NOT NULL
            );
            ALTER TABLE rounds RENAME TO legacy_rounds;
            CREATE TABLE rounds (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                website TEXT NOT NULL,
                time INTEGER NOT NULL,
                gap_from INTEGER,
                payload TEXT NOT NULL
            );
            INSERT INTO rounds (id, website, time, payload)
                SELECT id, website, CAST(json_extract(payload, '$.time') AS INTEGER), payload
                FROM legacy_rounds;
            DROP TABLE legacy_rounds;
            CREATE INDEX rounds_time ON rounds(time);
            CREATE INDEX rounds_website_time ON rounds(website, time);
            CREATE INDEX rounds_website_id ON rounds(website, id);
            CREATE INDEX rounds_website_gap ON rounds(website, gap_from) WHERE gap_from IS NOT NULL;
            PRAGMA user_version = 1;",
        )?;
        prune(&tx, now)?;
        tx.commit()?;
    }
    Ok(())
}

pub(crate) fn prune(database: &Connection, now: i64) -> rusqlite::Result<()> {
    database.execute("DELETE FROM rounds WHERE time < ?1", [now - RETENTION_MS])?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistoryRequest {
    website: String,
    edges: Vec<i64>,
    after_id: Option<i64>,
}

impl HistoryRequest {
    fn validate(&self, config: &MonitorConfig, now: i64) -> Result<(), String> {
        if self.website != config.url {
            return Err("The monitored website changed.".into());
        }
        if !(2..=MAX_BUCKETS + 1).contains(&self.edges.len())
            || self.edges[0] < now - RETENTION_MS - 8 * DAY_MS
            || self.edges[self.edges.len() - 1] > now + 8 * DAY_MS
            || self
                .edges
                .windows(2)
                .any(|edge| !(MINUTE_MS..=8 * DAY_MS).contains(&(edge[1].saturating_sub(edge[0]))))
            || self.after_id.is_some_and(|id| id < 0)
        {
            return Err("Select a valid monitoring history range.".into());
        }
        Ok(())
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryBucket {
    success: u32,
    http_errors: u32,
    unreachable: u32,
    offline: u32,
    skipped: u32,
    check_errors: u32,
    latency_count: u32,
    latency_total_ms: u64,
    min_latency_ms: Option<u32>,
    max_latency_ms: Option<u32>,
    unobserved_ms: i64,
    last_error: Option<String>,
}

impl HistoryBucket {
    fn record(&mut self, probe: WebsiteProbe) {
        match probe.status {
            WebsiteProbeStatus::Responding => {
                self.success += 1;
                if let Some(ms) = probe.latency_ms {
                    self.latency_count += 1;
                    self.latency_total_ms += u64::from(ms);
                    self.min_latency_ms = Some(self.min_latency_ms.map_or(ms, |min| min.min(ms)));
                    self.max_latency_ms = Some(self.max_latency_ms.map_or(ms, |max| max.max(ms)));
                }
            }
            WebsiteProbeStatus::HttpError => self.http_errors += 1,
            WebsiteProbeStatus::Unreachable => self.unreachable += 1,
            WebsiteProbeStatus::Disconnected => self.offline += 1,
            WebsiteProbeStatus::Busy => self.skipped += 1,
        }
        if let Some(error) = probe.error {
            self.last_error = Some(error);
        } else if matches!(probe.status, WebsiteProbeStatus::HttpError) {
            self.last_error = probe.status_code.map(|code| format!("HTTP {code}"));
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MonitorHistory {
    history_id: i64,
    series: HashMap<String, BTreeMap<i64, HistoryBucket>>,
}

pub(crate) fn load(
    database: &Connection,
    config: &MonitorConfig,
    request: HistoryRequest,
    now: i64,
) -> Result<MonitorHistory, String> {
    request.validate(config, now)?;
    let from = request.edges[0].max(now - RETENTION_MS);
    let to = request.edges[request.edges.len() - 1];
    let mut history = MonitorHistory {
        history_id: database
            .query_row(
                "SELECT COALESCE(MAX(id), 0) FROM rounds WHERE website = ?1",
                [&request.website],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?,
        series: config
            .setup_ids
            .iter()
            .map(|id| (id.clone(), BTreeMap::new()))
            .collect(),
    };

    let mut consume = |id: i64, time: i64, gap_from: Option<i64>, payload: &str| {
        if id > history.history_id
            || time < from
            || (time >= to && gap_from.is_none_or(|gap| gap >= to))
        {
            return Ok(());
        }
        let round: MonitorRound =
            serde_json::from_str(payload).map_err(|error| error.to_string())?;
        if time < to {
            let index = request.edges.partition_point(|edge| *edge <= time) - 1;
            let key = request.edges[index];
            for probe in round.results {
                if let Some(buckets) = history.series.get_mut(&probe.setup_id) {
                    buckets.entry(key).or_default().record(probe);
                }
            }
            if let Some(error) = round.error {
                for id in &round.setup_ids {
                    if let Some(buckets) = history.series.get_mut(id) {
                        let bucket = buckets.entry(key).or_default();
                        bucket.check_errors += 1;
                        bucket.last_error = Some(error.clone());
                    }
                }
            }
        }
        if let Some(gap_from) = gap_from {
            let start = gap_from.max(from);
            let end = time.min(to);
            if start < end {
                let index = request.edges.partition_point(|edge| *edge <= start) - 1;
                for edge in request.edges[index..]
                    .windows(2)
                    .take_while(|edge| edge[0] < end)
                {
                    let overlap = edge[1].min(end) - edge[0].max(start);
                    for id in &round.setup_ids {
                        if let Some(buckets) = history.series.get_mut(id) {
                            buckets.entry(edge[0]).or_default().unobserved_ms += overlap;
                        }
                    }
                }
            }
        }
        Ok::<_, String>(())
    };

    let full_query = "SELECT id, time, gap_from, payload FROM rounds
            WHERE website = ?1 AND time >= ?2 AND time < ?3
            UNION ALL
            SELECT id, time, gap_from, payload FROM rounds
            WHERE website = ?1 AND time >= ?3 AND gap_from < ?3
            ORDER BY id";
    let delta_query =
        "SELECT id, time, gap_from, payload FROM rounds WHERE website = ?1 AND id > ?2 ORDER BY id";
    let mut query = database
        .prepare(if request.after_id.is_some() {
            delta_query
        } else {
            full_query
        })
        .map_err(|error| error.to_string())?;
    let mut rows = match request.after_id {
        Some(after) => query.query(params![request.website, after]),
        None => query.query(params![request.website, from, to]),
    }
    .map_err(|error| error.to_string())?;

    while let Some(row) = rows.next().map_err(|error| error.to_string())? {
        let (id, time, gap_from, payload) = (|| {
            Ok::<_, rusqlite::Error>((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get_ref(3)?.as_str()?,
            ))
        })()
        .map_err(|error| error.to_string())?;
        consume(id, time, gap_from, payload)?;
    }
    Ok(history)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_daily_history_and_prunes_older_rounds() {
        let mut database = Connection::open_in_memory().unwrap();
        let now = 100 * DAY_MS;
        initialize(&mut database, now).unwrap();
        for age in [29, 90, 166, 168] {
            database.execute(
                "INSERT INTO rounds (website, time, payload) VALUES ('https://example.com/', ?1, '{}')",
                [now - age * DAY_MS],
            ).unwrap();
        }
        prune(&database, now).unwrap();
        let retained: i64 = database
            .query_row("SELECT count(*) FROM rounds", [], |row| row.get(0))
            .unwrap();
        assert_eq!(retained, 3);
    }
}
