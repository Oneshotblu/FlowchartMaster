//! Left sidebar (shape library, org elements, flowchart symbols, saved shapes,
//! templates) and right sidebar (object / connector / diagram properties).

use crate::app::*;
use crate::i18n::t;
use crate::model::*;
use crate::render::*;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke};

fn tile_node(item: &LibItem, app: &App) -> Node {
    let mut n = app.make_node(item, pos2(0.0, 0.0)).into_iter().next().unwrap_or_default();
    n.text.clear();
    if let Some(o) = n.org.as_mut() {
        *o = OrgData { status: o.status, ..Default::default() };
    }
    n.photo = None;
    n
}

fn apply_style_diff(b: &Style, a: &Style, t: &mut Style) {
    macro_rules! f {
        ($($x:ident),*) => { $( if b.$x != a.$x { t.$x = a.$x.clone(); } )* };
    }
    f!(fill, border, border_width, border_dash, corner_radius, shadow, opacity, font_family, font_size, bold, italic, text_color, h_align, v_align, icon_pos, padding);
}

/// Where the colours typed by hand live while the properties panel is drawn
/// (`properties_ui` loads them from the settings and saves them back).
const CUSTOM_COLORS: &str = "fm-custom-colors";
const MAX_CUSTOM_COLORS: usize = 12;

fn swatch_row(ui: &mut egui::Ui, colors: impl Iterator<Item = Rgba>, c: &mut Rgba) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        for sw in colors {
            let (r, resp) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::click());
            ui.painter().rect(r, 2.0, c32(sw), Stroke::new(if resp.hovered() { 1.5 } else { 0.6 }, Color32::from_gray(120)), egui::StrokeKind::Middle);
            if resp.on_hover_text(crate::util::hex_full(sw)).clicked() {
                // a swatch with its own transparency brings it along; the others keep the current one
                *c = if sw[3] < 255 { sw } else { [sw[0], sw[1], sw[2], c[3]] };
                changed = true;
            }
        }
    });
    changed
}

pub fn color_row(ui: &mut egui::Ui, label: &str, c: &mut Rgba, palette: &[Rgba]) -> bool {
    let mut changed = false;
    let store = egui::Id::new(CUSTOM_COLORS);
    let mut custom: Vec<Rgba> = ui.data(|d| d.get_temp(store)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(label);
        let mut col = Color32::from_rgb(c[0], c[1], c[2]);
        if egui::color_picker::color_edit_button_srgba(ui, &mut col, egui::color_picker::Alpha::Opaque).changed() {
            *c = [col.r(), col.g(), col.b(), c[3]];
            changed = true;
        }
        // the hex code can be typed: a valid one is applied at once, an invalid one only gets a red border
        let buf_id = egui::Id::new(("fm-hex-buffer", label));
        let typed: Option<String> = ui.data(|d| d.get_temp(buf_id));
        let mut text = typed.clone().unwrap_or_else(|| crate::util::hex_full(*c));
        let resp = ui.add(
            egui::TextEdit::singleline(&mut text)
                .id(egui::Id::new(("fm-hex-edit", label)))
                .font(egui::TextStyle::Monospace)
                .desired_width(84.0),
        );
        let parsed = crate::util::parse_hex(&text);
        // only a code with alpha digits (#RRGGBBAA) changes the transparency
        let with_alpha = text.trim().trim_start_matches('#').len() == 8;
        if resp.changed() {
            ui.data_mut(|d| d.insert_temp(buf_id, text.clone()));
            if let Some(p) = parsed {
                let new = [p[0], p[1], p[2], if with_alpha { p[3] } else { c[3] }];
                if new != *c {
                    *c = new;
                    changed = true;
                }
            }
        }
        let edited = typed.is_some() || resp.changed();
        if resp.lost_focus() {
            // Enter or a click elsewhere: a code the person typed joins the custom colours
            if let (Some(p), true) = (parsed, edited) {
                let keep = if with_alpha { p } else { [p[0], p[1], p[2], 255] };
                custom.retain(|x| *x != keep);
                custom.insert(0, keep);
                custom.truncate(MAX_CUSTOM_COLORS);
            }
            ui.data_mut(|d| d.remove_temp::<String>(buf_id));
        }
        let bad = parsed.is_none() && edited && !resp.lost_focus();
        if bad {
            ui.painter().rect_stroke(resp.rect.expand(1.0), 2.0, Stroke::new(1.5, Color32::from_rgb(220, 50, 40)), egui::StrokeKind::Outside);
        }
        resp.on_hover_text(if bad { t("color.hex_bad") } else { t("color.hex_tip") });
    });
    changed |= swatch_row(ui, crate::theme::SWATCHES.iter().chain(palette.iter()).copied(), c);
    if !custom.is_empty() {
        ui.label(RichText::new(t("color.custom")).small().weak());
        changed |= swatch_row(ui, custom.iter().copied(), c);
    }
    ui.data_mut(|d| d.insert_temp(store, custom));
    changed
}

/// One org field: label, text box (Enter starts a second line) and the
/// "show in the box" tick beside it.
fn org_field(ui: &mut egui::Ui, label: &str, text: &mut String, show: &mut bool, rows: usize, width: f32) {
    ui.label(label);
    ui.add(egui::TextEdit::multiline(text).desired_rows(rows).desired_width(width)).on_hover_text(t("org.lines_tip"));
    ui.checkbox(show, "").on_hover_text(t("org.show_in_box_tip"));
    ui.end_row();
}

/// Font choice: the three fonts used most in this file on top, then every
/// font (built-in names and all fonts installed in Windows), with a search box.
fn font_picker(ui: &mut egui::Ui, family: &mut String, top: &[(String, usize)]) {
    let builtin = family_list();
    let shown = |name: &str| -> RichText {
        let reg = crate::render::REGISTERED.read().map(|r| r.contains(name)).unwrap_or(false);
        if reg {
            RichText::new(name).family(font_family(name, false))
        } else {
            RichText::new(name)
        }
    };
    egui::ComboBox::from_id_salt("font").selected_text(family.clone()).width(150.0).height(420.0).show_ui(ui, |ui| {
        let fid = egui::Id::new("font-filter");
        let mut filter: String = ui.data(|d| d.get_temp(fid)).unwrap_or_default();
        ui.add(egui::TextEdit::singleline(&mut filter).hint_text(if crate::i18n::is_italian() { "Cerca carattere…" } else { "Search fonts…" }).desired_width(180.0));
        ui.data_mut(|d| d.insert_temp(fid, filter.clone()));
        let f = filter.to_lowercase();
        let matches = |n: &str| f.is_empty() || n.to_lowercase().contains(&f);
        if !top.is_empty() && f.is_empty() {
            ui.label(RichText::new(t("font.used")).small().weak());
            for (name, count) in top {
                let r = ui.selectable_label(*family == *name, shown(name)).on_hover_text(format!("{} × {}", count, name));
                if r.clicked() {
                    *family = name.clone();
                }
            }
            ui.separator();
            ui.label(RichText::new(t("font.all")).small().weak());
        }
        for name in builtin.iter().filter(|n| matches(n)) {
            if ui.selectable_label(*family == *name, shown(name)).clicked() {
                *family = name.clone();
            }
        }
        let system = crate::fonts::system_font_names();
        if system.is_empty() {
            ui.label(RichText::new(if crate::i18n::is_italian() { "Lettura dei caratteri di Windows…" } else { "Reading Windows fonts…" }).small().weak());
            ui.ctx().request_repaint();
        }
        for name in system.iter().filter(|n| matches(n) && !builtin.contains(n)) {
            if ui.selectable_label(*family == *name, shown(name)).clicked() {
                *family = name.clone();
            }
        }
    });
}

/// A small clickable tile showing a painted preview (line styles, arrowheads,
/// routes, sides): drawn shapes instead of font symbols, which some Windows
/// fonts don't have. Returns true when clicked.
fn paint_tile(ui: &mut egui::Ui, selected: bool, size: egui::Vec2, tip: &str, paint: impl FnOnce(&egui::Painter, Rect, Color32, Color32)) -> bool {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let v = ui.visuals().clone();
    let bg = if selected {
        v.selection.bg_fill
    } else if resp.hovered() {
        v.widgets.hovered.weak_bg_fill
    } else {
        v.widgets.inactive.weak_bg_fill
    };
    let fg = if selected { Color32::WHITE } else { v.widgets.inactive.fg_stroke.color };
    let p = ui.painter_at(r);
    p.rect(r, 3.0, bg, Stroke::new(1.0, if resp.hovered() { v.widgets.hovered.bg_stroke.color } else { Color32::TRANSPARENT }), egui::StrokeKind::Inside);
    paint(&p, r.shrink2(vec2(5.0, 4.0)), fg, bg);
    resp.on_hover_text(tip).clicked()
}

fn dash_combo(ui: &mut egui::Ui, _id: &str, d: &mut Dash) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for k in Dash::ALL {
            if paint_tile(ui, *d == k, vec2(40.0, 18.0), k.name(), |p, r, fg, _| {
                stroke_styled(p, &[r.left_center(), r.right_center()], false, Stroke::new(1.6, fg), k);
            }) {
                *d = k;
            }
        }
    });
}

fn arrow_combo(ui: &mut egui::Ui, id: &str, a: &mut ArrowKind) {
    let at_start = id.contains("start");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for k in ArrowKind::ALL {
            if paint_tile(ui, *a == k, vec2(34.0, 18.0), k.name(), |p, r, fg, bg| {
                let (tip, tail) = if at_start { (r.left_center(), r.right_center()) } else { (r.right_center(), r.left_center()) };
                let dir = (tip - tail).normalized();
                let line = crate::geometry::trim_polyline(&[tail, tip], 0.0, crate::geometry::arrow_inset(k, 1.0) * 0.9);
                p.line_segment([line[0], line[1]], Stroke::new(1.4, fg));
                if let Some(s) = crate::geometry::arrow_shape(k, tip, dir, 0.6) {
                    draw_arrow(p, s, fg, 1.3, bg);
                }
            }) {
                *a = k;
            }
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum RoutePic {
    Orthogonal,
    Straight,
    Curved,
}

fn paint_route(p: &egui::Painter, r: Rect, fg: Color32, k: RoutePic) {
    let a = r.left_bottom();
    let b = r.right_top();
    let pts: Vec<egui::Pos2> = match k {
        RoutePic::Orthogonal => vec![a, pos2(r.center().x, a.y), pos2(r.center().x, b.y), b],
        RoutePic::Straight => vec![a, b],
        RoutePic::Curved => (0..=16)
            .map(|i| {
                let t = i as f32 / 16.0;
                let c1 = pos2(r.center().x, a.y);
                let c2 = pos2(r.center().x, b.y);
                let u = 1.0 - t;
                let x = u * u * u * a.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * b.x;
                let y = u * u * u * a.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * b.y;
                pos2(x, y)
            })
            .collect(),
    };
    p.add(egui::Shape::line(pts, Stroke::new(1.6, fg)));
    p.circle_filled(a, 2.2, fg);
    p.circle_filled(b, 2.2, fg);
}

fn routing_picker(ui: &mut egui::Ui, rt: &mut Routing) {
    let it = crate::i18n::is_italian();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for (k, pic, name) in [
            (Routing::Orthogonal, RoutePic::Orthogonal, if it { "Ortogonale (ad angolo retto)" } else { "Orthogonal (right angles)" }),
            (Routing::Straight, RoutePic::Straight, if it { "Diretto" } else { "Straight" }),
            (Routing::Curved, RoutePic::Curved, if it { "Curvo" } else { "Curved" }),
        ] {
            if paint_tile(ui, *rt == k, vec2(36.0, 22.0), name, |p, r, fg, _| paint_route(p, r, fg, pic)) {
                *rt = k;
            }
        }
    });
}

fn side_combo(ui: &mut egui::Ui, _id: &str, s: &mut Side) {
    let it = crate::i18n::is_italian();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for (k, name) in [
            (Side::Auto, if it { "Automatico" } else { "Automatic" }),
            (Side::Top, if it { "Sopra" } else { "Top" }),
            (Side::Bottom, if it { "Sotto" } else { "Bottom" }),
            (Side::Left, if it { "Sinistra" } else { "Left" }),
            (Side::Right, if it { "Destra" } else { "Right" }),
        ] {
            if paint_tile(ui, *s == k, vec2(24.0, 22.0), name, |p, r, fg, _| {
                let b = Rect::from_center_size(r.center(), vec2(12.0, 10.0));
                p.rect_stroke(b, 1.0, Stroke::new(1.2, fg), egui::StrokeKind::Middle);
                let dot = match k {
                    Side::Auto => None,
                    Side::Top => Some(b.center_top()),
                    Side::Bottom => Some(b.center_bottom()),
                    Side::Left => Some(b.left_center()),
                    Side::Right => Some(b.right_center()),
                };
                match dot {
                    Some(d) => {
                        p.circle_filled(d, 2.6, fg);
                    }
                    None => {
                        for d in [b.center_top(), b.center_bottom(), b.left_center(), b.right_center()] {
                            p.circle_filled(d, 1.4, fg);
                        }
                    }
                }
            }) {
                *s = k;
            }
        }
    });
}

impl App {
    // ------------------------------------------------------------ library
    fn lib_tile(&mut self, ui: &mut egui::Ui, item: LibItem, label: &str) {
        if !self.lib_search.is_empty() && !label.to_lowercase().contains(&self.lib_search.to_lowercase()) {
            return;
        }
        let ctx = ui.ctx().clone();
        let (rect, resp) = ui.allocate_exact_size(vec2(66.0, 62.0), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        let hov = resp.hovered();
        let uc = crate::fonts::ui_colors(&ctx);
        p.rect(rect, 5.0, if hov { uc.tile_hover } else { uc.tile }, Stroke::new(1.0, if hov { uc.tile_stroke_hover } else { uc.tile_stroke }), egui::StrokeKind::Middle);
        let mut n = tile_node(&item, self);
        let area = Rect::from_min_size(rect.min + vec2(8.0, 6.0), vec2(50.0, 32.0));
        let k = (area.width() / n.w).min(area.height() / n.h);
        let view = View { origin: area.center() - vec2(n.w, n.h) * k * 0.5, zoom: k };
        n.x = 0.0;
        n.y = 0.0;
        n.style.shadow = false;
        if n.shape == ShapeKind::Text {
            n.text = "Abc".into();
            n.style.text_color = [uc.tile_text.r(), uc.tile_text.g(), uc.tile_text.b(), 255];
        }
        let m = EguiMeasure { ctx: &ctx };
        let tex = std::collections::HashMap::new();
        draw_node(&p, &view, &n, &m, &labels(), &Textures { map: &tex }, &DrawOpts { simplified: n.shape != ShapeKind::Text, show_uncertain: false });
        if n.shape == ShapeKind::Freeform {
            p.text(area.center(), egui::Align2::CENTER_CENTER, "✏", egui::FontId::proportional(16.0), uc.icon);
        }
        let short: String = if label.chars().count() > 13 { format!("{}…", label.chars().take(12).collect::<String>().trim_end()) } else { label.to_string() };
        p.text(pos2(rect.center().x, rect.bottom() - 11.0), egui::Align2::CENTER_CENTER, short, egui::FontId::proportional(9.5), uc.tile_text);
        let resp = resp.on_hover_text(format!("{}\n{}", label, t("panel.drag_hint")));
        if resp.drag_started() {
            if item == LibItem::Shape(ShapeKind::Freeform) {
                self.tool = Tool::Freeform;
            } else {
                self.lib_drag = Some(item.clone());
            }
        } else if resp.clicked() {
            if item == LibItem::Shape(ShapeKind::Freeform) {
                self.tool = Tool::Freeform;
                self.free_pts.clear();
            } else {
                let c = self.view_center();
                let off = (self.d().nodes.len() % 6) as f32 * 14.0;
                self.add_item(item, c + vec2(off, off));
            }
        }
    }

    pub fn library_ui(&mut self, ui: &mut egui::Ui) {
        self.hud.library = true;
        ui.spacing_mut().text_edit_width = ui.available_width() - 10.0;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.heading(t("panel.library"));
        });
        ui.add(egui::TextEdit::singleline(&mut self.lib_search).hint_text(t("panel.search")).desired_width(f32::INFINITY));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::CollapsingHeader::new(RichText::new(t("panel.org")).strong()).default_open(true).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    self.lib_tile(ui, LibItem::Org(0), if crate::i18n::is_italian() { "Posizione" } else { "Position" });
                    self.lib_tile(ui, LibItem::Org(1), if crate::i18n::is_italian() { "Responsabile" } else { "Manager" });
                    self.lib_tile(ui, LibItem::Org(2), t("org.vacant"));
                    self.lib_tile(ui, LibItem::Org(3), if crate::i18n::is_italian() { "Assistente" } else { "Assistant" });
                    self.lib_tile(ui, LibItem::Shape(ShapeKind::Container), if crate::i18n::is_italian() { "Reparto" } else { "Department" });
                    self.lib_tile(ui, LibItem::Shape(ShapeKind::Text), t("shape.text"));
                });
            });
            egui::CollapsingHeader::new(RichText::new(t("panel.shapes")).strong()).default_open(true).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for s in [
                        ShapeKind::Rect,
                        ShapeKind::Rounded,
                        ShapeKind::Ellipse,
                        ShapeKind::Diamond,
                        ShapeKind::Hexagon,
                        ShapeKind::Octagon,
                        ShapeKind::Triangle,
                        ShapeKind::Star,
                        ShapeKind::Parallelogram,
                        ShapeKind::Note,
                        ShapeKind::Freeform,
                    ] {
                        self.lib_tile(ui, LibItem::Shape(s), t(s.key()));
                    }
                });
            });
            egui::CollapsingHeader::new(RichText::new(t("panel.flow")).strong()).default_open(true).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let it = crate::i18n::is_italian();
                    let items = [
                        (ShapeKind::Terminal, if it { "Inizio/Fine" } else { "Start/End" }),
                        (ShapeKind::Rect, if it { "Processo" } else { "Process" }),
                        (ShapeKind::Diamond, if it { "Decisione" } else { "Decision" }),
                        (ShapeKind::Parallelogram, if it { "Dati I/O" } else { "Data I/O" }),
                        (ShapeKind::Document, t("shape.document")),
                        (ShapeKind::Database, t("shape.database")),
                        (ShapeKind::Subroutine, t("shape.subroutine")),
                        (ShapeKind::Ellipse, if it { "Connettore" } else { "Connector" }),
                    ];
                    for (s, l) in items {
                        self.lib_tile(ui, LibItem::Shape(s), l);
                    }
                });
            });
            egui::CollapsingHeader::new(RichText::new(t("panel.containers")).strong()).default_open(false).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    self.lib_tile(ui, LibItem::Shape(ShapeKind::Container), t("shape.container"));
                    self.lib_tile(ui, LibItem::Shape(ShapeKind::Swimlane), t("shape.swimlane"));
                    self.lib_tile(ui, LibItem::Shape(ShapeKind::OrgCard), t("shape.orgcard"));
                });
            });
            egui::CollapsingHeader::new(RichText::new(t("panel.custom")).strong()).default_open(true).show(ui, |ui| {
                if self.settings.custom_shapes.is_empty() {
                    ui.label(RichText::new(if crate::i18n::is_italian() { "Seleziona oggetti e usa \"Salva selezione come forma\"." } else { "Select objects and use \"Save selection as custom shape\"." }).small().weak());
                }
                let mut remove = None;
                ui.horizontal_wrapped(|ui| {
                    for i in 0..self.settings.custom_shapes.len() {
                        let name = self.settings.custom_shapes[i].name.clone();
                        ui.vertical(|ui| {
                            self.lib_tile(ui, LibItem::Custom(i), &name);
                            if ui.small_button("✖").on_hover_text(t("prop.remove")).clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = remove {
                    self.settings.custom_shapes.remove(i);
                    self.settings.save();
                }
                if !self.sel.is_empty() && ui.button(t("tools.save_shape")).clicked() {
                    self.dialog = Dialog::NameShape(String::new());
                }
            });
        });
    }

    // ------------------------------------------------------------ properties
    pub fn properties_ui(&mut self, ui: &mut egui::Ui) {
        self.hud.properties = true;
        ui.spacing_mut().text_edit_width = (ui.available_width() - 120.0).clamp(100.0, 220.0);
        ui.spacing_mut().combo_width = 120.0;
        ui.spacing_mut().slider_width = (ui.available_width() - 150.0).clamp(60.0, 160.0);
        ui.add_space(4.0);
        ui.heading(t("panel.properties"));
        ui.separator();
        // colours typed by hand: the colour rows work on this copy, it is saved when it changes
        let custom_id = egui::Id::new(CUSTOM_COLORS);
        ui.data_mut(|d| d.insert_temp(custom_id, self.settings.custom_colors.clone()));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if !self.sel.is_empty() {
                self.node_props(ui);
            } else if !self.sel_edges.is_empty() {
                self.edge_props(ui);
            } else {
                self.diagram_props(ui);
            }
        });
        let custom: Vec<Rgba> = ui.data(|d| d.get_temp(custom_id)).unwrap_or_default();
        if custom != self.settings.custom_colors {
            self.settings.custom_colors = custom;
            self.settings.save();
        }
    }

    fn node_props(&mut self, ui: &mut egui::Ui) {
        let Some(first) = self.d().node(self.sel[0]).cloned() else { return };
        let mut n = first.clone();
        let multi = self.sel.len() > 1;
        if multi {
            ui.label(RichText::new(format!("{} {}", self.sel.len(), t("prop.selection"))).strong());
        }
        let palette = self.settings.palette.clone();
        let mut load_photo = false;
        let mut load_icon = false;
        let mut org_action: Option<u8> = None;
        let mut new_parent: Option<Option<Id>> = None;
        if n.uncertain {
            ui.colored_label(Color32::from_rgb(200, 50, 30), t("prop.uncertain"));
            if ui.button(t("prop.mark_verified")).clicked() {
                n.uncertain = false;
            }
            ui.separator();
        }
        ui.horizontal(|ui| {
            ui.label(t("prop.shape"));
            egui::ComboBox::from_id_salt("shape").selected_text(t(n.shape.key())).show_ui(ui, |ui| {
                for s in ShapeKind::ALL {
                    ui.selectable_value(&mut n.shape, s, t(s.key()));
                }
            });
        });
        ui.checkbox(&mut n.locked, t("prop.locked"));
        // ---- organisational data
        if !multi {
            egui::CollapsingHeader::new(RichText::new(t("prop.org")).strong()).default_open(n.org.is_some()).show(ui, |ui| {
                if n.org.is_none() {
                    if ui.button(t("prop.make_org")).clicked() {
                        let lines: Vec<&str> = n.text.lines().collect();
                        let (title, name, dept, contact, rest) = crate::recog::guess_org_fields(&lines.join("\n"));
                        n.org = Some(OrgData { title, name, department: dept, contact, description: rest, ..Default::default() });
                        n.text.clear();
                    }
                    return;
                }
                let id = n.id;
                let parent = self.d().parent_of(id);
                let desc = self.d().descendants(id);
                let cands: Vec<(Id, String)> = self.d().nodes.iter().filter(|m| m.org.is_some() && m.id != id && !desc.contains(&m.id)).map(|m| (m.id, m.label())).collect();
                let o = n.org.as_mut().unwrap();
                // every field has a tick beside it: ticked fields are written in the block, in this order
                let mut sh = o.shown();
                let fw = (ui.available_width() - 170.0).clamp(90.0, 210.0);
                ui.label(RichText::new(t("org.show_in_box_tip")).small().weak());
                egui::Grid::new("orggrid").num_columns(3).spacing([6.0, 4.0]).show(ui, |ui| {
                    org_field(ui, t("org.title"), &mut o.title, &mut sh.title, 1, fw);
                    org_field(ui, t("org.name"), &mut o.name, &mut sh.name, 1, fw);
                    org_field(ui, t("org.department"), &mut o.department, &mut sh.department, 1, fw);
                    org_field(ui, t("org.area"), &mut o.area, &mut sh.area, 1, fw);
                    ui.label(t("org.manager"));
                    let cur_name = parent.and_then(|p| cands.iter().find(|c| c.0 == p).map(|c| c.1.clone())).unwrap_or_else(|| t("org.no_manager").to_string());
                    egui::ComboBox::from_id_salt("mgr").selected_text(cur_name).width(fw).show_ui(ui, |ui| {
                        if ui.selectable_label(parent.is_none(), t("org.no_manager")).clicked() && parent.is_some() {
                            new_parent = Some(None);
                        }
                        for (cid, label) in &cands {
                            if ui.selectable_label(parent == Some(*cid), label).clicked() && parent != Some(*cid) {
                                new_parent = Some(Some(*cid));
                            }
                        }
                    });
                    ui.checkbox(&mut sh.manager, "").on_hover_text(t("org.show_in_box_tip"));
                    ui.end_row();
                    org_field(ui, t("org.description"), &mut o.description, &mut sh.description, 2, fw);
                    org_field(ui, t("org.responsibilities"), &mut o.responsibilities, &mut sh.responsibilities, 2, fw);
                    org_field(ui, t("org.contact"), &mut o.contact, &mut sh.contact, 1, fw);
                    ui.label(t("org.employment"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::multiline(&mut o.employment).desired_rows(1).desired_width(fw - 30.0)).on_hover_text(t("org.lines_tip"));
                        egui::ComboBox::from_id_salt("emp").width(20.0).selected_text("").show_ui(ui, |ui| {
                            let opts: &[&str] = if crate::i18n::is_italian() {
                                &["Tempo indeterminato", "Tempo determinato", "Part-time", "Consulente", "Stagista", "Somministrato"]
                            } else {
                                &["Permanent", "Fixed-term", "Part-time", "Contractor", "Intern", "Agency"]
                            };
                            for op in opts {
                                if ui.selectable_label(false, *op).clicked() {
                                    o.employment = op.to_string();
                                }
                            }
                        });
                    });
                    ui.checkbox(&mut sh.employment, "").on_hover_text(t("org.show_in_box_tip"));
                    ui.end_row();
                    ui.label(t("org.status"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut o.status, PositionStatus::Occupied, t("org.occupied"));
                        ui.selectable_value(&mut o.status, PositionStatus::Vacant, t("org.vacant"));
                        ui.selectable_value(&mut o.status, PositionStatus::Temporary, t("org.temporary"));
                    });
                    ui.checkbox(&mut sh.status, "").on_hover_text(t("org.show_in_box_tip"));
                    ui.end_row();
                });
                if sh != o.shown() {
                    o.show = Some(sh);
                    // old readers (and the import wizard) look at these two
                    o.show_department = sh.department;
                    o.show_contact = sh.contact;
                }
                ui.checkbox(&mut o.assistant, if crate::i18n::is_italian() { "Posizione di staff / assistente" } else { "Staff / assistant position" });
                ui.horizontal_wrapped(|ui| {
                    if ui.button(format!("➕ {}", t("insert.subordinate"))).clicked() {
                        org_action = Some(0);
                    }
                    if ui.button(t("insert.sibling")).clicked() {
                        org_action = Some(1);
                    }
                    if ui.button(t("insert.assistant")).clicked() {
                        org_action = Some(2);
                    }
                    if ui.button(t("insert.manager")).clicked() {
                        org_action = Some(3);
                    }
                });
                if ui.small_button(t("prop.remove_org")).clicked() {
                    let o = n.org.take().unwrap();
                    n.text = [o.title, o.name, o.department].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n");
                }
            });
        }
        // ---- text
        if n.org.is_none() && !multi {
            egui::CollapsingHeader::new(RichText::new(t("prop.text")).strong()).default_open(true).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut n.text).desired_rows(3).desired_width(f32::INFINITY));
            });
        }
        let top_fonts: Vec<(String, usize)> = crate::fonts::fonts_by_use(&self.project).into_iter().take(3).collect();
        egui::CollapsingHeader::new(RichText::new(t("prop.font")).strong()).default_open(!multi).show(ui, |ui| {
            let st = &mut n.style;
            ui.horizontal(|ui| {
                font_picker(ui, &mut st.font_family, &top_fonts);
                ui.add(egui::DragValue::new(&mut st.font_size).range(5.0..=96.0).speed(0.2).suffix(" pt"));
            });
            ui.horizontal(|ui| {
                ui.toggle_value(&mut st.bold, RichText::new("B").strong()).on_hover_text(t("prop.bold"));
                ui.toggle_value(&mut st.italic, RichText::new("I").italics()).on_hover_text(t("prop.italic"));
                ui.separator();
                ui.selectable_value(&mut st.h_align, HAlign::Left, "⬅");
                ui.selectable_value(&mut st.h_align, HAlign::Center, "↔");
                ui.selectable_value(&mut st.h_align, HAlign::Right, "➡");
                ui.separator();
                ui.selectable_value(&mut st.v_align, VAlign::Top, "⬆");
                ui.selectable_value(&mut st.v_align, VAlign::Middle, "↕");
                ui.selectable_value(&mut st.v_align, VAlign::Bottom, "⬇");
            });
            color_row(ui, t("prop.text_color"), &mut st.text_color, &palette);
            ui.horizontal(|ui| {
                ui.label(t("prop.padding"));
                ui.add(egui::Slider::new(&mut st.padding, 0.0..=40.0));
            });
        });
        egui::CollapsingHeader::new(RichText::new(t("prop.fill")).strong()).default_open(true).show(ui, |ui| {
            let st = &mut n.style;
            color_row(ui, t("prop.fill"), &mut st.fill, &palette);
            ui.horizontal(|ui| {
                ui.label(t("prop.opacity"));
                ui.add(egui::Slider::new(&mut st.opacity, 0.05..=1.0));
            });
            ui.checkbox(&mut st.shadow, t("prop.shadow"));
        });
        egui::CollapsingHeader::new(RichText::new(t("prop.border")).strong()).default_open(false).show(ui, |ui| {
            let st = &mut n.style;
            color_row(ui, t("prop.border"), &mut st.border, &palette);
            ui.horizontal(|ui| {
                ui.label(t("prop.thickness"));
                ui.add(egui::DragValue::new(&mut st.border_width).range(0.0..=12.0).speed(0.1));
            });
            dash_combo(ui, "bdash", &mut st.border_dash);
            ui.horizontal(|ui| {
                ui.label(t("prop.corners"));
                ui.add(egui::Slider::new(&mut st.corner_radius, 0.0..=40.0));
            });
        });
        egui::CollapsingHeader::new(RichText::new(t("prop.icon")).strong()).default_open(false).show(ui, |ui| {
            let cur = n.icon.clone().unwrap_or_default();
            let uc = crate::fonts::ui_colors(ui.ctx());
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(n.icon.is_none(), t("prop.none")).clicked() {
                    n.icon = None;
                }
                for name in crate::icons::NAMES {
                    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    let sel = cur == name;
                    ui.painter().rect_filled(r, 3.0, if sel { uc.icon_selected_bg } else if resp.hovered() { uc.icon_hover_bg } else { Color32::TRANSPARENT });
                    draw_icon(ui.painter(), name, r.shrink(4.0), uc.icon);
                    if resp.on_hover_text(name).clicked() {
                        n.icon = Some(name.to_string());
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button(format!("{} (PNG/JPG)…", t("prop.load"))).clicked() {
                    load_icon = true;
                }
                ui.label(t("prop.icon_pos"));
                let st = &mut n.style;
                ui.selectable_value(&mut st.icon_pos, IconPos::Left, "◀");
                ui.selectable_value(&mut st.icon_pos, IconPos::Top, "▲");
                ui.selectable_value(&mut st.icon_pos, IconPos::Right, "▶");
            });
        });
        egui::CollapsingHeader::new(RichText::new(t("prop.photo")).strong()).default_open(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button(t("prop.load")).clicked() {
                    load_photo = true;
                }
                if n.photo.is_some() && ui.button(t("prop.remove")).clicked() {
                    n.photo = None;
                }
            });
        });
        if !multi {
            egui::CollapsingHeader::new(RichText::new(t("prop.position")).strong()).default_open(false).show(ui, |ui| {
                egui::Grid::new("posgrid").num_columns(4).show(ui, |ui| {
                    ui.label("X");
                    ui.add(egui::DragValue::new(&mut n.x).speed(1.0));
                    ui.label("Y");
                    ui.add(egui::DragValue::new(&mut n.y).speed(1.0));
                    ui.end_row();
                    ui.label(if crate::i18n::is_italian() { "L" } else { "W" });
                    ui.add(egui::DragValue::new(&mut n.w).speed(1.0).range(10.0..=5000.0));
                    ui.label("H");
                    ui.add(egui::DragValue::new(&mut n.h).speed(1.0).range(10.0..=5000.0));
                    ui.end_row();
                });
            });
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("format.save_style")).clicked() {
                self.dialog = Dialog::NameStyle(String::new());
            }
            if !self.settings.style_templates.is_empty() {
                egui::ComboBox::from_id_salt("styletpl").selected_text(t("format.styles")).show_ui(ui, |ui| {
                    for (name, st) in self.settings.style_templates.clone() {
                        if ui.selectable_label(false, name).clicked() {
                            n.style = st;
                        }
                    }
                });
            }
        });
        // ---- apply
        if load_photo {
            if let Some(b) = App::pick_image_bytes() {
                let id = self.project.add_image_bytes(&b);
                n.photo = Some(id);
            }
        }
        if load_icon {
            if let Some(b) = App::pick_image_bytes() {
                let id = self.project.add_image_bytes(&b);
                n.icon = Some(format!("img:{}", id));
            }
        }
        if n != first {
            self.push_undo(&format!("props{}", first.id));
            let ids = self.sel.clone();
            // what is written in the block (or how) changed: a block whose text no longer fits grows in height
            let (a, b) = (&first.style, &n.style);
            let text_changed = n.text != first.text
                || n.org != first.org
                || n.shape != first.shape
                || n.icon != first.icon
                || n.photo != first.photo
                || (a.font_family.as_str(), a.font_size, a.bold, a.italic, a.padding, a.icon_pos, a.h_align)
                    != (b.font_family.as_str(), b.font_size, b.bold, b.italic, b.padding, b.icon_pos, b.h_align);
            let ctx = ui.ctx().clone();
            let measure = EguiMeasure { ctx: &ctx };
            let lab = labels();
            let mut grown = false;
            let d = self.dm();
            for m in d.nodes.iter_mut().filter(|m| ids.contains(&m.id)) {
                if m.id == first.id {
                    *m = n.clone();
                } else {
                    apply_style_diff(&first.style, &n.style, &mut m.style);
                    if first.shape != n.shape {
                        m.shape = n.shape;
                    }
                    if first.icon != n.icon {
                        m.icon = n.icon.clone();
                    }
                    if first.photo != n.photo {
                        m.photo = n.photo.clone();
                    }
                    if first.locked != n.locked {
                        m.locked = n.locked;
                    }
                }
                if text_changed {
                    let h = crate::content::fit_height(m, &measure, &lab);
                    if h > m.h + 0.5 {
                        m.h = h;
                        grown = true;
                    }
                }
            }
            d.sync_managers();
            if grown || first.org.as_ref().map(|o| o.assistant) != n.org.as_ref().map(|o| o.assistant) {
                self.after_org_change(first.id);
            }
        }
        if let Some(p) = new_parent {
            self.reparent(first.id, p);
        }
        match org_action {
            Some(0) => {
                self.add_subordinate(first.id);
            }
            Some(1) => {
                self.add_sibling(first.id);
            }
            Some(2) => {
                self.add_assistant(first.id);
            }
            Some(3) => {
                self.add_manager_above(first.id);
            }
            _ => {}
        }
    }

    fn edge_props(&mut self, ui: &mut egui::Ui) {
        let Some(first) = self.d().edge(self.sel_edges[0]).cloned() else { return };
        let mut e = first.clone();
        let palette = self.settings.palette.clone();
        ui.label(RichText::new(t("prop.connector")).strong());
        let from = self.d().node(e.from).map(|n| n.label()).unwrap_or_default();
        let to = self.d().node(e.to).map(|n| n.label()).unwrap_or_default();
        ui.label(RichText::new(format!("{} → {}", from, to)).small());
        if e.uncertain {
            ui.colored_label(Color32::from_rgb(200, 50, 30), t("prop.uncertain"));
            if ui.button(t("prop.mark_verified")).clicked() {
                e.uncertain = false;
            }
        }
        egui::Grid::new("edgegrid").num_columns(2).spacing([6.0, 5.0]).show(ui, |ui| {
            ui.label(t("prop.kind"));
            egui::ComboBox::from_id_salt("ekind")
                .selected_text(match e.kind {
                    EdgeKind::Hierarchy => t("org.hierarchy"),
                    EdgeKind::Functional => t("org.functional"),
                    EdgeKind::Flow => t("org.flow"),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut e.kind, EdgeKind::Hierarchy, t("org.hierarchy"));
                    ui.selectable_value(&mut e.kind, EdgeKind::Functional, t("org.functional"));
                    ui.selectable_value(&mut e.kind, EdgeKind::Flow, t("org.flow"));
                });
            ui.end_row();
            ui.label(t("prop.routing"));
            routing_picker(ui, &mut e.routing);
            ui.end_row();
            ui.label(t("prop.thickness"));
            ui.add(egui::DragValue::new(&mut e.width).range(0.5..=10.0).speed(0.1));
            ui.end_row();
            ui.label(t("prop.line_style"));
            ui.vertical(|ui| {
                ui.set_max_width(190.0);
                dash_combo(ui, "edash", &mut e.dash);
            });
            ui.end_row();
            ui.label(t("prop.start"));
            ui.vertical(|ui| {
                ui.set_max_width(160.0);
                arrow_combo(ui, "astart", &mut e.start_arrow);
            });
            ui.end_row();
            ui.label(t("prop.end"));
            ui.vertical(|ui| {
                ui.set_max_width(160.0);
                arrow_combo(ui, "aend", &mut e.end_arrow);
            });
            ui.end_row();
            ui.label(t("prop.from_side"));
            side_combo(ui, "fside", &mut e.from_side);
            ui.end_row();
            ui.label(t("prop.to_side"));
            side_combo(ui, "tside", &mut e.to_side);
            ui.end_row();
            ui.label(t("prop.label"));
            ui.text_edit_singleline(&mut e.label);
            ui.end_row();
        });
        if e.routing == Routing::Orthogonal {
            ui.horizontal(|ui| {
                ui.label(if crate::i18n::is_italian() { "Posizione tratto centrale" } else { "Middle segment position" });
                ui.add(egui::Slider::new(&mut e.mid, 0.05..=0.95));
            });
        }
        color_row(ui, if crate::i18n::is_italian() { "Colore" } else { "Colour" }, &mut e.color, &palette);
        ui.checkbox(&mut e.locked, t("prop.locked"));
        let reverse = ui.button(t("prop.reverse")).clicked();
        // every edit goes through one place, applied to all selected connectors, as one undo step
        self.apply_edge_edit(&first, e);
        if reverse {
            self.reverse_edges();
        }
    }

    fn diagram_props(&mut self, ui: &mut egui::Ui) {
        let before = self.d().clone();
        let mut d = before.clone();
        let palette = self.settings.palette.clone();
        let mut apply_layout = false;
        let mut theme_apply: Option<String> = None;
        ui.label(RichText::new(t("prop.diagram")).strong());
        egui::Grid::new("dgrid").num_columns(2).spacing([6.0, 5.0]).show(ui, |ui| {
            ui.label(t("prop.name"));
            ui.text_edit_singleline(&mut d.name);
            ui.end_row();
            ui.label(t("prop.type"));
            let kname = |k: DiagramKind| match (k, crate::i18n::is_italian()) {
                (DiagramKind::OrgChart, true) => "Organigramma",
                (DiagramKind::OrgChart, false) => "Org chart",
                (DiagramKind::Flowchart, true) => "Diagramma di flusso",
                (DiagramKind::Flowchart, false) => "Flowchart",
                (DiagramKind::Block, true) => "Schema a blocchi",
                (DiagramKind::Block, false) => "Block diagram",
                (DiagramKind::Swimlane, true) => "Corsie (swimlane)",
                (DiagramKind::Swimlane, false) => "Swimlane",
                (DiagramKind::Generic, true) => "Generico",
                (DiagramKind::Generic, false) => "Generic",
            };
            egui::ComboBox::from_id_salt("dkind").selected_text(kname(d.kind)).show_ui(ui, |ui| {
                for k in [DiagramKind::OrgChart, DiagramKind::Flowchart, DiagramKind::Block, DiagramKind::Swimlane, DiagramKind::Generic] {
                    ui.selectable_value(&mut d.kind, k, kname(k));
                }
            });
            ui.end_row();
            ui.label(t("prop.grid_size"));
            ui.add(egui::DragValue::new(&mut d.grid).range(2.0..=100.0));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut d.show_grid, t("view.grid"));
            ui.checkbox(&mut d.snap, t("view.snap"));
        });
        color_row(ui, t("prop.background"), &mut d.background, &palette);
        ui.label(t("prop.description"));
        ui.add(egui::TextEdit::multiline(&mut d.description).desired_rows(2).desired_width(f32::INFINITY));
        ui.separator();
        ui.label(RichText::new(t("menu.layout")).strong());
        egui::Grid::new("lgrid").num_columns(2).spacing([6.0, 5.0]).show(ui, |ui| {
            ui.label(t("layout.algorithm"));
            layout_algo_combo(ui, &mut d.layout.algo);
            ui.end_row();
            ui.label(t("layout.direction"));
            layout_dir_combo(ui, &mut d.layout.direction);
            ui.end_row();
            ui.label(t("layout.h_gap"));
            ui.add(egui::Slider::new(&mut d.layout.h_gap, 5.0..=200.0));
            ui.end_row();
            ui.label(t("layout.v_gap"));
            ui.add(egui::Slider::new(&mut d.layout.v_gap, 10.0..=300.0));
            ui.end_row();
        });
        ui.checkbox(&mut d.layout.auto, t("layout.auto"));
        if ui.button(format!("⟳ {}", t("layout.apply"))).clicked() {
            apply_layout = true;
        }
        ui.separator();
        ui.label(RichText::new(t("format.theme")).strong());
        ui.horizontal_wrapped(|ui| {
            // "Original": the look the diagram was acquired with (picture colours or own styling)
            {
                let (r, resp) = ui.allocate_exact_size(vec2(84.0, 40.0), Sense::click());
                let p = ui.painter();
                let (bg, cols): (Rgba, Vec<Rgba>) = match &d.original_look {
                    Some(l) => {
                        let mut cols: Vec<Rgba> = Vec::new();
                        for (_, st) in &l.nodes {
                            if !cols.contains(&st.fill) && cols.len() < 4 {
                                cols.push(st.fill);
                            }
                        }
                        (l.background, cols)
                    }
                    None => (d.background, d.nodes.iter().map(|n| n.style.fill).fold(Vec::new(), |mut v, c| {
                        if !v.contains(&c) && v.len() < 4 {
                            v.push(c);
                        }
                        v
                    })),
                };
                let sel = d.theme == crate::theme::ORIGINAL;
                p.rect(r, 4.0, c32(bg), Stroke::new(if sel { 2.0 } else { 0.8 }, if sel { Color32::from_rgb(30, 120, 230) } else { Color32::from_gray(170) }), egui::StrokeKind::Middle);
                for (i, c) in cols.iter().enumerate() {
                    p.rect_filled(Rect::from_min_size(r.min + vec2(5.0 + i as f32 * 19.0, 5.0), vec2(16.0, 12.0)), 2.0, c32(*c));
                }
                p.text(pos2(r.center().x, r.bottom() - 10.0), egui::Align2::CENTER_CENTER, t("theme.original"), egui::FontId::proportional(9.5), c32(crate::util::contrast_text(bg)));
                let tip = if d.original_look.is_some() { t("theme.original_tip") } else { t("theme.original_none") };
                if resp.on_hover_text(tip).clicked() {
                    theme_apply = Some(crate::theme::ORIGINAL.to_string());
                }
            }
            for th in crate::theme::themes() {
                let (r, resp) = ui.allocate_exact_size(vec2(84.0, 40.0), Sense::click());
                let p = ui.painter();
                p.rect(r, 4.0, c32(th.background), Stroke::new(if d.theme == th.key { 2.0 } else { 0.8 }, if d.theme == th.key { Color32::from_rgb(30, 120, 230) } else { Color32::from_gray(170) }), egui::StrokeKind::Middle);
                for (i, c) in th.levels.iter().take(4).enumerate() {
                    p.rect_filled(Rect::from_min_size(r.min + vec2(5.0 + i as f32 * 19.0, 5.0), vec2(16.0, 12.0)), th.radius.min(4.0), c32(*c));
                }
                let name = crate::theme::theme_name(&th);
                let name: String = if name.chars().count() > 16 { format!("{}…", name.chars().take(15).collect::<String>().trim_end()) } else { name.to_string() };
                let resp = resp.on_hover_text(crate::theme::theme_name(&th));
                p.text(pos2(r.center().x, r.bottom() - 10.0), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(9.5), c32(crate::util::contrast_text(th.background)));
                if resp.clicked() {
                    theme_apply = Some(th.key.to_string());
                }
            }
        });
        if let Some(r) = d.reference.as_mut() {
            ui.separator();
            ui.label(RichText::new(if crate::i18n::is_italian() { "Immagine di riferimento" } else { "Reference image" }).strong());
            ui.checkbox(&mut r.visible, if crate::i18n::is_italian() { "Visibile" } else { "Visible" });
            ui.add(egui::Slider::new(&mut r.opacity, 0.05..=1.0).text(t("prop.opacity")));
            if ui.button(t("prop.remove")).clicked() {
                d.reference = None;
            }
        }
        ui.separator();
        let stats = format!(
            "{} {} · {} {}",
            self.d().nodes.len(),
            t("misc.objects"),
            self.d().edges.len(),
            t("misc.connectors")
        );
        ui.label(RichText::new(stats).weak());
        if d != before {
            self.push_undo("diagram-props");
            *self.dm() = d;
        }
        if apply_layout {
            self.apply_layout();
        }
        if let Some(k) = theme_apply {
            self.apply_theme_ui(&k);
        }
    }

    /// A theme picked by the person; "original" brings back the first look.
    pub fn apply_theme_ui(&mut self, key: &str) {
        if key == crate::theme::ORIGINAL && self.d().original_look.is_none() {
            self.set_status(t("theme.original_none"));
            return;
        }
        self.push_undo("");
        crate::theme::apply_theme_by_person(self.dm(), key);
    }
}

pub fn layout_algo_combo(ui: &mut egui::Ui, a: &mut LayoutAlgo) {
    let name = |a: LayoutAlgo| match a {
        LayoutAlgo::TreeBalanced => t("layout.tree_balanced"),
        LayoutAlgo::TreeCompact => t("layout.tree_compact"),
        LayoutAlgo::Layered => t("layout.layered"),
        LayoutAlgo::Grid => t("layout.grid"),
        LayoutAlgo::Circular => t("layout.circular"),
    };
    egui::ComboBox::from_id_salt("lalgo").selected_text(name(*a)).show_ui(ui, |ui| {
        for k in [LayoutAlgo::TreeBalanced, LayoutAlgo::TreeCompact, LayoutAlgo::Layered, LayoutAlgo::Grid, LayoutAlgo::Circular] {
            ui.selectable_value(a, k, name(k));
        }
    });
}

pub fn layout_dir_combo(ui: &mut egui::Ui, dir: &mut Direction) {
    let name = |d: Direction| match d {
        Direction::TopDown => t("layout.td"),
        Direction::BottomUp => t("layout.bu"),
        Direction::LeftRight => t("layout.lr"),
        Direction::RightLeft => t("layout.rl"),
    };
    egui::ComboBox::from_id_salt("ldir").selected_text(name(*dir)).show_ui(ui, |ui| {
        for k in [Direction::TopDown, Direction::BottomUp, Direction::LeftRight, Direction::RightLeft] {
            ui.selectable_value(dir, k, name(k));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};

    /// One frame of a colour row with the given input; returns whether it changed the colour.
    fn frame(ctx: &egui::Context, events: Vec<Event>, c: &mut Rgba) -> bool {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0)));
        raw.events = events;
        let mut changed = false;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| changed = color_row(ui, "Fill", c, &[]));
        });
        changed
    }

    fn type_text(ctx: &egui::Context, text: &str, c: &mut Rgba) -> bool {
        let all = Modifiers { ctrl: true, command: true, ..Default::default() };
        let key = |pressed| Event::Key { key: Key::A, physical_key: None, pressed, repeat: false, modifiers: all };
        frame(ctx, vec![key(true), key(false), Event::Text(text.to_string())], c)
    }

    fn custom(ctx: &egui::Context) -> Vec<Rgba> {
        ctx.data(|d| d.get_temp(egui::Id::new(CUSTOM_COLORS))).unwrap_or_default()
    }

    #[test]
    fn typed_hex_codes_apply_when_valid_and_are_kept_when_committed() {
        let ctx = egui::Context::default();
        let mut c: Rgba = [10, 20, 30, 200];
        frame(&ctx, vec![], &mut c);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new(("fm-hex-edit", "Fill"))));
        frame(&ctx, vec![], &mut c);
        // a valid code is applied at once (the transparency stays), nothing is remembered yet
        assert!(type_text(&ctx, "#ff8000", &mut c));
        assert_eq!(c, [255, 128, 0, 200]);
        assert!(custom(&ctx).is_empty());
        // an invalid one changes nothing
        assert!(!type_text(&ctx, "#ff80", &mut c));
        assert_eq!(c, [255, 128, 0, 200]);
        // #RGB works too, and #RRGGBBAA sets the transparency
        assert!(type_text(&ctx, "#0f0", &mut c));
        assert_eq!(c, [0, 255, 0, 200]);
        assert!(type_text(&ctx, "#11223380", &mut c));
        assert_eq!(c, [0x11, 0x22, 0x33, 0x80]);
        // Enter leaves the field: the code joins the custom colours, newest first
        frame(&ctx, vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }], &mut c);
        assert_eq!(custom(&ctx), vec![[0x11, 0x22, 0x33, 0x80]]);
    }

    #[test]
    fn custom_colours_keep_the_twelve_newest() {
        let ctx = egui::Context::default();
        let mut c: Rgba = [0, 0, 0, 255];
        frame(&ctx, vec![], &mut c);
        for i in 0..14u8 {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new(("fm-hex-edit", "Fill"))));
            frame(&ctx, vec![], &mut c);
            type_text(&ctx, &format!("#{:02x}0000", i + 1), &mut c);
            frame(&ctx, vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }], &mut c);
        }
        let list = custom(&ctx);
        assert_eq!(list.len(), 12);
        assert_eq!(list[0], [14, 0, 0, 255]);
        assert_eq!(list[11], [3, 0, 0, 255]);
    }
}
