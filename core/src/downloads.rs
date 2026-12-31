use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DOWNLOADS_UPDATED_EVENT: &str = "par://downloads-updated";
pub const DOWNLOAD_DONE_EVENT: &str = "par://download-done";

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub file_name: String,
    pub file_path: String,
    pub url: String,
    pub site: String,
    /// "active" | "paused" | "completed" | "failed" | "interrupted" | "cancelled"
    pub state: String,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub started_ms: u64,
    pub finished_ms: Option<u64>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub is_dangerous_ext: bool,
    #[serde(default = "default_true")]
    pub file_exists: bool,
    #[serde(default)]
    pub workspace_id: Option<String>,
}

pub fn is_retryable_state(state: &str) -> bool {
    matches!(state, "failed" | "interrupted" | "cancelled")
}

pub fn is_dangerous_extension(file_name: &str) -> bool {
    let lower = file_name.trim().trim_end_matches('.').to_ascii_lowercase();
    for ext in [
        ".exe", ".msi", ".msp", ".msix", ".appx", ".bat", ".cmd", ".ps1", ".psm1", ".psd1",
        ".js", ".jse", ".vbs", ".vbe", ".wsf", ".wsh", ".lnk", ".url", ".scr", ".com", ".pif",
        ".reg", ".hta", ".jar", ".cpl", ".msc", ".inf", ".iso", ".img", ".vhd", ".vhdx",
        ".chm", ".dll", ".sys", ".drv", ".sh", ".py", ".pyw",
    ] {
        if lower.ends_with(ext) {
            return true;
        }
    }
    false
}

pub fn sanitize_file_name(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("download")
        .trim();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let upper = cleaned.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or("");
    let reserved = matches!(
        stem,
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    );
    if cleaned.is_empty() || reserved {
        format!("download_{}", cleaned)
    } else {
        cleaned
    }
}

pub fn unique_download_path(dir: &Path, raw_name: &str) -> PathBuf {
    let clean = sanitize_file_name(raw_name);
    let candidate = dir.join(&clean);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(&clean);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("download");
    let ext = p.extension().and_then(|s| s.to_str());
    for i in 1..1000 {
        let name = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        let next = dir.join(name);
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem}_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()))
}

pub struct DownloadStore {
    pub data_dir: PathBuf,
    pub items: Vec<DownloadItem>,
}

impl DownloadStore {
    pub fn load_from_dir(data_dir: PathBuf) -> Self {
        let path = data_dir.join("downloads.json");
        let mut items: Vec<DownloadItem> = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        // Any active/paused downloads left over from a previous run become Interrupted
        let mut changed = false;
        for item in &mut items {
            if item.state == "active" || item.state == "paused" {
                item.state = "interrupted".into();
                changed = true;
            }
            item.is_dangerous_ext = is_dangerous_extension(&item.file_name);
        }
        let store = Self { data_dir, items };
        if changed {
            let _ = store.save();
        }
        store
    }

    pub fn save(&self) -> Result<(), String> {
        let _ = fs::create_dir_all(&self.data_dir);
        let path = self.data_dir.join("downloads.json");
        let tmp = self.data_dir.join("downloads.json.tmp");
        let json = serde_json::to_string_pretty(&self.items).map_err(|e| e.to_string())?;
        fs::write(&tmp, json).map_err(|e| e.to_string())?;
        if fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&path);
            fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn upsert(&mut self, item: DownloadItem, persist: bool) {
        if let Some(existing) = self.items.iter_mut().find(|i| i.id == item.id) {
            *existing = item;
        } else {
            self.items.insert(0, item);
        }
        if persist {
            let _ = self.save();
        }
    }

    pub fn update_progress(&mut self, id: &str, received: u64, total: Option<u64>) -> bool {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.received_bytes = received;
            if total.is_some() {
                item.total_bytes = total;
            }
            return true;
        }
        false
    }

    pub fn update_state(
        &mut self,
        id: &str,
        state: &str,
        received: Option<u64>,
        total: Option<u64>,
        error: Option<String>,
        finished_ms: Option<u64>,
    ) -> bool {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.state = state.to_string();
            if let Some(r) = received {
                item.received_bytes = r;
            }
            if total.is_some() {
                item.total_bytes = total;
            }
            item.error = error;
            if finished_ms.is_some() {
                item.finished_ms = finished_ms;
            }
            let _ = self.save();
            return true;
        }
        false
    }

    pub fn refresh_exists(&mut self) {
        for item in &mut self.items {
            if item.state == "completed" {
                item.file_exists = Path::new(&item.file_path).exists();
            } else {
                item.file_exists = true;
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&DownloadItem> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        self.items.retain(|i| i.id != id);
        self.save()
    }

    pub fn clear_finished(&mut self) -> Result<(), String> {
        self.items.retain(|i| i.state == "active" || i.state == "paused");
        self.save()
    }
}

pub fn default_downloads_dir(configured: &str) -> PathBuf {
    if !configured.trim().is_empty() {
        return PathBuf::from(configured.trim());
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile).join("Downloads");
    }
    std::env::temp_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_reserved_and_traversal_names_and_flags_executables() {
        assert_eq!(sanitize_file_name("../../evil.exe"), "evil.exe");
        assert!(sanitize_file_name("CON.txt").starts_with("download_"));
        assert!(is_dangerous_extension("setup.EXE"));
        assert!(is_dangerous_extension("script.ps1"));
        assert!(!is_dangerous_extension("report.pdf"));
        assert!(is_retryable_state("failed"));
        assert!(is_retryable_state("interrupted"));
        assert!(is_retryable_state("cancelled"));
        assert!(!is_retryable_state("active"));
        assert!(!is_retryable_state("paused"));
        assert!(!is_retryable_state("completed"));
    }
}
