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

pub struct Recovery {
    pub dir: PathBuf,
}

impl Recovery {
    pub fn new() -> Recovery {
        let dir = crate::util::data_dir().join("recovery");
        let _ = std::fs::create_dir_all(&dir);
        Recovery { dir }
    }
    fn lock(&self) -> PathBuf {
        self.dir.join("session.lock")
    }
    pub fn file(&self) -> PathBuf {
        self.dir.join("autosave.orgm")
    }
    /// Returns a recoverable project if the previous session did not end normally.
    pub fn start(&self) -> Option<Project> {
        let crashed = self.lock().exists();
        let _ = std::fs::write(self.lock(), std::process::id().to_string());
        if crashed {
            Project::load(&self.file()).ok()
        } else {
            None
        }
    }
    pub fn autosave(&self, p: &Project) -> bool {
        p.save(&self.file()).is_ok()
    }
    pub fn clean_exit(&self) {
        let _ = std::fs::remove_file(self.lock());
        let _ = std::fs::remove_file(self.file());
    }
}
