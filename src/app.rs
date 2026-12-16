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
    /// Middle segment of a connector; `start` = screen position of the press (small movements are ignored).
    EdgeMid { id: Id, pushed: bool, start: Pos2 },
    /// One end of a connector (`from_end` = the start end), dragged to another block.
    EdgeEnd { id: Id, from_end: bool },
    Minimap,
}

/// What "Copy format" keeps of a connector.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeFormat {
    pub color: Rgba,
    pub width: f32,
    pub dash: Dash,
    pub start_arrow: ArrowKind,
    pub end_arrow: ArrowKind,
    pub routing: Routing,
}

/// A highlighted recurring distance: a dimension line from `from` to `to` along one axis, at `at` on the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistMark {
    pub horiz: bool,
    pub from: f32,
    pub to: f32,
    pub at: f32,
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
    /// Documents of a session that did not end normally (one per tab).
    Recovery(Vec<Project>),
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
    /// Leave the program: asks about every modified document, one after the other.
    Quit,
    /// Close a document tab (by its unique number); asks first when it is modified.
    CloseDoc(u64),
}

/// What belongs to one open document. The active one lives in the fields of `App`
/// (so the editing code stays as it is); the others are parked here.
#[derive(Default)]
pub struct DocState {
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
}

/// One tab of the document bar. `state` is empty for the active tab (its content is in `App`).
pub struct Doc {
    pub uid: u64,
    pub state: DocState,
}

/// The green "saved" box shown over the canvas for a few seconds.
#[derive(Clone, Debug)]
pub struct Notice {
    pub title: String,
    pub detail: String,
    pub time: f64,
}

/// How long a save confirmation stays on screen, in seconds.
pub const NOTICE_SECS: f64 = 4.0;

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
    /// The pages bar (the diagrams inside the file).
    pub tabs: bool,
    /// The document tabs bar.
    pub doc_tabs: bool,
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
    pub edge_clip: Option<EdgeFormat>,
    pub settings: Settings,
    pub textures: HashMap<String, (TextureHandle, f32, f32)>,
    pub tool: Tool,
    pub drag: Drag,
    pub editing: Option<TextEdit>,
    pub free_pts: Vec<Pos2>,
    pub lib_drag: Option<LibItem>,
    pub guides: Vec<(bool, f32)>,
    /// Recurring distances highlighted while a block is dragged.
    pub dist_marks: Vec<DistMark>,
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
    /// Open documents, in tab order. The slot `active` is empty: that document is in the fields above.
    pub docs: Vec<Doc>,
    pub active: usize,
    pub next_uid: u64,
    /// Documents the person chose to discard while leaving the program (so they are not asked again).
    pub quit_skip: Vec<u64>,
    /// Closing is held back a moment so the last "saved" box can be seen.
    pub quit_at: Option<f64>,
    pub notice: Option<Notice>,
    /// Scroll the document bar to the active tab on the next frame.
    pub tab_scroll: bool,
    /// Where the document tabs and the page tabs were drawn this frame (for the self-test's pointer drag).
    pub doc_rects: Vec<Rect>,
    pub page_rects: Vec<Rect>,
    /// Files handed over by a second start of the program.
    pub open_rx: Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    /// Window title last sent to the system (sending it again would wake the window every frame).
    pub shown_title: String,
}

/// Marks Windows-clipboard text that carries copied shapes.
pub const CLIP_TAG: &str = "FLOWCHART-MASTER-SHAPES:";

pub fn labels() -> Labels {
    Labels { vacant: t("org.vacant_label").into(), temporary: t("org.temp_label").into() }
}

/// Local time of day "HH:MM:SS" (the saved-box shows the person's clock, not UTC).
pub fn local_time() -> String {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            fields: [u16; 8], // year, month, day of week, day, hour, minute, second, milliseconds
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(t: *mut SystemTime);
        }
        let mut t = SystemTime { fields: [0; 8] };
        unsafe { GetLocalTime(&mut t) };
        return format!("{:02}:{:02}:{:02}", t.fields[4], t.fields[5], t.fields[6]);
    }
    #[cfg(not(windows))]
    {
        crate::util::now_string().split(' ').nth(1).unwrap_or("").to_string()
    }
}

/// The empty project a new tab starts with.
pub fn blank_project() -> Project {
    let it = crate::i18n::is_italian();
    let mut p = Project::default();
    p.meta.name = if it { "Nuovo progetto".into() } else { "New project".into() };
    p.diagrams = vec![Diagram::new(if it { "Diagramma 1" } else { "Diagram 1" }, DiagramKind::Generic)];
    p
}

impl App {
    pub fn new(cc: &eframe::CreationContext, mode: Mode, open: Vec<PathBuf>) -> App {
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
            edge_clip: None,
            settings,
            textures: HashMap::new(),
            tool: Tool::Select,
            drag: Drag::None,
            editing: None,
            free_pts: Vec::new(),
            lib_drag: None,
            guides: Vec::new(),
            dist_marks: Vec::new(),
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
            docs: vec![Doc { uid: 1, state: DocState::default() }],
            active: 0,
            // unique across sessions, so a recovery copy never clashes with an older one
            next_uid: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1),
            quit_skip: Vec::new(),
            quit_at: None,
            notice: None,
            tab_scroll: false,
            doc_rects: Vec::new(),
            page_rects: Vec::new(),
            open_rx: None,
            shown_title: String::new(),
        };
        app.docs[0].uid = app.next_uid;
        if mode == Mode::Normal {
            app.open_rx = Some(crate::single::watch(cc.egui_ctx.clone()));
        }
        // the untouched sample is replaced by the first file opened
        app.welcome_look = Some((false, app.project.diagrams.clone()));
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
            let mut rec = Recovery::new();
            let lost = rec.start();
            if !lost.is_empty() {
                app.dialog = Dialog::Recovery(lost);
            }
            app.recovery = Some(rec);
        }
        if let Mode::SelfTest(_) = &mode {
            app.selftest = Some(crate::selftest::SelfTest::new());
        }
        for p in &open {
            app.open_path(p);
        }
        if let (Mode::Screenshot(_), Some(l)) = (&mode, std::env::var_os("ORGANIGRAM_LANG")) {
            app.settings.italian = l == "it";
            crate::i18n::set_italian(app.settings.italian);
            app.project = crate::samples::welcome_project();
        }
        if let (Mode::Screenshot(_), Some(_)) = (&mode, std::env::var_os("ORGANIGRAM_SHOT_TABS")) {
            // diagnostic: a few open documents, one of them modified
            app.welcome_look = None;
            for (i, k) in ["flow_process", "org_corporate"].iter().enumerate() {
                let d = crate::samples::build(k);
                let mut p = Project::default();
                p.meta.name = d.name.clone();
                p.diagrams = vec![d];
                app.open_doc(p, None, i == 1);
            }
            app.switch_doc(0);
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
        // plain start (no file asked for, nothing to recover): the last file, else one empty tab
        if mode == Mode::Normal && open.is_empty() && matches!(app.dialog, Dialog::None) {
            app.open_last_or_untitled();
        }
        app
    }

    /// Start-up: open the most recent file that is still on disk; when there is none, or it cannot be
    /// read, one empty "Untitled" tab (with a short note in the status bar, no dialog).
    fn open_last_or_untitled(&mut self) {
        let it = crate::i18n::is_italian();
        let mut note = None;
        if let Some(p) = self.settings.recent.iter().map(PathBuf::from).find(|p| p.is_file()) {
            match Project::load(&p) {
                Ok(pr) => {
                    self.open_doc(pr, Some(p.clone()), false);
                    self.set_status(format!("{} {}", if it { "Aperto" } else { "Opened" }, p.display()));
                    return;
                }
                Err(e) => note = Some(format!("{} {}: {}", if it { "Impossibile aprire" } else { "Could not open" }, p.display(), e)),
            }
        }
        let mut p = blank_project();
        p.meta.name = if it { "Senza titolo".into() } else { "Untitled".into() };
        self.open_doc(p, None, false);
        if let Some(n) = note {
            self.set_status(n);
        }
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
        let lim = self.settings.undo_limit.clamp(10, 2000);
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
    /// Delete the selected blocks and connectors, and nothing else: the connectors of a
    /// deleted block go with it, but the other blocks are neither reconnected nor moved.
    pub fn delete_selection(&mut self) {
        let d = self.d();
        let ids: Vec<Id> = self.sel.iter().copied().filter(|i| d.node(*i).map(|n| !n.locked).unwrap_or(false)).collect();
        let eids: Vec<Id> = self.sel_edges.iter().copied().filter(|i| d.edge(*i).map(|e| !e.locked).unwrap_or(false)).collect();
        if ids.is_empty() && eids.is_empty() {
            return;
        }
        self.push_undo("");
        let d = self.dm();
        d.edges.retain(|e| !eids.contains(&e.id));
        d.remove_nodes(&ids);
        d.sync_managers();
        self.sel.clear();
        self.sel_edges.clear();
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

    /// Apply an edit made in the connector panel (`first` = the connector before, `e` = after)
    /// to every selected connector, as one undo step.
    pub fn apply_edge_edit(&mut self, first: &Edge, mut e: Edge) {
        if e == *first {
            return;
        }
        if e.kind != first.kind {
            if e.kind == EdgeKind::Functional {
                e.dash = Dash::Dashed;
            } else if first.kind == EdgeKind::Functional {
                e.dash = Dash::Solid;
            }
        }
        self.push_undo(&format!("edge{}", first.id));
        let ids = self.sel_edges.clone();
        let d = self.dm();
        for m in d.edges.iter_mut().filter(|m| ids.contains(&m.id)) {
            if m.id == first.id {
                *m = e.clone();
            } else {
                macro_rules! f {
                    ($($x:ident),*) => { $( if first.$x != e.$x { m.$x = e.$x.clone(); } )* };
                }
                f!(routing, color, width, dash, start_arrow, end_arrow, kind, locked, from_side, to_side, mid);
            }
        }
        d.sync_managers();
    }

    /// Move one end of a connector onto another block (`from_end` = the start end).
    /// Returns false, changing nothing, when the connector is locked, the target is one of its
    /// own ends, or a reporting line would become a cycle.
    pub fn reconnect_edge(&mut self, id: Id, from_end: bool, target: Id) -> bool {
        let Some(e) = self.d().edge(id).cloned() else { return false };
        let (own, other) = if from_end { (e.from, e.to) } else { (e.to, e.from) };
        if e.locked || target == own || target == other || self.d().node(target).is_none() {
            return false;
        }
        let (nf, nt) = if from_end { (target, e.to) } else { (e.from, target) };
        if e.kind == EdgeKind::Hierarchy {
            let mut tmp = self.d().clone();
            tmp.edges.retain(|x| x.id != id);
            if tmp.descendants(nt).contains(&nf) {
                self.set_status(if crate::i18n::is_italian() { "Impossibile: creerebbe un ciclo" } else { "Not possible: it would create a reporting cycle" });
                return false;
            }
        }
        self.push_undo("");
        if let Some(m) = self.dm().edge_mut(id) {
            m.from = nf;
            m.to = nt;
            if from_end {
                m.from_side = Side::Auto;
            } else {
                m.to_side = Side::Auto;
            }
        }
        self.dm().sync_managers();
        if e.kind == EdgeKind::Hierarchy {
            self.after_org_change(nt);
        }
        true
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
        // pictures no page uses any more (replaced or removed) give their texture back, now and then
        if self.frame % 300 == 0 && !self.textures.is_empty() {
            let used: HashSet<String> = self
                .project
                .diagrams
                .iter()
                .flat_map(|d| {
                    d.nodes.iter().flat_map(|n| n.photo.iter().cloned().chain(n.icon.as_ref().and_then(|i| i.strip_prefix("img:")).map(String::from))).chain(d.reference.iter().map(|r| r.image.clone()))
                })
                .collect();
            self.textures.retain(|k, _| used.contains(k));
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

    // ------------------------------------------------------------ documents (tabs)
    /// The first modified document (the active one counts) that was not already given up.
    fn next_dirty_doc(&self) -> Option<usize> {
        (0..self.docs.len()).find(|&i| self.doc_dirty(i) && !self.quit_skip.contains(&self.docs[i].uid))
    }

    pub fn any_dirty(&self) -> bool {
        (0..self.docs.len()).any(|i| self.doc_dirty(i))
    }

    pub fn doc_dirty(&self, i: usize) -> bool {
        if i == self.active {
            self.dirty
        } else {
            self.docs[i].state.dirty
        }
    }

    pub fn doc_path(&self, i: usize) -> Option<&PathBuf> {
        if i == self.active {
            self.path.as_ref()
        } else {
            self.docs[i].state.path.as_ref()
        }
    }

    /// Tab label: the file name, or the project name while it has no file yet.
    pub fn doc_name(&self, i: usize) -> String {
        let meta = if i == self.active { &self.project.meta.name } else { &self.docs[i].state.project.meta.name };
        self.doc_path(i).and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| meta.clone())
    }

    /// Persist settings (never from the automated check runs).
    pub fn save_settings(&self) {
        if self.mode == Mode::Normal {
            self.settings.save();
        }
    }

    /// Move the active document out of the `App` fields (leaving them empty).
    fn take_live(&mut self) -> DocState {
        DocState {
            project: std::mem::take(&mut self.project),
            path: self.path.take(),
            cur: std::mem::take(&mut self.cur),
            views: std::mem::take(&mut self.views),
            sel: std::mem::take(&mut self.sel),
            sel_edges: std::mem::take(&mut self.sel_edges),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            last_undo: std::mem::take(&mut self.last_undo),
            dirty: std::mem::take(&mut self.dirty),
            autosave_dirty: std::mem::take(&mut self.autosave_dirty),
        }
    }

    fn put_live(&mut self, s: DocState) {
        self.project = s.project;
        self.path = s.path;
        self.cur = s.cur;
        self.views = s.views;
        self.sel = s.sel;
        self.sel_edges = s.sel_edges;
        self.undo = s.undo;
        self.redo = s.redo;
        self.last_undo = s.last_undo;
        self.dirty = s.dirty;
        self.autosave_dirty = s.autosave_dirty;
    }

    /// Whatever belonged to the previous tab must not leak into the new one.
    fn after_doc_change(&mut self) {
        self.editing = None;
        self.drag = Drag::None;
        self.free_pts.clear();
        self.guides.clear();
        self.dist_marks.clear();
        self.hover_parent = None;
        self.textures.clear(); // picture ids ("img1"…) are per project
        self.welcome_look = None;
        self.tab_scroll = true;
    }

    pub fn switch_doc(&mut self, i: usize) {
        if i >= self.docs.len() || i == self.active {
            return;
        }
        let live = self.take_live();
        self.docs[self.active].state = live;
        let next = std::mem::take(&mut self.docs[i].state);
        self.put_live(next);
        self.active = i;
        self.after_doc_change();
    }

    /// The active tab is an unnamed, empty, untouched project (or the untouched start-up sample):
    /// a new document takes its place instead of opening a tab next to it.
    pub fn active_replaceable(&self) -> bool {
        self.path.is_none()
            && !self.dirty
            && self.undo.is_empty()
            && self.redo.is_empty()
            && self.project.history.is_empty()
            && (self.welcome_look.is_some() || self.project.diagrams.iter().all(|d| d.nodes.is_empty()))
    }

    /// Show `p` in a new tab (it replaces the active tab when that one is replaceable) and make it active.
    pub fn open_doc(&mut self, p: Project, path: Option<PathBuf>, dirty: bool) {
        if !self.active_replaceable() {
            let live = self.take_live();
            self.docs[self.active].state = live;
            self.next_uid += 1;
            self.docs.push(Doc { uid: self.next_uid, state: DocState::default() });
            self.active = self.docs.len() - 1;
        }
        self.load_project(p, path);
        self.dirty = dirty;
        self.autosave_dirty = dirty;
        self.after_doc_change();
    }

    /// Close tab `i` without asking. The last tab is replaced by a new empty project.
    pub fn close_doc(&mut self, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        if let Some(r) = &self.recovery {
            r.forget(self.docs[i].uid);
        }
        if self.docs.len() == 1 {
            self.load_project(blank_project(), None);
            self.after_doc_change();
            return;
        }
        if i == self.active {
            self.docs.remove(i);
            let j = i.min(self.docs.len() - 1); // the tab that slid into this place, else the last
            let next = std::mem::take(&mut self.docs[j].state);
            self.put_live(next);
            self.active = j;
            self.after_doc_change();
        } else {
            self.docs.remove(i);
            if i < self.active {
                self.active -= 1;
            }
        }
    }

    /// Drag a document tab from place `from` to place `to` (the tab keeps being the active one if it was).
    pub fn move_doc(&mut self, from: usize, to: usize) {
        if from >= self.docs.len() || to >= self.docs.len() || from == to {
            return;
        }
        let d = self.docs.remove(from);
        self.docs.insert(to, d);
        let a = self.active;
        self.active = if a == from {
            to
        } else {
            let r = if a > from { a - 1 } else { a }; // place after the removal
            if to <= r {
                r + 1
            } else {
                r
            }
        };
    }

    /// Drag a page (diagram) from place `from` to place `to`; one undo step.
    pub fn move_page(&mut self, from: usize, to: usize) {
        let n = self.project.diagrams.len();
        if from >= n || to >= n || from == to {
            return;
        }
        self.push_undo("");
        let cur_id = self.d().id;
        let d = self.project.diagrams.remove(from);
        self.project.diagrams.insert(to, d);
        self.cur = self.project.diagrams.iter().position(|d| d.id == cur_id).unwrap_or(0);
    }

    /// Tab of the document already showing this file, if any.
    pub fn find_doc(&self, p: &std::path::Path) -> Option<usize> {
        let canon = |x: &std::path::Path| std::fs::canonicalize(x).unwrap_or_else(|_| x.to_path_buf());
        let want = canon(p);
        (0..self.docs.len()).find(|&i| self.doc_path(i).map(|q| q == p || canon(q) == want).unwrap_or(false))
    }

    pub fn request(&mut self, a: PendingAction) {
        match a {
            PendingAction::Quit => match self.next_dirty_doc() {
                Some(i) => {
                    self.switch_doc(i);
                    self.dialog = Dialog::ConfirmDiscard(PendingAction::Quit);
                }
                None => self.perform(PendingAction::Quit),
            },
            PendingAction::CloseDoc(uid) => match self.docs.iter().position(|d| d.uid == uid) {
                Some(i) if self.doc_dirty(i) => {
                    self.switch_doc(i);
                    self.dialog = Dialog::ConfirmDiscard(a);
                }
                Some(i) => self.close_doc(i),
                None => {}
            },
            // every other action opens a new tab: nothing is lost, nothing to ask
            other => self.perform(other),
        }
    }

    pub fn perform(&mut self, a: PendingAction) {
        match a {
            PendingAction::New => self.open_doc(blank_project(), None, false),
            PendingAction::CloseDoc(uid) => {
                if let Some(i) = self.docs.iter().position(|d| d.uid == uid) {
                    self.close_doc(i);
                }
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
                self.open_doc(p, None, false);
            }
            PendingAction::Quit => {
                // a "saved" box is still fresh: leave it on screen a moment before the window goes
                self.quit_at = match &self.notice {
                    Some(n) if self.mode == Mode::Normal && self.now - n.time < 1.0 => Some(n.time + 1.6),
                    _ => None,
                };
                self.allow_close = self.quit_at.is_none();
            }
        }
    }

    /// Continue what a "save / discard / cancel" question was about, now that this document is settled.
    pub fn after_confirm(&mut self, a: PendingAction) {
        match a {
            PendingAction::Quit => self.request(PendingAction::Quit),
            PendingAction::CloseDoc(uid) => self.request(PendingAction::CloseDoc(uid)),
            other => self.perform(other),
        }
    }

    /// Whatever a call put in `self.dialog` (the dialog code assigns its own result afterwards).
    pub fn take_dialog(&mut self) -> Dialog {
        std::mem::replace(&mut self.dialog, Dialog::None)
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
        self.last_undo = (0.0, String::new());
        self.textures.clear();
        self.dirty = false;
        self.autosave_dirty = false;
        self.editing = None;
        self.welcome_look = None;
    }

    pub fn open_path(&mut self, p: &std::path::Path) {
        // a file that is already open: just go to its tab
        if let Some(i) = self.find_doc(p) {
            self.switch_doc(i);
            self.set_status(format!("{} {}", if crate::i18n::is_italian() { "Già aperto" } else { "Already open" }, p.display()));
            return;
        }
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
                // imports have no file of their own yet: they open as modified
                self.open_doc(pr, if keep_path { Some(p.to_path_buf()) } else { None }, !keep_path);
                if keep_path {
                    self.settings.add_recent(p);
                    self.save_settings();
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
        self.save_to(&path)
    }

    /// The green "saved" box: `title` over the file name and the time.
    pub fn notify_saved(&mut self, title: &str, path: &std::path::Path) {
        let name = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string());
        self.notice = Some(Notice { title: title.to_string(), detail: format!("{} · {}", name, local_time()), time: self.now });
    }

    /// Is the "saved" box still to be shown at time `now`? (4 seconds.)
    pub fn notice_visible(&self, now: f64) -> bool {
        self.notice.as_ref().map(|n| now - n.time < NOTICE_SECS).unwrap_or(false)
    }

    pub fn save_to(&mut self, path: &std::path::Path) -> bool {
        self.project.meta.modified = crate::util::now_string();
        match self.project.save(path) {
            Ok(()) => {
                self.path = Some(path.to_path_buf());
                self.dirty = false;
                self.autosave_dirty = false;
                if let Some(r) = &self.recovery {
                    r.forget(self.docs[self.active].uid);
                }
                self.settings.add_recent(path);
                self.save_settings();
                self.set_status(format!("{} {}", t("misc.saved"), path.display()));
                self.notify_saved(t("misc.saved"), path);
                true
            }
            Err(e) => {
                self.message(t("misc.error"), e);
                false
            }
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
        if self.mode != Mode::Normal || !(self.autosave_dirty || self.docs.iter().any(|d| d.state.autosave_dirty)) {
            return;
        }
        let every = self.settings.autosave_secs.max(10) as f64;
        if self.now - self.last_autosave < every {
            return;
        }
        self.last_autosave = self.now;
        self.autosave_all();
    }

    /// Autosave every modified document (each tab): a recovery copy, and the file itself when
    /// the setting allows. The file saves show the "Salvataggio automatico" box.
    pub fn autosave_all(&mut self) {
        let to_file = self.settings.autosave_file;
        let active = self.active;
        let rec = &self.recovery;
        let mut saved: Vec<PathBuf> = Vec::new();
        let live_uid = self.docs[active].uid;
        saved.extend(autosave_one(rec, live_uid, &mut self.project, &self.path, &mut self.dirty, &mut self.autosave_dirty, to_file));
        for (i, d) in self.docs.iter_mut().enumerate() {
            if i != active {
                let s = &mut d.state;
                saved.extend(autosave_one(rec, d.uid, &mut s.project, &s.path, &mut s.dirty, &mut s.autosave_dirty, to_file));
            }
        }
        self.set_status(format!("{} {}", t("misc.autosaved"), crate::util::now_string()));
        if let Some(p) = saved.first() {
            let p = p.clone();
            self.notify_saved(t("misc.autosaved"), &p);
        }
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

/// Autosave one document if it changed since the last time. Returns the file it was saved to.
fn autosave_one(rec: &Option<Recovery>, uid: u64, project: &mut Project, path: &Option<PathBuf>, dirty: &mut bool, auto: &mut bool, to_file: bool) -> Option<PathBuf> {
    if !*auto {
        return None;
    }
    *auto = false;
    if let Some(r) = rec {
        r.autosave(uid, project);
    }
    let mut saved = None;
    if to_file && *dirty {
        if let Some(p) = path {
            project.meta.modified = crate::util::now_string();
            if project.save(p).is_ok() {
                *dirty = false;
                saved = Some(p.clone());
            }
        }
    }
    if !*dirty {
        if let Some(r) = rec {
            r.forget(uid); // saved on its file: nothing to recover
        }
    }
    saved
}

pub fn sanitize(s: &str) -> String {
    let s: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    if s.trim().is_empty() {
        "diagram".into()
    } else {
        s.trim().to_string()
    }
}
