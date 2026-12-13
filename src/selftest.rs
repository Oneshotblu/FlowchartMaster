//! `--self-test <file.json>`: drives the editor with real pointer input and
//! checks the core loop (move a block, the main actions, the on-screen UI).
//! `--screenshot <file.png>`: draws ~120 frames, saves the window picture, exits.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, pos2, vec2, Pos2};
use serde_json::json;

pub struct SelfTest {
    pub queue: Vec<(u64, egui::Event)>,
    pub target: Option<(Id, f32, f32, f32)>, // node, x, y, zoom at start
    pub steps: Vec<serde_json::Value>,
    pub phase: u8,
    pub phase_frame: u64,
    /// Before the keyboard/wheel step: block count, zoom, drawing point under the pointer.
    pub keys: Option<(usize, f32, Pos2)>,
}

impl SelfTest {
    pub fn new() -> Self {
        SelfTest { queue: Vec::new(), target: None, steps: Vec::new(), phase: 0, phase_frame: 0, keys: None }
    }
}

fn ptr_move(p: Pos2) -> egui::Event {
    egui::Event::PointerMoved(p)
}

fn ptr_button(p: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

pub fn inject(app: &mut App, raw: &mut egui::RawInput) {
    let frame = app.frame;
    if let Some(st) = app.selftest.as_mut() {
        // only the scripted input counts: the person's real mouse and keys never disturb a test
        raw.events.retain(|e| {
            !matches!(
                e,
                egui::Event::PointerMoved(_)
                    | egui::Event::MouseMoved(_)
                    | egui::Event::PointerButton { .. }
                    | egui::Event::PointerGone
                    | egui::Event::MouseWheel { .. }
                    | egui::Event::Key { .. }
                    | egui::Event::Text(_)
                    | egui::Event::Copy
                    | egui::Event::Cut
                    | egui::Event::Paste(_)
                    | egui::Event::Zoom(_)
                    | egui::Event::Touch { .. }
            )
        });
        let (now, later): (Vec<_>, Vec<_>) = st.queue.drain(..).partition(|(f, _)| *f <= frame + 1);
        st.queue = later;
        raw.events.extend(now.into_iter().map(|x| x.1));
    }
}

fn step(name: &str, passed: bool, detail: String) -> serde_json::Value {
    json!({"step": name, "passed": passed, "detail": detail})
}

pub fn after_frame(app: &mut App, ctx: &egui::Context) {
    match app.mode.clone() {
        Mode::Normal => {}
        Mode::Screenshot(path) => {
            ctx.request_repaint();
            if app.frame == 120 && !app.screenshot_requested {
                app.screenshot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let shot = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                let [w, h] = img.size;
                let mut buf = image::RgbaImage::new(w as u32, h as u32);
                for (i, p) in img.pixels.iter().enumerate() {
                    buf.put_pixel((i % w) as u32, (i / w) as u32, image::Rgba(p.to_srgba_unmultiplied()));
                }
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = buf.save(&path);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if app.frame > 600 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        Mode::SelfTest(path) => {
            ctx.request_repaint();
            run_selftest(app, ctx, &path);
        }
    }
}

fn run_selftest(app: &mut App, ctx: &egui::Context, out: &std::path::Path) {
    let frame = app.frame;
    let Some(mut st) = app.selftest.take() else { return };
    if std::env::var_os("ORGANIGRAM_TRACE").is_some() && st.phase <= 1 {
        if let Some((id, ..)) = st.target {
            let n = app.d().node(id).map(|n| (n.x, n.y)).unwrap_or_default();
            let ptr = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_down()));
            eprintln!("f{} node {:?} ptr {:?} drag {:?} sel {:?} view {:?}", frame, n, ptr, std::mem::discriminant(&app.drag), app.sel, app.last_view);
        }
    }
    match st.phase {
        0 if frame >= 40 => {
            // pick the top position of the org chart and drag it with the mouse
            app.switch_to(0);
            let d = app.d();
            if let Some(n) = d.nodes.iter().find(|n| n.org.is_some() && d.parent_of(n.id).is_none()) {
                let c = app.last_view.s(pos2(n.x + n.w * 0.5, n.y + n.h * 0.5));
                st.target = Some((n.id, n.x, n.y, app.last_view.zoom));
                let f = frame;
                st.queue.push((f + 1, ptr_move(c)));
                st.queue.push((f + 3, ptr_button(c, true)));
                for i in 1..=12 {
                    let p = c + vec2(150.0, -60.0) * (i as f32 / 12.0);
                    st.queue.push((f + 3 + i, ptr_move(p)));
                }
                st.queue.push((f + 17, ptr_button(c + vec2(150.0, -60.0), false)));
                st.phase = 1;
                st.phase_frame = f + 22;
            } else {
                st.steps.push(step("move", false, "no org position found to move".into()));
                st.phase = 2;
            }
        }
        1 if frame >= st.phase_frame => {
            let (id, x0, y0, z) = st.target.unwrap();
            let (x1, y1) = app.d().node(id).map(|n| (n.x, n.y)).unwrap_or((x0, y0));
            let (dx, dy) = (x1 - x0, y1 - y0);
            let (ex, ey) = (150.0 / z, -60.0 / z);
            let ok = (dx - ex).abs() < ex.abs() * 0.35 + 12.0 && (dy - ey).abs() < ey.abs() * 0.5 + 12.0;
            st.steps.push(step(
                "move",
                ok,
                format!("dragged the top position with the mouse: moved {:.0},{:.0} units (expected about {:.0},{:.0} at zoom {:.2})", dx, dy, ex, ey, z),
            ));
            // put it back with undo (also exercises undo)
            app.undo();
            st.phase = 2;
        }
        2 => {
            act(app, ctx, &mut st);
            // press Ctrl+Shift+D like a person would: the interface should turn dark
            st.target = None;
            let was_dark = ctx.style().visuals.dark_mode;
            let mods = egui::Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
            st.queue.push((frame + 2, egui::Event::Key { key: egui::Key::D, physical_key: None, pressed: true, repeat: false, modifiers: mods }));
            st.queue.push((frame + 3, egui::Event::Key { key: egui::Key::D, physical_key: None, pressed: false, repeat: false, modifiers: mods }));
            st.phase_frame = frame + 30;
            st.phase = if was_dark { 3 } else { 5 };
        }
        5 if frame >= st.phase_frame => {
            let dark = ctx.style().visuals.dark_mode;
            let panel = ctx.style().visuals.panel_fill;
            let ok = dark && app.settings.ui_theme == "dark" && panel.r() < 80 && panel.g() < 80 && panel.b() < 80;
            st.steps.push(step(
                "dark",
                ok,
                format!("Ctrl+Shift+D: interface dark {}, saved choice '{}', panel colour #{:02x}{:02x}{:02x}", dark, app.settings.ui_theme, panel.r(), panel.g(), panel.b()),
            ));
            // next: the keyboard and wheel controls, sent as Windows would send them
            app.switch_to(0);
            let first = app.d().nodes.iter().find(|n| n.org.is_some()).map(|n| n.id);
            if let Some(id) = first {
                app.select_only(id);
            }
            let nodes: Vec<Node> = app.d().nodes.iter().filter(|n| app.sel.contains(&n.id)).cloned().collect();
            let clip = format!("{}{}", CLIP_TAG, serde_json::to_string(&(&nodes, Vec::<Edge>::new())).unwrap_or_default());
            let c = app.canvas_rect.center();
            st.keys = Some((app.d().nodes.len(), app.last_view.zoom, app.last_view.d(c)));
            st.queue.push((frame + 2, egui::Event::Copy));
            st.queue.push((frame + 4, egui::Event::Paste(clip)));
            let k = |key: egui::Key, pressed: bool| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
            st.queue.push((frame + 8, k(egui::Key::PageDown, true)));
            st.queue.push((frame + 9, k(egui::Key::PageDown, false)));
            st.queue.push((frame + 11, ptr_move(c)));
            st.queue.push((frame + 13, egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 120.0), modifiers: egui::Modifiers::NONE }));
            st.phase = 6;
            st.phase_frame = frame + 40;
        }
        6 if frame >= st.phase_frame => {
            let (n0, z0, under0) = st.keys.unwrap_or((0, 1.0, pos2(0.0, 0.0)));
            let n1 = app.d().nodes.len();
            let pasted = app.sel.first().copied();
            let idx = pasted.and_then(|p| app.d().nodes.iter().position(|n| n.id == p));
            let last = app.d().nodes.len().saturating_sub(1);
            let z1 = app.last_view.zoom;
            let under1 = app.last_view.d(app.canvas_rect.center());
            let anchored = (under1 - under0).length() < 2.0;
            let ok = n1 == n0 + 1 && idx.map(|i| i < last).unwrap_or(false) && z1 > z0 * 1.05 && anchored;
            st.steps.push(step(
                "keys",
                ok,
                format!(
                    "Ctrl+C / Ctrl+V: {} → {} blocks; Page Down: pasted block now layer {:?} of {}; mouse wheel: zoom {:.2} → {:.2}, point under the pointer kept {}",
                    n0,
                    n1,
                    idx,
                    last,
                    z0,
                    z1,
                    anchored
                ),
            ));
            st.phase = 3;
            st.phase_frame = frame + 10;
        }
        3 if frame >= st.phase_frame => {
            let h = app.hud.clone();
            let ok = h.menu && h.toolbar && h.library && h.properties && h.canvas && h.status && h.zoom && h.tabs;
            st.steps.push(step(
                "hud",
                ok,
                format!(
                    "menu bar {}, toolbar {}, shape library {}, properties panel {}, canvas {}, minimap {}, zoom controls {}, diagram tabs {}, status bar {}",
                    h.menu, h.toolbar, h.library, h.properties, h.canvas, h.minimap, h.zoom, h.tabs, h.status
                ),
            ));
            let all = st.steps.iter().all(|s| s["passed"].as_bool().unwrap_or(false));
            let doc = json!({"version": 1, "passed": all, "steps": st.steps});
            if let Some(parent) = out.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(out, serde_json::to_string_pretty(&doc).unwrap_or_default());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            st.phase = 4;
        }
        _ => {}
    }
    if frame > 1500 && st.phase != 4 {
        st.steps.push(step("timeout", false, format!("self-test stuck in phase {}", st.phase)));
        let doc = json!({"version": 1, "passed": false, "steps": st.steps});
        let _ = std::fs::write(out, serde_json::to_string_pretty(&doc).unwrap_or_default());
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        st.phase = 4;
    }
    app.selftest = Some(st);
}

fn overlaps(d: &Diagram) -> usize {
    let ns: Vec<&Node> = d.nodes.iter().filter(|n| !n.shape.is_container() && n.shape != ShapeKind::Text).collect();
    let mut c = 0;
    for i in 0..ns.len() {
        for j in i + 1..ns.len() {
            let (a, b) = (ns[i], ns[j]);
            if a.x < b.x + b.w - 1.0 && b.x < a.x + a.w - 1.0 && a.y < b.y + b.h - 1.0 && b.y < a.y + a.h - 1.0 {
                c += 1;
            }
        }
    }
    c
}

fn act(app: &mut App, ctx: &egui::Context, st: &mut SelfTest) {
    let mut details = Vec::new();
    let mut ok = true;
    // 1. org editing: add a subordinate, undo, redo
    app.switch_to(0);
    let root = app.d().nodes.iter().find(|n| n.org.is_some() && app.d().parent_of(n.id).is_none()).map(|n| n.id);
    let n0 = app.d().nodes.len();
    if let Some(r) = root {
        let kid = app.add_subordinate(r);
        let added = app.d().nodes.len() == n0 + 1 && kid.map(|k| app.d().parent_of(k) == Some(r)).unwrap_or(false);
        app.undo();
        let undone = app.d().nodes.len() == n0;
        app.redo();
        let redone = app.d().nodes.len() == n0 + 1;
        ok &= added && undone && redone;
        details.push(format!("added a subordinate under the top position ({}), undo {} / redo {}", added, undone, redone));
    } else {
        ok = false;
        details.push("no root position".into());
    }
    // 2. connect two blocks, then automatic layout without overlaps
    let ids: Vec<Id> = app.d().nodes.iter().filter(|n| n.org.is_some()).map(|n| n.id).take(2).collect();
    let e0 = app.d().edges.len();
    if ids.len() == 2 {
        app.create_edge(ids[1], ids[0]);
    }
    let connected = app.d().edges.len() == e0 + 1;
    app.undo();
    app.apply_layout();
    let ov = overlaps(app.d());
    ok &= connected && ov == 0;
    details.push(format!("connector created {}, automatic layout overlaps {}", connected, ov));
    st.steps.push(step("act", ok, details.join("; ")));

    // 3. export / save round trips
    let dir = std::env::temp_dir().join(format!("organigram_selftest_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let m = crate::render::EguiMeasure { ctx };
    let labels = labels();
    let cx = crate::export_svg::ExportCtx { project: &app.project, measure: &m, labels: &labels };
    let d = app.d().clone();
    let mut ex = Vec::new();
    let mut ex_ok = true;
    let svg = crate::export_svg::to_svg(&d, &cx, &crate::export_svg::SvgOpts { background: true, embed_data: true, only: None, view: None });
    let svg_path = dir.join("chart.svg");
    let _ = std::fs::write(&svg_path, &svg);
    let back = crate::interop::import_svg(&svg).map(|p| p.diagrams[0].nodes.len()).unwrap_or(0);
    ex_ok &= back == d.nodes.len();
    ex.push(format!("SVG {} bytes, re-imported {} of {} blocks", svg.len(), back, d.nodes.len()));
    let png = dir.join("chart.png");
    let r = crate::export_svg::export_png(&d, &cx, &png, 96.0, false, None);
    let png_ok = r.is_ok() && std::fs::metadata(&png).map(|m| m.len() > 1000).unwrap_or(false);
    ex_ok &= png_ok;
    ex.push(format!("PNG {}", if png_ok { "ok".to_string() } else { format!("{:?}", r.err()) }));
    let pdf = dir.join("chart.pdf");
    let pages = crate::export_pdf::export_pdf(&[&d], &cx, &crate::export_pdf::PdfOpts::default(), &pdf);
    let pdf_back = std::fs::read(&pdf).ok().and_then(|b| crate::export_pdf::embedded_project(&b)).map(|p| p.diagrams[0].nodes.len()).unwrap_or(0);
    ex_ok &= pages.is_ok() && pdf_back == d.nodes.len();
    ex.push(format!("PDF {:?} page(s), re-imported {} blocks", pages.as_ref().ok(), pdf_back));
    let tiled = crate::export_pdf::export_pdf(&[&d], &cx, &crate::export_pdf::PdfOpts { fit: false, scale: 150.0, page_mm: (210.0, 297.0), ..Default::default() }, &dir.join("tiled.pdf"));
    ex.push(format!("A4 tiled print at 150%: {:?} pages", tiled.as_ref().ok()));
    let pptx = dir.join("chart.pptx");
    let pr = crate::interop::export_pptx(&[&d], &labels, &pptx);
    ex_ok &= pr.is_ok();
    ex.push(format!("PPTX {}", if pr.is_ok() { "ok" } else { "failed" }));
    let proj = dir.join("project.orgm");
    let saved = app.project.save(&proj).is_ok();
    let loaded = Project::load(&proj).map(|p| p.diagrams.len() == app.project.diagrams.len()).unwrap_or(false);
    ex_ok &= saved && loaded;
    ex.push(format!("project save {} / reload {}", saved, loaded));
    let csv = dir.join("staff.csv");
    let csv_n = crate::interop::export_csv(&d, &csv).unwrap_or(0);
    let csv_back = std::fs::read_to_string(&csv).ok().and_then(|s| crate::interop::import_csv(&s, &Style::default()).ok()).map(|x| x.nodes.len()).unwrap_or(0);
    ex_ok &= csv_back == csv_n && csv_n > 0;
    ex.push(format!("CSV {} positions out / {} back in", csv_n, csv_back));
    st.steps.push(step("export", ex_ok, ex.join("; ")));

    // 4. image reconstruction of the rendered chart
    let svg_plain = crate::export_svg::to_svg(&d, &cx, &crate::export_svg::SvgOpts { background: true, embed_data: false, only: None, view: None });
    let rec_res = crate::export_svg::rasterize(&svg_plain, 2.2).map(|img| crate::ocr::flatten(&image::DynamicImage::ImageRgba8(img)));
    match rec_res {
        Ok(img) => {
            let _ = img.save(dir.join("rendered_for_recognition.png"));
            let ocr = app.settings.ocr();
            let t0 = std::time::Instant::now();
            let rec = crate::wizard::Wizard::run_headless(&img, Some(&ocr));
            let secs = t0.elapsed().as_secs_f32();
            let blocks = rec.blocks.iter().filter(|b| !b.text_only).count();
            let want_b = d.nodes.iter().filter(|n| n.shape != ShapeKind::Text).count();
            let want_e = d.edges.len();
            let texts: Vec<String> = rec.blocks.iter().filter(|b| !b.text.is_empty()).take(3).map(|b| b.text.replace('\n', " / ")).collect();
            let rebuilt = crate::wizard::recog_to_diagram(&rec, if rec.looks_like_org { DiagramKind::OrgChart } else { DiagramKind::Flowchart }, 1.0, true, &crate::wizard::DiagramOpts { name: "test".into(), align: true, sizes: false, layout: false, theme: None });
            let ok = blocks as f32 >= want_b as f32 * 0.7 && rec.conns.len() as f32 >= want_e as f32 * 0.5 && !rebuilt.nodes.is_empty();
            st.steps.push(step(
                "reconstruct",
                ok,
                format!(
                    "rendered chart ({}x{} px) → {} of {} blocks, {} connectors (original {}), {} uncertain, org chart detected {}, OCR engine '{}' read: {:?}, {:.1}s",
                    img.width(),
                    img.height(),
                    blocks,
                    want_b,
                    rec.conns.len(),
                    want_e,
                    rec.uncertain_count(),
                    rec.looks_like_org,
                    if rec.ocr_engine.is_empty() { "none" } else { &rec.ocr_engine },
                    texts,
                    secs
                ),
            ));
        }
        Err(e) => st.steps.push(step("reconstruct", false, format!("render failed: {}", e))),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
