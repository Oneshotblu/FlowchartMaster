//! Shape outlines, connector anchors and routing, arrowheads and hit-testing.
//! Everything works in diagram coordinates; renderers/exporters share it so the
//! canvas, SVG, PDF and PNG output look the same.

use crate::model::*;
use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};

pub fn node_rect(n: &Node) -> Rect {
    Rect::from_min_size(pos2(n.x, n.y), vec2(n.w.max(1.0), n.h.max(1.0)))
}

pub const HEADER_H: f32 = 28.0;

pub struct ShapeGeom {
    /// Closed outline polygon (empty for pure text).
    pub outline: Vec<Pos2>,
    /// Extra decoration strokes drawn with the border style.
    pub deco: Vec<Vec<Pos2>>,
    /// Header band (containers, swimlanes, org cards accent).
    pub band: Option<Rect>,
    /// Area available for text/icons.
    pub text_rect: Rect,
}

fn rounded_rect_pts(r: Rect, rad: f32, out: &mut Vec<Pos2>) {
    let rad = rad.min(r.width() * 0.5).min(r.height() * 0.5).max(0.0);
    if rad < 0.5 {
        out.extend_from_slice(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]);
        return;
    }
    let segs = 8;
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -90.0f32),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), 90.0),
        (pos2(r.left() + rad, r.top() + rad), 180.0),
    ];
    for (c, a0) in corners {
        for i in 0..=segs {
            let a = (a0 + 90.0 * i as f32 / segs as f32).to_radians();
            out.push(c + vec2(a.cos(), a.sin()) * rad);
        }
    }
}

fn ellipse_pts(r: Rect, n: usize) -> Vec<Pos2> {
    let c = r.center();
    let (rx, ry) = (r.width() * 0.5, r.height() * 0.5);
    (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
            pos2(c.x + rx * a.cos(), c.y + ry * a.sin())
        })
        .collect()
}

pub fn shape_geom(n: &Node) -> ShapeGeom {
    let r = node_rect(n);
    let (l, t, rt, b) = (r.left(), r.top(), r.right(), r.bottom());
    let (w, h) = (r.width(), r.height());
    let c = r.center();
    let mut deco = Vec::new();
    let mut band = None;
    let mut text_rect = r;
    let outline: Vec<Pos2> = match n.shape {
        ShapeKind::Rect => vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()],
        ShapeKind::Rounded | ShapeKind::OrgCard | ShapeKind::Container => {
            let mut v = Vec::new();
            rounded_rect_pts(r, n.style.corner_radius, &mut v);
            if n.shape == ShapeKind::OrgCard {
                band = Some(Rect::from_min_max(pos2(l, t), pos2(rt, t + 5.0_f32.min(h * 0.2))));
            }
            if n.shape == ShapeKind::Container {
                let hh = HEADER_H.min(h * 0.5);
                band = Some(Rect::from_min_max(pos2(l, t), pos2(rt, t + hh)));
                text_rect = band.unwrap();
            }
            v
        }
        ShapeKind::Swimlane => {
            let hh = HEADER_H.min(h * 0.5);
            band = Some(Rect::from_min_max(pos2(l, t), pos2(rt, t + hh)));
            text_rect = band.unwrap();
            vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
        }
        ShapeKind::Terminal => {
            let mut v = Vec::new();
            rounded_rect_pts(r, h.min(w) * 0.5, &mut v);
            text_rect = r.shrink2(vec2((h * 0.3).min(w * 0.2), 0.0));
            v
        }
        ShapeKind::Ellipse => {
            text_rect = r.shrink2(vec2(w * 0.15, h * 0.15));
            ellipse_pts(r, 64)
        }
        ShapeKind::Diamond => {
            text_rect = r.shrink2(vec2(w * 0.22, h * 0.22));
            vec![pos2(c.x, t), pos2(rt, c.y), pos2(c.x, b), pos2(l, c.y)]
        }
        ShapeKind::Hexagon => {
            let i = (h * 0.5).min(w * 0.25);
            text_rect = r.shrink2(vec2(i * 0.8, 0.0));
            vec![pos2(l + i, t), pos2(rt - i, t), pos2(rt, c.y), pos2(rt - i, b), pos2(l + i, b), pos2(l, c.y)]
        }
        ShapeKind::Octagon => {
            let k = w.min(h) * 0.29;
            text_rect = r.shrink2(vec2(k * 0.4, k * 0.4));
            vec![
                pos2(l + k, t),
                pos2(rt - k, t),
                pos2(rt, t + k),
                pos2(rt, b - k),
                pos2(rt - k, b),
                pos2(l + k, b),
                pos2(l, b - k),
                pos2(l, t + k),
            ]
        }
        ShapeKind::Parallelogram => {
            let s = (w * 0.2).min(h * 0.6);
            text_rect = r.shrink2(vec2(s * 0.8, 0.0));
            vec![pos2(l + s, t), pos2(rt, t), pos2(rt - s, b), pos2(l, b)]
        }
        ShapeKind::Document => {
            let a = (h * 0.08).min(12.0);
            let mut v = vec![pos2(l, t), pos2(rt, t), pos2(rt, b - a)];
            let segs = 24;
            for i in 1..segs {
                let f = i as f32 / segs as f32;
                let x = rt - w * f;
                let y = b - a + a * (f * std::f32::consts::TAU).sin();
                v.push(pos2(x, y));
            }
            v.push(pos2(l, b - a));
            text_rect = Rect::from_min_max(pos2(l, t), pos2(rt, b - a * 1.5));
            v
        }
        ShapeKind::Database => {
            let ry = (h * 0.13).min(14.0).max(2.0);
            let rx = w * 0.5;
            let mut v = Vec::new();
            let segs = 24;
            // top half ellipse (back), from left to right
            for i in 0..=segs {
                let a = std::f32::consts::PI + std::f32::consts::PI * i as f32 / segs as f32;
                v.push(pos2(c.x + rx * a.cos(), t + ry + ry * a.sin()));
            }
            // bottom half ellipse, right to left
            for i in 0..=segs {
                let a = std::f32::consts::PI * i as f32 / segs as f32;
                v.push(pos2(c.x + rx * a.cos(), b - ry + ry * a.sin()));
            }
            let mut front = Vec::new();
            for i in 0..=segs {
                let a = std::f32::consts::PI * i as f32 / segs as f32;
                front.push(pos2(c.x + rx * a.cos(), t + ry + ry * a.sin()));
            }
            deco.push(front);
            text_rect = Rect::from_min_max(pos2(l, t + ry * 2.0), pos2(rt, b - ry * 0.5));
            v
        }
        ShapeKind::Triangle => {
            text_rect = Rect::from_min_max(pos2(l + w * 0.25, t + h * 0.4), pos2(rt - w * 0.25, b));
            vec![pos2(c.x, t), pos2(rt, b), pos2(l, b)]
        }
        ShapeKind::Note => {
            let f = (w.min(h) * 0.2).min(18.0);
            deco.push(vec![pos2(rt - f, t), pos2(rt - f, t + f), pos2(rt, t + f)]);
            vec![pos2(l, t), pos2(rt - f, t), pos2(rt, t + f), pos2(rt, b), pos2(l, b)]
        }
        ShapeKind::Subroutine => {
            let k = (w * 0.08).min(12.0);
            deco.push(vec![pos2(l + k, t), pos2(l + k, b)]);
            deco.push(vec![pos2(rt - k, t), pos2(rt - k, b)]);
            text_rect = r.shrink2(vec2(k, 0.0));
            vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
        }
        ShapeKind::Star => {
            text_rect = r.shrink2(vec2(w * 0.3, h * 0.3));
            let mut v = Vec::new();
            for i in 0..10 {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 5.0;
                let k = if i % 2 == 0 { 1.0 } else { 0.42 };
                v.push(pos2(c.x + a.cos() * w * 0.5 * k, c.y + a.sin() * h * 0.5 * k + h * 0.05));
            }
            v
        }
        ShapeKind::Text => Vec::new(),
        ShapeKind::Freeform => {
            if n.points.len() >= 3 {
                n.points.iter().map(|p| pos2(l + p[0] * w, t + p[1] * h)).collect()
            } else {
                vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
            }
        }
    };
    ShapeGeom { outline, deco, band, text_rect }
}

/// The header band as a polygon: the block's own outline cut at the band's
/// lower edge, so the band follows the rounded corners exactly instead of
/// being a rectangle with its own (different) radius.
pub fn band_poly(g: &ShapeGeom) -> Option<Vec<Pos2>> {
    let yb = g.band?.bottom();
    let src = &g.outline;
    let mut out = Vec::new();
    for i in 0..src.len() {
        let (a, c) = (src[i], src[(i + 1) % src.len()]);
        if a.y <= yb {
            out.push(a);
        }
        if (a.y <= yb) != (c.y <= yb) {
            out.push(pos2(a.x + (c.x - a.x) * (yb - a.y) / (c.y - a.y), yb));
        }
    }
    (out.len() >= 3).then_some(out)
}

/// The block's contour moved `d` outwards (drawing units): the line selection,
/// hover and "uncertain" marks follow, so rounded or angled blocks get a
/// matching halo instead of a rectangle.
pub fn halo_outline(n: &Node, d: f32) -> Vec<Pos2> {
    let r = node_rect(n);
    let mut out = Vec::new();
    match n.shape {
        ShapeKind::Rounded | ShapeKind::OrgCard | ShapeKind::Container => {
            let rad = n.style.corner_radius.min(r.width() * 0.5).min(r.height() * 0.5).max(0.0);
            rounded_rect_pts(r.expand(d), rad + d, &mut out);
        }
        ShapeKind::Terminal => rounded_rect_pts(r.expand(d), r.width().min(r.height()) * 0.5 + d, &mut out),
        _ => {
            let poly = hit_outline(n);
            // the offset goes to the left of the travel direction: outside only for clockwise (on screen) outlines
            let area: f32 = (0..poly.len()).map(|i| poly[i].x * poly[(i + 1) % poly.len()].y - poly[(i + 1) % poly.len()].x * poly[i].y).sum();
            out = offset_polyline(&poly, if area >= 0.0 { d } else { -d }, true);
        }
    }
    out
}

/// Polygon of a node used for hit tests and anchors (text nodes use their box).
pub fn hit_outline(n: &Node) -> Vec<Pos2> {
    let g = shape_geom(n);
    if g.outline.len() >= 3 {
        g.outline
    } else {
        let r = node_rect(n);
        vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
    }
}

pub fn point_in_poly(p: Pos2, poly: &[Pos2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y + 1e-9) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Intersection of the ray centre->target with the polygon outline.
fn ray_hit(poly: &[Pos2], from: Pos2, to: Pos2) -> Option<Pos2> {
    let d = to - from;
    let mut best: Option<(f32, Pos2)> = None;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let e = b - a;
        let den = d.x * e.y - d.y * e.x;
        if den.abs() < 1e-9 {
            continue;
        }
        let w = a - from;
        let t = (w.x * e.y - w.y * e.x) / den;
        let u = (w.x * d.y - w.y * d.x) / den;
        if t >= 0.0 && (-1e-4..=1.0001).contains(&u) {
            if best.map(|(bt, _)| t < bt).unwrap_or(true) {
                best = Some((t, from + d * t));
            }
        }
    }
    best.map(|b| b.1)
}

pub fn side_dir(s: Side) -> Vec2 {
    match s {
        Side::Top => vec2(0.0, -1.0),
        Side::Bottom => vec2(0.0, 1.0),
        Side::Left => vec2(-1.0, 0.0),
        Side::Right => vec2(1.0, 0.0),
        Side::Auto => vec2(0.0, 1.0),
    }
}

/// Anchor point of a node on the given side (projected onto the real outline).
pub fn anchor(n: &Node, side: Side) -> Pos2 {
    let r = node_rect(n);
    let c = r.center();
    let target = match side {
        Side::Top => pos2(c.x, r.top()),
        Side::Bottom => pos2(c.x, r.bottom()),
        Side::Left => pos2(r.left(), c.y),
        Side::Right => pos2(r.right(), c.y),
        Side::Auto => c,
    };
    if n.shape == ShapeKind::Text || n.shape == ShapeKind::Rect || n.shape.is_container() {
        return target;
    }
    let poly = hit_outline(n);
    ray_hit(&poly, c, target + (target - c) * 0.01).unwrap_or(target)
}

/// Pick the sides used by an edge when they are on Auto.
pub fn auto_sides(a: &Node, b: &Node, e: &Edge, dir: Direction) -> (Side, Side) {
    let ra = node_rect(a);
    let rb = node_rect(b);
    let d = rb.center() - ra.center();
    let gap_y = d.y.abs() - (ra.height() + rb.height()) * 0.5;
    let gap_x = d.x.abs() - (ra.width() + rb.width()) * 0.5;
    let vertical = if e.kind == EdgeKind::Hierarchy {
        // reporting lines follow the chart direction whenever the levels are separated
        match dir {
            Direction::TopDown | Direction::BottomUp => gap_y > -5.0 || gap_y >= gap_x,
            _ => !(gap_x > -5.0 || gap_x >= gap_y),
        }
    } else {
        gap_y >= gap_x
    };
    let (mut s0, mut s1) = if vertical {
        if d.y >= 0.0 {
            (Side::Bottom, Side::Top)
        } else {
            (Side::Top, Side::Bottom)
        }
    } else if d.x >= 0.0 {
        (Side::Right, Side::Left)
    } else {
        (Side::Left, Side::Right)
    };
    if e.from_side != Side::Auto {
        s0 = e.from_side;
    }
    if e.to_side != Side::Auto {
        s1 = e.to_side;
    }
    (s0, s1)
}

fn is_vertical(s: Side) -> bool {
    matches!(s, Side::Top | Side::Bottom)
}

fn seg_hits_rect(a: Pos2, b: Pos2, r: &Rect) -> bool {
    let r = r.shrink(2.0);
    if (a.y - b.y).abs() < 0.01 {
        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
        a.y > r.top() && a.y < r.bottom() && x1 > r.left() && x0 < r.right()
    } else if (a.x - b.x).abs() < 0.01 {
        let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
        a.x > r.left() && a.x < r.right() && y1 > r.top() && y0 < r.bottom()
    } else {
        false
    }
}

fn simplify(pts: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(pts.len());
    for p in pts {
        if let Some(last) = out.last() {
            if (*last - p).length() < 0.01 {
                continue;
            }
        }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let cross = (b - a).x * (p - b).y - (b - a).y * (p - b).x;
            if cross.abs() < 0.01 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Route a connector. Returns the polyline in diagram coordinates.
pub fn route_edge(d: &Diagram, e: &Edge) -> Option<Vec<Pos2>> {
    let a = d.node(e.from)?;
    let b = d.node(e.to)?;
    if a.id == b.id {
        // self loop
        let r = node_rect(a);
        let p0 = pos2(r.right(), r.center().y - 8.0);
        let p1 = pos2(r.right(), r.center().y + 8.0);
        return Some(vec![p0, p0 + vec2(24.0, 0.0), p1 + vec2(24.0, 0.0), p1]);
    }
    let (s0, s1) = auto_sides(a, b, e, d.layout.direction);
    match e.routing {
        Routing::Straight => {
            let (p0, p1) = if e.from_side == Side::Auto && e.to_side == Side::Auto {
                let ca = node_rect(a).center();
                let cb = node_rect(b).center();
                let pa = ray_hit(&hit_outline(a), ca, cb).unwrap_or(ca);
                let pb = ray_hit(&hit_outline(b), cb, ca).unwrap_or(cb);
                (pa, pb)
            } else {
                (anchor(a, s0), anchor(b, s1))
            };
            Some(vec![p0, p1])
        }
        Routing::Curved => {
            let p0 = anchor(a, s0);
            let p3 = anchor(b, s1);
            // `mid` = how far the control points reach (0.5 is the classic curve); linear in `mid`, so a drag can invert it
            let k = e.mid.clamp(0.05, 0.95) * ((p3 - p0).length() * 0.8).max(40.0);
            let c1 = p0 + side_dir(s0) * k;
            let c2 = p3 + side_dir(s1) * k;
            let mut v = Vec::new();
            for i in 0..=24 {
                let t = i as f32 / 24.0;
                let it = 1.0 - t;
                let p = p0.to_vec2() * (it * it * it)
                    + c1.to_vec2() * (3.0 * it * it * t)
                    + c2.to_vec2() * (3.0 * it * t * t)
                    + p3.to_vec2() * (t * t * t);
                v.push(p.to_pos2());
            }
            Some(v)
        }
        Routing::Orthogonal => {
            let p0 = anchor(a, s0);
            let p3 = anchor(b, s1);
            let d0 = side_dir(s0);
            let d3 = side_dir(s1);
            let stub = 16.0;
            let s0p = p0 + d0 * stub;
            let s3p = p3 + d3 * stub;
            let obstacles: Vec<Rect> = d
                .nodes
                .iter()
                .filter(|n| n.id != a.id && n.id != b.id && !n.shape.is_container() && n.shape != ShapeKind::Text)
                .map(node_rect)
                .collect();
            let free = |pts: &[Pos2]| -> bool {
                pts.windows(2).all(|w| !obstacles.iter().any(|r| seg_hits_rect(w[0], w[1], r)))
            };
            let pts = if is_vertical(s0) && is_vertical(s1) {
                let forward = (d0.y > 0.0 && s3p.y >= s0p.y - 0.5) || (d0.y < 0.0 && s3p.y <= s0p.y + 0.5);
                if forward && d0.y == -d3.y {
                    let base = p0.y + (p3.y - p0.y) * e.mid.clamp(0.05, 0.95);
                    let mk = |my: f32| vec![p0, pos2(p0.x, my), pos2(p3.x, my), p3];
                    let mut best = mk(base);
                    if !free(&best) {
                        for k in 1..12 {
                            let off = (p3.y - p0.y) * 0.04 * k as f32;
                            let c1 = mk(base + off);
                            if free(&c1) && (base + off - p0.y).signum() == (p3.y - p0.y).signum() {
                                best = c1;
                                break;
                            }
                            let c2 = mk(base - off);
                            if free(&c2) && (base - off - p0.y).signum() == (p3.y - p0.y).signum() {
                                best = c2;
                                break;
                            }
                        }
                    }
                    best
                } else {
                    let ra = node_rect(a);
                    let rb = node_rect(b);
                    let mut mx = (p0.x + p3.x) * 0.5;
                    if (p0.x - p3.x).abs() < (ra.width() + rb.width()) * 0.5 + 10.0 {
                        mx = ra.right().max(rb.right()) + 20.0;
                    }
                    vec![p0, s0p, pos2(mx, s0p.y), pos2(mx, s3p.y), s3p, p3]
                }
            } else if !is_vertical(s0) && !is_vertical(s1) {
                let forward = (d0.x > 0.0 && s3p.x >= s0p.x - 0.5) || (d0.x < 0.0 && s3p.x <= s0p.x + 0.5);
                if forward && d0.x == -d3.x {
                    let base = p0.x + (p3.x - p0.x) * e.mid.clamp(0.05, 0.95);
                    let mk = |mx: f32| vec![p0, pos2(mx, p0.y), pos2(mx, p3.y), p3];
                    let mut best = mk(base);
                    if !free(&best) {
                        for k in 1..12 {
                            let off = (p3.x - p0.x) * 0.04 * k as f32;
                            let c1 = mk(base + off);
                            if free(&c1) {
                                best = c1;
                                break;
                            }
                            let c2 = mk(base - off);
                            if free(&c2) {
                                best = c2;
                                break;
                            }
                        }
                    }
                    best
                } else {
                    let ra = node_rect(a);
                    let rb = node_rect(b);
                    let mut my = (p0.y + p3.y) * 0.5;
                    if (p0.y - p3.y).abs() < (ra.height() + rb.height()) * 0.5 + 10.0 {
                        my = ra.bottom().max(rb.bottom()) + 20.0;
                    }
                    vec![p0, s0p, pos2(s0p.x, my), pos2(s3p.x, my), s3p, p3]
                }
            } else {
                // mixed: try a single corner
                let corner = if is_vertical(s0) { pos2(p0.x, p3.y) } else { pos2(p3.x, p0.y) };
                let ok0 = (corner - p0).dot(d0) > 0.0;
                let ok1 = (corner - p3).dot(d3) > 0.0;
                if ok0 && ok1 {
                    vec![p0, corner, p3]
                } else if is_vertical(s0) {
                    vec![p0, s0p, pos2(s3p.x, s0p.y), s3p, p3]
                } else {
                    vec![p0, s0p, pos2(s0p.x, s3p.y), s3p, p3]
                }
            };
            Some(simplify(pts))
        }
    }
}

pub fn dist_to_seg(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_sq();
    if l2 < 1e-9 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

pub fn dist_to_polyline(p: Pos2, pts: &[Pos2]) -> f32 {
    pts.windows(2).map(|w| dist_to_seg(p, w[0], w[1])).fold(f32::INFINITY, f32::min)
}

/// Middle of a polyline by length, with the direction of the segment there.
pub fn polyline_mid(pts: &[Pos2]) -> (Pos2, Vec2) {
    let total: f32 = pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let l = (w[1] - w[0]).length();
        if acc + l >= total * 0.5 && l > 0.0 {
            let t = (total * 0.5 - acc) / l;
            return (w[0] + (w[1] - w[0]) * t, (w[1] - w[0]) / l);
        }
        acc += l;
    }
    (pts.first().copied().unwrap_or(Pos2::ZERO), vec2(1.0, 0.0))
}

pub enum ArrowShape {
    Filled(Vec<Pos2>),
    Lines(Vec<Pos2>),
    Circle(Pos2, f32, bool),
}

/// Arrowhead at `tip`, pointing along `dir` (unit vector, toward the tip).
pub fn arrow_shape(kind: ArrowKind, tip: Pos2, dir: Vec2, width: f32) -> Option<ArrowShape> {
    let len = 9.0 + width * 2.0;
    let half = len * 0.45;
    let n = vec2(-dir.y, dir.x);
    match kind {
        ArrowKind::None => None,
        ArrowKind::Arrow => Some(ArrowShape::Filled(vec![tip, tip - dir * len + n * half, tip - dir * len - n * half])),
        ArrowKind::Open => Some(ArrowShape::Lines(vec![tip - dir * len + n * half, tip, tip - dir * len - n * half])),
        ArrowKind::Diamond => Some(ArrowShape::Filled(vec![
            tip,
            tip - dir * len * 0.6 + n * half,
            tip - dir * len * 1.2,
            tip - dir * len * 0.6 - n * half,
        ])),
        ArrowKind::Circle => Some(ArrowShape::Circle(tip - dir * len * 0.4, len * 0.4, true)),
        ArrowKind::OpenCircle => Some(ArrowShape::Circle(tip - dir * len * 0.4, len * 0.4, false)),
        ArrowKind::OpenDiamond => Some(ArrowShape::Lines(vec![
            tip,
            tip - dir * len * 0.6 + n * half,
            tip - dir * len * 1.2,
            tip - dir * len * 0.6 - n * half,
            tip,
        ])),
        ArrowKind::Bar => Some(ArrowShape::Lines(vec![tip - dir * len * 0.25 + n * half, tip - dir * len * 0.25 - n * half])),
    }
}

/// How far the line should stop before the tip so it doesn't poke through the head.
pub fn arrow_inset(kind: ArrowKind, width: f32) -> f32 {
    let len = 9.0 + width * 2.0;
    match kind {
        ArrowKind::Arrow => len * 0.8,
        ArrowKind::Diamond | ArrowKind::OpenDiamond => len * 1.1,
        ArrowKind::Circle | ArrowKind::OpenCircle => len * 0.75,
        _ => 0.0,
    }
}

/// Shorten the ends of a polyline (for arrowheads).
pub fn trim_polyline(pts: &[Pos2], start: f32, end: f32) -> Vec<Pos2> {
    let mut v = pts.to_vec();
    if v.len() >= 2 && start > 0.0 {
        let d = v[1] - v[0];
        let l = d.length();
        if l > start {
            v[0] += d / l * start;
        }
    }
    let n = v.len();
    if n >= 2 && end > 0.0 {
        let d = v[n - 2] - v[n - 1];
        let l = d.length();
        if l > end {
            v[n - 1] += d / l * end;
        }
    }
    v
}

/// A polyline moved sideways by `off` (positive = left of the travel
/// direction), with mitred corners; used for double lines.
pub fn offset_polyline(pts: &[Pos2], off: f32, closed: bool) -> Vec<Pos2> {
    let n = pts.len();
    if n < 2 {
        return pts.to_vec();
    }
    let normal = |a: Pos2, b: Pos2| {
        let d = b - a;
        let l = d.length().max(1e-6);
        vec2(d.y / l, -d.x / l)
    };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if i > 0 { Some(pts[i - 1]) } else if closed { Some(pts[n - 1]) } else { None };
        let next = if i + 1 < n { Some(pts[i + 1]) } else if closed { Some(pts[0]) } else { None };
        let p = pts[i];
        let v = match (prev, next) {
            (Some(a), Some(b)) => {
                let n1 = normal(a, p);
                let n2 = normal(p, b);
                let m = n1 + n2;
                let ml = m.length();
                if ml < 1e-3 {
                    n1 * off
                } else {
                    let m = m / ml;
                    let cos = m.dot(n1).max(0.3);
                    m * (off / cos)
                }
            }
            (Some(a), None) => normal(a, p) * off,
            (None, Some(b)) => normal(p, b) * off,
            _ => Vec2::ZERO,
        };
        out.push(p + v);
    }
    out
}

/// A connector ready to draw: its full route (arrowheads, hit-testing,
/// labels) and the visible pieces of its line.
pub struct EdgeDraw {
    pub route: Vec<Pos2>,
    pub pieces: Vec<EdgePiece>,
}

pub struct EdgePiece {
    pub pts: Vec<Pos2>,
    /// The piece begins at the route's start / ends at the route's end (arrow trimming).
    pub at_start: bool,
    pub at_end: bool,
}

/// Connectors closer than this (drawing units) to a parallel, overlapping one
/// are pulled onto it.
pub const OVERLAP_SNAP: f32 = 2.5;

/// Route every connector, then make overlapping connectors read as one line:
/// straight runs that nearly coincide with an earlier connector's run are
/// pulled onto it, and runs already drawn by a connector with the same colour,
/// width and line style are not drawn again (so dashes, transparency and
/// anti-aliasing never double up).
pub fn routed_edges(d: &Diagram) -> Vec<(Id, EdgeDraw)> {
    struct Run {
        look: ([u8; 4], i32, Dash),
        horiz: bool,
        c: f32,
        spans: Vec<(f32, f32)>,
    }
    let mut runs: Vec<Run> = Vec::new();
    let mut out = Vec::with_capacity(d.edges.len());
    for e in &d.edges {
        let Some(mut pts) = route_edge(d, e) else { continue };
        let look = (e.color, (e.width * 100.0).round() as i32, e.dash);
        let axis = |a: Pos2, b: Pos2| -> Option<bool> {
            if (a.y - b.y).abs() < 0.01 && (a.x - b.x).abs() >= 0.01 {
                Some(true)
            } else if (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() >= 0.01 {
                Some(false)
            } else {
                None
            }
        };
        let ortho = pts.len() >= 2 && pts.windows(2).all(|w| axis(w[0], w[1]).is_some() || (w[0] - w[1]).length() < 0.01);
        if !ortho {
            let pieces = vec![EdgePiece { pts: pts.clone(), at_start: true, at_end: true }];
            out.push((e.id, EdgeDraw { route: pts, pieces }));
            continue;
        }
        // 1. pull near-coincident runs onto earlier ones
        for i in 0..pts.len() - 1 {
            let (a, b) = (pts[i], pts[i + 1]);
            let Some(horiz) = axis(a, b) else { continue };
            let (c, lo, hi) = if horiz { (a.y, a.x.min(b.x), a.x.max(b.x)) } else { (a.x, a.y.min(b.y), a.y.max(b.y)) };
            let target = runs
                .iter()
                .filter(|r| r.horiz == horiz && (r.c - c).abs() > 0.01 && (r.c - c).abs() <= OVERLAP_SNAP)
                .find(|r| r.spans.iter().any(|s| s.0 < hi - 0.5 && s.1 > lo + 0.5))
                .map(|r| r.c);
            if let Some(nc) = target {
                if horiz {
                    pts[i].y = nc;
                    pts[i + 1].y = nc;
                } else {
                    pts[i].x = nc;
                    pts[i + 1].x = nc;
                }
            }
        }
        // 2. keep only what an identical earlier connector hasn't drawn yet
        let mut pieces: Vec<EdgePiece> = Vec::new();
        let mut cur: Vec<Pos2> = Vec::new();
        let mut cur_start = false;
        let last = pts.len() - 1;
        let mut mine: Vec<(bool, f32, f32, f32)> = Vec::new();
        for i in 0..last {
            let (a, b) = (pts[i], pts[i + 1]);
            let Some(horiz) = axis(a, b) else { continue };
            let (c, s0, s1) = if horiz { (a.y, a.x, b.x) } else { (a.x, a.y, b.y) };
            let (lo, hi) = (s0.min(s1), s0.max(s1));
            mine.push((horiz, c, lo, hi));
            // covered parts of [lo, hi]
            let mut cov: Vec<(f32, f32)> = runs
                .iter()
                .filter(|r| r.look == look && r.horiz == horiz && (r.c - c).abs() < 0.01)
                .flat_map(|r| r.spans.iter().copied())
                .filter(|s| s.0 < hi && s.1 > lo)
                .collect();
            cov.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut vis: Vec<(f32, f32)> = Vec::new();
            let mut x = lo;
            for (c0, c1) in cov {
                if c0 > x + 0.01 {
                    vis.push((x, c0.min(hi)));
                }
                x = x.max(c1);
            }
            if x < hi - 0.01 {
                vis.push((x, hi));
            }
            // walk in travel direction
            if s1 < s0 {
                vis = vis.into_iter().rev().map(|(p, q)| (q, p)).collect();
            }
            let at = |t: f32| if horiz { pos2(t, c) } else { pos2(c, t) };
            let mut reached_end = false;
            for (t0, t1) in vis {
                let (p0, p1) = (at(t0), at(t1));
                if cur.last().map(|l| (*l - p0).length() < 0.01).unwrap_or(false) {
                    cur.push(p1);
                } else {
                    if cur.len() >= 2 {
                        pieces.push(EdgePiece { pts: std::mem::take(&mut cur), at_start: cur_start, at_end: false });
                    }
                    cur = vec![p0, p1];
                    cur_start = i == 0 && (p0 - a).length() < 0.01;
                }
                reached_end = (p1 - b).length() < 0.01;
            }
            if !reached_end && cur.len() >= 2 {
                pieces.push(EdgePiece { pts: std::mem::take(&mut cur), at_start: cur_start, at_end: false });
            }
            if !reached_end {
                cur.clear();
            }
        }
        if cur.len() >= 2 {
            let end = (cur[cur.len() - 1] - pts[last]).length() < 0.01;
            pieces.push(EdgePiece { pts: cur, at_start: cur_start, at_end: end });
        }
        for (horiz, c, lo, hi) in mine {
            if let Some(r) = runs.iter_mut().find(|r| r.look == look && r.horiz == horiz && (r.c - c).abs() < 0.01) {
                r.spans.push((lo, hi));
            } else {
                runs.push(Run { look, horiz, c, spans: vec![(lo, hi)] });
            }
        }
        out.push((e.id, EdgeDraw { route: pts, pieces }));
    }
    out
}

/// Split a polyline into dash pieces.
pub fn dash_polyline(pts: &[Pos2], dash: Dash, width: f32) -> Vec<Vec<Pos2>> {
    let pat = dash.pattern(width);
    if pat.is_empty() {
        return vec![pts.to_vec()];
    }
    let mut k = 0usize;
    let mut out = Vec::new();
    let mut cur: Vec<Pos2> = Vec::new();
    let mut drawing = true;
    let mut left = pat[0];
    for w in pts.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut seg = (b - a).length();
        if seg < 1e-6 {
            continue;
        }
        let dir = (b - a) / seg;
        if drawing && cur.is_empty() {
            cur.push(a);
        }
        while seg > 0.0 {
            let step = left.min(seg);
            let p = a + dir * step;
            if drawing {
                cur.push(p);
            }
            seg -= step;
            left -= step;
            a = p;
            if left <= 1e-6 {
                k = (k + 1) % pat.len();
                left = pat[k];
                if drawing {
                    if cur.len() >= 2 {
                        out.push(std::mem::take(&mut cur));
                    }
                    cur.clear();
                } else {
                    cur = vec![a];
                }
                drawing = !drawing;
            }
        }
    }
    if drawing && cur.len() >= 2 {
        out.push(cur);
    }
    out
}

/// Ear-clipping triangulation of a simple polygon (handles concave shapes).
pub fn triangulate(poly: &[Pos2]) -> Vec<[usize; 3]> {
    let n = poly.len();
    let mut tris = Vec::new();
    if n < 3 {
        return tris;
    }
    let area: f32 = (0..n)
        .map(|i| {
            let a = poly[i];
            let b = poly[(i + 1) % n];
            a.x * b.y - b.x * a.y
        })
        .sum();
    let ccw = area > 0.0;
    let mut idx: Vec<usize> = (0..n).collect();
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let ia = idx[(i + m - 1) % m];
            let ib = idx[i];
            let ic = idx[(i + 1) % m];
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            let cross = (b - a).x * (c - b).y - (b - a).y * (c - b).x;
            if (cross > 0.0) != ccw || cross.abs() < 1e-7 {
                continue;
            }
            let mut contains = false;
            for &j in &idx {
                if j == ia || j == ib || j == ic {
                    continue;
                }
                if point_in_tri(poly[j], a, b, c) {
                    contains = true;
                    break;
                }
            }
            if contains {
                continue;
            }
            tris.push([ia, ib, ic]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            // degenerate: drop a collinear vertex
            let m = idx.len();
            let mut removed = false;
            for i in 0..m {
                let a = poly[idx[(i + m - 1) % m]];
                let b = poly[idx[i]];
                let c = poly[idx[(i + 1) % m]];
                let cross = (b - a).x * (c - b).y - (b - a).y * (c - b).x;
                if cross.abs() < 1e-5 {
                    idx.remove(i);
                    removed = true;
                    break;
                }
            }
            if !removed {
                // fall back to a fan
                for i in 1..idx.len() - 1 {
                    tris.push([idx[0], idx[i], idx[i + 1]]);
                }
                return tris;
            }
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

fn point_in_tri(p: Pos2, a: Pos2, b: Pos2, c: Pos2) -> bool {
    let s = |p1: Pos2, p2: Pos2, p3: Pos2| (p1.x - p3.x) * (p2.y - p3.y) - (p2.x - p3.x) * (p1.y - p3.y);
    let d1 = s(p, a, b);
    let d2 = s(p, b, c);
    let d3 = s(p, c, a);
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

pub fn union_rect(a: Rect, b: Rect) -> Rect {
    a.union(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(radius: f32) -> Node {
        let mut n = Node { shape: ShapeKind::OrgCard, x: 10.0, y: 20.0, w: 190.0, h: 76.0, ..Default::default() };
        n.style.corner_radius = radius;
        n
    }

    #[test]
    fn header_band_follows_the_rounded_corners() {
        let n = card(14.0);
        let g = shape_geom(&n);
        let band = band_poly(&g).expect("org cards have a band");
        let (top, bottom) = (n.y, n.y + 5.0);
        // never outside the band's rows, and at the very top it starts where the outline does (not at the box corner)
        assert!(band.iter().all(|p| p.y >= top - 1e-3 && p.y <= bottom + 1e-3));
        let left_at_top = band.iter().filter(|p| (p.y - top).abs() < 1e-3).map(|p| p.x).fold(f32::INFINITY, f32::min);
        assert!(left_at_top >= n.x + 13.0, "band starts at x={} on a card whose corner radius is 14", left_at_top);
        // every band point lies inside (or on) the card's outline
        for p in &band {
            let inside = g.outline.iter().any(|o| (*o - *p).length() < 1e-3) || point_in_poly(*p + vec2(0.0, 0.01), &g.outline) || point_in_poly(*p - vec2(0.0, 0.01), &g.outline);
            assert!(inside, "{:?} sticks out of the outline", p);
        }
        // square blocks: the band is the plain strip
        let sq = band_poly(&shape_geom(&card(0.0))).unwrap();
        assert!(sq.iter().any(|p| (p.x - n.x).abs() < 1e-3 && (p.y - n.y).abs() < 1e-3));
    }

    #[test]
    fn halo_goes_round_the_block_at_the_asked_distance() {
        let d = 4.0;
        for shape in [ShapeKind::Rounded, ShapeKind::Rect, ShapeKind::Diamond, ShapeKind::Hexagon, ShapeKind::Terminal, ShapeKind::Ellipse] {
            let n = Node { shape, x: 0.0, y: 0.0, w: 120.0, h: 60.0, ..Default::default() };
            let halo = halo_outline(&n, d);
            let inner = hit_outline(&n);
            assert!(halo.len() >= 4);
            // every halo point is outside the block and at least about d away from its outline (a sharp corner is mitred, so farther)
            for p in &halo {
                assert!(!point_in_poly(*p, &inner), "{:?}: {:?} is inside", shape, p);
                let dist = dist_to_polyline(*p, &[inner.clone(), vec![inner[0]]].concat());
                assert!(dist >= d - 0.6 && dist <= d / 0.3 + 0.1, "{:?}: {:?} is {} away", shape, p, dist);
            }
        }
    }
}
