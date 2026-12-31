use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_VISITS_PER_PROFILE: usize = 5_000;
pub const MAX_VISIT_AGE_MS: u64 = 90 * 24 * 60 * 60 * 1000;
const HALF_LIFE_MS: f64 = 14.0 * 24.0 * 60.0 * 60.0 * 1000.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisitEntry {
    pub url: String,
    pub title: String,
    pub visit_count: u32,
    pub typed_count: u32,
    pub last_visit_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct VisitsFile {
    version: u32,
    entries: Vec<VisitEntry>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn sanitize_profile_key(profile_key: &str) -> String {
    let cleaned: String = profile_key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "default".into()
    } else {
        cleaned
    }
}

/// Sanitizes a URL before storing in local visit history:
/// - Rejects non-http(s) (`par://`, `file://`, `about:`, `javascript:`, etc.)
/// - Rejects URLs containing username or password
/// - Drops `#fragment`
/// - Strips the entire query string when any parameter name contains a sensitive key
///   (`token`, `code`, `state`, `key`, `sig`, `session`, `auth`, `password`)
pub fn sanitize_visit_url(raw: &str) -> Option<String> {
    let mut u = url::Url::parse(raw.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    if !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    u.set_fragment(None);

    const SENSITIVE_PARAMS: &[&str] = &[
        "token",
        "code",
        "state",
        "key",
        "sig",
        "session",
        "auth",
        "password",
    ];
    let has_sensitive_param = u.query_pairs().any(|(k, _)| {
        let kl = k.to_ascii_lowercase();
        SENSITIVE_PARAMS.iter().any(|p| kl == *p || kl.contains(p))
    });
    if has_sensitive_param {
        u.set_query(None);
    }

    Some(u.to_string())
}

fn visit_strength(e: &VisitEntry, now: u64) -> f64 {
    let age = now.saturating_sub(e.last_visit_ms) as f64;
    let decay = 0.5_f64.powf(age / HALF_LIFE_MS);
    let base = (e.typed_count as f64) * 3.0 + (e.visit_count as f64).max(1.0);
    base * decay
}

pub struct VisitsStore {
    data_dir: PathBuf,
    by_profile: HashMap<String, Vec<VisitEntry>>,
    dirty_profiles: HashMap<String, bool>,
    pending_typed: HashMap<String, u64>,
}

impl VisitsStore {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            by_profile: HashMap::new(),
            dirty_profiles: HashMap::new(),
            pending_typed: HashMap::new(),
        }
    }

    /// Marks the next completed navigation on `tab_id` as user-typed.
    pub fn mark_pending_typed(&mut self, tab_id: &str) {
        self.pending_typed.insert(tab_id.to_string(), now_ms());
    }

    /// Consumes and returns whether `tab_id` has a recent pending typed navigation (within 30s).
    pub fn take_pending_typed(&mut self, tab_id: &str) -> bool {
        let Some(ts) = self.pending_typed.remove(tab_id) else {
            return false;
        };
        now_ms().saturating_sub(ts) <= 30_000
    }

    fn file_path(&self, profile_key: &str) -> PathBuf {
        self.data_dir
            .join("visits")
            .join(format!("{}.json", sanitize_profile_key(profile_key)))
    }

    fn ensure_loaded(&mut self, profile_key: &str) {
        let key = sanitize_profile_key(profile_key);
        if self.by_profile.contains_key(&key) {
            return;
        }
        let path = self.file_path(&key);
        let entries = match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str::<VisitsFile>(&raw)
                .map(|f| f.entries)
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        self.by_profile.insert(key, entries);
    }

    fn prune(entries: &mut Vec<VisitEntry>, now: u64) {
        let cutoff = now.saturating_sub(MAX_VISIT_AGE_MS);
        entries.retain(|e| e.last_visit_ms >= cutoff);
        if entries.len() > MAX_VISITS_PER_PROFILE {
            entries.sort_by(|a, b| {
                visit_strength(b, now)
                    .partial_cmp(&visit_strength(a, now))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            entries.truncate(MAX_VISITS_PER_PROFILE);
        }
    }

    pub fn list(&mut self, profile_key: &str) -> Vec<VisitEntry> {
        let key = sanitize_profile_key(profile_key);
        self.ensure_loaded(&key);
        let now = now_ms();
        if let Some(list) = self.by_profile.get_mut(&key) {
            let before = list.len();
            Self::prune(list, now);
            if list.len() != before {
                self.dirty_profiles.insert(key.clone(), true);
            }
            return list.clone();
        }
        Vec::new()
    }

    pub fn record_visit(&mut self, profile_key: &str, raw_url: &str, title: &str, typed: bool) -> bool {
        let Some(clean_url) = sanitize_visit_url(raw_url) else {
            return false;
        };
        let key = sanitize_profile_key(profile_key);
        self.ensure_loaded(&key);
        let now = now_ms();
        let clean_title = title.trim().chars().take(200).collect::<String>();

        let list = self.by_profile.entry(key.clone()).or_default();
        if let Some(existing) = list.iter_mut().find(|e| e.url == clean_url) {
            existing.visit_count = existing.visit_count.saturating_add(1);
            if typed {
                existing.typed_count = existing.typed_count.saturating_add(1);
            }
            if !clean_title.is_empty() {
                existing.title = clean_title;
            }
            existing.last_visit_ms = now;
        } else {
            list.push(VisitEntry {
                url: clean_url,
                title: clean_title,
                visit_count: 1,
                typed_count: if typed { 1 } else { 0 },
                last_visit_ms: now,
            });
        }
        Self::prune(list, now);
        self.dirty_profiles.insert(key, true);
        true
    }

    pub fn remove_visit(&mut self, profile_key: &str, raw_url: &str) -> bool {
        let key = sanitize_profile_key(profile_key);
        self.ensure_loaded(&key);
        let clean = sanitize_visit_url(raw_url).unwrap_or_else(|| raw_url.to_string());
        if let Some(list) = self.by_profile.get_mut(&key) {
            let before = list.len();
            list.retain(|e| e.url != raw_url && e.url != clean);
            if list.len() != before {
                self.dirty_profiles.insert(key, true);
                return true;
            }
        }
        false
    }

    pub fn clear_for_profile(&mut self, profile_key: &str, since_ms: Option<u64>) {
        let key = sanitize_profile_key(profile_key);
        self.ensure_loaded(&key);
        if let Some(cutoff) = since_ms {
            if let Some(list) = self.by_profile.get_mut(&key) {
                list.retain(|e| e.last_visit_ms < cutoff);
                self.dirty_profiles.insert(key.clone(), true);
            }
        } else {
            self.by_profile.insert(key.clone(), Vec::new());
            self.dirty_profiles.insert(key.clone(), true);
        }
        self.flush_profile(&key);
    }

    pub fn delete_profile_file(&mut self, profile_key: &str) {
        let key = sanitize_profile_key(profile_key);
        self.by_profile.remove(&key);
        self.dirty_profiles.remove(&key);
        let path = self.file_path(&key);
        let _ = fs::remove_file(path);
    }

    pub fn clear_all(&mut self, since_ms: Option<u64>) {
        let dir = self.data_dir.join("visits");
        if since_ms.is_none() {
            self.by_profile.clear();
            self.dirty_profiles.clear();
            if let Ok(rd) = fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    let _ = fs::remove_file(entry.path());
                }
            }
            return;
        }
        // Load all existing profile files on disk so we can time-filter them accurately
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.flatten() {
                if let Some(stem) = entry.path().file_stem().and_then(|s| s.to_str()) {
                    self.clear_for_profile(stem, since_ms);
                }
            }
        }
        let keys: Vec<String> = self.by_profile.keys().cloned().collect();
        for k in keys {
            self.clear_for_profile(&k, since_ms);
        }
    }

    /// Takes a snapshot of all dirty profiles for background atomic persistence.
    pub fn take_dirty_snapshots(&mut self) -> Vec<(PathBuf, Vec<VisitEntry>)> {
        let mut out = Vec::new();
        let dirty_keys: Vec<String> = self
            .dirty_profiles
            .drain()
            .filter_map(|(k, d)| if d { Some(k) } else { None })
            .collect();
        for k in dirty_keys {
            let path = self.file_path(&k);
            let entries = self.by_profile.get(&k).cloned().unwrap_or_default();
            out.push((path, entries));
        }
        out
    }

    pub fn flush_profile(&mut self, profile_key: &str) {
        let key = sanitize_profile_key(profile_key);
        self.dirty_profiles.remove(&key);
        let path = self.file_path(&key);
        let entries = self.by_profile.get(&key).cloned().unwrap_or_default();
        let _ = write_visits_atomic(&path, &entries);
    }

    pub fn flush_all(&mut self) {
        for (path, entries) in self.take_dirty_snapshots() {
            let _ = write_visits_atomic(&path, &entries);
        }
    }
}

pub fn write_visits_atomic(path: &Path, entries: &[VisitEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create visits dir failed: {e}"))?;
    }
    let payload = VisitsFile {
        version: 1,
        entries: entries.to_vec(),
    };
    let json = serde_json::to_string(&payload).map_err(|e| format!("serialize visits failed: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("write temp visits failed: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename visits failed: {e}"))?;
    Ok(())
}

pub fn time_range_to_since_ms(time_range: &str) -> Option<u64> {
    let now = now_ms();
    match time_range {
        "hour" | "1h" => Some(now.saturating_sub(60 * 60 * 1000)),
        "day" | "24h" => Some(now.saturating_sub(24 * 60 * 60 * 1000)),
        "week" | "7d" => Some(now.saturating_sub(7 * 24 * 60 * 60 * 1000)),
        "month" | "30d" => Some(now.saturating_sub(30 * 24 * 60 * 60 * 1000)),
        _ => None, // "all"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_url_filters_schemes_credentials_fragments_and_sensitive_params() {
        assert_eq!(sanitize_visit_url("par://home"), None);
        assert_eq!(sanitize_visit_url("file:///C:/secret.txt"), None);
        assert_eq!(sanitize_visit_url("https://user:pass@example.com/a"), None);
        assert_eq!(
            sanitize_visit_url("https://github.com/thisisroot/par#readme"),
            Some("https://github.com/thisisroot/par".into())
        );
        assert_eq!(
            sanitize_visit_url("https://app.example/cb?code=abc123&state=xyz"),
            Some("https://app.example/cb".into())
        );
        assert_eq!(
            sanitize_visit_url("https://app.example/reset?auth_token=secret"),
            Some("https://app.example/reset".into())
        );
        assert_eq!(
            sanitize_visit_url("https://docs.example/search?q=rust"),
            Some("https://docs.example/search?q=rust".into())
        );
    }

    #[test]
    fn visits_store_isolates_profiles_recovers_damage_and_clears() {
        let dir = std::env::temp_dir().join(format!("par-visits-test-{}", now_ms()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("visits")).unwrap();
        // Damaged file must recover to empty without crashing
        fs::write(dir.join("visits").join("p1.json"), "{broken json").unwrap();

        let mut store = VisitsStore::new(dir.clone());
        assert!(store.list("p1").is_empty());

        store.record_visit("p1", "https://github.com/thisisroot/par#top", "Par", true);
        store.record_visit("p2", "https://work.internal/board", "Work", false);
        store.flush_all();

        // Reload from disk in fresh instance
        let mut store2 = VisitsStore::new(dir.clone());
        assert_eq!(store2.list("p1").len(), 1);
        assert_eq!(store2.list("p1")[0].typed_count, 1);
        assert_eq!(store2.list("p2").len(), 1);
        assert_ne!(store2.list("p1")[0].url, store2.list("p2")[0].url);

        store2.clear_for_profile("p1", None);
        let mut store3 = VisitsStore::new(dir.clone());
        assert!(store3.list("p1").is_empty());
        assert_eq!(store3.list("p2").len(), 1);

        // Pending typed flag is consumed exactly once
        store3.mark_pending_typed("tab-1");
        assert!(store3.take_pending_typed("tab-1"));
        assert!(!store3.take_pending_typed("tab-1"));

        let _ = fs::remove_dir_all(&dir);
    }
}
