//! Lays out what goes inside a node (text lines, photo, icon) so every
//! renderer (canvas, SVG, PDF, PNG, PowerPoint) places it identically.

use crate::geometry::{shape_geom, HEADER_H};
use crate::model::*;
use eframe::egui::{pos2, vec2, Pos2, Rect};

pub trait Measure {
    /// Wrap `text` (single paragraph) into lines no wider than `max_w`; returns (line, width).
    fn wrap(&self, text: &str, family: &str, size: f32, bold: bool, max_w: f32) -> Vec<(String, f32)>;
}

#[derive(Clone, Debug)]
pub struct TextLine {
    pub text: String,
    /// Top-left of the line box.
    pub pos: Pos2,
    pub width: f32,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Rgba,
    pub family: String,
}

pub struct NodeContent {
    pub lines: Vec<TextLine>,
    pub photo: Option<Rect>,
    pub icon: Option<Rect>,
}

pub struct Labels {
    pub vacant: String,
    pub temporary: String,
}

pub struct Para {
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Rgba,
}

pub const LINE_H: f32 = 1.28;

pub fn paragraphs(n: &Node, labels: &Labels) -> Vec<Para> {
    let st = &n.style;
    let mut v = Vec::new();
    if let Some(o) = &n.org {
        let sub = crate::util::mix(st.text_color, st.fill, 0.3);
        if !o.title.is_empty() {
            v.push(Para { text: o.title.clone(), size: st.font_size, bold: true, italic: st.italic, color: st.text_color });
        }
        if o.status == PositionStatus::Vacant && o.name.trim().is_empty() {
            v.push(Para { text: labels.vacant.clone(), size: st.font_size * 0.92, bold: false, italic: true, color: sub });
        } else if !o.name.is_empty() {
            let mut name = o.name.clone();
            if o.status == PositionStatus::Temporary {
                name.push_str(&format!(" ({})", labels.temporary));
            }
            v.push(Para { text: name, size: st.font_size * 0.95, bold: st.bold, italic: st.italic, color: st.text_color });
        }
        if o.show_department && !o.department.is_empty() {
            v.push(Para { text: o.department.clone(), size: st.font_size * 0.82, bold: false, italic: false, color: sub });
        }
        if o.show_contact && !o.contact.is_empty() {
            v.push(Para { text: o.contact.clone(), size: st.font_size * 0.78, bold: false, italic: false, color: sub });
        }
        if v.is_empty() && !n.text.is_empty() {
            for l in n.text.lines() {
                v.push(Para { text: l.to_string(), size: st.font_size, bold: st.bold, italic: st.italic, color: st.text_color });
            }
        }
    } else {
        for l in n.text.split('\n') {
            v.push(Para { text: l.to_string(), size: st.font_size, bold: st.bold, italic: st.italic, color: st.text_color });
        }
    }
    v
}

pub fn layout_node(n: &Node, m: &dyn Measure, labels: &Labels) -> NodeContent {
    let st = &n.style;
    let g = shape_geom(n);
    let mut area = g.text_rect.shrink(st.padding.min(g.text_rect.width() * 0.3).min(g.text_rect.height() * 0.3));
    if n.shape == ShapeKind::OrgCard {
        area.min.y += 4.0;
    }
    let mut photo = None;
    let mut icon = None;
    if n.photo.is_some() {
        let s = (n.h - 2.0 * st.padding - 6.0).clamp(16.0, 64.0).min(n.w * 0.35);
        let r = Rect::from_min_size(pos2(n.x + st.padding + 2.0, n.y + (n.h - s) * 0.5 + 2.0), vec2(s, s));
        photo = Some(r);
        area.min.x = area.min.x.max(r.right() + 8.0);
    }
    if n.icon.is_some() {
        let s = (st.font_size * 1.7).clamp(12.0, 40.0).min(area.height().max(12.0)).min(area.width() * 0.4);
        match st.icon_pos {
            IconPos::Left => {
                let r = Rect::from_min_size(pos2(area.left(), area.center().y - s * 0.5), vec2(s, s));
                icon = Some(r);
                area.min.x += s + 6.0;
            }
            IconPos::Right => {
                let r = Rect::from_min_size(pos2(area.right() - s, area.center().y - s * 0.5), vec2(s, s));
                icon = Some(r);
                area.max.x -= s + 6.0;
            }
            IconPos::Top => {
                let r = Rect::from_min_size(pos2(area.center().x - s * 0.5, area.top()), vec2(s, s));
                icon = Some(r);
                area.min.y += s + 4.0;
            }
        }
    }
    if area.width() < 4.0 {
        area.max.x = area.min.x + 4.0;
    }
    let paras = paragraphs(n, labels);
    let mut lines: Vec<TextLine> = Vec::new();
    let mut total_h = 0.0;
    for p in &paras {
        if p.text.is_empty() {
            total_h += p.size * LINE_H;
            lines.push(TextLine {
                text: String::new(),
                pos: Pos2::ZERO,
                width: 0.0,
                size: p.size,
                bold: p.bold,
                italic: p.italic,
                color: p.color,
                family: st.font_family.clone(),
            });
            continue;
        }
        for (t, w) in m.wrap(&p.text, &st.font_family, p.size, p.bold, area.width()) {
            lines.push(TextLine {
                text: t,
                pos: Pos2::ZERO,
                width: w,
                size: p.size,
                bold: p.bold,
                italic: p.italic,
                color: p.color,
                family: st.font_family.clone(),
            });
            total_h += p.size * LINE_H;
        }
    }
    let valign = if n.shape.is_container() { VAlign::Middle } else { st.v_align };
    let mut y = match valign {
        VAlign::Top => area.top(),
        VAlign::Middle => area.center().y - total_h * 0.5,
        VAlign::Bottom => area.bottom() - total_h,
    };
    if n.shape.is_container() {
        y = n.y + (HEADER_H.min(n.h * 0.5) - total_h) * 0.5;
    }
    for l in lines.iter_mut() {
        let x = match st.h_align {
            HAlign::Left => area.left(),
            HAlign::Center => area.center().x - l.width * 0.5,
            HAlign::Right => area.right() - l.width,
        };
        l.pos = pos2(x, y);
        y += l.size * LINE_H;
    }
    lines.retain(|l| !l.text.is_empty());
    NodeContent { lines, photo, icon }
}

/// A simple width estimator (Helvetica metrics) used where no GUI font system exists.
pub struct ApproxMeasure;

pub fn helvetica_width(c: char) -> f32 {
    let w = match c {
        ' ' | '!' | ',' | '.' | '/' | ':' | ';' | 'I' | '[' | '\\' | ']' | 'f' | 't' => 278,
        '"' => 355,
        '\'' => 191,
        '(' | ')' | '-' | '`' | 'r' => 333,
        '*' => 389,
        '+' | '<' | '=' | '>' | '~' => 584,
        '%' => 889,
        '&' | 'A' | 'B' | 'E' | 'K' | 'P' | 'S' | 'V' | 'X' | 'Y' => 667,
        '@' => 1015,
        'C' | 'D' | 'H' | 'N' | 'R' | 'U' => 722,
        'F' | 'T' | 'Z' => 611,
        'G' | 'O' | 'Q' => 778,
        'J' => 500,
        'L' => 556,
        'M' | 'm' => 833,
        'W' => 944,
        '^' => 469,
        'c' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' => 500,
        'i' | 'j' | 'l' => 222,
        'w' => 722,
        '{' | '}' => 334,
        '|' => 260,
        'à' | 'è' | 'é' | 'ò' | 'ù' | 'a' | 'b' | 'd' | 'e' | 'g' | 'h' | 'n' | 'o' | 'p' | 'q' | 'u' => 556,
        'ì' | 'í' => 278,
        c if c.is_ascii_digit() => 556,
        c if c.is_uppercase() => 700,
        _ => 556,
    };
    w as f32 / 1000.0
}

pub fn approx_text_width(s: &str, size: f32, bold: bool) -> f32 {
    let k = if bold { 1.06 } else { 1.0 };
    s.chars().map(helvetica_width).sum::<f32>() * size * k
}

impl Measure for ApproxMeasure {
    fn wrap(&self, text: &str, _family: &str, size: f32, bold: bool, max_w: f32) -> Vec<(String, f32)> {
        greedy_wrap(text, max_w, |s| approx_text_width(s, size, bold))
    }
}

pub fn greedy_wrap(text: &str, max_w: f32, width: impl Fn(&str) -> f32) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{} {}", cur, word) };
        if width(&cand) <= max_w || cur.is_empty() {
            cur = cand;
        } else {
            let w = width(&cur);
            out.push((std::mem::take(&mut cur), w));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() || out.is_empty() {
        let w = width(&cur);
        out.push((cur, w));
    }
    out
}
