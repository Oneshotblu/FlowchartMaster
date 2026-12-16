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
    /// Tab drag tests: unique number of the dragged document, names of the pages before the drag.
    pub tabs: Option<(u64, Vec<String>)>,
    /// `idle_memory`: the program left alone for a while (see `Idle`).
    pub idle: Option<Idle>,
}

/// The program at rest: frames `from..to` with no input; memory at the start of that window and the
/// frames in which the program itself (not this test) asked for another repaint.
pub struct Idle {
    pub from: u64,
    pub to: u64,
    pub mem0: Option<(u64, u64)>,
    pub repaints: u32,
    pub why: Vec<String>,
}

/// (private bytes, working set) of this process; None where Windows cannot tell.
fn process_memory() -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[repr(C)]
        struct Counters {
            cb: u32,
            page_faults: u32,
            peak_working_set: usize,
            working_set: usize,
            quota: [usize; 4],
            pagefile: usize,
            peak_pagefile: usize,
            private: usize,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
            fn K32GetProcessMemoryInfo(process: *mut c_void, c: *mut Counters, cb: u32) -> i32;
        }
        let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, page_faults: 0, peak_working_set: 0, working_set: 0, quota: [0; 4], pagefile: 0, peak_pagefile: 0, private: 0 };
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0;
        return ok.then_some((c.private as u64, c.working_set as u64));
    }
    #[cfg(not(windows))]
    None
}

impl SelfTest {
    pub fn new() -> Self {
        SelfTest { queue: Vec::new(), target: None, steps: Vec::new(), phase: 0, phase_frame: 0, keys: None, tabs: None, idle: None }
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
            // diagnostic: ORGANIGRAM_SHOT_ZOOM=3 shows the drawing at 300 % (zoomed about the canvas centre)
            if app.frame == 60 {
                if let Some(z) = std::env::var("ORGANIGRAM_SHOT_ZOOM").ok().and_then(|v| v.parse::<f32>().ok()) {
                    let factor = z / app.last_view.zoom.max(0.01);
                    app.zoom_at(app.canvas_rect.center(), factor);
                }
            }
            // diagnostic: ORGANIGRAM_SHOT_SELECT=1 selects the first position (=fill: also writes and shows every field)
            if app.frame == 30 {
                if let Some(how) = std::env::var_os("ORGANIGRAM_SHOT_SELECT") {
                    if let Some(id) = app.d().nodes.iter().find(|n| n.org.is_some()).map(|n| n.id) {
                        if how == "fill" {
                            let m = crate::render::EguiMeasure { ctx };
                            if let Some(n) = app.dm().node_mut(id) {
                                if let Some(o) = n.org.as_mut() {
                                    o.title = "Head of\nSales Europe".into();
                                    o.department = "Commercial".into();
                                    o.area = "Sales".into();
                                    o.description = "Runs the team\nand the budget".into();
                                    o.responsibilities = "Targets".into();
                                    o.contact = "ext. 123".into();
                                    o.employment = "Permanent".into();
                                    o.show = Some(OrgShow { title: true, name: true, department: true, area: true, manager: true, description: true, responsibilities: true, contact: true, employment: true, status: true });
                                }
                                n.h = crate::content::fit_height(n, &m, &labels());
                            }
                        }
                        app.select_only(id);
                        // diagnostic: ORGANIGRAM_SHOT_EDIT=1 also opens the in-place editor on it
                        if std::env::var_os("ORGANIGRAM_SHOT_EDIT").is_some() {
                            app.start_edit(id);
                        }
                    }
                }
            }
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
    if let Some(idle) = st.idle.as_mut() {
        if frame >= idle.from && frame < idle.to {
            idle.mem0 = idle.mem0.or_else(process_memory);
            // causes of the previous pass that are not this test's own "keep drawing" request
            let own: Vec<String> = ctx.repaint_causes().iter().filter(|c| !c.file.ends_with("selftest.rs")).map(|c| c.to_string()).collect();
            if !own.is_empty() {
                idle.repaints += 1;
                if idle.why.len() < 3 && !idle.why.contains(&own[0]) {
                    idle.why.push(own[0].clone());
                }
            }
        }
    }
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
            st.phase = 7;
            st.phase_frame = frame + 2;
        }
        7 if frame >= st.phase_frame => {
            // real pointer on a connector: first its middle segment, then one of its ends
            app.switch_to(1);
            st.phase = 8;
            st.phase_frame = frame + 8; // let the canvas draw the other diagram first
        }
        8 if frame >= st.phase_frame => {
            let view = app.last_view;
            let routes = connector_routes(app);
            let pick = app.d().edges.iter().find(|e| routes.get(&e.id).map(|p| crate::canvas::mid_from_point(p, pos2(0.0, 0.0)).is_some()).unwrap_or(false)).map(|e| e.id);
            let mid = pick.and_then(|eid| {
                app.sel.clear();
                app.sel_edges = vec![eid];
                app.edge_handles(&routes, &view).and_then(|h| h.mid).map(|m| (eid, m))
            });
            if let Some((eid, m)) = mid {
                let pts = &routes[&eid];
                let horiz = (pts[1].y - pts[2].y).abs() < 0.5; // middle segment runs sideways: drag up/down
                let toward = if horiz { (pts[3].y - pts[0].y).signum() } else { (pts[3].x - pts[0].x).signum() };
                let by = if horiz { vec2(0.0, 12.0 * toward) } else { vec2(12.0 * toward, 0.0) } * view.zoom.max(0.5);
                st.target = Some((eid, app.d().edge(eid).map(|e| e.mid).unwrap_or(0.5), 0.0, 0.0));
                st.queue.push((frame + 1, ptr_move(m)));
                st.queue.push((frame + 3, ptr_button(m, true)));
                for i in 1..=6 {
                    st.queue.push((frame + 3 + i, ptr_move(m + by * (i as f32 / 6.0))));
                }
                st.queue.push((frame + 10, ptr_button(m + by, false)));
                st.phase = 9;
                st.phase_frame = frame + 14;
            } else {
                st.steps.push(step("pointer_connector", false, "no connector with a movable middle segment found".into()));
                st.phase = 3;
                st.phase_frame = frame + 5;
            }
        }
        9 if frame >= st.phase_frame => {
            let (eid, mid0, ..) = st.target.unwrap_or((0, 0.5, 0.0, 0.0));
            let e = app.d().edge(eid).cloned();
            let mid_ok = e.as_ref().map(|e| (e.mid - mid0).abs() > 0.01 && e.routing == Routing::Orthogonal).unwrap_or(false) && app.undo.len() >= 1;
            st.steps.push(step(
                "pointer_connector_mid",
                mid_ok,
                format!("dragged the middle segment of a selected connector with the mouse: position {:.2} → {:.2}", mid0, e.as_ref().map(|e| e.mid).unwrap_or(-1.0)),
            ));
            // now carry its end onto another block
            let view = app.last_view;
            let routes = connector_routes(app);
            app.sel.clear();
            app.sel_edges = vec![eid];
            let end = app.edge_handles(&routes, &view).map(|h| h.end);
            let target = app.d().nodes.iter().rev().find(|n| !n.shape.is_container() && e.as_ref().map(|e| n.id != e.from && n.id != e.to).unwrap_or(false)).map(|n| (n.id, view.s(pos2(n.x + n.w * 0.5, n.y + n.h * 0.5))));
            if let (Some(end), Some((tid, tp)), Some(e)) = (end, target, e) {
                st.target = Some((eid, e.to as f32, tid as f32, 0.0));
                st.queue.push((frame + 1, ptr_move(end)));
                st.queue.push((frame + 3, ptr_button(end, true)));
                for i in 1..=8 {
                    st.queue.push((frame + 3 + i, ptr_move(end + (tp - end) * (i as f32 / 8.0))));
                }
                st.queue.push((frame + 13, ptr_button(tp, false)));
                st.phase = 10;
                st.phase_frame = frame + 18;
            } else {
                st.steps.push(step("pointer_connector_end", false, "no end handle or target block".into()));
                st.phase = 3;
                st.phase_frame = frame + 5;
            }
        }
        10 if frame >= st.phase_frame => {
            let (eid, old_to, tid, _) = st.target.unwrap_or((0, 0.0, 0.0, 0.0));
            let now = app.d().edge(eid).map(|e| e.to);
            let ok = now == Some(tid as Id) && now != Some(old_to as Id);
            st.steps.push(step("pointer_connector_end", ok, format!("dragged the end handle of a selected connector onto another block with the mouse: it now ends at block {:?} (was {}, target {})", now, old_to as Id, tid as Id)));
            app.undo(); // the two edits, back out (also exercises undo)
            app.undo();
            app.switch_to(0);
            st.phase = 3;
            st.phase_frame = frame + 10;
        }
        3 if frame >= st.phase_frame => {
            let h = app.hud.clone();
            let ok = h.menu && h.toolbar && h.library && h.properties && h.canvas && h.status && h.zoom && h.tabs && h.doc_tabs;
            st.steps.push(step(
                "hud",
                ok,
                format!(
                    "menu bar {}, toolbar {}, shape library {}, properties panel {}, canvas {}, minimap {}, zoom controls {}, pages bar {}, document tabs {}, status bar {}",
                    h.menu, h.toolbar, h.library, h.properties, h.canvas, h.minimap, h.zoom, h.tabs, h.doc_tabs, h.status
                ),
            ));
            // next: drag the tabs with the real pointer (three documents, then the pages)
            app.welcome_look = None;
            for k in 2..=3 {
                app.open_doc(window_project(&format!("T{}", k), 1), None, false);
            }
            st.phase = 20;
            st.phase_frame = frame + 6;
        }
        20 if frame >= st.phase_frame => {
            // grab the first document tab and carry it past the last one
            let r = app.doc_rects.clone();
            if r.len() == 3 {
                let (from, to) = (pos2(r[0].left() + 26.0, r[0].center().y), pos2(r[2].center().x + 12.0, r[2].center().y));
                st.tabs = Some((app.docs[0].uid, Vec::new()));
                st.queue.push((frame + 1, ptr_move(from)));
                st.queue.push((frame + 3, ptr_button(from, true)));
                for i in 1..=12 {
                    st.queue.push((frame + 3 + i, ptr_move(from + (to - from) * (i as f32 / 12.0))));
                }
                st.queue.push((frame + 17, ptr_button(to, false)));
                st.phase = 21;
                st.phase_frame = frame + 22;
            } else {
                st.steps.push(step("tabs_drag", false, format!("expected 3 document tabs on screen, found {}", r.len())));
                st.phase = 24;
            }
        }
        21 if frame >= st.phase_frame => {
            let uid = st.tabs.as_ref().map(|t| t.0).unwrap_or(0);
            let ok = app.docs.len() == 3 && app.docs[2].uid == uid && app.active == 2 && app.project.diagrams.len() == 2;
            st.steps.push(step(
                "tabs_drag",
                ok,
                format!("dragged the first document tab with the mouse past the last one: it is now tab {:?} of {} and active (tab {})", app.docs.iter().position(|d| d.uid == uid), app.docs.len(), app.active + 1),
            ));
            st.phase = 22; // the dragged document has two pages: drag the first page past the second
            st.phase_frame = frame + 4;
        }
        22 if frame >= st.phase_frame => {
            let r = app.page_rects.clone();
            if r.len() == 2 {
                let (from, to) = (pos2(r[0].left() + 26.0, r[0].center().y), pos2(r[1].center().x + 12.0, r[1].center().y));
                st.tabs = Some((app.undo.len() as u64, app.project.diagrams.iter().map(|d| d.name.clone()).collect()));
                st.queue.push((frame + 1, ptr_move(from)));
                st.queue.push((frame + 3, ptr_button(from, true)));
                for i in 1..=12 {
                    st.queue.push((frame + 3 + i, ptr_move(from + (to - from) * (i as f32 / 12.0))));
                }
                st.queue.push((frame + 17, ptr_button(to, false)));
                st.phase = 23;
                st.phase_frame = frame + 22;
            } else {
                st.steps.push(step("pages_drag", false, format!("expected 2 page tabs on screen, found {}", r.len())));
                st.phase = 24;
            }
        }
        23 if frame >= st.phase_frame => {
            let before = st.tabs.as_ref().map(|t| t.1.clone()).unwrap_or_default();
            let undo0 = st.tabs.as_ref().map(|t| t.0 as usize).unwrap_or(0);
            let after: Vec<String> = app.project.diagrams.iter().map(|d| d.name.clone()).collect();
            let ok = before.len() == 2 && after == vec![before[1].clone(), before[0].clone()] && app.cur == 1 && app.undo.len() == undo0 + 1;
            st.steps.push(step("pages_drag", ok, format!("dragged the first page tab with the mouse past the second: {:?} → {:?}, still the page being edited (page {}), one undo step ({} → {})", before, after, app.cur + 1, undo0, app.undo.len())));
            st.phase = 24;
        }
        24 if st.idle.is_none() => {
            // leave the program alone, a block selected, and watch memory and repaints
            app.notice = None;
            app.editing = None;
            if let Some(id) = app.d().nodes.first().map(|n| n.id) {
                app.select_only(id);
            }
            st.idle = Some(Idle { from: frame + 60, to: frame + 360, mem0: None, repaints: 0, why: Vec::new() });
        }
        24 if st.idle.as_ref().map(|i| frame >= i.to).unwrap_or(true) => {
            if let Some(idle) = st.idle.take() {
                let frames = idle.to - idle.from;
                let (grow_private, grow_ws, detail_mem) = match (idle.mem0, process_memory()) {
                    (Some((p0, w0)), Some((p1, w1))) => {
                        let mb = |b: u64| b as f64 / 1048576.0;
                        (p1.saturating_sub(p0), w1.saturating_sub(w0), format!("private memory {:.1} → {:.1} MB, working set {:.1} → {:.1} MB", mb(p0), mb(p1), mb(w0), mb(w1)))
                    }
                    _ => (0, 0, "memory not readable here".into()),
                };
                // at rest the program must not draw again by itself, nor keep growing
                let ok = idle.repaints <= (frames / 20) as u32 && grow_private < 6 * 1048576 && grow_ws < 12 * 1048576;
                st.steps.push(step(
                    "idle_memory",
                    ok,
                    format!(
                        "left alone for {} frames with a block selected and {} tabs open: {}; the program asked for a new frame in {} of them{}; undo steps {}, pictures kept {}",
                        frames,
                        app.docs.len(),
                        detail_mem,
                        idle.repaints,
                        if idle.why.is_empty() { String::new() } else { format!(" ({})", idle.why.join(" | ")) },
                        app.undo.len(),
                        app.textures.len()
                    ),
                ));
            }
            let win = window_checks(app);
            st.steps.extend(win);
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
    let edit = edit_checks(app);
    st.steps.extend(edit);

    // 2b. update version comparison and installer file names
    let (upd_ok, upd_detail) = crate::update::selftest();
    st.steps.push(step("update", upd_ok, upd_detail));
    // 2c. installation folders, old installation detection and what is removed (test folders only)
    let (inst_ok, inst_detail) = crate::update::selftest_install(&std::env::temp_dir().join(format!("fm_install_selftest_{}", std::process::id())));
    st.steps.push(step("install", inst_ok, inst_detail));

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

/// Editor checks (recurring-distance snap, connector editing, copy format, deleting), measured on
/// scratch diagrams. The real project, selection and undo history are put back afterwards.
fn edit_checks(app: &mut App) -> Vec<serde_json::Value> {
    use crate::geometry::routed_edges;
    use crate::render::View;
    use eframe::egui::Rect;
    use std::collections::HashMap;
    let saved = (
        app.project.diagrams.clone(),
        app.cur,
        app.undo.clone(),
        app.redo.clone(),
        app.sel.clone(),
        app.sel_edges.clone(),
        app.dirty,
        app.last_undo.clone(),
        app.format_clip.clone(),
        app.edge_clip.clone(),
        app.canvas_rect,
        app.last_view,
        app.settings.show_guides,
    );
    let mut steps = Vec::new();
    let node = |x: f32, y: f32| Node { shape: ShapeKind::Rect, x, y, w: 100.0, h: 60.0, ..Default::default() };
    let org = |x: f32, y: f32| Node { shape: ShapeKind::OrgCard, x, y, w: 100.0, h: 60.0, org: Some(OrgData::default()), ..Default::default() };
    let edge = |from: Id, to: Id, routing: Routing| Edge { from, to, routing, ..Default::default() };
    let scratch = |app: &mut App, d: Diagram| {
        app.project.diagrams = vec![d];
        app.cur = 0;
        app.sel.clear();
        app.sel_edges.clear();
        app.undo.clear();
        app.redo.clear();
        app.dist_marks.clear();
    };
    let routes_of = |app: &App| -> HashMap<Id, Vec<Pos2>> { routed_edges(app.d()).into_iter().map(|(i, ed)| (i, ed.route)).collect() };
    let view = View { origin: pos2(0.0, 0.0), zoom: 1.0 };
    app.settings.show_guides = true;
    app.canvas_rect = Rect::from_min_size(pos2(-500.0, -500.0), vec2(3000.0, 3000.0));
    app.last_view = view;

    // 1. snapping onto a distance that already recurs, horizontal and vertical
    let mut d = Diagram::new("snap", DiagramKind::Flowchart);
    d.snap = false;
    d.add_node(node(0.0, 0.0));
    d.add_node(node(140.0, 0.0)); // 40 to the right of the first
    d.add_node(node(0.0, 100.0)); // 40 below the first
    let m = d.add_node(node(300.0, 0.0));
    let v = d.add_node(node(0.0, 260.0));
    scratch(app, d);
    let hdv = app.snap_move(&[(m, 300.0, 0.0)], m, vec2(-17.0, 0.0), 1.0, false); // gap to b is 43
    let hm = app.dist_marks.clone();
    app.dist_marks.clear();
    let vdv = app.snap_move(&[(v, 0.0, 260.0)], v, vec2(0.0, -57.0), 1.0, false); // gap to c is 43
    let vm = app.dist_marks.clone();
    app.dist_marks.clear();
    let alt = app.snap_move(&[(m, 300.0, 0.0)], m, vec2(-17.0, 0.0), 1.0, true);
    let alt_marks = app.dist_marks.len();
    // an alignment guide closer than the distance wins: f lines up with m's left edge one unit away
    app.dm().add_node(node(284.0, 200.0));
    let gdv = app.snap_move(&[(m, 300.0, 0.0)], m, vec2(-17.0, 0.0), 1.0, false);
    let g_marks = app.dist_marks.len();
    let ok = (hdv.x + 20.0).abs() < 0.01
        && hdv.y.abs() < 0.01
        && hm.len() == 2
        && hm.iter().all(|k| k.horiz && ((k.to - k.from) - 40.0).abs() < 0.01)
        && (vdv.y + 60.0).abs() < 0.01
        && vm.len() == 2
        && vm.iter().all(|k| !k.horiz && ((k.to - k.from) - 40.0).abs() < 0.01)
        && (alt.x + 17.0).abs() < 0.01
        && alt_marks == 0
        && (gdv.x + 16.0).abs() < 0.01
        && g_marks == 0;
    steps.push(step(
        "snap_distances",
        ok,
        format!(
            "gap 43 next to a 40 gap: horizontal dv.x {:.1} (want -20) with {} marks, vertical dv.y {:.1} (want -60) with {} marks; Alt keeps {:.1} with {} marks; a closer guide wins: dv.x {:.1} (want -16), {} marks",
            hdv.x,
            hm.len(),
            vdv.y,
            vm.len(),
            alt.x,
            alt_marks,
            gdv.x,
            g_marks
        ),
    ));

    // 2. connectors: handles for orthogonal and straight ones, drag, reconnect, locked, aligned ends, panel edits (curved: 2b)
    let mut d = Diagram::new("edges", DiagramKind::Flowchart);
    let a = d.add_node(node(0.0, 0.0));
    let b = d.add_node(node(200.0, 200.0));
    let c = d.add_node(node(0.0, 300.0)); // straight below a
    let f = d.add_node(node(500.0, 0.0));
    let e1 = d.add_edge(edge(a, b, Routing::Orthogonal));
    let e2 = d.add_edge(edge(a, c, Routing::Orthogonal));
    scratch(app, d);
    let mut det = Vec::new();
    let mut ok = true;
    for r in [Routing::Orthogonal, Routing::Straight] {
        app.dm().edge_mut(e1).unwrap().routing = r;
        app.dm().edge_mut(e1).unwrap().mid = 0.5;
        app.sel.clear();
        app.sel_edges = vec![e1];
        let routes = routes_of(app);
        let h = app.edge_handles(&routes, &view);
        let has = h.as_ref().map(|h| h.mid.is_some()).unwrap_or(false);
        let u0 = app.undo.len();
        let moved = app.edge_mid_drag(e1, &routes, pos2(150.0, 100.0), false);
        let after = app.d().edge(e1).cloned().unwrap();
        let good = has && moved && after.routing == Routing::Orthogonal && (after.mid - 0.2857).abs() < 0.01 && app.undo.len() == u0 + 1;
        app.undo();
        let back = app.d().edge(e1).map(|e| e.routing == r && (e.mid - 0.5).abs() < 1e-6).unwrap_or(false);
        ok &= good && back;
        det.push(format!("{:?}: handle {}, drag {} → mid {:.2}, one undo step {}, undo restores {}", r, has, moved, after.mid, app.undo.len() == u0, back));
    }
    // aligned ends: no middle segment, no change, no undo step, no NaN
    app.sel_edges = vec![e2];
    let routes = routes_of(app);
    let none = app.edge_handles(&routes, &view).map(|h| h.mid.is_none()).unwrap_or(false);
    let u0 = app.undo.len();
    let moved = app.edge_mid_drag(e2, &routes, pos2(30.0, 100.0), false);
    let fine = app.d().edge(e2).map(|e| e.mid.is_finite() && (e.mid - 0.5).abs() < 1e-6).unwrap_or(false);
    ok &= none && !moved && fine && app.undo.len() == u0;
    det.push(format!("aligned ends: no handle {}, drag refused {}, mid untouched {}", none, !moved, fine));
    // locked: no handles, no drag, no reconnection
    app.dm().edge_mut(e1).unwrap().locked = true;
    app.sel_edges = vec![e1];
    let routes = routes_of(app);
    let l_ok = app.edge_handles(&routes, &view).is_none() && !app.edge_mid_drag(e1, &routes, pos2(150.0, 100.0), false) && !app.reconnect_edge(e1, false, f);
    app.dm().edge_mut(e1).unwrap().locked = false;
    ok &= l_ok;
    det.push(format!("locked connector untouched {}", l_ok));
    // reconnect an end onto another block, then undo; own ends are refused
    let u0 = app.undo.len();
    let r1 = app.reconnect_edge(e1, false, f);
    let moved_to = app.d().edge(e1).map(|e| e.to == f && e.to_side == Side::Auto).unwrap_or(false);
    app.undo();
    let restored = app.d().edge(e1).map(|e| e.to == b).unwrap_or(false);
    let refused = !app.reconnect_edge(e1, true, b) && !app.reconnect_edge(e1, false, b) && !app.reconnect_edge(e1, false, a);
    ok &= r1 && moved_to && restored && refused && app.undo.len() == u0;
    det.push(format!("end dropped on another block {}, undo {}, own ends refused {}", r1 && moved_to, restored, refused));
    // a reporting line cannot be reconnected into a cycle
    let mut d = Diagram::new("org", DiagramKind::OrgChart);
    let (x, y, z) = (d.add_node(org(0.0, 0.0)), d.add_node(org(0.0, 150.0)), d.add_node(org(0.0, 300.0)));
    let xy = d.add_edge(Edge { from: x, to: y, kind: EdgeKind::Hierarchy, ..Default::default() });
    d.add_edge(Edge { from: y, to: z, kind: EdgeKind::Hierarchy, ..Default::default() });
    scratch(app, d);
    let cyc = !app.reconnect_edge(xy, true, z) && app.d().edge(xy).map(|e| e.from == x).unwrap_or(false);
    ok &= cyc;
    det.push(format!("cycle refused {}", cyc));
    // the connector panel: one undo step for all selected connectors, sides and mid included
    let mut d = Diagram::new("panel", DiagramKind::Flowchart);
    let (a, b, c) = (d.add_node(node(0.0, 0.0)), d.add_node(node(200.0, 200.0)), d.add_node(node(400.0, 0.0)));
    let (p1, p2) = (d.add_edge(edge(a, b, Routing::Orthogonal)), d.add_edge(edge(b, c, Routing::Straight)));
    scratch(app, d);
    app.sel_edges = vec![p1, p2];
    let first = app.d().edge(p1).cloned().unwrap();
    let mut ed = first.clone();
    ed.color = [200, 30, 30, 255];
    ed.from_side = Side::Left;
    ed.mid = 0.7;
    app.apply_edge_edit(&first, ed);
    let both = [p1, p2].iter().all(|i| app.d().edge(*i).map(|e| e.color == [200, 30, 30, 255] && e.from_side == Side::Left && (e.mid - 0.7).abs() < 1e-6).unwrap_or(false));
    let one_step = app.undo.len() == 1;
    app.undo();
    let reverted = [p1, p2].iter().all(|i| app.d().edge(*i).map(|e| e.color == first.color && e.from_side == Side::Auto).unwrap_or(false));
    ok &= both && one_step && reverted;
    det.push(format!("panel edit reaches every selected connector {}, one undo step {}, undo {}", both, one_step, reverted));
    steps.push(step("connectors", ok, det.join("; ")));

    // 2b. a curved connector: `mid` is its bend (0.5 = the classic curve) and its handle changes it, staying curved
    {
        use crate::geometry::{anchor, auto_sides, route_edge, side_dir};
        let mut d = Diagram::new("curve", DiagramKind::Flowchart);
        let (a, b) = (d.add_node(node(0.0, 0.0)), d.add_node(node(200.0, 200.0)));
        let ec = d.add_edge(edge(a, b, Routing::Curved));
        scratch(app, d);
        app.sel_edges = vec![ec];
        let (na, nb, e0) = (app.d().node(a).cloned().unwrap(), app.d().node(b).cloned().unwrap(), app.d().edge(ec).cloned().unwrap());
        let (s0, s1) = auto_sides(&na, &nb, &e0, app.d().layout.direction);
        let (p0, p3) = (anchor(&na, s0), anchor(&nb, s1));
        let k = ((p3 - p0).length() * 0.4).max(20.0); // the curve before `mid` was used
        let (c1, c2) = (p0 + side_dir(s0) * k, p3 + side_dir(s1) * k);
        let classic = |t: f32| (p0.to_vec2() * (1.0 - t).powi(3) + c1.to_vec2() * (3.0 * (1.0 - t).powi(2) * t) + c2.to_vec2() * (3.0 * (1.0 - t) * t * t) + p3.to_vec2() * t.powi(3)).to_pos2();
        let bend = |r: &[Pos2]| r.iter().map(|p| ((*p - p0).x * (p3 - p0).y - (*p - p0).y * (p3 - p0).x).abs() / (p3 - p0).length()).fold(0.0, f32::max);
        let routes = routes_of(app);
        let r0 = routes[&ec].clone();
        let same = r0.len() == 25 && (0..=24).all(|i| (r0[i] - classic(i as f32 / 24.0)).length() < 0.01);
        let handle_on_curve = app.edge_handles(&routes, &view).and_then(|h| h.mid).map(|m| (m - r0[6]).length() < 0.01).unwrap_or(false);
        let spot = |app: &App, mid: f32| route_edge(app.d(), &Edge { mid, ..app.d().edge(ec).cloned().unwrap() }).map(|v| v[6]).unwrap();
        let u0 = app.undo.len();
        let moved = app.edge_mid_drag(ec, &routes, spot(app, 0.8), false);
        let e = app.d().edge(ec).cloned().unwrap();
        let follows = moved && e.routing == Routing::Curved && (e.mid - 0.8).abs() < 0.01 && app.undo.len() == u0 + 1;
        let (b0, b1) = (bend(&r0), bend(&routes_of(app)[&ec]));
        let stronger = b1 > b0 * 1.4; // bend grows with mid: 0.8 / 0.5 = 1.6
        let routes = routes_of(app);
        app.edge_mid_drag(ec, &routes, pos2(1e5, 1e5), true); // far past the end: clamped, no new undo step
        let far = app.d().edge(ec).map(|e| e.mid.is_finite() && e.mid <= 0.95 + 1e-6 && e.mid > 0.9).unwrap_or(false) && app.undo.len() == u0 + 1;
        app.undo();
        let back = app.d().edge(ec).map(|e| e.routing == Routing::Curved && (e.mid - 0.5).abs() < 1e-6).unwrap_or(false);
        // orthogonal and straight ones keep turning orthogonal (step above); the same drag on a curve must not
        steps.push(step(
            "curved_connector",
            same && handle_on_curve && follows && stronger && far && back,
            format!(
                "default curve identical to the old one {}, handle on the curve {}, dragging it sets mid 0.80 and keeps the connector curved with one undo step {}, bend {:.1} → {:.1} {}, far drag clamped {}, undo restores {}",
                same, handle_on_curve, follows, b0, b1, stronger, far, back
            ),
        ));
    }

    // 2c. typing in a position block: one field for each field shown, one undo step, the block grows to fit
    {
        let sep = crate::canvas::FIELD_SEP;
        let mut d = Diagram::new("inline", DiagramKind::OrgChart);
        let o0 = OrgData { title: "Head".into(), name: "Ann".into(), department: "Sales".into(), description: "one".into(), show: Some(OrgShow { description: true, ..OrgShow::default() }), ..Default::default() };
        let p = d.add_node(Node { shape: ShapeKind::OrgCard, w: 160.0, h: 70.0, org: Some(o0.clone()), ..Default::default() });
        let t = d.add_node(Node { shape: ShapeKind::Rect, x: 300.0, w: 100.0, h: 40.0, text: "x".into(), ..Default::default() });
        scratch(app, d);
        app.start_edit(p);
        let offered = app.editing.as_ref().map(|e| e.text.split(sep).map(String::from).collect::<Vec<_>>()) == Some(vec!["Head".into(), "Ann".into(), "one".into()]); // department is not shown: not offered
        app.editing.as_mut().unwrap().text = format!("Boss{sep}Bob{sep}a\nb\nc\nd\ne\nf");
        let h0 = app.d().node(p).unwrap().h;
        app.commit_edit();
        let n = app.d().node(p).cloned().unwrap();
        let o = n.org.clone().unwrap();
        let kept = o.title == "Boss" && o.name == "Bob" && o.description == "a\nb\nc\nd\ne\nf" && o.department == "Sales";
        let grew = n.h > h0 + 10.0;
        let one = app.undo.len() == 1 && app.editing.is_none();
        app.undo();
        let back = app.d().node(p).map(|n| n.h == h0 && n.org.as_ref() == Some(&o0)).unwrap_or(false);
        // a plain block grows with its text, never shrinks
        app.start_edit(t);
        app.editing.as_mut().unwrap().text = "l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8".into();
        let ht0 = app.d().node(t).unwrap().h;
        app.commit_edit();
        let tall = app.d().node(t).map(|n| n.h > ht0 + 20.0 && n.text.starts_with("l1")).unwrap_or(false);
        let ht1 = app.d().node(t).unwrap().h;
        app.start_edit(t);
        app.editing.as_mut().unwrap().text = "x".into();
        app.commit_edit();
        let keeps = app.d().node(t).map(|n| n.h == ht1 && n.text == "x").unwrap_or(false);
        // no field shown: role and name are still offered
        app.dm().node_mut(p).unwrap().org.as_mut().unwrap().show = Some(OrgShow { title: false, name: false, ..OrgShow::default() });
        app.start_edit(p);
        let fallback = app.editing.as_ref().map(|e| e.text.split(sep).count() == 2).unwrap_or(false);
        app.editing = None;
        steps.push(step(
            "inline_edit_org",
            offered && kept && grew && one && back && tall && keeps && fallback,
            format!(
                "fields offered are the shown ones {}, multi-line values land in their own field and the hidden one is untouched {}, block grew {} ({:.0} → {:.0}), one undo step {}, undo restores {}; plain block grows {} and never shrinks {}; nothing shown still offers role and name {}",
                offered, kept, grew, h0, n.h, one, back, tall, keeps, fallback
            ),
        ));
    }

    // 3. a layout keeps the hand-made shape of connectors whose blocks did not move
    let mut d = Diagram::new("keep", DiagramKind::OrgChart);
    let (p, k1, k2) = (d.add_node(org(0.0, 0.0)), d.add_node(org(0.0, 150.0)), d.add_node(org(200.0, 150.0)));
    let ea = d.add_edge(Edge { from: p, to: k1, kind: EdgeKind::Hierarchy, ..Default::default() });
    let eb = d.add_edge(Edge { from: p, to: k2, kind: EdgeKind::Hierarchy, ..Default::default() });
    d.layout.algo = LayoutAlgo::TreeBalanced;
    crate::layout::tree_layout(&mut d, false, None);
    d.edge_mut(ea).unwrap().mid = 0.8;
    d.edge_mut(eb).unwrap().mid = 0.3;
    crate::layout::relayout_around(&mut d, p);
    let still = (d.edge(ea).unwrap().mid - 0.8).abs() < 1e-6 && (d.edge(eb).unwrap().mid - 0.3).abs() < 1e-6;
    // one block pushed down by hand: its own connector starts over, the other keeps its place
    d.node_mut(k2).unwrap().y += 50.0;
    crate::layout::relayout_around(&mut d, p);
    let split = (d.edge(ea).unwrap().mid - 0.8).abs() < 1e-6 && (d.edge(eb).unwrap().mid - 0.5).abs() < 1e-6;
    steps.push(step("layout_keeps_connectors", still && split, format!("local re-layout with nothing moved keeps both manual positions {}; after one block moved, its connector restarts and the other keeps its place {}", still, split)));

    // 4. copy format: blocks, texts, groups, lanes and connectors
    let mut d = Diagram::new("fmt", DiagramKind::Flowchart);
    let mut r = node(0.0, 0.0);
    r.style.fill = [200, 20, 20, 255];
    r.style.border_width = 4.0;
    let r = d.add_node(r);
    let t = d.add_node(Node { shape: ShapeKind::Text, x: 200.0, y: 0.0, w: 100.0, h: 30.0, ..Default::default() });
    let g = d.add_node(Node { shape: ShapeKind::Container, x: 0.0, y: 200.0, w: 300.0, h: 200.0, ..Default::default() });
    let l = d.add_node(Node { shape: ShapeKind::Swimlane, x: 400.0, y: 200.0, w: 200.0, h: 400.0, ..Default::default() });
    let (ea, eb) = (d.add_edge(Edge { from: r, to: t, ..Default::default() }), d.add_edge(Edge { from: t, to: r, label: "keep".into(), ..Default::default() }));
    {
        let e = d.edge_mut(ea).unwrap();
        e.color = [10, 160, 40, 255];
        e.width = 4.0;
        e.dash = Dash::Dashed;
        e.start_arrow = ArrowKind::Circle;
        e.end_arrow = ArrowKind::Diamond;
        e.routing = Routing::Curved;
    }
    scratch(app, d);
    app.format_clip = None;
    app.edge_clip = None;
    app.sel = vec![r];
    app.copy_format();
    app.sel = vec![t, g, l];
    let can = app.can_paste_format();
    app.paste_formats();
    let want = app.d().node(r).unwrap().style.clone();
    let nodes_ok = [t, g, l].iter().all(|i| app.d().node(*i).map(|n| n.style == want).unwrap_or(false));
    let steps_n = app.undo.len();
    app.sel.clear();
    app.sel_edges = vec![ea];
    app.copy_format();
    app.sel_edges = vec![eb];
    app.paste_formats();
    let (x, y) = (app.d().edge(ea).unwrap().clone(), app.d().edge(eb).unwrap().clone());
    let edge_ok = y.color == x.color && y.width == x.width && y.dash == x.dash && y.start_arrow == x.start_arrow && y.end_arrow == x.end_arrow && y.routing == x.routing && y.label == "keep" && y.from == t && y.to == r;
    let edge_steps = app.undo.len() - steps_n;
    app.format_clip = None;
    app.sel = vec![t];
    app.sel_edges.clear();
    let no_cross = !app.can_paste_format(); // a connector format is not offered for blocks
    ok = can && nodes_ok && steps_n == 1 && edge_ok && edge_steps == 1 && no_cross;
    steps.push(step(
        "copy_format",
        ok,
        format!("block format onto text, group and lane {} ({} undo step), connector format (colour, width, dash, arrows, routing) onto another connector {} ({} undo step), not offered across kinds {}", nodes_ok, steps_n, edge_ok, edge_steps, no_cross),
    ));

    // 5. deleting a linked block removes only it and its connectors: nothing is reconnected or moved
    let mut d = Diagram::new("del", DiagramKind::OrgChart);
    let (p, k1, k2, g) = (d.add_node(org(0.0, 0.0)), d.add_node(org(0.0, 150.0)), d.add_node(org(250.0, 150.0)), d.add_node(org(0.0, 300.0)));
    for (f, t) in [(p, k1), (p, k2), (k1, g)] {
        d.add_edge(Edge { from: f, to: t, kind: EdgeKind::Hierarchy, ..Default::default() });
    }
    d.layout.auto = true;
    d.node_mut(g).unwrap().x = 77.0; // hand-placed: a re-layout would move it
    scratch(app, d);
    let pos = |app: &App| [p, k2, g].map(|i| app.d().node(i).map(|n| (n.x, n.y)).unwrap_or((f32::NAN, f32::NAN)));
    let before = pos(app);
    app.sel = vec![k1];
    app.delete_selection();
    let after = pos(app);
    let d = app.d();
    let gone = d.node(k1).is_none() && d.nodes.len() == 3 && d.edges.len() == 1 && d.parent_of(g).is_none() && d.parent_of(k2) == Some(p);
    let still = before == after;
    let one = app.undo.len() == 1;
    app.undo();
    let back = app.d().nodes.len() == 4 && app.d().edges.len() == 3;
    steps.push(step(
        "delete_in_place",
        gone && still && one && back,
        format!("deleted block and its 2 connectors only {}, no re-link and the others stay put {}, one undo step {}, undo restores all {}", gone, still, one, back),
    ));

    app.project.diagrams = saved.0;
    app.cur = saved.1;
    app.undo = saved.2;
    app.redo = saved.3;
    app.sel = saved.4;
    app.sel_edges = saved.5;
    app.dirty = saved.6;
    app.last_undo = saved.7;
    app.format_clip = saved.8;
    app.edge_clip = saved.9;
    app.canvas_rect = saved.10;
    app.last_view = saved.11;
    app.settings.show_guides = saved.12;
    app.dist_marks.clear();
    steps
}

/// Connector routes as drawn now (for the pointer tests).
fn connector_routes(app: &App) -> std::collections::HashMap<Id, Vec<Pos2>> {
    crate::geometry::routed_edges(app.d()).into_iter().map(|(i, ed)| (i, ed.route)).collect()
}

/// A scratch project: one flowchart page with `nodes` blocks.
fn window_project(name: &str, nodes: usize) -> Project {
    let mut d = Diagram::new(name, DiagramKind::Flowchart);
    for i in 0..nodes {
        d.add_node(Node { shape: ShapeKind::Rect, x: i as f32 * 150.0, y: 0.0, w: 100.0, h: 60.0, ..Default::default() });
    }
    let mut p = Project::default();
    p.meta.name = name.into();
    p.diagrams = vec![d];
    p
}

/// Window features, measured on scratch documents and a scratch folder: one instance at a time,
/// document tabs and pages, "saved" confirmations, recovery per tab. Runs last: it leaves the tabs changed.
fn window_checks(app: &mut App) -> Vec<serde_json::Value> {
    let mut steps = Vec::new();
    let dir = std::env::temp_dir().join(format!("organigram_window_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let proj = window_project;

    // ---- 2. one instance: the second claim of a name is refused, a hand-over arrives whole, once
    let name = format!("Local\\FlowchartMaster.SelfTest.{}", std::process::id());
    let first = crate::single::claim(&name);
    let second = !crate::single::claim(&name);
    let rdir = dir.join("requests");
    let (fa, fb) = (dir.join("a.orgm"), dir.join("b.orgm"));
    let sent = crate::single::send_request(&rdir, &[fa.clone(), fb.clone()]).is_ok() && crate::single::send_request(&rdir, &[]).is_ok();
    let got = crate::single::take_requests(&rdir);
    let handed = got.as_ref().map(|g| *g == vec![fa.clone(), fb.clone()]).unwrap_or(false);
    let emptied = crate::single::take_requests(&rdir).is_none();
    let wins = crate::single::windows_of(std::process::id()).len();
    let found_window = cfg!(not(windows)) || wins >= 1;
    steps.push(step(
        "single_instance",
        first && second && sent && handed && emptied && found_window,
        format!(
            "named mutex: first claim {}, second refused {}; hand-over of 2 files + a request without files arrives in order {} and is taken once {}; own window found for bringing it forward ({} found). Check runs never claim the real mutex (main.rs: Normal mode only)",
            first, second, handed, emptied, wins
        ),
    ));

    // ---- 3. document tabs (start from the one active tab: the pointer tests opened more)
    while app.docs.len() > 1 {
        let last = app.docs.len() - 1;
        app.close_doc(if last == app.active { last - 1 } else { last });
    }
    app.welcome_look = None;
    let n0 = app.docs.len();
    let uid_a = app.docs[app.active].uid;
    app.push_undo(""); // A: modified, one undo step
    let a_undo = app.undo.len();
    app.open_doc(proj("B", 2), None, false); // A has content and is modified: B gets a tab of its own
    let tab_b = app.docs.len() == n0 + 1 && app.active == n0 && app.project.meta.name == "B";
    app.push_undo("");
    app.dm().add_node(Node { shape: ShapeKind::Rect, x: 400.0, y: 0.0, w: 100.0, h: 60.0, ..Default::default() });
    let b_undo = app.undo.len();
    app.switch_doc(0);
    let a_kept = app.undo.len() == a_undo && app.dirty && app.project.meta.name != "B" && app.docs[app.active].uid == uid_a;
    app.switch_doc(1);
    let b_kept = app.undo.len() == b_undo && app.dirty && app.d().nodes.len() == 3 && app.project.meta.name == "B";
    // File > New twice: the untouched blank one is replaced, not piled up
    app.perform(PendingAction::New);
    let blank_tab = app.docs.len() == n0 + 2 && app.active == n0 + 1;
    let count = app.docs.len();
    app.open_doc(proj("C", 1), None, false);
    let replaced = app.docs.len() == count && app.project.meta.name == "C";
    // a file that is already open: its own tab comes forward
    app.switch_doc(1);
    let path_b = dir.join("b-file.orgm");
    let saved_b = app.save_to(&path_b) && !app.dirty && app.path.as_deref() == Some(path_b.as_path());
    app.switch_doc(2);
    let count = app.docs.len();
    app.open_path(&path_b);
    let same = app.docs.len() == count && app.active == 1 && app.project.meta.name == "B";
    // order by dragging: A (first) to the end; the active tab stays the active one
    let uids: Vec<u64> = app.docs.iter().map(|d| d.uid).collect();
    app.move_doc(0, 2);
    let order: Vec<u64> = app.docs.iter().map(|d| d.uid).collect();
    let moved = order == vec![uids[1], uids[2], uids[0]] && app.active == 0 && app.project.meta.name == "B";
    // pages: three diagrams, the last dragged to the front; one undo step puts it back
    app.add_diagram(Diagram::new("P2", DiagramKind::Flowchart));
    app.add_diagram(Diagram::new("P3", DiagramKind::Flowchart));
    let names = |a: &App| a.project.diagrams.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
    let before = names(app);
    app.move_page(2, 0);
    let after = names(app);
    let page_moved = after == vec!["P3".to_string(), before[0].clone(), "P2".to_string()] && app.cur == 0 && app.d().name == "P3";
    app.undo();
    let page_back = names(app) == before;
    // closing: a modified tab asks first (and becomes the active one), a clean one just goes
    app.dirty = false; // B is saved
    let uid_c = app.docs[1].uid;
    let n_close = app.docs.len();
    app.request(PendingAction::CloseDoc(uid_c));
    let clean_close = app.docs.len() == n_close - 1 && matches!(app.dialog, Dialog::None);
    app.request(PendingAction::CloseDoc(uid_a));
    let asks = matches!(&app.dialog, Dialog::ConfirmDiscard(PendingAction::CloseDoc(u)) if *u == uid_a) && app.docs[app.active].uid == uid_a;
    app.dialog = Dialog::None;
    // leaving: every modified tab is asked, one after the other; nothing is lost on the way
    app.switch_doc(0); // B is modified again: two modified tabs now
    app.mark_dirty();
    app.request(PendingAction::Quit);
    let first_ask = matches!(app.dialog, Dialog::ConfirmDiscard(PendingAction::Quit)) && !app.allow_close;
    let first_uid = app.docs[app.active].uid;
    app.dialog = Dialog::None;
    app.quit_skip.push(first_uid); // "discard" on that one
    app.after_confirm(PendingAction::Quit);
    let second_ask = matches!(app.dialog, Dialog::ConfirmDiscard(PendingAction::Quit)) && app.docs[app.active].uid != first_uid && !app.allow_close;
    let still_open = app.docs.iter().any(|d| d.uid == first_uid);
    let second_uid = app.docs[app.active].uid;
    app.dialog = Dialog::None;
    app.quit_skip.push(second_uid);
    app.after_confirm(PendingAction::Quit);
    let leaves = app.allow_close && matches!(app.dialog, Dialog::None);
    app.allow_close = false;
    app.quit_skip.clear();
    steps.push(step(
        "tabs",
        tab_b && a_kept && b_kept && blank_tab && replaced && saved_b && same && moved && page_moved && page_back && clean_close && asks && first_ask && second_ask && still_open && leaves,
        format!(
            "File > New / open gives each file its own tab {}; each tab keeps its undo history and modified state {}/{}; an untouched blank tab is replaced {} (second New adds {}); an open file just comes forward {} (saved {}); drag order keeps the active tab {}; pages dragged {} and undone {}; closing: clean tab goes {}, modified tab asks first {}; leaving asks tab after tab {}/{}, discarded tabs stay open meanwhile {}, then it leaves {}",
            tab_b, a_kept, b_kept, replaced, blank_tab, same, saved_b, moved, page_moved, page_back, clean_close, asks, first_ask, second_ask, still_open, leaves
        ),
    ));

    // ---- 4. save confirmations
    let a_t = 100.0;
    app.now = a_t;
    let doc_path = dir.join("confirm.orgm");
    app.switch_doc(0);
    app.mark_dirty();
    let saved = app.save_to(&doc_path);
    let n = app.notice.clone();
    let text_ok = n.as_ref().map(|n| n.title == crate::i18n::t("misc.saved") && n.detail.contains("confirm.orgm") && n.detail.contains(':') && n.time == a_t).unwrap_or(false);
    let shown = app.notice_visible(a_t + 0.1) && app.notice_visible(a_t + 3.9);
    let gone = !app.notice_visible(a_t + 4.1);
    // automatic save on the file: "Salvataggio automatico" with the same box
    app.notice = None;
    app.now = 200.0;
    app.mark_dirty();
    let auto_dir = dir.join("recovery");
    app.recovery = Some(crate::settings::Recovery::in_dir(auto_dir.clone()));
    app.autosave_all();
    let auto_ok = !app.dirty
        && app.notice.as_ref().map(|n| n.title == crate::i18n::t("misc.autosaved") && n.detail.contains("confirm.orgm") && n.time == 200.0).unwrap_or(false)
        && !auto_dir.join(format!("autosave-{}.orgm", app.docs[app.active].uid)).exists();
    // recovery keeps one copy per modified tab (the file-less ones), and gives them all back after a crash
    app.switch_doc(1);
    app.path = None;
    app.mark_dirty();
    let (uid_x, uid_y) = (app.docs[1].uid, app.docs[0].uid);
    app.switch_doc(0);
    app.path = None;
    app.mark_dirty();
    app.autosave_all();
    let files = [uid_x, uid_y].iter().filter(|u| auto_dir.join(format!("autosave-{}.orgm", u)).exists()).count();
    let _ = std::fs::write(auto_dir.join("session.lock"), "x");
    let mut later = crate::settings::Recovery::in_dir(auto_dir.clone());
    let back = later.start().len();
    later.drop_old();
    let cleaned = std::fs::read_dir(&auto_dir).map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("autosave")).count()).unwrap_or(9) == 0;
    app.recovery = None;
    steps.push(step(
        "save_notice",
        saved && text_ok && shown && gone && auto_ok && files == 2 && back == 2 && cleaned,
        format!(
            "Save: green box with title, file name and time {}, still shown at 3.9 s {}, gone after 4 s {}; automatic save of the file shows \"{}\" {}; recovery copies one per modified tab {}/2, all {} given back after a crash and cleared {}",
            text_ok,
            shown,
            gone,
            crate::i18n::t("misc.autosaved"),
            auto_ok,
            files,
            back,
            cleaned
        ),
    ));
    let _ = std::fs::remove_dir_all(&dir);
    steps
}
