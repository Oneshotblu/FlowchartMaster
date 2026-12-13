//! Loads Windows system fonts into egui so diagrams can use real typefaces.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use std::collections::HashSet;
use std::sync::Arc;

/// (family name, regular file, bold file)
const CANDIDATES: [(&str, &str, &str); 10] = [
    ("Sans", "segoeui.ttf", "segoeuib.ttf"),
    ("Serif", "times.ttf", "timesbd.ttf"),
    ("Mono", "consola.ttf", "consolab.ttf"),
    ("Arial", "arial.ttf", "arialbd.ttf"),
    ("Calibri", "calibri.ttf", "calibrib.ttf"),
    ("Verdana", "verdana.ttf", "verdanab.ttf"),
    ("Tahoma", "tahoma.ttf", "tahomabd.ttf"),
    ("Georgia", "georgia.ttf", "georgiab.ttf"),
    ("Trebuchet MS", "trebuc.ttf", "trebucbd.ttf"),
    ("Cambria", "cambria.ttc", "cambriab.ttf"),
];

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into()).join("Fonts");
    let fallback_prop: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut families = Vec::new();
    let mut registered = HashSet::new();
    for (name, reg, bold) in CANDIDATES {
        let rp = dir.join(reg);
        let Ok(bytes) = std::fs::read(&rp) else { continue };
        let key = format!("sys-{}", name);
        defs.font_data.insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
        let mut fam = vec![key.clone()];
        fam.extend(fallback_prop.iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), fam);
        registered.insert(name.to_string());
        families.push(name.to_string());
        if let Ok(bb) = std::fs::read(dir.join(bold)) {
            let bkey = format!("sys-{}-bold", name);
            defs.font_data.insert(bkey.clone(), Arc::new(FontData::from_owned(bb)));
            let mut fam = vec![bkey];
            fam.extend(fallback_prop.iter().cloned());
            let bname = format!("{} Bold", name);
            defs.families.insert(FontFamily::Name(bname.clone().into()), fam);
            registered.insert(bname);
        }
    }
    // the UI itself uses Segoe UI when available (native Windows look)
    if registered.contains("Sans") {
        if let Some(p) = defs.families.get_mut(&FontFamily::Proportional) {
            p.insert(0, "sys-Sans".into());
        }
    }
    for base in ["Sans", "Serif", "Mono"] {
        if !families.iter().any(|f| f == base) {
            families.insert(0, base.to_string());
        }
    }
    let _ = crate::render::FAMILIES.set(families);
    if let Ok(mut r) = crate::render::REGISTERED.write() {
        r.extend(registered);
    }
    if let Ok(mut d) = DEFS.lock() {
        *d = Some(defs.clone());
    }
    ctx.set_fonts(defs);
    apply_ui_colors(ctx, &crate::settings::UiCustom::default(), &crate::settings::UiCustom::default());
    // list every installed font in the background (names only; files load when a font is used)
    std::thread::spawn(|| {
        let _ = system_fonts();
    });
}

// ------------------------------------------------------------------ system fonts

static DEFS: std::sync::Mutex<Option<FontDefinitions>> = std::sync::Mutex::new(None);
static SYSTEM: std::sync::OnceLock<Vec<SysFont>> = std::sync::OnceLock::new();

/// One installed font family: its regular and bold faces (file, index in a collection).
pub struct SysFont {
    pub family: String,
    regular: Option<(std::path::PathBuf, u32)>,
    bold: Option<(std::path::PathBuf, u32)>,
}

/// Every font family installed on this computer (Windows and the person's own fonts), sorted.
pub fn system_fonts() -> &'static [SysFont] {
    SYSTEM.get_or_init(|| {
        let db = crate::export_svg::fontdb();
        let mut map: std::collections::BTreeMap<String, SysFont> = std::collections::BTreeMap::new();
        for f in db.faces() {
            let Some((name, _)) = f.families.first() else { continue };
            if name.starts_with('@') || name.trim().is_empty() {
                continue;
            }
            let path = match &f.source {
                resvg::usvg::fontdb::Source::File(p) => p.clone(),
                resvg::usvg::fontdb::Source::SharedFile(p, _) => p.clone(),
                _ => continue,
            };
            let e = map.entry(name.clone()).or_insert_with(|| SysFont { family: name.clone(), regular: None, bold: None });
            let upright = f.style == resvg::usvg::fontdb::Style::Normal;
            if upright && f.weight.0 >= 600 && f.weight.0 <= 750 && e.bold.is_none() {
                e.bold = Some((path.clone(), f.index));
            }
            if upright && (350..=500).contains(&f.weight.0) {
                // prefer weight 400
                if e.regular.is_none() || f.weight.0 == 400 {
                    e.regular = Some((path, f.index));
                }
            } else if e.regular.is_none() && upright {
                e.regular = Some((path, f.index));
            }
        }
        map.into_values().filter(|f| f.regular.is_some()).collect()
    })
}

/// Names of the installed fonts, or nothing while the list is still being read.
pub fn system_font_names() -> Vec<String> {
    SYSTEM.get().map(|v| v.iter().map(|f| f.family.clone()).collect()).unwrap_or_default()
}

/// Make sure egui can draw these families: system fonts are read from disk
/// the first time a diagram uses them. Returns true when fonts were added.
pub fn ensure_fonts(ctx: &egui::Context, names: &[String]) -> bool {
    let missing: Vec<String> = {
        let reg = crate::render::REGISTERED.read();
        let Ok(reg) = reg else { return false };
        let unavailable = UNAVAILABLE.lock().map(|u| u.clone()).unwrap_or_default();
        names
            .iter()
            .filter(|n| !n.is_empty() && !reg.contains(n.as_str()) && !unavailable.contains(n.as_str()) && !["Sans", "Serif", "Mono"].contains(&n.as_str()))
            .cloned()
            .collect()
    };
    if missing.is_empty() {
        return false;
    }
    let Some(list) = SYSTEM.get() else { return false };
    let Ok(mut guard) = DEFS.lock() else { return false };
    let Some(defs) = guard.as_mut() else { return false };
    let fallback: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut added = Vec::new();
    for name in missing {
        let Some(sf) = list.iter().find(|f| f.family.eq_ignore_ascii_case(&name)) else {
            // unknown on this computer: remember it so it isn't looked up every frame
            added.push((name, false));
            continue;
        };
        let mut ok = false;
        for (face, suffix) in [(&sf.regular, ""), (&sf.bold, " Bold")] {
            let Some((path, index)) = face else { continue };
            let Ok(bytes) = std::fs::read(path) else { continue };
            let key = format!("sysfont-{}{}", name, suffix);
            let mut data = FontData::from_owned(bytes);
            data.index = *index;
            defs.font_data.insert(key.clone(), Arc::new(data));
            let mut fam = vec![key];
            fam.extend(fallback.iter().cloned());
            defs.families.insert(FontFamily::Name(format!("{}{}", name, suffix).into()), fam);
            if suffix.is_empty() {
                ok = true;
            } else {
                added.push((format!("{} Bold", name), true));
            }
        }
        added.push((name, ok));
    }
    let any = added.iter().any(|(_, ok)| *ok);
    if any {
        ctx.set_fonts(defs.clone());
    }
    if let Ok(mut reg) = crate::render::REGISTERED.write() {
        for (n, ok) in &added {
            if *ok {
                reg.insert(n.clone());
            }
        }
    }
    if let Ok(mut miss) = UNAVAILABLE.lock() {
        for (n, ok) in added {
            if !ok {
                miss.insert(n);
            }
        }
    }
    any
}

/// Families asked for but not installed here (drawn with the default font).
pub static UNAVAILABLE: std::sync::LazyLock<std::sync::Mutex<HashSet<String>>> = std::sync::LazyLock::new(Default::default);

/// The fonts a project uses, most used first (counted over every block of every diagram).
pub fn fonts_by_use(p: &crate::model::Project) -> Vec<(String, usize)> {
    let mut count: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for d in &p.diagrams {
        for n in &d.nodes {
            *count.entry(n.style.font_family.clone()).or_default() += 1;
        }
    }
    let mut v: Vec<(String, usize)> = count.into_iter().filter(|(f, _)| !f.is_empty()).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// Build both interface looks: the built-in colours, then the person's own.
pub fn apply_ui_colors(ctx: &egui::Context, light: &crate::settings::UiCustom, dark: &crate::settings::UiCustom) {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let mut style = (*ctx.style_of(theme)).clone();
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(7.0, 3.0);
        let custom = match theme {
            egui::Theme::Light => light,
            egui::Theme::Dark => dark,
        };
        let mut v = match theme {
            egui::Theme::Light => light_visuals(),
            egui::Theme::Dark => dark_visuals(),
        };
        let c = |x: [u8; 4]| egui::Color32::from_rgb(x[0], x[1], x[2]);
        if let Some(a) = custom.accent {
            v.selection.bg_fill = c(a);
            v.widgets.active.bg_fill = c(a);
            v.widgets.active.weak_bg_fill = c(a);
            v.hyperlink_color = c(crate::util::lighter(a, if theme == egui::Theme::Dark { 0.3 } else { 0.0 }));
            v.selection.stroke = egui::Stroke::new(1.0, c(crate::util::contrast_text(a)));
        }
        if let Some(p) = custom.panel {
            v.panel_fill = c(p);
            v.widgets.noninteractive.bg_fill = c(p);
            v.widgets.noninteractive.weak_bg_fill = c(p);
            v.faint_bg_color = c(crate::util::mix(p, crate::util::contrast_text(p), 0.04));
        }
        if let Some(w) = custom.window {
            v.window_fill = c(w);
        }
        if let Some(t) = custom.text {
            v.override_text_color = Some(c(t));
        }
        style.visuals = v;
        ctx.set_style_of(theme, style);
        let key = egui::Id::new(("ui-workspace", theme == egui::Theme::Dark));
        ctx.data_mut(|d| match custom.workspace {
            Some(w) => d.insert_temp(key, c(w)),
            None => d.remove::<egui::Color32>(key),
        });
    }
}

fn light_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    v.window_corner_radius = egui::CornerRadius::same(6);
    v.panel_fill = egui::Color32::from_rgb(246, 247, 249);
    v.selection.bg_fill = egui::Color32::from_rgb(45, 112, 200);
    v
}

/// Dark interface: charcoal panels, slightly lighter windows and menus,
/// the same blue accent as the light look.
fn dark_visuals() -> egui::Visuals {
    use egui::Color32 as C;
    let mut v = egui::Visuals::dark();
    v.window_corner_radius = egui::CornerRadius::same(6);
    v.panel_fill = C::from_rgb(32, 34, 39);
    v.window_fill = C::from_rgb(38, 41, 47);
    v.extreme_bg_color = C::from_rgb(22, 24, 28);
    v.faint_bg_color = C::from_rgb(40, 43, 49);
    v.code_bg_color = C::from_rgb(45, 48, 55);
    v.window_stroke = egui::Stroke::new(1.0, C::from_rgb(62, 66, 75));
    v.selection.bg_fill = C::from_rgb(45, 104, 186);
    v.selection.stroke = egui::Stroke::new(1.0, C::from_rgb(220, 232, 250));
    v.hyperlink_color = C::from_rgb(110, 170, 240);
    v.widgets.noninteractive.bg_fill = C::from_rgb(32, 34, 39);
    v.widgets.noninteractive.weak_bg_fill = C::from_rgb(32, 34, 39);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, C::from_rgb(58, 62, 70));
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, C::from_rgb(208, 212, 220));
    v.widgets.inactive.bg_fill = C::from_rgb(52, 56, 64);
    v.widgets.inactive.weak_bg_fill = C::from_rgb(48, 52, 60);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, C::from_rgb(222, 226, 233));
    v.widgets.hovered.bg_fill = C::from_rgb(64, 70, 82);
    v.widgets.hovered.weak_bg_fill = C::from_rgb(62, 68, 80);
    v.widgets.active.bg_fill = C::from_rgb(45, 104, 186);
    v.widgets.active.weak_bg_fill = C::from_rgb(45, 104, 186);
    v.widgets.open.weak_bg_fill = C::from_rgb(56, 61, 71);
    v
}

/// Colours for the hand-drawn parts of the interface (library tiles, icon
/// pickers, the frame around the canvas, floating minimap and zoom bar).
pub struct UiColors {
    pub tile: egui::Color32,
    pub tile_hover: egui::Color32,
    pub tile_stroke: egui::Color32,
    pub tile_stroke_hover: egui::Color32,
    pub tile_text: egui::Color32,
    pub icon: egui::Color32,
    pub icon_selected_bg: egui::Color32,
    pub icon_hover_bg: egui::Color32,
    pub workspace: egui::Color32,
    pub overlay: egui::Color32,
    /// The project map (minimap): see-through so the drawing shows behind it.
    pub minimap: egui::Color32,
    pub overlay_stroke: egui::Color32,
    pub muted_node: egui::Color32,
}

pub fn ui_colors(ctx: &egui::Context) -> UiColors {
    let dark = ctx.style().visuals.dark_mode;
    let mut u = builtin_ui_colors(dark);
    if let Some(w) = ctx.data(|d| d.get_temp::<egui::Color32>(egui::Id::new(("ui-workspace", dark)))) {
        u.workspace = w;
    }
    let v = ctx.style().visuals.clone();
    if v.override_text_color.is_some() || v.panel_fill != builtin_panel(dark) {
        // custom colours: tiles follow the panel and text colours
        let panel = v.panel_fill;
        let lift = if dark { 14 } else { -8i32 };
        let shift = |c: egui::Color32, d: i32| egui::Color32::from_rgb((c.r() as i32 + d).clamp(0, 255) as u8, (c.g() as i32 + d).clamp(0, 255) as u8, (c.b() as i32 + d).clamp(0, 255) as u8);
        u.tile = shift(panel, lift);
        u.tile_stroke = shift(panel, lift * 2);
        u.icon_hover_bg = shift(panel, lift * 2);
        if let Some(t) = v.override_text_color {
            u.tile_text = t;
            u.icon = t;
        }
    }
    u
}

fn builtin_panel(dark: bool) -> egui::Color32 {
    if dark {
        dark_visuals().panel_fill
    } else {
        light_visuals().panel_fill
    }
}

fn builtin_ui_colors(dark: bool) -> UiColors {
    use egui::Color32 as C;
    if dark {
        UiColors {
            tile: C::from_rgb(46, 49, 56),
            tile_hover: C::from_rgb(44, 64, 96),
            tile_stroke: C::from_rgb(64, 68, 78),
            tile_stroke_hover: C::from_rgb(110, 150, 210),
            tile_text: C::from_rgb(205, 210, 218),
            icon: C::from_rgb(214, 218, 226),
            icon_selected_bg: C::from_rgb(45, 90, 150),
            icon_hover_bg: C::from_rgb(62, 66, 76),
            workspace: C::from_rgb(24, 26, 30),
            overlay: C::from_rgba_unmultiplied(40, 43, 50, 238),
            minimap: C::from_rgba_premultiplied(14, 15, 18, 110),
            overlay_stroke: C::from_rgb(78, 84, 96),
            muted_node: C::from_rgb(120, 126, 136),
        }
    } else {
        UiColors {
            tile: C::WHITE,
            tile_hover: C::from_rgb(225, 236, 252),
            tile_stroke: C::from_gray(215),
            tile_stroke_hover: C::from_gray(150),
            tile_text: C::from_gray(50),
            icon: C::from_gray(50),
            icon_selected_bg: C::from_rgb(200, 222, 250),
            icon_hover_bg: C::from_gray(230),
            workspace: C::from_rgb(232, 235, 240),
            overlay: C::from_rgba_unmultiplied(255, 255, 255, 235),
            minimap: C::from_rgba_premultiplied(100, 100, 100, 100),
            overlay_stroke: C::from_gray(170),
            muted_node: C::from_gray(150),
        }
    }
}

/// Apply the person's choice ("light", "dark" or "system") to the interface
/// and to the window's title bar.
pub fn apply_ui_theme(ctx: &egui::Context, choice: &str) {
    let (pref, sys) = match choice {
        "dark" => (egui::ThemePreference::Dark, egui::SystemTheme::Dark),
        "light" => (egui::ThemePreference::Light, egui::SystemTheme::Light),
        _ => (egui::ThemePreference::System, egui::SystemTheme::SystemDefault),
    };
    ctx.set_theme(pref);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(sys));
}
