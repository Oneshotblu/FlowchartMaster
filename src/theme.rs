//! Professional themes, colour palettes and restyling.

use crate::model::*;
use crate::util::{contrast_text, darker, lighter, mix};
use std::collections::HashMap;

pub struct Theme {
    pub key: &'static str,
    pub name_en: &'static str,
    pub name_it: &'static str,
    pub background: Rgba,
    /// Fill per hierarchy level (cycled).
    pub levels: Vec<Rgba>,
    pub border: Option<Rgba>,
    pub border_width: f32,
    pub radius: f32,
    pub font: &'static str,
    pub edge: Rgba,
    pub edge_width: f32,
    pub shadow: bool,
}

pub const DEPARTMENT_COLORS: [Rgba; 12] = [
    [31, 119, 180, 255],
    [44, 160, 44, 255],
    [255, 127, 14, 255],
    [148, 103, 189, 255],
    [214, 39, 40, 255],
    [23, 190, 207, 255],
    [140, 86, 75, 255],
    [227, 119, 194, 255],
    [188, 189, 34, 255],
    [127, 127, 127, 255],
    [0, 95, 115, 255],
    [174, 32, 18, 255],
];

/// Quick colour swatches shown in colour pickers.
pub const SWATCHES: [Rgba; 24] = [
    [255, 255, 255, 255],
    [242, 244, 247, 255],
    [214, 220, 228, 255],
    [150, 160, 172, 255],
    [80, 90, 104, 255],
    [30, 34, 40, 255],
    [20, 52, 94, 255],
    [31, 94, 160, 255],
    [86, 156, 214, 255],
    [200, 225, 248, 255],
    [0, 121, 107, 255],
    [178, 223, 219, 255],
    [46, 125, 50, 255],
    [200, 230, 201, 255],
    [245, 166, 35, 255],
    [255, 236, 179, 255],
    [230, 81, 0, 255],
    [255, 204, 188, 255],
    [198, 40, 40, 255],
    [255, 205, 210, 255],
    [106, 27, 154, 255],
    [225, 190, 231, 255],
    [255, 214, 0, 255],
    [55, 71, 79, 255],
];

pub fn themes() -> Vec<Theme> {
    vec![
        Theme {
            key: "corporate",
            name_en: "Corporate",
            name_it: "Aziendale",
            background: [255, 255, 255, 255],
            levels: vec![[20, 52, 94, 255], [31, 94, 160, 255], [86, 156, 214, 255], [200, 225, 248, 255], [236, 243, 251, 255]],
            border: None,
            border_width: 1.2,
            radius: 6.0,
            font: "Sans",
            edge: [70, 84, 102, 255],
            edge_width: 1.6,
            shadow: true,
        },
        Theme {
            key: "minimal",
            name_en: "Minimal",
            name_it: "Minimale",
            background: [255, 255, 255, 255],
            levels: vec![[255, 255, 255, 255]],
            border: Some([170, 176, 186, 255]),
            border_width: 1.0,
            radius: 4.0,
            font: "Sans",
            edge: [160, 166, 176, 255],
            edge_width: 1.2,
            shadow: false,
        },
        Theme {
            key: "modern",
            name_en: "Modern",
            name_it: "Moderno",
            background: [248, 249, 252, 255],
            levels: vec![[94, 53, 177, 255], [0, 137, 123, 255], [3, 155, 229, 255], [255, 179, 0, 255], [236, 64, 122, 255]],
            border: None,
            border_width: 0.0,
            radius: 14.0,
            font: "Sans",
            edge: [120, 130, 150, 255],
            edge_width: 2.0,
            shadow: true,
        },
        Theme {
            key: "industrial",
            name_en: "Industrial",
            name_it: "Industriale",
            background: [236, 236, 232, 255],
            levels: vec![[38, 50, 56, 255], [69, 90, 100, 255], [255, 193, 7, 255], [255, 152, 0, 255], [207, 216, 220, 255]],
            border: Some([33, 33, 33, 255]),
            border_width: 2.0,
            radius: 0.0,
            font: "Sans",
            edge: [33, 33, 33, 255],
            edge_width: 2.2,
            shadow: false,
        },
        Theme {
            key: "technical",
            name_en: "Technical",
            name_it: "Tecnico",
            background: [250, 252, 255, 255],
            levels: vec![[255, 255, 255, 255], [240, 246, 255, 255]],
            border: Some([21, 101, 192, 255]),
            border_width: 1.4,
            radius: 0.0,
            font: "Mono",
            edge: [21, 101, 192, 255],
            edge_width: 1.3,
            shadow: false,
        },
        Theme {
            key: "monochrome",
            name_en: "Monochrome",
            name_it: "Monocromatico",
            background: [255, 255, 255, 255],
            levels: vec![[40, 40, 40, 255], [110, 110, 110, 255], [200, 200, 200, 255], [240, 240, 240, 255]],
            border: Some([20, 20, 20, 255]),
            border_width: 1.2,
            radius: 3.0,
            font: "Sans",
            edge: [20, 20, 20, 255],
            edge_width: 1.4,
            shadow: false,
        },
        Theme {
            key: "departments",
            name_en: "Colour-coded departments",
            name_it: "Reparti a colori",
            background: [255, 255, 255, 255],
            levels: vec![[55, 71, 79, 255]],
            border: None,
            border_width: 1.2,
            radius: 8.0,
            font: "Sans",
            edge: [96, 110, 124, 255],
            edge_width: 1.6,
            shadow: true,
        },
        Theme {
            key: "dark",
            name_en: "Dark",
            name_it: "Scuro",
            background: [27, 30, 36, 255],
            levels: vec![[38, 104, 178, 255], [44, 62, 86, 255], [52, 58, 70, 255], [62, 68, 80, 255]],
            border: Some([96, 150, 214, 255]),
            border_width: 1.2,
            radius: 6.0,
            font: "Sans",
            edge: [150, 164, 184, 255],
            edge_width: 1.6,
            shadow: false,
        },
    ]
}

pub fn theme_name(t: &Theme) -> &'static str {
    if crate::i18n::is_italian() {
        t.name_it
    } else {
        t.name_en
    }
}

/// Depth of every node in the hierarchy (roots = 0). Non-hierarchical nodes get 0..
pub fn levels(d: &Diagram) -> HashMap<Id, usize> {
    let mut lv = HashMap::new();
    let roots: Vec<Id> = d.nodes.iter().filter(|n| d.parent_of(n.id).is_none()).map(|n| n.id).collect();
    let mut stack: Vec<(Id, usize)> = roots.iter().map(|r| (*r, 0)).collect();
    while let Some((id, l)) = stack.pop() {
        if lv.contains_key(&id) {
            continue;
        }
        lv.insert(id, l);
        for c in d.children_of(id) {
            stack.push((c, l + 1));
        }
    }
    for n in &d.nodes {
        lv.entry(n.id).or_insert(0);
    }
    lv
}

/// Department key of a node: org department, else functional area.
pub fn department_of(n: &Node) -> Option<String> {
    let o = n.org.as_ref()?;
    let k = if !o.department.trim().is_empty() { o.department.trim() } else { o.area.trim() };
    if k.is_empty() {
        None
    } else {
        Some(k.to_lowercase())
    }
}

/// Colour per department, inherited from the manager when a position has none.
pub fn department_colors(d: &Diagram) -> HashMap<Id, Rgba> {
    let mut dept_index: HashMap<String, usize> = HashMap::new();
    let mut out = HashMap::new();
    let lv = levels(d);
    let mut order: Vec<&Node> = d.nodes.iter().collect();
    order.sort_by_key(|n| lv.get(&n.id).copied().unwrap_or(0));
    for n in order {
        let col = if let Some(k) = department_of(n) {
            let len = dept_index.len();
            let i = *dept_index.entry(k).or_insert(len);
            Some(DEPARTMENT_COLORS[i % DEPARTMENT_COLORS.len()])
        } else {
            d.parent_of(n.id).and_then(|p| out.get(&p).copied())
        };
        if let Some(c) = col {
            out.insert(n.id, c);
        }
    }
    out
}

/// Key of the pseudo-theme that brings back the diagram's original look.
pub const ORIGINAL: &str = "original";

fn capture_look(d: &Diagram) -> Look {
    Look {
        theme: d.theme.clone(),
        background: d.background,
        nodes: d.nodes.iter().map(|n| (n.id, n.style.clone())).collect(),
        edges: d.edges.iter().map(|e| (e.id, e.color, e.width, e.dash)).collect(),
    }
}

/// Theme chosen by the person (properties panel, Format menu, import wizard):
/// the first time, the diagram's own look is kept so "Original" can restore it.
/// Returns false for "Original" when there is nothing to restore.
pub fn apply_theme_by_person(d: &mut Diagram, key: &str) -> bool {
    if key == ORIGINAL {
        let Some(look) = d.original_look.clone() else { return false };
        d.background = look.background;
        for (id, st) in &look.nodes {
            if let Some(n) = d.node_mut(*id) {
                n.style = st.clone();
            }
        }
        for (id, col, w, dash) in &look.edges {
            if let Some(e) = d.edges.iter_mut().find(|e| e.id == *id) {
                e.color = *col;
                e.width = *w;
                e.dash = *dash;
            }
        }
        d.theme = ORIGINAL.into();
        return true;
    }
    if d.original_look.is_none() {
        d.original_look = Some(capture_look(d));
    }
    apply_theme(d, key);
    true
}

pub fn apply_theme(d: &mut Diagram, key: &str) {
    let all = themes();
    let Some(t) = all.iter().find(|t| t.key == key) else { return };
    d.theme = key.to_string();
    d.background = t.background;
    let lv = levels(d);
    let depts = if key == "departments" { department_colors(d) } else { HashMap::new() };
    let is_flow = d.kind != DiagramKind::OrgChart;
    // on a dark page, "softer" variants go towards the page colour, not towards white
    let dark_page = crate::util::luminance(t.background) < 0.5;
    let soften = |c: Rgba, k: f32| if dark_page { mix(c, t.background, k) } else { lighter(c, k) };
    for n in d.nodes.iter_mut() {
        let level = lv.get(&n.id).copied().unwrap_or(0);
        let mut fill = t.levels[level.min(t.levels.len() - 1)];
        if is_flow && key != "departments" {
            // flowcharts: colour by symbol meaning instead of depth
            let i = match n.shape {
                ShapeKind::Terminal | ShapeKind::Ellipse => 0,
                ShapeKind::Diamond => 2.min(t.levels.len() - 1),
                ShapeKind::Database | ShapeKind::Document | ShapeKind::Parallelogram => 3.min(t.levels.len() - 1),
                _ => 1.min(t.levels.len() - 1),
            };
            fill = t.levels[i];
        }
        if let Some(c) = depts.get(&n.id) {
            fill = if level == 0 { *c } else { soften(*c, (level as f32 * 0.22).min(0.7)) };
        }
        if n.shape.is_container() {
            n.style.fill = if dark_page { mix(t.levels[t.levels.len() - 1], t.background, 0.6) } else { lighter(t.levels[t.levels.len() - 1], 0.6) };
            n.style.border = t.border.unwrap_or(darker(t.levels[0], 0.1));
            n.style.text_color = contrast_text(n.style.fill);
            n.style.font_family = t.font.to_string();
            n.style.corner_radius = t.radius;
            continue;
        }
        if n.shape == ShapeKind::Text {
            n.style.text_color = contrast_text(t.background);
            n.style.font_family = t.font.to_string();
            continue;
        }
        n.style.fill = fill;
        n.style.border = t.border.unwrap_or(darker(fill, 0.25));
        n.style.border_width = if t.border.is_some() { t.border_width } else { t.border_width.min(1.0) };
        n.style.corner_radius = t.radius;
        n.style.text_color = contrast_text(fill);
        n.style.font_family = t.font.to_string();
        n.style.shadow = t.shadow;
        if let Some(o) = &n.org {
            if o.status == PositionStatus::Vacant {
                n.style.border_dash = Dash::Dashed;
                n.style.fill = soften(fill, 0.55);
                n.style.text_color = contrast_text(n.style.fill);
            } else if n.style.border_dash == Dash::Dashed {
                n.style.border_dash = Dash::Solid;
            }
        }
    }
    for e in d.edges.iter_mut() {
        e.color = t.edge;
        e.width = t.edge_width;
    }
}
