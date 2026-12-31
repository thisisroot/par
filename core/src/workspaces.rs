use crate::settings::{atomic_write_json, ParSettings};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const WORKSPACES_VERSION: u32 = 1;
pub const DEFAULT_WORKSPACE_ID: &str = "personal";
pub const WORKSPACES_UPDATED_EVENT: &str = "par:workspaces-updated";
pub const FAVICON_UPDATED_EVENT: &str = "par:favicon-updated";

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

pub const WORKSPACE_ICONS: &[&str] = &[
    "home", "briefcase", "code", "globe", "book", "sparkles", "flame", "compass", "folder",
    "graduation", "heart", "music", "camera", "film", "gamepad", "shopping", "wallet", "chart",
    "rocket", "shield", "star", "sun", "moon", "cloud", "coffee", "leaf", "palette", "wrench",
    "terminal", "users",
];

pub const GROUP_COLORS: &[&str] = &[
    "blue", "teal", "mint", "amber", "coral", "rose", "lavender", "silver",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspaceAppearance {
    pub accent: String,
    pub theme: String, // "dark" | "light" | "system"
    pub background: Option<String>,
}

impl Default for WorkspaceAppearance {
    fn default() -> Self {
        Self {
            accent: "#a5d4ff".into(),
            theme: "dark".into(),
            background: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub order: usize,
    /// `None` = original default WebView2 profile (preserves existing sign-ins).
    /// `Some(hex)` = 32-char lowercase hex representing `[u8; 16]` for `WebviewBuilder::profile_identifier`.
    pub profile_id: Option<String>,
    #[serde(default)]
    pub appearance: WorkspaceAppearance,
    #[serde(default = "default_home_layout_id")]
    pub home_layout_id: String,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub download_folder: Option<String>,
    #[serde(default)]
    pub last_active_tab_id: Option<String>,
}

fn default_home_layout_id() -> String {
    "default".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabGroup {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub folded: bool,
    #[serde(default)]
    pub order: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspacesFile {
    pub version: u32,
    pub active_workspace_id: String,
    pub startup_workspace_id: Option<String>,
    pub workspaces: Vec<Workspace>,
    pub groups: Vec<TabGroup>,
    #[serde(default)]
    pub pending_profile_deletes: Vec<String>,
}

impl Default for WorkspacesFile {
    fn default() -> Self {
        Self {
            version: WORKSPACES_VERSION,
            active_workspace_id: DEFAULT_WORKSPACE_ID.into(),
            startup_workspace_id: None,
            workspaces: vec![default_personal_workspace("#a5d4ff", "dark")],
            groups: Vec::new(),
            pending_profile_deletes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStatePayload {
    pub active_workspace_id: String,
    pub startup_workspace_id: Option<String>,
    pub workspaces: Vec<Workspace>,
    pub groups: Vec<TabGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteProfileAction {
    NoneShared,
    ClearDefaultProfile,
    RemoveIsolatedProfile(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaviconUpdatedPayload {
    pub profile_key: String,
    pub icon_key: String,
    pub data_url: String,
    pub tab_id: String,
}

pub fn default_personal_workspace(accent: &str, theme: &str) -> Workspace {
    Workspace {
        id: DEFAULT_WORKSPACE_ID.into(),
        name: "Personal".into(),
        icon: "home".into(),
        order: 0,
        profile_id: None,
        appearance: WorkspaceAppearance {
            accent: accent.to_string(),
            theme: theme.to_string(),
            background: None,
        },
        home_layout_id: "default".into(),
        default_model: None,
        download_folder: None,
        last_active_tab_id: None,
    }
}

pub fn next_entity_id(prefix: &str) -> String {
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    format!("{prefix}-{:x}-{:x}", ts & 0xFFFF_FFFF, seq)
}

/// Generates a unique 16-byte WebView2 profile identifier as 32 lowercase hex chars.
pub fn generate_profile_id_hex() -> String {
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    // Mix timestamp, process id, and atomic sequence into 16 well-distributed bytes
    let mut a = (nanos as u64) ^ (pid as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut b = ((nanos >> 64) as u64)
        .wrapping_add(seq.wrapping_mul(0xBF58_476D_1CE4_E5B9))
        ^ 0x94D0_49BB_1331_11EB;
    // SplitMix64 finalizer
    a = (a ^ (a >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    a = (a ^ (a >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    a ^= a >> 31;
    b = (b ^ (b >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    b = (b ^ (b >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    b ^= b >> 31;
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    // Set UUID v4 version/variant bits for cleanliness
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    bytes.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn parse_profile_id(hex: &str) -> Option<[u8; 16]> {
    let trimmed = hex.trim();
    if trimmed.len() != 32 || !trimmed.is_ascii() {
        return None;
    }
    let mut out = [0u8; 16];
    for i in 0..16 {
        let byte = u8::from_str_radix(&trimmed[i * 2..i * 2 + 2], 16).ok()?;
        out[i] = byte;
    }
    Some(out)
}

pub fn profile_storage_key(profile_id: Option<&str>) -> String {
    match profile_id {
        Some(hex) if parse_profile_id(hex).is_some() => hex.to_lowercase(),
        _ => "default".into(),
    }
}

pub fn favicon_key_for_url(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    if host.is_empty() {
        return None;
    }
    let sanitized: String = host
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' })
        .take(80)
        .collect();
    Some(sanitized)
}

pub fn favicons_dir_for_profile(data_dir: &Path, profile_key: &str) -> PathBuf {
    data_dir.join("favicons").join(profile_key)
}

pub fn save_favicon_png(
    data_dir: &Path,
    profile_key: &str,
    icon_key: &str,
    png_bytes: &[u8],
) -> Result<String, String> {
    if png_bytes.is_empty() || png_bytes.len() > 65_536 {
        return Err("Favicon size out of bounds".into());
    }
    let dir = favicons_dir_for_profile(data_dir, profile_key);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_key: String = icon_key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '.' || *c == '_')
        .take(80)
        .collect();
    if safe_key.is_empty() {
        return Err("Invalid icon key".into());
    }

    // Evict oldest files if profile exceeds 200 cached favicons
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut files: Vec<(PathBuf, SystemTime)> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let m = e.metadata().ok()?.modified().ok()?;
                Some((p, m))
            })
            .collect();
        if files.len() >= 200 {
            files.sort_by_key(|(_, t)| *t);
            for (old, _) in files.into_iter().take(20) {
                let _ = std::fs::remove_file(old);
            }
        }
    }

    let path = dir.join(format!("{safe_key}.png"));
    std::fs::write(&path, png_bytes).map_err(|e| e.to_string())?;
    Ok(format!("data:image/png;base64,{}", encode_base64(png_bytes)))
}

pub fn load_favicon_data_url(
    data_dir: &Path,
    profile_key: &str,
    icon_key: &str,
) -> Option<String> {
    let safe_key: String = icon_key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '.' || *c == '_')
        .take(80)
        .collect();
    if safe_key.is_empty() {
        return None;
    }
    let path = favicons_dir_for_profile(data_dir, profile_key).join(format!("{safe_key}.png"));
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > 65_536 {
        return None;
    }
    Some(format!("data:image/png;base64,{}", encode_base64(&bytes)))
}

pub fn clear_favicons_for_profile(data_dir: &Path, profile_key: &str) {
    let dir = favicons_dir_for_profile(data_dir, profile_key);
    let _ = std::fs::remove_dir_all(dir);
}

pub fn clear_all_favicons(data_dir: &Path) {
    let _ = std::fs::remove_dir_all(data_dir.join("favicons"));
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    let mut i = 0;
    while i + 3 <= input.len() {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8) | (input[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = (input[i] as u32) << 16;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem == 2 {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push('=');
    }
    out
}

pub fn load_workspaces_from_dir(dir: &Path, settings: &ParSettings) -> (WorkspacesFile, bool, bool) {
    let path = dir.join("workspaces.json");
    if !path.exists() {
        let mut wf = WorkspacesFile::default();
        wf.workspaces = vec![default_personal_workspace(
            &settings.appearance.accent,
            &settings.appearance.theme,
        )];
        wf.active_workspace_id = DEFAULT_WORKSPACE_ID.into();
        let _ = save_workspaces_to_dir(dir, &wf);
        return (wf, false, false);
    }
    let mut read_res = std::fs::read_to_string(&path);
    if read_res.is_err() {
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            read_res = std::fs::read_to_string(&path);
            if read_res.is_ok() {
                break;
            }
        }
    }
    match read_res {
        Ok(raw) => match serde_json::from_str::<WorkspacesFile>(&raw) {
            Ok(mut wf) => {
                wf.version = WORKSPACES_VERSION;
                if wf.workspaces.is_empty() {
                    wf.workspaces.push(default_personal_workspace(
                        &settings.appearance.accent,
                        &settings.appearance.theme,
                    ));
                }
                wf.workspaces.sort_by_key(|w| w.order);
                for (i, w) in wf.workspaces.iter_mut().enumerate() {
                    w.order = i;
                }
                let valid_ws: HashSet<String> =
                    wf.workspaces.iter().map(|w| w.id.clone()).collect();
                if !valid_ws.contains(&wf.active_workspace_id) {
                    wf.active_workspace_id = wf.workspaces[0].id.clone();
                }
                if let Some(ref startup) = wf.startup_workspace_id {
                    if !valid_ws.contains(startup) {
                        wf.startup_workspace_id = None;
                    }
                }
                // Apply configured startup workspace on launch if set
                if let Some(ref startup) = wf.startup_workspace_id {
                    wf.active_workspace_id = startup.clone();
                }
                wf.groups.retain(|g| valid_ws.contains(&g.workspace_id));
                (wf, false, false)
            }
            Err(_) => {
                let bad = dir.join("workspaces.bad.json");
                let _ = std::fs::remove_file(&bad);
                let _ = std::fs::rename(&path, &bad);
                let mut wf = WorkspacesFile::default();
                wf.workspaces = vec![default_personal_workspace(
                    &settings.appearance.accent,
                    &settings.appearance.theme,
                )];
                let _ = save_workspaces_to_dir(dir, &wf);
                (wf, true, false)
            }
        },
        // File exists but could not be read (e.g. locked): keep file untouched and refuse to overwrite it.
        Err(_) => (WorkspacesFile::default(), false, true),
    }
}

pub fn save_workspaces_to_dir(dir: &Path, wf: &WorkspacesFile) -> Result<(), String> {
    atomic_write_json(&dir.join("workspaces.json"), wf)
}

pub struct WorkspaceStore {
    pub data_dir: PathBuf,
    pub file: WorkspacesFile,
    pub damaged_recovered: bool,
    pub read_only_due_to_load_error: bool,
}

impl WorkspaceStore {
    pub fn load(data_dir: PathBuf, settings: &ParSettings) -> Self {
        let (file, damaged_recovered, read_only_due_to_load_error) =
            load_workspaces_from_dir(&data_dir, settings);
        Self {
            data_dir,
            file,
            damaged_recovered,
            read_only_due_to_load_error,
        }
    }

    pub fn save(&self) -> Result<(), String> {
        if self.read_only_due_to_load_error {
            return Err("Workspaces file could not be read at startup; refusing to overwrite existing file".into());
        }
        save_workspaces_to_dir(&self.data_dir, &self.file)
    }

    pub fn payload(&self) -> WorkspaceStatePayload {
        WorkspaceStatePayload {
            active_workspace_id: self.file.active_workspace_id.clone(),
            startup_workspace_id: self.file.startup_workspace_id.clone(),
            workspaces: self.file.workspaces.clone(),
            groups: self.file.groups.clone(),
            warning: if self.read_only_due_to_load_error {
                Some("Workspaces file was unreadable at startup; changes cannot be saved until it is accessible.".into())
            } else {
                None
            },
        }
    }

    pub fn payload_with_warning(&self, warning: Option<String>) -> WorkspaceStatePayload {
        let mut p = self.payload();
        if warning.is_some() {
            p.warning = warning;
        }
        p
    }

    pub fn active_workspace(&self) -> Option<&Workspace> {
        self.file
            .workspaces
            .iter()
            .find(|w| w.id == self.file.active_workspace_id)
            .or_else(|| self.file.workspaces.first())
    }

    pub fn get(&self, id: &str) -> Option<&Workspace> {
        self.file.workspaces.iter().find(|w| w.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Workspace> {
        self.file.workspaces.iter_mut().find(|w| w.id == id)
    }

    pub fn profile_id_for_workspace(&self, workspace_id: &str) -> Option<[u8; 16]> {
        self.get(workspace_id)
            .and_then(|w| w.profile_id.as_deref())
            .and_then(parse_profile_id)
    }

    /// Strict profile lookup that fails closed on a missing workspace or damaged profile ID
    /// instead of silently falling back to Personal's default profile.
    pub fn resolve_profile_id_strict(&self, workspace_id: &str) -> Result<Option<[u8; 16]>, String> {
        let ws = self
            .get(workspace_id)
            .ok_or_else(|| format!("Workspace '{workspace_id}' not found"))?;
        match ws.profile_id.as_deref() {
            None => Ok(None),
            Some(raw) => parse_profile_id(raw)
                .map(Some)
                .ok_or_else(|| {
                    format!(
                        "Workspace '{}' has an invalid profile ID; refusing to open in default accounts",
                        ws.name
                    )
                }),
        }
    }

    pub fn distinct_profiles(&self) -> Result<Vec<(Option<[u8; 16]>, String)>, String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for w in &self.file.workspaces {
            let pid = self.resolve_profile_id_strict(&w.id)?;
            let key = profile_storage_key(w.profile_id.as_deref());
            if seen.insert(key.clone()) {
                out.push((pid, key));
            }
        }
        Ok(out)
    }

    pub fn valid_workspace_ids(&self) -> HashSet<String> {
        self.file.workspaces.iter().map(|w| w.id.clone()).collect()
    }

    pub fn ensure_recovered_workspace(&mut self) -> Result<String, String> {
        if let Some(existing) = self.file.workspaces.iter().find(|w| w.id == "recovered") {
            return Ok(existing.id.clone());
        }
        let ws = Workspace {
            id: "recovered".into(),
            name: "Recovered".into(),
            icon: "folder".into(),
            order: self.file.workspaces.len(),
            // Isolated profile so orphaned tabs never open inside Personal's accounts
            profile_id: Some(generate_profile_id_hex()),
            appearance: WorkspaceAppearance {
                accent: "#f59e0b".into(),
                theme: "dark".into(),
                background: None,
            },
            home_layout_id: "default".into(),
            default_model: None,
            download_folder: None,
            last_active_tab_id: None,
        };
        let prev = self.file.clone();
        self.file.workspaces.push(ws);
        if let Err(e) = self.save() {
            self.file = prev;
            return Err(e);
        }
        Ok("recovered".into())
    }

    pub fn profile_key_for_workspace(&self, workspace_id: &str) -> String {
        let pid = self.get(workspace_id).and_then(|w| w.profile_id.as_deref());
        profile_storage_key(pid)
    }

    pub fn is_profile_shared(&self, profile_id: Option<&str>, exclude_workspace_id: &str) -> bool {
        self.file.workspaces.iter().any(|w| {
            w.id != exclude_workspace_id && w.profile_id.as_deref() == profile_id
        })
    }

    pub fn record_pending_profile_delete(&mut self, hex: String) -> Result<(), String> {
        if !self.file.pending_profile_deletes.contains(&hex) {
            self.file.pending_profile_deletes.push(hex);
            self.save()?;
        }
        Ok(())
    }

    pub fn clear_pending_profile_delete(&mut self, hex: &str) -> Result<(), String> {
        let before = self.file.pending_profile_deletes.len();
        self.file.pending_profile_deletes.retain(|p| p != hex);
        if self.file.pending_profile_deletes.len() != before {
            self.save()?;
        }
        Ok(())
    }

    pub fn pending_profile_deletes(&self) -> Vec<String> {
        self.file.pending_profile_deletes.clone()
    }

    pub fn create_workspace(
        &mut self,
        name: String,
        icon: String,
        accent: String,
        theme: String,
        share_with_workspace_id: Option<String>,
    ) -> Result<Workspace, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Workspace name cannot be empty".into());
        }
        let profile_id = match share_with_workspace_id {
            Some(ref target_id) if !target_id.is_empty() => {
                let target = self
                    .get(target_id)
                    .ok_or_else(|| "Selected workspace to share accounts with not found".to_string())?;
                target.profile_id.clone()
            }
            _ => Some(generate_profile_id_hex()),
        };
        let ws = Workspace {
            id: next_entity_id("ws"),
            name: trimmed.to_string(),
            icon: if WORKSPACE_ICONS.contains(&icon.as_str()) {
                icon
            } else {
                "briefcase".into()
            },
            order: self.file.workspaces.len(),
            profile_id,
            appearance: WorkspaceAppearance {
                accent,
                theme,
                background: None,
            },
            home_layout_id: "default".into(),
            default_model: None,
            download_folder: None,
            last_active_tab_id: None,
        };
        let prev = self.file.clone();
        self.file.workspaces.push(ws.clone());
        if let Err(e) = self.save() {
            self.file = prev;
            return Err(e);
        }
        Ok(ws)
    }

    pub fn duplicate_workspace_layout(&mut self, source_id: &str) -> Result<Workspace, String> {
        let src = self
            .get(source_id)
            .cloned()
            .ok_or_else(|| "Workspace not found".to_string())?;
        let copy = Workspace {
            id: next_entity_id("ws"),
            name: format!("{} copy", src.name),
            icon: src.icon,
            order: self.file.workspaces.len(),
            // Duplicate layout WITHOUT accounts: always a fresh isolated profile
            profile_id: Some(generate_profile_id_hex()),
            appearance: src.appearance,
            home_layout_id: src.home_layout_id,
            default_model: src.default_model,
            download_folder: src.download_folder,
            last_active_tab_id: None,
        };
        let prev = self.file.clone();
        self.file.workspaces.push(copy.clone());
        if let Err(e) = self.save() {
            self.file = prev;
            return Err(e);
        }
        Ok(copy)
    }

    pub fn update_workspace(
        &mut self,
        id: &str,
        name: Option<String>,
        icon: Option<String>,
        accent: Option<String>,
        theme: Option<String>,
        background: Option<Option<String>>,
        default_model: Option<Option<String>>,
        download_folder: Option<Option<String>>,
    ) -> Result<Workspace, String> {
        let ws = self
            .get_mut(id)
            .ok_or_else(|| "Workspace not found".to_string())?;
        if let Some(n) = name {
            let trimmed = n.trim();
            if !trimmed.is_empty() {
                ws.name = trimmed.to_string();
            }
        }
        if let Some(ic) = icon {
            if WORKSPACE_ICONS.contains(&ic.as_str()) {
                ws.icon = ic;
            }
        }
        if let Some(a) = accent {
            ws.appearance.accent = a;
        }
        if let Some(t) = theme {
            ws.appearance.theme = t;
        }
        if let Some(bg) = background {
            ws.appearance.background = bg;
        }
        if let Some(dm) = default_model {
            ws.default_model = dm;
        }
        if let Some(df) = download_folder {
            ws.download_folder = df;
        }
        let updated = ws.clone();
        let _ = self.save();
        Ok(updated)
    }

    pub fn apply_appearance_to_all(&mut self, appearance: WorkspaceAppearance) {
        for ws in &mut self.file.workspaces {
            ws.appearance = appearance.clone();
        }
        let _ = self.save();
    }

    pub fn reorder_workspaces(&mut self, ordered_ids: &[String]) {
        let mut new_list = Vec::with_capacity(self.file.workspaces.len());
        for id in ordered_ids {
            if let Some(pos) = self.file.workspaces.iter().position(|w| &w.id == id) {
                new_list.push(self.file.workspaces.remove(pos));
            }
        }
        new_list.append(&mut self.file.workspaces);
        for (i, w) in new_list.iter_mut().enumerate() {
            w.order = i;
        }
        self.file.workspaces = new_list;
        let _ = self.save();
    }

    pub fn set_active(&mut self, id: &str) -> Result<Workspace, String> {
        let ws = self
            .get(id)
            .cloned()
            .ok_or_else(|| "Workspace not found".to_string())?;
        self.file.active_workspace_id = ws.id.clone();
        let _ = self.save();
        Ok(ws)
    }

    pub fn set_startup_workspace(&mut self, id: Option<String>) {
        if let Some(ref wid) = id {
            if !self.file.workspaces.iter().any(|w| &w.id == wid) {
                return;
            }
        }
        self.file.startup_workspace_id = id;
        let _ = self.save();
    }

    pub fn delete_workspace(&mut self, id: &str) -> Result<(DeleteProfileAction, String), String> {
        if self.file.workspaces.len() <= 1 {
            return Err("Cannot delete the last workspace".into());
        }
        let pos = self
            .file
            .workspaces
            .iter()
            .position(|w| w.id == id)
            .ok_or_else(|| "Workspace not found".to_string())?;
        let prev = self.file.clone();
        let removed = self.file.workspaces.remove(pos);
        for (i, w) in self.file.workspaces.iter_mut().enumerate() {
            w.order = i;
        }
        self.file.groups.retain(|g| g.workspace_id != id);
        if self.file.startup_workspace_id.as_deref() == Some(id) {
            self.file.startup_workspace_id = None;
        }
        if self.file.active_workspace_id == id {
            let next_idx = pos.min(self.file.workspaces.len() - 1);
            self.file.active_workspace_id = self.file.workspaces[next_idx].id.clone();
        }
        let shared = self.is_profile_shared(removed.profile_id.as_deref(), id);
        let action = if shared {
            DeleteProfileAction::NoneShared
        } else {
            match removed.profile_id {
                Some(pid) => DeleteProfileAction::RemoveIsolatedProfile(pid),
                None => DeleteProfileAction::ClearDefaultProfile,
            }
        };
        let next_active = self.file.active_workspace_id.clone();
        if let Err(e) = self.save() {
            self.file = prev;
            return Err(e);
        }
        Ok((action, next_active))
    }

    // --- Tab groups ---

    pub fn create_group(
        &mut self,
        workspace_id: String,
        name: String,
        color: Option<String>,
    ) -> TabGroup {
        let count_in_ws = self
            .file
            .groups
            .iter()
            .filter(|g| g.workspace_id == workspace_id)
            .count();
        let chosen_color = color
            .filter(|c| GROUP_COLORS.contains(&c.as_str()))
            .unwrap_or_else(|| GROUP_COLORS[count_in_ws % GROUP_COLORS.len()].to_string());
        let group = TabGroup {
            id: next_entity_id("grp"),
            workspace_id,
            name: if name.trim().is_empty() {
                "Group".into()
            } else {
                name.trim().to_string()
            },
            color: chosen_color,
            folded: false,
            order: count_in_ws,
        };
        self.file.groups.push(group.clone());
        let _ = self.save();
        group
    }

    pub fn update_group(
        &mut self,
        id: &str,
        name: Option<String>,
        color: Option<String>,
        folded: Option<bool>,
    ) -> Result<TabGroup, String> {
        let g = self
            .file
            .groups
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or_else(|| "Group not found".to_string())?;
        if let Some(n) = name {
            let trimmed = n.trim();
            if !trimmed.is_empty() {
                g.name = trimmed.to_string();
            }
        }
        if let Some(c) = color {
            if GROUP_COLORS.contains(&c.as_str()) {
                g.color = c;
            }
        }
        if let Some(f) = folded {
            g.folded = f;
        }
        let updated = g.clone();
        let _ = self.save();
        Ok(updated)
    }

    pub fn delete_group(&mut self, id: &str) -> Option<TabGroup> {
        let pos = self.file.groups.iter().position(|g| g.id == id)?;
        let removed = self.file.groups.remove(pos);
        let _ = self.save();
        Some(removed)
    }

    pub fn move_group_to_workspace(&mut self, group_id: &str, target_workspace_id: &str) -> Result<(), String> {
        if self.get(target_workspace_id).is_none() {
            return Err("Target workspace not found".into());
        }
        let prev = self.file.clone();
        let g = self
            .file
            .groups
            .iter_mut()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Group not found".to_string())?;
        g.workspace_id = target_workspace_id.to_string();
        if let Err(e) = self.save() {
            self.file = prev;
            return Err(e);
        }
        Ok(())
    }

    pub fn restore_group(&mut self, group: TabGroup) {
        if !self.file.groups.iter().any(|g| g.id == group.id) {
            self.file.groups.push(group);
            let _ = self.save();
        }
    }
}
