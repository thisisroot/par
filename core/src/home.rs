use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeStyle {
    #[serde(default = "default_bg")]
    pub background: String, // "feathers" | "solid" | "gradient" | "image" | "folder"
    #[serde(default = "default_bg_color")]
    pub background_color: String,
    #[serde(default = "default_grad_from")]
    pub gradient_from: String,
    #[serde(default = "default_grad_to")]
    pub gradient_to: String,
    #[serde(default)]
    pub image_path: String,
    #[serde(default)]
    pub folder_path: String,
    #[serde(default)]
    pub blur: u8,
    #[serde(default = "default_dim")]
    pub dim: u8,
    #[serde(default = "default_glass")]
    pub tile_glass: u8,
    #[serde(default = "default_corner")]
    pub corner_size: u8,
    #[serde(default = "default_gap")]
    pub gap: u8,
    #[serde(default = "default_row_height")]
    pub row_height: u16,
    #[serde(default = "default_content_width")]
    pub content_width: String, // "compact" | "normal" | "wide" | "full"
    #[serde(default = "default_true")]
    pub show_greeting: bool,
    #[serde(default)]
    pub greeting_text: String,
    #[serde(default = "default_text_size")]
    pub text_size: String, // "sm" | "md" | "lg"
    #[serde(default)]
    pub leave_empty_spaces: bool,
}

fn default_bg() -> String { "feathers".into() }
fn default_bg_color() -> String { "#111216".into() }
fn default_grad_from() -> String { "#141824".into() }
fn default_grad_to() -> String { "#1a1426".into() }
fn default_dim() -> u8 { 20 }
fn default_glass() -> u8 { 65 }
fn default_corner() -> u8 { 16 }
fn default_gap() -> u8 { 14 }
fn default_row_height() -> u16 { 84 }
fn default_content_width() -> String { "wide".into() }
fn default_true() -> bool { true }
fn default_text_size() -> String { "md".into() }

impl Default for HomeStyle {
    fn default() -> Self {
        Self {
            background: default_bg(),
            background_color: default_bg_color(),
            gradient_from: default_grad_from(),
            gradient_to: default_grad_to(),
            image_path: String::new(),
            folder_path: String::new(),
            blur: 0,
            dim: default_dim(),
            tile_glass: default_glass(),
            corner_size: default_corner(),
            gap: default_gap(),
            row_height: default_row_height(),
            content_width: default_content_width(),
            show_greeting: true,
            greeting_text: String::new(),
            text_size: default_text_size(),
            leave_empty_spaces: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileStyle {
    #[serde(default = "default_true")]
    pub show_title: bool,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub accent: String,
    #[serde(default = "default_surface")]
    pub surface: String, // "glass" | "solid" | "clear"
    #[serde(default = "default_text_size")]
    pub text_size: String, // "sm" | "md" | "lg"
    #[serde(default = "default_align")]
    pub align: String, // "left" | "center"
}

impl Default for TileStyle {
    fn default() -> Self {
        Self {
            show_title: true,
            title: String::new(),
            accent: String::new(),
            surface: default_surface(),
            text_size: default_text_size(),
            align: default_align(),
        }
    }
}

fn default_surface() -> String { "glass".into() }
fn default_align() -> String { "left".into() }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeTile {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    #[serde(default)]
    pub style: TileStyle,
    #[serde(default)]
    pub config: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stack: Vec<HomeTile>,
    #[serde(default)]
    pub stack_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomePage {
    pub id: String,
    pub name: String,
    /// Keys: "wide" (12 cols), "medium" (8 cols), "narrow" (4 cols).
    /// Missing widths are derived on the fly in UI and not saved.
    #[serde(default)]
    pub layouts: HashMap<String, Vec<HomeTile>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    pub id: String,
    pub list_id: String,
    pub text: String,
    pub done: bool,
    #[serde(default)]
    pub due_date: Option<String>, // YYYY-MM-DD
    #[serde(default)]
    pub repeat: Option<String>, // "daily" | "weekly" | "monthly" | None
    #[serde(default)]
    pub order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoList {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteItem {
    pub id: String,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub color: String,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeStoreData {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_active_page")]
    pub active_page_id: String,
    #[serde(default)]
    pub style: HomeStyle,
    #[serde(default)]
    pub pages: Vec<HomePage>,
    #[serde(default)]
    pub todo_lists: Vec<TodoList>,
    #[serde(default)]
    pub todos: Vec<TodoItem>,
    #[serde(default)]
    pub notes: Vec<NoteItem>,
}

fn default_version() -> u32 { 1 }
fn default_active_page() -> String { "calm".into() }

fn tile(id: &str, kind: &str, x: u32, y: u32, w: u32, h: u32, config: Value) -> HomeTile {
    HomeTile {
        id: id.into(),
        kind: kind.into(),
        x,
        y,
        w,
        h,
        style: TileStyle::default(),
        config,
        stack: Vec::new(),
        stack_index: 0,
    }
}

pub fn default_home_data() -> HomeStoreData {
    let default_shortcuts = serde_json::json!({
        "items": [
            { "name": "GitHub", "url": "https://github.com" },
            { "name": "YouTube", "url": "https://youtube.com" },
            { "name": "Gmail", "url": "https://mail.google.com" },
            { "name": "DuckDuckGo", "url": "https://duckduckgo.com" }
        ]
    });

    // Calm: matches Par's classic calm Home
    let mut calm_layouts = HashMap::new();
    calm_layouts.insert(
        "wide".into(),
        vec![
            tile("calm-greeting", "greeting", 2, 0, 8, 2, serde_json::json!({})),
            tile("calm-search", "search", 2, 2, 8, 1, serde_json::json!({})),
            tile("calm-shortcuts", "shortcuts", 2, 3, 8, 2, default_shortcuts.clone()),
            tile("calm-ai", "ask-ai", 2, 5, 8, 1, serde_json::json!({})),
        ],
    );

    // My day: rich daily dashboard
    let mut my_day_layouts = HashMap::new();
    my_day_layouts.insert(
        "wide".into(),
        vec![
            tile("md-greeting", "greeting", 0, 0, 8, 2, serde_json::json!({})),
            tile("md-clock", "clock", 8, 0, 4, 2, serde_json::json!({ "style": "digital", "showDate": true })),
            tile("md-search", "search", 0, 2, 12, 1, serde_json::json!({})),
            tile("md-meetings", "meetings", 0, 3, 4, 3, serde_json::json!({})),
            tile("md-agenda", "agenda", 4, 3, 4, 3, serde_json::json!({ "days": 3 })),
            tile("md-todo", "todo", 8, 3, 4, 3, serde_json::json!({ "listId": "default" })),
            tile("md-shortcuts", "shortcuts", 0, 6, 4, 2, default_shortcuts.clone()),
            tile("md-notes", "notes", 4, 6, 4, 2, serde_json::json!({})),
            tile("md-focus", "focus", 8, 6, 4, 2, serde_json::json!({ "workMin": 25, "breakMin": 5 })),
        ],
    );

    // Work: productivity-focused layout
    let mut work_layouts = HashMap::new();
    work_layouts.insert(
        "wide".into(),
        vec![
            tile("wk-search", "search", 0, 0, 8, 1, serde_json::json!({})),
            tile("wk-ai", "ask-ai", 8, 0, 4, 1, serde_json::json!({})),
            tile("wk-meetings", "meetings", 0, 1, 4, 3, serde_json::json!({})),
            tile("wk-agenda", "agenda", 4, 1, 4, 3, serde_json::json!({ "days": 5 })),
            tile("wk-world", "world-clocks", 8, 1, 4, 2, serde_json::json!({
                "cities": [
                    { "label": "London", "tz": "Europe/London" },
                    { "label": "New York", "tz": "America/New_York" },
                    { "label": "Tokyo", "tz": "Asia/Tokyo" }
                ]
            })),
            tile("wk-continue", "continue", 8, 3, 4, 3, serde_json::json!({ "count": 5 })),
            tile("wk-todo", "todo", 0, 4, 4, 2, serde_json::json!({ "listId": "default" })),
            tile("wk-shortcuts", "shortcuts", 4, 4, 4, 2, default_shortcuts),
        ],
    );

    // Empty: clean slate
    let mut empty_layouts = HashMap::new();
    empty_layouts.insert("wide".into(), Vec::new());

    HomeStoreData {
        version: 1,
        active_page_id: "calm".into(),
        style: HomeStyle::default(),
        pages: vec![
            HomePage { id: "calm".into(), name: "Calm".into(), layouts: calm_layouts },
            HomePage { id: "my-day".into(), name: "My day".into(), layouts: my_day_layouts },
            HomePage { id: "work".into(), name: "Work".into(), layouts: work_layouts },
            HomePage { id: "empty".into(), name: "Empty".into(), layouts: empty_layouts },
        ],
        todo_lists: vec![TodoList { id: "default".into(), name: "Tasks".into() }],
        todos: Vec::new(),
        notes: vec![NoteItem {
            id: "note-1".into(),
            title: "Quick note".into(),
            body: String::new(),
            color: String::new(),
            updated_ms: 0,
        }],
    }
}

const MAX_IMPORT_BYTES: usize = 2 * 1024 * 1024;
const MAX_PAGES: usize = 20;
const MAX_TILES_PER_LAYOUT: usize = 100;
const MAX_TODOS: usize = 500;
const MAX_NOTES: usize = 100;

const KNOWN_WIDGET_TYPES: &[&str] = &[
    "meetings",
    "agenda",
    "month",
    "search",
    "shortcuts",
    "clock",
    "world-clocks",
    "todo",
    "notes",
    "focus",
    "countdown",
    "ask-ai",
    "continue",
    "downloads",
    "greeting",
    "calculator",
    "day-progress",
    "quote",
    "habits",
    "par-status",
];

pub struct HomeStore {
    pub data_dir: PathBuf,
    pub current: HomeStoreData,
    pub read_only_due_to_lock: bool,
    pub loaded_from_backup: bool,
}

impl HomeStore {
    pub fn load_from_dir(data_dir: PathBuf) -> Self {
        let primary = data_dir.join("home-layouts.json");
        let backup = data_dir.join("home-layouts.bak.json");

        if primary.exists() {
            // Try reading primary with one short retry in case of transient lock
            let mut raw_res = fs::read_to_string(&primary);
            if raw_res.is_err() {
                std::thread::sleep(std::time::Duration::from_millis(60));
                raw_res = fs::read_to_string(&primary);
            }
            match raw_res {
                Ok(raw) => match serde_json::from_str::<HomeStoreData>(&raw) {
                    Ok(mut parsed) => {
                        if parsed.pages.is_empty() {
                            parsed.pages = default_home_data().pages;
                        }
                        return Self {
                            data_dir,
                            current: parsed,
                            read_only_due_to_lock: false,
                            loaded_from_backup: false,
                        };
                    }
                    Err(_) => {
                        // Preserve damaged primary so user never loses it
                        let damaged = data_dir.join("home-layouts.damaged.json");
                        if !damaged.exists() {
                            let _ = fs::copy(&primary, &damaged);
                        }
                        // Damaged primary: fall back to backup if valid
                        if let Ok(bak_raw) = fs::read_to_string(&backup) {
                            if let Ok(parsed) = serde_json::from_str::<HomeStoreData>(&bak_raw) {
                                return Self {
                                    data_dir,
                                    current: parsed,
                                    read_only_due_to_lock: false,
                                    loaded_from_backup: true,
                                };
                            }
                        }
                        // Both primary and backup are damaged: refuse to overwrite them with defaults
                        return Self {
                            data_dir,
                            current: default_home_data(),
                            read_only_due_to_lock: true,
                            loaded_from_backup: false,
                        };
                    }
                },
                Err(_) => {
                    // File exists but cannot be read (locked): never overwrite it!
                    return Self {
                        data_dir,
                        current: default_home_data(),
                        read_only_due_to_lock: true,
                        loaded_from_backup: false,
                    };
                }
            }
        }

        // Primary missing: try backup before defaults
        if backup.exists() {
            if let Ok(bak_raw) = fs::read_to_string(&backup) {
                if let Ok(parsed) = serde_json::from_str::<HomeStoreData>(&bak_raw) {
                    return Self {
                        data_dir,
                        current: parsed,
                        read_only_due_to_lock: false,
                        loaded_from_backup: true,
                    };
                }
            }
        }

        Self {
            data_dir,
            current: default_home_data(),
            read_only_due_to_lock: false,
            loaded_from_backup: false,
        }
    }

    pub fn save(&mut self) -> Result<(), String> {
        if self.read_only_due_to_lock {
            return Err("Home layout file was damaged or locked at startup; refusing to overwrite.".into());
        }
        let _ = fs::create_dir_all(&self.data_dir);
        let primary = self.data_dir.join("home-layouts.json");
        let backup = self.data_dir.join("home-layouts.bak.json");
        let tmp = self.data_dir.join("home-layouts.json.tmp");

        let json = serde_json::to_string_pretty(&self.current).map_err(|e| e.to_string())?;
        fs::write(&tmp, &json).map_err(|e| e.to_string())?;

        // Keep one backup of the previous GOOD file (never overwrite backup with a damaged primary)
        if primary.exists() && !self.loaded_from_backup {
            let _ = fs::copy(&primary, &backup);
        }

        // Atomic replace on Windows (remove target if rename fails due to existing file)
        if fs::rename(&tmp, &primary).is_err() {
            let _ = fs::remove_file(&primary);
            fs::rename(&tmp, &primary).map_err(|e| e.to_string())?;
        }
        self.loaded_from_backup = false;
        Ok(())
    }

    pub fn export_json(&self, include_private: bool) -> Result<String, String> {
        let mut copy = self.current.clone();
        // Calendar links are never in HomeStoreData.
        if !include_private {
            copy.todos.clear();
            copy.notes.clear();
            copy.todo_lists = vec![TodoList {
                id: "default".into(),
                name: "Tasks".into(),
            }];
            copy.style.image_path.clear();
            copy.style.folder_path.clear();
            copy.style.greeting_text.clear();
            if copy.style.background == "image" || copy.style.background == "folder" {
                copy.style.background = "feathers".into();
            }
            for page in &mut copy.pages {
                for tiles in page.layouts.values_mut() {
                    for t in tiles {
                        strip_private_tile_config(t);
                    }
                }
            }
        }
        serde_json::to_string_pretty(&copy).map_err(|e| e.to_string())
    }

    pub fn import_json(&mut self, raw: &str) -> Result<HomeStoreData, String> {
        if raw.len() > MAX_IMPORT_BYTES {
            return Err("Home layout file is too large (max 2 MB).".into());
        }
        let mut parsed: HomeStoreData =
            serde_json::from_str(raw).map_err(|e| format!("Invalid Home layout file: {e}"))?;
        if parsed.pages.is_empty() {
            return Err("Layout file contains no Home pages.".into());
        }
        if parsed.pages.len() > MAX_PAGES {
            return Err(format!("Layout file has too many pages (max {MAX_PAGES})."));
        }
        if parsed.todos.len() > MAX_TODOS {
            return Err(format!("Layout file has too many to-dos (max {MAX_TODOS})."));
        }
        if parsed.notes.len() > MAX_NOTES {
            return Err(format!("Layout file has too many notes (max {MAX_NOTES})."));
        }
        // Clear local filesystem paths on import for safety
        parsed.style.image_path.clear();
        parsed.style.folder_path.clear();
        if parsed.style.background == "image" || parsed.style.background == "folder" {
            parsed.style.background = "feathers".into();
        }
        for page in &mut parsed.pages {
            if page.id.trim().is_empty() || page.name.trim().is_empty() {
                return Err("Every imported Home page must have an id and name.".into());
            }
            for tiles in page.layouts.values_mut() {
                if tiles.len() > MAX_TILES_PER_LAYOUT {
                    return Err(format!("A Home page has too many tiles (max {MAX_TILES_PER_LAYOUT})."));
                }
                for t in tiles.iter_mut() {
                    if !KNOWN_WIDGET_TYPES.contains(&t.kind.as_str()) {
                        return Err(format!("Unknown widget type in layout file: \"{}\".", t.kind));
                    }
                    t.w = t.w.clamp(1, 12);
                    t.h = t.h.clamp(1, 12);
                    t.x = t.x.min(11);
                    t.y = t.y.min(200);
                }
            }
        }
        // Always preserve existing local todos/notes if the imported file had none
        if parsed.todos.is_empty() && !self.current.todos.is_empty() {
            parsed.todos = self.current.todos.clone();
        }
        if parsed.todo_lists.is_empty() {
            parsed.todo_lists = self.current.todo_lists.clone();
        }
        if parsed.notes.is_empty() && !self.current.notes.is_empty() {
            parsed.notes = self.current.notes.clone();
        }
        self.current = parsed.clone();
        self.save()?;
        Ok(parsed)
    }

    pub fn validate_path_exists(path: &str) -> bool {
        !path.trim().is_empty() && Path::new(path).exists()
    }
}

fn strip_private_tile_config(tile: &mut HomeTile) {
    if let Some(obj) = tile.config.as_object_mut() {
        obj.remove("calendarIds");
        obj.remove("calendarUrl");
        obj.remove("icsUrl");
        obj.remove("secret");
        obj.remove("items");
        obj.remove("habits");
        obj.remove("quotes");
        obj.remove("noteId");
        obj.remove("name");
        obj.remove("customText");
        obj.remove("prompts");
    }
    for sub in &mut tile.stack {
        strip_private_tile_config(sub);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "par-home-test-{}-{}",
            name,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::create_dir_all(&p);
        p
    }

    #[test]
    fn save_backup_and_recover_from_damage() {
        let dir = temp_dir("recover");
        let mut store = HomeStore::load_from_dir(dir.clone());
        store.current.active_page_id = "my-day".into();
        store.save().unwrap();
        // Second save creates the backup of the first save
        store.current.style.gap = 18;
        store.save().unwrap();

        // Corrupt primary file
        fs::write(dir.join("home-layouts.json"), "{ corrupted json").unwrap();
        let mut recovered = HomeStore::load_from_dir(dir.clone());
        assert_eq!(recovered.current.active_page_id, "my-day");
        assert!(recovered.loaded_from_backup);
        assert!(dir.join("home-layouts.damaged.json").exists());

        // Saving after backup recovery must NOT overwrite the good backup with the damaged primary
        recovered.save().unwrap();
        let bak_ok = serde_json::from_str::<HomeStoreData>(
            &fs::read_to_string(dir.join("home-layouts.bak.json")).unwrap(),
        )
        .is_ok();
        assert!(bak_ok, "good backup must remain valid after recovery save");

        // Corrupt BOTH primary and backup: must refuse to overwrite with defaults
        fs::write(dir.join("home-layouts.json"), "{ bad1").unwrap();
        fs::write(dir.join("home-layouts.bak.json"), "{ bad2").unwrap();
        let mut locked = HomeStore::load_from_dir(dir.clone());
        assert!(locked.read_only_due_to_lock);
        assert!(locked.save().is_err());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tile_style_default_and_import_validation() {
        let st = TileStyle::default();
        assert!(st.show_title);
        assert_eq!(st.surface, "glass");
        assert_eq!(st.text_size, "md");
        assert_eq!(st.align, "left");

        let dir = temp_dir("import-val");
        let mut store = HomeStore::load_from_dir(dir.clone());
        // Reject oversized import
        let huge = " ".repeat(MAX_IMPORT_BYTES + 10);
        assert!(store.import_json(&huge).is_err());

        // Reject unknown widget type
        let mut bad = default_home_data();
        bad.pages[0].layouts.get_mut("wide").unwrap()[0].kind = "evil-widget".into();
        let raw_bad = serde_json::to_string(&bad).unwrap();
        assert!(store.import_json(&raw_bad).is_err());

        // Reject empty pages
        let mut empty_pages = default_home_data();
        empty_pages.pages.clear();
        let raw_empty = serde_json::to_string(&empty_pages).unwrap();
        assert!(store.import_json(&raw_empty).is_err());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn export_strips_private_data_by_default() {
        let dir = temp_dir("export");
        let mut store = HomeStore::load_from_dir(dir.clone());
        store.current.style.image_path = "C:\\Users\\secret\\bg.png".into();
        store.current.style.folder_path = "C:\\Users\\secret\\wallpapers".into();
        store.current.todo_lists.push(TodoList {
            id: "l2".into(),
            name: "Private Medical List".into(),
        });
        store.current.todos.push(TodoItem {
            id: "t1".into(),
            list_id: "default".into(),
            text: "Secret dental appointment".into(),
            done: false,
            due_date: Some("2026-12-31".into()),
            repeat: None,
            order: 0,
        });
        store.current.notes[0].body = "Private diary note".into();

        let exported_clean = store.export_json(false).unwrap();
        assert!(!exported_clean.contains("Secret dental appointment"));
        assert!(!exported_clean.contains("Private diary note"));
        assert!(!exported_clean.contains("Private Medical List"));
        assert!(!exported_clean.contains("bg.png"));
        assert!(!exported_clean.contains("wallpapers"));
        assert!(!exported_clean.contains("https://github.com"));

        let exported_full = store.export_json(true).unwrap();
        assert!(exported_full.contains("Secret dental appointment"));
        assert!(exported_full.contains("Private diary note"));

        let _ = fs::remove_dir_all(dir);
    }
}
