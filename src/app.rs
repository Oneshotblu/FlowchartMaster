//! Application state and commands (undo/redo, clipboard, org operations,
//! file handling, autosave). UI lives in ui_*.rs / canvas.rs / panels.rs.

use crate::content::Labels;
use crate::i18n::t;
use crate::model::*;
use crate::render::View;
use crate::settings::{Recovery, Settings};
use eframe::egui::{self, pos2, vec2, Pos2, Rect, TextureHandle, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Normal,
    Screenshot(PathBuf),
    SelfTest(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Select,
    Connect,
    Pan,
    Freeform,
}

#[derive(Clone, Debug)]
pub enum Drag {
    None,
    Pan,
    Move { start: Pos2, orig: Vec<(Id, f32, f32)>, pushed: bool, anchor: Id },
    /// `others`: further selected blocks stretched by the same amount.
    Resize { id: Id, handle: usize, orig: [f32; 4], start: Pos2, pushed: bool, others: Vec<(Id, [f32; 4])> },
    Rubber { start: Pos2 },
    Connect { from: Id },
    EdgeMid { id: Id, pushed: bool },
    Minimap,
}

#[derive(Clone, Copy, Debug)]
pub struct ViewState {
    pub pan: Vec2,
    pub zoom: f32,
    pub fitted: bool,
    /// still showing the automatic "fit" (refit when the canvas size changes)
    pub auto: bool,
    pub fit_size: Vec2,
}

impl Default for ViewState {
    fn default() -> Self {
        ViewState { pan: vec2(40.0, 40.0), zoom: 1.0, fitted: false, auto: true, fit_size: Vec2::ZERO }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LibItem {
    Shape(ShapeKind),
    Org(u8), // 0 position, 1 manager, 2 vacant, 3 assistant
    Custom(usize),
}

pub struct TextEdit {
    pub id: Id,
    pub text: String,
    pub first: bool,
}

pub enum Dialog {
    None,
    Export(crate::ui_dialogs::ExportDialog),
    Props,
    Versions(String),
    Settings,
    About,
    Shortcuts,
    Recovery(Box<Project>),
    ConfirmDiscard(PendingAction),
    Message(String, String),
    Rename(usize, String),
    NameStyle(String),
    NameShape(String),
    /// A newer installer was found in the update folder.
    Update(crate::update::Found),
    /// Close a diagram tab (index): asks first when it has content.
    CloseDiagram(usize),
    /// Updates published on GitHub: details, download, install.
    Online,
}

#[derive(Clone, Debug)]
pub enum PendingAction {
    New,
    Open,
    OpenPath(PathBuf),
    Template(String),
    Quit,
}

#[derive(Default, Clone, Debug)]
pub struct Hud {
    pub menu: bool,
    pub toolbar: bool,
    pub library: bool,
    pub properties: bool,
    pub canvas: bool,
    pub minimap: bool,
    pub status: bool,
    pub zoom: bool,
    pub tabs: bool,
    /// The red update button was drawn this frame (only when an update exists).
    pub update_button: bool,
}

pub struct App {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub cur: usize,
    pub views: HashMap<Id, ViewState>,
    pub sel: Vec<Id>,
    pub sel_edges: Vec<Id>,
    pub undo: Vec<(Vec<Diagram>, usize)>,
    pub redo: Vec<(Vec<Diagram>, usize)>,
    pub last_undo: (f64, String),
    pub dirty: bool,
    pub autosave_dirty: bool,
    pub last_autosave: f64,
    pub clipboard: Option<(Vec<Node>, Vec<Edge>)>,
    pub format_clip: Option<Style>,
    pub settings: Settings,
    pub textures: HashMap<String, (TextureHandle, f32, f32)>,
    pub tool: Tool,
    pub drag: Drag,
    pub editing: Option<TextEdit>,
    pub free_pts: Vec<Pos2>,
    pub lib_drag: Option<LibItem>,
    pub guides: Vec<(bool, f32)>,
    pub hover_parent: Option<Id>,
    pub dialog: Dialog,
    pub wizard: Option<crate::wizard::Wizard>,
    pub status: String,
    pub status_time: f64,
    pub recovery: Option<Recovery>,
    pub mode: Mode,
    pub frame: u64,
    pub hud: Hud,
    pub selftest: Option<crate::selftest::SelfTest>,
    pub canvas_rect: Rect,
    pub last_view: View,
    pub allow_close: bool,
    pub lib_search: String,
    pub screenshot_requested: bool,
    pub now: f64,
    /// egui context used to measure text for exports
    pub measure_ctx: egui::Context,
    /// While the start-up sample is untouched: whether it is drawn with the
    /// dark diagram theme, plus the sample's diagrams as first built.
    pub welcome_look: Option<(bool, Vec<Diagram>)>,
    /// Start-up look in the update folder, running in the background.
    pub update_rx: Option<std::sync::mpsc::Receiver<Option<crate::update::Found>>>,
    /// Releases on GitHub: checked in the background, drives the red update button.
    pub online: crate::update::Shared,
}

/// Marks Windows-clipboard text that carries copied shapes.
pub const CLIP_TAG: &str = "FLOWCHART-MASTER-SHAPES:";

pub fn labels() -> Labels {
    Labels { vacant: t("org.vacant_label").into(), temporary: t("org.temp_label").into() }
}

impl App {
    pub fn new(cc: &eframe::CreationContext, mode: Mode, open: Option<PathBuf>) -> App {
        crate::fonts::install(&cc.egui_ctx);
        let mut settings = Settings::load();
        if mode != Mode::Normal {
            settings = Settings::default();
            // automated runs look the same on every computer unless asked otherwise
            settings.ui_theme = std::env::var("ORGANIGRAM_UI").unwrap_or_else(|_| "light".into());
        }
        crate::fonts::apply_ui_colors(&cc.egui_ctx, &settings.ui_light, &settings.ui_dark);
        crate::fonts::apply_ui_theme(&cc.egui_ctx, &settings.ui_theme);
        crate::i18n::set_italian(settings.italian);
        let mut app = App {
            project: crate::samples::welcome_project(),
            path: None,
            cur: 0,
            views: HashMap::new(),
            sel: Vec::new(),
            sel_edges: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            last_undo: (0.0, String::new()),
            dirty: false,
            autosave_dirty: false,
            last_autosave: 0.0,
            clipboard: None,
            format_clip: None,
            settings,
            textures: HashMap::new(),
            tool: Tool::Select,
            drag: Drag::None,
            editing: None,
            free_pts: Vec::new(),
            lib_drag: None,
            guides: Vec::new(),
            hover_parent: None,
            dialog: Dialog::None,
            wizard: None,
            status: String::new(),
            status_time: 0.0,
            recovery: None,
            mode: mode.clone(),
            frame: 0,
            hud: Hud::default(),
            selftest: None,
            canvas_rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)),
            last_view: View { origin: pos2(0.0, 0.0), zoom: 1.0 },
            allow_close: false,
            lib_search: String::new(),
            screenshot_requested: false,
            now: 0.0,
            measure_ctx: cc.egui_ctx.clone(),
            welcome_look: None,
            update_rx: None,
            online: std::sync::Arc::new(std::sync::Mutex::new(crate::update::UpdateState::NotChecked)),
        };
        if mode == Mode::Normal && app.settings.update_check && app.settings.update_online {
            crate::update::spawn_check(app.settings.update_repo.clone(), app.online.clone(), cc.egui_ctx.clone());
        }
        if let (Mode::Screenshot(_), Some(_)) = (&mode, std::env::var_os("ORGANIGRAM_FAKE_UPDATE")) {
            // diagnostic: show the red update button as it looks when a release is waiting
            if let Ok(mut s) = app.online.lock() {
                *s = crate::update::UpdateState::Available(crate::update::Remote {
                    tag: "v1.2.0-r3".into(),
                    version: "1.2.0".into(),
                    release: Some(3),
                    download_url: String::new(),
                    file_name: "FlowchartMaster-Setup-1.2.0-r3.exe".into(),
                    size: 12_500_000,
                    page_url: format!("https://github.com/{}/releases", crate::update::DEFAULT_REPO),
                    notes: "Sample release notes".into(),
                });
            }
            if std::env::var_os("ORGANIGRAM_FAKE_UPDATE").map(|v| v == "dialog").unwrap_or(false) {
                app.dialog = Dialog::Online;
            }
        }
        if mode == Mode::Normal && app.settings.update_check {
            if let Some(folder) = crate::update::update_folder(&app.settings.update_folder) {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(crate::update::scan(&folder));
                });
                app.update_rx = Some(rx);
            }
        }
        if mode == Mode::Normal {
            let rec = Recovery::new();
            if let Some(p) = rec.start() {
                app.dialog = Dialog::Recovery(Box::new(p));
            }
            app.recovery = Some(rec);
        }
        if let Mode::SelfTest(_) = &mode {
            app.selftest = Some(crate::selftest::SelfTest::new());
        }
        if let Some(p) = open {
            app.open_path(&p);
        }
        if let (Mode::Screenshot(_), Some(l)) = (&mode, std::env::var_os("ORGANIGRAM_LANG")) {
            app.settings.italian = l == "it";
            crate::i18n::set_italian(app.settings.italian);
            app.project = crate::samples::welcome_project();
        }
        if app.path.is_none() {
            app.welcome_look = Some((false, app.project.diagrams.clone()));
        }
        if let (Mode::Screenshot(_), Some(dlg)) = (&mode, std::env::var_os("ORGANIGRAM_SHOT_DIALOG")) {
            app.dialog = match dlg.to_string_lossy().as_ref() {
                "print" => Dialog::Export(crate::ui_dialogs::ExportDialog::new(crate::ui_dialogs::ExportKind::Print)),
                "settings" => Dialog::Settings,
                "shortcuts" => Dialog::Shortcuts,
                "about" => Dialog::About,
                _ => Dialog::Export(crate::ui_dialogs::ExportDialog::new(crate::ui_dialogs::ExportKind::Pdf)),
            };
            if let Some(id) = app.d().nodes.iter().find(|n| n.org.is_some()).map(|n| n.id) {
                app.select_only(id);
            }
        }
        if let (Mode::Screenshot(_), Some(which)) = (&mode, std::env::var_os("ORGANIGRAM_SHOT_EDGE")) {
            // diagnostic: show a connector's properties (value = diagram index)
            let i: usize = which.to_string_lossy().parse().unwrap_or(0);
            app.cur = i.min(app.project.diagrams.len() - 1);
            if let Some(e) = app.d().edges.iter().find(|e| e.end_arrow != ArrowKind::None).or(app.d().edges.first()).map(|e| e.id) {
                app.sel.clear();
                app.sel_edges = vec![e];
            }
        }
        if let (Mode::Screenshot(_), Some(img)) = (&mode, std::env::var_os("ORGANIGRAM_SHOT_WIZARD")) {
            app.wizard = Some(crate::wizard::Wizard::prepared(std::path::Path::new(&img), &app.settings));
        }
        app
    }

    // ------------------------------------------------------------ accessors
    pub fn d(&self) -> &Diagram {
        &self.project.diagrams[self.cur.min(self.project.diagrams.len() - 1)]
    }
    pub fn dm(&mut self) -> &mut Diagram {
        let i = self.cur.min(self.project.diagrams.len() - 1);
        &mut self.project.diagrams[i]
    }
    pub fn view_state(&mut self) -> &mut ViewState {
        let id = self.d().id;
        self.views.entry(id).or_default()
    }
    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_time = self.now;
    }
    pub fn message(&mut self, title: &str, text: impl Into<String>) {
        self.dialog = Dialog::Message(title.to_string(), text.into());
    }

    // ------------------------------------------------------------ undo
    /// Save the state before a change. `key` coalesces rapid edits of the same property.
    pub fn push_undo(&mut self, key: &str) {
        if !key.is_empty() && self.last_undo.1 == key && self.now - self.last_undo.0 < 1.2 {
            self.last_undo.0 = self.now;
            self.mark_dirty();
            return;
        }
        self.last_undo = (self.now, key.to_string());
        self.undo.push((self.project.diagrams.clone(), self.cur));
        let lim = self.settings.undo_limit.max(10);
        if self.undo.len() > lim {
            let n = self.undo.len() - lim;
            self.undo.drain(0..n);
        }
        self.redo.clear();
        self.mark_dirty();
    }
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.autosave_dirty = true;
    }
    pub fn undo(&mut self) {
        if let Some((ds, c)) = self.undo.pop() {
            self.redo.push((std::mem::replace(&mut self.project.diagrams, ds), self.cur));
            self.cur = c.min(self.project.diagrams.len() - 1);
            self.clean_selection();
            self.last_undo = (0.0, String::new());
            self.mark_dirty();
        }
    }
    pub fn redo(&mut self) {
        if let Some((ds, c)) = self.redo.pop() {
            self.undo.push((std::mem::replace(&mut self.project.diagrams, ds), self.cur));
            self.cur = c.min(self.project.diagrams.len() - 1);
            self.clean_selection();
            self.mark_dirty();
        }
    }
    pub fn clean_selection(&mut self) {
        let d = self.d();
        let ns: HashSet<Id> = d.nodes.iter().map(|n| n.id).collect();
        let es: HashSet<Id> = d.edges.iter().map(|e| e.id).collect();
        self.sel.retain(|i| ns.contains(i));
        self.sel_edges.retain(|i| es.contains(i));
    }

    // ------------------------------------------------------------ selection
    pub fn select_only(&mut self, id: Id) {
        self.sel = self.with_group(&[id]);
        self.sel_edges.clear();
    }
    pub fn with_group(&self, ids: &[Id]) -> Vec<Id> {
        let d = self.d();
        let mut out: Vec<Id> = ids.to_vec();
        for id in ids {
            if let Some(g) = d.node(*id).and_then(|n| n.group) {
                for n in d.nodes.iter().filter(|n| n.group == Some(g)) {
                    if !out.contains(&n.id) {
                        out.push(n.id);
                    }
                }
            }
        }
        out
    }
    pub fn select_all(&mut self) {
        self.sel = self.d().nodes.iter().map(|n| n.id).collect();
        self.sel_edges = self.d().edges.iter().map(|e| e.id).collect();
    }

    // ------------------------------------------------------------ creation
    pub fn themed_style(&self, n: &Node, level: usize) -> Style {
        let d = self.d();
        let mut tmp = Diagram { kind: d.kind, ..Default::default() };
        let mut prev: Option<Id> = None;
        for _ in 0..level {
            let id = tmp.add_node(Node { org: n.org.clone(), ..Default::default() });
            if let Some(p) = prev {
                tmp.add_edge(Edge { from: p, to: id, kind: EdgeKind::Hierarchy, ..Default::default() });
            }
            prev = Some(id);
        }
        let id = tmp.add_node(n.clone());
        if let Some(p) = prev {
            tmp.add_edge(Edge { from: p, to: id, kind: EdgeKind::Hierarchy, ..Default::default() });
        }
        let theme = if d.theme.is_empty() || d.theme == crate::theme::ORIGINAL { "corporate".to_string() } else { d.theme.clone() };
        crate::theme::apply_theme(&mut tmp, &theme);
        tmp.node(id).map(|x| x.style.clone()).unwrap_or_default()
    }

    pub fn make_node(&self, item: &LibItem, center: Pos2) -> Vec<Node> {
        let it = crate::i18n::is_italian();
        let mut n = Node::default();
        match item {
            LibItem::Shape(s) => {
                n.shape = *s;
                let (w, h) = match s {
                    ShapeKind::Ellipse => (110.0, 110.0),
                    ShapeKind::Diamond => (150.0, 100.0),
                    ShapeKind::Terminal => (150.0, 50.0),
                    ShapeKind::Triangle | ShapeKind::Star | ShapeKind::Octagon => (110.0, 100.0),
                    ShapeKind::Container => (360.0, 240.0),
                    ShapeKind::Swimlane => (240.0, 480.0),
                    ShapeKind::Text => (160.0, 36.0),
                    ShapeKind::Database => (110.0, 90.0),
                    ShapeKind::OrgCard => (190.0, 76.0),
                    _ => (150.0, 64.0),
                };
                n.w = w;
                n.h = h;
                n.text = match s {
                    ShapeKind::Text => (if it { "Testo" } else { "Text" }).into(),
                    ShapeKind::Container => (if it { "Gruppo" } else { "Group" }).into(),
                    ShapeKind::Swimlane => (if it { "Corsia" } else { "Lane" }).into(),
                    ShapeKind::Diamond => (if it { "Decisione?" } else { "Decision?" }).into(),
                    ShapeKind::Terminal => (if it { "Inizio" } else { "Start" }).into(),
                    _ => String::new(),
                };
                if *s == ShapeKind::OrgCard {
                    n.org = Some(OrgData { title: (if it { "Nuova posizione" } else { "New position" }).into(), ..Default::default() });
                }
                if *s == ShapeKind::Freeform {
                    n.points = vec![[0.1, 0.0], [1.0, 0.3], [0.8, 1.0], [0.0, 0.8]];
                }
                n.style = self.themed_style(&n, 1);
                if *s == ShapeKind::Text {
                    n.style.border_width = 0.0;
                    n.style.shadow = false;
                }
            }
            LibItem::Org(k) => {
                n.shape = ShapeKind::OrgCard;
                n.w = 190.0;
                n.h = 76.0;
                let mut o = OrgData::default();
                match k {
                    1 => {
                        o.title = (if it { "Responsabile" } else { "Manager" }).into();
                        n.icon = Some("manager".into());
                    }
                    2 => {
                        o.title = (if it { "Posizione vacante" } else { "Open position" }).into();
                        o.status = PositionStatus::Vacant;
                    }
                    3 => {
                        o.title = (if it { "Assistente" } else { "Assistant" }).into();
                        o.assistant = true;
                        n.w = 170.0;
                        n.h = 62.0;
                    }
                    _ => {
                        o.title = (if it { "Nuova posizione" } else { "New position" }).into();
                        n.icon = Some("person".into());
                    }
                }
                n.org = Some(o);
                n.style = self.themed_style(&n, if *k == 1 { 0 } else { 1 });
            }
            LibItem::Custom(i) => {
                if let Some(cs) = self.settings.custom_shapes.get(*i) {
                    let minx = cs.nodes.iter().map(|n| n.x).fold(f32::INFINITY, f32::min);
                    let miny = cs.nodes.iter().map(|n| n.y).fold(f32::INFINITY, f32::min);
                    let maxx = cs.nodes.iter().map(|n| n.x + n.w).fold(f32::NEG_INFINITY, f32::max);
                    let maxy = cs.nodes.iter().map(|n| n.y + n.h).fold(f32::NEG_INFINITY, f32::max);
                    let off = vec2(center.x - (minx + maxx) * 0.5, center.y - (miny + maxy) * 0.5);
                    return cs
                        .nodes
                        .iter()
                        .map(|n| {
                            let mut m = n.clone();
                            m.x += off.x;
                            m.y += off.y;
                            m
                        })
                        .collect();
                }
            }
        }
        n.x = center.x - n.w * 0.5;
        n.y = center.y - n.h * 0.5;
        if self.d().snap {
            let g = self.d().grid.max(1.0);
            n.x = (n.x / g).round() * g;
            n.y = (n.y / g).round() * g;
        }
        vec![n]
    }

    pub fn add_item(&mut self, item: LibItem, center: Pos2) -> Vec<Id> {
        let nodes = self.make_node(&item, center);
        if nodes.is_empty() {
            return Vec::new();
        }
        self.push_undo("");
        let mut ids = Vec::new();
        let mut map = HashMap::new();
        for n in nodes {
            let old = n.id;
            let id = self.dm().add_node(n);
            map.insert(old, id);
            ids.push(id);
        }
        if let LibItem::Custom(i) = item {
            let edges = self.settings.custom_shapes.get(i).map(|c| c.edges.clone()).unwrap_or_default();
            for mut e in edges {
                if let (Some(a), Some(b)) = (map.get(&e.from), map.get(&e.to)) {
                    e.from = *a;
                    e.to = *b;
                    self.dm().add_edge(e);
                }
            }
        }
        self.sel = ids.clone();
        self.sel_edges.clear();
        ids
    }

    pub fn view_center(&self) -> Pos2 {
        self.last_view.d(self.canvas_rect.center())
    }

    // ------------------------------------------------------------ org operations
    fn org_template_from(&self, near: Id) -> Node {
        let d = self.d();
        let base = d.node(near).cloned().unwrap_or_default();
        let it = crate::i18n::is_italian();
        Node {
            shape: if base.org.is_some() { base.shape } else { ShapeKind::OrgCard },
            w: base.w.max(150.0),
            h: base.h.max(60.0),
            style: base.style.clone(),
            org: Some(OrgData { title: (if it { "Nuova posizione" } else { "New position" }).into(), ..Default::default() }),
            ..Default::default()
        }
    }

    pub fn add_subordinate(&mut self, parent: Id) -> Option<Id> {
        let d = self.d();
        let p = d.node(parent)?.clone();
        let kids = d.children_of(parent);
        let mut n = self.org_template_from(parent);
        if let Some(sib) = kids.iter().filter_map(|k| d.node(*k)).find(|k| k.org.as_ref().map(|o| !o.assistant).unwrap_or(true)) {
            n.style = sib.style.clone();
            n.w = sib.w;
            n.h = sib.h;
            n.shape = sib.shape;
        } else {
            let lv = crate::theme::levels(d).get(&parent).copied().unwrap_or(0);
            n.style = self.themed_style(&n, lv + 1);
        }
        let last = kids.iter().filter_map(|k| d.node(*k)).map(|k| k.x + k.w).fold(f32::NEG_INFINITY, f32::max);
        n.x = if last.is_finite() { last + d.layout.h_gap } else { p.x };
        n.y = p.y + p.h + d.layout.v_gap;
        self.push_undo("");
        let id = self.dm().add_node(n);
        let col = self.edge_color();
        self.dm().add_edge(Edge { from: parent, to: id, kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, color: col, ..Default::default() });
        self.after_org_change(id);
        self.select_only(id);
        Some(id)
    }

    pub fn add_assistant(&mut self, parent: Id) -> Option<Id> {
        let p = self.d().node(parent)?.clone();
        let mut n = self.org_template_from(parent);
        let it = crate::i18n::is_italian();
        n.org = Some(OrgData { title: (if it { "Assistente" } else { "Assistant" }).into(), assistant: true, ..Default::default() });
        n.w = (p.w * 0.9).max(140.0);
        n.h = (p.h * 0.85).max(50.0);
        let lv = crate::theme::levels(self.d()).get(&parent).copied().unwrap_or(0);
        n.style = self.themed_style(&n, lv + 1);
        n.x = p.x + p.w + 40.0;
        n.y = p.y + p.h + 10.0;
        self.push_undo("");
        let col = self.edge_color();
        let id = self.dm().add_node(n);
        self.dm().add_edge(Edge { from: parent, to: id, kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, from_side: Side::Bottom, to_side: Side::Left, color: col, ..Default::default() });
        self.after_org_change(id);
        self.select_only(id);
        Some(id)
    }

    pub fn add_sibling(&mut self, of: Id) -> Option<Id> {
        match self.d().parent_of(of) {
            Some(p) => self.add_subordinate(p),
            None => {
                let n0 = self.d().node(of)?.clone();
                let mut n = self.org_template_from(of);
                n.x = n0.x + n0.w + self.d().layout.h_gap;
                n.y = n0.y;
                self.push_undo("");
                let id = self.dm().add_node(n);
                self.select_only(id);
                Some(id)
            }
        }
    }

    pub fn add_manager_above(&mut self, child: Id) -> Option<Id> {
        let c = self.d().node(child)?.clone();
        let old_parent = self.d().parent_of(child);
        let mut n = self.org_template_from(child);
        let lv = crate::theme::levels(self.d()).get(&child).copied().unwrap_or(0);
        n.style = self.themed_style(&n, lv);
        n.x = c.x;
        n.y = c.y - c.h - self.d().layout.v_gap;
        self.push_undo("");
        let id = self.dm().add_node(n);
        let col = self.edge_color();
        let d = self.dm();
        d.edges.retain(|e| !(e.to == child && e.kind == EdgeKind::Hierarchy));
        if let Some(op) = old_parent {
            d.add_edge(Edge { from: op, to: id, kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, color: col, ..Default::default() });
        }
        d.add_edge(Edge { from: id, to: child, kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, color: col, ..Default::default() });
        self.after_org_change(id);
        self.select_only(id);
        Some(id)
    }

    fn edge_color(&self) -> Rgba {
        self.d().edges.first().map(|e| e.color).unwrap_or(Edge::default().color)
    }

    /// Change the manager of `id` (None = top level). Refuses cycles.
    pub fn reparent(&mut self, id: Id, new_parent: Option<Id>) -> bool {
        if let Some(p) = new_parent {
            if p == id || self.d().descendants(id).contains(&p) {
                self.set_status(if crate::i18n::is_italian() { "Impossibile: creerebbe un ciclo" } else { "Not possible: it would create a reporting cycle" });
                return false;
            }
        }
        self.push_undo("");
        let col = self.edge_color();
        let d = self.dm();
        d.edges.retain(|e| !(e.to == id && e.kind == EdgeKind::Hierarchy));
        if let Some(p) = new_parent {
            d.add_edge(Edge { from: p, to: id, kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, color: col, ..Default::default() });
        }
        self.after_org_change(id);
        true
    }

    pub fn after_org_change(&mut self, id: Id) {
        self.dm().sync_managers();
        if self.d().layout.auto && matches!(self.d().layout.algo, LayoutAlgo::TreeBalanced | LayoutAlgo::TreeCompact) {
            crate::layout::relayout_around(self.dm(), id);
        }
    }

    // ------------------------------------------------------------ editing commands
    pub fn delete_selection(&mut self) {
        let d = self.d();
        let ids: Vec<Id> = self.sel.iter().copied().filter(|i| d.node(*i).map(|n| !n.locked).unwrap_or(false)).collect();
        let eids: Vec<Id> = self.sel_edges.iter().copied().filter(|i| d.edge(*i).map(|e| !e.locked).unwrap_or(false)).collect();
        if ids.is_empty() && eids.is_empty() {
            return;
        }
        self.push_undo("");
        // org positions: subordinates move up to the deleted position's manager
        let mut anchor = None;
        let col = self.edge_color();
        for id in &ids {
            let d = self.d();
            if d.node(*id).map(|n| n.org.is_some()).unwrap_or(false) {
                let parent = d.parent_of(*id).filter(|p| !ids.contains(p));
                let kids = d.children_of(*id);
                if let Some(p) = parent {
                    anchor = Some(p);
                    for k in kids {
                        if !ids.contains(&k) {
                            self.dm().add_edge(Edge { from: p, to: k, kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, color: col, ..Default::default() });
                        }
                    }
                }
            }
        }
        let d = self.dm();
        d.edges.retain(|e| !eids.contains(&e.id));
        d.remove_nodes(&ids);
        self.sel.clear();
        self.sel_edges.clear();
        if let Some(a) = anchor {
            self.after_org_change(a);
        } else {
            self.dm().sync_managers();
        }
    }

    /// Copy the selection: blocks, the blocks inside selected containers, and
    /// every connector between copied blocks. It also goes to the Windows
    /// clipboard (as tagged text), which is what makes Ctrl+V arrive at all and
    /// lets shapes travel between two open windows.
    pub fn copy(&mut self) {
        let d = self.d();
        let mut ids: Vec<Id> = self.with_group(&self.sel.clone());
        let conts: Vec<&Node> = d.nodes.iter().filter(|n| ids.contains(&n.id) && n.shape.is_container()).collect();
        for c in conts {
            for n in d.nodes.iter().filter(|n| !n.shape.is_container() && c.contains(n.center())) {
                if !ids.contains(&n.id) {
                    ids.push(n.id);
                }
            }
        }
        // a selected connector brings its two blocks along
        for e in d.edges.iter().filter(|e| self.sel_edges.contains(&e.id)) {
            for end in [e.from, e.to] {
                if !ids.contains(&end) {
                    ids.push(end);
                }
            }
        }
        let nodes: Vec<Node> = d.nodes.iter().filter(|n| ids.contains(&n.id)).cloned().collect();
        let edges: Vec<Edge> = d.edges.iter().filter(|e| ids.contains(&e.from) && ids.contains(&e.to)).cloned().collect();
        if !nodes.is_empty() {
            if let Ok(js) = serde_json::to_string(&(&nodes, &edges)) {
                self.measure_ctx.copy_text(format!("{}{}", CLIP_TAG, js));
            }
            self.clipboard = Some((nodes, edges));
            self.set_status(t("misc.copied"));
        }
    }
    /// Ctrl+V: shapes copied here (or in another window), otherwise plain text
    /// from other programs becomes a text block.
    pub fn paste_text(&mut self, text: &str) {
        if let Some(js) = text.strip_prefix(CLIP_TAG) {
            if let Ok(clip) = serde_json::from_str::<(Vec<Node>, Vec<Edge>)>(js) {
                let same = self.clipboard.as_ref().map(|(n, _)| n.len() == clip.0.len() && n.iter().zip(&clip.0).all(|(a, b)| a.id == b.id)).unwrap_or(false);
                if !same {
                    self.clipboard = Some(clip);
                }
            }
            self.paste(None);
            return;
        }
        let text = text.trim();
        if text.is_empty() {
            self.paste(None);
            return;
        }
        self.push_undo("");
        let at = self.last_view.d(self.canvas_rect.center());
        let mut n = Node { shape: ShapeKind::Text, text: text.chars().take(2000).collect(), w: 220.0, h: 40.0 + 18.0 * text.lines().count().min(20) as f32, ..Default::default() };
        n.x = at.x - n.w * 0.5;
        n.y = at.y - n.h * 0.5;
        let id = self.dm().add_node(n);
        self.select_only(id);
    }
    pub fn cut(&mut self) {
        self.copy();
        self.delete_selection();
    }
    pub fn paste(&mut self, offset: Option<Vec2>) {
        let Some((nodes, edges)) = self.clipboard.clone() else { return };
        self.push_undo("");
        let off = offset.unwrap_or(vec2(24.0, 24.0));
        let mut map = HashMap::new();
        let mut groups: HashMap<Id, Id> = HashMap::new();
        let mut new_ids = Vec::new();
        for mut n in nodes {
            let old = n.id;
            n.x += off.x;
            n.y += off.y;
            n.locked = false;
            if let Some(g) = n.group {
                let ng = *groups.entry(g).or_insert_with(|| self.dm().alloc_id());
                n.group = Some(ng);
            }
            let id = self.dm().add_node(n);
            map.insert(old, id);
            new_ids.push(id);
        }
        for mut e in edges {
            e.from = map[&e.from];
            e.to = map[&e.to];
            self.dm().add_edge(e);
        }
        self.dm().sync_managers();
        self.sel = new_ids;
        self.sel_edges.clear();
        // next paste goes further
        if let Some((n, _)) = self.clipboard.as_mut() {
            for x in n.iter_mut() {
                x.x += off.x;
                x.y += off.y;
            }
        }
    }
    pub fn duplicate(&mut self) {
        let saved = self.clipboard.clone();
        self.copy();
        self.paste(None);
        self.clipboard = saved;
    }
    pub fn group(&mut self) {
        if self.sel.len() < 2 {
            return;
        }
        self.push_undo("");
        let g = self.dm().alloc_id();
        let sel = self.sel.clone();
        for n in self.dm().nodes.iter_mut().filter(|n| sel.contains(&n.id)) {
            n.group = Some(g);
        }
    }
    pub fn ungroup(&mut self) {
        self.push_undo("");
        let sel = self.sel.clone();
        for n in self.dm().nodes.iter_mut().filter(|n| sel.contains(&n.id)) {
            n.group = None;
        }
    }
    pub fn toggle_lock(&mut self) {
        if self.sel.is_empty() && self.sel_edges.is_empty() {
            return;
        }
        self.push_undo("");
        let sel = self.sel.clone();
        let se = self.sel_edges.clone();
        let any_unlocked = self.d().nodes.iter().any(|n| sel.contains(&n.id) && !n.locked) || self.d().edges.iter().any(|e| se.contains(&e.id) && !e.locked);
        for n in self.dm().nodes.iter_mut().filter(|n| sel.contains(&n.id)) {
            n.locked = any_unlocked;
        }
        for e in self.dm().edges.iter_mut().filter(|e| se.contains(&e.id)) {
            e.locked = any_unlocked;
        }
    }
    /// z-order: 2 = to front, 1 = forward, -1 = backward, -2 = to back
    pub fn reorder(&mut self, how: i32) {
        if self.sel.is_empty() {
            return;
        }
        self.push_undo("");
        let sel = self.sel.clone();
        let d = self.dm();
        match how {
            2 | -2 => {
                let (mut picked, rest): (Vec<Node>, Vec<Node>) = d.nodes.drain(..).partition(|n| sel.contains(&n.id));
                if how == 2 {
                    d.nodes = rest;
                    d.nodes.append(&mut picked);
                } else {
                    picked.extend(rest);
                    d.nodes = picked;
                }
            }
            1 => {
                for i in (0..d.nodes.len().saturating_sub(1)).rev() {
                    if sel.contains(&d.nodes[i].id) && !sel.contains(&d.nodes[i + 1].id) {
                        d.nodes.swap(i, i + 1);
                    }
                }
            }
            _ => {
                for i in 1..d.nodes.len() {
                    if sel.contains(&d.nodes[i].id) && !sel.contains(&d.nodes[i - 1].id) {
                        d.nodes.swap(i, i - 1);
                    }
                }
            }
        }
    }
    pub fn connect_selected(&mut self) {
        if self.sel.len() < 2 {
            return;
        }
        self.push_undo("");
        let sel = self.sel.clone();
        let org = self.d().kind == DiagramKind::OrgChart;
        for w in sel.windows(2) {
            let e = if org {
                Edge { from: w[0], to: w[1], kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, ..Default::default() }
            } else {
                Edge { from: w[0], to: w[1], ..Default::default() }
            };
            self.dm().add_edge(e);
        }
        self.dm().sync_managers();
    }
    pub fn create_edge(&mut self, from: Id, to: Id) -> Option<Id> {
        if from == to {
            return None;
        }
        let d = self.d();
        let both_org = d.node(from).map(|n| n.org.is_some()).unwrap_or(false) && d.node(to).map(|n| n.org.is_some()).unwrap_or(false);
        let mut e = Edge { from, to, color: self.edge_color(), ..Default::default() };
        if both_org {
            e.end_arrow = ArrowKind::None;
            if d.parent_of(to).is_none() && !d.descendants(to).contains(&from) {
                e.kind = EdgeKind::Hierarchy;
            } else {
                e.kind = EdgeKind::Functional;
                e.dash = Dash::Dashed;
            }
        }
        self.push_undo("");
        let id = self.dm().add_edge(e);
        if both_org {
            self.after_org_change(to);
        }
        self.sel.clear();
        self.sel_edges = vec![id];
        Some(id)
    }

    pub fn apply_layout(&mut self) {
        self.push_undo("");
        crate::layout::apply_layout(self.dm());
        self.dm().sync_managers();
        let id = self.d().id;
        if let Some(v) = self.views.get_mut(&id) {
            v.fitted = false;
        }
    }

    pub fn fit_view(&mut self) {
        self.view_state().fitted = false;
    }

    // ------------------------------------------------------------ pictures
    pub fn texture(&mut self, ctx: &egui::Context, id: &str) -> Option<(egui::TextureId, f32, f32)> {
        if let Some((t, w, h)) = self.textures.get(id) {
            return Some((t.id(), *w, *h));
        }
        let bytes = self.project.image_bytes(id)?;
        let img = image::load_from_memory(&bytes).ok()?;
        let img = if img.width().max(img.height()) > 2048 { img.thumbnail(2048, 2048) } else { img };
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width() as f32, rgba.height() as f32);
        let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
        let tex = ctx.load_texture(format!("img-{}", id), ci, egui::TextureOptions::LINEAR);
        let tid = tex.id();
        self.textures.insert(id.to_string(), (tex, w, h));
        Some((tid, w, h))
    }

    pub fn ensure_textures(&mut self, ctx: &egui::Context) -> HashMap<String, (egui::TextureId, f32, f32)> {
        let mut ids: Vec<String> = Vec::new();
        for n in &self.d().nodes {
            if let Some(p) = &n.photo {
                ids.push(p.clone());
            }
            if let Some(i) = n.icon.as_ref().and_then(|i| i.strip_prefix("img:")) {
                ids.push(i.to_string());
            }
        }
        if let Some(r) = &self.d().reference {
            ids.push(r.image.clone());
        }
        let mut out = HashMap::new();
        for id in ids {
            if let Some(t) = self.texture(ctx, &id) {
                out.insert(id, t);
            }
        }
        out
    }

    pub fn pick_image_bytes() -> Option<Vec<u8>> {
        let p = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file()?;
        let bytes = std::fs::read(&p).ok()?;
        // keep projects small: downscale very large photos
        let img = image::load_from_memory(&bytes).ok()?;
        if img.width().max(img.height()) > 600 {
            let t = img.thumbnail(600, 600);
            let mut out = Vec::new();
            t.to_rgb8().write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).ok()?;
            return Some(out);
        }
        Some(bytes)
    }

    // ------------------------------------------------------------ files
    pub fn title(&self) -> String {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| self.project.meta.name.clone());
        format!("{}{} – {}", if self.dirty { "● " } else { "" }, name, crate::update::APP_NAME)
    }

    pub fn request(&mut self, a: PendingAction) {
        if self.dirty && !matches!(self.mode, Mode::SelfTest(_)) {
            self.dialog = Dialog::ConfirmDiscard(a);
        } else {
            self.perform(a);
        }
    }

    pub fn perform(&mut self, a: PendingAction) {
        match a {
            PendingAction::New => {
                let mut p = Project::default();
                p.meta.name = if crate::i18n::is_italian() { "Nuovo progetto".into() } else { "New project".into() };
                p.diagrams = vec![Diagram::new(if crate::i18n::is_italian() { "Diagramma 1" } else { "Diagram 1" }, DiagramKind::Generic)];
                self.load_project(p, None);
            }
            PendingAction::Open => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Flowchart Master / SVG / PDF", &["orgm", "svg", "pdf"])
                    .add_filter("Flowchart Master project", &["orgm"])
                    .pick_file()
                {
                    self.open_path(&p);
                }
            }
            PendingAction::OpenPath(p) => self.open_path(&p),
            PendingAction::Template(k) => {
                let mut p = Project::default();
                let d = crate::samples::build(&k);
                p.meta.name = d.name.clone();
                p.diagrams = vec![d];
                self.load_project(p, None);
            }
            PendingAction::Quit => {
                self.allow_close = true;
            }
        }
    }

    pub fn load_project(&mut self, p: Project, path: Option<PathBuf>) {
        self.project = p;
        for (i, d) in self.project.diagrams.iter_mut().enumerate() {
            if d.id == 0 {
                d.id = i as Id + 1;
            }
        }
        // unique diagram ids
        let mut seen = HashSet::new();
        let mut next = self.project.diagrams.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        for d in self.project.diagrams.iter_mut() {
            if !seen.insert(d.id) {
                d.id = next;
                next += 1;
            }
        }
        self.path = path;
        self.cur = 0;
        self.views.clear();
        self.sel.clear();
        self.sel_edges.clear();
        self.undo.clear();
        self.redo.clear();
        self.textures.clear();
        self.dirty = false;
        self.editing = None;
    }

    pub fn open_path(&mut self, p: &std::path::Path) {
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let res: Result<Option<Project>, String> = match ext.as_str() {
            "svg" => match std::fs::read_to_string(p) {
                Ok(s) => match crate::interop::import_svg(&s) {
                    Ok(pr) => Ok(Some(pr)),
                    Err(_) => {
                        // fall back to reconstruction from the rendered picture
                        match crate::export_svg::rasterize(&s, 2.0) {
                            Ok(img) => {
                                let rgb = crate::ocr::flatten(&image::DynamicImage::ImageRgba8(img));
                                self.wizard = Some(crate::wizard::Wizard::with_image(rgb, p.to_string_lossy().to_string(), &self.settings));
                                Ok(None)
                            }
                            Err(e) => Err(e),
                        }
                    }
                },
                Err(e) => Err(e.to_string()),
            },
            "pdf" => match std::fs::read(p) {
                Ok(b) => match crate::export_pdf::embedded_project(&b) {
                    Some(pr) => Ok(Some(pr)),
                    None => {
                        self.wizard = Some(crate::wizard::Wizard::with_pdf(p, &self.settings));
                        Ok(None)
                    }
                },
                Err(e) => Err(e.to_string()),
            },
            "png" | "jpg" | "jpeg" => {
                self.wizard = Some(crate::wizard::Wizard::with_path(p, &self.settings));
                Ok(None)
            }
            "csv" => std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|s| {
                let style = self.themed_style(&Node { shape: ShapeKind::OrgCard, org: Some(OrgData::default()), ..Default::default() }, 1);
                crate::interop::import_csv(&s, &style).map(|mut d| {
                    crate::theme::apply_theme(&mut d, "corporate");
                    let mut pr = Project::default();
                    pr.meta.name = d.name.clone();
                    pr.diagrams = vec![d];
                    Some(pr)
                })
            }),
            _ => Project::load(p).map(Some),
        };
        match res {
            Ok(Some(pr)) => {
                let keep_path = ext == "orgm";
                self.load_project(pr, if keep_path { Some(p.to_path_buf()) } else { None });
                if keep_path {
                    self.settings.add_recent(p);
                    self.settings.save();
                }
                if !keep_path {
                    self.dirty = true;
                }
                self.set_status(format!("{} {}", if crate::i18n::is_italian() { "Aperto" } else { "Opened" }, p.display()));
            }
            Ok(None) => {}
            Err(e) => self.message(t("misc.error"), e),
        }
    }

    pub fn save(&mut self, as_new: bool) -> bool {
        let path = if as_new || self.path.is_none() {
            let name = format!("{}.orgm", sanitize(&self.project.meta.name));
            match rfd::FileDialog::new().add_filter("Flowchart Master project", &["orgm"]).set_file_name(name).save_file() {
                Some(p) => p,
                None => return false,
            }
        } else {
            self.path.clone().unwrap()
        };
        self.save_to(&path, true)
    }

    pub fn save_to(&mut self, path: &std::path::Path, adopt: bool) -> bool {
        self.project.meta.modified = crate::util::now_string();
        match self.project.save(path) {
            Ok(()) => {
                if adopt {
                    self.path = Some(path.to_path_buf());
                    self.dirty = false;
                    self.settings.add_recent(path);
                    self.settings.save();
                }
                self.set_status(format!("{} {}", t("misc.saved"), path.display()));
                true
            }
            Err(e) => {
                self.message(t("misc.error"), e);
                false
            }
        }
    }

    pub fn save_copy(&mut self) {
        let name = format!("{} - copy.orgm", sanitize(&self.project.meta.name));
        if let Some(p) = rfd::FileDialog::new().add_filter("Flowchart Master project", &["orgm"]).set_file_name(name).save_file() {
            self.save_to(&p, false);
        }
    }

    pub fn save_version(&mut self, label: &str) {
        let entry = VersionEntry { timestamp: crate::util::now_string(), label: label.to_string(), diagrams: self.project.diagrams.clone() };
        self.project.history.push(entry);
        if self.project.history.len() > 50 {
            self.project.history.remove(0);
        }
        self.mark_dirty();
    }

    pub fn tick_autosave(&mut self) {
        if self.mode != Mode::Normal || !self.autosave_dirty {
            return;
        }
        let every = self.settings.autosave_secs.max(10) as f64;
        if self.now - self.last_autosave < every {
            return;
        }
        self.last_autosave = self.now;
        self.autosave_dirty = false;
        if let Some(r) = &self.recovery {
            r.autosave(&self.project);
        }
        if self.settings.autosave_file && self.dirty {
            if let Some(p) = self.path.clone() {
                self.project.meta.modified = crate::util::now_string();
                if self.project.save(&p).is_ok() {
                    self.dirty = false;
                }
            }
        }
        self.set_status(format!("{} {}", t("misc.autosaved"), crate::util::now_string()));
    }

    pub fn add_diagram(&mut self, d: Diagram) {
        let mut d = d;
        d.id = self.project.diagrams.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        self.push_undo("");
        self.project.diagrams.push(d);
        self.cur = self.project.diagrams.len() - 1;
        self.sel.clear();
        self.sel_edges.clear();
    }

    pub fn switch_to(&mut self, i: usize) {
        if i < self.project.diagrams.len() {
            self.cur = i;
            self.sel.clear();
            self.sel_edges.clear();
            self.editing = None;
        }
    }

    pub fn selection_set(&self) -> Option<HashSet<Id>> {
        if self.sel.is_empty() {
            None
        } else {
            Some(self.sel.iter().copied().collect())
        }
    }
}

pub fn sanitize(s: &str) -> String {
    let s: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    if s.trim().is_empty() {
        "diagram".into()
    } else {
        s.trim().to_string()
    }
}
