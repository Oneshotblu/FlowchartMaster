//! SVG export (editable: the native project data is embedded so it can be
//! re-imported losslessly) and PNG/JPG export (SVG rasterised with resvg).

use crate::content::{layout_node, Labels, Measure};
use crate::geometry::*;
use crate::model::*;
use crate::util::{hex, xml_escape};
use base64::Engine;
use eframe::egui::{pos2, Pos2, Rect};
use std::collections::HashSet;
use std::fmt::Write;

pub struct ExportCtx<'a> {
    pub project: &'a Project,
    pub measure: &'a dyn Measure,
    pub labels: &'a Labels,
}

pub const DATA_TAG: &str = "organigram-data";

pub fn css_font(family: &str) -> String {
    match family {
        "Sans" => "'Segoe UI', Arial, Helvetica, sans-serif".into(),
        "Serif" => "'Times New Roman', Times, serif".into(),
        "Mono" => "Consolas, 'Courier New', monospace".into(),
        f => format!("'{}', Arial, sans-serif", f),
    }
}

pub fn dash_array(d: Dash, w: f32) -> Option<String> {
    let p = d.pattern(w);
    if p.is_empty() {
        None
    } else {
        Some(p.iter().map(|v| format!("{:.1}", v)).collect::<Vec<_>>().join(" "))
    }
}

/// One stroked path in any line style (a double line becomes two thin paths).
fn styled_path(out: &mut String, pts: &[Pos2], closed: bool, col: &str, opacity: f32, w: f32, dash: Dash) {
    if dash == Dash::Double {
        let thin = (w * 0.45).max(0.5);
        let gap = (w * 0.9).max(1.2);
        for off in [gap, -gap] {
            let v = crate::geometry::offset_polyline(pts, off, closed);
            let _ = write!(
                out,
                "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"{:.3}\" stroke-width=\"{:.2}\" stroke-linejoin=\"miter\"/>",
                path_d(&v, closed),
                col,
                opacity,
                thin
            );
        }
        return;
    }
    let da = dash_array(dash, w).map(|d| format!(" stroke-dasharray=\"{}\"", d)).unwrap_or_default();
    let _ = write!(
        out,
        "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"{:.3}\" stroke-width=\"{:.2}\" stroke-linejoin=\"{}\"{}/>",
        path_d(pts, closed),
        col,
        opacity,
        w,
        // closed outlines keep their corners sharp (squared themes); open lines are rounded
        if closed { "miter" } else { "round" },
        da
    );
}

/// Bounds of what will be exported (nodes + connector routes), with a margin.
pub fn export_bounds(d: &Diagram, only: Option<&HashSet<Id>>) -> Rect {
    let mut r: Option<Rect> = None;
    let incl = |id: Id| only.map(|s| s.contains(&id)).unwrap_or(true);
    for n in d.nodes.iter().filter(|n| incl(n.id)) {
        let nr = node_rect(n);
        r = Some(r.map(|x| x.union(nr)).unwrap_or(nr));
    }
    for e in d.edges.iter().filter(|e| incl(e.from) && incl(e.to)) {
        if let Some(pts) = route_edge(d, e) {
            for p in pts {
                let pr = Rect::from_min_max(p, p);
                r = Some(r.map(|x| x.union(pr)).unwrap_or(pr));
            }
        }
    }
    r.unwrap_or(Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 300.0))).expand(24.0)
}

fn path_d(pts: &[Pos2], closed: bool) -> String {
    let mut s = String::new();
    for (i, p) in pts.iter().enumerate() {
        let _ = write!(s, "{}{:.2},{:.2} ", if i == 0 { "M" } else { "L" }, p.x, p.y);
    }
    if closed {
        s.push('Z');
    }
    s
}

pub fn image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else {
        "image/png"
    }
}

/// Project containing only `d` and the pictures it uses (for embedding).
pub fn single_diagram_project(p: &Project, d: &Diagram) -> Project {
    let mut q = Project { meta: p.meta.clone(), diagrams: vec![d.clone()], ..Default::default() };
    for n in &d.nodes {
        for id in [n.photo.clone(), n.icon.as_ref().and_then(|i| i.strip_prefix("img:").map(|s| s.to_string()))].into_iter().flatten() {
            if let Some(v) = p.images.get(&id) {
                q.images.insert(id, v.clone());
            }
        }
    }
    q
}

pub struct SvgOpts<'a> {
    pub background: bool,
    pub embed_data: bool,
    pub only: Option<&'a HashSet<Id>>,
    /// Override the viewBox (used for print tiles).
    pub view: Option<Rect>,
}

pub fn node_svg(out: &mut String, n: &Node, cx: &ExportCtx, clip_id: &mut usize) {
    let st = &n.style;
    let g = shape_geom(n);
    let op = st.opacity;
    let _ = write!(out, "<g id=\"node-{}\">", n.id);
    if g.outline.len() >= 3 {
        let d = path_d(&g.outline, true);
        if st.shadow {
            let _ = write!(out, "<path d=\"{}\" fill=\"#000\" fill-opacity=\"{:.2}\" transform=\"translate(3,4)\"/>", d, 0.2 * op);
        }
        let _ = write!(out, "<path d=\"{}\" fill=\"{}\" fill-opacity=\"{:.3}\" stroke=\"none\"/>", d, hex(st.fill), st.fill[3] as f32 / 255.0 * op);
    }
    if let Some(bp) = band_poly(&g) {
        // the block's own outline cut at the band's lower edge: it follows the rounded corners
        let col = if n.shape == ShapeKind::OrgCard { st.border } else { crate::util::darker(st.fill, 0.12) };
        let _ = write!(out, "<path d=\"{}\" fill=\"{}\" fill-opacity=\"{:.3}\"/>", path_d(&bp, true), hex(col), op);
    }
    if st.border_width > 0.0 && g.outline.len() >= 2 {
        styled_path(out, &g.outline, true, &hex(st.border), op, st.border_width, st.border_dash);
        for dl in &g.deco {
            let _ = write!(out, "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\"/>", path_d(dl, false), hex(st.border), st.border_width);
        }
    }
    let content = layout_node(n, cx.measure, cx.labels);
    if let Some(pr) = content.photo {
        let c = pr.center();
        let r = pr.width() * 0.5;
        if let Some(bytes) = n.photo.as_ref().and_then(|p| cx.project.image_bytes(p)) {
            *clip_id += 1;
            let _ = write!(
                out,
                "<clipPath id=\"clip{}\"><circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\"/></clipPath><image x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" preserveAspectRatio=\"xMidYMid slice\" clip-path=\"url(#clip{})\" href=\"data:{};base64,{}\"/>",
                clip_id,
                c.x,
                c.y,
                r,
                pr.left(),
                pr.top(),
                pr.width(),
                pr.height(),
                clip_id,
                image_mime(&bytes),
                base64::engine::general_purpose::STANDARD.encode(&bytes)
            );
        }
        let _ = write!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\"/>", c.x, c.y, r, hex(st.border));
    }
    if let (Some(ir), Some(icon)) = (content.icon, &n.icon) {
        if let Some(img) = icon.strip_prefix("img:") {
            if let Some(bytes) = cx.project.image_bytes(img) {
                let _ = write!(
                    out,
                    "<image x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" href=\"data:{};base64,{}\"/>",
                    ir.left(),
                    ir.top(),
                    ir.width(),
                    ir.height(),
                    image_mime(&bytes),
                    base64::engine::general_purpose::STANDARD.encode(&bytes)
                );
            }
        } else {
            icon_svg(out, icon, ir, st.text_color);
        }
    }
    for l in &content.lines {
        // placed from the alignment anchor with text-anchor: the viewer's own font width decides the rest
        let anchor = match l.align {
            HAlign::Left => "start",
            HAlign::Center => "middle",
            HAlign::Right => "end",
        };
        let _ = write!(
            out,
            "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"{}\" font-size=\"{:.2}\" font-weight=\"{}\" font-style=\"{}\" text-anchor=\"{}\" fill=\"{}\" fill-opacity=\"{:.3}\" xml:space=\"preserve\">{}</text>",
            l.anchor_x,
            l.pos.y + l.size * 0.8,
            xml_escape(&css_font(&l.family)).replace("&apos;", "'"),
            l.size,
            if l.bold { "bold" } else { "normal" },
            if l.italic { "italic" } else { "normal" },
            anchor,
            hex(l.color),
            op,
            xml_escape(&l.text)
        );
    }
    out.push_str("</g>\n");
}

pub fn icon_svg(out: &mut String, name: &str, r: Rect, color: Rgba) {
    let sw = (r.width() * 0.08).max(1.0);
    let map = |p: [f32; 2]| pos2(r.left() + p[0] * r.width(), r.top() + p[1] * r.height());
    for prim in crate::icons::icon(name) {
        match prim {
            crate::icons::Prim::Circle(x, y, rad, filled) => {
                let c = map([x, y]);
                if filled {
                    let _ = write!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"{}\"/>", c.x, c.y, rad * r.width(), hex(color));
                } else {
                    let _ = write!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\"/>", c.x, c.y, rad * r.width(), hex(color), sw);
                }
            }
            crate::icons::Prim::Poly(pts, closed, filled) => {
                let v: Vec<Pos2> = pts.iter().map(|p| map(*p)).collect();
                if filled {
                    let _ = write!(out, "<path d=\"{}\" fill=\"{}\"/>", path_d(&v, true), hex(color));
                } else {
                    let _ = write!(out, "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>", path_d(&v, closed), hex(color), sw);
                }
            }
        }
    }
}

pub fn edge_svg(out: &mut String, d: &Diagram, e: &Edge, ed: &EdgeDraw, heads: &mut HashSet<(i32, i32, i32, i32, u8, [u8; 4])>) {
    let pts = &ed.route;
    let n = pts.len();
    let col = hex(e.color);
    let _ = write!(out, "<g id=\"edge-{}\">", e.id);
    for piece in &ed.pieces {
        let s = if piece.at_start { arrow_inset(e.start_arrow, e.width) * 0.9 } else { 0.0 };
        let t = if piece.at_end { arrow_inset(e.end_arrow, e.width) * 0.9 } else { 0.0 };
        styled_path(out, &trim_polyline(&piece.pts, s, t), false, &col, 1.0, e.width, e.dash);
    }
    if n >= 2 {
        for (kind, tip, prev) in [(e.end_arrow, pts[n - 1], pts[n - 2]), (e.start_arrow, pts[0], pts[1])] {
            let dir = (tip - prev).normalized();
            let key = ((tip.x * 4.0) as i32, (tip.y * 4.0) as i32, (dir.x * 100.0) as i32, (dir.y * 100.0) as i32, kind as u8, e.color);
            if kind != ArrowKind::None && !heads.insert(key) {
                continue;
            }
            if let Some(a) = arrow_shape(kind, tip, dir, e.width) {
                match a {
                    ArrowShape::Filled(v) => {
                        let _ = write!(out, "<path d=\"{}\" fill=\"{}\"/>", path_d(&v, true), col);
                    }
                    ArrowShape::Lines(v) => {
                        let closed = v.len() > 3 && (v[0] - v[v.len() - 1]).length() < 0.01;
                        let fill = if closed { hex(d.background) } else { "none".to_string() };
                        let _ = write!(out, "<path d=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.2}\"/>", path_d(&v, false), fill, col, e.width);
                    }
                    ArrowShape::Circle(c, r, filled) => {
                        let fill = if filled { col.clone() } else { hex(d.background) };
                        let _ = write!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.2}\"/>", c.x, c.y, r, fill, col, if filled { 0.0 } else { e.width });
                    }
                }
            }
        }
    }
    if !e.label.is_empty() {
        let (mid, _) = polyline_mid(&pts);
        let w = crate::content::approx_text_width(&e.label, 11.0, false);
        let _ = write!(
            out,
            "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"15\" fill=\"{}\"/><text x=\"{:.2}\" y=\"{:.2}\" font-family=\"Segoe UI, Arial, sans-serif\" font-size=\"11\" fill=\"{}\" text-anchor=\"middle\">{}</text>",
            mid.x - w * 0.5 - 3.0,
            mid.y - 7.5,
            w + 6.0,
            hex(d.background),
            mid.x,
            mid.y + 4.0,
            col,
            xml_escape(&e.label)
        );
    }
    out.push_str("</g>\n");
}

pub fn to_svg(d: &Diagram, cx: &ExportCtx, o: &SvgOpts) -> String {
    let b = o.view.unwrap_or_else(|| export_bounds(d, o.only));
    let incl = |id: Id| o.only.map(|s| s.contains(&id)).unwrap_or(true);
    let mut s = String::new();
    let _ = write!(
        s,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{:.0}\" height=\"{:.0}\" viewBox=\"{:.2} {:.2} {:.2} {:.2}\">\n",
        b.width(),
        b.height(),
        b.left(),
        b.top(),
        b.width(),
        b.height()
    );
    let _ = writeln!(s, "<title>{}</title>", xml_escape(&d.name));
    if o.embed_data {
        let mut dd = d.clone();
        if let Some(only) = o.only {
            dd.nodes.retain(|n| only.contains(&n.id));
            dd.edges.retain(|e| only.contains(&e.from) && only.contains(&e.to));
        }
        let p = single_diagram_project(cx.project, &dd);
        let data = base64::engine::general_purpose::STANDARD.encode(p.to_json());
        let _ = writeln!(s, "<metadata id=\"{}\">{}</metadata>", DATA_TAG, data);
    }
    if o.background {
        let _ = writeln!(s, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\"/>", b.left(), b.top(), b.width(), b.height(), hex(d.background));
    }
    let mut clip = 0usize;
    for n in d.nodes.iter().filter(|n| n.shape.is_container() && incl(n.id)) {
        node_svg(&mut s, n, cx, &mut clip);
    }
    let mut heads = HashSet::new();
    let routed = if o.only.is_some() {
        let mut part = d.clone();
        part.edges.retain(|e| incl(e.from) && incl(e.to));
        routed_edges(&part)
    } else {
        routed_edges(d)
    };
    for (id, ed) in routed {
        if let Some(e) = d.edge(id).filter(|e| incl(e.from) && incl(e.to)) {
            edge_svg(&mut s, d, e, &ed, &mut heads);
        }
    }
    for n in d.nodes.iter().filter(|n| !n.shape.is_container() && incl(n.id)) {
        node_svg(&mut s, n, cx, &mut clip);
    }
    s.push_str("</svg>\n");
    s
}

static FONTDB: std::sync::OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> = std::sync::OnceLock::new();

pub fn fontdb() -> std::sync::Arc<resvg::usvg::fontdb::Database> {
    FONTDB
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_system_fonts();
            db.set_sans_serif_family("Segoe UI");
            std::sync::Arc::new(db)
        })
        .clone()
}

/// Rasterise SVG text to RGBA pixels at `scale` (1.0 = 96 DPI).
pub fn rasterize(svg: &str, scale: f32) -> Result<image::RgbaImage, String> {
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb = fontdb();
    let tree = resvg::usvg::Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
    let size = tree.size();
    let (w, h) = ((size.width() * scale).ceil().max(1.0) as u32, (size.height() * scale).ceil().max(1.0) as u32);
    if (w as u64) * (h as u64) > 400_000_000 {
        return Err("image too large: lower the resolution".into());
    }
    let mut pix = resvg::tiny_skia::Pixmap::new(w, h).ok_or("cannot allocate image")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
    // tiny-skia stores premultiplied alpha
    let mut img = image::RgbaImage::new(w, h);
    for (o, p) in img.pixels_mut().zip(pix.pixels()) {
        let c = p.demultiply();
        *o = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Ok(img)
}

pub fn export_png(d: &Diagram, cx: &ExportCtx, path: &std::path::Path, dpi: f32, transparent: bool, only: Option<&HashSet<Id>>) -> Result<(), String> {
    let svg = to_svg(d, cx, &SvgOpts { background: !transparent, embed_data: false, only, view: None });
    let img = rasterize(&svg, dpi / 96.0)?;
    img.save_with_format(path, image::ImageFormat::Png).map_err(|e| e.to_string())
}

pub fn export_jpg(d: &Diagram, cx: &ExportCtx, path: &std::path::Path, dpi: f32, only: Option<&HashSet<Id>>) -> Result<(), String> {
    let svg = to_svg(d, cx, &SvgOpts { background: true, embed_data: false, only, view: None });
    let img = rasterize(&svg, dpi / 96.0)?;
    let rgb = crate::ocr::flatten(&image::DynamicImage::ImageRgba8(img));
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 92);
    enc.encode_image(&rgb).map_err(|e| e.to_string())
}

/// Read back the embedded project of an SVG written by ORGANIGRAM.
pub fn embedded_project(svg: &str) -> Option<Project> {
    let start = svg.find(&format!("<metadata id=\"{}\">", DATA_TAG))?;
    let rest = &svg[start..];
    let open_end = rest.find('>')? + 1;
    let close = rest.find("</metadata>")?;
    let b64 = rest[open_end..close].trim();
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    Project::from_json(&String::from_utf8(bytes).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{ApproxMeasure, Labels};

    /// A few blocks of every kind that has a header band or corners.
    fn sample() -> Diagram {
        let mut d = Diagram::new("sheet", DiagramKind::OrgChart);
        let org = |t: &str, n: &str, st: PositionStatus| OrgData { title: t.into(), name: n.into(), department: "Dept".into(), status: st, ..Default::default() };
        let a = d.add_node(Node { shape: ShapeKind::OrgCard, x: 20.0, y: 40.0, w: 190.0, h: 76.0, icon: Some("person".into()), org: Some(org("Chief Executive", "Ann Lee", PositionStatus::Occupied)), ..Default::default() });
        let b = d.add_node(Node { shape: ShapeKind::OrgCard, x: 250.0, y: 40.0, w: 190.0, h: 76.0, org: Some(org("Open position", "", PositionStatus::Vacant)), ..Default::default() });
        let c = d.add_node(Node { shape: ShapeKind::Rounded, x: 20.0, y: 170.0, w: 150.0, h: 60.0, text: "Rounded step".into(), ..Default::default() });
        let e = d.add_node(Node { shape: ShapeKind::Rect, x: 210.0, y: 170.0, w: 120.0, h: 60.0, text: "Square".into(), ..Default::default() });
        d.add_node(Node { shape: ShapeKind::Container, x: 0.0, y: 150.0, w: 360.0, h: 110.0, text: "Group".into(), ..Default::default() });
        d.add_edge(Edge { from: a, to: c, kind: EdgeKind::Hierarchy, ..Default::default() });
        d.add_edge(Edge { from: b, to: e, kind: EdgeKind::Hierarchy, ..Default::default() });
        d
    }

    /// Development aid, not a check: writes one picture per theme (300 %) and
    /// a project file per theme to `shots/`, to look at the corners and bands.
    /// Run with `cargo test render_theme_sheets -- --ignored`.
    #[test]
    #[ignore]
    fn render_theme_sheets() {
        let labels = Labels { vacant: "VACANT".into(), temporary: "interim".into() };
        let m = ApproxMeasure;
        let _ = std::fs::create_dir_all("shots");
        for key in ["original", "corporate", "minimal", "modern", "industrial", "technical", "monochrome", "departments", "dark"] {
            let mut d = sample();
            // the look a picture import would give: radius 8, mid-blue
            for n in d.nodes.iter_mut() {
                n.style.corner_radius = 8.0;
                n.style.fill = [60, 120, 190, 255];
                n.style.text_color = [255, 255, 255, 255];
            }
            crate::theme::apply_theme_by_person(&mut d, "corporate");
            crate::theme::apply_theme_by_person(&mut d, key);
            let mut p = Project { diagrams: vec![d.clone()], ..Default::default() };
            p.meta.name = key.into();
            p.save(std::path::Path::new(&format!("shots/R_{key}.orgm"))).unwrap();
            // a smaller one for the canvas picture at 300 % (two blocks fit the window)
            let mut small = d.clone();
            small.nodes.retain(|n| matches!(n.shape, ShapeKind::OrgCard | ShapeKind::Rounded) && n.x < 200.0);
            small.edges.clear();
            let ids: Vec<Id> = small.nodes.iter().map(|n| n.id).collect();
            if let (Some(a), Some(b)) = (small.node_mut(ids[0]), ids.get(1).copied()) {
                a.x = 0.0;
                a.y = 0.0;
                let _ = b;
            }
            if let Some(n) = small.node_mut(ids[1]) {
                n.x = 20.0;
                n.y = 100.0;
            }
            let ps = Project { diagrams: vec![small], ..Default::default() };
            ps.save(std::path::Path::new(&format!("shots/R_c_{key}.orgm"))).unwrap();
            let cx = ExportCtx { project: &p, measure: &m, labels: &labels };
            export_png(&d, &cx, std::path::Path::new(&format!("shots/R_{key}.png")), 288.0, false, None).unwrap();
            let svg = to_svg(&d, &cx, &SvgOpts { background: true, embed_data: false, only: None, view: None });
            std::fs::write(format!("shots/R_{key}.svg"), svg).unwrap();
        }
    }
}
