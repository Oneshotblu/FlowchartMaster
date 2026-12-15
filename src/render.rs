//! Draws a diagram onto an egui painter (the main canvas, minimap and previews).

use crate::content::{layout_node, Labels, Measure};
use crate::geometry::*;
use crate::model::*;
use eframe::egui::{self, pos2, vec2, Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureId};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
/// Font families egui can draw now (built-in ones plus system fonts loaded on use).
pub static REGISTERED: std::sync::LazyLock<std::sync::RwLock<HashSet<String>>> = std::sync::LazyLock::new(Default::default);

pub fn family_list() -> Vec<String> {
    FAMILIES.get().cloned().unwrap_or_else(|| vec!["Sans".into(), "Serif".into(), "Mono".into()])
}

pub fn font_family(name: &str, bold: bool) -> FontFamily {
    let reg = REGISTERED.read().ok();
    let has = |n: &str| reg.as_ref().map(|r| r.contains(n)).unwrap_or(false);
    if bold {
        let b = format!("{} Bold", name);
        if has(&b) {
            return FontFamily::Name(b.into());
        }
    }
    if has(name) {
        return FontFamily::Name(name.into());
    }
    if name == "Mono" {
        FontFamily::Monospace
    } else {
        FontFamily::Proportional
    }
}

pub fn c32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

pub fn c32a(c: Rgba, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], ((c[3] as f32) * opacity.clamp(0.0, 1.0)) as u8)
}

pub struct EguiMeasure<'a> {
    pub ctx: &'a egui::Context,
}

impl Measure for EguiMeasure<'_> {
    fn wrap(&self, text: &str, family: &str, size: f32, bold: bool, max_w: f32) -> Vec<(String, f32)> {
        let fam = font_family(family, bold);
        let galley = self.ctx.fonts(|f| f.layout(text.to_owned(), FontId::new(size.max(1.0), fam), Color32::BLACK, max_w.max(1.0)));
        let mut out = Vec::new();
        for row in &galley.rows {
            let s: String = row.glyphs.iter().map(|g| g.chr).collect();
            let s = s.trim_end().to_string();
            out.push((s, row.rect.width()));
        }
        if out.is_empty() {
            out.push((String::new(), 0.0));
        }
        out
    }
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: Pos2,
    pub zoom: f32,
}

impl View {
    pub fn s(&self, p: Pos2) -> Pos2 {
        pos2(self.origin.x + p.x * self.zoom, self.origin.y + p.y * self.zoom)
    }
    pub fn d(&self, p: Pos2) -> Pos2 {
        pos2((p.x - self.origin.x) / self.zoom, (p.y - self.origin.y) / self.zoom)
    }
    pub fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.s(r.min), self.s(r.max))
    }
}

pub struct Textures<'a> {
    /// image id -> (texture, width, height)
    pub map: &'a HashMap<String, (TextureId, f32, f32)>,
}

/// Is the polygon convex (every turn the same way)?
fn is_convex(pts: &[Pos2]) -> bool {
    let n = pts.len();
    let mut sign = 0.0f32;
    for i in 0..n {
        let (a, b, c) = (pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        let cross = (b - a).x * (c - b).y - (b - a).y * (c - b).x;
        if cross.abs() < 1e-4 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

pub fn fill_poly(painter: &Painter, pts: &[Pos2], color: Color32) {
    if pts.len() < 3 || color.a() == 0 {
        return;
    }
    if is_convex(pts) {
        // egui fills convex shapes with smooth (anti-aliased) edges, like its own rectangles
        painter.add(Shape::convex_polygon(pts.to_vec(), color, Stroke::NONE));
        return;
    }
    let tris = triangulate(pts);
    let mut mesh = Mesh::default();
    for p in pts {
        mesh.colored_vertex(*p, color);
    }
    for t in tris {
        mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
    }
    painter.add(Shape::mesh(mesh));
}

pub fn stroke_poly(painter: &Painter, pts: &[Pos2], closed: bool, stroke: Stroke, dash: Dash) {
    if pts.len() < 2 || stroke.width <= 0.0 {
        return;
    }
    let mut v = pts.to_vec();
    if closed {
        if dash == Dash::Solid && pts.len() >= 3 {
            // one closed line: the corner where it starts is joined like the others
            // (an open line leaves a notch there)
            painter.add(Shape::closed_line(v, stroke));
            return;
        }
        // dashed: start half way along the first edge so the pattern does not begin on a corner
        let mid = pts[0] + (pts[1] - pts[0]) * 0.5;
        v = std::iter::once(mid).chain(pts[1..].iter().copied()).chain([pts[0], mid]).collect();
    }
    for piece in dash_polyline(&v, dash, stroke.width) {
        if piece.len() == 2 {
            painter.line_segment([piece[0], piece[1]], stroke);
        } else {
            painter.add(Shape::line(piece, stroke));
        }
    }
}

fn circle_mesh(painter: &Painter, tex: TextureId, c: Pos2, r: f32, uv: Rect, tint: Color32) {
    let mut mesh = Mesh::with_texture(tex);
    let n = 40;
    mesh.vertices.push(egui::epaint::Vertex { pos: c, uv: uv.center(), color: tint });
    for i in 0..=n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        let (s, co) = a.sin_cos();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: pos2(c.x + co * r, c.y + s * r),
            uv: pos2(uv.center().x + co * uv.width() * 0.5, uv.center().y + s * uv.height() * 0.5),
            color: tint,
        });
    }
    for i in 0..n {
        mesh.add_triangle(0, (i + 1) as u32, (i + 2) as u32);
    }
    painter.add(Shape::mesh(mesh));
}

/// Square (centre-cropped) UV rect for an image of the given size.
pub fn square_uv(w: f32, h: f32) -> Rect {
    if w > h {
        let k = h / w;
        Rect::from_min_max(pos2(0.5 - k * 0.5, 0.0), pos2(0.5 + k * 0.5, 1.0))
    } else {
        let k = w / h;
        Rect::from_min_max(pos2(0.0, 0.5 - k * 0.5), pos2(1.0, 0.5 + k * 0.5))
    }
}

pub fn draw_icon(painter: &Painter, name: &str, r: Rect, color: Color32) {
    let sw = (r.width() * 0.08).max(1.0);
    let stroke = Stroke::new(sw, color);
    let map = |p: [f32; 2]| pos2(r.left() + p[0] * r.width(), r.top() + p[1] * r.height());
    for prim in crate::icons::icon(name) {
        match prim {
            crate::icons::Prim::Circle(x, y, rad, filled) => {
                let c = map([x, y]);
                let rr = rad * r.width();
                if filled {
                    painter.circle_filled(c, rr, color);
                } else {
                    painter.circle_stroke(c, rr, stroke);
                }
            }
            crate::icons::Prim::Poly(pts, closed, filled) => {
                let v: Vec<Pos2> = pts.iter().map(|p| map(*p)).collect();
                if filled && v.len() >= 3 {
                    fill_poly(painter, &v, color);
                } else {
                    stroke_poly(painter, &v, closed, stroke, Dash::Solid);
                }
            }
        }
    }
}

pub struct DrawOpts {
    pub simplified: bool,
    pub show_uncertain: bool,
}

pub fn draw_node(painter: &Painter, view: &View, n: &Node, m: &dyn Measure, labels: &Labels, tex: &Textures, opts: &DrawOpts) {
    let st = &n.style;
    let g = shape_geom(n);
    let z = view.zoom;
    let outline: Vec<Pos2> = g.outline.iter().map(|p| view.s(*p)).collect();
    let op = st.opacity;
    if st.shadow && outline.len() >= 3 && !opts.simplified {
        let off = vec2(3.0, 4.0) * z.max(0.4);
        let sh: Vec<Pos2> = outline.iter().map(|p| *p + off).collect();
        fill_poly(painter, &sh, Color32::from_black_alpha((50.0 * op) as u8));
    }
    if outline.len() >= 3 {
        fill_poly(painter, &outline, c32a(st.fill, op));
    }
    if !opts.simplified {
        // the header band is the block's own outline cut off, so it never leaves the rounded corners
        if let Some(bp) = band_poly(&g) {
            let col = if n.shape == ShapeKind::OrgCard {
                c32a(crate::util::darker(st.border, 0.0), op)
            } else {
                c32a(crate::util::darker(st.fill, 0.12), op)
            };
            let pts: Vec<Pos2> = bp.iter().map(|p| view.s(*p)).collect();
            fill_poly(painter, &pts, col);
        }
    }
    if st.border_width > 0.0 && outline.len() >= 2 {
        let stroke = Stroke::new((st.border_width * z).max(0.6), c32a(st.border, op));
        stroke_styled(painter, &outline, true, stroke, st.border_dash);
        for dl in &g.deco {
            let v: Vec<Pos2> = dl.iter().map(|p| view.s(*p)).collect();
            stroke_poly(painter, &v, false, stroke, Dash::Solid);
        }
    }
    if opts.show_uncertain && n.uncertain {
        draw_halo(painter, view, n, 4.0, Stroke::new(2.0, Color32::from_rgb(230, 60, 40)), false);
    }
    if opts.simplified || z < 0.12 {
        return;
    }
    let content = layout_node(n, m, labels);
    if let Some(pr) = content.photo {
        let r = view.rect(pr);
        let c = r.center();
        let rad = r.width() * 0.5;
        if let Some((id, w, h)) = n.photo.as_ref().and_then(|p| tex.map.get(p)) {
            circle_mesh(painter, *id, c, rad, square_uv(*w, *h), Color32::WHITE.gamma_multiply(op));
        } else {
            painter.circle_filled(c, rad, Color32::from_gray(200));
        }
        painter.circle_stroke(c, rad, Stroke::new((1.5 * z).max(0.8), c32a(st.border, op)));
    }
    if let (Some(ir), Some(icon)) = (content.icon, &n.icon) {
        let r = view.rect(ir);
        if let Some(img) = icon.strip_prefix("img:") {
            if let Some((id, _, _)) = tex.map.get(img) {
                painter.image(*id, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(op));
            }
        } else {
            draw_icon(painter, icon, r, c32a(st.text_color, op));
        }
    }
    for l in &content.lines {
        let size = ((l.size * z) * 2.0).round() / 2.0;
        let anchor = view.s(pos2(l.anchor_x, l.pos.y));
        // x of the line from its alignment anchor and the width it really has at this size
        let place = |w: f32| match l.align {
            HAlign::Left => anchor.x,
            HAlign::Center => anchor.x - w * 0.5,
            HAlign::Right => anchor.x - w,
        };
        if size < 3.0 {
            let w = l.width * z;
            painter.rect_filled(
                Rect::from_min_size(pos2(place(w), anchor.y + size * 0.3), vec2(w, (size * 0.5).max(0.5))),
                0.0,
                c32a(l.color, op * 0.4),
            );
            continue;
        }
        let fam = font_family(&l.family, l.bold);
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &l.text,
            0.0,
            egui::TextFormat { font_id: FontId::new(size, fam), color: c32a(l.color, op), italics: l.italic, ..Default::default() },
        );
        let galley = painter.ctx().fonts(|f| f.layout_job(job));
        let x = place(galley.size().x);
        painter.galley(pos2(x, anchor.y), galley, c32a(l.color, op));
    }
}

/// Selection / hover / mark outline `expand` screen pixels outside the block,
/// following its own contour (rounded corners, angles) instead of a rectangle.
pub fn draw_halo(painter: &Painter, view: &View, n: &Node, expand: f32, stroke: Stroke, dashed: bool) {
    let pts: Vec<Pos2> = halo_outline(n, expand / view.zoom.max(0.01)).iter().map(|p| view.s(*p)).collect();
    stroke_poly(painter, &pts, true, stroke, if dashed { Dash::Dashed } else { Dash::Solid });
}

/// Stroke a line in any style; `Double` draws two thin parallel lines.
pub fn stroke_styled(painter: &Painter, pts: &[Pos2], closed: bool, stroke: Stroke, dash: Dash) {
    if dash == Dash::Double {
        let thin = Stroke::new((stroke.width * 0.45).max(0.6), stroke.color);
        let gap = (stroke.width * 0.9).max(1.4);
        for off in [gap, -gap] {
            stroke_poly(painter, &offset_polyline(pts, off, closed), closed, thin, Dash::Solid);
        }
    } else {
        stroke_poly(painter, pts, closed, stroke, dash);
    }
}

pub fn draw_arrow(painter: &Painter, a: ArrowShape, col: Color32, w: f32, bg: Color32) {
    match a {
        ArrowShape::Filled(v) => fill_poly(painter, &v, col),
        ArrowShape::Lines(v) => {
            if v.len() > 3 && (v[0] - v[v.len() - 1]).length() < 0.01 {
                fill_poly(painter, &v[..v.len() - 1], bg);
            }
            stroke_poly(painter, &v, false, Stroke::new(w, col), Dash::Solid)
        }
        ArrowShape::Circle(c, r, filled) => {
            if filled {
                painter.circle_filled(c, r, col);
            } else {
                painter.circle(c, r, bg, Stroke::new(w, col));
            }
        }
    }
}

pub fn draw_edge(painter: &Painter, view: &View, d: &Diagram, e: &Edge, ed: &EdgeDraw, highlight: bool, labels_on: bool, heads: &mut HashSet<(i32, i32, i32, i32, u8, [u8; 4])>) {
    let z = view.zoom;
    let sp: Vec<Pos2> = ed.route.iter().map(|p| view.s(*p)).collect();
    let mut col = c32(e.color);
    if e.uncertain {
        col = Color32::from_rgb(230, 60, 40);
    }
    let w = (e.width * z).max(0.7);
    if highlight {
        stroke_poly(painter, &sp, false, Stroke::new(w + 5.0, Color32::from_rgba_unmultiplied(40, 140, 255, 90)), Dash::Solid);
    }
    let n = sp.len();
    for piece in &ed.pieces {
        let pp: Vec<Pos2> = piece.pts.iter().map(|p| view.s(*p)).collect();
        let s = if piece.at_start { arrow_inset(e.start_arrow, w) * 0.9 } else { 0.0 };
        let t = if piece.at_end { arrow_inset(e.end_arrow, w) * 0.9 } else { 0.0 };
        stroke_styled(painter, &trim_polyline(&pp, s, t), false, Stroke::new(w, col), e.dash);
    }
    if n >= 2 {
        for (kind, tip, prev) in [(e.end_arrow, sp[n - 1], sp[n - 2]), (e.start_arrow, sp[0], sp[1])] {
            let dir = (tip - prev).normalized();
            // two connectors ending in the same arrowhead draw it once
            let key = ((tip.x * 4.0) as i32, (tip.y * 4.0) as i32, (dir.x * 100.0) as i32, (dir.y * 100.0) as i32, kind as u8, e.color);
            if kind != ArrowKind::None && !heads.insert(key) {
                continue;
            }
            if let Some(a) = arrow_shape(kind, tip, dir, w) {
                draw_arrow(painter, a, col, w, c32(d.background));
            }
        }
    }
    if labels_on && !e.label.is_empty() && z > 0.2 {
        let (mid, _) = polyline_mid(&sp);
        let font = FontId::new((11.0 * z).max(6.0), FontFamily::Proportional);
        let galley = painter.ctx().fonts(|f| f.layout_no_wrap(e.label.clone(), font, col));
        let r = Rect::from_center_size(mid, galley.size() + vec2(6.0, 2.0));
        painter.rect_filled(r, 2.0, c32(d.background));
        painter.galley(r.min + vec2(3.0, 1.0), galley, col);
    }
}

pub fn draw_grid(painter: &Painter, view: &View, rect: Rect, grid: f32, bg: Rgba) {
    let mut step = grid * view.zoom;
    while step < 8.0 {
        step *= 5.0;
    }
    let dark = crate::util::luminance(bg) < 0.5;
    // on dark pages: opaque lines a touch lighter than the page (translucent white looks too strong)
    let col = if dark { c32(crate::util::lighter(bg, 0.05)) } else { Color32::from_black_alpha(16) };
    let col_major = if dark { c32(crate::util::lighter(bg, 0.11)) } else { Color32::from_black_alpha(30) };
    let ox = (view.origin.x - rect.left()).rem_euclid(step);
    let oy = (view.origin.y - rect.top()).rem_euclid(step);
    let major = step * 5.0;
    let mx = (view.origin.x - rect.left()).rem_euclid(major);
    let my = (view.origin.y - rect.top()).rem_euclid(major);
    let mut x = rect.left() + ox;
    while x < rect.right() {
        let is_major = ((x - rect.left() - mx) / step).round() as i64 % 5 == 0;
        painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, if is_major { col_major } else { col }));
        x += step;
    }
    let mut y = rect.top() + oy;
    while y < rect.bottom() {
        let is_major = ((y - rect.top() - my) / step).round() as i64 % 5 == 0;
        painter.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0, if is_major { col_major } else { col }));
        y += step;
    }
}

/// Draw the whole diagram (containers, connectors, then blocks), culled to `clip`.
pub fn draw_diagram(
    painter: &Painter,
    view: &View,
    d: &Diagram,
    m: &dyn Measure,
    labels: &Labels,
    tex: &Textures,
    clip: Rect,
    selected_edges: &HashSet<Id>,
    opts: &DrawOpts,
) -> HashMap<Id, Vec<Pos2>> {
    let visible = |n: &Node| view.rect(node_rect(n)).expand(10.0).intersects(clip);
    for n in d.nodes.iter().filter(|n| n.shape.is_container()) {
        if visible(n) {
            draw_node(painter, view, n, m, labels, tex, opts);
        }
    }
    let mut routes = HashMap::new();
    let mut heads = HashSet::new();
    for (id, ed) in routed_edges(d) {
        if let Some(e) = d.edge(id) {
            draw_edge(painter, view, d, e, &ed, selected_edges.contains(&id), !opts.simplified, &mut heads);
        }
        routes.insert(id, ed.route);
    }
    for n in d.nodes.iter().filter(|n| !n.shape.is_container()) {
        if visible(n) {
            draw_node(painter, view, n, m, labels, tex, opts);
        }
    }
    routes
}
