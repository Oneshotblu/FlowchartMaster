//! Dialog windows: export / print, project properties, version history,
//! settings, recovery, confirmations, about and shortcuts.

use crate::app::*;
use crate::export_pdf::{PdfOpts, PAGE_SIZES};
use crate::export_svg::{ExportCtx, SvgOpts};
use crate::i18n::t;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExportKind {
    Png,
    Jpg,
    Svg,
    Pdf,
    Pptx,
    Print,
}

pub struct ExportDialog {
    pub kind: ExportKind,
    pub page: usize,
    pub custom: (f32, f32),
    pub landscape: bool,
    pub fit: bool,
    pub scale: f32,
    pub margin: f32,
    pub dpi: f32,
    pub transparent: bool,
    pub all: bool,
    pub selection_only: bool,
}

impl ExportDialog {
    pub fn new(kind: ExportKind) -> Self {
        ExportDialog {
            kind,
            page: 0,
            custom: (500.0, 700.0),
            landscape: true,
            fit: true,
            scale: 100.0,
            margin: 10.0,
            dpi: 200.0,
            transparent: false,
            all: false,
            selection_only: false,
        }
    }
    pub fn pdf_opts(&self) -> PdfOpts {
        let page_mm = if self.page < PAGE_SIZES.len() { (PAGE_SIZES[self.page].1, PAGE_SIZES[self.page].2) } else { self.custom };
        PdfOpts { page_mm, landscape: self.landscape, fit: self.fit, scale: self.scale, margin_mm: self.margin }
    }
}

const SHORTCUTS: [(&str, &str, &str); 31] = [
    ("Ctrl+N", "New project", "Nuovo progetto"),
    ("Ctrl+O", "Open", "Apri"),
    ("Ctrl+S / Ctrl+Shift+S", "Save / Save as", "Salva / Salva con nome"),
    ("Ctrl+P", "Print", "Stampa"),
    ("Ctrl+E", "Export PDF", "Esporta PDF"),
    ("Ctrl+I", "Reconstruct from image", "Ricostruisci da immagine"),
    ("Ctrl+Z / Ctrl+Y", "Undo / Redo", "Annulla / Ripeti"),
    ("Ctrl+X / C / V", "Cut / Copy / Paste", "Taglia / Copia / Incolla"),
    ("Ctrl+D", "Duplicate", "Duplica"),
    ("Del", "Delete", "Elimina"),
    ("Ctrl+A", "Select all", "Seleziona tutto"),
    ("Ctrl/Shift+click", "Add to selection", "Aggiungi alla selezione"),
    ("Ctrl+G / Ctrl+Shift+G", "Group / Ungroup", "Raggruppa / Separa"),
    ("Ctrl+L", "Lock / unlock", "Blocca / sblocca"),
    ("Page Up / Page Down", "Forward / backward", "Avanti / indietro"),
    ("Shift+Page Up / Down", "Front / back", "Primo piano / in fondo"),
    ("F2 / double-click", "Edit text", "Modifica testo"),
    ("Tab", "Add subordinate", "Aggiungi subordinato"),
    ("Enter", "Add colleague", "Aggiungi collega"),
    ("Ctrl+Shift+L", "Automatic layout", "Layout automatico"),
    ("Arrows / Shift+arrows", "Nudge 1 px / 1 grid step", "Sposta di 1 px / 1 passo griglia"),
    ("Alt while dragging", "No snapping", "Senza aggancio"),
    ("Shift while resizing", "Keep proportions", "Mantieni proporzioni"),
    ("Wheel / pinch", "Zoom on the pointer", "Zoom sul puntatore"),
    ("Shift+wheel / Alt+wheel", "Scroll sideways / up-down", "Scorri orizzontale / verticale"),
    ("Middle drag / Space+drag", "Pan", "Sposta vista"),
    ("Ctrl+0 / Ctrl+1", "Fit / 100%", "Adatta / 100%"),
    ("V / C / H", "Select / Connect / Pan tool", "Strumento seleziona / collega / sposta"),
    ("Esc", "Clear selection / cancel tool", "Deseleziona / annulla strumento"),
    ("Right-click", "Context menu", "Menu contestuale"),
    ("Ctrl+Shift+D", "Light / dark interface", "Interfaccia chiara / scura"),
];

impl App {
    pub fn run_export(&mut self, dlg: &ExportDialog) {
        let only = if dlg.selection_only { self.selection_set() } else { None };
        let d = self.d().clone();
        let base = sanitize(&d.name);
        let (ext, filter) = match dlg.kind {
            ExportKind::Png => ("png", "PNG"),
            ExportKind::Jpg => ("jpg", "JPEG"),
            ExportKind::Svg => ("svg", "SVG"),
            ExportKind::Pdf => ("pdf", "PDF"),
            ExportKind::Pptx => ("pptx", "PowerPoint"),
            ExportKind::Print => ("pdf", "PDF"),
        };
        let path = if dlg.kind == ExportKind::Print {
            std::env::temp_dir().join(format!("organigram_print_{}.pdf", std::process::id()))
        } else {
            match rfd::FileDialog::new().add_filter(filter, &[ext]).set_file_name(format!("{}.{}", base, ext)).save_file() {
                Some(p) => p,
                None => return,
            }
        };
        let measure = self.measure_ctx.clone();
        let m = crate::render::EguiMeasure { ctx: &measure };
        let labels = labels();
        let cx = ExportCtx { project: &self.project, measure: &m, labels: &labels };
        let diagrams: Vec<&Diagram> = if dlg.all { self.project.diagrams.iter().collect() } else { vec![self.d()] };
        let res: Result<String, String> = match dlg.kind {
            ExportKind::Png => crate::export_svg::export_png(&d, &cx, &path, dlg.dpi, dlg.transparent, only.as_ref()).map(|_| path.display().to_string()),
            ExportKind::Jpg => crate::export_svg::export_jpg(&d, &cx, &path, dlg.dpi, only.as_ref()).map(|_| path.display().to_string()),
            ExportKind::Svg => {
                let svg = crate::export_svg::to_svg(&d, &cx, &SvgOpts { background: !dlg.transparent, embed_data: true, only: only.as_ref(), view: None });
                std::fs::write(&path, svg).map(|_| path.display().to_string()).map_err(|e| e.to_string())
            }
            ExportKind::Pdf | ExportKind::Print => crate::export_pdf::export_pdf(&diagrams, &cx, &dlg.pdf_opts(), &path).map(|n| format!("{} ({} {})", path.display(), n, t("exp.pages"))),
            ExportKind::Pptx => crate::interop::export_pptx(&diagrams, &labels, &path).map(|_| path.display().to_string()),
        };
        match res {
            Ok(s) => {
                if dlg.kind == ExportKind::Print {
                    if !crate::util::shell_open(&path, "print") {
                        crate::util::shell_open(&path, "open");
                    }
                }
                self.set_status(format!("{}: {}", t("misc.done"), s));
            }
            Err(e) => self.message(t("misc.error"), e),
        }
    }

    pub fn app_icon_texture(&self, ctx: &egui::Context) -> egui::TextureHandle {
        let id = egui::Id::new("app-icon-tex");
        if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
            return t;
        }
        let (rgba, s) = crate::update::icon_rgba(96);
        let tex = ctx.load_texture("app-icon", egui::ColorImage::from_rgba_unmultiplied([s as usize, s as usize], &rgba), Default::default());
        ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        self.measure_ctx = ctx.clone();
        let dialog = std::mem::replace(&mut self.dialog, Dialog::None);
        let mut keep = true;
        let center = egui::Align2::CENTER_CENTER;
        self.dialog = match dialog {
            Dialog::None => Dialog::None,
            Dialog::Export(mut dlg) => {
                let mut run = false;
                let mut cancel = false;
                let title = match dlg.kind {
                    ExportKind::Print => t("file.print"),
                    _ => t("exp.title"),
                };
                egui::Window::new(title).anchor(center, [0.0, 0.0]).collapsible(false).resizable(false).open(&mut keep).show(ctx, |ui| {
                    if dlg.kind != ExportKind::Print {
                        ui.horizontal(|ui| {
                            for (k, l) in [(ExportKind::Png, "PNG"), (ExportKind::Jpg, "JPG"), (ExportKind::Svg, "SVG"), (ExportKind::Pdf, "PDF"), (ExportKind::Pptx, "PPTX")] {
                                ui.selectable_value(&mut dlg.kind, k, l);
                            }
                        });
                        ui.separator();
                    }
                    match dlg.kind {
                        ExportKind::Png | ExportKind::Jpg => {
                            ui.horizontal(|ui| {
                                ui.label(t("exp.dpi"));
                                for v in [96.0, 150.0, 200.0, 300.0, 600.0] {
                                    ui.selectable_value(&mut dlg.dpi, v, format!("{}", v));
                                }
                            });
                            if dlg.kind == ExportKind::Png {
                                ui.checkbox(&mut dlg.transparent, t("exp.transparent"));
                            }
                            ui.add_enabled(!self.sel.is_empty(), egui::Checkbox::new(&mut dlg.selection_only, t("exp.selection_only")));
                        }
                        ExportKind::Svg => {
                            ui.label(RichText::new(if crate::i18n::is_italian() { "SVG vettoriale con dati del progetto incorporati: si può reimportare e modificare." } else { "Vector SVG with the project data embedded: it can be re-imported and edited." }).small());
                            ui.checkbox(&mut dlg.transparent, t("exp.transparent"));
                            ui.add_enabled(!self.sel.is_empty(), egui::Checkbox::new(&mut dlg.selection_only, t("exp.selection_only")));
                        }
                        ExportKind::Pptx => {
                            ui.label(RichText::new(if crate::i18n::is_italian() { "Forme e connettori nativi di PowerPoint (16:9), una diapositiva per diagramma." } else { "Native PowerPoint shapes and connectors (16:9), one slide per diagram." }).small());
                            ui.checkbox(&mut dlg.all, t("exp.all_diagrams"));
                        }
                        ExportKind::Pdf | ExportKind::Print => {
                            egui::Grid::new("pdfgrid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                                ui.label(t("exp.page"));
                                ui.horizontal(|ui| {
                                    for (i, (name, _, _)) in PAGE_SIZES.iter().enumerate() {
                                        ui.selectable_value(&mut dlg.page, i, *name);
                                    }
                                    ui.selectable_value(&mut dlg.page, PAGE_SIZES.len(), t("exp.custom"));
                                });
                                ui.end_row();
                                if dlg.page == PAGE_SIZES.len() {
                                    ui.label("mm");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(&mut dlg.custom.0).range(50.0..=5000.0));
                                        ui.label("×");
                                        ui.add(egui::DragValue::new(&mut dlg.custom.1).range(50.0..=5000.0));
                                    });
                                    ui.end_row();
                                }
                                ui.label(t("exp.orientation"));
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut dlg.landscape, false, t("exp.portrait"));
                                    ui.selectable_value(&mut dlg.landscape, true, t("exp.landscape"));
                                });
                                ui.end_row();
                                ui.label(t("exp.margin"));
                                ui.add(egui::Slider::new(&mut dlg.margin, 0.0..=40.0));
                                ui.end_row();
                                ui.label("");
                                ui.vertical(|ui| {
                                    ui.radio_value(&mut dlg.fit, true, t("exp.fit"));
                                    ui.radio_value(&mut dlg.fit, false, t("exp.tiles"));
                                });
                                ui.end_row();
                                if !dlg.fit {
                                    ui.label(t("exp.scale"));
                                    ui.add(egui::Slider::new(&mut dlg.scale, 10.0..=400.0));
                                    ui.end_row();
                                }
                            });
                            ui.checkbox(&mut dlg.all, t("exp.all_diagrams"));
                            let pages: usize = if dlg.all {
                                self.project.diagrams.iter().map(|d| crate::export_pdf::page_count(d, &dlg.pdf_opts())).sum()
                            } else {
                                crate::export_pdf::page_count(self.d(), &dlg.pdf_opts())
                            };
                            ui.label(RichText::new(format!("→ {} {}", pages, t("exp.pages"))).strong());
                            ui.label(RichText::new(if crate::i18n::is_italian() { "PDF vettoriale: qualità di stampa a qualsiasi formato." } else { "Vector PDF: print quality at any size." }).small().weak());
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        let label = if dlg.kind == ExportKind::Print { t("exp.print") } else { t("exp.export") };
                        if ui.button(RichText::new(label).strong()).clicked() {
                            run = true;
                        }
                        if ui.button(t("misc.cancel")).clicked() {
                            cancel = true;
                        }
                    });
                });
                if cancel {
                    keep = false;
                }
                if run {
                    self.run_export(&dlg);
                    Dialog::None
                } else if keep {
                    Dialog::Export(dlg)
                } else {
                    Dialog::None
                }
            }
            Dialog::Props => {
                let mut meta = self.project.meta.clone();
                egui::Window::new(t("file.properties")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    egui::Grid::new("meta").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label(t("prop.name"));
                        ui.text_edit_singleline(&mut meta.name);
                        ui.end_row();
                        ui.label(t("misc.category"));
                        ui.text_edit_singleline(&mut meta.category);
                        ui.end_row();
                        ui.label(t("misc.author"));
                        ui.text_edit_singleline(&mut meta.author);
                        ui.end_row();
                        ui.label(t("misc.tags"));
                        ui.text_edit_singleline(&mut meta.tags);
                        ui.end_row();
                        ui.label(t("prop.description"));
                        ui.text_edit_multiline(&mut meta.description);
                        ui.end_row();
                        ui.label(t("misc.created"));
                        ui.label(&meta.created);
                        ui.end_row();
                        ui.label(t("misc.modified"));
                        ui.label(&meta.modified);
                        ui.end_row();
                    });
                    if let Some(p) = &self.path {
                        ui.label(RichText::new(p.display().to_string()).small().weak());
                    }
                });
                if meta != self.project.meta {
                    self.project.meta = meta;
                    self.mark_dirty();
                }
                if keep {
                    Dialog::Props
                } else {
                    Dialog::None
                }
            }
            Dialog::Versions(mut label) => {
                let mut restore = None;
                let mut delete = None;
                egui::Window::new(t("file.versions")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t("misc.version_label"));
                        ui.text_edit_singleline(&mut label);
                        if ui.button(t("misc.save_version")).clicked() {
                            let l = if label.trim().is_empty() { format!("v{}", self.project.history.len() + 1) } else { label.clone() };
                            self.save_version(&l);
                            label.clear();
                        }
                    });
                    ui.separator();
                    if self.project.history.is_empty() {
                        ui.label(t("misc.no_versions"));
                    }
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for (i, v) in self.project.history.iter().enumerate().rev() {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&v.label).strong());
                                ui.label(RichText::new(&v.timestamp).small());
                                ui.label(RichText::new(format!("{} {}", v.diagrams.iter().map(|d| d.nodes.len()).sum::<usize>(), t("misc.objects"))).small().weak());
                                if ui.button(t("misc.restore")).clicked() {
                                    restore = Some(i);
                                }
                                if ui.small_button("✖").clicked() {
                                    delete = Some(i);
                                }
                            });
                        }
                    });
                    ui.label(RichText::new(if crate::i18n::is_italian() { "Le versioni sono salvate dentro il file del progetto." } else { "Versions are stored inside the project file." }).small().weak());
                });
                if let Some(i) = restore {
                    self.push_undo("");
                    self.project.diagrams = self.project.history[i].diagrams.clone();
                    self.cur = 0;
                    self.views.clear();
                    self.clean_selection();
                }
                if let Some(i) = delete {
                    self.project.history.remove(i);
                    self.mark_dirty();
                }
                if keep {
                    Dialog::Versions(label)
                } else {
                    Dialog::None
                }
            }
            Dialog::Settings => {
                let mut s = self.settings.clone();
                let mut check_now = false;
                egui::Window::new(t("tools.settings")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    egui::Grid::new("settings").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label(t("view.language"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.italian, false, "English");
                            ui.selectable_value(&mut s.italian, true, "Italiano");
                        });
                        ui.end_row();
                        ui.label(t("misc.autosave_every"));
                        ui.add(egui::DragValue::new(&mut s.autosave_secs).range(10..=3600));
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut s.autosave_file, t("misc.autosave_file"));
                        ui.end_row();
                        ui.label(t("misc.history_size"));
                        ui.add(egui::DragValue::new(&mut s.undo_limit).range(10..=2000));
                        ui.end_row();
                        ui.label(t("misc.ocr_engine"));
                        egui::ComboBox::from_id_salt("ocre").selected_text(s.ocr_engine.clone()).show_ui(ui, |ui| {
                            for e in ["auto", "windows", "tesseract", "none"] {
                                ui.selectable_value(&mut s.ocr_engine, e.to_string(), e);
                            }
                        });
                        ui.end_row();
                        ui.label(t("misc.ocr_lang"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.ocr_lang, "auto".to_string(), "Auto");
                            ui.selectable_value(&mut s.ocr_lang, "it".to_string(), "Italiano");
                            ui.selectable_value(&mut s.ocr_lang, "en".to_string(), "English");
                        });
                        ui.end_row();
                    });
                    ui.label(RichText::new(crate::ocr::describe(&s.ocr())).small().weak());
                    ui.separator();
                    // ---- interface look and colours
                    ui.label(RichText::new(t("view.appearance")).strong());
                    ui.horizontal(|ui| {
                        for (key, label) in [("light", t("view.ui_light")), ("dark", t("view.ui_dark")), ("system", t("view.ui_system"))] {
                            ui.selectable_value(&mut s.ui_theme, key.to_string(), label);
                        }
                    });
                    let editing_dark = ctx.style().visuals.dark_mode;
                    ui.label(RichText::new(if editing_dark { t("ui.custom_dark") } else { t("ui.custom_light") }).small().weak());
                    let base = crate::fonts::ui_colors(ctx);
                    let vis = ctx.style().visuals.clone();
                    let cu = if editing_dark { &mut s.ui_dark } else { &mut s.ui_light };
                    egui::Grid::new("uicolors").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
                        let mut row = |ui: &mut egui::Ui, label: &str, v: &mut Option<Rgba>, current: Color32| {
                            ui.label(label);
                            let mut col = v.map(|c| Color32::from_rgb(c[0], c[1], c[2])).unwrap_or(current);
                            if ui.color_edit_button_srgba(&mut col).changed() {
                                *v = Some([col.r(), col.g(), col.b(), 255]);
                            }
                            if v.is_some() {
                                if ui.small_button("↺").on_hover_text(t("ui.reset_one")).clicked() {
                                    *v = None;
                                }
                            } else {
                                ui.label("");
                            }
                            ui.end_row();
                        };
                        row(ui, t("ui.accent"), &mut cu.accent, vis.selection.bg_fill);
                        row(ui, t("ui.panels"), &mut cu.panel, vis.panel_fill);
                        row(ui, t("ui.windows"), &mut cu.window, vis.window_fill);
                        row(ui, t("ui.workspace"), &mut cu.workspace, base.workspace);
                        row(ui, t("ui.text"), &mut cu.text, vis.text_color());
                    });
                    if ui.add_enabled(!cu.is_empty(), egui::Button::new(t("ui.reset_all"))).clicked() {
                        *cu = Default::default();
                    }
                    ui.separator();
                    // ---- updates
                    ui.label(RichText::new(t("upd.title")).strong());
                    ui.horizontal(|ui| {
                        ui.label(t("upd.folder"));
                        ui.add(egui::TextEdit::singleline(&mut s.update_folder).desired_width(220.0).hint_text(t("upd.folder_hint")));
                        if ui.button("…").clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                s.update_folder = p.display().to_string();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut s.update_online, t("upd.online"));
                        ui.add(egui::TextEdit::singleline(&mut s.update_repo).desired_width(200.0).hint_text(crate::update::DEFAULT_REPO));
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut s.update_check, t("upd.at_start"));
                        if ui.button(t("upd.check_now")).clicked() {
                            check_now = true;
                        }
                    });
                    ui.label(RichText::new(format!("{} {}", t("upd.version"), crate::update::VERSION_LABEL)).small().weak());
                    ui.label(RichText::new(format!("{}: {}", if crate::i18n::is_italian() { "Cartella dati" } else { "Data folder" }, crate::util::data_dir().display())).small().weak());
                });
                if s.italian != self.settings.italian {
                    crate::i18n::set_italian(s.italian);
                }
                if s.ui_light != self.settings.ui_light || s.ui_dark != self.settings.ui_dark {
                    crate::fonts::apply_ui_colors(ctx, &s.ui_light, &s.ui_dark);
                }
                if s.ui_theme != self.settings.ui_theme {
                    crate::fonts::apply_ui_theme(ctx, &s.ui_theme);
                }
                let changed = serde_json::to_string(&s).ok() != serde_json::to_string(&self.settings).ok();
                self.settings = s;
                if changed && self.mode == Mode::Normal {
                    self.settings.save();
                }
                if check_now {
                    self.check_updates(true)
                } else if keep {
                    Dialog::Settings
                } else {
                    Dialog::None
                }
            }
            Dialog::About => {
                egui::Window::new(t("help.about")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let tex = self.app_icon_texture(ctx);
                        ui.image((tex.id(), egui::vec2(48.0, 48.0)));
                        ui.vertical(|ui| {
                            ui.heading(crate::update::APP_NAME);
                            ui.label(format!("{} {}", t("upd.version"), crate::update::VERSION_LABEL));
                        });
                    });
                    ui.label(if crate::i18n::is_italian() {
                        "Editor professionale di diagrammi di flusso, organigrammi e schemi a blocchi.\nIl lavoro resta sul tuo computer: nessun servizio cloud.\nRiconoscimento testo locale (OCR di Windows o Tesseract)."
                    } else {
                        "Professional flowchart, org chart and block diagram designer.\nYour work stays on your computer: no cloud services.\nLocal text recognition (Windows OCR or Tesseract)."
                    });
                    ui.separator();
                    // ---- update status disclaimer
                    use crate::update::UpdateState as U;
                    let state = self.online.lock().map(|s| s.clone()).unwrap_or(U::NotChecked);
                    let (status, col) = match &state {
                        U::NotChecked => (t("upd.st_not_checked").to_string(), Color32::GRAY),
                        U::Checking => (t("upd.checking").to_string(), Color32::GRAY),
                        U::UpToDate { checked, latest } => (
                            format!("{} ({} {}{})", t("upd.up_to_date"), t("upd.latest_online"), latest, if checked.is_empty() { String::new() } else { format!(", {} {}", t("upd.checked_at"), checked) }),
                            Color32::from_rgb(40, 150, 70),
                        ),
                        U::Failed { checked, reason } => (format!("{} – {} ({} {})", t("upd.failed"), reason, t("upd.checked_at"), checked), Color32::from_rgb(200, 110, 20)),
                        U::Available(r) | U::Downloading { remote: r, .. } | U::Downloaded { remote: r, .. } | U::DownloadFailed { remote: r, .. } => (
                            format!("{} {}{}", t("upd.st_outdated"), r.version, r.release.map(|n| format!(" (release {})", n)).unwrap_or_default()),
                            Color32::from_rgb(214, 48, 49),
                        ),
                    };
                    ui.label(RichText::new(t("upd.status")).strong());
                    ui.label(RichText::new(status).color(col));
                    let mut open_updates = false;
                    ui.horizontal(|ui| {
                        if ui.small_button(t("upd.check_now")).clicked() {
                            open_updates = true;
                        }
                        ui.hyperlink_to(format!("github.com/{}", self.settings.update_repo), format!("https://github.com/{}/releases", self.settings.update_repo));
                    });
                    ui.label(RichText::new(t("upd.disclaimer")).small().weak());
                    ui.separator();
                    ui.label(RichText::new("Rust · egui · resvg · image · zip · flate2 · ureq (MIT/Apache-2.0)").small().weak());
                    if open_updates {
                        crate::update::spawn_check(self.settings.update_repo.clone(), self.online.clone(), ctx.clone());
                    }
                });
                if keep {
                    Dialog::About
                } else {
                    Dialog::None
                }
            }
            Dialog::Shortcuts => {
                egui::Window::new(t("help.shortcuts")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                        egui::Grid::new("sc").striped(true).num_columns(2).show(ui, |ui| {
                            for (k, en, it) in SHORTCUTS {
                                ui.label(RichText::new(k).monospace());
                                ui.label(if crate::i18n::is_italian() { it } else { en });
                                ui.end_row();
                            }
                        });
                    });
                });
                if keep {
                    Dialog::Shortcuts
                } else {
                    Dialog::None
                }
            }
            Dialog::Recovery(list) => {
                let mut choice = None;
                egui::Window::new(t("misc.recover_title")).anchor(center, [0.0, 0.0]).collapsible(false).resizable(false).show(ctx, |ui| {
                    ui.label(t("misc.recover_text"));
                    for p in &list {
                        ui.label(RichText::new(format!("{} – {} {}", p.meta.name, p.diagrams.iter().map(|d| d.nodes.len()).sum::<usize>(), t("misc.objects"))).strong());
                    }
                    ui.horizontal(|ui| {
                        if ui.button(t("misc.recover")).clicked() {
                            choice = Some(true);
                        }
                        if ui.button(t("misc.discard")).clicked() {
                            choice = Some(false);
                        }
                    });
                });
                match choice {
                    Some(yes) => {
                        if yes {
                            // every recovered document comes back as its own tab, modified
                            for p in list {
                                self.open_doc(p, None, true);
                            }
                        }
                        if let Some(r) = self.recovery.as_mut() {
                            r.drop_old();
                        }
                        Dialog::None
                    }
                    None => Dialog::Recovery(list),
                }
            }
            Dialog::ConfirmDiscard(a) => {
                let mut choice = None;
                let name = self.doc_name(self.active);
                egui::Window::new(t("misc.confirm_close")).anchor(center, [0.0, 0.0]).collapsible(false).resizable(false).show(ctx, |ui| {
                    ui.label(format!("{} – {}", name, t("misc.unsaved")));
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(t("file.save")).strong()).clicked() {
                            choice = Some(0);
                        }
                        if ui.button(t("misc.discard")).clicked() {
                            choice = Some(1);
                        }
                        if ui.button(t("misc.cancel")).clicked() {
                            choice = Some(2);
                        }
                    });
                });
                match choice {
                    Some(0) => {
                        if self.save(false) {
                            self.after_confirm(a);
                        } else {
                            self.quit_skip.clear();
                        }
                        self.take_dialog()
                    }
                    Some(1) => {
                        // leaving the program: remember this one is given up, it stays open until the end
                        if matches!(a, PendingAction::Quit) {
                            self.quit_skip.push(self.docs[self.active].uid);
                        } else {
                            self.dirty = false;
                        }
                        self.after_confirm(a);
                        self.take_dialog()
                    }
                    Some(_) => {
                        self.quit_skip.clear();
                        Dialog::None
                    }
                    None => Dialog::ConfirmDiscard(a),
                }
            }
            Dialog::CloseDiagram(i) => {
                let mut choice = 0u8;
                let name = self.project.diagrams.get(i).map(|d| d.name.clone()).unwrap_or_default();
                egui::Window::new(t("misc.close_tab")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    ui.label(format!("{} «{}»?", t("misc.close_tab_q"), name));
                    ui.label(RichText::new(t("misc.close_tab_undo")).small().weak());
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(t("misc.close_tab")).strong()).clicked() {
                            choice = 1;
                        }
                        if ui.button(t("misc.cancel")).clicked() {
                            choice = 2;
                        }
                    });
                });
                match choice {
                    1 => {
                        self.close_diagram(i);
                        Dialog::None
                    }
                    2 => Dialog::None,
                    _ if keep => Dialog::CloseDiagram(i),
                    _ => Dialog::None,
                }
            }
            Dialog::Online => {
                use crate::update::UpdateState as U;
                let it = crate::i18n::is_italian();
                let state = self.online.lock().map(|s| s.clone()).unwrap_or(U::NotChecked);
                let mut action = 0u8; // 1 download, 2 install, 3 close, 4 check again, 5 skip
                egui::Window::new(t("upd.title")).anchor(center, [0.0, 0.0]).collapsible(false).resizable(false).open(&mut keep).show(ctx, |ui| {
                    ui.set_min_width(420.0);
                    ui.label(format!("{} {}", t("upd.version"), crate::update::VERSION_LABEL));
                    ui.add_space(4.0);
                    let remote = match &state {
                        U::Available(r) | U::Downloading { remote: r, .. } | U::Downloaded { remote: r, .. } | U::DownloadFailed { remote: r, .. } => Some(r.clone()),
                        _ => None,
                    };
                    match &state {
                        U::NotChecked | U::Checking => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(t("upd.checking"));
                            });
                            ctx.request_repaint_after(std::time::Duration::from_millis(250));
                        }
                        U::UpToDate { checked, latest } => {
                            ui.label(RichText::new(t("upd.up_to_date")).strong().color(Color32::from_rgb(40, 150, 70)));
                            ui.label(RichText::new(format!("{} {} · {} {}", t("upd.latest_online"), latest, t("upd.checked_at"), checked)).small().weak());
                        }
                        U::Failed { checked, reason } => {
                            ui.label(RichText::new(t("upd.failed")).strong().color(Color32::from_rgb(200, 110, 20)));
                            ui.label(RichText::new(format!("{} ({} {})", reason, t("upd.checked_at"), checked)).small().weak());
                        }
                        _ => {}
                    }
                    if let Some(r) = &remote {
                        let rel = r.release.map(|n| format!(" (release {})", n)).unwrap_or_default();
                        ui.label(RichText::new(format!("{} {}{}", if it { "Nuova versione disponibile:" } else { "New version available:" }, r.version, rel)).strong().color(Color32::from_rgb(214, 48, 49)));
                        ui.label(RichText::new(format!("{} · {:.1} MB", r.file_name, r.size as f64 / 1_048_576.0)).small().weak());
                        if !r.notes.trim().is_empty() {
                            egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                                ui.label(RichText::new(&r.notes).small());
                            });
                        }
                        if !r.page_url.is_empty() {
                            ui.hyperlink_to(t("upd.open_page"), &r.page_url);
                        }
                    }
                    match &state {
                        U::Downloading { done, total, .. } => {
                            let f = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
                            ui.add(egui::ProgressBar::new(f).show_percentage());
                            ctx.request_repaint_after(std::time::Duration::from_millis(150));
                        }
                        U::DownloadFailed { reason, .. } => {
                            ui.colored_label(Color32::from_rgb(200, 50, 30), format!("{} {}", t("upd.download_failed"), reason));
                        }
                        U::Downloaded { .. } => {
                            ui.label(t("upd.ready"));
                            if self.any_dirty() {
                                ui.label(RichText::new(t("upd.save_first")).small());
                            }
                        }
                        _ => {}
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let red = Color32::from_rgb(214, 48, 49);
                        match &state {
                            U::Available(_) | U::DownloadFailed { .. } => {
                                if ui.add(egui::Button::new(RichText::new(t("upd.download")).strong().color(Color32::WHITE)).fill(red)).clicked() {
                                    action = 1;
                                }
                                if ui.button(t("upd.skip")).clicked() {
                                    action = 5;
                                }
                            }
                            U::Downloaded { .. } => {
                                if ui.add(egui::Button::new(RichText::new(t("upd.install_restart")).strong().color(Color32::WHITE)).fill(red)).clicked() {
                                    action = 2;
                                }
                            }
                            U::UpToDate { .. } | U::Failed { .. } => {
                                if ui.button(t("upd.check_now")).clicked() {
                                    action = 4;
                                }
                            }
                            _ => {}
                        }
                        if ui.button(if matches!(state, U::Downloading { .. }) { t("upd.background") } else { t("upd.later") }).clicked() {
                            action = 3;
                        }
                    });
                });
                match (action, state) {
                    (1, U::Available(r)) | (1, U::DownloadFailed { remote: r, .. }) => {
                        crate::update::spawn_download(r, self.online.clone(), ctx.clone());
                        Dialog::Online
                    }
                    (2, U::Downloaded { path, .. }) => match crate::update::run_downloaded(&path) {
                        // leaving goes through the usual question for every modified document
                        Ok(()) => {
                            self.request(PendingAction::Quit);
                            self.take_dialog()
                        }
                        Err(e) => Dialog::Message(t("upd.title").into(), e),
                    },
                    (4, _) => {
                        crate::update::spawn_check(self.settings.update_repo.clone(), self.online.clone(), ctx.clone());
                        Dialog::Online
                    }
                    (5, U::Available(r)) | (5, U::DownloadFailed { remote: r, .. }) => {
                        // hide the red button until a newer release than this one appears
                        if let Some(n) = r.release {
                            self.settings.update_skip = n.to_string();
                            if self.mode == Mode::Normal {
                                self.settings.save();
                            }
                        }
                        if let Ok(mut s) = self.online.lock() {
                            *s = U::UpToDate { checked: String::new(), latest: format!("{} ({})", r.version, t("upd.skipped")) };
                        }
                        Dialog::None
                    }
                    (3, _) => Dialog::None,
                    _ if keep => Dialog::Online,
                    _ => Dialog::None,
                }
            }
            Dialog::Update(f) => {
                let it = crate::i18n::is_italian();
                let mut choice = 0u8;
                egui::Window::new(t("upd.title")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    ui.label(RichText::new(if it {
                        format!("È disponibile Flowchart Master {} (release {}).", f.version, f.release)
                    } else {
                        format!("Flowchart Master {} (release {}) is available.", f.version, f.release)
                    }).strong());
                    ui.label(format!("{} {}", t("upd.version"), crate::update::VERSION_LABEL));
                    ui.label(RichText::new(f.path.display().to_string()).small().weak());
                    if self.any_dirty() {
                        ui.label(RichText::new(t("upd.save_first")).small());
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(t("upd.install")).strong()).clicked() {
                            choice = 1;
                        }
                        if ui.button(t("upd.later")).clicked() {
                            choice = 2;
                        }
                        if ui.button(t("upd.skip")).clicked() {
                            choice = 3;
                        }
                    });
                });
                match choice {
                    1 => match crate::update::run_installer(&f) {
                        // leaving goes through the usual question for every modified document
                        Ok(()) => {
                            self.request(PendingAction::Quit);
                            self.take_dialog()
                        }
                        Err(e) => Dialog::Message(t("upd.title").into(), e),
                    },
                    2 => Dialog::None,
                    3 => {
                        self.settings.update_skip = f.release.to_string();
                        if self.mode == Mode::Normal {
                            self.settings.save();
                        }
                        Dialog::None
                    }
                    _ if keep => Dialog::Update(f),
                    _ => Dialog::None,
                }
            }
            Dialog::Message(title, text) => {
                let mut ok = false;
                egui::Window::new(&title).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                        ui.label(&text);
                    });
                    if ui.button(t("misc.ok")).clicked() {
                        ok = true;
                    }
                });
                if keep && !ok {
                    Dialog::Message(title, text)
                } else {
                    Dialog::None
                }
            }
            Dialog::Rename(i, mut name) => {
                let mut done = false;
                egui::Window::new(t("misc.rename")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    let r = ui.text_edit_singleline(&mut name);
                    r.request_focus();
                    if ui.button(t("misc.ok")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                        done = true;
                    }
                });
                if done {
                    if i < self.project.diagrams.len() && !name.trim().is_empty() {
                        self.push_undo("");
                        self.project.diagrams[i].name = name.trim().to_string();
                    }
                    Dialog::None
                } else if keep {
                    Dialog::Rename(i, name)
                } else {
                    Dialog::None
                }
            }
            Dialog::NameStyle(mut name) => {
                let mut done = false;
                egui::Window::new(t("format.save_style")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    ui.text_edit_singleline(&mut name).request_focus();
                    if ui.button(t("misc.ok")).clicked() {
                        done = true;
                    }
                });
                if done {
                    if let Some(st) = self.sel.first().and_then(|i| self.d().node(*i)).map(|n| n.style.clone()) {
                        let nm = if name.trim().is_empty() { format!("Style {}", self.settings.style_templates.len() + 1) } else { name.trim().to_string() };
                        self.settings.style_templates.retain(|(n, _)| n != &nm);
                        self.settings.style_templates.push((nm, st));
                        self.settings.save();
                    }
                    Dialog::None
                } else if keep {
                    Dialog::NameStyle(name)
                } else {
                    Dialog::None
                }
            }
            Dialog::NameShape(mut name) => {
                let mut done = false;
                egui::Window::new(t("tools.save_shape")).anchor(center, [0.0, 0.0]).collapsible(false).open(&mut keep).show(ctx, |ui| {
                    ui.text_edit_singleline(&mut name).request_focus();
                    if ui.button(t("misc.ok")).clicked() {
                        done = true;
                    }
                });
                if done {
                    let d = self.d();
                    let nodes: Vec<Node> = d.nodes.iter().filter(|n| self.sel.contains(&n.id)).cloned().collect();
                    let edges: Vec<Edge> = d.edges.iter().filter(|e| self.sel.contains(&e.from) && self.sel.contains(&e.to)).cloned().collect();
                    if !nodes.is_empty() {
                        let nm = if name.trim().is_empty() { format!("Shape {}", self.settings.custom_shapes.len() + 1) } else { name.trim().to_string() };
                        self.settings.custom_shapes.push(crate::settings::CustomShape { name: nm, nodes, edges });
                        self.settings.save();
                    }
                    Dialog::None
                } else if keep {
                    Dialog::NameShape(name)
                } else {
                    Dialog::None
                }
            }
        };
    }
}
