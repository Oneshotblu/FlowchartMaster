//! Diagram recognition: finds blocks (filled and outlined), classifies their
//! shapes, reads colours and text (OCR), traces connectors (solid and dashed),
//! detects arrowheads and hierarchy, and flags low-confidence elements.

use crate::model::{Rgba, ShapeKind};
use crate::ocr::{OcrConfig, OcrLine};
use crate::vision::{background_color, components, lum, Comp, Mask};
use image::RgbImage;

const SAMPLES: [f32; 9] = [0.04, 0.1, 0.2, 0.3, 0.5, 0.7, 0.8, 0.9, 0.96];

/// Width-fraction and left-edge profiles of a region at the sample heights.
fn profiles(c: &Comp, w: usize) -> (Vec<f32>, Vec<f32>) {
    let bh = c.bh();
    let bw = c.bw() as f32;
    let mut minx = vec![usize::MAX; bh];
    let mut maxx = vec![0usize; bh];
    for p in &c.pixels {
        let (x, y) = (*p as usize % w, *p as usize / w);
        let r = y - c.y0;
        minx[r] = minx[r].min(x);
        maxx[r] = maxx[r].max(x);
    }
    let mut widths = Vec::new();
    let mut lefts = Vec::new();
    for s in SAMPLES {
        let r = ((bh as f32 - 1.0) * s).round() as usize;
        let (mut wsum, mut lsum, mut n) = (0.0, 0.0, 0.0);
        for rr in r.saturating_sub(1)..=(r + 1).min(bh - 1) {
            if minx[rr] != usize::MAX {
                wsum += (maxx[rr] - minx[rr] + 1) as f32 / bw;
                lsum += (minx[rr] - c.x0) as f32 / bw;
                n += 1.0;
            }
        }
        widths.push(if n > 0.0 { wsum / n } else { 0.0 });
        lefts.push(if n > 0.0 { lsum / n } else { 0.5 });
    }
    (widths, lefts)
}

fn model_profile(shape: ShapeKind, bw: f32, bh: f32) -> Vec<f32> {
    SAMPLES
        .iter()
        .map(|t| {
            let u = (2.0 * t - 1.0).abs();
            let y = (1.0 - u) * bh * 0.5; // distance from the nearest top/bottom edge
            match shape {
                ShapeKind::Ellipse => (1.0 - u * u).max(0.0).sqrt(),
                ShapeKind::Diamond => 1.0 - u,
                ShapeKind::Hexagon => 1.0 - 2.0 * ((bh * 0.5).min(bw * 0.25) / bw) * u,
                ShapeKind::Octagon => {
                    let k = bw.min(bh) * 0.29;
                    if y < k {
                        1.0 - 2.0 * (k - y) / bw
                    } else {
                        1.0
                    }
                }
                ShapeKind::Terminal | ShapeKind::Rounded => {
                    let r = if shape == ShapeKind::Terminal { bh.min(bw) * 0.5 } else { bw.min(bh) * 0.18 };
                    if y < r {
                        let dy = r - y;
                        1.0 - 2.0 * (r - (r * r - dy * dy).max(0.0).sqrt()) / bw
                    } else {
                        1.0
                    }
                }
                ShapeKind::Triangle => *t,
                _ => 1.0,
            }
        })
        .collect()
}

/// Returns (shape, confidence 0..1).
pub fn classify(c: &Comp, w: usize) -> (ShapeKind, f32) {
    let (bw, bh) = (c.bw() as f32, c.bh() as f32);
    let (widths, lefts) = profiles(c, w);
    let mut best = (ShapeKind::Rect, f32::INFINITY);
    let mut second = f32::INFINITY;
    for s in [
        ShapeKind::Rect,
        ShapeKind::Rounded,
        ShapeKind::Ellipse,
        ShapeKind::Diamond,
        ShapeKind::Hexagon,
        ShapeKind::Octagon,
        ShapeKind::Terminal,
        ShapeKind::Triangle,
    ] {
        let m = model_profile(s, bw, bh);
        let err: f32 = m.iter().zip(widths.iter()).map(|(a, b)| (a - b).abs()).sum::<f32>() / m.len() as f32;
        if err < best.1 {
            second = best.1;
            best = (s, err);
        } else if err < second {
            second = err;
        }
    }
    // parallelogram: near-constant width but a drifting left edge
    let wmean = widths.iter().sum::<f32>() / widths.len() as f32;
    let wvar = widths.iter().map(|x| (x - wmean).abs()).sum::<f32>() / widths.len() as f32;
    let drift = lefts[1] - lefts[lefts.len() - 2];
    if wvar < 0.05 && drift.abs() > 0.08 && wmean < 0.92 {
        return (ShapeKind::Parallelogram, (0.9 - wvar * 4.0).clamp(0.3, 0.95));
    }
    if matches!(best.0, ShapeKind::Rect | ShapeKind::Rounded) {
        // corner emptiness decides square vs rounded corners
        let cs = ((bw.min(bh)) * 0.1).max(2.0) as usize;
        let mut inside = vec![false; c.bw() * c.bh()];
        for p in &c.pixels {
            let (x, y) = (*p as usize % w - c.x0, *p as usize / w - c.y0);
            inside[y * c.bw() + x] = true;
        }
        let (mut empty, mut total) = (0usize, 0usize);
        for (cx, cy) in [(0, 0), (c.bw() - cs, 0), (0, c.bh() - cs), (c.bw() - cs, c.bh() - cs)] {
            for y in cy..cy + cs {
                for x in cx..cx + cs {
                    total += 1;
                    if !inside[y * c.bw() + x] {
                        empty += 1;
                    }
                }
            }
        }
        let e = empty as f32 / total.max(1) as f32;
        best.0 = if e > 0.12 { ShapeKind::Rounded } else { ShapeKind::Rect };
    }
    let sep = (second - best.1).max(0.0);
    let conf = (1.0 - best.1 * 4.0).clamp(0.0, 1.0) * (0.6 + (sep * 8.0).min(0.4));
    (best.0, conf.clamp(0.0, 1.0))
}

#[derive(Clone, Debug)]
pub struct RBlock {
    pub id: u32,
    /// x0, y0, x1, y1 in processed-image pixels
    pub rect: [f32; 4],
    pub shape: ShapeKind,
    pub fill: Rgba,
    pub border: Rgba,
    pub text_color: Rgba,
    pub text: String,
    pub font_px: f32,
    pub confidence: f32,
    pub uncertain: bool,
    pub text_only: bool,
    pub container: bool,
    pub filled: bool,
    /// parent block in the hierarchy (set by the user in the correction step)
    pub verified: bool,
}

#[derive(Clone, Debug)]
pub struct RConn {
    pub id: u32,
    pub from: u32,
    pub to: u32,
    pub points: Vec<[f32; 2]>,
    pub arrow_start: bool,
    pub arrow_end: bool,
    pub dashed: bool,
    pub color: Rgba,
    pub confidence: f32,
    pub uncertain: bool,
    /// text found on the line (becomes the connector label)
    pub label: String,
    /// side of the target block the line enters: T, B, L or R
    pub to_side: char,
    /// index of the traced pixel component (internal)
    pub comp: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Recog {
    pub w: u32,
    pub h: u32,
    pub blocks: Vec<RBlock>,
    pub conns: Vec<RConn>,
    pub texts: Vec<OcrLine>,
    /// connector fragments that do not join two blocks (x0,y0,x1,y1)
    pub fragments: Vec<[f32; 4]>,
    pub ocr_engine: String,
    pub looks_like_org: bool,
    pub log: Vec<String>,
}

impl Recog {
    pub fn next_id(&self) -> u32 {
        self.blocks.iter().map(|b| b.id).chain(self.conns.iter().map(|c| c.id)).max().unwrap_or(0) + 1
    }
    pub fn block(&self, id: u32) -> Option<&RBlock> {
        self.blocks.iter().find(|b| b.id == id)
    }
    pub fn uncertain_count(&self) -> usize {
        self.blocks.iter().filter(|b| b.uncertain).count() + self.conns.iter().filter(|c| c.uncertain).count() + self.fragments.len()
    }
}

pub fn rect_iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let ix = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let iy = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = ix * iy;
    let ua = rect_area(a) + rect_area(b) - inter;
    if ua <= 0.0 {
        0.0
    } else {
        inter / ua
    }
}

pub fn rect_area(a: [f32; 4]) -> f32 {
    (a[2] - a[0]).max(0.0) * (a[3] - a[1]).max(0.0)
}

pub fn contains_pt(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]
}

fn mode_color(img: &RgbImage, pixels: impl Iterator<Item = (u32, u32)>) -> Option<Rgba> {
    let mut hist: std::collections::HashMap<u32, (u32, [u64; 3])> = std::collections::HashMap::new();
    for (x, y) in pixels {
        let p = img.get_pixel(x, y);
        let k = ((p[0] as u32 >> 3) << 10) | ((p[1] as u32 >> 3) << 5) | (p[2] as u32 >> 3);
        let e = hist.entry(k).or_insert((0, [0; 3]));
        e.0 += 1;
        e.1[0] += p[0] as u64;
        e.1[1] += p[1] as u64;
        e.1[2] += p[2] as u64;
    }
    let (_, (n, s)) = hist.into_iter().max_by_key(|x| x.1 .0)?;
    let n = n.max(1) as u64;
    Some([(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8, 255])
}

pub fn color_dist(a: Rgba, b: Rgba) -> i32 {
    (a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs() + (a[2] as i32 - b[2] as i32).abs()
}

pub fn text_suspicious(t: &str) -> bool {
    let t = t.trim();
    if t.is_empty() {
        return true;
    }
    let total = t.chars().filter(|c| !c.is_whitespace()).count().max(1);
    let odd = t
        .chars()
        .filter(|c| !(c.is_alphanumeric() || c.is_whitespace() || ".,;:-'()/&%+@\"".contains(*c)))
        .count();
    odd as f32 / total as f32 > 0.2 || (total <= 2 && !t.chars().all(|c| c.is_alphanumeric()))
}

fn px(p: u32, w: usize) -> (u32, u32) {
    ((p as usize % w) as u32, (p as usize / w) as u32)
}

/// Full recognition. `progress` receives short status messages.
pub fn recognize(img: &RgbImage, ocr: Option<&OcrConfig>, progress: &dyn Fn(String)) -> Recog {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut rec = Recog { w: img.width(), h: img.height(), ..Default::default() };
    if w < 16 || h < 16 {
        return rec;
    }
    let diag = ((w * w + h * h) as f32).sqrt();
    let bg = background_color(img);
    let bgl = lum(&bg);
    progress("analysing pixels".into());
    let mut ink = Mask::new(w, h);
    for (x, y, p) in img.enumerate_pixels() {
        let d = (p[0] as i32 - bg[0] as i32).abs() + (p[1] as i32 - bg[1] as i32).abs() + (p[2] as i32 - bg[2] as i32).abs();
        ink.d[y as usize * w + x as usize] = d > 75 || (lum(p) - bgl).abs() > 45.0;
    }
    let min_area = ((w * h) as f32 * 0.0006).max(300.0) as usize;
    // ---- filled regions: a morphological opening removes lines and text strokes
    let r = ((w.min(h) as f32) / 280.0).round().clamp(3.0, 9.0) as usize;
    let opened = ink.erode(r).dilate(r);
    let filled: Vec<Comp> = components(&opened, false, min_area)
        .into_iter()
        .filter(|c| c.bw() >= 20 && c.bh() >= 12 && c.bw().min(c.bh()) > 3 * r && !(c.touches_border && c.area > w * h / 2))
        .collect();
    progress(format!("{} filled regions", filled.len()));
    // ---- enclosed regions (outlined boxes): background areas not connected to the image border
    let closed_ink = ink.dilate(1);
    let mut nonink = Mask::new(w, h);
    for i in 0..w * h {
        nonink.d[i] = !closed_ink.d[i];
    }
    let holes: Vec<Comp> = components(&nonink, false, (min_area as f32 * 0.5) as usize)
        .into_iter()
        .filter(|c| !c.touches_border && c.bw() >= 18 && c.bh() >= 10)
        .collect();
    progress(format!("{} enclosed regions", holes.len()));
    let mut blocks: Vec<RBlock> = Vec::new();
    let mut next = 1u32;
    for c in &filled {
        let (shape, conf) = classify(c, w);
        let fill = mode_color(img, c.pixels.iter().step_by(3).map(|p| px(*p, w))).unwrap_or([200, 200, 200, 255]);
        let ring = c.pixels.iter().filter(|p| {
            let (x, y) = (**p as usize % w, **p as usize / w);
            x <= c.x0 + 1 || x + 1 >= c.x1 || y <= c.y0 + 1 || y + 1 >= c.y1
        });
        let border = mode_color(img, ring.map(|p| px(*p, w))).unwrap_or(fill);
        let border = if color_dist(border, fill) < 40 { crate::util::darker(fill, 0.3) } else { border };
        blocks.push(RBlock {
            id: next,
            rect: [c.x0 as f32, c.y0 as f32, c.x1 as f32 + 1.0, c.y1 as f32 + 1.0],
            shape,
            fill,
            border,
            text_color: crate::util::contrast_text(fill),
            text: String::new(),
            font_px: 0.0,
            confidence: conf,
            uncertain: conf < 0.45,
            text_only: false,
            container: false,
            filled: true,
            verified: false,
        });
        next += 1;
    }
    for c in &holes {
        let (shape, conf) = classify(c, w);
        let pad = 2.0;
        let rect = [c.x0 as f32 - pad, c.y0 as f32 - pad, c.x1 as f32 + 1.0 + pad, c.y1 as f32 + 1.0 + pad];
        let hole_fill = mode_color(img, c.pixels.iter().step_by(5).map(|p| px(*p, w))).unwrap_or([255, 255, 255, 255]);
        let mut skip = false;
        for b in blocks.iter_mut().filter(|b| b.filled) {
            if contains_pt(b.rect, (rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5) {
                if rect_area(rect) > rect_area(b.rect) * 0.45 {
                    // thick frame: the "filled" part is really the border
                    b.border = b.fill;
                    b.fill = hole_fill;
                    b.text_color = crate::util::contrast_text(b.fill);
                }
                skip = true;
                break;
            }
        }
        if skip {
            continue;
        }
        let mut ringpx = Vec::new();
        for x in c.x0..=c.x1 {
            for y in [c.y0.saturating_sub(2), (c.y1 + 2).min(h - 1)] {
                if ink.get(x, y) {
                    ringpx.push((x as u32, y as u32));
                }
            }
        }
        let border = mode_color(img, ringpx.into_iter()).unwrap_or([60, 60, 60, 255]);
        blocks.push(RBlock {
            id: next,
            rect,
            shape,
            fill: hole_fill,
            border,
            text_color: crate::util::contrast_text(hole_fill),
            text: String::new(),
            font_px: 0.0,
            confidence: conf,
            uncertain: conf < 0.45,
            text_only: false,
            container: false,
            filled: false,
            verified: false,
        });
        next += 1;
    }
    // ---- drop empty "boxes" that are really gaps enclosed by connector lines
    {
        let has_ink_inside = |r: [f32; 4]| -> bool {
            let (x0, y0) = ((r[0] + 6.0).max(0.0) as usize, (r[1] + 6.0).max(0.0) as usize);
            let (x1, y1) = (((r[2] - 6.0).max(0.0) as usize).min(w), ((r[3] - 6.0).max(0.0) as usize).min(h));
            (y0..y1).step_by(2).any(|y| (x0..x1).step_by(2).any(|x| ink.get(x, y)))
        };
        let mut areas: Vec<f32> = blocks.iter().filter(|b| has_ink_inside(b.rect)).map(|b| rect_area(b.rect)).collect();
        areas.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if let Some(med) = areas.get(areas.len() / 2).copied() {
            blocks.retain(|b| b.filled || has_ink_inside(b.rect) || rect_area(b.rect) >= med * 0.6);
        }
    }
    // ---- merge duplicates
    blocks.sort_by(|a, b| rect_area(b.rect).partial_cmp(&rect_area(a.rect)).unwrap());
    let mut merged: Vec<RBlock> = Vec::new();
    for b in blocks {
        if let Some(m) = merged.iter_mut().find(|m| rect_iou(m.rect, b.rect) > 0.55) {
            m.rect = [m.rect[0].min(b.rect[0]), m.rect[1].min(b.rect[1]), m.rect[2].max(b.rect[2]), m.rect[3].max(b.rect[3])];
            if b.confidence > m.confidence {
                m.shape = b.shape;
                m.confidence = b.confidence;
                m.uncertain = b.uncertain;
            }
            continue;
        }
        merged.push(b);
    }
    // card designs: a coloured header band touching a box of the same width -> one block
    let mut i = 0;
    while i < merged.len() {
        let mut j = i + 1;
        let mut changed = false;
        while j < merged.len() {
            let (a, b) = (merged[i].rect, merged[j].rect);
            let same_w = (a[0] - b[0]).abs() < 6.0 && (a[2] - b[2]).abs() < 6.0;
            let touching = (a[3] - b[1]).abs() < 6.0 || (b[3] - a[1]).abs() < 6.0;
            let thin = (b[3] - b[1]) < (a[3] - a[1]) * 0.45 || (a[3] - a[1]) < (b[3] - b[1]) * 0.45;
            if same_w && touching && thin {
                let bb = merged.remove(j);
                let m = &mut merged[i];
                if (bb.rect[3] - bb.rect[1]) < (m.rect[3] - m.rect[1]) {
                    m.border = bb.fill;
                }
                m.rect = [m.rect[0].min(bb.rect[0]), m.rect[1].min(bb.rect[1]), m.rect[2].max(bb.rect[2]), m.rect[3].max(bb.rect[3])];
                changed = true;
                continue;
            }
            j += 1;
        }
        if !changed {
            i += 1;
        }
    }
    // containers: blocks holding smaller blocks
    for i in 0..merged.len() {
        let a = merged[i].rect;
        let inner = merged
            .iter()
            .enumerate()
            .filter(|(j, b)| *j != i && rect_area(b.rect) * 2.5 < rect_area(a) && contains_pt(a, (b.rect[0] + b.rect[2]) * 0.5, (b.rect[1] + b.rect[3]) * 0.5))
            .count();
        if inner >= 1 {
            merged[i].container = true;
            if inner == 1 {
                merged[i].uncertain = true;
            }
        }
    }
    // a "container" with a poor outline fit is just the space enclosed by connectors
    merged.retain(|b| !(b.container && b.confidence < 0.25));
    rec.blocks = merged;
    // ---- OCR
    let mut ocr_lines: Vec<OcrLine> = Vec::new();
    if let Some(cfg) = ocr {
        progress("reading text (OCR)".into());
        match crate::ocr::ocr_image(img, cfg) {
            Ok((lines, engine)) => {
                rec.ocr_engine = engine;
                ocr_lines = lines;
            }
            Err(e) => rec.log.push(format!("OCR unavailable: {}", e)),
        }
    }
    rec.texts = ocr_lines.clone();
    let nblocks = rec.blocks.len();
    for bi in 0..nblocks {
        let b = rec.blocks[bi].clone();
        let inside: Vec<&OcrLine> = ocr_lines
            .iter()
            .filter(|l| {
                let (cx, cy) = ((l.rect[0] + l.rect[2]) * 0.5, (l.rect[1] + l.rect[3]) * 0.5);
                contains_pt(b.rect, cx, cy)
                    && !rec.blocks.iter().any(|o| o.id != b.id && rect_area(o.rect) < rect_area(b.rect) && contains_pt(o.rect, cx, cy))
            })
            .collect();
        let mut text = inside.iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
        let mut font_px = inside.iter().map(|l| l.rect[3] - l.rect[1]).fold(0.0, f32::max);
        if !b.container && !rec.ocr_engine.is_empty() {
            if let Some(cfg) = ocr {
                progress(format!("reading block {}/{}", bi + 1, nblocks));
                let inset = 3.0;
                let x0 = (b.rect[0] + inset).max(0.0) as u32;
                let y0 = (b.rect[1] + inset).max(0.0) as u32;
                let x1 = ((b.rect[2] - inset).max(0.0) as u32).min(img.width() - 1);
                let y1 = ((b.rect[3] - inset).max(0.0) as u32).min(img.height() - 1);
                if x1 > x0 + 8 && y1 > y0 + 8 {
                    let crop = image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image();
                    if let Some(lines) = crate::ocr::ocr_block(&crop, cfg) {
                        let t = lines.iter().map(|l| l.text.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
                        if !t.trim().is_empty() && (text.trim().is_empty() || t.len() + 2 >= text.len() / 2) {
                            text = t;
                            let lh = lines.iter().map(|l| l.rect[3] - l.rect[1]).fold(0.0, f32::max);
                            if lh > 0.0 {
                                font_px = lh;
                            }
                        }
                    }
                }
            }
        }
        let bm = &mut rec.blocks[bi];
        bm.text = text.trim().to_string();
        bm.font_px = font_px;
        if (bm.text.is_empty() && !bm.container) || text_suspicious(&bm.text) && !bm.container {
            bm.uncertain = true;
        }
    }
    // free text clusters -> text-only blocks
    let mut free: Vec<&OcrLine> = ocr_lines
        .iter()
        .filter(|l| {
            let (cx, cy) = ((l.rect[0] + l.rect[2]) * 0.5, (l.rect[1] + l.rect[3]) * 0.5);
            !rec.blocks.iter().any(|b| contains_pt(b.rect, cx, cy))
        })
        .collect();
    free.sort_by(|a, b| a.rect[1].partial_cmp(&b.rect[1]).unwrap());
    let mut clusters: Vec<([f32; 4], Vec<String>, f32)> = Vec::new();
    for l in free {
        let lh = l.rect[3] - l.rect[1];
        if let Some(c) = clusters.iter_mut().find(|c| {
            let gap = l.rect[1] - c.0[3];
            let overlap = l.rect[2].min(c.0[2]) - l.rect[0].max(c.0[0]);
            gap < lh * 0.9 && gap > -lh && overlap > -lh * 0.5
        }) {
            c.0 = [c.0[0].min(l.rect[0]), c.0[1].min(l.rect[1]), c.0[2].max(l.rect[2]), c.0[3].max(l.rect[3])];
            c.1.push(l.text.clone());
            c.2 = c.2.max(lh);
        } else {
            clusters.push((l.rect, vec![l.text.clone()], lh));
        }
    }
    for (r, lines, lh) in clusters {
        let text = lines.join("\n");
        if text.trim().chars().count() < 2 {
            continue;
        }
        let id = rec.next_id();
        rec.blocks.push(RBlock {
            id,
            rect: [r[0] - 4.0, r[1] - 3.0, r[2] + 4.0, r[3] + 3.0],
            shape: ShapeKind::Text,
            fill: [bg[0], bg[1], bg[2], 255],
            border: [bg[0], bg[1], bg[2], 255],
            text_color: [30, 30, 30, 255],
            uncertain: text_suspicious(&text),
            text,
            font_px: lh,
            confidence: 0.6,
            text_only: true,
            container: false,
            filled: false,
            verified: false,
        });
    }
    // ---- connectors
    progress("tracing connectors".into());
    let mut stroke = Mask::new(w, h);
    let block_rects: Vec<(bool, bool, [f32; 4])> = rec.blocks.iter().map(|b| (b.container, b.text_only, b.rect)).collect();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !ink.d[i] {
                continue;
            }
            let (xf, yf) = (x as f32, y as f32);
            let in_block = block_rects.iter().any(|(container, text_only, r)| {
                let outer = [r[0] - 2.0, r[1] - 2.0, r[2] + 2.0, r[3] + 2.0];
                if *container {
                    contains_pt(outer, xf, yf) && !contains_pt([r[0] + 4.0, r[1] + 4.0, r[2] - 4.0, r[3] - 4.0], xf, yf)
                } else if *text_only {
                    false
                } else {
                    contains_pt(outer, xf, yf)
                }
            });
            if in_block {
                continue;
            }
            stroke.d[i] = true;
        }
    }
    let min_len = (diag * 0.012).max(10.0);
    let mut long: Vec<(Comp, bool)> = Vec::new();
    let mut small = Mask::new(w, h);
    // labels drawn on a white patch interrupt their line: bridge the gap across the label
    {
        let label_rects: Vec<[f32; 4]> = ocr_lines
            .iter()
            .filter(|l| {
                let (cx, cy) = ((l.rect[0] + l.rect[2]) * 0.5, (l.rect[1] + l.rect[3]) * 0.5);
                !rec.blocks.iter().any(|b| !b.text_only && contains_pt(b.rect, cx, cy))
            })
            .map(|l| l.rect)
            .collect();
        for r in label_rects {
            let pad = 6.0;
            let (x0, y0) = ((r[0] - pad).max(1.0) as usize, (r[1] - pad).max(1.0) as usize);
            let (x1, y1) = (((r[2] + pad) as usize).min(w - 2), ((r[3] + pad) as usize).min(h - 2));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let near = |x: usize, y: usize| stroke.d[y * w + x] || stroke.d[y * w + x - 1] || stroke.d[y * w + x + 1];
            let rows: Vec<usize> = (y0..=y1).filter(|y| near(x0, *y) && near(x1, *y)).collect();
            for y in rows {
                for x in x0..=x1 {
                    stroke.d[y * w + x] = true;
                }
            }
            let nearv = |x: usize, y: usize| stroke.d[y * w + x] || stroke.d[(y - 1) * w + x] || stroke.d[(y + 1) * w + x];
            let cols: Vec<usize> = (x0..=x1).filter(|x| nearv(*x, y0) && nearv(*x, y1)).collect();
            for x in cols {
                for y in y0..=y1 {
                    stroke.d[y * w + x] = true;
                }
            }
        }
    }
    // characters of recognised text are not lines (lines crossing a label survive)
    let text_rects: Vec<[f32; 4]> = ocr_lines
        .iter()
        .map(|l| l.rect)
        .chain(rec.blocks.iter().filter(|b| b.text_only).map(|b| b.rect))
        .map(|r| [r[0] - 3.0, r[1] - 3.0, r[2] + 3.0, r[3] + 3.0])
        .collect();
    let is_text = |c: &Comp| {
        text_rects.iter().any(|r| c.x0 as f32 >= r[0] && c.y0 as f32 >= r[1] && c.x1 as f32 <= r[2] && c.y1 as f32 <= r[3])
    };
    for c in components(&stroke, true, 3) {
        if is_text(&c) {
            continue;
        }
        let len = ((c.bw() * c.bw() + c.bh() * c.bh()) as f32).sqrt();
        if len >= min_len {
            long.push((c, false));
        } else {
            let elong = c.bw().max(c.bh()) as f32 / c.bw().min(c.bh()).max(1) as f32;
            if elong >= 1.8 || c.area <= 30 {
                for p in &c.pixels {
                    small.d[*p as usize] = true;
                }
            }
        }
    }
    // dashed / dotted lines: chain small pieces that lie close together
    let gap = (diag * 0.006).max(4.0) as usize;
    let chained = small.dilate(gap);
    for cc in components(&chained, true, 1) {
        let len = ((cc.bw() * cc.bw() + cc.bh() * cc.bh()) as f32).sqrt();
        if len < min_len * 2.0 {
            continue;
        }
        let pixels: Vec<u32> = cc.pixels.iter().copied().filter(|p| small.d[*p as usize]).collect();
        if pixels.len() < 10 {
            continue;
        }
        let mut c = cc.clone();
        c.area = pixels.len();
        c.pixels = pixels;
        long.push((c, true));
    }
    let thick = {
        let mut v: Vec<f32> = long.iter().filter(|(_, d)| !*d).map(|(c, _)| c.area as f32 / (c.bw() + c.bh()) as f32).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v.get(v.len() / 2).copied().unwrap_or(2.0).clamp(1.0, 8.0)
    };
    let tol = (thick * 2.0 + 5.0).max(diag * 0.002);
    let mut conns: Vec<RConn> = Vec::new();
    let mut votes = (0i32, 0i32); // (no arrows, arrows)
    for (ci, (c, dashed)) in long.iter().enumerate() {
        let mut touches: Vec<(u32, f32, f32)> = Vec::new();
        for b in rec.blocks.iter().filter(|b| !b.text_only) {
            let ex = [b.rect[0] - tol, b.rect[1] - tol, b.rect[2] + tol, b.rect[3] + tol];
            if (c.x1 as f32) < ex[0] || (c.x0 as f32) > ex[2] || (c.y1 as f32) < ex[1] || (c.y0 as f32) > ex[3] {
                continue;
            }
            let inner = [b.rect[0] + tol, b.rect[1] + tol, b.rect[2] - tol, b.rect[3] - tol];
            let (mut sx, mut sy, mut n) = (0.0, 0.0, 0usize);
            let mut tb = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
            for p in &c.pixels {
                let (x, y) = ((*p as usize % w) as f32, (*p as usize / w) as f32);
                if contains_pt(ex, x, y) && !(b.container && contains_pt(inner, x, y)) {
                    sx += x;
                    sy += y;
                    n += 1;
                    tb = [tb[0].min(x), tb[1].min(y), tb[2].max(x), tb[3].max(y)];
                }
            }
            // a line that only runs along an edge (passing by) is not attached to the block
            let (bw, bh) = (b.rect[2] - b.rect[0], b.rect[3] - b.rect[1]);
            let tangent = (tb[2] - tb[0] > bw * 0.6 && tb[3] - tb[1] < thick * 3.0 + tol)
                || (tb[3] - tb[1] > bh * 0.6 && tb[2] - tb[0] < thick * 3.0 + tol);
            if n >= 2 && !(tangent && !b.container) {
                touches.push((b.id, sx / n as f32, sy / n as f32));
            }
        }
        if touches.len() > 2 {
            // touching a container and blocks inside it: keep the inner blocks
            let ids: Vec<u32> = touches.iter().map(|t| t.0).collect();
            let blocks = &rec.blocks;
            touches.retain(|t| {
                let b = blocks.iter().find(|b| b.id == t.0).unwrap();
                !(b.container
                    && ids.iter().any(|o| *o != t.0 && blocks.iter().find(|x| x.id == *o).map(|ob| contains_pt(b.rect, ob.rect[0], ob.rect[1])).unwrap_or(false)))
            });
        }
        let color = mode_color(img, c.pixels.iter().step_by(2).map(|p| px(*p, w))).unwrap_or([60, 60, 60, 255]);
        let arrow_at = |tx: f32, ty: f32| -> bool {
            if *dashed {
                return false;
            }
            let rr = (thick * 4.0).max(7.0);
            let n = c
                .pixels
                .iter()
                .filter(|p| {
                    let (x, y) = ((**p as usize % w) as f32, (**p as usize / w) as f32);
                    (x - tx).powi(2) + (y - ty).powi(2) <= rr * rr
                })
                .count() as f32;
            n / (rr * thick) > 2.0
        };
        if touches.len() < 2 {
            // shadows and border residue hugging a single block are not connectors
            let hugging = rec.blocks.iter().any(|b| {
                let m = thick * 3.0 + 8.0;
                contains_pt([b.rect[0] - m, b.rect[1] - m, b.rect[2] + m, b.rect[3] + m], c.x0 as f32, c.y0 as f32)
                    && contains_pt([b.rect[0] - m, b.rect[1] - m, b.rect[2] + m, b.rect[3] + m], c.x1 as f32, c.y1 as f32)
            });
            if !hugging {
                rec.fragments.push([c.x0 as f32, c.y0 as f32, c.x1 as f32 + 1.0, c.y1 as f32 + 1.0]);
            }
            continue;
        }
        let rect_of = |id: u32| rec.blocks.iter().find(|b| b.id == id).map(|b| b.rect).unwrap_or([0.0; 4]);
        let side = |id: u32, tx: f32, ty: f32| -> char {
            let r = rect_of(id);
            let d = [(ty - r[1]).abs(), (r[3] - ty).abs(), (tx - r[0]).abs(), (r[2] - tx).abs()];
            let m = d.iter().cloned().fold(f32::INFINITY, f32::min);
            if m == d[0] {
                'T'
            } else if m == d[1] {
                'B'
            } else if m == d[2] {
                'L'
            } else {
                'R'
            }
        };
        if touches.len() == 2 {
            let (a, b) = (touches[0], touches[1]);
            let (aa, ab) = (arrow_at(a.1, a.2), arrow_at(b.1, b.2));
            let (ra, rb) = (rect_of(a.0), rect_of(b.0));
            let a_first = if aa && !ab {
                false
            } else if ab && !aa {
                true
            } else {
                let dy = (rb[1] + rb[3]) * 0.5 - (ra[1] + ra[3]) * 0.5;
                let dx = (rb[0] + rb[2]) * 0.5 - (ra[0] + ra[2]) * 0.5;
                if dy.abs() > dx.abs() * 0.5 {
                    dy > 0.0
                } else {
                    dx > 0.0
                }
            };
            let (f, t) = if a_first { (a, b) } else { (b, a) };
            let (arrow_end, arrow_start) = if a_first { (ab, aa) } else { (aa, ab) };
            if !aa && !ab {
                votes.0 += 1;
            } else {
                votes.1 += 1;
            }
            conns.push(RConn {
                id: 0,
                from: f.0,
                to: t.0,
                points: vec![[f.1, f.2], [t.1, t.2]],
                arrow_start,
                arrow_end,
                dashed: *dashed,
                color,
                confidence: if *dashed { 0.6 } else { 0.85 },
                uncertain: false,
                label: String::new(),
                to_side: side(t.0, t.1, t.2),
                comp: ci,
            });
        } else {
            // bus: one parent touched on its bottom (or right) side, children on top (or left)
            let sides: Vec<char> = touches.iter().map(|t| side(t.0, t.1, t.2)).collect();
            let bottoms: Vec<usize> = (0..touches.len()).filter(|i| sides[*i] == 'B').collect();
            let tops = (0..touches.len()).filter(|i| sides[*i] == 'T').count();
            let rights: Vec<usize> = (0..touches.len()).filter(|i| sides[*i] == 'R').collect();
            let arrows: Vec<bool> = touches.iter().map(|t| arrow_at(t.1, t.2)).collect();
            let sources: Vec<usize> = (0..touches.len()).filter(|i| !arrows[*i]).collect();
            if arrows.iter().any(|a| *a) && sources.len() == 1 {
                // branching flow line: the arrowheads mark the targets
                votes.1 += 1;
                let s = touches[sources[0]];
                let rs = rect_of(s.0);
                for (i, t) in touches.iter().enumerate() {
                    if i == sources[0] {
                        continue;
                    }
                    let rt = rect_of(t.0);
                    // a target lying back above/behind the source is suspicious (e.g. a loop joining the line)
                    let backwards = match sides[sources[0]] {
                        'B' => rt[1] < rs[3] - 2.0,
                        'T' => rt[3] > rs[1] + 2.0,
                        'R' => rt[0] < rs[2] - 2.0,
                        _ => rt[2] > rs[0] + 2.0,
                    };
                    conns.push(RConn {
                        id: 0,
                        from: s.0,
                        to: t.0,
                        points: vec![[s.1, s.2], [t.1, t.2]],
                        arrow_start: false,
                        arrow_end: arrows[i],
                        dashed: *dashed,
                        color,
                        confidence: if backwards { 0.35 } else { 0.7 },
                        uncertain: backwards || !arrows[i],
                        label: String::new(),
                        to_side: sides[i],
                        comp: ci,
                    });
                }
                continue;
            }
            let (parent, consistent) = if bottoms.len() == 1 {
                (bottoms[0], tops + 1 >= touches.len() - 1)
            } else if rights.len() == 1 && bottoms.is_empty() {
                (rights[0], true)
            } else {
                let i = (0..touches.len())
                    .min_by(|a, b| rect_of(touches[*a].0)[1].partial_cmp(&rect_of(touches[*b].0)[1]).unwrap())
                    .unwrap();
                (i, false)
            };
            if arrows.iter().any(|a| *a) {
                votes.1 += 1;
            } else {
                votes.0 += 1;
            }
            let p = touches[parent];
            for (i, t) in touches.iter().enumerate() {
                if i == parent {
                    continue;
                }
                conns.push(RConn {
                    id: 0,
                    from: p.0,
                    to: t.0,
                    points: vec![[p.1, p.2], [t.1, t.2]],
                    arrow_start: false,
                    arrow_end: arrows[i],
                    dashed: *dashed,
                    color,
                    confidence: if consistent { 0.75 } else { 0.4 },
                    uncertain: !consistent,
                    label: String::new(),
                    to_side: sides[i],
                    comp: ci,
                });
            }
        }
    }
    // keep the most confident reading of each pair; a dropped doubtful one leaves a marker to verify
    conns.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
    let mut seen = std::collections::HashSet::new();
    let mut markers = Vec::new();
    conns.retain(|c| {
        let fresh = seen.insert((c.from.min(c.to), c.from.max(c.to)));
        if !fresh && c.uncertain {
            if let Some(p) = c.points.get(1) {
                markers.push([p[0] - 12.0, p[1] - 12.0, p[0] + 12.0, p[1] + 12.0]);
            }
        }
        fresh
    });
    rec.fragments.extend(markers);
    // text sitting on a line becomes that connector's label
    let mut used_labels = Vec::new();
    for b in rec.blocks.iter().filter(|b| b.text_only) {
        let ex = [b.rect[0] - 6.0, b.rect[1] - 6.0, b.rect[2] + 6.0, b.rect[3] + 6.0];
        let comp = long.iter().position(|(c, _)| {
            (c.x1 as f32) >= ex[0] && (c.x0 as f32) <= ex[2] && (c.y1 as f32) >= ex[1] && (c.y0 as f32) <= ex[3]
                && c.pixels.iter().any(|p| contains_pt(ex, (*p as usize % w) as f32, (*p as usize / w) as f32))
        });
        if let Some(ci) = comp {
            let idx: Vec<usize> = conns.iter().enumerate().filter(|(_, c)| c.comp == ci).map(|(i, _)| i).collect();
            if idx.len() == 1 && b.text.chars().count() <= 40 {
                conns[idx[0]].label = b.text.replace('\n', " ");
                used_labels.push(b.id);
            } else if !idx.is_empty() {
                // label on a branching line: attach it to the branch whose path runs through it
                let (bx, by) = ((b.rect[0] + b.rect[2]) * 0.5, (b.rect[1] + b.rect[3]) * 0.5);
                let lp = eframe::egui::pos2(bx, by);
                let score = |k: usize| -> f32 {
                    let (s, t) = (conns[k].points[0], conns[k].points[1]);
                    let p = |x: f32, y: f32| eframe::egui::pos2(x, y);
                    let h = crate::geometry::dist_to_polyline(lp, &[p(s[0], s[1]), p(s[0], by), p(t[0], by), p(t[0], t[1])]);
                    let v = crate::geometry::dist_to_polyline(lp, &[p(s[0], s[1]), p(bx, s[1]), p(bx, t[1]), p(t[0], t[1])]);
                    h.min(v) * 4.0 + ((t[0] - bx).powi(2) + (t[1] - by).powi(2)).sqrt()
                };
                if let Some(&k) = idx.iter().filter(|k| conns[**k].label.is_empty()).min_by(|a, b2| score(**a).partial_cmp(&score(**b2)).unwrap()) {
                    if b.text.chars().count() <= 40 {
                        conns[k].label = b.text.replace('\n', " ");
                        used_labels.push(b.id);
                    }
                }
            }
        }
    }
    rec.blocks.retain(|b| !used_labels.contains(&b.id));
    let mut nid = rec.next_id();
    for c in conns.iter_mut() {
        c.id = nid;
        nid += 1;
    }
    rec.conns = conns;
    let vertical = rec
        .conns
        .iter()
        .filter(|c| {
            let (a, b) = (rec.block(c.from).map(|b| b.rect).unwrap_or_default(), rec.block(c.to).map(|b| b.rect).unwrap_or_default());
            b[1] >= a[3] - 4.0
        })
        .count();
    rec.looks_like_org = votes.0 >= votes.1 && vertical * 10 >= rec.conns.len() * 6;
    rec.log.push(format!(
        "{} blocks, {} connectors, {} loose fragments, line width {:.1}px",
        rec.blocks.len(),
        rec.conns.len(),
        rec.fragments.len(),
        thick
    ));
    rec
}

// ---------------------------------------------------------------- org field guessing

const JOB_WORDS: &[&str] = &[
    "direttore", "direttrice", "direzione", "responsabile", "manager", "capo", "presidente", "vicepresidente", "amministratore",
    "delegato", "ceo", "cfo", "coo", "cto", "cio", "hr", "head", "director", "chief", "officer", "supervisor", "coordinatore",
    "coordinatrice", "assistente", "assistant", "segreteria", "segretario", "segretaria", "ufficio", "reparto", "area",
    "dipartimento", "department", "team", "lead", "leader", "ingegnere", "engineer", "tecnico", "technician", "operaio",
    "operatore", "addetto", "addetta", "analista", "analyst", "specialist", "specialista", "consulente", "consultant",
    "amministrazione", "produzione", "production", "qualità", "qualita", "quality", "logistica", "logistics", "acquisti",
    "purchasing", "vendite", "sales", "marketing", "finance", "finanza", "ricerca", "sviluppo", "legal", "legale",
    "commerciale", "magazzino", "warehouse", "manutenzione", "maintenance", "sicurezza", "safety", "personale", "risorse",
    "umane", "human", "resources", "contabilità", "accounting", "controller", "board", "consiglio", "general", "generale",
    "operations", "operativo", "project", "progetto", "planner", "buyer", "it", "sistemi", "informativi", "support",
    "supporto", "service", "servizi", "customer", "clienti", "export", "plant", "stabilimento", "turno", "shift",
    "divisione", "division", "funzione", "unit", "unità", "staff", "stagista", "intern", "junior", "senior",
];

const DEPT_WORDS: &[&str] = &[
    "ufficio", "reparto", "area", "dipartimento", "department", "dept", "divisione", "division", "team", "funzione", "unit", "unità",
    "servizio", "direzione",
];

fn words_lower(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '&').filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

pub fn looks_like_name(s: &str) -> bool {
    let ws: Vec<&str> = s.split_whitespace().collect();
    if ws.len() < 2 || ws.len() > 4 || s.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    if words_lower(s).iter().any(|w| JOB_WORDS.contains(&w.as_str())) {
        return false;
    }
    ws.iter().all(|w| {
        let mut ch = w.chars();
        match ch.next() {
            Some(c) if c.is_uppercase() => {
                let rest: String = ch.collect();
                rest.is_empty()
                    || rest.chars().all(|c| c.is_lowercase() || c == '\'' || c == '.' || c == '-')
                    || w.chars().all(|c| c.is_uppercase() || c == '\'')
            }
            _ => ["de", "di", "da", "del", "della", "van", "von", "la", "lo"].contains(&w.to_lowercase().as_str()),
        }
    })
}

/// Split recognised text into org-chart fields: (title, name, department, contact, rest).
pub fn guess_org_fields(text: &str) -> (String, String, String, String, String) {
    let (mut title, mut name, mut dept, mut contact) = (String::new(), String::new(), String::new(), String::new());
    let mut rest = Vec::new();
    for line in text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        let lw = words_lower(line);
        let is_contact = line.contains('@')
            || lw.iter().any(|w| ["tel", "int", "ext", "interno", "phone", "cell"].contains(&w.as_str()))
            || line.chars().filter(|c| c.is_ascii_digit()).count() >= 3;
        if is_contact && contact.is_empty() {
            contact = line.to_string();
        } else if name.is_empty() && looks_like_name(line) {
            name = line.to_string();
        } else if dept.is_empty() && !title.is_empty() && lw.first().map(|w| DEPT_WORDS.contains(&w.as_str())).unwrap_or(false) {
            dept = line.to_string();
        } else if title.is_empty() {
            title = line.to_string();
        } else if dept.is_empty() && lw.iter().any(|w| DEPT_WORDS.contains(&w.as_str())) {
            dept = line.to_string();
        } else {
            rest.push(line.to_string());
        }
    }
    (title, name, dept, contact, rest.join("\n"))
}
