//! The main canvas: drawing, selection, moving with smart guides and grid
//! snapping, resizing, connecting, panning/zooming, minimap, inline text editing.

use crate::app::*;
use crate::geometry::*;
use crate::i18n::t;
use crate::model::*;
use crate::render::*;
use eframe::egui::{self, pos2, vec2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::{HashMap, HashSet};

const SEL_COLOR: Color32 = Color32::from_rgb(30, 120, 230);
/// Zoom per scrolled point: one wheel notch (~50 points) ≈ ×1.16.
pub const WHEEL_ZOOM_RATE: f32 = 0.003;

pub fn node_at(d: &Diagram, p: Pos2) -> Option<Id> {
    for n in d.nodes.iter().rev().filter(|n| !n.shape.is_container()) {
        let r = node_rect(n);
        if !r.expand(2.0).contains(p) {
            continue;
        }
        if matches!(n.shape, ShapeKind::Text | ShapeKind::Rect | ShapeKind::Rounded | ShapeKind::OrgCard) || point_in_poly(p, &hit_outline(n)) {
            return Some(n.id);
        }
    }
    d.nodes.iter().rev().filter(|n| n.shape.is_container()).find(|n| node_rect(n).contains(p)).map(|n| n.id)
}

fn handle_rects(r: Rect) -> [Rect; 8] {
    let s = vec2(8.0, 8.0);
    let c = r.center();
    let pts = [
        r.left_top(),
        pos2(c.x, r.top()),
        r.right_top(),
        pos2(r.right(), c.y),
        r.right_bottom(),
        pos2(c.x, r.bottom()),
        r.left_bottom(),
        pos2(r.left(), c.y),
    ];
    pts.map(|p| Rect::from_center_size(p, s))
}

fn conn_handles(r: Rect) -> [(Side, Pos2); 4] {
    let c = r.center();
    [
        (Side::Top, pos2(c.x, r.top() - 12.0)),
        (Side::Right, pos2(r.right() + 12.0, c.y)),
        (Side::Bottom, pos2(c.x, r.bottom() + 12.0)),
        (Side::Left, pos2(r.left() - 12.0, c.y)),
    ]
}

impl App {
    pub fn fit_now(&mut self, rect: Rect) {
        let b = self.d().bounds();
        let vs = self.view_state();
        match b {
            Some(b) => {
                let br = Rect::from_min_max(pos2(b[0], b[1]), pos2(b[2], b[3])).expand(40.0);
                let z = (rect.width() / br.width()).min(rect.height() / br.height()).clamp(0.1, 1.4);
                vs.zoom = z;
                vs.pan = rect.center() - rect.min - br.center().to_vec2() * z;
            }
            None => {
                vs.zoom = 1.0;
                vs.pan = vec2(rect.width() * 0.5, rect.height() * 0.3);
            }
        }
        vs.fitted = true;
        vs.auto = true;
        vs.fit_size = rect.size();
    }

    pub fn zoom_at(&mut self, screen: Pos2, factor: f32) {
        let rect = self.canvas_rect;
        let vs = self.view_state();
        vs.auto = false;
        let old = vs.zoom;
        let nz = (old * factor).clamp(0.05, 6.0);
        let origin = rect.min + vs.pan;
        let dpt = (screen - origin) / old;
        vs.zoom = nz;
        vs.pan = screen - rect.min - dpt * nz;
    }

    pub fn canvas_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.canvas_rect = rect;
        self.hud.canvas = true;
        let vsn = *self.view_state();
        if !vsn.fitted || (vsn.auto && matches!(self.drag, Drag::None) && (vsn.fit_size - rect.size()).length() > 2.0) {
            self.fit_now(rect);
        }
        let vs = *self.view_state();
        let view = View { origin: rect.min + vs.pan, zoom: vs.zoom };
        self.last_view = view;
        let painter = ui.painter_at(rect);
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let mods = ctx.input(|i| i.modifiers);
        let in_canvas = pointer.map(|p| rect.contains(p)).unwrap_or(false);

        // ---------------------------------------------------- zoom / scroll
        if resp.hovered() && self.editing.is_none() {
            // mouse wheel = zoom centred on the pointer; Shift+wheel / Alt+wheel = scroll
            let zd = ctx.input(|i| i.zoom_delta());
            let scroll = ctx.input(|i| i.smooth_scroll_delta);
            if (zd - 1.0).abs() > 1e-4 {
                if let Some(p) = pointer {
                    self.zoom_at(p, zd);
                }
            } else if scroll.y != 0.0 && !mods.shift && !mods.alt {
                if let Some(p) = pointer {
                    self.zoom_at(p, (scroll.y * WHEEL_ZOOM_RATE).exp());
                }
            } else if scroll != Vec2::ZERO {
                let vs = self.view_state();
                vs.pan += scroll;
                vs.auto = false;
            }
        }
        let vs = *self.view_state();
        let view = View { origin: rect.min + vs.pan, zoom: vs.zoom };
        self.last_view = view;

        // ---------------------------------------------------- draw diagram
        let d_bg = self.d().background;
        painter.rect_filled(rect, 0.0, c32(d_bg));
        if self.d().show_grid {
            draw_grid(&painter, &view, rect, self.d().grid, d_bg);
        }
        let tex = self.ensure_textures(&ctx);
        if let Some(r) = self.d().reference.clone() {
            if r.visible {
                if let Some((tid, _, _)) = tex.get(&r.image) {
                    let rr = view.rect(Rect::from_min_size(pos2(r.x, r.y), vec2(r.w, r.h)));
                    painter.image(*tid, rr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha((r.opacity * 255.0) as u8));
                }
            }
        }
        let measure = EguiMeasure { ctx: &ctx };
        let labels = labels();
        let sel_edges: HashSet<Id> = self.sel_edges.iter().copied().collect();
        let routes = {
            let d = &self.project.diagrams[self.cur];
            draw_diagram(&painter, &view, d, &measure, &labels, &Textures { map: &tex }, rect, &sel_edges, &DrawOpts { simplified: false, show_uncertain: true })
        };

        // ---------------------------------------------------- hit testing
        let pd = pointer.map(|p| view.d(p));
        let hovered_node = if in_canvas && matches!(self.drag, Drag::None) { pd.and_then(|p| node_at(self.d(), p)) } else { None };
        let minimap_rect = Rect::from_min_size(rect.right_bottom() - vec2(212.0, 152.0), vec2(200.0, 140.0));
        let show_minimap = self.settings.show_minimap && rect.width() > 500.0;
        let space = ctx.input(|i| i.key_down(egui::Key::Space)) && !ctx.wants_keyboard_input();

        // ---------------------------------------------------- press
        let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let middle_pressed = ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle));
        if (primary_pressed || middle_pressed) && resp.hovered() && self.editing.is_none() {
            self.view_state().auto = false;
            let p = pointer.unwrap_or(rect.center());
            let pdg = view.d(p);
            if middle_pressed || space || self.tool == Tool::Pan {
                self.drag = Drag::Pan;
            } else if show_minimap && minimap_rect.contains(p) {
                self.drag = Drag::Minimap;
            } else if self.tool == Tool::Freeform {
                // handled on click
            } else if self.tool == Tool::Connect {
                if let Some(id) = node_at(self.d(), pdg) {
                    self.drag = Drag::Connect { from: id };
                }
            } else {
                let single = if self.sel.len() == 1 { self.d().node(self.sel[0]).filter(|n| !n.locked).cloned() } else { None };
                let mut handled = false;
                if self.sel.len() <= 60 {
                    let selected: Vec<Node> = self.d().nodes.iter().filter(|n| self.sel.contains(&n.id) && !n.locked).cloned().collect();
                    for n in selected.iter().rev() {
                        let sr = view.rect(node_rect(n));
                        if let Some(h) = handle_rects(sr).iter().position(|h| h.expand(3.0).contains(p)) {
                            let others = selected.iter().filter(|o| o.id != n.id).map(|o| (o.id, [o.x, o.y, o.w, o.h])).collect();
                            self.drag = Drag::Resize { id: n.id, handle: h, orig: [n.x, n.y, n.w, n.h], start: pdg, pushed: false, others };
                            handled = true;
                            break;
                        }
                    }
                }
                if !handled {
                    // connection handles around the hovered or selected node
                    let cands: Vec<Id> = hovered_node.into_iter().chain(single.as_ref().map(|n| n.id)).collect();
                    for cid in cands {
                        if let Some(n) = self.d().node(cid) {
                            if n.shape.is_container() {
                                continue;
                            }
                            let sr = view.rect(node_rect(n));
                            if conn_handles(sr).iter().any(|(_, hp)| (*hp - p).length() < 8.0) {
                                self.drag = Drag::Connect { from: cid };
                                handled = true;
                                break;
                            }
                        }
                    }
                }
                if !handled && self.sel_edges.len() == 1 && self.sel.is_empty() {
                    if let Some(mh) = self.edge_mid_handle(&routes, &view) {
                        if (mh - p).length() < 9.0 {
                            self.drag = Drag::EdgeMid { id: self.sel_edges[0], pushed: false };
                            handled = true;
                        }
                    }
                }
                if !handled {
                    if let Some(id) = node_at(self.d(), pdg) {
                        if mods.ctrl || mods.shift || mods.command {
                            let grp = self.with_group(&[id]);
                            if self.sel.contains(&id) {
                                self.sel.retain(|x| !grp.contains(x));
                            } else {
                                self.sel.extend(grp);
                            }
                        } else if !self.sel.contains(&id) {
                            self.select_only(id);
                        }
                        if self.sel.contains(&id) {
                            let orig: Vec<(Id, f32, f32)> =
                                self.d().nodes.iter().filter(|n| self.sel.contains(&n.id) && !n.locked).map(|n| (n.id, n.x, n.y)).collect();
                            // containers carry the blocks inside them
                            let mut orig = orig;
                            let conts: Vec<Node> = self.d().nodes.iter().filter(|n| self.sel.contains(&n.id) && n.shape.is_container() && !n.locked).cloned().collect();
                            for c in conts {
                                for n in self.d().nodes.iter().filter(|n| !n.locked && !n.shape.is_container() && c.contains(n.center())) {
                                    if !orig.iter().any(|o| o.0 == n.id) {
                                        orig.push((n.id, n.x, n.y));
                                    }
                                }
                            }
                            self.drag = Drag::Move { start: pdg, orig, pushed: false, anchor: id };
                        }
                    } else if let Some(eid) = self.edge_at(&routes, pdg, 6.0 / view.zoom) {
                        if mods.ctrl || mods.shift {
                            if let Some(i) = self.sel_edges.iter().position(|x| *x == eid) {
                                self.sel_edges.remove(i);
                            } else {
                                self.sel_edges.push(eid);
                            }
                        } else {
                            self.sel.clear();
                            self.sel_edges = vec![eid];
                        }
                    } else {
                        if !(mods.ctrl || mods.shift) {
                            self.sel.clear();
                            self.sel_edges.clear();
                        }
                        self.drag = Drag::Rubber { start: p };
                    }
                }
            }
        }

        // ---------------------------------------------------- drag in progress
        let down = ctx.input(|i| i.pointer.primary_down() || i.pointer.button_down(egui::PointerButton::Middle));
        let delta = ctx.input(|i| i.pointer.delta());
        self.guides.clear();
        self.hover_parent = None;
        if down {
            let p = pointer.unwrap_or(rect.center());
            let pdg = view.d(p);
            match self.drag.clone() {
                Drag::Pan => {
                    let vs = self.view_state();
                    vs.pan += delta;
                    vs.auto = false;
                }
                Drag::Minimap => self.minimap_navigate(minimap_rect, p, &view),
                Drag::Move { start, orig, pushed, anchor } => {
                    let mut dv = pdg - start;
                    if dv.length() * view.zoom > 1.0 || pushed {
                        if !pushed {
                            self.push_undo("");
                            self.drag = Drag::Move { start, orig: orig.clone(), pushed: true, anchor };
                        }
                        dv = self.snap_move(&orig, anchor, dv, view.zoom, mods.alt);
                        let d = self.dm();
                        for (id, x, y) in &orig {
                            if let Some(n) = d.node_mut(*id) {
                                n.x = x + dv.x;
                                n.y = y + dv.y;
                            }
                        }
                        // drop onto another position = change of manager
                        let d = self.d();
                        if orig.len() == 1 && d.node(anchor).map(|n| n.org.is_some()).unwrap_or(false) {
                            let desc = d.descendants(anchor);
                            let target = d
                                .nodes
                                .iter()
                                .rev()
                                .find(|n| n.id != anchor && n.org.is_some() && !desc.contains(&n.id) && node_rect(n).contains(pdg))
                                .map(|n| n.id);
                            if target.is_some() && target != d.parent_of(anchor) {
                                self.hover_parent = target;
                            }
                        }
                    }
                }
                Drag::Resize { id, handle, orig, start, pushed, others } => {
                    let dv = pdg - start;
                    if dv.length() * view.zoom > 0.5 || pushed {
                        if !pushed {
                            self.push_undo("");
                            self.drag = Drag::Resize { id, handle, orig, start, pushed: true, others: others.clone() };
                        }
                        let (snap, g) = (self.d().snap && !mods.alt, self.d().grid.max(1.0));
                        let [mut x0, mut y0, w, h] = orig;
                        let (mut x1, mut y1) = (x0 + w, y0 + h);
                        let sn = |v: f32| if snap { (v / g).round() * g } else { v };
                        if [0, 6, 7].contains(&handle) {
                            x0 = sn(x0 + dv.x).min(x1 - 20.0);
                        }
                        if [2, 3, 4].contains(&handle) {
                            x1 = sn(x1 + dv.x).max(x0 + 20.0);
                        }
                        if [0, 1, 2].contains(&handle) {
                            y0 = sn(y0 + dv.y).min(y1 - 14.0);
                        }
                        if [4, 5, 6].contains(&handle) {
                            y1 = sn(y1 + dv.y).max(y0 + 14.0);
                        }
                        if mods.shift && [0, 2, 4, 6].contains(&handle) {
                            let k = (x1 - x0) / w.max(1.0);
                            let nh = h * k;
                            if [0, 2].contains(&handle) {
                                y0 = y1 - nh;
                            } else {
                                y1 = y0 + nh;
                            }
                        }
                        if let Some(n) = self.dm().node_mut(id) {
                            n.x = x0;
                            n.y = y0;
                            n.w = x1 - x0;
                            n.h = y1 - y0;
                        }
                        // the other selected blocks move the same sides by the same amount
                        let (dl, dt) = (x0 - orig[0], y0 - orig[1]);
                        let (dr, db) = (x1 - (orig[0] + w), y1 - (orig[1] + h));
                        for (oid, [ox, oy, ow, oh]) in &others {
                            let (mut l, mut t, mut r, mut b) = (ox + dl, oy + dt, ox + ow + dr, oy + oh + db);
                            if r - l < 20.0 {
                                if dl != 0.0 { l = r - 20.0 } else { r = l + 20.0 }
                            }
                            if b - t < 14.0 {
                                if dt != 0.0 { t = b - 14.0 } else { b = t + 14.0 }
                            }
                            if let Some(n) = self.dm().node_mut(*oid) {
                                n.x = l;
                                n.y = t;
                                n.w = r - l;
                                n.h = b - t;
                            }
                        }
                    }
                }
                Drag::EdgeMid { id, pushed } => {
                    if let Some(pts) = routes.get(&id) {
                        if pts.len() >= 4 {
                            let (p0, p3) = (pts[0], pts[pts.len() - 1]);
                            let m = pts.len() / 2;
                            let (a, b) = (pts[m - 1], pts[m]);
                            let v = if (a.y - b.y).abs() < 0.5 { (pdg.y - p0.y) / (p3.y - p0.y) } else { (pdg.x - p0.x) / (p3.x - p0.x) };
                            if v.is_finite() {
                                if !pushed {
                                    self.push_undo("");
                                    self.drag = Drag::EdgeMid { id, pushed: true };
                                }
                                if let Some(e) = self.dm().edge_mut(id) {
                                    e.mid = v.clamp(0.05, 0.95);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // ---------------------------------------------------- release
        let released = ctx.input(|i| i.pointer.any_released());
        if released && !matches!(self.drag, Drag::None) {
            let p = pointer.unwrap_or(rect.center());
            let pdg = view.d(p);
            match std::mem::replace(&mut self.drag, Drag::None) {
                Drag::Move { anchor, orig, pushed, .. } => {
                    if pushed && orig.len() == 1 {
                        let d = self.d();
                        if d.node(anchor).map(|n| n.org.is_some()).unwrap_or(false) {
                            let desc = d.descendants(anchor);
                            let target = d
                                .nodes
                                .iter()
                                .rev()
                                .find(|n| n.id != anchor && n.org.is_some() && !desc.contains(&n.id) && node_rect(n).contains(pdg))
                                .map(|n| n.id);
                            if let Some(tg) = target {
                                if Some(tg) != d.parent_of(anchor) {
                                    // put it back, then re-parent (layout decides the place)
                                    let (x, y) = (orig[0].1, orig[0].2);
                                    if let Some(n) = self.dm().node_mut(anchor) {
                                        n.x = x;
                                        n.y = y;
                                    }
                                    if self.reparent(anchor, Some(tg)) {
                                        let msg = format!("{} → {}", self.d().node(anchor).map(|n| n.label()).unwrap_or_default(), self.d().node(tg).map(|n| n.label()).unwrap_or_default());
                                        self.set_status(msg);
                                    }
                                }
                            }
                        }
                    }
                }
                Drag::Rubber { start } => {
                    let r = Rect::from_two_pos(start, p);
                    if r.width() > 3.0 || r.height() > 3.0 {
                        let dr = Rect::from_two_pos(view.d(r.min), view.d(r.max));
                        let ids: Vec<Id> = self.d().nodes.iter().filter(|n| dr.contains_rect(node_rect(n))).map(|n| n.id).collect();
                        let ids = self.with_group(&ids);
                        for id in ids {
                            if !self.sel.contains(&id) {
                                self.sel.push(id);
                            }
                        }
                        let es: Vec<Id> = self.d().edges.iter().filter(|e| self.sel.contains(&e.from) && self.sel.contains(&e.to)).map(|e| e.id).collect();
                        self.sel_edges = es;
                    }
                }
                Drag::Connect { from } => {
                    let target = node_at(self.d(), pdg).filter(|t| *t != from);
                    match target {
                        Some(tg) => {
                            self.create_edge(from, tg);
                        }
                        None => {
                            let src = self.d().node(from).cloned();
                            if let Some(src) = src {
                                if !node_rect(&src).expand(20.0).contains(pdg) && in_canvas {
                                    // drop on empty space: create a connected block there
                                    let mut n = src.clone();
                                    n.locked = false;
                                    n.group = None;
                                    n.photo = None;
                                    n.uncertain = false;
                                    n.x = pdg.x - n.w * 0.5;
                                    n.y = pdg.y - n.h * 0.5;
                                    if let Some(o) = n.org.as_mut() {
                                        *o = OrgData { title: (if crate::i18n::is_italian() { "Nuova posizione" } else { "New position" }).into(), ..Default::default() };
                                    } else {
                                        n.text = String::new();
                                    }
                                    self.push_undo("");
                                    let nid = self.dm().add_node(n);
                                    self.last_undo.1.clear();
                                    self.create_edge(from, nid);
                                    self.select_only(nid);
                                    self.editing = Some(TextEdit { id: nid, text: String::new(), first: true });
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // ---------------------------------------------------- clicks
        if resp.double_clicked() && self.tool == Tool::Select {
            if let Some(p) = pointer {
                let pdg = view.d(p);
                if let Some(id) = node_at(self.d(), pdg) {
                    self.start_edit(id);
                } else if self.edge_at(&routes, pdg, 6.0 / view.zoom).is_none() {
                    let item = if self.d().kind == DiagramKind::OrgChart { LibItem::Org(0) } else { LibItem::Shape(ShapeKind::Rounded) };
                    let ids = self.add_item(item, pdg);
                    if let Some(id) = ids.first() {
                        self.start_edit(*id);
                    }
                }
            }
        }
        if self.tool == Tool::Freeform {
            if resp.double_clicked() || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.finish_freeform();
            } else if resp.clicked() {
                if let Some(p) = pointer {
                    self.free_pts.push(view.d(p));
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.free_pts.clear();
                self.tool = Tool::Select;
            }
        }
        if resp.secondary_clicked() {
            if let Some(p) = pointer {
                let pdg = view.d(p);
                if let Some(id) = node_at(self.d(), pdg) {
                    if !self.sel.contains(&id) {
                        self.select_only(id);
                    }
                } else if let Some(eid) = self.edge_at(&routes, pdg, 6.0 / view.zoom) {
                    self.sel.clear();
                    self.sel_edges = vec![eid];
                }
            }
        }
        let menu_pos = pointer.map(|p| view.d(p)).unwrap_or(Pos2::ZERO);
        resp.context_menu(|ui| self.context_menu(ui, menu_pos));

        // ---------------------------------------------------- overlays
        let d = &self.project.diagrams[self.cur];
        for id in &self.sel {
            if let Some(n) = d.node(*id) {
                let sr = view.rect(node_rect(n)).expand(3.0);
                for seg in dash_polyline(&[sr.left_top(), sr.right_top(), sr.right_bottom(), sr.left_bottom(), sr.left_top()], Dash::Dashed, 1.0) {
                    painter.add(egui::Shape::line(seg, Stroke::new(1.3, SEL_COLOR)));
                }
                if n.locked {
                    let lr = Rect::from_min_size(sr.right_top() + vec2(-14.0, -14.0), vec2(12.0, 12.0));
                    painter.rect_filled(lr, 2.0, Color32::WHITE);
                    draw_icon(&painter, "lock", lr, Color32::from_rgb(200, 80, 30));
                }
            }
        }
        // resize handles on every selected block: dragging one stretches them all together
        if self.sel.len() <= 60 {
            for id in &self.sel {
                if let Some(n) = d.node(*id).filter(|n| !n.locked) {
                    for h in handle_rects(view.rect(node_rect(n))) {
                        painter.rect(h, 1.0, Color32::WHITE, Stroke::new(1.2, SEL_COLOR), egui::StrokeKind::Middle);
                    }
                }
            }
        }
        if self.sel_edges.len() == 1 && self.sel.is_empty() {
            if let Some(mh) = self.edge_mid_handle(&routes, &view) {
                painter.circle(mh, 5.0, Color32::from_rgb(255, 200, 40), Stroke::new(1.2, SEL_COLOR));
            }
        }
        let d = &self.project.diagrams[self.cur];
        if self.tool == Tool::Select || self.tool == Tool::Connect {
            if let Some(hid) = hovered_node.or(if self.sel.len() == 1 { Some(self.sel[0]) } else { None }) {
                if let Some(n) = d.node(hid).filter(|n| !n.shape.is_container()) {
                    let sr = view.rect(node_rect(n));
                    if Some(hid) == hovered_node && !self.sel.contains(&hid) {
                        painter.rect_stroke(sr.expand(2.0), 3.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(30, 120, 230, 120)), egui::StrokeKind::Outside);
                    }
                    for (_, hp) in conn_handles(sr) {
                        let hot = pointer.map(|p| (p - hp).length() < 8.0).unwrap_or(false);
                        painter.circle(hp, if hot { 6.0 } else { 4.5 }, if hot { SEL_COLOR } else { Color32::from_rgb(220, 235, 255) }, Stroke::new(1.0, SEL_COLOR));
                    }
                }
            }
        }
        if let Some(hp) = self.hover_parent.and_then(|h| d.node(h)) {
            let sr = view.rect(node_rect(hp)).expand(4.0);
            painter.rect_stroke(sr, 4.0, Stroke::new(3.0, Color32::from_rgb(40, 170, 80)), egui::StrokeKind::Outside);
            painter.text(sr.center_top() - vec2(0.0, 6.0), egui::Align2::CENTER_BOTTOM, if crate::i18n::is_italian() { "Rilascia: riporta a questa posizione" } else { "Drop: report to this position" }, FontId::proportional(12.0), Color32::from_rgb(20, 120, 50));
        }
        for (vertical, c) in &self.guides {
            let col = Color32::from_rgb(230, 40, 160);
            if *vertical {
                let x = view.s(pos2(*c, 0.0)).x;
                painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, col));
            } else {
                let y = view.s(pos2(0.0, *c)).y;
                painter.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0, col));
            }
        }
        if let (Drag::Rubber { start }, Some(p)) = (&self.drag, pointer) {
            let r = Rect::from_two_pos(*start, p);
            painter.rect(r, 0.0, Color32::from_rgba_unmultiplied(30, 120, 230, 30), Stroke::new(1.0, SEL_COLOR), egui::StrokeKind::Middle);
        }
        if let (Drag::Connect { from }, Some(p)) = (&self.drag, pointer) {
            if let Some(n) = d.node(*from) {
                let a = view.s(node_rect(n).center());
                painter.line_segment([a, p], Stroke::new(2.0, SEL_COLOR));
                painter.circle_filled(p, 4.0, SEL_COLOR);
                if let Some(tg) = node_at(d, view.d(p)).filter(|t| t != from).and_then(|t| d.node(t)) {
                    painter.rect_stroke(view.rect(node_rect(tg)).expand(3.0), 3.0, Stroke::new(2.5, Color32::from_rgb(40, 170, 80)), egui::StrokeKind::Outside);
                }
            }
        }
        if self.tool == Tool::Freeform && !self.free_pts.is_empty() {
            let mut pts: Vec<Pos2> = self.free_pts.iter().map(|p| view.s(*p)).collect();
            if let Some(p) = pointer {
                pts.push(p);
            }
            painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.5, SEL_COLOR)));
            for p in &pts {
                painter.circle_filled(*p, 3.0, SEL_COLOR);
            }
        }
        if self.tool != Tool::Select {
            let hint = match self.tool {
                Tool::Freeform => t("misc.freeform_hint"),
                Tool::Connect => t("misc.connect_hint"),
                _ => "",
            };
            if !hint.is_empty() {
                painter.text(rect.center_top() + vec2(0.0, 10.0), egui::Align2::CENTER_TOP, hint, FontId::proportional(13.0), if crate::util::luminance(self.d().background) < 0.5 { Color32::from_rgb(200, 210, 225) } else { Color32::from_rgb(60, 70, 90) });
            }
        }
        if show_minimap {
            self.draw_minimap(&painter, minimap_rect, &view);
            self.hud.minimap = true;
        }
        self.zoom_controls(ui, rect);
        // library drag & drop
        if let Some(item) = self.lib_drag.clone() {
            if let Some(p) = pointer {
                let fg = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("lib-ghost")));
                fg.rect(Rect::from_center_size(p, vec2(110.0, 50.0) * view.zoom.clamp(0.4, 1.5)), 6.0, Color32::from_rgba_unmultiplied(30, 120, 230, 40), Stroke::new(1.5, SEL_COLOR), egui::StrokeKind::Middle);
            }
            if released {
                if let Some(p) = pointer.filter(|p| rect.contains(*p)) {
                    self.add_item(item, view.d(p));
                }
                self.lib_drag = None;
            }
        }
        self.inline_editor(&ctx, &view);
    }

    fn snap_move(&mut self, orig: &[(Id, f32, f32)], anchor: Id, dv: Vec2, zoom: f32, no_snap: bool) -> Vec2 {
        let d = self.d();
        let mut dv = dv;
        let moving: HashSet<Id> = orig.iter().map(|o| o.0).collect();
        let mut bb: Option<Rect> = None;
        for (id, x, y) in orig {
            if let Some(n) = d.node(*id) {
                let r = Rect::from_min_size(pos2(*x, *y) + dv, vec2(n.w, n.h));
                bb = Some(bb.map(|b| b.union(r)).unwrap_or(r));
            }
        }
        let Some(bb) = bb else { return dv };
        let thr = 6.0 / zoom;
        let mut gx: Option<(f32, f32)> = None;
        let mut gy: Option<(f32, f32)> = None;
        if self.settings.show_guides && !no_snap {
            let mx = [bb.left(), bb.center().x, bb.right()];
            let my = [bb.top(), bb.center().y, bb.bottom()];
            let visible = Rect::from_two_pos(self.last_view.d(self.canvas_rect.min), self.last_view.d(self.canvas_rect.max));
            for n in d.nodes.iter().filter(|n| !moving.contains(&n.id)) {
                let r = node_rect(n);
                if !r.intersects(visible) {
                    continue;
                }
                for c in [r.left(), r.center().x, r.right()] {
                    for m in mx {
                        let diff = c - m;
                        if diff.abs() < thr && gx.map(|g| diff.abs() < g.0.abs()).unwrap_or(true) {
                            gx = Some((diff, c));
                        }
                    }
                }
                for c in [r.top(), r.center().y, r.bottom()] {
                    for m in my {
                        let diff = c - m;
                        if diff.abs() < thr && gy.map(|g| diff.abs() < g.0.abs()).unwrap_or(true) {
                            gy = Some((diff, c));
                        }
                    }
                }
            }
        }
        let snap = d.snap && !no_snap;
        let g = d.grid.max(1.0);
        let a = orig.iter().find(|o| o.0 == anchor).copied().unwrap_or(orig[0]);
        match gx {
            Some((diff, c)) => {
                dv.x += diff;
                self.guides.push((true, c));
            }
            None if snap => dv.x = ((a.1 + dv.x) / g).round() * g - a.1,
            None => {}
        }
        match gy {
            Some((diff, c)) => {
                dv.y += diff;
                self.guides.push((false, c));
            }
            None if snap => dv.y = ((a.2 + dv.y) / g).round() * g - a.2,
            None => {}
        }
        dv
    }

    pub fn edge_at(&self, routes: &HashMap<Id, Vec<Pos2>>, p: Pos2, tol: f32) -> Option<Id> {
        let mut best: Option<(Id, f32)> = None;
        for e in self.d().edges.iter().rev() {
            if let Some(pts) = routes.get(&e.id) {
                let dd = dist_to_polyline(p, pts);
                if dd < tol && best.map(|b| dd < b.1).unwrap_or(true) {
                    best = Some((e.id, dd));
                }
            }
        }
        best.map(|b| b.0)
    }

    fn edge_mid_handle(&self, routes: &HashMap<Id, Vec<Pos2>>, view: &View) -> Option<Pos2> {
        let id = *self.sel_edges.first()?;
        let e = self.d().edge(id)?;
        if e.routing != Routing::Orthogonal {
            return None;
        }
        let pts = routes.get(&id)?;
        if pts.len() < 4 {
            return None;
        }
        let m = pts.len() / 2;
        Some(view.s(pts[m - 1] + (pts[m] - pts[m - 1]) * 0.5))
    }

    fn minimap_bounds(&self, view: &View) -> Option<(Rect, f32)> {
        let b = self.d().bounds()?;
        let mut br = Rect::from_min_max(pos2(b[0], b[1]), pos2(b[2], b[3]));
        let vis = Rect::from_two_pos(view.d(self.canvas_rect.min), view.d(self.canvas_rect.max));
        br = br.union(vis).expand(20.0);
        Some((br, 0.0))
    }

    fn minimap_map(&self, mm: Rect, view: &View) -> Option<(Rect, f32, Vec2)> {
        let (br, _) = self.minimap_bounds(view)?;
        let k = (mm.width() / br.width()).min(mm.height() / br.height());
        let off = mm.center().to_vec2() - br.center().to_vec2() * k;
        Some((br, k, off))
    }

    fn draw_minimap(&self, painter: &egui::Painter, mm: Rect, view: &View) {
        let uc = crate::fonts::ui_colors(painter.ctx());
        // see-through map: the drawing stays visible behind it
        painter.rect(mm, 4.0, uc.minimap, Stroke::new(1.0, uc.overlay_stroke.gamma_multiply(0.7)), egui::StrokeKind::Middle);
        let Some((_, k, off)) = self.minimap_map(mm, view) else { return };
        let mp = |p: Pos2| pos2(p.x * k + off.x, p.y * k + off.y);
        let p2 = painter.with_clip_rect(mm.shrink(1.0));
        for n in &self.d().nodes {
            let r = Rect::from_two_pos(mp(pos2(n.x, n.y)), mp(pos2(n.x + n.w, n.y + n.h)));
            let col = if n.shape == ShapeKind::Text { uc.muted_node } else { c32(n.style.fill) };
            p2.rect(r, 1.0, col.gamma_multiply(0.75), Stroke::new(0.5, c32(n.style.border).gamma_multiply(0.75)), egui::StrokeKind::Middle);
        }
        let vis = Rect::from_two_pos(view.d(self.canvas_rect.min), view.d(self.canvas_rect.max));
        let vr = Rect::from_two_pos(mp(vis.min), mp(vis.max));
        // the visible area: outline plus a faint tint (premultiplied, so it stays faint)
        let tint = Color32::from_rgba_premultiplied(3, 10, 20, 22);
        p2.rect(vr, 0.0, tint, Stroke::new(1.5, SEL_COLOR.gamma_multiply(0.85)), egui::StrokeKind::Middle);
    }

    fn minimap_navigate(&mut self, mm: Rect, p: Pos2, view: &View) {
        let Some((_, k, off)) = self.minimap_map(mm, view) else { return };
        let target = pos2((p.x - off.x) / k, (p.y - off.y) / k);
        let rect = self.canvas_rect;
        let vs = self.view_state();
        vs.auto = false;
        vs.pan = rect.center() - rect.min - target.to_vec2() * vs.zoom;
    }

    fn zoom_controls(&mut self, ui: &mut egui::Ui, rect: Rect) {
        self.hud.zoom = true;
        let base = rect.left_bottom() + vec2(10.0, -36.0);
        let z = self.view_state().zoom;
        let bg = Rect::from_min_size(base - vec2(4.0, 4.0), vec2(198.0, 32.0));
        let uc = crate::fonts::ui_colors(ui.ctx());
        ui.painter().rect(bg, 5.0, uc.overlay, Stroke::new(1.0, uc.overlay_stroke), egui::StrokeKind::Middle);
        let r1 = Rect::from_min_size(base, vec2(28.0, 24.0));
        if ui.put(r1, egui::Button::new("−")).on_hover_text(t("view.zoom_out")).clicked() {
            self.zoom_at(rect.center(), 1.0 / 1.2);
        }
        let r2 = Rect::from_min_size(base + vec2(32.0, 0.0), vec2(58.0, 24.0));
        if ui.put(r2, egui::Button::new(format!("{:.0}%", z * 100.0))).on_hover_text(t("view.actual")).clicked() {
            let f = 1.0 / z;
            self.zoom_at(rect.center(), f);
        }
        let r3 = Rect::from_min_size(base + vec2(94.0, 0.0), vec2(28.0, 24.0));
        if ui.put(r3, egui::Button::new("+")).on_hover_text(t("view.zoom_in")).clicked() {
            self.zoom_at(rect.center(), 1.2);
        }
        let r4 = Rect::from_min_size(base + vec2(126.0, 0.0), vec2(60.0, 24.0));
        if ui.put(r4, egui::Button::new(if crate::i18n::is_italian() { "Adatta" } else { "Fit" })).on_hover_text(t("view.fit")).clicked() {
            self.fit_now(rect);
        }
    }

    pub fn start_edit(&mut self, id: Id) {
        let Some(n) = self.d().node(id) else { return };
        if n.locked {
            return;
        }
        let text = match &n.org {
            Some(o) => {
                let mut s = format!("{}\n{}", o.title, o.name);
                if o.show_department || !o.department.is_empty() {
                    s.push('\n');
                    s.push_str(&o.department);
                }
                s
            }
            None => n.text.clone(),
        };
        self.editing = Some(TextEdit { id, text, first: true });
    }

    pub fn commit_edit(&mut self) {
        let Some(ed) = self.editing.take() else { return };
        let Some(n) = self.d().node(ed.id).cloned() else { return };
        let mut m = n.clone();
        match m.org.as_mut() {
            Some(o) => {
                let lines: Vec<&str> = ed.text.split('\n').collect();
                o.title = lines.first().map(|s| s.trim().to_string()).unwrap_or_default();
                o.name = lines.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
                if lines.len() > 2 {
                    o.department = lines[2..].join(" ").trim().to_string();
                }
                if !o.name.is_empty() && o.status == PositionStatus::Vacant {
                    o.status = PositionStatus::Occupied;
                }
            }
            None => m.text = ed.text.clone(),
        }
        if m != n {
            self.push_undo("");
            if let Some(x) = self.dm().node_mut(ed.id) {
                *x = m;
                x.uncertain = false;
            }
            self.dm().sync_managers();
        }
    }

    fn inline_editor(&mut self, ctx: &egui::Context, view: &View) {
        let Some(ed) = self.editing.as_ref() else { return };
        let Some(n) = self.d().node(ed.id).cloned() else {
            self.editing = None;
            return;
        };
        let r = view.rect(node_rect(&n));
        let size = (n.style.font_size * view.zoom).clamp(11.0, 32.0);
        let mut commit = false;
        let mut cancel = false;
        let ed = self.editing.as_mut().unwrap();
        egui::Area::new(egui::Id::new("inline-edit")).fixed_pos(r.min).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(4.0).show(ui, |ui| {
                ui.set_max_width(r.width().max(160.0));
                let out = ui.add(
                    egui::TextEdit::multiline(&mut ed.text)
                        .desired_width(r.width().max(160.0))
                        .desired_rows(if n.org.is_some() { 3 } else { 2 })
                        .font(FontId::proportional(size)),
                );
                if ed.first {
                    out.request_focus();
                    ed.first = false;
                }
                if n.org.is_some() {
                    ui.label(
                        egui::RichText::new(if crate::i18n::is_italian() { "Righe: ruolo / nome / reparto" } else { "Lines: role / name / department" })
                            .small()
                            .weak(),
                    );
                }
                if ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.ctrl) {
                    commit = true;
                }
                if out.lost_focus() {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        cancel = true;
                    } else {
                        commit = true;
                    }
                }
            });
        });
        if cancel {
            self.editing = None;
        } else if commit {
            self.commit_edit();
        }
    }

    fn finish_freeform(&mut self) {
        let pts = std::mem::take(&mut self.free_pts);
        self.tool = Tool::Select;
        if pts.len() < 3 {
            return;
        }
        let minx = pts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let maxx = pts.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        let miny = pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let maxy = pts.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let (w, h) = ((maxx - minx).max(10.0), (maxy - miny).max(10.0));
        let mut n = self.make_node(&LibItem::Shape(ShapeKind::Freeform), pos2(minx + w * 0.5, miny + h * 0.5)).pop().unwrap();
        n.x = minx;
        n.y = miny;
        n.w = w;
        n.h = h;
        n.points = pts.iter().map(|p| [(p.x - minx) / w, (p.y - miny) / h]).collect();
        self.push_undo("");
        let id = self.dm().add_node(n);
        self.select_only(id);
    }

    pub fn context_menu(&mut self, ui: &mut egui::Ui, at: Pos2) {
        let has_sel = !self.sel.is_empty();
        let single_org = self.sel.len() == 1 && self.d().node(self.sel[0]).map(|n| n.org.is_some()).unwrap_or(false);
        if single_org {
            let id = self.sel[0];
            if ui.button(t("insert.subordinate")).clicked() {
                self.add_subordinate(id);
                ui.close_menu();
            }
            if ui.button(t("insert.sibling")).clicked() {
                self.add_sibling(id);
                ui.close_menu();
            }
            if ui.button(t("insert.assistant")).clicked() {
                self.add_assistant(id);
                ui.close_menu();
            }
            if ui.button(t("insert.manager")).clicked() {
                self.add_manager_above(id);
                ui.close_menu();
            }
            ui.separator();
        }
        if has_sel {
            if ui.button(t("edit.edit_text")).clicked() {
                let id = self.sel[0];
                self.start_edit(id);
                ui.close_menu();
            }
            if ui.button(t("edit.cut")).clicked() {
                self.cut();
                ui.close_menu();
            }
            if ui.button(t("edit.copy")).clicked() {
                self.copy();
                ui.close_menu();
            }
        }
        if self.clipboard.is_some() && ui.button(t("edit.paste")).clicked() {
            let first = self.clipboard.as_ref().and_then(|c| c.0.first().map(|n| pos2(n.x, n.y)));
            let off = first.map(|f| at - f);
            self.paste(off);
            ui.close_menu();
        }
        if has_sel {
            if ui.button(t("edit.duplicate")).clicked() {
                self.duplicate();
                ui.close_menu();
            }
            if ui.button(t("edit.delete")).clicked() {
                self.delete_selection();
                ui.close_menu();
            }
            ui.separator();
            if self.sel.len() > 1 {
                if ui.button(t("edit.group")).clicked() {
                    self.group();
                    ui.close_menu();
                }
                if ui.button(t("insert.connect")).clicked() {
                    self.connect_selected();
                    ui.close_menu();
                }
            }
            if ui.button(t("edit.ungroup")).clicked() {
                self.ungroup();
                ui.close_menu();
            }
            if ui.button(t("edit.lock")).clicked() {
                self.toggle_lock();
                ui.close_menu();
            }
            ui.menu_button(t("menu.layout"), |ui| {
                if ui.button(t("edit.front")).clicked() {
                    self.reorder(2);
                    ui.close_menu();
                }
                if ui.button(t("edit.forward")).clicked() {
                    self.reorder(1);
                    ui.close_menu();
                }
                if ui.button(t("edit.backward")).clicked() {
                    self.reorder(-1);
                    ui.close_menu();
                }
                if ui.button(t("edit.back")).clicked() {
                    self.reorder(-2);
                    ui.close_menu();
                }
                ui.separator();
                self.align_menu(ui);
            });
            if ui.button(t("edit.copy_format")).clicked() {
                self.format_clip = self.d().node(self.sel[0]).map(|n| n.style.clone());
                ui.close_menu();
            }
            if self.format_clip.is_some() && ui.button(t("edit.paste_format")).clicked() {
                self.paste_format();
                ui.close_menu();
            }
            if ui.button(t("tools.save_shape")).clicked() {
                self.dialog = Dialog::NameShape(String::new());
                ui.close_menu();
            }
        } else if !self.sel_edges.is_empty() {
            if ui.button(t("prop.reverse")).clicked() {
                self.reverse_edges();
                ui.close_menu();
            }
            if ui.button(t("edit.delete")).clicked() {
                self.delete_selection();
                ui.close_menu();
            }
        } else {
            if ui.button(t("insert.position")).clicked() {
                self.add_item(LibItem::Org(0), at);
                ui.close_menu();
            }
            if ui.button(t("shape.rounded")).clicked() {
                self.add_item(LibItem::Shape(ShapeKind::Rounded), at);
                ui.close_menu();
            }
            if ui.button(t("insert.text")).clicked() {
                self.add_item(LibItem::Shape(ShapeKind::Text), at);
                ui.close_menu();
            }
            ui.separator();
            if ui.button(t("edit.select_all")).clicked() {
                self.select_all();
                ui.close_menu();
            }
            if ui.button(t("layout.apply")).clicked() {
                self.apply_layout();
                ui.close_menu();
            }
            if ui.button(t("view.fit")).clicked() {
                self.fit_view();
                ui.close_menu();
            }
        }
    }

    pub fn paste_format(&mut self) {
        let Some(st) = self.format_clip.clone() else { return };
        self.push_undo("");
        let sel = self.sel.clone();
        for n in self.dm().nodes.iter_mut().filter(|n| sel.contains(&n.id)) {
            n.style = st.clone();
        }
    }

    pub fn reverse_edges(&mut self) {
        self.push_undo("");
        let se = self.sel_edges.clone();
        for e in self.dm().edges.iter_mut().filter(|e| se.contains(&e.id)) {
            std::mem::swap(&mut e.from, &mut e.to);
            std::mem::swap(&mut e.from_side, &mut e.to_side);
            std::mem::swap(&mut e.start_arrow, &mut e.end_arrow);
        }
        self.dm().sync_managers();
    }

    pub fn align_menu(&mut self, ui: &mut egui::Ui) {
        use crate::layout::Align;
        let items: [(&'static str, Option<Align>); 6] = [
            ("layout.align_left", Some(Align::Left)),
            ("layout.align_center", Some(Align::HCenter)),
            ("layout.align_right", Some(Align::Right)),
            ("layout.align_top", Some(Align::Top)),
            ("layout.align_middle", Some(Align::VMiddle)),
            ("layout.align_bottom", Some(Align::Bottom)),
        ];
        for (k, a) in items {
            if ui.add_enabled(self.sel.len() >= 2, egui::Button::new(t(k))).clicked() {
                self.push_undo("");
                let sel = self.sel.clone();
                crate::layout::align(self.dm(), &sel, a.unwrap());
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.add_enabled(self.sel.len() >= 3, egui::Button::new(t("layout.distribute_h"))).clicked() {
            self.push_undo("");
            let sel = self.sel.clone();
            crate::layout::distribute(self.dm(), &sel, true);
            ui.close_menu();
        }
        if ui.add_enabled(self.sel.len() >= 3, egui::Button::new(t("layout.distribute_v"))).clicked() {
            self.push_undo("");
            let sel = self.sel.clone();
            crate::layout::distribute(self.dm(), &sel, false);
            ui.close_menu();
        }
        if ui.add_enabled(self.sel.len() >= 2, egui::Button::new(t("layout.same_size"))).clicked() {
            self.push_undo("");
            let sel = self.sel.clone();
            crate::layout::same_size(self.dm(), &sel);
            ui.close_menu();
        }
    }
}
