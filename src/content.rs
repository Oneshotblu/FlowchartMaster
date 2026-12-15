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
    /// Top-left of the line box when laid out with the measuring font.
    pub pos: Pos2,
    pub width: f32,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Rgba,
    pub family: String,
    /// How the line is aligned and the x it is aligned to (left edge, centre or
    /// right edge of the text area). Renderers place the line from this with
    /// the width of their own font, so centred text stays centred whatever the
    /// font, zoom or rounding.
    pub align: HAlign,
    pub anchor_x: f32,
}

pub struct NodeContent {
    pub lines: Vec<TextLine>,
    pub photo: Option<Rect>,
    pub icon: Option<Rect>,
    /// Height of the text block and the space it has to fit in.
    pub text_h: f32,
    pub area: Rect,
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

/// What is written inside a block, one single-line paragraph per line.
pub fn paragraphs(n: &Node, labels: &Labels) -> Vec<Para> {
    let st = &n.style;
    let mut v = Vec::new();
    // a field may hold several lines: keep them, drop empty ones and stray spaces
    fn add(v: &mut Vec<Para>, text: &str, size: f32, bold: bool, italic: bool, color: Rgba) {
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            v.push(Para { text: l.to_string(), size, bold, italic, color });
        }
    }
    if let Some(o) = &n.org {
        let sub = crate::util::mix(st.text_color, st.fill, 0.3);
        let sh = o.shown();
        let k = st.font_size;
        if sh.title {
            add(&mut v, &o.title, k, true, st.italic, st.text_color);
        }
        if sh.name {
            if o.status == PositionStatus::Vacant && o.name.trim().is_empty() {
                if !sh.status {
                    v.push(Para { text: labels.vacant.clone(), size: k * 0.92, bold: false, italic: true, color: sub });
                }
            } else if !o.name.trim().is_empty() {
                let mut name = o.name.trim().to_string();
                if o.status == PositionStatus::Temporary && !sh.status {
                    name.push_str(&format!(" ({})", labels.temporary));
                }
                add(&mut v, &name, k * 0.95, st.bold, st.italic, st.text_color);
            }
        }
        if sh.department {
            add(&mut v, &o.department, k * 0.82, false, false, sub);
        }
        if sh.area {
            add(&mut v, &o.area, k * 0.82, false, false, sub);
        }
        if sh.manager {
            add(&mut v, &o.manager, k * 0.8, false, false, sub);
        }
        if sh.description {
            add(&mut v, &o.description, k * 0.78, false, false, sub);
        }
        if sh.responsibilities {
            add(&mut v, &o.responsibilities, k * 0.78, false, false, sub);
        }
        if sh.contact {
            add(&mut v, &o.contact, k * 0.78, false, false, sub);
        }
        if sh.employment {
            add(&mut v, &o.employment, k * 0.78, false, false, sub);
        }
        if sh.status {
            let label = match o.status {
                PositionStatus::Occupied => crate::i18n::t("org.occupied"),
                PositionStatus::Vacant => crate::i18n::t("org.vacant"),
                PositionStatus::Temporary => crate::i18n::t("org.temporary"),
            };
            v.push(Para { text: label.to_string(), size: k * 0.8, bold: false, italic: true, color: sub });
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
        // centred text keeps the same room on the icon's other side, so it stays centred in the
        // block; in a block too narrow for that it is centred in what the icon leaves
        let off = s + 6.0;
        let mirror = st.h_align == HAlign::Center && area.width() - 2.0 * off >= 40.0f32.max(0.65 * (area.width() - off));
        match st.icon_pos {
            IconPos::Left => {
                let r = Rect::from_min_size(pos2(area.left(), area.center().y - s * 0.5), vec2(s, s));
                icon = Some(r);
                area.min.x += off;
                if mirror {
                    area.max.x -= off;
                }
            }
            IconPos::Right => {
                let r = Rect::from_min_size(pos2(area.right() - s, area.center().y - s * 0.5), vec2(s, s));
                icon = Some(r);
                area.max.x -= off;
                if mirror {
                    area.min.x += off;
                }
            }
            IconPos::Top => {
                let r = Rect::from_min_size(pos2(area.center().x - s * 0.5, area.top()), vec2(s, s));
                icon = Some(r);
                area.min.y += s + 4.0;
            }
        }
    }
    if area.width() < 4.0 {
        let c = area.center().x;
        area.min.x = c - 2.0;
        area.max.x = c + 2.0;
    }
    let anchor_x = match st.h_align {
        HAlign::Left => area.left(),
        HAlign::Center => area.center().x,
        HAlign::Right => area.right(),
    };
    let paras = paragraphs(n, labels);
    let mut lines: Vec<TextLine> = Vec::new();
    let mut total_h = 0.0;
    for p in &paras {
        let line = |text: String, width: f32| TextLine {
            text,
            pos: Pos2::ZERO,
            width,
            size: p.size,
            bold: p.bold,
            italic: p.italic,
            color: p.color,
            family: st.font_family.clone(),
            align: st.h_align,
            anchor_x,
        };
        if p.text.trim().is_empty() {
            total_h += p.size * LINE_H;
            lines.push(line(String::new(), 0.0));
            continue;
        }
        for (t, w) in m.wrap(&p.text, &st.font_family, p.size, p.bold, area.width()) {
            // spaces at the ends of a line would shift it off its alignment
            lines.push(line(t.trim().to_string(), w));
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
        let x = match l.align {
            HAlign::Left => area.left(),
            HAlign::Center => area.center().x - l.width * 0.5,
            HAlign::Right => area.right() - l.width,
        };
        l.pos = pos2(x, y);
        y += l.size * LINE_H;
    }
    lines.retain(|l| !l.text.is_empty());
    NodeContent { lines, photo, icon, text_h: total_h, area }
}

/// Height `n` needs for its text not to be cut (never less than its own height).
/// Containers keep theirs: their text sits in the header.
pub fn fit_height(n: &Node, m: &dyn Measure, labels: &Labels) -> f32 {
    if n.shape.is_container() {
        return n.h;
    }
    let mut t = n.clone();
    for _ in 0..6 {
        let c = layout_node(&t, m, labels);
        let over = c.text_h - c.area.height();
        if over <= 0.5 {
            break;
        }
        // how much of one extra unit of height reaches the text area (the shape may inset it)
        let mut probe = t.clone();
        probe.h += 10.0;
        let slope = ((layout_node(&probe, m, labels).area.height() - c.area.height()) / 10.0).clamp(0.2, 1.0);
        t.h += over / slope + 0.5;
    }
    t.h.ceil().clamp(n.h, n.h.max(4000.0))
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
    // spaces at the ends of the text would count in the line's width and push it off its alignment
    for word in text.trim().split(' ') {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> Labels {
        Labels { vacant: "VACANT".into(), temporary: "interim".into() }
    }

    fn card(org: OrgData) -> Node {
        Node { shape: ShapeKind::OrgCard, w: 190.0, h: 76.0, org: Some(org), ..Default::default() }
    }

    fn texts(n: &Node) -> Vec<String> {
        paragraphs(n, &labels()).into_iter().map(|p| p.text).collect()
    }

    #[test]
    fn default_shows_role_name_and_department() {
        let n = card(OrgData { title: "Boss".into(), name: "Ann".into(), department: "Sales".into(), contact: "123".into(), area: "North".into(), ..Default::default() });
        assert_eq!(texts(&n), ["Boss", "Ann", "Sales"]);
    }

    #[test]
    fn ticked_fields_appear_in_panel_order_and_keep_line_breaks() {
        let o = OrgData {
            title: "Head of\nSales".into(),
            name: "Ann".into(),
            area: "North".into(),
            manager: "Zed".into(),
            description: "d".into(),
            responsibilities: "r".into(),
            contact: "123".into(),
            employment: "Permanent".into(),
            status: PositionStatus::Temporary,
            show: Some(OrgShow {
                title: true,
                name: true,
                department: false,
                area: true,
                manager: true,
                description: true,
                responsibilities: true,
                contact: true,
                employment: true,
                status: true,
            }),
            ..Default::default()
        };
        let n = card(o);
        let t = texts(&n);
        assert_eq!(t[..3], ["Head of", "Sales", "Ann"]);
        assert_eq!(t[3..], ["North", "Zed", "d", "r", "123", "Permanent", crate::i18n::t("org.temporary")]);
    }

    #[test]
    fn old_files_map_show_department_and_contact() {
        let o: OrgData = serde_json::from_str(r#"{"title":"T","name":"N","department":"D","contact":"C","show_department":false,"show_contact":true}"#).unwrap();
        assert!(o.show.is_none());
        let s = o.shown();
        assert!(s.title && s.name && !s.department && s.contact && !s.area);
        // and an explicit choice survives a save/load round trip
        let mut o2 = o.clone();
        o2.show = Some(OrgShow { area: true, ..OrgShow::default() });
        let back: OrgData = serde_json::from_str(&serde_json::to_string(&o2).unwrap()).unwrap();
        assert_eq!(back.shown(), o2.shown());
    }

    #[test]
    fn centred_lines_are_centred_in_the_block_even_with_an_icon() {
        let m = ApproxMeasure;
        for icon in [None, Some("person".to_string())] {
            let mut n = card(OrgData { title: "Chief Executive Officer".into(), name: "Ann Lee".into(), ..Default::default() });
            n.icon = icon.clone();
            n.x = 40.0;
            let c = layout_node(&n, &m, &labels());
            assert!(!c.lines.is_empty());
            for l in &c.lines {
                let mid = l.pos.x + l.width * 0.5;
                assert!((mid - (n.x + n.w * 0.5)).abs() < 0.01, "line {:?} centre {} (icon {:?})", l.text, mid, icon);
                assert!((l.anchor_x - (n.x + n.w * 0.5)).abs() < 0.01);
            }
        }
    }

    #[test]
    fn narrow_block_with_icon_keeps_a_usable_text_width() {
        let n = Node { text: "Hello world".into(), w: 100.0, h: 60.0, icon: Some("person".into()), ..Default::default() };
        let c = layout_node(&n, &ApproxMeasure, &labels());
        assert!(c.area.width() >= 40.0, "text area only {} wide", c.area.width());
    }

    #[test]
    fn left_and_right_alignment_use_the_text_area_edges() {
        let m = ApproxMeasure;
        for (a, left) in [(HAlign::Left, true), (HAlign::Right, false)] {
            let mut n = Node { text: "Hello world".into(), w: 200.0, h: 60.0, ..Default::default() };
            n.style.h_align = a;
            let c = layout_node(&n, &m, &labels());
            let l = &c.lines[0];
            if left {
                assert!((l.pos.x - c.area.left()).abs() < 0.01);
            } else {
                assert!((l.pos.x + l.width - c.area.right()).abs() < 0.01);
            }
        }
    }

    #[test]
    fn spaces_at_line_ends_do_not_count() {
        let n = Node { text: "  padded  ".into(), w: 200.0, h: 60.0, ..Default::default() };
        let c = layout_node(&n, &ApproxMeasure, &labels());
        assert_eq!(c.lines[0].text, "padded");
    }

    #[test]
    fn block_grows_only_when_the_text_needs_it() {
        let m = ApproxMeasure;
        let o = OrgData {
            title: "Role".into(),
            name: "Name".into(),
            description: "one\ntwo\nthree\nfour".into(),
            show: Some(OrgShow { description: true, ..OrgShow::default() }),
            ..Default::default()
        };
        let n = card(o);
        let h = fit_height(&n, &m, &labels());
        assert!(h > n.h, "grew from {} to {}", n.h, h);
        let mut grown = n.clone();
        grown.h = h;
        let c = layout_node(&grown, &m, &labels());
        assert!(c.text_h <= c.area.height() + 0.5);
        // the same block with only role and name fits already, and never shrinks
        let small = card(OrgData { title: "Role".into(), name: "Name".into(), ..Default::default() });
        assert_eq!(fit_height(&small, &m, &labels()), small.h);
        let mut tall = small.clone();
        tall.h = 200.0;
        assert_eq!(fit_height(&tall, &m, &labels()), 200.0);
    }
}
