//! User settings, custom shapes, style templates and palettes (stored as JSON
//! in the user's data folder), plus autosave / crash-recovery files.

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomShape {
    pub name: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub italian: bool,
    pub recent: Vec<String>,
    pub custom_shapes: Vec<CustomShape>,
    pub style_templates: Vec<(String, Style)>,
    pub palette: Vec<Rgba>,
    /// Colours typed by hand as hex codes, newest first (at most 12), offered in every colour row.
    #[serde(default)]
    pub custom_colors: Vec<Rgba>,
    pub autosave_secs: u32,
    pub autosave_file: bool,
    pub ocr_engine: String,
    pub ocr_lang: String,
    pub show_minimap: bool,
    pub show_guides: bool,
    pub undo_limit: usize,
    pub left_panel: bool,
    pub right_panel: bool,
    pub first_run: bool,
    /// Interface look: "light", "dark" or "system" (follow Windows).
    pub ui_theme: String,
    /// The person's own interface colours, per look (unset = built-in).
    pub ui_light: UiCustom,
    pub ui_dark: UiCustom,
    /// Folder (local or network) where new installers are looked for.
    pub update_folder: String,
    /// Check that folder at start-up.
    pub update_check: bool,
    /// Last installer version the person chose to skip.
    pub update_skip: String,
    /// Also look for new releases on GitHub (needs the internet; nothing but the request is sent).
    pub update_online: bool,
    /// GitHub repository (owner/name) the releases come from.
    pub update_repo: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiCustom {
    pub accent: Option<Rgba>,
    pub panel: Option<Rgba>,
    pub window: Option<Rgba>,
    pub workspace: Option<Rgba>,
    pub text: Option<Rgba>,
}

impl UiCustom {
    pub fn is_empty(&self) -> bool {
        *self == UiCustom::default()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            italian: crate::util::system_is_italian(),
            recent: Vec::new(),
            custom_shapes: Vec::new(),
            style_templates: Vec::new(),
            palette: Vec::new(),
            custom_colors: Vec::new(),
            autosave_secs: 60,
            autosave_file: true,
            ocr_engine: "auto".into(),
            ocr_lang: "auto".into(),
            show_minimap: true,
            show_guides: true,
            undo_limit: 200,
            left_panel: true,
            right_panel: true,
            first_run: true,
            ui_theme: "system".into(),
            ui_light: UiCustom::default(),
            ui_dark: UiCustom::default(),
            update_folder: String::new(),
            update_check: true,
            update_skip: String::new(),
            update_online: true,
            update_repo: crate::update::DEFAULT_REPO.into(),
        }
    }
}

impl Settings {
    fn path() -> PathBuf {
        crate::util::data_dir().join("settings.json")
    }
    pub fn load() -> Settings {
        std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), s);
        }
    }
    pub fn add_recent(&mut self, p: &std::path::Path) {
        let s = p.to_string_lossy().to_string();
        self.recent.retain(|r| r != &s);
        self.recent.insert(0, s);
        self.recent.truncate(10);
    }
    pub fn ocr(&self) -> crate::ocr::OcrConfig {
        crate::ocr::OcrConfig { engine: self.ocr_engine.clone(), lang: self.ocr_lang.clone() }
    }
}

/// Crash recovery: one autosave file per open document (`autosave-<uid>.orgm`).
pub struct Recovery {
    pub dir: PathBuf,
    /// Autosave files left by a session that did not end normally (until the person decides).
    old: Vec<PathBuf>,
}

impl Recovery {
    pub fn new() -> Recovery {
        let dir = crate::util::data_dir().join("recovery");
        let _ = std::fs::create_dir_all(&dir);
        Recovery { dir, old: Vec::new() }
    }
    /// Recovery in a folder of the caller's choice (the self-test uses a scratch one).
    pub fn in_dir(dir: PathBuf) -> Recovery {
        let _ = std::fs::create_dir_all(&dir);
        Recovery { dir, old: Vec::new() }
    }
    fn lock(&self) -> PathBuf {
        self.dir.join("session.lock")
    }
    pub fn file(&self, uid: u64) -> PathBuf {
        self.dir.join(format!("autosave-{}.orgm", uid))
    }
    /// Every autosave file in the folder (also the single file of older versions).
    fn files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.file_name().map(|n| n.to_string_lossy()).map(|n| n.starts_with("autosave") && n.ends_with(".orgm")).unwrap_or(false))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
    /// Returns the recoverable projects (one per document) if the previous session did not end normally.
    pub fn start(&mut self) -> Vec<Project> {
        let crashed = self.lock().exists();
        let _ = std::fs::write(self.lock(), std::process::id().to_string());
        if !crashed {
            return Vec::new();
        }
        self.old = self.files();
        self.old.iter().filter_map(|f| Project::load(f).ok()).collect()
    }
    /// The person has decided about the recovered documents: their old files can go.
    pub fn drop_old(&mut self) {
        for f in self.old.drain(..) {
            let _ = std::fs::remove_file(f);
        }
    }
    pub fn autosave(&self, uid: u64, p: &Project) -> bool {
        p.save(&self.file(uid)).is_ok()
    }
    /// A document was saved or closed: its recovery copy is no longer needed.
    pub fn forget(&self, uid: u64) {
        let _ = std::fs::remove_file(self.file(uid));
    }
    pub fn clean_exit(&self) {
        let _ = std::fs::remove_file(self.lock());
        for f in self.files() {
            let _ = std::fs::remove_file(f);
        }
    }
}
