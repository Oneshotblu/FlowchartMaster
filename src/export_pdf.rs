//! Vector PDF writer: print-ready output with page sizes (A4..A1, custom),
//! orientation, margins, fit-to-page or multi-page tiling at a fixed scale.
//! The native project is embedded so the PDF can be re-imported losslessly.

use crate::content::{approx_text_width, layout_node};
use crate::export_svg::{export_bounds, single_diagram_project, ExportCtx};
use crate::geometry::*;
use crate::model::*;
use base64::Engine;
use eframe::egui::{pos2, Pos2, Rect};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

#[derive(Clone, Debug)]
pub struct PdfOpts {
    /// Page size in millimetres (portrait orientation).
    pub page_mm: (f32, f32),
    pub landscape: bool,
    pub fit: bool,
    /// Scale in percent when tiling (100 = 96 units per inch).
    pub scale: f32,
    pub margin_mm: f32,
}

impl Default for PdfOpts {
    fn default() -> Self {
        PdfOpts { page_mm: (210.0, 297.0), landscape: true, fit: true, scale: 100.0, margin_mm: 10.0 }
    }
}

pub const PAGE_SIZES: [(&str, f32, f32); 6] =
    [("A4", 210.0, 297.0), ("A3", 297.0, 420.0), ("A2", 420.0, 594.0), ("A1", 594.0, 841.0), ("A0", 841.0, 1189.0), ("Letter", 215.9, 279.4)];

pub const DATA_BEGIN: &str = "ORGANIGRAM-JSON-BEGIN";
pub const DATA_END: &str = "ORGANIGRAM-JSON-END";

fn mm(v: f32) -> f32 {
    v * 72.0 / 25.4
}

fn cp1252(c: char) -> u8 {
    let u = c as u32;
    if (0x20..0x7F).contains(&u) || (0xA0..=0xFF).contains(&u) {
        return u as u8;
    }
    match c {
        '€' => 0x80,
        '‚' => 0x82,
        '„' => 0x84,
        '…' => 0x85,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '™' => 0x99,
        'Œ' => 0x8C,
        'œ' => 0x9C,
        'Š' => 0x8A,
        'š' => 0x9A,
        'Ž' => 0x8E,
        'ž' => 0x9E,
        _ => b'?',
    }
}

fn pdf_string(s: &str) -> String {
    let mut o = String::from("(");
    for c in s.chars() {
        let b = cp1252(c);
        match b {
            b'(' | b')' | b'\\' => {
                o.push('\\');
                o.push(b as char);
            }
            0x20..=0x7E => o.push(b as char),
            _ => {
                let _ = write!(o, "\\{:03o}", b);
            }
        }
    }
    o.push(')');
    o
}

fn rgb(c: Rgba) -> String {
    format!("{:.3} {:.3} {:.3}", c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0)
}

struct Builder<'a> {
    cx: &'a ExportCtx<'a>,
    ops: String,
    alphas: BTreeMap<u32, ()>,
    images: BTreeMap<String, ()>,
}

fn font_name(family: &str, bold: bool, italic: bool) -> &'static str {
    let base = match family {
        "Serif" | "Times New Roman" | "Georgia" | "Cambria" => 4,
        "Mono" | "Consolas" | "Courier New" => 8,
        _ => 0,
    };
    let v = base + (bold as usize) + 2 * (italic as usize);
    ["/F1", "/F2", "/F3", "/F4", "/F5", "/F6", "/F7", "/F8", "/F9", "/F10", "/F11", "/F12"][v]
}

const FONT_BASES: [&str; 12] = [
    "Helvetica",
    "Helvetica-Bold",
    "Helvetica-Oblique",
    "Helvetica-BoldOblique",
    "Times-Roman",
    "Times-Bold",
    "Times-Italic",
    "Times-BoldItalic",
    "Courier",
    "Courier-Bold",
    "Courier-Oblique",
    "Courier-BoldOblique",
];

impl<'a> Builder<'a> {
    fn alpha(&mut self, a: f32) {
        let k = (a.clamp(0.0, 1.0) * 100.0).round() as u32;
        if k >= 100 {
            self.ops.push_str("/GS100 gs\n");
        } else {
            let _ = writeln!(self.ops, "/GS{} gs", k);
        }
        self.alphas.insert(k, ());
    }
    fn path(&mut self, pts: &[Pos2], closed: bool) {
        for (i, p) in pts.iter().enumerate() {
            let _ = write!(self.ops, "{:.2} {:.2} {} ", p.x, p.y, if i == 0 { "m" } else { "l" });
        }
        if closed {
            self.ops.push_str("h ");
        }
    }
    fn dash(&mut self, d: Dash, w: f32) {
        let p = d.pattern(w);
        let list: Vec<String> = p.iter().map(|v| format!("{:.1}", v)).collect();
        let _ = writeln!(self.ops, "[{}] 0 d", list.join(" "));
    }
    fn circle(&mut self, c: Pos2, r: f32) {
        let pts: Vec<Pos2> = (0..32)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 32.0;
                pos2(c.x + r * a.cos(), c.y + r * a.sin())
            })
            .collect();
        self.path(&pts, true);
    }
    fn icon(&mut self, name: &str, r: Rect, color: Rgba) {
        let sw = (r.width() * 0.08).max(1.0);
        let map = |p: [f32; 2]| pos2(r.left() + p[0] * r.width(), r.top() + p[1] * r.height());
        let _ = writeln!(self.ops, "{} rg {} RG {:.2} w [] 0 d", rgb(color), rgb(color), sw);
        for prim in crate::icons::icon(name) {
            match prim {
                crate::icons::Prim::Circle(x, y, rad, filled) => {
                    self.circle(map([x, y]), rad * r.width());
                    self.ops.push_str(if filled { "f\n" } else { "S\n" });
                }
                crate::icons::Prim::Poly(pts, closed, filled) => {
                    let v: Vec<Pos2> = pts.iter().map(|p| map(*p)).collect();
                    self.path(&v, closed || filled);
                    self.ops.push_str(if filled { "f\n" } else { "S\n" });
                }
            }
        }
    }
    fn image(&mut self, id: &str, target: Rect, clip_circle: Option<(Pos2, f32)>, iw: f32, ih: f32) {
        self.images.insert(id.to_string(), ());
        self.ops.push_str("q\n");
        let mut r = target;
        if let Some((c, rad)) = clip_circle {
            self.circle(c, rad);
            self.ops.push_str("W n\n");
            // cover ("slice") the circle while keeping the aspect ratio
            let k = (target.width() / iw).max(target.height() / ih);
            r = Rect::from_center_size(target.center(), eframe::egui::vec2(iw * k, ih * k));
        }
        let _ = writeln!(self.ops, "{:.2} 0 0 {:.2} {:.2} {:.2} cm /{} Do", r.width(), -r.height(), r.left(), r.bottom(), img_name(id));
        self.ops.push_str("Q\n");
    }
    fn node(&mut self, n: &Node) {
        let st = &n.style;
        let g = shape_geom(n);
        let op = st.opacity;
        if g.outline.len() >= 3 {
            if st.shadow {
                self.alpha(0.2 * op);
                let sh: Vec<Pos2> = g.outline.iter().map(|p| pos2(p.x + 3.0, p.y + 4.0)).collect();
                self.ops.push_str("0 0 0 rg ");
                self.path(&sh, true);
                self.ops.push_str("f\n");
            }
            self.alpha(st.fill[3] as f32 / 255.0 * op);
            let _ = write!(self.ops, "{} rg ", rgb(st.fill));
            self.path(&g.outline, true);
            self.ops.push_str("f\n");
        }
        self.alpha(op);
        if let Some(bp) = band_poly(&g) {
            // the block's own outline cut at the band's lower edge: it follows the rounded corners
            let col = if n.shape == ShapeKind::OrgCard { st.border } else { crate::util::darker(st.fill, 0.12) };
            let _ = write!(self.ops, "{} rg ", rgb(col));
            self.path(&bp, true);
            self.ops.push_str("f\n");
        }
        if st.border_width > 0.0 && g.outline.len() >= 2 {
            // miter joins: the corners of squared blocks stay sharp
            let _ = writeln!(self.ops, "{} RG {:.2} w 0 j", rgb(st.border), st.border_width);
            let outline = g.outline.clone();
            self.styled(&outline, true, st.border_width, st.border_dash);
            for dl in &g.deco {
                self.path(dl, false);
                self.ops.push_str("S\n");
            }
            self.ops.push_str("1 j\n");
        }
        let content = layout_node(n, self.cx.measure, self.cx.labels);
        if let Some(pr) = content.photo {
            if let Some(pid) = &n.photo {
                if let Some((iw, ih)) = self.cx.project.image_bytes(pid).and_then(|b| image::load_from_memory(&b).ok()).map(|i| (i.width() as f32, i.height() as f32)) {
                    self.image(pid, pr, Some((pr.center(), pr.width() * 0.5)), iw, ih);
                }
            }
            let _ = writeln!(self.ops, "{} RG 1.5 w", rgb(st.border));
            self.circle(pr.center(), pr.width() * 0.5);
            self.ops.push_str("S\n");
        }
        if let (Some(ir), Some(icon)) = (content.icon, &n.icon) {
            if let Some(img) = icon.strip_prefix("img:") {
                if let Some((iw, ih)) = self.cx.project.image_bytes(img).and_then(|b| image::load_from_memory(&b).ok()).map(|i| (i.width() as f32, i.height() as f32)) {
                    self.image(img, ir, None, iw, ih);
                }
            } else {
                self.icon(icon, ir, st.text_color);
            }
        }
        for l in &content.lines {
            let pw = approx_text_width(&l.text, l.size, l.bold).max(0.1);
            // keep the layout's width: centre/right alignment recomputed with PDF font metrics
            let tz = (l.width / pw * 100.0).clamp(60.0, 100.0);
            let real_w = pw * tz / 100.0;
            // placed from the alignment anchor with the width the PDF font really gives
            let x = match l.align {
                HAlign::Left => l.anchor_x,
                HAlign::Center => l.anchor_x - real_w * 0.5,
                HAlign::Right => l.anchor_x - real_w,
            };
            let _ = writeln!(
                self.ops,
                "BT {} {:.2} Tf {:.1} Tz {} rg 1 0 0 -1 {:.2} {:.2} Tm {} Tj ET",
                font_name(&l.family, l.bold, l.italic),
                l.size,
                tz,
                rgb(l.color),
                x,
                l.pos.y + l.size * 0.8,
                pdf_string(&l.text)
            );
        }
        self.alpha(1.0);
    }
    /// Stroke a path in any line style (a double line is two thin paths).
    fn styled(&mut self, pts: &[Pos2], closed: bool, w: f32, dash: Dash) {
        if dash == Dash::Double {
            let gap = (w * 0.9).max(1.2);
            let _ = writeln!(self.ops, "{:.2} w 0 j", (w * 0.45).max(0.5));
            for off in [gap, -gap] {
                let v = offset_polyline(pts, off, closed);
                self.path(&v, closed);
                self.ops.push_str("S\n");
            }
            let _ = writeln!(self.ops, "{:.2} w 1 j", w);
            return;
        }
        self.dash(dash, w);
        self.path(pts, closed);
        self.ops.push_str("S\n[] 0 d\n");
    }
    fn edge(&mut self, d: &Diagram, e: &Edge, ed: &EdgeDraw, heads: &mut std::collections::HashSet<(i32, i32, i32, i32, u8, [u8; 4])>) {
        let pts = ed.route.clone();
        let n = pts.len();
        let _ = writeln!(self.ops, "{} RG {} rg {:.2} w 1 j", rgb(e.color), rgb(e.color), e.width);
        for piece in &ed.pieces {
            let s = if piece.at_start { arrow_inset(e.start_arrow, e.width) * 0.9 } else { 0.0 };
            let t = if piece.at_end { arrow_inset(e.end_arrow, e.width) * 0.9 } else { 0.0 };
            self.styled(&trim_polyline(&piece.pts, s, t), false, e.width, e.dash);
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
                            self.path(&v, true);
                            self.ops.push_str("f\n");
                        }
                        ArrowShape::Lines(v) => {
                            let closed = v.len() > 3 && (v[0] - v[v.len() - 1]).length() < 0.01;
                            if closed {
                                let _ = writeln!(self.ops, "{} rg", rgb(d.background));
                                self.path(&v, true);
                                self.ops.push_str("B\n");
                                let _ = writeln!(self.ops, "{} rg", rgb(e.color));
                            } else {
                                self.path(&v, false);
                                self.ops.push_str("S\n");
                            }
                        }
                        ArrowShape::Circle(c, r, filled) => {
                            if filled {
                                self.circle(c, r);
                                self.ops.push_str("f\n");
                            } else {
                                let _ = writeln!(self.ops, "{} rg", rgb(d.background));
                                self.circle(c, r);
                                self.ops.push_str("B\n");
                                let _ = writeln!(self.ops, "{} rg", rgb(e.color));
                            }
                        }
                    }
                }
            }
        }
        if !e.label.is_empty() {
            let (mid, _) = polyline_mid(&pts);
            let w = approx_text_width(&e.label, 10.0, false);
            let _ = writeln!(self.ops, "{} rg {:.2} {:.2} {:.2} 14 re f", rgb(d.background), mid.x - w * 0.5 - 3.0, mid.y - 7.0, w + 6.0);
            let _ = writeln!(self.ops, "BT /F1 10 Tf {} rg 1 0 0 -1 {:.2} {:.2} Tm {} Tj ET", rgb(e.color), mid.x - w * 0.5, mid.y + 3.5, pdf_string(&e.label));
        }
    }
}

fn img_name(id: &str) -> String {
    format!("Im_{}", id.replace(|c: char| !c.is_ascii_alphanumeric(), "_"))
}

fn flate(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

/// Draw operations of a diagram in its own coordinates.
fn diagram_ops(b: &mut Builder, d: &Diagram) {
    for n in d.nodes.iter().filter(|n| n.shape.is_container()) {
        b.node(n);
    }
    let mut heads = std::collections::HashSet::new();
    for (id, ed) in routed_edges(d) {
        if let Some(e) = d.edge(id) {
            b.edge(d, e, &ed, &mut heads);
        }
    }
    for n in d.nodes.iter().filter(|n| !n.shape.is_container()) {
        b.node(n);
    }
}

/// Write a PDF with one or more diagrams. Returns the number of pages.
pub fn export_pdf(diagrams: &[&Diagram], cx: &ExportCtx, o: &PdfOpts, path: &std::path::Path) -> Result<usize, String> {
    let (mut pw, mut ph) = (mm(o.page_mm.0), mm(o.page_mm.1));
    if o.landscape != (pw > ph) {
        std::mem::swap(&mut pw, &mut ph);
    }
    let m = mm(o.margin_mm);
    let (aw, ah) = ((pw - 2.0 * m).max(10.0), (ph - 2.0 * m).max(10.0));
    let mut b = Builder { cx, ops: String::new(), alphas: BTreeMap::new(), images: BTreeMap::new() };
    b.alphas.insert(100, ());
    let mut pages: Vec<String> = Vec::new();
    for d in diagrams {
        b.ops.clear();
        diagram_ops(&mut b, d);
        let body = b.ops.clone();
        let bb = export_bounds(d, None);
        let bg = format!("{} rg 0 0 {:.2} {:.2} re f\n", rgb(d.background), pw, ph);
        if o.fit {
            let ppu = (aw / bb.width()).min(ah / bb.height());
            let offx = (aw - bb.width() * ppu) * 0.5;
            let offy = (ah - bb.height() * ppu) * 0.5;
            let tx = m + offx - bb.left() * ppu;
            let ty = ph - m - offy + bb.top() * ppu;
            pages.push(format!("{}q\n{:.4} 0 0 {:.4} {:.3} {:.3} cm\n{}Q\n", bg, ppu, -ppu, tx, ty, body));
        } else {
            let ppu = 0.75 * o.scale.max(1.0) / 100.0;
            let span_w = aw / ppu;
            let span_h = ah / ppu;
            let nx = (bb.width() / span_w).ceil().max(1.0) as usize;
            let ny = (bb.height() / span_h).ceil().max(1.0) as usize;
            for j in 0..ny {
                for i in 0..nx {
                    let rx = bb.left() + i as f32 * span_w;
                    let ry = bb.top() + j as f32 * span_h;
                    let tx = m - rx * ppu;
                    let ty = ph - m + ry * ppu;
                    let mut s = bg.clone();
                    let _ = write!(s, "q\n{:.2} {:.2} {:.2} {:.2} re W n\n{:.4} 0 0 {:.4} {:.3} {:.3} cm\n{}Q\n", m, m, aw, ah, ppu, -ppu, tx, ty, body);
                    if nx * ny > 1 {
                        // page label and crop marks for assembling large prints
                        let _ = write!(s, "BT /F1 7 Tf 0.4 0.4 0.4 rg {:.2} {:.2} Td {} Tj ET\n", m, m * 0.4, pdf_string(&format!("{} - {}/{} (row {}, column {})", d.name, j * nx + i + 1, nx * ny, j + 1, i + 1)));
                        let _ = write!(s, "0.6 0.6 0.6 RG 0.3 w {:.2} {:.2} {:.2} {:.2} re S\n", m, m, aw, ah);
                    }
                    pages.push(s);
                }
            }
        }
    }
    // ---- objects
    let mut objs: Vec<Vec<u8>> = Vec::new(); // index i -> object number i+1
    let reserve = |objs: &mut Vec<Vec<u8>>| -> usize {
        objs.push(Vec::new());
        objs.len()
    };
    let catalog = reserve(&mut objs);
    let pages_obj = reserve(&mut objs);
    let resources = reserve(&mut objs);
    let mut font_ids = Vec::new();
    for f in FONT_BASES {
        let id = reserve(&mut objs);
        objs[id - 1] = format!("<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding >>", f).into_bytes();
        font_ids.push(id);
    }
    let mut gs_ids = Vec::new();
    for k in b.alphas.keys() {
        let id = reserve(&mut objs);
        objs[id - 1] = format!("<< /Type /ExtGState /ca {:.2} /CA {:.2} >>", *k as f32 / 100.0, *k as f32 / 100.0).into_bytes();
        gs_ids.push((*k, id));
    }
    let mut img_ids = Vec::new();
    for key in b.images.keys() {
        let Some(bytes) = cx.project.image_bytes(key) else { continue };
        let Ok(img) = image::load_from_memory(&bytes) else { continue };
        let rgbimg = crate::ocr::flatten(&img);
        let data = flate(rgbimg.as_raw());
        let id = reserve(&mut objs);
        let mut o = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
            rgbimg.width(),
            rgbimg.height(),
            data.len()
        )
        .into_bytes();
        o.extend_from_slice(&data);
        o.extend_from_slice(b"\nendstream");
        objs[id - 1] = o;
        img_ids.push((key.clone(), id));
    }
    let mut res = String::from("<< /ProcSet [/PDF /Text /ImageC] /Font << ");
    for (i, id) in font_ids.iter().enumerate() {
        let _ = write!(res, "/F{} {} 0 R ", i + 1, id);
    }
    res.push_str(">> /ExtGState << ");
    for (k, id) in &gs_ids {
        let _ = write!(res, "/GS{} {} 0 R ", k, id);
    }
    res.push_str(">> /XObject << ");
    for (k, id) in &img_ids {
        let _ = write!(res, "/{} {} 0 R ", img_name(k), id);
    }
    res.push_str(">> >>");
    objs[resources - 1] = res.into_bytes();
    let mut kids = Vec::new();
    for p in &pages {
        let data = flate(p.as_bytes());
        let cid = reserve(&mut objs);
        let mut o = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", data.len()).into_bytes();
        o.extend_from_slice(&data);
        o.extend_from_slice(b"\nendstream");
        objs[cid - 1] = o;
        let pid = reserve(&mut objs);
        objs[pid - 1] = format!(
            "<< /Type /Page /Parent {} 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources {} 0 R /Contents {} 0 R >>",
            pages_obj, pw, ph, resources, cid
        )
        .into_bytes();
        kids.push(pid);
    }
    objs[pages_obj - 1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.iter().map(|k| format!("{} 0 R", k)).collect::<Vec<_>>().join(" "),
        kids.len()
    )
    .into_bytes();
    // embedded native data (first diagram set) for lossless re-import
    let mut proj = single_diagram_project(cx.project, diagrams[0]);
    proj.diagrams = diagrams.iter().map(|d| (*d).clone()).collect();
    for d in diagrams.iter().skip(1) {
        let extra = single_diagram_project(cx.project, d);
        proj.images.extend(extra.images);
    }
    let payload = format!("{}{}{}", DATA_BEGIN, base64::engine::general_purpose::STANDARD.encode(proj.to_json()), DATA_END);
    let data_id = reserve(&mut objs);
    objs[data_id - 1] = format!("<< /Type /OrganigramData /Length {} >>\nstream\n{}\nendstream", payload.len(), payload).into_bytes();
    let info = reserve(&mut objs);
    objs[info - 1] = format!("<< /Title {} /Producer (Flowchart Master) /Creator (Flowchart Master) >>", pdf_string(&cx.project.meta.name)).into_bytes();
    objs[catalog - 1] = format!("<< /Type /Catalog /Pages {} 0 R /OrganigramData {} 0 R >>", pages_obj, data_id).into_bytes();
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root {} 0 R /Info {} 0 R >>\nstartxref\n{}\n%%EOF\n", objs.len() + 1, catalog, info, xref).as_bytes());
    std::fs::write(path, out).map_err(|e| e.to_string())?;
    Ok(pages.len())
}

/// Number of pages a tiled export would produce (for the dialog preview).
pub fn page_count(d: &Diagram, o: &PdfOpts) -> usize {
    if o.fit {
        return 1;
    }
    let (mut pw, mut ph) = (mm(o.page_mm.0), mm(o.page_mm.1));
    if o.landscape != (pw > ph) {
        std::mem::swap(&mut pw, &mut ph);
    }
    let m = mm(o.margin_mm);
    let ppu = 0.75 * o.scale.max(1.0) / 100.0;
    let bb = export_bounds(d, None);
    let nx = (bb.width() / ((pw - 2.0 * m) / ppu)).ceil().max(1.0) as usize;
    let ny = (bb.height() / ((ph - 2.0 * m) / ppu)).ceil().max(1.0) as usize;
    nx * ny
}

/// Find a project embedded by ORGANIGRAM in a PDF file.
pub fn embedded_project(bytes: &[u8]) -> Option<Project> {
    let s = String::from_utf8_lossy(bytes);
    let a = s.find(DATA_BEGIN)? + DATA_BEGIN.len();
    let b = s[a..].find(DATA_END)? + a;
    let json = base64::engine::general_purpose::STANDARD.decode(s[a..b].trim()).ok()?;
    Project::from_json(&String::from_utf8(json).ok()?).ok()
}
