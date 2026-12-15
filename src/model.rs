//! Data model: projects, diagrams, nodes (blocks) and edges (connectors).
//! Everything here is serialised as the native `.orgm` project format (JSON).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Id = u64;
pub type Rgba = [u8; 4];

pub const FORMAT_TAG: &str = "organigram-project";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeKind {
    Rect,
    Rounded,
    Ellipse,
    Diamond,
    Hexagon,
    Octagon,
    Parallelogram,
    Document,
    Database,
    Terminal,
    Triangle,
    Note,
    Subroutine,
    Star,
    OrgCard,
    Container,
    Swimlane,
    Text,
    Freeform,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 19] = [
        ShapeKind::Rect,
        ShapeKind::Rounded,
        ShapeKind::Ellipse,
        ShapeKind::Diamond,
        ShapeKind::Hexagon,
        ShapeKind::Octagon,
        ShapeKind::Parallelogram,
        ShapeKind::Document,
        ShapeKind::Database,
        ShapeKind::Terminal,
        ShapeKind::Triangle,
        ShapeKind::Note,
        ShapeKind::Subroutine,
        ShapeKind::Star,
        ShapeKind::OrgCard,
        ShapeKind::Container,
        ShapeKind::Swimlane,
        ShapeKind::Text,
        ShapeKind::Freeform,
    ];
    pub fn key(self) -> &'static str {
        match self {
            ShapeKind::Rect => "shape.rect",
            ShapeKind::Rounded => "shape.rounded",
            ShapeKind::Ellipse => "shape.ellipse",
            ShapeKind::Diamond => "shape.diamond",
            ShapeKind::Hexagon => "shape.hexagon",
            ShapeKind::Octagon => "shape.octagon",
            ShapeKind::Parallelogram => "shape.parallelogram",
            ShapeKind::Document => "shape.document",
            ShapeKind::Database => "shape.database",
            ShapeKind::Terminal => "shape.terminal",
            ShapeKind::Triangle => "shape.triangle",
            ShapeKind::Note => "shape.note",
            ShapeKind::Subroutine => "shape.subroutine",
            ShapeKind::Star => "shape.star",
            ShapeKind::OrgCard => "shape.orgcard",
            ShapeKind::Container => "shape.container",
            ShapeKind::Swimlane => "shape.swimlane",
            ShapeKind::Text => "shape.text",
            ShapeKind::Freeform => "shape.freeform",
        }
    }
    /// Containers are drawn behind other nodes and hold them.
    pub fn is_container(self) -> bool {
        matches!(self, ShapeKind::Container | ShapeKind::Swimlane)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dash {
    Solid,
    Dashed,
    Dotted,
    LongDash,
    DashDot,
    DashDotDot,
    ShortDash,
    SparseDot,
    Double,
}

impl Dash {
    pub const ALL: [Dash; 9] =
        [Dash::Solid, Dash::Dashed, Dash::Dotted, Dash::LongDash, Dash::DashDot, Dash::DashDotDot, Dash::ShortDash, Dash::SparseDot, Dash::Double];

    /// On/off lengths for a line of width `w` (empty = continuous).
    pub fn pattern(self, w: f32) -> Vec<f32> {
        let dot = (w * 1.2).max(1.0);
        let gap = 2.5 + w * 1.5;
        match self {
            Dash::Solid | Dash::Double => vec![],
            Dash::Dashed => vec![6.0 + w * 2.0, 4.0 + w * 1.5],
            Dash::Dotted => vec![dot, gap],
            Dash::LongDash => vec![14.0 + w * 3.0, 5.0 + w * 1.5],
            Dash::DashDot => vec![9.0 + w * 2.0, gap, dot, gap],
            Dash::DashDotDot => vec![9.0 + w * 2.0, gap, dot, gap, dot, gap],
            Dash::ShortDash => vec![3.0 + w, 3.0 + w],
            Dash::SparseDot => vec![dot, 6.0 + w * 2.5],
        }
    }

    pub fn name(self) -> &'static str {
        let it = crate::i18n::is_italian();
        match (self, it) {
            (Dash::Solid, false) => "Solid",
            (Dash::Solid, true) => "Continua",
            (Dash::Dashed, false) => "Dashed",
            (Dash::Dashed, true) => "Tratteggiata",
            (Dash::Dotted, false) => "Dotted",
            (Dash::Dotted, true) => "Punteggiata",
            (Dash::LongDash, false) => "Long dash",
            (Dash::LongDash, true) => "Tratto lungo",
            (Dash::DashDot, false) => "Dash-dot",
            (Dash::DashDot, true) => "Tratto-punto",
            (Dash::DashDotDot, false) => "Dash-dot-dot",
            (Dash::DashDotDot, true) => "Tratto-punto-punto",
            (Dash::ShortDash, false) => "Short dash",
            (Dash::ShortDash, true) => "Tratto corto",
            (Dash::SparseDot, false) => "Sparse dots",
            (Dash::SparseDot, true) => "Punti radi",
            (Dash::Double, false) => "Double",
            (Dash::Double, true) => "Doppia",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IconPos {
    Left,
    Top,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub fill: Rgba,
    pub border: Rgba,
    pub border_width: f32,
    pub border_dash: Dash,
    pub corner_radius: f32,
    pub shadow: bool,
    pub opacity: f32,
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub text_color: Rgba,
    pub h_align: HAlign,
    pub v_align: VAlign,
    pub icon_pos: IconPos,
    pub padding: f32,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            fill: [255, 255, 255, 255],
            border: [60, 72, 88, 255],
            border_width: 1.5,
            border_dash: Dash::Solid,
            corner_radius: 8.0,
            shadow: false,
            opacity: 1.0,
            font_family: "Sans".into(),
            font_size: 13.0,
            bold: false,
            italic: false,
            text_color: [30, 34, 40, 255],
            h_align: HAlign::Center,
            v_align: VAlign::Middle,
            icon_pos: IconPos::Left,
            padding: 8.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PositionStatus {
    Occupied,
    Vacant,
    Temporary,
}

/// Which org fields are written inside the block (drawn in this order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrgShow {
    pub title: bool,
    pub name: bool,
    pub department: bool,
    pub area: bool,
    pub manager: bool,
    pub description: bool,
    pub responsibilities: bool,
    pub contact: bool,
    pub employment: bool,
    pub status: bool,
}

impl Default for OrgShow {
    fn default() -> Self {
        OrgShow {
            title: true,
            name: true,
            department: false,
            area: false,
            manager: false,
            description: false,
            responsibilities: false,
            contact: false,
            employment: false,
            status: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrgData {
    pub name: String,
    pub title: String,
    pub department: String,
    pub area: String,
    pub manager: String,
    pub description: String,
    pub responsibilities: String,
    pub contact: String,
    pub employment: String,
    pub status: PositionStatus,
    /// Old files (and the import wizard) only have these two; used while `show` is unset.
    pub show_department: bool,
    pub show_contact: bool,
    /// Fields shown in the block; unset = role and name plus whatever `show_department` / `show_contact` say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show: Option<OrgShow>,
    /// Staff/assistant position: drawn beside its manager, not on the next level.
    pub assistant: bool,
}

impl Default for OrgData {
    fn default() -> Self {
        OrgData {
            name: String::new(),
            title: String::new(),
            department: String::new(),
            area: String::new(),
            manager: String::new(),
            description: String::new(),
            responsibilities: String::new(),
            contact: String::new(),
            employment: String::new(),
            status: PositionStatus::Occupied,
            show_department: true,
            show_contact: false,
            show: None,
            assistant: false,
        }
    }
}

impl OrgData {
    /// The fields to draw: the explicit choice, else the one old files imply.
    pub fn shown(&self) -> OrgShow {
        self.show.unwrap_or(OrgShow { department: self.show_department, contact: self.show_contact, ..OrgShow::default() })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RefImage {
    pub image: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub opacity: f32,
    pub visible: bool,
}

impl Default for RefImage {
    fn default() -> Self {
        RefImage { image: String::new(), x: 0.0, y: 0.0, w: 100.0, h: 100.0, opacity: 0.35, visible: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    pub id: Id,
    pub shape: ShapeKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub style: Style,
    pub org: Option<OrgData>,
    /// Built-in icon name, or "img:<image id>" for a custom picture icon.
    pub icon: Option<String>,
    /// Image id of a photograph (stored in `Project::images`).
    pub photo: Option<String>,
    pub locked: bool,
    pub group: Option<Id>,
    /// Freeform polygon points, normalised to 0..1 inside the node box.
    pub points: Vec<[f32; 2]>,
    /// Marked by the reconstruction engine when recognition confidence was low.
    pub uncertain: bool,
}

impl Default for Node {
    fn default() -> Self {
        Node {
            id: 0,
            shape: ShapeKind::Rounded,
            x: 0.0,
            y: 0.0,
            w: 160.0,
            h: 70.0,
            text: String::new(),
            style: Style::default(),
            org: None,
            icon: None,
            photo: None,
            locked: false,
            group: None,
            points: Vec::new(),
            uncertain: false,
        }
    }
}

impl Node {
    pub fn center(&self) -> [f32; 2] {
        [self.x + self.w * 0.5, self.y + self.h * 0.5]
    }
    pub fn contains(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x && p[0] <= self.x + self.w && p[1] >= self.y && p[1] <= self.y + self.h
    }
    pub fn bounds(&self) -> [f32; 4] {
        [self.x, self.y, self.x + self.w, self.y + self.h]
    }
    /// Searchable/display label (for lists and pickers).
    pub fn label(&self) -> String {
        if let Some(o) = &self.org {
            // fields can run over two lines: lists show them on one
            let one = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut s = one(&o.title);
            if !o.name.trim().is_empty() {
                if !s.is_empty() {
                    s.push_str(" - ");
                }
                s.push_str(&one(&o.name));
            }
            if !s.is_empty() {
                return s;
            }
        }
        let t = self.text.lines().next().unwrap_or("").trim().to_string();
        if t.is_empty() {
            format!("#{}", self.id)
        } else {
            t
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Auto,
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Routing {
    Orthogonal,
    Straight,
    Curved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrowKind {
    None,
    Arrow,
    Open,
    Diamond,
    Circle,
    OpenDiamond,
    OpenCircle,
    Bar,
}

impl ArrowKind {
    pub const ALL: [ArrowKind; 8] =
        [ArrowKind::None, ArrowKind::Arrow, ArrowKind::Open, ArrowKind::Diamond, ArrowKind::OpenDiamond, ArrowKind::Circle, ArrowKind::OpenCircle, ArrowKind::Bar];

    pub fn name(self) -> &'static str {
        let it = crate::i18n::is_italian();
        match (self, it) {
            (ArrowKind::None, false) => "None",
            (ArrowKind::None, true) => "Nessuna",
            (ArrowKind::Arrow, false) => "Filled arrow",
            (ArrowKind::Arrow, true) => "Freccia piena",
            (ArrowKind::Open, false) => "Open arrow",
            (ArrowKind::Open, true) => "Freccia aperta",
            (ArrowKind::Diamond, false) => "Diamond",
            (ArrowKind::Diamond, true) => "Rombo",
            (ArrowKind::OpenDiamond, false) => "Open diamond",
            (ArrowKind::OpenDiamond, true) => "Rombo vuoto",
            (ArrowKind::Circle, false) => "Dot",
            (ArrowKind::Circle, true) => "Pallino",
            (ArrowKind::OpenCircle, false) => "Open circle",
            (ArrowKind::OpenCircle, true) => "Cerchio vuoto",
            (ArrowKind::Bar, false) => "Bar",
            (ArrowKind::Bar, true) => "Barretta",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EdgeKind {
    /// Solid hierarchical reporting line (manager -> subordinate).
    Hierarchy,
    /// Dotted-line / functional reporting.
    Functional,
    /// Generic flow / logical connection.
    Flow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edge {
    pub id: Id,
    pub from: Id,
    pub to: Id,
    pub from_side: Side,
    pub to_side: Side,
    pub routing: Routing,
    pub color: Rgba,
    pub width: f32,
    pub dash: Dash,
    pub start_arrow: ArrowKind,
    pub end_arrow: ArrowKind,
    pub label: String,
    pub kind: EdgeKind,
    /// Position of the middle segment of an orthogonal connector (0..1 between the ends);
    /// for a curved one, how strongly it bends (0.5 = the usual curve).
    pub mid: f32,
    pub locked: bool,
    pub uncertain: bool,
}

impl Default for Edge {
    fn default() -> Self {
        Edge {
            id: 0,
            from: 0,
            to: 0,
            from_side: Side::Auto,
            to_side: Side::Auto,
            routing: Routing::Orthogonal,
            color: [70, 80, 95, 255],
            width: 1.6,
            dash: Dash::Solid,
            start_arrow: ArrowKind::None,
            end_arrow: ArrowKind::Arrow,
            label: String::new(),
            kind: EdgeKind::Flow,
            mid: 0.5,
            locked: false,
            uncertain: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagramKind {
    OrgChart,
    Flowchart,
    Block,
    Swimlane,
    Generic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutAlgo {
    TreeBalanced,
    TreeCompact,
    Layered,
    Grid,
    Circular,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    TopDown,
    BottomUp,
    LeftRight,
    RightLeft,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutSettings {
    pub algo: LayoutAlgo,
    pub direction: Direction,
    pub h_gap: f32,
    pub v_gap: f32,
    /// Re-run the layout automatically when positions are added/removed/re-parented.
    pub auto: bool,
}

impl Default for LayoutSettings {
    fn default() -> Self {
        LayoutSettings {
            algo: LayoutAlgo::TreeBalanced,
            direction: Direction::TopDown,
            h_gap: 30.0,
            v_gap: 60.0,
            auto: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Diagram {
    pub id: Id,
    pub name: String,
    pub kind: DiagramKind,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub background: Rgba,
    pub grid: f32,
    pub show_grid: bool,
    pub snap: bool,
    pub layout: LayoutSettings,
    pub theme: String,
    pub next_id: Id,
    pub description: String,
    /// Original picture kept as a see-through reference layer (canvas only, never exported).
    pub reference: Option<RefImage>,
    /// The look the diagram had before the first theme was applied to it (the
    /// colours read from the imported picture, or the person's own styling):
    /// the "Original" theme brings it back.
    pub original_look: Option<Look>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: String,
    pub background: Rgba,
    pub nodes: Vec<(Id, Style)>,
    pub edges: Vec<(Id, Rgba, f32, Dash)>,
}

impl Default for Diagram {
    fn default() -> Self {
        Diagram {
            id: 1,
            name: "Diagram".into(),
            kind: DiagramKind::Generic,
            nodes: Vec::new(),
            edges: Vec::new(),
            background: [255, 255, 255, 255],
            grid: 10.0,
            show_grid: true,
            snap: true,
            layout: LayoutSettings::default(),
            theme: "corporate".into(),
            next_id: 1,
            description: String::new(),
            reference: None,
            original_look: None,
        }
    }
}

impl Diagram {
    pub fn new(name: &str, kind: DiagramKind) -> Self {
        let mut d = Diagram { name: name.to_string(), kind, ..Default::default() };
        if kind == DiagramKind::OrgChart {
            d.layout.auto = true;
        } else {
            d.layout.algo = LayoutAlgo::Layered;
        }
        d
    }
    pub fn alloc_id(&mut self) -> Id {
        let used = self.nodes.iter().map(|n| n.id).chain(self.edges.iter().map(|e| e.id)).max().unwrap_or(0);
        if self.next_id <= used {
            self.next_id = used + 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    pub fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn node_mut(&mut self, id: Id) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }
    pub fn node_index(&self, id: Id) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }
    pub fn edge(&self, id: Id) -> Option<&Edge> {
        self.edges.iter().find(|e| e.id == id)
    }
    pub fn edge_mut(&mut self, id: Id) -> Option<&mut Edge> {
        self.edges.iter_mut().find(|e| e.id == id)
    }
    pub fn add_node(&mut self, mut n: Node) -> Id {
        n.id = self.alloc_id();
        let id = n.id;
        if n.shape.is_container() {
            // containers go behind everything else
            self.nodes.insert(0, n);
        } else {
            self.nodes.push(n);
        }
        id
    }
    pub fn add_edge(&mut self, mut e: Edge) -> Id {
        e.id = self.alloc_id();
        let id = e.id;
        self.edges.push(e);
        id
    }
    pub fn remove_nodes(&mut self, ids: &[Id]) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.edges.retain(|e| !ids.contains(&e.from) && !ids.contains(&e.to));
    }
    /// Hierarchical parent (the manager) of a node, following solid hierarchy edges.
    pub fn parent_of(&self, id: Id) -> Option<Id> {
        self.edges
            .iter()
            .find(|e| e.to == id && e.kind == EdgeKind::Hierarchy)
            .map(|e| e.from)
    }
    pub fn is_assistant(&self, id: Id) -> bool {
        self.node(id).and_then(|n| n.org.as_ref()).map(|o| o.assistant).unwrap_or(false)
    }
    pub fn children_of(&self, id: Id) -> Vec<Id> {
        let mut v: Vec<Id> = self
            .edges
            .iter()
            .filter(|e| e.from == id && e.kind == EdgeKind::Hierarchy)
            .map(|e| e.to)
            .collect();
        // order children by their current position so layouts keep the user's order
        v.sort_by(|a, b| {
            let pa = self.node(*a).map(|n| (n.x, n.y)).unwrap_or((0.0, 0.0));
            let pb = self.node(*b).map(|n| (n.x, n.y)).unwrap_or((0.0, 0.0));
            pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
        });
        v
    }
    pub fn descendants(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(c) = stack.pop() {
            for ch in self.children_of(c) {
                if !out.contains(&ch) && ch != id {
                    out.push(ch);
                    stack.push(ch);
                }
            }
        }
        out
    }
    pub fn bounds(&self) -> Option<[f32; 4]> {
        let mut it = self.nodes.iter();
        let first = it.next()?;
        let mut b = first.bounds();
        for n in it {
            let nb = n.bounds();
            b[0] = b[0].min(nb[0]);
            b[1] = b[1].min(nb[1]);
            b[2] = b[2].max(nb[2]);
            b[3] = b[3].max(nb[3]);
        }
        Some(b)
    }
    /// Keep the "direct manager" text field of org positions in sync with the hierarchy.
    pub fn sync_managers(&mut self) {
        let pairs: Vec<(Id, String)> = self
            .nodes
            .iter()
            .filter(|n| n.org.is_some())
            .map(|n| {
                let m = self
                    .parent_of(n.id)
                    .and_then(|p| self.node(p))
                    .map(|p| p.label())
                    .unwrap_or_default();
                (n.id, m)
            })
            .collect();
        for (id, m) in pairs {
            if let Some(o) = self.node_mut(id).and_then(|n| n.org.as_mut()) {
                o.manager = m;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub name: String,
    pub category: String,
    pub author: String,
    pub description: String,
    pub tags: String,
    pub created: String,
    pub modified: String,
}

impl Default for Meta {
    fn default() -> Self {
        let now = crate::util::now_string();
        Meta {
            name: "Untitled".into(),
            category: String::new(),
            author: String::new(),
            description: String::new(),
            tags: String::new(),
            created: now.clone(),
            modified: now,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VersionEntry {
    pub timestamp: String,
    pub label: String,
    pub diagrams: Vec<Diagram>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub meta: Meta,
    pub diagrams: Vec<Diagram>,
    /// Embedded pictures (photos, custom icons): id -> base64 PNG/JPEG bytes.
    pub images: BTreeMap<String, String>,
    pub history: Vec<VersionEntry>,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            format: FORMAT_TAG.into(),
            version: FORMAT_VERSION,
            meta: Meta::default(),
            diagrams: vec![Diagram::new("Diagram 1", DiagramKind::Generic)],
            images: BTreeMap::new(),
            history: Vec::new(),
        }
    }
}

impl Project {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    pub fn from_json(s: &str) -> Result<Project, String> {
        let p: Project = serde_json::from_str(s).map_err(|e| e.to_string())?;
        if p.format != FORMAT_TAG {
            return Err("not an ORGANIGRAM project".into());
        }
        if p.diagrams.is_empty() {
            return Err("project contains no diagrams".into());
        }
        Ok(p)
    }
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        // write to a temp file then rename, so a crash never leaves a half-written project
        let tmp = path.with_extension("orgm.tmp");
        std::fs::write(&tmp, self.to_json()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
    pub fn load(path: &std::path::Path) -> Result<Project, String> {
        let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        Project::from_json(&s)
    }
    pub fn add_image_bytes(&mut self, bytes: &[u8]) -> String {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        // reuse an identical picture if already stored
        for (k, v) in &self.images {
            if *v == b64 {
                return k.clone();
            }
        }
        let mut i = self.images.len() + 1;
        while self.images.contains_key(&format!("img{}", i)) {
            i += 1;
        }
        let id = format!("img{}", i);
        self.images.insert(id.clone(), b64);
        id
    }
    pub fn image_bytes(&self, id: &str) -> Option<Vec<u8>> {
        use base64::Engine;
        let s = self.images.get(id)?;
        base64::engine::general_purpose::STANDARD.decode(s).ok()
    }
}
