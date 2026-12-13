//! Image-to-diagram import wizard:
//! 1 import · 2 image processing · 3 recognition · 4-5 preview & correction ·
//! 6-7 generate an editable native diagram and optimise it.

use crate::app::App;
use crate::i18n::t;
use crate::model::*;
use crate::ocr::OcrConfig;
use crate::recog::{contains_pt, rect_area, RBlock, RConn, Recog};
use crate::vision::PreSettings;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, RichText, Sense, Stroke, TextureHandle};
use image::RgbImage;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

pub enum WizardResult {
    Continue,
    Cancel,
    Done(Box<Diagram>),
}

enum JobOut {
    Pre(Box<crate::vision::Processed>),
    Rec(Box<Recog>),
    Pdf(Result<Vec<RgbImage>, String>),
    Ocr(u32, String),
}

#[derive(Clone, Copy, PartialEq)]
enum WTool {
    Select,
    AddBlock,
    Connect,
}

pub struct Wizard {
    step: u8,
    name: String,
    original: Option<RgbImage>,
    pdf_pages: Vec<RgbImage>,
    pdf_page: usize,
    pre: PreSettings,
    edit_corners: bool,
    corners: [[f32; 2]; 4],
    processed: Option<RgbImage>,
    proc_log: Vec<String>,
    recog: Option<Recog>,
    tex_orig: Option<(TextureHandle, f32, f32)>,
    tex_proc: Option<(TextureHandle, f32, f32)>,
    orig_dirty: bool,
    proc_dirty: bool,
    rx: Option<mpsc::Receiver<JobOut>>,
    busy: bool,
    progress: Arc<Mutex<String>>,
    sel: Vec<u32>,
    sel_conn: Option<u32>,
    tool: WTool,
    drag_start: Option<Pos2>,
    move_drag: Option<(u32, Pos2, [f32; 4], bool)>,
    connect_from: Option<u32>,
    zoom: f32,
    pan: egui::Vec2,
    kind_choice: u8,
    keep_colors: bool,
    keep_positions: bool,
    opt_align: bool,
    opt_sizes: bool,
    opt_layout: bool,
    opt_theme: Option<String>,
    keep_reference: bool,
    ocr: OcrConfig,
    ocr_info: String,
    error: Option<String>,
    show_overlay: bool,
}

const C_BLOCK: Color32 = Color32::from_rgb(30, 110, 230);
const C_TEXT: Color32 = Color32::from_rgb(20, 160, 70);
const C_CONN: Color32 = Color32::from_rgb(240, 140, 0);
const C_UNC: Color32 = Color32::from_rgb(225, 40, 40);
const C_CONT: Color32 = Color32::from_rgb(140, 60, 200);

fn to_color_image(img: &RgbImage, max: u32) -> (egui::ColorImage, f32, f32) {
    let (w, h) = (img.width(), img.height());
    let scaled;
    let src = if w.max(h) > max {
        let k = max as f32 / w.max(h) as f32;
        scaled = image::imageops::resize(img, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle);
        &scaled
    } else {
        img
    };
    (egui::ColorImage::from_rgb([src.width() as usize, src.height() as usize], src.as_raw()), w as f32, h as f32)
}

impl Wizard {
    fn base(name: String, settings: &crate::settings::Settings) -> Wizard {
        let ocr = settings.ocr();
        Wizard {
            step: 1,
            name,
            original: None,
            pdf_pages: Vec::new(),
            pdf_page: 0,
            pre: PreSettings::default(),
            edit_corners: false,
            corners: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            processed: None,
            proc_log: Vec::new(),
            recog: None,
            tex_orig: None,
            tex_proc: None,
            orig_dirty: true,
            proc_dirty: true,
            rx: None,
            busy: false,
            progress: Arc::new(Mutex::new(String::new())),
            sel: Vec::new(),
            sel_conn: None,
            tool: WTool::Select,
            drag_start: None,
            move_drag: None,
            connect_from: None,
            zoom: 1.0,
            pan: vec2(0.0, 0.0),
            kind_choice: 0,
            keep_colors: true,
            keep_positions: true,
            opt_align: true,
            opt_sizes: false,
            opt_layout: false,
            opt_theme: None,
            keep_reference: true,
            ocr_info: crate::ocr::describe(&ocr),
            ocr,
            error: None,
            show_overlay: true,
        }
    }

    pub fn with_image(img: RgbImage, name: String, settings: &crate::settings::Settings) -> Wizard {
        let mut w = Wizard::base(name, settings);
        w.original = Some(img);
        w
    }

    pub fn with_path(p: &std::path::Path, settings: &crate::settings::Settings) -> Wizard {
        let mut w = Wizard::base(p.display().to_string(), settings);
        match image::open(p) {
            Ok(img) => w.original = Some(crate::ocr::flatten(&img)),
            Err(e) => w.error = Some(e.to_string()),
        }
        w
    }

    pub fn with_pdf(p: &std::path::Path, settings: &crate::settings::Settings) -> Wizard {
        let mut w = Wizard::base(p.display().to_string(), settings);
        let (tx, rx) = mpsc::channel();
        let path = p.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(JobOut::Pdf(crate::ocr::render_pdf(&path, 20, 2000)));
        });
        w.rx = Some(rx);
        w.busy = true;
        *w.progress.lock().unwrap() = "PDF…".into();
        w
    }

    /// Wizard already at the correction step (used for automated screenshots).
    pub fn prepared(p: &std::path::Path, settings: &crate::settings::Settings) -> Wizard {
        let mut w = Wizard::with_path(p, settings);
        if let Some(img) = w.original.clone() {
            let mut pre = w.pre.clone();
            pre.perspective = Some(w.corners);
            let pr = crate::vision::preprocess(&img, &pre);
            w.proc_log = pr.log.clone();
            let ocr = w.ocr.clone();
            w.recog = Some(crate::recog::recognize(&pr.img, Some(&ocr), &|_| {}));
            w.processed = Some(pr.img);
            w.step = 4;
            if let Some(first) = w.recog.as_ref().and_then(|r| r.blocks.iter().find(|b| b.uncertain).or(r.blocks.first())).map(|b| b.id) {
                w.sel = vec![first];
            }
        }
        w
    }

    /// Run the whole pipeline synchronously (used by the self-test).
    pub fn run_headless(img: &RgbImage, ocr: Option<&OcrConfig>) -> Recog {
        let pre = crate::vision::preprocess(img, &PreSettings { autocrop: false, deskew: false, ..Default::default() });
        crate::recog::recognize(&pre.img, ocr, &|_| {})
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(out) => {
                self.busy = false;
                self.rx = None;
                match out {
                    JobOut::Pre(p) => {
                        self.proc_log = p.log.clone();
                        self.processed = Some(p.img);
                        self.proc_dirty = true;
                        self.recog = None;
                    }
                    JobOut::Rec(r) => {
                        self.recog = Some(*r);
                        self.step = 4;
                        self.sel.clear();
                        self.sel_conn = None;
                    }
                    JobOut::Pdf(res) => match res {
                        Ok(pages) if !pages.is_empty() => {
                            self.original = Some(pages[0].clone());
                            self.pdf_pages = pages;
                            self.orig_dirty = true;
                        }
                        Ok(_) => self.error = Some("PDF has no pages".into()),
                        Err(e) => self.error = Some(e),
                    },
                    JobOut::Ocr(id, text) => {
                        if let Some(b) = self.recog.as_mut().and_then(|r| r.blocks.iter_mut().find(|b| b.id == id)) {
                            if !text.trim().is_empty() {
                                b.text = text;
                                b.uncertain = crate::recog::text_suspicious(&b.text);
                            }
                        }
                    }
                }
            }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(_) => {
                self.busy = false;
                self.rx = None;
            }
        }
    }

    fn start_processing(&mut self) {
        let Some(img) = self.original.clone() else { return };
        let mut pre = self.pre.clone();
        pre.perspective = Some(self.corners);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let p = crate::vision::preprocess(&img, &pre);
            let _ = tx.send(JobOut::Pre(Box::new(p)));
        });
        self.rx = Some(rx);
        self.busy = true;
        *self.progress.lock().unwrap() = t("wiz.working").into();
    }

    fn start_recognition(&mut self) {
        let Some(img) = self.processed.clone() else { return };
        let ocr = if self.ocr.engine == "none" { None } else { Some(self.ocr.clone()) };
        let (tx, rx) = mpsc::channel();
        let prog = self.progress.clone();
        std::thread::spawn(move || {
            let r = crate::recog::recognize(&img, ocr.as_ref(), &|s| *prog.lock().unwrap() = s);
            let _ = tx.send(JobOut::Rec(Box::new(r)));
        });
        self.rx = Some(rx);
        self.busy = true;
    }

    fn reocr_block(&mut self, id: u32) {
        let (Some(img), Some(rec)) = (self.processed.clone(), self.recog.as_ref()) else { return };
        let Some(b) = rec.block(id) else { return };
        let r = b.rect;
        let ocr = self.ocr.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let x0 = (r[0].max(0.0) as u32 + 2).min(img.width() - 1);
            let y0 = (r[1].max(0.0) as u32 + 2).min(img.height() - 1);
            let x1 = (r[2].max(0.0) as u32).saturating_sub(2).min(img.width());
            let y1 = (r[3].max(0.0) as u32).saturating_sub(2).min(img.height());
            let mut text = String::new();
            if x1 > x0 + 4 && y1 > y0 + 4 {
                let crop = image::imageops::crop_imm(&img, x0, y0, x1 - x0, y1 - y0).to_image();
                if let Some(lines) = crate::ocr::ocr_block(&crop, &ocr) {
                    text = lines.iter().map(|l| l.text.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
                }
            }
            let _ = tx.send(JobOut::Ocr(id, text));
        });
        self.rx = Some(rx);
        self.busy = true;
        *self.progress.lock().unwrap() = "OCR…".into();
    }

    fn textures(&mut self, ctx: &egui::Context) {
        if self.orig_dirty {
            if let Some(img) = &self.original {
                let (ci, w, h) = to_color_image(img, 2048);
                self.tex_orig = Some((ctx.load_texture("wiz-orig", ci, egui::TextureOptions::LINEAR), w, h));
            }
            self.orig_dirty = false;
        }
        if self.proc_dirty {
            if let Some(img) = &self.processed {
                let (ci, w, h) = to_color_image(img, 2048);
                self.tex_proc = Some((ctx.load_texture("wiz-proc", ci, egui::TextureOptions::LINEAR), w, h));
            }
            self.proc_dirty = false;
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, app: &mut App) -> WizardResult {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.textures(&ctx);
        let mut result = WizardResult::Continue;
        ui.horizontal(|ui| {
            ui.heading(t("wiz.title"));
            ui.label(RichText::new(&self.name).small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t("wiz.cancel")).clicked() {
                    result = WizardResult::Cancel;
                }
            });
        });
        ui.horizontal(|ui| {
            let reached = [true, self.original.is_some(), self.processed.is_some(), self.recog.is_some(), self.recog.is_some()];
            for (i, k) in ["wiz.step1", "wiz.step2", "wiz.step3", "wiz.step4", "wiz.step6"].iter().enumerate() {
                let step = [1u8, 2, 3, 4, 6][i];
                let cur = self.step == step || (self.step == 5 && step == 4) || (self.step == 7 && step == 6);
                let txt = RichText::new(t(k)).strong();
                if ui.add_enabled(reached[i] && !self.busy, egui::SelectableLabel::new(cur, txt)).clicked() {
                    self.step = step;
                }
                if i < 4 {
                    ui.label("›");
                }
            }
        });
        ui.separator();
        if let Some(e) = &self.error {
            ui.colored_label(C_UNC, format!("{}: {}", t("misc.error"), e));
        }
        if self.busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(self.progress.lock().unwrap().clone());
            });
        }
        match self.step {
            1 => self.step_import(ui),
            2 => self.step_process(ui),
            3 => self.step_recognize(ui),
            4 | 5 => self.step_correct(ui),
            _ => {
                if let Some(d) = self.step_generate(ui, app) {
                    result = WizardResult::Done(Box::new(d));
                }
            }
        }
        result
    }

    fn nav(&mut self, ui: &mut egui::Ui, back: Option<u8>, next: Option<(u8, bool)>) -> bool {
        let mut go = false;
        ui.horizontal(|ui| {
            if let Some(b) = back {
                if ui.add_enabled(!self.busy, egui::Button::new(t("wiz.back"))).clicked() {
                    self.step = b;
                }
            }
            if let Some((n, enabled)) = next {
                if ui.add_enabled(enabled && !self.busy, egui::Button::new(RichText::new(t("wiz.next")).strong())).clicked() {
                    self.step = n;
                    go = true;
                }
            }
        });
        go
    }

    fn step_import(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(t("wiz.choose")).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Images / PDF", &["png", "jpg", "jpeg", "pdf"]).pick_file() {
                    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let settings = crate::settings::Settings { ocr_engine: self.ocr.engine.clone(), ocr_lang: self.ocr.lang.clone(), ..Default::default() };
                    *self = if ext == "pdf" { Wizard::with_pdf(&p, &settings) } else { Wizard::with_path(&p, &settings) };
                }
            }
            if let Some(img) = &self.original {
                ui.label(format!("{} × {} px", img.width(), img.height()));
            }
        });
        if self.pdf_pages.len() > 1 {
            ui.horizontal(|ui| {
                ui.label(t("wiz.pdf_page"));
                let mut p = self.pdf_page + 1;
                if ui.add(egui::Slider::new(&mut p, 1..=self.pdf_pages.len())).changed() {
                    self.pdf_page = p - 1;
                    self.original = Some(self.pdf_pages[self.pdf_page].clone());
                    self.orig_dirty = true;
                    self.processed = None;
                    self.recog = None;
                }
            });
        }
        let go = self.nav(ui, None, Some((2, self.original.is_some())));
        if go && self.processed.is_none() {
            self.start_processing();
        }
        if let Some((tex, w, h)) = &self.tex_orig {
            let avail = ui.available_size();
            let k = (avail.x / w).min(avail.y / h).min(1.0);
            ui.image((tex.id(), vec2(w * k, h * k)));
        }
    }

    fn step_process(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.pre.autocrop, t("wiz.autocrop"));
            ui.checkbox(&mut self.pre.deskew, t("wiz.rotation"));
            ui.checkbox(&mut self.pre.contrast, t("wiz.contrast"));
            ui.checkbox(&mut self.pre.denoise, t("wiz.denoise"));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.pre.sharpen, t("wiz.sharpen"));
            ui.checkbox(&mut self.pre.background, t("wiz.background"));
            ui.checkbox(&mut self.pre.optimize_res, t("wiz.resolution"));
            ui.label(t("wiz.rotation_manual"));
            ui.add(egui::DragValue::new(&mut self.pre.extra_rotation).range(-180.0..=180.0).speed(0.1).suffix("°"));
            if ui.button("↺ 90°").clicked() {
                self.pre.extra_rotation = (self.pre.extra_rotation - 90.0 + 540.0) % 360.0 - 180.0;
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.edit_corners, t("wiz.perspective"));
            if self.edit_corners && ui.small_button("Reset").clicked() {
                self.corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            }
            if ui.add_enabled(!self.busy, egui::Button::new(RichText::new(t("wiz.process")).strong())).clicked() {
                self.start_processing();
            }
        });
        if !self.proc_log.is_empty() {
            ui.label(RichText::new(self.proc_log.join(" · ")).small().weak());
        }
        let go = self.nav(ui, Some(1), Some((3, self.processed.is_some())));
        let _ = go;
        let avail = ui.available_size();
        let half = vec2((avail.x - 12.0) * 0.5, avail.y);
        ui.horizontal(|ui| {
            if let Some((tex, w, h)) = &self.tex_orig {
                let k = (half.x / w).min(half.y / h);
                let (rect, resp) = ui.allocate_exact_size(vec2(w * k, h * k), Sense::click_and_drag());
                ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                if self.edit_corners {
                    let pts: Vec<Pos2> = self.corners.iter().map(|c| rect.min + vec2(c[0] * rect.width(), c[1] * rect.height())).collect();
                    let mut closed = pts.clone();
                    closed.push(pts[0]);
                    ui.painter().add(egui::Shape::line(closed, Stroke::new(2.0, C_CONN)));
                    for p in &pts {
                        ui.painter().circle(*p, 7.0, Color32::from_rgba_unmultiplied(255, 255, 255, 200), Stroke::new(2.0, C_CONN));
                    }
                    if resp.dragged() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            let i = (0..4).min_by(|a, b| (pts[*a] - p).length().partial_cmp(&(pts[*b] - p).length()).unwrap()).unwrap();
                            self.corners[i] = [((p.x - rect.min.x) / rect.width()).clamp(0.0, 1.0), ((p.y - rect.min.y) / rect.height()).clamp(0.0, 1.0)];
                        }
                    }
                }
            }
            if let Some((tex, w, h)) = &self.tex_proc {
                let k = (half.x / w).min(half.y / h);
                ui.image((tex.id(), vec2(w * k, h * k)));
            }
        });
    }

    fn step_recognize(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(format!("OCR: {}", self.ocr_info)).small());
        ui.horizontal(|ui| {
            ui.label(t("misc.ocr_engine"));
            for e in ["auto", "windows", "tesseract", "none"] {
                ui.selectable_value(&mut self.ocr.engine, e.to_string(), e);
            }
            ui.separator();
            ui.label(t("misc.ocr_lang"));
            ui.selectable_value(&mut self.ocr.lang, "auto".to_string(), "Auto");
            ui.selectable_value(&mut self.ocr.lang, "it".to_string(), "Italiano");
            ui.selectable_value(&mut self.ocr.lang, "en".to_string(), "English");
        });
        if self.ocr_info == "none" {
            ui.colored_label(C_UNC, t("wiz.no_ocr"));
        }
        ui.horizontal(|ui| {
            if ui.button(t("wiz.back")).clicked() {
                self.step = 2;
            }
            if ui.add_enabled(!self.busy && self.processed.is_some(), egui::Button::new(RichText::new(t("wiz.recognize")).strong())).clicked() {
                self.start_recognition();
            }
        });
        if let Some((tex, w, h)) = &self.tex_proc {
            let avail = ui.available_size();
            let k = (avail.x / w).min(avail.y / h).min(1.0);
            ui.image((tex.id(), vec2(w * k, h * k)));
        }
    }

    // ------------------------------------------------------------ correction
    fn view_transform(&self, rect: Rect, w: f32, h: f32) -> (f32, Pos2) {
        let fit = (rect.width() / w).min(rect.height() / h);
        let k = fit * self.zoom;
        let origin = rect.center() - vec2(w, h) * k * 0.5 + self.pan;
        (k, origin)
    }

    fn step_correct(&mut self, ui: &mut egui::Ui) {
        let Some(rec) = self.recog.as_ref() else { return };
        let unc = rec.uncertain_count();
        let summary = format!(
            "{}: {} {} · {} {} · {} {} · {} {}",
            t("wiz.summary"),
            rec.blocks.iter().filter(|b| !b.text_only).count(),
            t("wiz.legend_block").to_lowercase(),
            rec.blocks.iter().filter(|b| b.text_only).count() + rec.blocks.iter().filter(|b| !b.text.is_empty()).count(),
            t("wiz.legend_text").to_lowercase(),
            rec.conns.len(),
            t("wiz.legend_conn").to_lowercase(),
            unc,
            t("wiz.uncertain_count")
        );
        let engine = if rec.ocr_engine.is_empty() { "—".to_string() } else { rec.ocr_engine.clone() };
        ui.horizontal(|ui| {
            ui.label(RichText::new(summary).strong());
            ui.label(RichText::new(format!("OCR: {}", engine)).small().weak());
        });
        ui.horizontal(|ui| {
            for (c, k) in [(C_BLOCK, "wiz.legend_block"), (C_TEXT, "wiz.legend_text"), (C_CONN, "wiz.legend_conn"), (C_UNC, "wiz.legend_uncertain")] {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                ui.painter().rect(r, 2.0, c.gamma_multiply(0.3), Stroke::new(2.0, c), egui::StrokeKind::Middle);
                ui.label(t(k));
            }
            ui.checkbox(&mut self.show_overlay, if crate::i18n::is_italian() { "Mostra sovrapposizione" } else { "Show overlay" });
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tool, WTool::Select, t("wiz.tool_select"));
            ui.selectable_value(&mut self.tool, WTool::AddBlock, t("wiz.tool_add_block"));
            ui.selectable_value(&mut self.tool, WTool::Connect, t("wiz.tool_connect"));
            ui.separator();
            if ui.add_enabled(!self.sel.is_empty() || self.sel_conn.is_some(), egui::Button::new(t("wiz.delete"))).clicked() {
                self.delete_selected();
            }
            if ui.add_enabled(self.sel.len() >= 2, egui::Button::new(t("wiz.merge"))).clicked() {
                self.merge_selected();
            }
            if ui.add_enabled(self.sel.len() == 1, egui::Button::new(t("wiz.split"))).clicked() {
                self.split_selected();
            }
            if ui.add_enabled(self.sel_conn.is_some(), egui::Button::new(t("wiz.reverse"))).clicked() {
                self.reverse_conn();
            }
            if ui.add_enabled(self.sel.len() == 1 && !self.busy, egui::Button::new(t("wiz.reocr"))).clicked() {
                let id = self.sel[0];
                self.reocr_block(id);
            }
            if ui.add_enabled(!self.sel.is_empty() || self.sel_conn.is_some(), egui::Button::new(t("wiz.verify"))).clicked() {
                self.verify_selected();
            }
            if ui.button(if crate::i18n::is_italian() { "Prossimo incerto ›" } else { "Next uncertain ›" }).clicked() {
                self.next_uncertain();
            }
        });
        ui.horizontal(|ui| {
            if ui.button(t("wiz.back")).clicked() {
                self.step = 3;
            }
            if ui.button(RichText::new(t("wiz.next")).strong()).clicked() {
                self.step = 6;
            }
        });
        let avail = ui.available_size();
        ui.horizontal(|ui| {
            let side_w = 280.0;
            let (rect, resp) = ui.allocate_exact_size(vec2((avail.x - side_w - 10.0).max(200.0), avail.y), Sense::click_and_drag());
            self.correction_canvas(ui, rect, resp);
            ui.vertical(|ui| {
                ui.set_width(side_w);
                egui::ScrollArea::vertical().id_salt("wizside").show(ui, |ui| self.side_panel(ui));
            });
        });
    }

    fn correction_canvas(&mut self, ui: &mut egui::Ui, rect: Rect, resp: egui::Response) {
        let Some((tex, tw, th)) = self.tex_proc.as_ref().map(|t| (t.0.id(), t.1, t.2)) else { return };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_gray(90));
        if resp.hovered() {
            let zd = ui.input(|i| i.zoom_delta());
            let scroll = ui.input(|i| i.smooth_scroll_delta);
            if (zd - 1.0).abs() > 1e-4 {
                self.zoom = (self.zoom * zd).clamp(0.2, 12.0);
            } else if scroll != egui::Vec2::ZERO {
                if ui.input(|i| i.modifiers.ctrl) {
                    self.zoom = (self.zoom * (1.0 + scroll.y * 0.002)).clamp(0.2, 12.0);
                } else {
                    self.pan += scroll;
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
            self.pan += resp.drag_delta();
        }
        let (k, origin) = self.view_transform(rect, tw, th);
        let to_s = |p: [f32; 2]| pos2(origin.x + p[0] * k, origin.y + p[1] * k);
        let to_i = |p: Pos2| pos2((p.x - origin.x) / k, (p.y - origin.y) / k);
        let img_rect = Rect::from_min_size(origin, vec2(tw * k, th * k));
        painter.image(tex, img_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        // ---- interaction
        if let Some(p) = pointer.filter(|p| rect.contains(*p)) {
            let ip = to_i(p);
            let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
            let primary_down = ui.input(|i| i.pointer.primary_down());
            let released = ui.input(|i| i.pointer.primary_released());
            let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.shift);
            let rec = self.recog.as_mut().unwrap();
            let block_at = |rec: &Recog, ip: Pos2| -> Option<u32> {
                rec.blocks
                    .iter()
                    .filter(|b| contains_pt(b.rect, ip.x, ip.y))
                    .min_by(|a, b| rect_area(a.rect).partial_cmp(&rect_area(b.rect)).unwrap())
                    .map(|b| b.id)
            };
            match self.tool {
                WTool::Select => {
                    if primary_pressed && resp.hovered() {
                        if let Some(id) = block_at(rec, ip) {
                            if ctrl {
                                if let Some(i) = self.sel.iter().position(|x| *x == id) {
                                    self.sel.remove(i);
                                } else {
                                    self.sel.push(id);
                                }
                            } else if !self.sel.contains(&id) {
                                self.sel = vec![id];
                            }
                            self.sel_conn = None;
                            let r = rec.block(id).unwrap().rect;
                            let corner = (ip - pos2(r[2], r[3])).length() * k < 10.0;
                            self.move_drag = Some((id, ip, r, corner));
                        } else {
                            // connector hit
                            let hit = rec.conns.iter().find(|c| {
                                let a = rec.block(c.from).map(|b| [(b.rect[0] + b.rect[2]) * 0.5, (b.rect[1] + b.rect[3]) * 0.5]).unwrap_or(c.points[0]);
                                let b = rec.block(c.to).map(|b| [(b.rect[0] + b.rect[2]) * 0.5, (b.rect[1] + b.rect[3]) * 0.5]).unwrap_or(c.points[1]);
                                crate::geometry::dist_to_seg(p, to_s(a), to_s(b)) < 6.0
                            });
                            self.sel.clear();
                            self.sel_conn = hit.map(|c| c.id);
                        }
                    }
                    if primary_down {
                        if let Some((id, start, r0, corner)) = self.move_drag {
                            let d = ip - start;
                            if d.length() * k > 2.0 {
                                if let Some(b) = rec.blocks.iter_mut().find(|b| b.id == id) {
                                    b.rect = if corner {
                                        [r0[0], r0[1], (r0[2] + d.x).max(r0[0] + 8.0), (r0[3] + d.y).max(r0[1] + 8.0)]
                                    } else {
                                        [r0[0] + d.x, r0[1] + d.y, r0[2] + d.x, r0[3] + d.y]
                                    };
                                    b.verified = true;
                                }
                            }
                        }
                    }
                    if released {
                        self.move_drag = None;
                    }
                }
                WTool::AddBlock => {
                    if primary_pressed && resp.hovered() {
                        self.drag_start = Some(ip);
                    }
                    if released {
                        if let Some(s) = self.drag_start.take() {
                            let r = Rect::from_two_pos(s, ip);
                            if r.width() > 8.0 && r.height() > 8.0 {
                                let id = rec.next_id();
                                rec.blocks.push(RBlock {
                                    id,
                                    rect: [r.min.x, r.min.y, r.max.x, r.max.y],
                                    shape: ShapeKind::Rect,
                                    fill: [255, 255, 255, 255],
                                    border: [60, 60, 60, 255],
                                    text_color: [30, 30, 30, 255],
                                    text: String::new(),
                                    font_px: 0.0,
                                    confidence: 1.0,
                                    uncertain: false,
                                    text_only: false,
                                    container: false,
                                    filled: false,
                                    verified: true,
                                });
                                self.sel = vec![id];
                                self.tool = WTool::Select;
                                if !self.busy && self.ocr.engine != "none" {
                                    self.reocr_block(id);
                                }
                            }
                        }
                    }
                }
                WTool::Connect => {
                    if resp.clicked() {
                        if let Some(id) = block_at(rec, ip) {
                            match self.connect_from {
                                None => self.connect_from = Some(id),
                                Some(f) if f != id => {
                                    let nid = rec.next_id();
                                    let arrow = !rec.looks_like_org;
                                    rec.conns.push(RConn {
                                        id: nid,
                                        from: f,
                                        to: id,
                                        points: vec![],
                                        arrow_start: false,
                                        arrow_end: arrow,
                                        dashed: false,
                                        color: [60, 60, 60, 255],
                                        confidence: 1.0,
                                        uncertain: false,
                                        label: String::new(),
                                        to_side: 'T',
                                        comp: usize::MAX,
                                    });
                                    self.connect_from = None;
                                    self.sel_conn = Some(nid);
                                }
                                _ => self.connect_from = None,
                            }
                        }
                    }
                }
            }
        }
        if !self.show_overlay {
            return;
        }
        // ---- overlay
        let rec = self.recog.as_ref().unwrap();
        for l in &rec.texts {
            painter.rect_stroke(Rect::from_two_pos(to_s([l.rect[0], l.rect[1]]), to_s([l.rect[2], l.rect[3]])), 1.0, Stroke::new(1.0, C_TEXT), egui::StrokeKind::Middle);
        }
        for b in &rec.blocks {
            let r = Rect::from_two_pos(to_s([b.rect[0], b.rect[1]]), to_s([b.rect[2], b.rect[3]]));
            let col = if b.uncertain {
                C_UNC
            } else if b.text_only {
                C_TEXT
            } else if b.container {
                C_CONT
            } else {
                C_BLOCK
            };
            let selected = self.sel.contains(&b.id) || self.connect_from == Some(b.id);
            painter.rect(r, 2.0, col.gamma_multiply(if selected { 0.28 } else { 0.12 }), Stroke::new(if selected { 3.0 } else if b.uncertain { 2.2 } else { 1.5 }, col), egui::StrokeKind::Middle);
            if b.uncertain {
                painter.text(r.right_top() + vec2(-2.0, 2.0), egui::Align2::RIGHT_TOP, "?", egui::FontId::proportional(14.0), C_UNC);
            }
            if selected {
                painter.rect_filled(Rect::from_center_size(r.right_bottom(), vec2(8.0, 8.0)), 1.0, col);
            }
        }
        for c in &rec.conns {
            let (Some(a), Some(b)) = (rec.block(c.from), rec.block(c.to)) else { continue };
            let pa = c.points.first().copied().unwrap_or([(a.rect[0] + a.rect[2]) * 0.5, (a.rect[1] + a.rect[3]) * 0.5]);
            let pb = c.points.get(1).copied().unwrap_or([(b.rect[0] + b.rect[2]) * 0.5, (b.rect[1] + b.rect[3]) * 0.5]);
            let (sa, sb) = (to_s(pa), to_s(pb));
            let col = if c.uncertain { C_UNC } else { C_CONN };
            let w = if self.sel_conn == Some(c.id) { 4.0 } else { 2.5 };
            if c.dashed {
                for seg in crate::geometry::dash_polyline(&[sa, sb], Dash::Dashed, 1.5) {
                    painter.add(egui::Shape::line(seg, Stroke::new(w, col)));
                }
            } else {
                painter.line_segment([sa, sb], Stroke::new(w, col));
            }
            let dir = (sb - sa).normalized();
            if c.arrow_end {
                painter.arrow(sb - dir * 14.0, dir * 12.0, Stroke::new(w, col));
            }
            if c.arrow_start {
                painter.arrow(sa + dir * 14.0, -dir * 12.0, Stroke::new(w, col));
            }
            painter.circle_filled(sa, 3.0, col);
        }
        for f in &rec.fragments {
            let r = Rect::from_two_pos(to_s([f[0], f[1]]), to_s([f[2], f[3]]));
            for seg in crate::geometry::dash_polyline(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Dash::Dashed, 1.0) {
                painter.add(egui::Shape::line(seg, Stroke::new(1.5, C_UNC)));
            }
        }
        if let (Some(s), Some(p)) = (self.drag_start, pointer) {
            painter.rect_stroke(Rect::from_two_pos(to_s([s.x, s.y]), p), 0.0, Stroke::new(2.0, C_BLOCK), egui::StrokeKind::Middle);
        }
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let Some(rec) = self.recog.as_mut() else { return };
        if self.sel.len() == 1 {
            let id = self.sel[0];
            let others: Vec<(u32, String)> = rec.blocks.iter().filter(|b| b.id != id).map(|b| (b.id, b.text.lines().next().unwrap_or("").chars().take(28).collect::<String>())).collect();
            let parent = rec.conns.iter().find(|c| c.to == id && !c.dashed).map(|c| c.from);
            let mut new_parent: Option<Option<u32>> = None;
            if let Some(b) = rec.blocks.iter_mut().find(|b| b.id == id) {
                ui.label(RichText::new(format!("{} #{}", t("wiz.legend_block"), b.id)).strong());
                if b.uncertain {
                    ui.colored_label(C_UNC, t("prop.uncertain"));
                }
                ui.label(RichText::new(format!("{} {:.0}%", if crate::i18n::is_italian() { "Affidabilità forma" } else { "Shape confidence" }, b.confidence * 100.0)).small());
                ui.label(t("prop.text"));
                if ui.add(egui::TextEdit::multiline(&mut b.text).desired_rows(4).desired_width(f32::INFINITY)).changed() {
                    b.verified = true;
                    b.uncertain = false;
                }
                ui.horizontal(|ui| {
                    ui.label(t("prop.shape"));
                    egui::ComboBox::from_id_salt("wshape").selected_text(t(b.shape.key())).show_ui(ui, |ui| {
                        for s in [
                            ShapeKind::Rect,
                            ShapeKind::Rounded,
                            ShapeKind::Ellipse,
                            ShapeKind::Diamond,
                            ShapeKind::Hexagon,
                            ShapeKind::Octagon,
                            ShapeKind::Parallelogram,
                            ShapeKind::Terminal,
                            ShapeKind::Triangle,
                            ShapeKind::Document,
                            ShapeKind::Database,
                            ShapeKind::Text,
                        ] {
                            ui.selectable_value(&mut b.shape, s, t(s.key()));
                        }
                    });
                });
                ui.checkbox(&mut b.container, t("shape.container"));
                ui.checkbox(&mut b.text_only, if crate::i18n::is_italian() { "Solo testo (senza bordo)" } else { "Text only (no border)" });
                ui.horizontal(|ui| {
                    ui.label(t("prop.fill"));
                    let mut c = Color32::from_rgb(b.fill[0], b.fill[1], b.fill[2]);
                    if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).changed() {
                        b.fill = [c.r(), c.g(), c.b(), 255];
                        b.text_color = crate::util::contrast_text(b.fill);
                    }
                    ui.label(t("prop.border"));
                    let mut c = Color32::from_rgb(b.border[0], b.border[1], b.border[2]);
                    if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).changed() {
                        b.border = [c.r(), c.g(), c.b(), 255];
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(t("wiz.parent"));
                    let cur = parent.and_then(|p| others.iter().find(|o| o.0 == p)).map(|o| format!("#{} {}", o.0, o.1)).unwrap_or_else(|| t("org.no_manager").to_string());
                    egui::ComboBox::from_id_salt("wparent").selected_text(cur).width(150.0).show_ui(ui, |ui| {
                        if ui.selectable_label(parent.is_none(), t("org.no_manager")).clicked() {
                            new_parent = Some(None);
                        }
                        for (oid, label) in &others {
                            if ui.selectable_label(parent == Some(*oid), format!("#{} {}", oid, label)).clicked() {
                                new_parent = Some(Some(*oid));
                            }
                        }
                    });
                });
            }
            if let Some(np) = new_parent {
                rec.conns.retain(|c| !(c.to == id && !c.dashed));
                if let Some(p) = np {
                    let nid = rec.next_id();
                    rec.conns.push(RConn { id: nid, from: p, to: id, points: vec![], arrow_start: false, arrow_end: !rec.looks_like_org, dashed: false, color: [60, 60, 60, 255], confidence: 1.0, uncertain: false, label: String::new(), to_side: 'T', comp: usize::MAX });
                }
            }
        } else if let Some(cid) = self.sel_conn {
            let names: std::collections::HashMap<u32, String> = rec.blocks.iter().map(|b| (b.id, b.text.lines().next().unwrap_or("").to_string())).collect();
            if let Some(c) = rec.conns.iter_mut().find(|c| c.id == cid) {
                ui.label(RichText::new(t("wiz.legend_conn")).strong());
                ui.label(format!("#{} {} → #{} {}", c.from, names.get(&c.from).cloned().unwrap_or_default(), c.to, names.get(&c.to).cloned().unwrap_or_default()));
                if c.uncertain {
                    ui.colored_label(C_UNC, t("prop.uncertain"));
                }
                ui.checkbox(&mut c.arrow_end, if crate::i18n::is_italian() { "Freccia alla fine" } else { "Arrow at end" });
                ui.checkbox(&mut c.arrow_start, if crate::i18n::is_italian() { "Freccia all'inizio" } else { "Arrow at start" });
                ui.checkbox(&mut c.dashed, if crate::i18n::is_italian() { "Tratteggiata (funzionale)" } else { "Dashed (functional)" });
            }
        } else {
            ui.label(RichText::new(if crate::i18n::is_italian() {
                "Clic su un elemento per correggerlo. Rotella+Ctrl: zoom, tasto destro/centrale: sposta."
            } else {
                "Click an element to correct it. Ctrl+wheel: zoom, right/middle drag: pan."
            })
            .small());
        }
        ui.separator();
        ui.label(RichText::new(t("wiz.legend_uncertain")).strong().color(C_UNC));
        let list: Vec<(u32, String, bool)> = rec
            .blocks
            .iter()
            .filter(|b| b.uncertain)
            .map(|b| (b.id, format!("#{} {}", b.id, if b.text.is_empty() { "(?)".to_string() } else { b.text.lines().next().unwrap_or("").to_string() }), true))
            .chain(rec.conns.iter().filter(|c| c.uncertain).map(|c| (c.id, format!("↔ #{} → #{}", c.from, c.to), false)))
            .collect();
        for (id, label, is_block) in list {
            if ui.selectable_label(false, label).clicked() {
                if is_block {
                    self.sel = vec![id];
                    self.sel_conn = None;
                } else {
                    self.sel.clear();
                    self.sel_conn = Some(id);
                }
            }
        }
        if !rec.fragments.is_empty() {
            ui.label(RichText::new(format!(
                "{} {}",
                rec.fragments.len(),
                if crate::i18n::is_italian() { "tratti di linea non collegati (riquadri rossi tratteggiati): usa \"Collega\" se servono" } else { "unattached line pieces (red dashed boxes): use \"Connect\" if needed" }
            ))
            .small());
            if ui.small_button(if crate::i18n::is_italian() { "Ignora tratti non collegati" } else { "Dismiss unattached pieces" }).clicked() {
                rec.fragments.clear();
            }
        }
    }

    fn delete_selected(&mut self) {
        let Some(rec) = self.recog.as_mut() else { return };
        let sel = std::mem::take(&mut self.sel);
        rec.blocks.retain(|b| !sel.contains(&b.id));
        rec.conns.retain(|c| !sel.contains(&c.from) && !sel.contains(&c.to));
        if let Some(c) = self.sel_conn.take() {
            rec.conns.retain(|x| x.id != c);
        }
    }

    fn merge_selected(&mut self) {
        let Some(rec) = self.recog.as_mut() else { return };
        let mut parts: Vec<RBlock> = rec.blocks.iter().filter(|b| self.sel.contains(&b.id)).cloned().collect();
        if parts.len() < 2 {
            return;
        }
        parts.sort_by(|a, b| (a.rect[1], a.rect[0]).partial_cmp(&(b.rect[1], b.rect[0])).unwrap());
        let keep = parts[0].id;
        let mut m = parts[0].clone();
        for p in &parts[1..] {
            m.rect = [m.rect[0].min(p.rect[0]), m.rect[1].min(p.rect[1]), m.rect[2].max(p.rect[2]), m.rect[3].max(p.rect[3])];
            if !p.text.is_empty() {
                if !m.text.is_empty() {
                    m.text.push('\n');
                }
                m.text.push_str(&p.text);
            }
        }
        m.text_only = parts.iter().all(|p| p.text_only);
        m.uncertain = false;
        m.verified = true;
        let removed: Vec<u32> = parts[1..].iter().map(|p| p.id).collect();
        rec.blocks.retain(|b| !removed.contains(&b.id));
        if let Some(b) = rec.blocks.iter_mut().find(|b| b.id == keep) {
            *b = m;
        }
        for c in rec.conns.iter_mut() {
            if removed.contains(&c.from) {
                c.from = keep;
            }
            if removed.contains(&c.to) {
                c.to = keep;
            }
        }
        rec.conns.retain(|c| c.from != c.to);
        self.sel = vec![keep];
    }

    fn split_selected(&mut self) {
        let Some(rec) = self.recog.as_mut() else { return };
        let Some(id) = self.sel.first().copied() else { return };
        let Some(b) = rec.block(id).cloned() else { return };
        let (w, h) = (b.rect[2] - b.rect[0], b.rect[3] - b.rect[1]);
        let mut a = b.clone();
        let mut c = b.clone();
        c.id = rec.next_id();
        if w >= h {
            let mx = b.rect[0] + w * 0.5;
            a.rect[2] = mx - 2.0;
            c.rect[0] = mx + 2.0;
        } else {
            let my = b.rect[1] + h * 0.5;
            a.rect[3] = my - 2.0;
            c.rect[1] = my + 2.0;
        }
        let lines: Vec<&str> = b.text.lines().collect();
        let half = lines.len().div_ceil(2);
        a.text = lines[..half].join("\n");
        c.text = lines[half..].join("\n");
        a.verified = true;
        c.verified = true;
        if let Some(x) = rec.blocks.iter_mut().find(|x| x.id == id) {
            *x = a;
        }
        rec.blocks.push(c.clone());
        self.sel = vec![id, c.id];
    }

    fn reverse_conn(&mut self) {
        let (Some(rec), Some(cid)) = (self.recog.as_mut(), self.sel_conn) else { return };
        if let Some(c) = rec.conns.iter_mut().find(|c| c.id == cid) {
            std::mem::swap(&mut c.from, &mut c.to);
            std::mem::swap(&mut c.arrow_start, &mut c.arrow_end);
            c.points.reverse();
            c.uncertain = false;
        }
    }

    fn verify_selected(&mut self) {
        let Some(rec) = self.recog.as_mut() else { return };
        for b in rec.blocks.iter_mut().filter(|b| self.sel.contains(&b.id)) {
            b.uncertain = false;
            b.verified = true;
        }
        if let Some(cid) = self.sel_conn {
            if let Some(c) = rec.conns.iter_mut().find(|c| c.id == cid) {
                c.uncertain = false;
            }
        }
    }

    fn next_uncertain(&mut self) {
        let Some(rec) = self.recog.as_ref() else { return };
        let cur = self.sel.first().copied().unwrap_or(0);
        let next = rec.blocks.iter().filter(|b| b.uncertain).map(|b| b.id).find(|id| *id > cur).or_else(|| rec.blocks.iter().find(|b| b.uncertain).map(|b| b.id));
        if let Some(n) = next {
            self.sel = vec![n];
            self.sel_conn = None;
        } else if let Some(c) = rec.conns.iter().find(|c| c.uncertain) {
            self.sel.clear();
            self.sel_conn = Some(c.id);
        }
    }

    // ------------------------------------------------------------ generation
    fn step_generate(&mut self, ui: &mut egui::Ui, app: &mut App) -> Option<Diagram> {
        let rec = self.recog.as_ref()?;
        let it = crate::i18n::is_italian();
        let unc = rec.uncertain_count();
        if unc > 0 {
            ui.colored_label(
                C_UNC,
                format!(
                    "{} {} – {}",
                    unc,
                    t("wiz.uncertain_count"),
                    if it { "saranno evidenziati in rosso nel diagramma finché non li confermi." } else { "they will stay highlighted in red in the diagram until you confirm them." }
                ),
            );
        }
        ui.horizontal(|ui| {
            ui.label(t("wiz.diagram_type"));
            ui.selectable_value(&mut self.kind_choice, 0, format!("Auto ({})", if rec.looks_like_org { if it { "organigramma" } else { "org chart" } } else if it { "flusso" } else { "flowchart" }));
            ui.selectable_value(&mut self.kind_choice, 1, if it { "Organigramma" } else { "Org chart" });
            ui.selectable_value(&mut self.kind_choice, 2, if it { "Diagramma di flusso" } else { "Flowchart" });
            ui.selectable_value(&mut self.kind_choice, 3, if it { "Schema a blocchi" } else { "Block diagram" });
        });
        ui.checkbox(&mut self.keep_colors, t("wiz.keep_colors"));
        ui.checkbox(&mut self.keep_positions, t("wiz.keep_positions"));
        ui.checkbox(&mut self.keep_reference, t("wiz.reference"));
        ui.separator();
        ui.label(RichText::new(if it { "7 – Ottimizzazione" } else { "7 – Optimisation" }).strong());
        ui.checkbox(&mut self.opt_align, t("wiz.opt_align"));
        ui.checkbox(&mut self.opt_sizes, t("wiz.opt_sizes"));
        ui.checkbox(&mut self.opt_layout, t("wiz.opt_layout"));
        ui.horizontal(|ui| {
            let mut on = self.opt_theme.is_some();
            ui.checkbox(&mut on, t("wiz.opt_theme"));
            if on && self.opt_theme.is_none() {
                self.opt_theme = Some("corporate".into());
            }
            if !on {
                self.opt_theme = None;
            }
            if let Some(k) = self.opt_theme.as_mut() {
                for th in crate::theme::themes() {
                    ui.selectable_value(k, th.key.to_string(), crate::theme::theme_name(&th));
                }
            }
        });
        ui.separator();
        let mut out = None;
        ui.horizontal(|ui| {
            if ui.button(t("wiz.back")).clicked() {
                self.step = 4;
            }
            if ui.button(RichText::new(format!("✔ {}", t("wiz.generate"))).strong().size(16.0)).clicked() {
                let mut d = self.build_diagram();
                if self.keep_reference {
                    if let Some(img) = &self.processed {
                        let small = if img.width().max(img.height()) > 1600 {
                            let k = 1600.0 / img.width().max(img.height()) as f32;
                            image::imageops::resize(img, (img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32, image::imageops::FilterType::Triangle)
                        } else {
                            img.clone()
                        };
                        let mut bytes = Vec::new();
                        if small.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg).is_ok() {
                            let id = app.project.add_image_bytes(&bytes);
                            let f = self.scale_factor();
                            d.reference = Some(RefImage { image: id, x: 0.0, y: 0.0, w: img.width() as f32 * f, h: img.height() as f32 * f, opacity: 0.3, visible: !self.opt_layout });
                        }
                    }
                }
                out = Some(d);
            }
        });
        if let Some((tex, w, h)) = &self.tex_proc {
            let avail = ui.available_size();
            let k = (avail.x / w).min(avail.y / h).min(1.0);
            ui.image((tex.id(), vec2(w * k, h * k)));
        }
        out
    }

    fn scale_factor(&self) -> f32 {
        let Some(rec) = self.recog.as_ref() else { return 1.0 };
        let mut hs: Vec<f32> = rec.blocks.iter().filter(|b| !b.text_only && !b.container).map(|b| b.rect[3] - b.rect[1]).collect();
        hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = hs.get(hs.len() / 2).copied().unwrap_or(70.0).max(10.0);
        (70.0 / med).clamp(0.25, 3.0)
    }

    pub fn build_diagram(&self) -> Diagram {
        let rec = self.recog.as_ref().unwrap();
        let kind = match self.kind_choice {
            1 => DiagramKind::OrgChart,
            2 => DiagramKind::Flowchart,
            3 => DiagramKind::Block,
            _ => {
                if rec.looks_like_org {
                    DiagramKind::OrgChart
                } else {
                    DiagramKind::Flowchart
                }
            }
        };
        let f = self.scale_factor();
        recog_to_diagram(rec, kind, f, self.keep_colors, &DiagramOpts {
            name: std::path::Path::new(&self.name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Reconstructed".into()),
            align: self.opt_align,
            sizes: self.opt_sizes,
            layout: self.opt_layout || !self.keep_positions,
            theme: self.opt_theme.clone(),
        })
    }
}

pub struct DiagramOpts {
    pub name: String,
    pub align: bool,
    pub sizes: bool,
    pub layout: bool,
    pub theme: Option<String>,
}

/// Convert recognition results into a native, fully editable diagram.
pub fn recog_to_diagram(rec: &Recog, kind: DiagramKind, f: f32, keep_colors: bool, o: &DiagramOpts) -> Diagram {
    let mut d = Diagram::new(&o.name, kind);
    d.theme = "corporate".into();
    let mut map = std::collections::HashMap::new();
    // containers first so they sit behind
    let mut order: Vec<&RBlock> = rec.blocks.iter().collect();
    order.sort_by_key(|b| !b.container);
    for b in order {
        let mut st = Style::default();
        if keep_colors {
            st.fill = b.fill;
            st.border = b.border;
            st.text_color = if b.text_only { [30, 30, 30, 255] } else { crate::util::contrast_text(b.fill) };
        }
        let fs = if b.font_px > 0.0 { (b.font_px * f * 0.78).clamp(8.0, 30.0) } else { 12.0 };
        st.font_size = fs;
        st.corner_radius = if b.shape == ShapeKind::Rounded { 8.0 } else { 0.0 };
        let mut shape = b.shape;
        if b.text_only {
            shape = ShapeKind::Text;
            st.border_width = 0.0;
            st.fill[3] = 0;
        }
        if b.container {
            shape = ShapeKind::Container;
            st.v_align = VAlign::Top;
        }
        let mut n = Node {
            shape,
            x: b.rect[0] * f,
            y: b.rect[1] * f,
            w: ((b.rect[2] - b.rect[0]) * f).max(20.0),
            h: ((b.rect[3] - b.rect[1]) * f).max(14.0),
            text: b.text.clone(),
            style: st,
            uncertain: b.uncertain,
            ..Default::default()
        };
        if kind == DiagramKind::OrgChart && !b.text_only && !b.container {
            let (title, name, dept, contact, rest) = crate::recog::guess_org_fields(&b.text);
            let vacant = ["vacante", "vacant", "da definire", "tbd", "open"].iter().any(|k| b.text.to_lowercase().contains(k));
            n.org = Some(OrgData {
                title,
                name,
                department: dept.clone(),
                contact: contact.clone(),
                description: rest,
                show_department: !dept.is_empty(),
                show_contact: !contact.is_empty(),
                status: if vacant { PositionStatus::Vacant } else { PositionStatus::Occupied },
                ..Default::default()
            });
            n.text.clear();
        }
        let id = d.add_node(n);
        map.insert(b.id, id);
    }
    for c in &rec.conns {
        let (Some(a), Some(b)) = (map.get(&c.from), map.get(&c.to)) else { continue };
        let ek = if kind == DiagramKind::OrgChart {
            if c.dashed {
                EdgeKind::Functional
            } else {
                EdgeKind::Hierarchy
            }
        } else {
            EdgeKind::Flow
        };
        let mut e = Edge {
            from: *a,
            to: *b,
            kind: ek,
            dash: if c.dashed { Dash::Dashed } else { Dash::Solid },
            start_arrow: if c.arrow_start { ArrowKind::Arrow } else { ArrowKind::None },
            end_arrow: if c.arrow_end { ArrowKind::Arrow } else { ArrowKind::None },
            uncertain: c.uncertain,
            ..Default::default()
        };
        if keep_colors {
            e.color = c.color;
        }
        e.label = c.label.clone();
        // a position joined on its side, below its manager, is an assistant / staff position
        if ek == EdgeKind::Hierarchy && matches!(c.to_side, 'L' | 'R') && !c.dashed {
            let above = rec.block(c.from).zip(rec.block(c.to)).map(|(f, t)| f.rect[3] <= t.rect[1] + (t.rect[3] - t.rect[1]) * 0.5).unwrap_or(false);
            if above {
                if let Some(o) = d.node_mut(*b).and_then(|n| n.org.as_mut()) {
                    o.assistant = true;
                }
            }
        }
        // org charts: avoid two solid managers for one position
        if ek == EdgeKind::Hierarchy && d.parent_of(*b).is_some() {
            e.kind = EdgeKind::Functional;
            e.dash = Dash::Dashed;
            e.uncertain = true;
        }
        d.add_edge(e);
    }
    d.sync_managers();
    if o.sizes {
        crate::layout::equalize_levels(&mut d);
    }
    if o.layout {
        d.layout.algo = if kind == DiagramKind::OrgChart { LayoutAlgo::TreeBalanced } else { LayoutAlgo::Layered };
        crate::layout::apply_layout(&mut d);
    } else if o.align {
        align_rows(&mut d);
    }
    if let Some(th) = &o.theme {
        // the colours read from the picture stay available as the "Original" theme
        crate::theme::apply_theme_by_person(&mut d, th);
    }
    d
}

/// Straighten a reconstructed drawing: same-row blocks share a centre line,
/// same-column blocks share an axis, everything snaps to the grid.
pub fn align_rows(d: &mut Diagram) {
    let ids: Vec<Id> = d.nodes.iter().filter(|n| !n.shape.is_container()).map(|n| n.id).collect();
    for horizontal in [true, false] {
        let mut groups: Vec<Vec<Id>> = Vec::new();
        let mut sorted = ids.clone();
        let key = |d: &Diagram, id: Id| {
            let n = d.node(id).unwrap();
            if horizontal {
                n.y + n.h * 0.5
            } else {
                n.x + n.w * 0.5
            }
        };
        sorted.sort_by(|a, b| key(d, *a).partial_cmp(&key(d, *b)).unwrap());
        for id in sorted {
            let n = d.node(id).unwrap();
            let tol = if horizontal { n.h * 0.35 } else { n.w * 0.2 };
            let k = key(d, id);
            match groups.last_mut() {
                Some(g) if (key(d, *g.last().unwrap()) - k).abs() < tol => g.push(id),
                _ => groups.push(vec![id]),
            }
        }
        for g in groups.iter().filter(|g| g.len() > 1) {
            let mean = g.iter().map(|i| key(d, *i)).sum::<f32>() / g.len() as f32;
            for id in g {
                let n = d.node_mut(*id).unwrap();
                if horizontal {
                    n.y = mean - n.h * 0.5;
                } else {
                    n.x = mean - n.w * 0.5;
                }
            }
        }
    }
    crate::layout::snap_all(d);
}
