//! Learned usage: how often and how recently each item was run, and which
//! query picked it. Persisted as `usage.json`.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::settings::load_json;

/// The weight of a use halves after this many seconds without use (7 days).
pub const HALF_LIFE_SECS: u64 = 7 * 24 * 60 * 60;

/// Usage per item id.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Usage {
    entries: BTreeMap<String, Entry>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    count: u32,
    last_used: u64,
    queries: BTreeMap<String, u32>,
}

impl Usage {
    /// Records that `folded_query` picked `id` at `now` (unix seconds).
    pub fn record(&mut self, id: &str, folded_query: &str, now: u64) {
        let entry = self.entries.entry(id.to_string()).or_default();
        entry.count += 1;
        entry.last_used = entry.last_used.max(now);
        *entry.queries.entry(folded_query.to_string()).or_default() += 1;
    }

    /// The use count of `id`, halved for every 7 days since its last use.
    pub fn weight(&self, id: &str, now: u64) -> f64 {
        self.entries.get(id).map_or(0.0, |e| {
            let age = now.saturating_sub(e.last_used) as f64;
            f64::from(e.count) * 0.5f64.powf(age / HALF_LIFE_SECS as f64)
        })
    }

    /// How often `folded_query` picked `id`.
    pub fn picks(&self, id: &str, folded_query: &str) -> u32 {
        self.entries
            .get(id)
            .and_then(|e| e.queries.get(folded_query))
            .copied()
            .unwrap_or(0)
    }

    /// The most recent use of any item, 0 when there is none.
    pub fn latest(&self) -> u64 {
        self.entries
            .values()
            .map(|e| e.last_used)
            .max()
            .unwrap_or(0)
    }

    /// Every used id, highest weight first (ties by id).
    pub fn most_used(&self, now: u64) -> Vec<&str> {
        let mut ids: Vec<&str> = self.entries.keys().map(String::as_str).collect();
        // Stable sort over ids already in order keeps ties by id.
        ids.sort_by(|a, b| self.weight(b, now).total_cmp(&self.weight(a, now)));
        ids
    }

    /// The non-empty query that picked `id` most often (ties by query).
    pub fn best_query(&self, id: &str) -> Option<&str> {
        let entry = self.entries.get(id)?;
        let mut best: Option<(&str, u32)> = None;
        for (query, &n) in entry.queries.iter().filter(|(q, _)| !q.is_empty()) {
            if best.is_none_or(|(_, most)| n > most) {
                best = Some((query, n));
            }
        }
        best.map(|(query, _)| query)
    }

    /// Loads `path`. A missing file is an empty store; an unreadable or
    /// corrupt one is an empty store plus a warning for the log.
    pub fn load(path: &Path) -> (Usage, Option<String>) {
        load_json(path)
    }

    /// Writes the store to `path` through a temporary file, so a crash never
    /// leaves a half-written file behind.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string(self).map_err(io::Error::other)?)?;
        fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::temp_dir;
    use std::fs;

    const DAY: u64 = 24 * 60 * 60;

    #[test]
    fn records_counts_and_picks_per_query() {
        let mut usage = Usage::default();
        usage.record("app:chrome", "ch", 100);
        assert_eq!(usage.picks("app:chrome", "ch"), 1);
        assert_eq!(usage.picks("app:chrome", "chr"), 0);
        assert_eq!(usage.picks("app:other", "ch"), 0);
        assert_eq!(usage.weight("app:chrome", 100), 1.0);
        assert_eq!(usage.weight("app:other", 100), 0.0);
        usage.record("app:chrome", "ch", 200);
        assert_eq!(usage.picks("app:chrome", "ch"), 2);
        assert_eq!(usage.weight("app:chrome", 200), 2.0);
        assert_eq!(usage.latest(), 200);
    }

    #[test]
    fn weight_halves_after_seven_days_without_use() {
        let mut usage = Usage::default();
        usage.record("a", "a", 1_000);
        usage.record("a", "a", 1_000);
        assert_eq!(HALF_LIFE_SECS, 7 * DAY);
        assert_eq!(usage.weight("a", 1_000 + 7 * DAY), 1.0);
        assert_eq!(usage.weight("a", 1_000 + 14 * DAY), 0.5);
        // A clock that went backwards never inflates the weight.
        assert_eq!(usage.weight("a", 10), 2.0);
    }

    #[test]
    fn most_used_orders_by_weight_then_id() {
        let mut usage = Usage::default();
        assert_eq!(usage.latest(), 0);
        usage.record("b", "b", 40 * DAY);
        usage.record("a", "a", 40 * DAY);
        usage.record("c", "c", 40 * DAY);
        usage.record("c", "c", 40 * DAY);
        usage.record("old", "o", 10 * DAY);
        usage.record("old", "o", 10 * DAY);
        assert_eq!(usage.most_used(40 * DAY), vec!["c", "a", "b", "old"]);
    }

    #[test]
    fn best_query_is_the_non_empty_query_with_most_picks() {
        let mut usage = Usage::default();
        usage.record("a", "", 1);
        usage.record("a", "", 1);
        usage.record("a", "ch", 1);
        usage.record("a", "chr", 1);
        usage.record("a", "chr", 1);
        assert_eq!(usage.best_query("a"), Some("chr"));
        assert_eq!(usage.best_query("missing"), None);
        let mut only_empty = Usage::default();
        only_empty.record("a", "", 1);
        assert_eq!(only_empty.best_query("a"), None);
    }

    #[test]
    fn survives_a_save_and_load_round_trip() {
        let path = temp_dir("usage-round-trip")
            .join("nested")
            .join("usage.json");
        let mut usage = Usage::default();
        usage.record("app:chrome", "ch", 100);
        usage.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            serde_json::json!({"app:chrome": {"count": 1, "lastUsed": 100, "queries": {"ch": 1}}})
        );
        assert_eq!(Usage::load(&path), (usage, None));
    }

    #[test]
    fn a_missing_file_is_an_empty_store_without_a_warning() {
        let path = temp_dir("usage-missing").join("usage.json");
        assert_eq!(Usage::load(&path), (Usage::default(), None));
    }

    #[test]
    fn a_corrupt_file_is_an_empty_store_with_a_warning() {
        let path = temp_dir("usage-corrupt").join("usage.json");
        fs::write(&path, "{ not json").unwrap();
        let (usage, warning) = Usage::load(&path);
        assert_eq!(usage, Usage::default());
        assert!(warning.unwrap().contains("usage.json"));
    }

    #[test]
    fn an_unreadable_file_is_an_empty_store_with_a_warning() {
        let dir = temp_dir("usage-unreadable");
        let (usage, warning) = Usage::load(&dir);
        assert_eq!(usage, Usage::default());
        assert!(warning.is_some());
    }

    #[test]
    fn save_reports_a_path_it_cannot_write() {
        let dir = temp_dir("usage-unwritable");
        assert!(Usage::default().save(&dir).is_err());
        assert!(Usage::default().save(Path::new("")).is_err());
    }
}
