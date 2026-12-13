//! Main window: menu bar, toolbar, diagram tabs, status bar, shortcuts and
//! the eframe::App implementation.

use crate::app::*;
use crate::i18n::t;
use crate::model::*;
use crate::ui_dialogs::{ExportDialog, ExportKind};
use eframe::egui::{self, Color32, Key, KeyboardShortcut, Modifiers, RichText};

fn sc(ui_label: &str, keys: &str) -> String {
    format!("{}    {}", ui_label, keys)
}

/// A toolbar button whose icon is drawn (no font symbols needed).
fn paint_tool_button(ui: &egui::Ui, r: egui::Rect, hovered: bool, paint: impl FnOnce(&egui::Painter, egui::Rect, Color32)) {
    let v = ui.visuals();
    let w = if hovered { &v.widgets.hovered } else { &v.widgets.inactive };
    ui.painter().rect(r, 3.0, w.weak_bg_fill, w.bg_stroke, egui::StrokeKind::Inside);
    paint(ui.painter(), r.shrink2(egui::vec2(6.0, 5.0)), w.fg_stroke.color);
}

impl App {
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if !matches!(self.dialog, Dialog::None) || self.wizard.is_some() {
            return;
        }
        let typing = ctx.wants_keyboard_input() || self.editing.is_some();
        let ctrl = Modifiers::COMMAND;
        let cs = Modifiers::COMMAND | Modifiers::SHIFT;
        let mut hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        // always available
        if hit(cs, Key::S) {
            self.save(true);
        } else if hit(ctrl, Key::S) {
            self.save(false);
        }
        if hit(ctrl, Key::N) {
            self.request(PendingAction::New);
        }
        if hit(ctrl, Key::O) {
            self.request(PendingAction::Open);
        }
        if hit(ctrl, Key::P) {
            self.dialog = Dialog::Export(ExportDialog::new(ExportKind::Print));
        }
        if hit(ctrl, Key::E) {
            self.dialog = Dialog::Export(ExportDialog::new(ExportKind::Pdf));
        }
        if hit(ctrl, Key::I) {
            self.start_image_import();
        }
        if hit(cs, Key::D) {
            self.toggle_ui_theme(ctx);
        }
        if typing {
            return;
        }
        let mut hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if hit(cs, Key::Z) || hit(ctrl, Key::Y) {
            self.redo();
        } else if hit(ctrl, Key::Z) {
            self.undo();
        }
        if hit(cs, Key::L) {
            self.apply_layout();
        } else if hit(ctrl, Key::L) {
            self.toggle_lock();
        }
        if hit(ctrl, Key::A) {
            self.select_all();
        }
        if hit(ctrl, Key::D) {
            self.duplicate();
        }
        if hit(cs, Key::G) {
            self.ungroup();
        } else if hit(ctrl, Key::G) {
            self.group();
        }
        if hit(cs, Key::CloseBracket) {
            self.reorder(2);
        } else if hit(ctrl, Key::CloseBracket) {
            self.reorder(1);
        }
        if hit(cs, Key::OpenBracket) {
            self.reorder(-2);
        } else if hit(ctrl, Key::OpenBracket) {
            self.reorder(-1);
        }
        if hit(ctrl, Key::Plus) || hit(ctrl, Key::Equals) {
            let c = self.canvas_rect.center();
            self.zoom_at(c, 1.2);
        }
        if hit(ctrl, Key::Minus) {
            let c = self.canvas_rect.center();
            self.zoom_at(c, 1.0 / 1.2);
        }
        if hit(ctrl, Key::Num0) {
            self.fit_view();
        }
        if hit(ctrl, Key::Num1) {
            let z = self.view_state().zoom;
            let c = self.canvas_rect.center();
            self.zoom_at(c, 1.0 / z);
        }
        // clipboard: Windows turns Ctrl+C/X/V (and Ctrl+Ins, Shift+Del, Shift+Ins)
        // into Copy/Cut/Paste events; Paste only arrives when the Windows
        // clipboard holds text, which copy() makes sure of.
        let events = ctx.input(|i| i.events.clone());
        for ev in &events {
            match ev {
                egui::Event::Copy => self.copy(),
                egui::Event::Cut => self.cut(),
                egui::Event::Paste(s) => self.paste_text(s),
                _ => {}
            }
        }
        if hit(ctrl, Key::C) {
            self.copy();
        }
        if hit(ctrl, Key::X) {
            self.cut();
        }
        if hit(ctrl, Key::V) {
            self.paste(None);
        }
        let none = Modifiers::NONE;
        // layers: Page Up / Page Down one step, with Shift all the way
        let shift = Modifiers::SHIFT;
        if hit(shift, Key::PageUp) {
            self.reorder(2);
        } else if hit(none, Key::PageUp) {
            self.reorder(1);
        }
        if hit(shift, Key::PageDown) {
            self.reorder(-2);
        } else if hit(none, Key::PageDown) {
            self.reorder(-1);
        }
        if hit(none, Key::Delete) || hit(none, Key::Backspace) {
            self.delete_selection();
        }
        if hit(none, Key::F2) {
            if let Some(id) = self.sel.first().copied() {
                self.start_edit(id);
            }
        }
        if hit(none, Key::Escape) {
            if self.tool != Tool::Select {
                self.tool = Tool::Select;
                self.free_pts.clear();
            } else {
                self.sel.clear();
                self.sel_edges.clear();
            }
        }
        let single_org = self.sel.len() == 1 && self.d().node(self.sel[0]).map(|n| n.org.is_some()).unwrap_or(false);
        if single_org && self.tool == Tool::Select {
            let id = self.sel[0];
            if hit(none, Key::Tab) {
                self.add_subordinate(id);
            } else if hit(none, Key::Enter) {
                self.add_sibling(id);
            }
        }
        // nudge
        let g = if ctx.input(|i| i.modifiers.shift) { self.d().grid.max(1.0) } else { 1.0 };
        let mut dv = egui::Vec2::ZERO;
        ctx.input(|i| {
            if i.key_pressed(Key::ArrowLeft) {
                dv.x -= g;
            }
            if i.key_pressed(Key::ArrowRight) {
                dv.x += g;
            }
            if i.key_pressed(Key::ArrowUp) {
                dv.y -= g;
            }
            if i.key_pressed(Key::ArrowDown) {
                dv.y += g;
            }
        });
        if dv != egui::Vec2::ZERO && !self.sel.is_empty() {
            self.push_undo("nudge");
            let sel = self.sel.clone();
            for n in self.dm().nodes.iter_mut().filter(|n| sel.contains(&n.id) && !n.locked) {
                n.x += dv.x;
                n.y += dv.y;
            }
        }
        if hit(none, Key::V) {
            self.tool = Tool::Select;
        }
        if hit(none, Key::C) {
            self.tool = Tool::Connect;
        }
        if hit(none, Key::H) {
            self.tool = Tool::Pan;
        }
    }

    pub fn start_image_import(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Images / PDF", &["png", "jpg", "jpeg", "pdf"]).pick_file() {
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == "pdf" {
                self.open_path(&p);
            } else {
                self.wizard = Some(crate::wizard::Wizard::with_path(&p, &self.settings));
            }
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        self.hud.menu = true;
        egui::menu::bar(ui, |ui| {
            ui.menu_button(t("menu.file"), |ui| {
                if ui.button(sc(t("file.new"), "Ctrl+N")).clicked() {
                    self.request(PendingAction::New);
                    ui.close_menu();
                }
                ui.menu_button(t("file.new_from_template"), |ui| {
                    for tpl in crate::samples::TEMPLATES.iter() {
                        if ui.button(crate::samples::template_name(tpl)).clicked() {
                            self.request(PendingAction::Template(tpl.key.to_string()));
                            ui.close_menu();
                        }
                    }
                });
                if ui.button(sc(t("file.open"), "Ctrl+O")).clicked() {
                    self.request(PendingAction::Open);
                    ui.close_menu();
                }
                ui.menu_button(t("file.recent"), |ui| {
                    // one tidy line per file: number, name, then its folder (shortened); full path on hover
                    ui.set_min_width(300.0);
                    ui.set_max_width(520.0);
                    if self.settings.recent.is_empty() {
                        ui.label(RichText::new(t("file.recent_empty")).weak());
                    }
                    let mut forget = None;
                    for (i, r) in self.settings.recent.clone().into_iter().enumerate() {
                        let p = std::path::PathBuf::from(&r);
                        let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| r.clone());
                        let folder = p.parent().map(|s| s.display().to_string()).unwrap_or_default();
                        let folder = if folder.chars().count() > 46 { format!("…{}", folder.chars().rev().take(45).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { folder };
                        let exists = p.exists();
                        let style = ui.style().clone();
                        let mut job = egui::text::LayoutJob::default();
                        RichText::new(format!("{}  ", i + 1)).weak().append_to(&mut job, &style, egui::FontSelection::Default, egui::Align::Center);
                        RichText::new(&name).strong().append_to(&mut job, &style, egui::FontSelection::Default, egui::Align::Center);
                        RichText::new(format!("   {}", folder)).small().weak().append_to(&mut job, &style, egui::FontSelection::Default, egui::Align::Center);
                        if !exists {
                            RichText::new(format!("   ({})", t("file.recent_missing"))).small().color(Color32::from_rgb(200, 80, 50)).append_to(&mut job, &style, egui::FontSelection::Default, egui::Align::Center);
                        }
                        let resp = ui.add(egui::Button::new(job).wrap_mode(egui::TextWrapMode::Truncate)).on_hover_text(&r);
                        if resp.clicked() {
                            if exists {
                                self.request(PendingAction::OpenPath(r.into()));
                            } else {
                                forget = Some(i);
                            }
                            ui.close_menu();
                        }
                    }
                    if let Some(i) = forget {
                        self.settings.recent.remove(i);
                        self.settings.save();
                    }
                    if !self.settings.recent.is_empty() {
                        ui.separator();
                        if ui.button(t("file.recent_clear")).clicked() {
                            self.settings.recent.clear();
                            self.settings.save();
                            ui.close_menu();
                        }
                    }
                });
                if ui.button(sc(t("file.save"), "Ctrl+S")).clicked() {
                    self.save(false);
                    ui.close_menu();
                }
                if ui.button(sc(t("file.save_as"), "Ctrl+Shift+S")).clicked() {
                    self.save(true);
                    ui.close_menu();
                }
                if ui.button(t("file.duplicate")).clicked() {
                    self.save_copy();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(sc(t("file.import_image"), "Ctrl+I")).clicked() {
                    self.start_image_import();
                    ui.close_menu();
                }
                if ui.button(t("file.import_pdf")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                        self.open_path(&p);
                    }
                    ui.close_menu();
                }
                if ui.button(t("file.import_svg")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).pick_file() {
                        self.open_path(&p);
                    }
                    ui.close_menu();
                }
                if ui.button(t("file.import_csv")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv", "txt"]).pick_file() {
                        self.import_csv_tab(&p);
                    }
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button(t("file.export"), |ui| {
                    for (k, kind) in [
                        ("file.export_png", ExportKind::Png),
                        ("file.export_jpg", ExportKind::Jpg),
                        ("file.export_svg", ExportKind::Svg),
                        ("file.export_pdf", ExportKind::Pdf),
                        ("file.export_pptx", ExportKind::Pptx),
                    ] {
                        if ui.button(t(k)).clicked() {
                            self.dialog = Dialog::Export(ExportDialog::new(kind));
                            ui.close_menu();
                        }
                    }
                    if ui.button(t("file.export_csv")).clicked() {
                        self.export_csv();
                        ui.close_menu();
                    }
                });
                if ui.button(sc(t("file.print"), "Ctrl+P")).clicked() {
                    self.dialog = Dialog::Export(ExportDialog::new(ExportKind::Print));
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(t("file.properties")).clicked() {
                    self.dialog = Dialog::Props;
                    ui.close_menu();
                }
                if ui.button(t("file.versions")).clicked() {
                    self.dialog = Dialog::Versions(String::new());
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(t("file.exit")).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    ui.close_menu();
                }
            });
            ui.menu_button(t("menu.edit"), |ui| {
                if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(sc(t("edit.undo"), "Ctrl+Z"))).clicked() {
                    self.undo();
                    ui.close_menu();
                }
                if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(sc(t("edit.redo"), "Ctrl+Y"))).clicked() {
                    self.redo();
                    ui.close_menu();
                }
                ui.separator();
                let has = !self.sel.is_empty();
                if ui.add_enabled(has, egui::Button::new(sc(t("edit.cut"), "Ctrl+X"))).clicked() {
                    self.cut();
                    ui.close_menu();
                }
                if ui.add_enabled(has, egui::Button::new(sc(t("edit.copy"), "Ctrl+C"))).clicked() {
                    self.copy();
                    ui.close_menu();
                }
                if ui.add_enabled(self.clipboard.is_some(), egui::Button::new(sc(t("edit.paste"), "Ctrl+V"))).clicked() {
                    self.paste(None);
                    ui.close_menu();
                }
                if ui.add_enabled(has, egui::Button::new(sc(t("edit.duplicate"), "Ctrl+D"))).clicked() {
                    self.duplicate();
                    ui.close_menu();
                }
                if ui.add_enabled(has || !self.sel_edges.is_empty(), egui::Button::new(sc(t("edit.delete"), "Del"))).clicked() {
                    self.delete_selection();
                    ui.close_menu();
                }
                if ui.button(sc(t("edit.select_all"), "Ctrl+A")).clicked() {
                    self.select_all();
                    ui.close_menu();
                }
                ui.separator();
                if ui.add_enabled(self.sel.len() > 1, egui::Button::new(sc(t("edit.group"), "Ctrl+G"))).clicked() {
                    self.group();
                    ui.close_menu();
                }
                if ui.add_enabled(has, egui::Button::new(sc(t("edit.ungroup"), "Ctrl+Shift+G"))).clicked() {
                    self.ungroup();
                    ui.close_menu();
                }
                if ui.add_enabled(has || !self.sel_edges.is_empty(), egui::Button::new(sc(t("edit.lock"), "Ctrl+L"))).clicked() {
                    self.toggle_lock();
                    ui.close_menu();
                }
                ui.separator();
                for (k, keys, how) in [("edit.front", "Shift+PgUp", 2), ("edit.forward", "PgUp", 1), ("edit.backward", "PgDn", -1), ("edit.back", "Shift+PgDn", -2)] {
                    if ui.add_enabled(has, egui::Button::new(sc(t(k), keys))).clicked() {
                        self.reorder(how);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.add_enabled(self.sel.len() == 1, egui::Button::new(sc(t("edit.edit_text"), "F2"))).clicked() {
                    let id = self.sel[0];
                    self.start_edit(id);
                    ui.close_menu();
                }
                if ui.add_enabled(has, egui::Button::new(t("edit.copy_format"))).clicked() {
                    self.format_clip = self.d().node(self.sel[0]).map(|n| n.style.clone());
                    ui.close_menu();
                }
                if ui.add_enabled(has && self.format_clip.is_some(), egui::Button::new(t("edit.paste_format"))).clicked() {
                    self.paste_format();
                    ui.close_menu();
                }
            });
            ui.menu_button(t("menu.view"), |ui| {
                if ui.button(sc(t("view.zoom_in"), "Ctrl++")).clicked() {
                    let c = self.canvas_rect.center();
                    self.zoom_at(c, 1.2);
                    ui.close_menu();
                }
                if ui.button(sc(t("view.zoom_out"), "Ctrl+-")).clicked() {
                    let c = self.canvas_rect.center();
                    self.zoom_at(c, 1.0 / 1.2);
                    ui.close_menu();
                }
                if ui.button(sc(t("view.fit"), "Ctrl+0")).clicked() {
                    self.fit_view();
                    ui.close_menu();
                }
                if ui.button(sc(t("view.actual"), "Ctrl+1")).clicked() {
                    let z = self.view_state().zoom;
                    let c = self.canvas_rect.center();
                    self.zoom_at(c, 1.0 / z);
                    ui.close_menu();
                }
                ui.separator();
                let mut g = self.d().show_grid;
                if ui.checkbox(&mut g, t("view.grid")).changed() {
                    self.dm().show_grid = g;
                }
                let mut s = self.d().snap;
                if ui.checkbox(&mut s, t("view.snap")).changed() {
                    self.dm().snap = s;
                }
                ui.checkbox(&mut self.settings.show_guides, t("view.guides"));
                ui.checkbox(&mut self.settings.show_minimap, t("view.minimap"));
                ui.checkbox(&mut self.settings.left_panel, t("view.left_panel"));
                ui.checkbox(&mut self.settings.right_panel, t("view.right_panel"));
                ui.separator();
                ui.menu_button(t("view.appearance"), |ui| {
                    for (key, label) in [("light", t("view.ui_light")), ("dark", t("view.ui_dark")), ("system", t("view.ui_system"))] {
                        if ui.selectable_label(self.settings.ui_theme == key, label).clicked() {
                            self.set_ui_theme(ui.ctx(), key);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button(sc(t("view.ui_toggle"), "Ctrl+Shift+D")).clicked() {
                        self.toggle_ui_theme(ui.ctx());
                        ui.close_menu();
                    }
                });
                ui.menu_button(t("view.language"), |ui| {
                    if ui.selectable_label(!self.settings.italian, "English").clicked() {
                        self.set_language(false);
                        ui.close_menu();
                    }
                    if ui.selectable_label(self.settings.italian, "Italiano").clicked() {
                        self.set_language(true);
                        ui.close_menu();
                    }
                });
            });
            ui.menu_button(t("menu.insert"), |ui| {
                if ui.button(t("insert.position")).clicked() {
                    let c = self.view_center();
                    self.add_item(LibItem::Org(0), c);
                    ui.close_menu();
                }
                let single_org = self.sel.len() == 1 && self.d().node(self.sel[0]).map(|n| n.org.is_some()).unwrap_or(false);
                let sid = self.sel.first().copied().unwrap_or(0);
                if ui.add_enabled(single_org, egui::Button::new(sc(t("insert.subordinate"), "Tab"))).clicked() {
                    self.add_subordinate(sid);
                    ui.close_menu();
                }
                if ui.add_enabled(single_org, egui::Button::new(sc(t("insert.sibling"), "Enter"))).clicked() {
                    self.add_sibling(sid);
                    ui.close_menu();
                }
                if ui.add_enabled(single_org, egui::Button::new(t("insert.assistant"))).clicked() {
                    self.add_assistant(sid);
                    ui.close_menu();
                }
                if ui.add_enabled(single_org, egui::Button::new(t("insert.manager"))).clicked() {
                    self.add_manager_above(sid);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(t("insert.text")).clicked() {
                    let c = self.view_center();
                    self.add_item(LibItem::Shape(ShapeKind::Text), c);
                    ui.close_menu();
                }
                if ui.add_enabled(!self.sel.is_empty(), egui::Button::new(t("insert.image"))).clicked() {
                    if let Some(b) = App::pick_image_bytes() {
                        let id = self.project.add_image_bytes(&b);
                        self.push_undo("");
                        let sel = self.sel.clone();
                        for n in self.dm().nodes.iter_mut().filter(|n| sel.contains(&n.id)) {
                            n.photo = Some(id.clone());
                        }
                    }
                    ui.close_menu();
                }
                if ui.button(t("insert.freeform")).clicked() {
                    self.tool = Tool::Freeform;
                    self.free_pts.clear();
                    ui.close_menu();
                }
                if ui.add_enabled(self.sel.len() >= 2, egui::Button::new(t("insert.connect"))).clicked() {
                    self.connect_selected();
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button(t("insert.diagram"), |ui| {
                    let it = crate::i18n::is_italian();
                    for (label, kind) in [
                        (if it { "Organigramma vuoto" } else { "Blank org chart" }, DiagramKind::OrgChart),
                        (if it { "Diagramma di flusso vuoto" } else { "Blank flowchart" }, DiagramKind::Flowchart),
                        (if it { "Schema a blocchi vuoto" } else { "Blank block diagram" }, DiagramKind::Block),
                    ] {
                        if ui.button(label).clicked() {
                            let n = self.project.diagrams.len() + 1;
                            let mut d = Diagram::new(&format!("{} {}", if it { "Diagramma" } else { "Diagram" }, n), kind);
                            d.theme = "corporate".into();
                            self.add_diagram(d);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    for tpl in crate::samples::TEMPLATES.iter() {
                        if ui.button(crate::samples::template_name(tpl)).clicked() {
                            self.add_diagram(crate::samples::build(tpl.key));
                            ui.close_menu();
                        }
                    }
                });
            });
            ui.menu_button(t("menu.layout"), |ui| {
                if ui.button(sc(t("layout.apply"), "Ctrl+Shift+L")).clicked() {
                    self.apply_layout();
                    ui.close_menu();
                }
                let mut l = self.d().layout.clone();
                ui.horizontal(|ui| {
                    ui.label(t("layout.algorithm"));
                    crate::panels::layout_algo_combo(ui, &mut l.algo);
                });
                ui.horizontal(|ui| {
                    ui.label(t("layout.direction"));
                    crate::panels::layout_dir_combo(ui, &mut l.direction);
                });
                ui.checkbox(&mut l.auto, t("layout.auto"));
                if l != self.d().layout {
                    self.push_undo("layout-settings");
                    self.dm().layout = l;
                }
                ui.separator();
                ui.menu_button(t("layout.align"), |ui| self.align_menu(ui));
                if ui.button(t("layout.snap_all")).clicked() {
                    self.push_undo("");
                    crate::layout::snap_all(self.dm());
                    ui.close_menu();
                }
                if ui.button(t("wiz.opt_sizes")).clicked() {
                    self.push_undo("");
                    crate::layout::equalize_levels(self.dm());
                    ui.close_menu();
                }
                if ui.button(t("layout.fit_containers")).clicked() {
                    self.push_undo("");
                    let m = crate::layout::container_members(self.d());
                    crate::layout::fit_containers(self.dm(), &m);
                    ui.close_menu();
                }
            });
            ui.menu_button(t("menu.format"), |ui| {
                ui.menu_button(t("format.apply_theme"), |ui| {
                    let has_orig = self.d().original_look.is_some();
                    if ui
                        .add_enabled(has_orig, egui::SelectableLabel::new(self.d().theme == crate::theme::ORIGINAL, t("theme.original")))
                        .on_disabled_hover_text(t("theme.original_none"))
                        .clicked()
                    {
                        self.apply_theme_ui(crate::theme::ORIGINAL);
                        ui.close_menu();
                    }
                    ui.separator();
                    for th in crate::theme::themes() {
                        if ui.selectable_label(self.d().theme == th.key, crate::theme::theme_name(&th)).clicked() {
                            self.apply_theme_ui(th.key);
                            ui.close_menu();
                        }
                    }
                });
                if ui.button(t("format.color_departments")).clicked() {
                    self.apply_theme_ui("departments");
                    ui.close_menu();
                }
                ui.separator();
                if ui.add_enabled(!self.sel.is_empty(), egui::Button::new(t("format.save_style"))).clicked() {
                    self.dialog = Dialog::NameStyle(String::new());
                    ui.close_menu();
                }
                ui.menu_button(t("format.styles"), |ui| {
                    if self.settings.style_templates.is_empty() {
                        ui.label(RichText::new("—").weak());
                    }
                    for (name, st) in self.settings.style_templates.clone() {
                        if ui.add_enabled(!self.sel.is_empty(), egui::Button::new(&name)).clicked() {
                            self.format_clip = Some(st);
                            self.paste_format();
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button(t("format.palette"), |ui| {
                    let fill = self.sel.first().and_then(|i| self.d().node(*i)).map(|n| n.style.fill);
                    if ui.add_enabled(fill.is_some(), egui::Button::new(if crate::i18n::is_italian() { "Aggiungi colore della selezione" } else { "Add selection colour" })).clicked() {
                        if let Some(c) = fill {
                            if !self.settings.palette.contains(&c) {
                                self.settings.palette.push(c);
                                self.settings.save();
                            }
                        }
                        ui.close_menu();
                    }
                    if ui.button(if crate::i18n::is_italian() { "Svuota tavolozza personale" } else { "Clear custom palette" }).clicked() {
                        self.settings.palette.clear();
                        self.settings.save();
                        ui.close_menu();
                    }
                });
            });
            ui.menu_button(t("menu.tools"), |ui| {
                for (tool, k, key) in [(Tool::Select, "misc.tool_select", "V"), (Tool::Connect, "misc.tool_connect", "C"), (Tool::Pan, "misc.tool_pan", "H")] {
                    if ui.selectable_label(self.tool == tool, sc(t(k), key)).clicked() {
                        self.tool = tool;
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button(t("tools.validate")).clicked() {
                    let issues = crate::layout::validate(self.d());
                    let msg = if issues.is_empty() {
                        (if crate::i18n::is_italian() { "Nessun problema trovato." } else { "No problems found." }).to_string()
                    } else {
                        issues.join("\n")
                    };
                    self.message(t("tools.validate"), msg);
                    ui.close_menu();
                }
                if ui.button(t("tools.statistics")).clicked() {
                    let msg = self.statistics();
                    self.message(t("tools.statistics"), msg);
                    ui.close_menu();
                }
                if ui.button(t("tools.ocr")).clicked() {
                    let msg = crate::ocr::describe(&self.settings.ocr());
                    self.message(t("tools.ocr"), msg);
                    ui.close_menu();
                }
                if ui.add_enabled(!self.sel.is_empty(), egui::Button::new(t("tools.save_shape"))).clicked() {
                    self.dialog = Dialog::NameShape(String::new());
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(t("tools.settings")).clicked() {
                    self.dialog = Dialog::Settings;
                    ui.close_menu();
                }
            });
            ui.menu_button(t("menu.help"), |ui| {
                if ui.button(t("help.guide")).clicked() {
                    self.open_guide();
                    ui.close_menu();
                }
                if ui.button(t("help.shortcuts")).clicked() {
                    self.dialog = Dialog::Shortcuts;
                    ui.close_menu();
                }
                if ui.button(t("upd.check_now")).clicked() {
                    self.dialog = self.check_updates(true);
                    ui.close_menu();
                }
                if ui.button(t("help.about")).clicked() {
                    self.dialog = Dialog::About;
                    ui.close_menu();
                }
            });
        });
    }

    /// The red update button: only there when a newer release is on GitHub
    /// (or being downloaded / ready to install); hidden otherwise.
    fn update_button(&mut self, ui: &mut egui::Ui) {
        use crate::update::UpdateState as U;
        let state = self.online.lock().map(|s| s.clone()).unwrap_or(U::NotChecked);
        let it = crate::i18n::is_italian();
        if let U::Available(r) = &state {
            if r.release.map(|n| n.to_string()) == Some(self.settings.update_skip.clone()) {
                return; // the person chose to skip this release
            }
        }
        let label = match &state {
            U::Available(r) => match r.release {
                Some(n) => format!("{} (r{})", t("upd.available"), n),
                None => format!("{} ({})", t("upd.available"), r.version),
            },
            U::Downloading { done, total, .. } => {
                let pct = if *total > 0 { (*done as f64 / *total as f64 * 100.0).min(100.0) } else { 0.0 };
                format!("{} {:.0}%", if it { "Download" } else { "Downloading" }, pct)
            }
            U::Downloaded { .. } => t("upd.install_restart").to_string(),
            U::DownloadFailed { .. } => t("upd.retry").to_string(),
            _ => return,
        };
        self.hud.update_button = true;
        let red = Color32::from_rgb(214, 48, 49);
        let red_hover = Color32::from_rgb(235, 64, 64);
        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.fonts(|f| f.layout_no_wrap(label.clone(), egui::FontId::proportional(13.5), Color32::WHITE).size().x) + 40.0, 24.0), egui::Sense::click());
        let p = ui.painter();
        p.rect_filled(r, 4.0, if resp.hovered() { red_hover } else { red });
        // download arrow, drawn
        let a = egui::pos2(r.left() + 15.0, r.center().y);
        let s = egui::Stroke::new(1.8, Color32::WHITE);
        p.line_segment([a + egui::vec2(0.0, -6.0), a + egui::vec2(0.0, 4.0)], s);
        p.line_segment([a + egui::vec2(-4.0, 0.0), a + egui::vec2(0.0, 4.5)], s);
        p.line_segment([a + egui::vec2(4.0, 0.0), a + egui::vec2(0.0, 4.5)], s);
        p.line_segment([a + egui::vec2(-6.0, 7.0), a + egui::vec2(6.0, 7.0)], s);
        p.text(egui::pos2(r.left() + 28.0, r.center().y), egui::Align2::LEFT_CENTER, &label, egui::FontId::proportional(13.5), Color32::WHITE);
        if matches!(state, U::Downloading { .. }) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        if resp.on_hover_text(t("upd.button_tip")).clicked() {
            self.dialog = Dialog::Online;
        }
    }

    /// Look in the update folder now. Returns the dialog to show.
    pub fn check_updates(&mut self, manual: bool) -> Dialog {
        let it = crate::i18n::is_italian();
        // a newer installer in the local / network update folder wins
        let folder = crate::update::update_folder(&self.settings.update_folder);
        if let Some(f) = folder.as_deref().and_then(crate::update::scan) {
            return Dialog::Update(f);
        }
        // otherwise ask GitHub (in the background; the dialog shows the outcome)
        if self.settings.update_online {
            crate::update::spawn_check(self.settings.update_repo.clone(), self.online.clone(), self.measure_ctx.clone());
            return if manual { Dialog::Online } else { Dialog::None };
        }
        match folder {
            None if manual => Dialog::Message(t("upd.title").into(), t("upd.no_folder").into()),
            Some(folder) if manual => Dialog::Message(
                t("upd.title").into(),
                if it {
                    format!("Hai già la versione più recente ({}).\nCartella controllata: {}", crate::update::VERSION_LABEL, folder.display())
                } else {
                    format!("You have the latest version ({}).\nFolder checked: {}", crate::update::VERSION_LABEL, folder.display())
                },
            ),
            _ => Dialog::None,
        }
    }

    pub fn set_language(&mut self, italian: bool) {
        self.settings.italian = italian;
        crate::i18n::set_italian(italian);
        if self.mode == Mode::Normal {
            self.settings.save();
        }
    }

    /// Switch the interface look ("light", "dark" or "system") and remember it.
    pub fn set_ui_theme(&mut self, ctx: &egui::Context, choice: &str) {
        self.settings.ui_theme = choice.to_string();
        crate::fonts::apply_ui_theme(ctx, choice);
        if self.mode == Mode::Normal {
            self.settings.save();
        }
        let msg = match choice {
            "dark" => t("view.ui_dark"),
            "light" => t("view.ui_light"),
            _ => t("view.ui_system"),
        };
        self.set_status(format!("{}: {}", t("view.appearance"), msg));
    }

    /// The start-up sample follows the interface: dark diagram theme with the
    /// dark interface, its own themes with the light one. Stops as soon as the
    /// person edits it or opens something else, so their work is never restyled.
    fn match_welcome_look(&mut self, ctx: &egui::Context) {
        let Some((shown_dark, originals)) = self.welcome_look.clone() else { return };
        let same = self.path.is_none()
            && !self.dirty
            && self.undo.is_empty()
            && self.project.diagrams.len() == originals.len()
            && self.project.diagrams.iter().zip(&originals).all(|(d, o)| d.id == o.id);
        if !same {
            self.welcome_look = None;
            return;
        }
        let dark = ctx.style().visuals.dark_mode;
        if dark == shown_dark {
            return;
        }
        for (d, o) in self.project.diagrams.iter_mut().zip(&originals) {
            *d = o.clone();
            if dark {
                crate::theme::apply_theme(d, "dark");
            }
        }
        self.welcome_look = Some((dark, originals));
    }

    /// Ctrl+Shift+D: flip between light and dark whatever is showing now.
    pub fn toggle_ui_theme(&mut self, ctx: &egui::Context) {
        let next = if ctx.style().visuals.dark_mode { "light" } else { "dark" };
        self.set_ui_theme(ctx, next);
    }

    fn open_guide(&mut self) {
        let candidates = [
            std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("USER_GUIDE.md"))),
            Some(std::path::PathBuf::from("USER_GUIDE.md")),
        ];
        for c in candidates.into_iter().flatten() {
            if c.exists() && crate::util::shell_open(&c, "open") {
                return;
            }
        }
        self.dialog = Dialog::Shortcuts;
    }

    pub fn statistics(&self) -> String {
        let d = self.d();
        let org: Vec<&Node> = d.nodes.iter().filter(|n| n.org.is_some()).collect();
        let vacant = org.iter().filter(|n| n.org.as_ref().unwrap().status == PositionStatus::Vacant).count();
        let temp = org.iter().filter(|n| n.org.as_ref().unwrap().status == PositionStatus::Temporary).count();
        let levels = crate::theme::levels(d).values().copied().max().map(|m| m + 1).unwrap_or(0);
        let mut depts: std::collections::BTreeMap<String, usize> = Default::default();
        for n in &org {
            let k = n.org.as_ref().unwrap().department.clone();
            *depts.entry(if k.is_empty() { "—".into() } else { k }).or_default() += 1;
        }
        let it = crate::i18n::is_italian();
        let mut s = format!(
            "{}: {}\n{}: {}\n{}: {}\n{}: {} / {}: {}\n{}: {}\n\n",
            if it { "Oggetti" } else { "Objects" },
            d.nodes.len(),
            if it { "Connettori" } else { "Connectors" },
            d.edges.len(),
            if it { "Posizioni" } else { "Positions" },
            org.len(),
            if it { "Vacanti" } else { "Vacant" },
            vacant,
            if it { "Temporanee" } else { "Temporary" },
            temp,
            if it { "Livelli gerarchici" } else { "Hierarchy levels" },
            levels
        );
        for (k, v) in depts {
            s.push_str(&format!("  {}: {}\n", k, v));
        }
        s
    }

    fn import_csv_tab(&mut self, p: &std::path::Path) {
        match std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|s| {
            let style = self.themed_style(&Node { shape: ShapeKind::OrgCard, org: Some(OrgData::default()), ..Default::default() }, 1);
            crate::interop::import_csv(&s, &style)
        }) {
            Ok(mut d) => {
                crate::theme::apply_theme(&mut d, "corporate");
                d.name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(d.name);
                let n = d.nodes.len();
                self.add_diagram(d);
                self.set_status(format!("CSV: {} {}", n, t("misc.objects")));
            }
            Err(e) => self.message(t("misc.error"), e),
        }
    }

    fn export_csv(&mut self) {
        let name = format!("{}.csv", sanitize(&self.d().name));
        if let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name(name).save_file() {
            match crate::interop::export_csv(self.d(), &p) {
                Ok(n) => self.set_status(format!("CSV: {} {}", n, t("misc.objects"))),
                Err(e) => self.message(t("misc.error"), e),
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        self.hud.toolbar = true;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let it = crate::i18n::is_italian();
            if ui.button("🗋").on_hover_text(t("file.new")).clicked() {
                self.request(PendingAction::New);
            }
            if ui.button("📂").on_hover_text(t("file.open")).clicked() {
                self.request(PendingAction::Open);
            }
            if ui.button("💾").on_hover_text(t("file.save")).clicked() {
                self.save(false);
            }
            ui.separator();
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("⟲")).on_hover_text(t("edit.undo")).clicked() {
                self.undo();
            }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("⟳")).on_hover_text(t("edit.redo")).clicked() {
                self.redo();
            }
            ui.separator();
            for (tool, label, k) in [(Tool::Select, "⬉", "misc.tool_select"), (Tool::Connect, "↗", "misc.tool_connect"), (Tool::Pan, "✋", "misc.tool_pan")] {
                if ui.selectable_label(self.tool == tool, label).on_hover_text(t(k)).clicked() {
                    self.tool = tool;
                }
            }
            // fit to window / actual size, right after the pan tool
            let (fr, fresp) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::click());
            paint_tool_button(ui, fr, fresp.hovered(), |p, r, col| {
                // four corner brackets around a small page
                let s = egui::Stroke::new(1.5, col);
                let k = 4.0;
                for (c, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
                    p.line_segment([c, c + egui::vec2(k * dx, 0.0)], s);
                    p.line_segment([c, c + egui::vec2(0.0, k * dy)], s);
                }
                p.rect_stroke(r.shrink(4.5), 1.0, egui::Stroke::new(1.2, col), egui::StrokeKind::Middle);
            });
            if fresp.on_hover_text(format!("{}  (Ctrl+0)", t("tb.fit"))).clicked() {
                self.fit_view();
            }
            let (ar, aresp) = ui.allocate_exact_size(egui::vec2(34.0, 24.0), egui::Sense::click());
            paint_tool_button(ui, ar, aresp.hovered(), |p, r, col| {
                p.text(r.center(), egui::Align2::CENTER_CENTER, "1:1", egui::FontId::proportional(12.5), col);
            });
            if aresp.on_hover_text(format!("{}  (Ctrl+1)", t("tb.actual"))).clicked() {
                let z = self.view_state().zoom;
                let c = self.canvas_rect.center();
                self.zoom_at(c, 1.0 / z);
            }
            ui.separator();
            if ui.button(format!("👤 {}", if it { "Posizione" } else { "Position" })).on_hover_text(t("insert.position")).clicked() {
                let c = self.view_center();
                self.add_item(LibItem::Org(0), c);
            }
            let single_org = self.sel.len() == 1 && self.d().node(self.sel[0]).map(|n| n.org.is_some()).unwrap_or(false);
            if ui.add_enabled(single_org, egui::Button::new(format!("➕ {}", if it { "Subordinato" } else { "Subordinate" }))).on_hover_text(t("insert.subordinate")).clicked() {
                let id = self.sel[0];
                self.add_subordinate(id);
            }
            ui.separator();
            let mut algo = self.d().layout.algo;
            crate::panels::layout_algo_combo(ui, &mut algo);
            if algo != self.d().layout.algo {
                self.push_undo("");
                self.dm().layout.algo = algo;
            }
            if ui.button(format!("⟳ {}", t("menu.layout"))).on_hover_text(t("layout.apply")).clicked() {
                self.apply_layout();
            }
            ui.separator();
            if ui.button("🖶").on_hover_text(t("file.print")).clicked() {
                self.dialog = Dialog::Export(ExportDialog::new(ExportKind::Print));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.selectable_label(self.settings.italian, "IT").on_hover_text("Italiano").clicked() {
                    self.set_language(true);
                }
                if ui.selectable_label(!self.settings.italian, "EN").on_hover_text("English").clicked() {
                    self.set_language(false);
                }
                ui.separator();
                // light / dark interface switch: a sun in dark mode, a moon in light mode
                let dark = ui.visuals().dark_mode;
                let (tr, tresp) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::click());
                paint_tool_button(ui, tr, tresp.hovered(), |p, r, col| {
                    let c = r.center();
                    if dark {
                        p.circle_filled(c, 3.6, col);
                        for i in 0..8 {
                            let a = std::f32::consts::TAU * i as f32 / 8.0;
                            let d = egui::vec2(a.cos(), a.sin());
                            p.line_segment([c + d * 5.6, c + d * 7.6], egui::Stroke::new(1.3, col));
                        }
                    } else {
                        p.circle_filled(c, 6.5, col);
                        let bg = ui.visuals().widgets.inactive.weak_bg_fill;
                        p.circle_filled(c + egui::vec2(3.2, -2.6), 5.6, if tresp.hovered() { ui.visuals().widgets.hovered.weak_bg_fill } else { bg });
                    }
                });
                let tip = if dark { t("view.ui_light") } else { t("view.ui_dark") };
                if tresp.on_hover_text(format!("{}: {}  (Ctrl+Shift+D)", t("view.appearance"), tip)).clicked() {
                    self.toggle_ui_theme(ui.ctx());
                }
                self.update_button(ui);
            });
        });
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        self.hud.tabs = true;
        let mut switch = None;
        let mut action: Option<(usize, u8)> = None;
        ui.horizontal(|ui| {
            for (i, d) in self.project.diagrams.iter().enumerate() {
                let sel = i == self.cur;
                let r = ui.selectable_label(sel, RichText::new(&d.name).strong());
                if r.clicked() {
                    switch = Some(i);
                }
                // close button on the tab marker
                let (xr, xresp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
                let hov = xresp.hovered();
                let vis = ui.visuals().clone();
                if hov {
                    ui.painter().rect_filled(xr, 3.0, Color32::from_rgb(210, 70, 60));
                }
                let col = if hov { Color32::WHITE } else if sel { vis.strong_text_color() } else { vis.weak_text_color() };
                let c = xr.center();
                let k = 3.6;
                ui.painter().line_segment([c + egui::vec2(-k, -k), c + egui::vec2(k, k)], egui::Stroke::new(1.4, col));
                ui.painter().line_segment([c + egui::vec2(-k, k), c + egui::vec2(k, -k)], egui::Stroke::new(1.4, col));
                if xresp.on_hover_text(t("misc.close_tab")).clicked() {
                    action = Some((i, 3));
                }
                ui.add_space(6.0);
                if r.double_clicked() {
                    action = Some((i, 0));
                }
                r.context_menu(|ui| {
                    if ui.button(t("misc.rename")).clicked() {
                        action = Some((i, 0));
                        ui.close_menu();
                    }
                    if ui.button(t("misc.duplicate_tab")).clicked() {
                        action = Some((i, 1));
                        ui.close_menu();
                    }
                    if ui.button(t("misc.delete_tab")).clicked() {
                        action = Some((i, 2));
                        ui.close_menu();
                    }
                });
            }
            ui.menu_button(" + ", |ui| {
                let it = crate::i18n::is_italian();
                for (label, kind) in [
                    (if it { "Organigramma vuoto" } else { "Blank org chart" }, DiagramKind::OrgChart),
                    (if it { "Diagramma di flusso vuoto" } else { "Blank flowchart" }, DiagramKind::Flowchart),
                    (if it { "Schema a blocchi vuoto" } else { "Blank block diagram" }, DiagramKind::Block),
                ] {
                    if ui.button(label).clicked() {
                        let n = self.project.diagrams.len() + 1;
                        let d = Diagram::new(&format!("{} {}", if it { "Diagramma" } else { "Diagram" }, n), kind);
                        self.add_diagram(d);
                        ui.close_menu();
                    }
                }
            });
        });
        if let Some(i) = switch {
            self.switch_to(i);
        }
        match action {
            Some((i, 0)) => self.dialog = Dialog::Rename(i, self.project.diagrams[i].name.clone()),
            Some((i, 1)) => {
                let mut d = self.project.diagrams[i].clone();
                d.name = format!("{} (2)", d.name);
                self.add_diagram(d);
            }
            Some((i, 2)) => self.close_diagram(i),
            Some((i, 3)) => {
                if self.project.diagrams[i].nodes.is_empty() {
                    self.close_diagram(i);
                } else {
                    self.dialog = Dialog::CloseDiagram(i);
                }
            }
            _ => {}
        }
    }

    /// Remove a diagram tab (undoable). The last tab becomes an empty diagram.
    pub fn close_diagram(&mut self, i: usize) {
        if i >= self.project.diagrams.len() {
            return;
        }
        self.push_undo("");
        if self.project.diagrams.len() > 1 {
            self.project.diagrams.remove(i);
        } else {
            let old = &self.project.diagrams[0];
            let mut d = Diagram::new(if crate::i18n::is_italian() { "Diagramma 1" } else { "Diagram 1" }, old.kind);
            d.id = old.id + 1000;
            self.project.diagrams[0] = d;
        }
        self.cur = self.cur.min(self.project.diagrams.len() - 1);
        self.sel.clear();
        self.sel_edges.clear();
        self.dirty = true;
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        self.hud.status = true;
        ui.horizontal(|ui| {
            let msg = if self.now - self.status_time < 8.0 && !self.status.is_empty() {
                self.status.clone()
            } else {
                match self.tool {
                    Tool::Freeform => t("misc.freeform_hint").to_string(),
                    Tool::Connect => t("misc.connect_hint").to_string(),
                    _ => {
                        if crate::i18n::is_italian() {
                            "Doppio clic per modificare il testo · Tab: subordinato · Invio: collega · trascina i pallini blu per collegare".to_string()
                        } else {
                            "Double-click to edit text · Tab: subordinate · Enter: colleague · drag the blue dots to connect".to_string()
                        }
                    }
                }
            };
            ui.label(RichText::new(msg).small());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let z = self.views.get(&self.d().id).map(|v| v.zoom).unwrap_or(1.0);
                ui.label(RichText::new(format!("{} {:.0}%", t("misc.zoom"), z * 100.0)).small());
                ui.separator();
                let d = self.d();
                ui.label(RichText::new(format!("{} {} · {} {}", d.nodes.len(), t("misc.objects"), d.edges.len(), t("misc.connectors"))).small());
                if !self.sel.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(format!("{} {}", self.sel.len(), t("prop.selection"))).small());
                }
                if self.dirty {
                    ui.separator();
                    ui.label(RichText::new(format!("● {}", t("misc.unsaved"))).small().color(Color32::from_rgb(200, 110, 20)));
                }
            });
        });
    }

    pub fn frame_update(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        self.now = ctx.input(|i| i.time);
        self.hud = Hud::default();
        self.match_welcome_look(ctx);
        // system fonts used by this diagram are read from disk on first use
        {
            let mut names: Vec<String> = Vec::new();
            for n in &self.d().nodes {
                if !names.contains(&n.style.font_family) {
                    names.push(n.style.font_family.clone());
                }
            }
            if crate::fonts::ensure_fonts(ctx, &names) {
                ctx.request_repaint();
            }
        }
        // result of the start-up look for updates
        if let Some(rx) = &self.update_rx {
            if let Ok(found) = rx.try_recv() {
                self.update_rx = None;
                if let Some(f) = found.filter(|f| f.release.to_string() != self.settings.update_skip) {
                    if matches!(self.dialog, Dialog::None) {
                        self.dialog = Dialog::Update(f);
                    }
                }
            }
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));
        // close handling
        if ctx.input(|i| i.viewport().close_requested()) && self.mode == Mode::Normal && !self.allow_close && self.dirty {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Dialog::ConfirmDiscard(PendingAction::Quit);
        }
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.shortcuts(ctx);
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            self.menu_bar(ui);
        });
        egui::TopBottomPanel::top("toolbar").frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(6, 4))).show(ctx, |ui| {
            self.toolbar(ui);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            self.status_bar(ui);
        });
        if self.wizard.is_some() {
            let mut w = self.wizard.take().unwrap();
            let done = egui::CentralPanel::default().show(ctx, |ui| w.ui(ui, self)).inner;
            match done {
                crate::wizard::WizardResult::Continue => self.wizard = Some(w),
                crate::wizard::WizardResult::Cancel => {}
                crate::wizard::WizardResult::Done(d) => {
                    self.add_diagram(*d);
                    self.fit_view();
                    self.set_status(t("misc.done"));
                }
            }
        } else {
            if self.settings.left_panel {
                egui::SidePanel::left("library").resizable(true).default_width(232.0).min_width(160.0).max_width(420.0).show(ctx, |ui| {
                    self.library_ui(ui);
                });
            }
            if self.settings.right_panel {
                egui::SidePanel::right("props").resizable(true).default_width(300.0).min_width(240.0).max_width(520.0).show(ctx, |ui| {
                    self.properties_ui(ui);
                });
            }
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(crate::fonts::ui_colors(ctx).workspace)).show(ctx, |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 3)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.tabs(ui);
                });
                self.canvas_ui(ui);
            });
        }
        self.dialogs(ctx);
        self.tick_autosave();
        if self.mode == Mode::Normal {
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_update(ctx);
        crate::selftest::after_frame(self, ctx);
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        crate::selftest::inject(self, raw);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(r) = &self.recovery {
            r.clean_exit();
        }
        if self.mode == Mode::Normal {
            self.settings.save();
        }
    }
}
