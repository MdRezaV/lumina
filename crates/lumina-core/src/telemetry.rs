use std::collections::HashMap;

use chrono::Utc;

use crate::models::NodeReliability;

const MAX_RECENT_SAMPLES: usize = 20;

pub fn record_sample(
    map: &mut HashMap<String, NodeReliability>,
    fingerprint: &str,
    latency_ms: Option<u32>,
) {
    let entry = map
        .entry(fingerprint.to_string())
        .or_insert_with(|| NodeReliability {
            fingerprint: fingerprint.to_string(),
            checks: 0,
            successes: 0,
            avg_latency_ms: None,
            recent_latencies: Vec::new(),
            reliability_score: 0.0,
            last_checked: String::new(),
        });

    entry.checks = entry.checks.saturating_add(1);
    if latency_ms.is_some() {
        entry.successes = entry.successes.saturating_add(1);
    }
    entry.recent_latencies.push(latency_ms);
    if entry.recent_latencies.len() > MAX_RECENT_SAMPLES {
        let excess = entry.recent_latencies.len() - MAX_RECENT_SAMPLES;
        entry.recent_latencies.drain(0..excess);
    }

    let ok_latencies: Vec<u32> = entry.recent_latencies.iter().filter_map(|v| *v).collect();
    entry.avg_latency_ms = if ok_latencies.is_empty() {
        None
    } else {
        let sum: u64 = ok_latencies.iter().map(|v| u64::from(*v)).sum();
        Some((sum / ok_latencies.len() as u64) as u32)
    };

    let uptime_ratio = if entry.checks == 0 {
        0.0
    } else {
        f64::from(entry.successes) / f64::from(entry.checks)
    };
    let base = uptime_ratio * 85.0;
    let latency_bonus = match entry.avg_latency_ms {
        Some(ms) if ms <= 100 => 15.0,
        Some(ms) if ms >= 1000 => 0.0,
        Some(ms) => 15.0 * (1.0 - (f64::from(ms - 100) / 900.0)),
        None => 0.0,
    };
    let raw_score = (base + latency_bonus).clamp(0.0, 100.0);
    entry.reliability_score = (raw_score * 10.0).round() / 10.0;
    entry.last_checked = Utc::now().to_rfc3339();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_samples_caps_window_and_scores_reliability() {
        let mut map = HashMap::new();
        for _ in 0..25 {
            record_sample(&mut map, "fp-fast", Some(50));
        }
        let fast = &map["fp-fast"];
        assert_eq!(fast.checks, 25);
        assert_eq!(fast.successes, 25);
        assert_eq!(fast.recent_latencies.len(), 20);
        assert_eq!(fast.avg_latency_ms, Some(50));
        assert_eq!(fast.reliability_score, 100.0);

        record_sample(&mut map, "fp-flaky", Some(200));
        record_sample(&mut map, "fp-flaky", None);
        let flaky = &map["fp-flaky"];
        assert_eq!(flaky.checks, 2);
        assert_eq!(flaky.successes, 1);
        assert!(flaky.reliability_score < 60.0);
    }
}
