//! PowerPoint (PPTX) export with native shapes, CSV employee lists (import and
//! export) and SVG import (lossless for ORGANIGRAM SVGs, best effort otherwise).

use crate::content::{paragraphs, Labels};
use crate::export_svg::export_bounds;
use crate::geometry::*;
use crate::model::*;
use crate::util::xml_escape;
use std::fmt::Write as _;
use std::io::Write as _;

// ------------------------------------------------------------------ PPTX

const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";

fn hex6(c: Rgba) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn prst(shape: ShapeKind) -> Option<&'static str> {
    Some(match shape {
        ShapeKind::Rect | ShapeKind::Swimlane | ShapeKind::Text => "rect",
        ShapeKind::Rounded | ShapeKind::OrgCard | ShapeKind::Container => "roundRect",
        ShapeKind::Ellipse => "ellipse",
        ShapeKind::Diamond => "diamond",
        ShapeKind::Hexagon => "hexagon",
        ShapeKind::Octagon => "octagon",
        ShapeKind::Parallelogram => "parallelogram",
        ShapeKind::Document => "flowChartDocument",
        ShapeKind::Database => "can",
        ShapeKind::Terminal => "flowChartTerminator",
        ShapeKind::Triangle => "triangle",
        ShapeKind::Note => "foldedCorner",
        ShapeKind::Subroutine => "flowChartPredefinedProcess",
        ShapeKind::Star => "star5",
        ShapeKind::Freeform => return None,
    })
}

fn dash_name(d: Dash) -> &'static str {
    match d {
        Dash::Solid | Dash::Double => "solid",
        Dash::Dashed => "dash",
        Dash::Dotted => "sysDot",
        Dash::LongDash => "lgDash",
        Dash::DashDot => "dashDot",
        Dash::DashDotDot => "lgDashDotDot",
        Dash::ShortDash => "sysDash",
        Dash::SparseDot => "dot",
    }
}

fn arrow_name(a: ArrowKind) -> &'static str {
    match a {
        ArrowKind::None | ArrowKind::Bar => "none",
        ArrowKind::Arrow => "triangle",
        ArrowKind::Open => "arrow",
        ArrowKind::Diamond | ArrowKind::OpenDiamond => "diamond",
        ArrowKind::Circle | ArrowKind::OpenCircle => "oval",
    }
}

fn slide_xml(d: &Diagram, labels: &Labels, sw: i64, sh: i64) -> String {
    let b = export_bounds(d, None);
    let k = ((sw as f32) / b.width()).min(sh as f32 / b.height());
    let ox = (sw as f32 - b.width() * k) * 0.5;
    let oy = (sh as f32 - b.height() * k) * 0.5;
    let emu = |x: f32, y: f32| -> (i64, i64) { ((ox + (x - b.left()) * k) as i64, (oy + (y - b.top()) * k) as i64) };
    let pt_per_unit = k / 12700.0;
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sld {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>",
        hex6(d.background)
    );
    let mut sid = 2;
    let mut order: Vec<&Node> = d.nodes.iter().filter(|n| n.shape.is_container()).collect();
    let others: Vec<&Node> = d.nodes.iter().filter(|n| !n.shape.is_container()).collect();
    // connectors first (behind blocks)
    for e in &d.edges {
        let Some(pts) = route_edge(d, e) else { continue };
        let minx = pts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let miny = pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let maxx = pts.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        let maxy = pts.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let (x, y) = emu(minx, miny);
        let (x2, y2) = emu(maxx, maxy);
        let (cw, ch) = ((x2 - x).max(1), (y2 - y).max(1));
        let mut path = String::new();
        for (i, p) in pts.iter().enumerate() {
            let (px, py) = emu(p.x, p.y);
            let _ = write!(path, "<a:{}><a:pt x=\"{}\" y=\"{}\"/></a:{}>", if i == 0 { "moveTo" } else { "lnTo" }, px - x, py - y, if i == 0 { "moveTo" } else { "lnTo" });
        }
        let _ = write!(
            s,
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{sid}\" name=\"Connector {sid}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cw}\" cy=\"{ch}\"/></a:xfrm><a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{cw}\" h=\"{ch}\" fill=\"none\">{path}</a:path></a:pathLst></a:custGeom><a:noFill/><a:ln w=\"{}\"{}><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:prstDash val=\"{}\"/><a:headEnd type=\"{}\"/><a:tailEnd type=\"{}\"/></a:ln></p:spPr></p:sp>",
            (e.width * if e.dash == Dash::Double { 3.0 } else { 1.0 } * k) as i64,
            if e.dash == Dash::Double { " cmpd=\"dbl\"" } else { "" },
            hex6(e.color),
            dash_name(e.dash),
            arrow_name(e.start_arrow),
            arrow_name(e.end_arrow)
        );
        sid += 1;
    }
    order.extend(others);
    for n in order {
        let st = &n.style;
        let (x, y) = emu(n.x, n.y);
        let (cw, ch) = (((n.w * k) as i64).max(1), ((n.h * k) as i64).max(1));
        let geom = match prst(n.shape) {
            Some(p) => {
                let adj = if p == "roundRect" {
                    let a = (st.corner_radius / n.w.min(n.h) * 100000.0).clamp(0.0, 50000.0) as i64;
                    format!("<a:avLst><a:gd name=\"adj\" fmla=\"val {}\"/></a:avLst>", a)
                } else {
                    "<a:avLst/>".to_string()
                };
                format!("<a:prstGeom prst=\"{}\">{}</a:prstGeom>", p, adj)
            }
            None => {
                let g = shape_geom(n);
                let mut path = String::new();
                for (i, p) in g.outline.iter().enumerate() {
                    let (px, py) = emu(p.x, p.y);
                    let tag = if i == 0 { "moveTo" } else { "lnTo" };
                    let _ = write!(path, "<a:{tag}><a:pt x=\"{}\" y=\"{}\"/></a:{tag}>", px - x, py - y);
                }
                format!("<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{cw}\" h=\"{ch}\">{path}<a:close/></a:path></a:pathLst></a:custGeom>")
            }
        };
        let fill = if n.shape == ShapeKind::Text {
            "<a:noFill/>".to_string()
        } else {
            let alpha = (st.opacity * st.fill[3] as f32 / 255.0 * 100000.0) as i64;
            format!("<a:solidFill><a:srgbClr val=\"{}\"><a:alpha val=\"{}\"/></a:srgbClr></a:solidFill>", hex6(st.fill), alpha)
        };
        let line = if n.shape == ShapeKind::Text || st.border_width <= 0.0 {
            "<a:ln><a:noFill/></a:ln>".to_string()
        } else {
            format!(
                "<a:ln w=\"{}\"{}><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:prstDash val=\"{}\"/>{}</a:ln>",
                (st.border_width * if st.border_dash == Dash::Double { 3.0 } else { 1.0 } * k) as i64,
                if st.border_dash == Dash::Double { " cmpd=\"dbl\"" } else { "" },
                hex6(st.border),
                dash_name(st.border_dash),
                // squared blocks keep sharp corners
                if st.corner_radius <= 0.5 { "<a:miter lim=\"800000\"/>" } else { "" }
            )
        };
        let effect = if st.shadow {
            "<a:effectLst><a:outerShdw blurRad=\"38100\" dist=\"38100\" dir=\"2700000\" algn=\"tl\" rotWithShape=\"0\"><a:prstClr val=\"black\"><a:alpha val=\"35000\"/></a:prstClr></a:outerShdw></a:effectLst>"
        } else {
            ""
        };
        let algn = match st.h_align {
            HAlign::Left => "l",
            HAlign::Center => "ctr",
            HAlign::Right => "r",
        };
        let anchor = if n.shape.is_container() {
            "t"
        } else {
            match st.v_align {
                VAlign::Top => "t",
                VAlign::Middle => "ctr",
                VAlign::Bottom => "b",
            }
        };
        let font = match st.font_family.as_str() {
            "Sans" => "Segoe UI",
            "Serif" => "Times New Roman",
            "Mono" => "Consolas",
            f => f,
        };
        let mut paras = String::new();
        for p in paragraphs(n, labels) {
            let sz = ((p.size * pt_per_unit) * 100.0).round().max(100.0) as i64;
            let _ = write!(
                paras,
                "<a:p><a:pPr algn=\"{}\"/><a:r><a:rPr lang=\"it-IT\" sz=\"{}\" b=\"{}\" i=\"{}\" dirty=\"0\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:latin typeface=\"{}\"/></a:rPr><a:t>{}</a:t></a:r></a:p>",
                algn,
                sz,
                p.bold as u8,
                p.italic as u8,
                hex6(p.color),
                xml_escape(font),
                xml_escape(&p.text)
            );
        }
        if paras.is_empty() {
            paras.push_str("<a:p><a:endParaRPr lang=\"it-IT\"/></a:p>");
        }
        let ins = (st.padding * k) as i64;
        let _ = write!(
            s,
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{sid}\" name=\"Block {}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cw}\" cy=\"{ch}\"/></a:xfrm>{geom}{fill}{line}{effect}</p:spPr><p:txBody><a:bodyPr wrap=\"square\" lIns=\"{ins}\" tIns=\"{ins}\" rIns=\"{ins}\" bIns=\"{ins}\" anchor=\"{anchor}\"><a:normAutofit/></a:bodyPr><a:lstStyle/>{paras}</p:txBody></p:sp>",
            n.id
        );
        sid += 1;
    }
    s.push_str("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>");
    s
}

const THEME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Organigram"><a:themeElements><a:clrScheme name="Organigram"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1F3864"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2><a:accent1><a:srgbClr val="1F5EA0"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2><a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4><a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="Organigram"><a:majorFont><a:latin typeface="Segoe UI"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Segoe UI"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Organigram"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="6350"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#;

pub fn export_pptx(diagrams: &[&Diagram], labels: &Labels, path: &std::path::Path) -> Result<(), String> {
    let (sw, sh) = (12_192_000i64, 6_858_000i64);
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, data: &str| -> Result<(), String> {
        z.start_file(name, opt).map_err(|e| e.to_string())?;
        z.write_all(data.as_bytes()).map_err(|e| e.to_string())
    };
    let n = diagrams.len();
    let mut ct = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>");
    for i in 1..=n {
        let _ = write!(ct, "<Override PartName=\"/ppt/slides/slide{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>", i);
    }
    ct.push_str("</Types>");
    put("[Content_Types].xml", &ct)?;
    put("_rels/.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>")?;
    let mut pres = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:presentation {NS} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>");
    let mut prels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>");
    for i in 1..=n {
        let _ = write!(pres, "<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 255 + i, i + 2);
        let _ = write!(prels, "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{}.xml\"/>", i + 2, i);
    }
    let _ = write!(pres, "</p:sldIdLst><p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>", sw, sh);
    prels.push_str("</Relationships>");
    put("ppt/presentation.xml", &pres)?;
    put("ppt/_rels/presentation.xml.rels", &prels)?;
    let empty_tree = "<p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree>";
    put(
        "ppt/slideMasters/slideMaster1.xml",
        &format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sldMaster {NS}><p:cSld>{empty_tree}</p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"),
    )?;
    put("ppt/slideMasters/_rels/slideMaster1.xml.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"../theme/theme1.xml\"/></Relationships>")?;
    put(
        "ppt/slideLayouts/slideLayout1.xml",
        &format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sldLayout {NS} type=\"blank\" preserve=\"1\"><p:cSld name=\"Blank\">{empty_tree}</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"),
    )?;
    put("ppt/slideLayouts/_rels/slideLayout1.xml.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/></Relationships>")?;
    put("ppt/theme/theme1.xml", THEME_XML)?;
    for (i, d) in diagrams.iter().enumerate() {
        put(&format!("ppt/slides/slide{}.xml", i + 1), &slide_xml(d, labels, sw, sh))?;
        put(&format!("ppt/slides/_rels/slide{}.xml.rels", i + 1), "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/></Relationships>")?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

// ------------------------------------------------------------------ CSV

const CSV_HEADER: [&str; 12] =
    ["id", "name", "title", "department", "area", "manager_id", "contact", "status", "employment", "description", "responsibilities", "dotted_manager_ids"];

fn csv_field(s: &str, sep: char) -> String {
    if s.contains(sep) || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn export_csv(d: &Diagram, path: &std::path::Path) -> Result<usize, String> {
    let sep = ';';
    let mut s = CSV_HEADER.join(&sep.to_string());
    s.push('\n');
    let mut count = 0;
    for n in d.nodes.iter().filter(|n| n.org.is_some()) {
        let o = n.org.as_ref().unwrap();
        let mgr = d.parent_of(n.id).map(|p| p.to_string()).unwrap_or_default();
        let dotted: Vec<String> = d.edges.iter().filter(|e| e.to == n.id && e.kind == EdgeKind::Functional).map(|e| e.from.to_string()).collect();
        let status = match o.status {
            PositionStatus::Occupied => "occupied",
            PositionStatus::Vacant => "vacant",
            PositionStatus::Temporary => "temporary",
        };
        let row = [
            n.id.to_string(),
            o.name.clone(),
            o.title.clone(),
            o.department.clone(),
            o.area.clone(),
            mgr,
            o.contact.clone(),
            status.to_string(),
            o.employment.clone(),
            o.description.clone(),
            o.responsibilities.clone(),
            dotted.join(" "),
        ];
        s.push_str(&row.iter().map(|f| csv_field(f, sep)).collect::<Vec<_>>().join(&sep.to_string()));
        s.push('\n');
        count += 1;
    }
    // BOM so Excel opens accents correctly
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(s.as_bytes());
    std::fs::write(path, bytes).map_err(|e| e.to_string())?;
    Ok(count)
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let sep = if first.matches(';').count() >= first.matches(',').count() { ';' } else { ',' };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if c != '\r' {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

/// Build an org chart from a CSV employee list. Columns are matched by name
/// (English or Italian); the manager column may hold an id or a name.
pub fn import_csv(text: &str, base_style: &crate::model::Style) -> Result<Diagram, String> {
    let rows = parse_csv(text);
    if rows.len() < 2 {
        return Err("the file has no data rows".into());
    }
    let head: Vec<String> = rows[0].iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| head.iter().position(|h| names.iter().any(|n| h == n || h.starts_with(n)));
    let c_id = col(&["id", "codice", "matricola"]);
    let c_name = col(&["name", "nome", "employee", "dipendente"]);
    let c_title = col(&["title", "ruolo", "role", "job", "qualifica", "posizione"]);
    let c_dept = col(&["department", "reparto", "dept", "ufficio"]);
    let c_area = col(&["area", "functional", "funzione"]);
    let c_mgr = col(&["manager", "responsabile", "capo", "reports", "superiore"]);
    let c_contact = col(&["contact", "contatto", "interno", "ext", "phone", "telefono", "email"]);
    let c_status = col(&["status", "stato"]);
    let c_emp = col(&["employment", "contratto"]);
    let c_desc = col(&["description", "descrizione"]);
    let c_resp = col(&["responsibilities", "responsabilità", "responsabilita"]);
    let c_dotted = col(&["dotted", "funzionale"]);
    if c_name.is_none() && c_title.is_none() {
        return Err("no 'name' or 'title' column found".into());
    }
    let mut d = Diagram::new("Imported org chart", DiagramKind::OrgChart);
    let get = |r: &Vec<String>, c: Option<usize>| c.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
    let mut keys: Vec<(String, String, Id)> = Vec::new(); // (row id, name, node id)
    let mut pending: Vec<(Id, String, String)> = Vec::new();
    for r in rows.iter().skip(1) {
        let status_s = get(r, c_status).to_lowercase();
        let status = if status_s.starts_with("vac") {
            PositionStatus::Vacant
        } else if status_s.starts_with("temp") {
            PositionStatus::Temporary
        } else {
            PositionStatus::Occupied
        };
        let org = OrgData {
            name: get(r, c_name),
            title: get(r, c_title),
            department: get(r, c_dept),
            area: get(r, c_area),
            contact: get(r, c_contact),
            employment: get(r, c_emp),
            description: get(r, c_desc),
            responsibilities: get(r, c_resp),
            status,
            ..Default::default()
        };
        let node = Node { shape: ShapeKind::OrgCard, w: 180.0, h: 74.0, style: base_style.clone(), org: Some(org.clone()), ..Default::default() };
        let id = d.add_node(node);
        keys.push((get(r, c_id), org.name.to_lowercase(), id));
        pending.push((id, get(r, c_mgr), get(r, c_dotted)));
    }
    let find = |k: &str| -> Option<Id> {
        let kl = k.trim().to_lowercase();
        if kl.is_empty() {
            return None;
        }
        keys.iter().find(|(rid, name, _)| (!rid.is_empty() && rid.to_lowercase() == kl) || *name == kl).map(|x| x.2)
    };
    for (id, mgr, dotted) in pending {
        if let Some(m) = find(&mgr) {
            if m != id {
                d.add_edge(Edge { from: m, to: id, kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, ..Default::default() });
            }
        }
        for dm in dotted.split([' ', ',']) {
            if let Some(m) = find(dm) {
                if m != id {
                    d.add_edge(Edge { from: m, to: id, kind: EdgeKind::Functional, dash: Dash::Dashed, end_arrow: ArrowKind::None, ..Default::default() });
                }
            }
        }
    }
    d.sync_managers();
    crate::layout::tree_layout(&mut d, false, None);
    Ok(d)
}

// ------------------------------------------------------------------ SVG import

fn parse_num(s: &str) -> f32 {
    s.trim().trim_end_matches("px").parse().unwrap_or(0.0)
}

fn parse_color(s: Option<&str>) -> Option<Rgba> {
    let s = s?.trim();
    if s == "none" || s.is_empty() {
        return None;
    }
    if let Some(c) = crate::util::parse_hex(s) {
        return Some(c);
    }
    if let Some(inner) = s.strip_prefix("rgb(").and_then(|x| x.strip_suffix(')')) {
        let v: Vec<u8> = inner.split(',').map(|x| x.trim().parse().unwrap_or(0)).collect();
        if v.len() == 3 {
            return Some([v[0], v[1], v[2], 255]);
        }
    }
    Some(match s {
        "black" => [0, 0, 0, 255],
        "white" => [255, 255, 255, 255],
        "red" => [220, 30, 30, 255],
        "blue" => [30, 60, 220, 255],
        "green" => [30, 150, 30, 255],
        "gray" | "grey" => [128, 128, 128, 255],
        _ => [120, 120, 120, 255],
    })
}

fn style_attr<'a>(n: &roxmltree::Node<'a, 'a>, name: &str) -> Option<String> {
    if let Some(v) = n.attribute(name) {
        return Some(v.to_string());
    }
    let st = n.attribute("style")?;
    for part in st.split(';') {
        let mut kv = part.splitn(2, ':');
        if kv.next()?.trim() == name {
            return kv.next().map(|v| v.trim().to_string());
        }
    }
    None
}

fn translate_of(n: &roxmltree::Node) -> (f32, f32) {
    let mut tx = 0.0;
    let mut ty = 0.0;
    for a in n.ancestors() {
        if let Some(t) = a.attribute("transform") {
            if let Some(inner) = t.trim().strip_prefix("translate(").and_then(|x| x.split(')').next()) {
                let v: Vec<f32> = inner.split([',', ' ']).filter(|x| !x.is_empty()).map(parse_num).collect();
                tx += v.first().copied().unwrap_or(0.0);
                ty += v.get(1).copied().unwrap_or(0.0);
            } else if let Some(inner) = t.trim().strip_prefix("matrix(").and_then(|x| x.split(')').next()) {
                let v: Vec<f32> = inner.split([',', ' ']).filter(|x| !x.is_empty()).map(parse_num).collect();
                if v.len() == 6 {
                    tx += v[4];
                    ty += v[5];
                }
            }
        }
    }
    (tx, ty)
}

fn path_points(d: &str) -> Vec<[f32; 2]> {
    // supports M/L/H/V (absolute and relative), enough for connectors
    let mut pts = Vec::new();
    let mut cur = [0.0f32, 0.0];
    let mut cmd = 'M';
    let mut nums: Vec<f32> = Vec::new();
    let mut flush = |cmd: char, nums: &mut Vec<f32>, cur: &mut [f32; 2], pts: &mut Vec<[f32; 2]>| {
        match cmd {
            'M' | 'L' => {
                for c in nums.chunks(2) {
                    if c.len() == 2 {
                        *cur = [c[0], c[1]];
                        pts.push(*cur);
                    }
                }
            }
            'm' | 'l' => {
                for c in nums.chunks(2) {
                    if c.len() == 2 {
                        *cur = [cur[0] + c[0], cur[1] + c[1]];
                        pts.push(*cur);
                    }
                }
            }
            'H' => nums.iter().for_each(|x| {
                cur[0] = *x;
                pts.push(*cur)
            }),
            'h' => nums.iter().for_each(|x| {
                cur[0] += *x;
                pts.push(*cur)
            }),
            'V' => nums.iter().for_each(|y| {
                cur[1] = *y;
                pts.push(*cur)
            }),
            'v' => nums.iter().for_each(|y| {
                cur[1] += *y;
                pts.push(*cur)
            }),
            _ => {
                // curves: keep the end point only
                if nums.len() >= 2 {
                    let n = nums.len();
                    if cmd.is_lowercase() {
                        *cur = [cur[0] + nums[n - 2], cur[1] + nums[n - 1]];
                    } else {
                        *cur = [nums[n - 2], nums[n - 1]];
                    }
                    pts.push(*cur);
                }
            }
        }
        nums.clear();
    };
    let mut num = String::new();
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() && ch != 'e' {
            if !num.is_empty() {
                nums.push(num.parse().unwrap_or(0.0));
                num.clear();
            }
            flush(cmd, &mut nums, &mut cur, &mut pts);
            cmd = ch;
        } else if ch == ',' || ch.is_whitespace() || (ch == '-' && !num.is_empty() && !num.ends_with('e')) {
            if !num.is_empty() {
                nums.push(num.parse().unwrap_or(0.0));
                num.clear();
            }
            if ch == '-' {
                num.push(ch);
            }
        } else {
            num.push(ch);
        }
    }
    if !num.is_empty() {
        nums.push(num.parse().unwrap_or(0.0));
    }
    flush(cmd, &mut nums, &mut cur, &mut pts);
    pts
}

/// Import an SVG: returns a project (lossless for ORGANIGRAM SVGs) or a best-effort
/// diagram built from rect/ellipse/polygon/text/line elements.
pub fn import_svg(text: &str) -> Result<Project, String> {
    if let Some(p) = crate::export_svg::embedded_project(text) {
        return Ok(p);
    }
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let mut d = Diagram::new("Imported SVG", DiagramKind::Generic);
    let mut texts: Vec<(f32, f32, String, f32, Rgba)> = Vec::new();
    let mut lines: Vec<(Vec<[f32; 2]>, Rgba, bool, bool)> = Vec::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        let (tx, ty) = translate_of(&n);
        let fill = parse_color(style_attr(&n, "fill").as_deref());
        let stroke = parse_color(style_attr(&n, "stroke").as_deref());
        let sw = style_attr(&n, "stroke-width").map(|s| parse_num(&s)).unwrap_or(1.0);
        let mut style = Style::default();
        if let Some(f) = fill {
            style.fill = f;
            style.text_color = crate::util::contrast_text(f);
        }
        style.border = stroke.unwrap_or(style.fill);
        style.border_width = if stroke.is_some() { sw } else { 0.0 };
        let tag = n.tag_name().name();
        match tag {
            "rect" => {
                let (x, y, w, h) = (parse_num(n.attribute("x").unwrap_or("0")) + tx, parse_num(n.attribute("y").unwrap_or("0")) + ty, parse_num(n.attribute("width").unwrap_or("0")), parse_num(n.attribute("height").unwrap_or("0")));
                if w < 8.0 || h < 8.0 || (fill.is_none() && stroke.is_none()) {
                    continue;
                }
                let rx = parse_num(n.attribute("rx").unwrap_or("0"));
                style.corner_radius = rx;
                d.add_node(Node { shape: if rx > 0.5 { ShapeKind::Rounded } else { ShapeKind::Rect }, x, y, w, h, style, ..Default::default() });
            }
            "circle" | "ellipse" => {
                let cx = parse_num(n.attribute("cx").unwrap_or("0")) + tx;
                let cy = parse_num(n.attribute("cy").unwrap_or("0")) + ty;
                let (rx, ry) = if tag == "circle" {
                    let r = parse_num(n.attribute("r").unwrap_or("0"));
                    (r, r)
                } else {
                    (parse_num(n.attribute("rx").unwrap_or("0")), parse_num(n.attribute("ry").unwrap_or("0")))
                };
                if rx < 5.0 || ry < 5.0 {
                    continue;
                }
                d.add_node(Node { shape: ShapeKind::Ellipse, x: cx - rx, y: cy - ry, w: rx * 2.0, h: ry * 2.0, style, ..Default::default() });
            }
            "polygon" => {
                let v: Vec<f32> = n.attribute("points").unwrap_or("").split([',', ' ']).filter(|s| !s.is_empty()).map(parse_num).collect();
                let pts: Vec<[f32; 2]> = v.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0] + tx, c[1] + ty]).collect();
                if pts.len() < 3 {
                    continue;
                }
                let minx = pts.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
                let maxx = pts.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
                let miny = pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
                let maxy = pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
                let (w, h) = (maxx - minx, maxy - miny);
                if w < 8.0 || h < 8.0 {
                    continue;
                }
                let shape = match pts.len() {
                    3 => ShapeKind::Triangle,
                    4 if pts.iter().any(|p| (p[0] - (minx + maxx) * 0.5).abs() < w * 0.05 && (p[1] - miny).abs() < h * 0.05) => ShapeKind::Diamond,
                    4 => ShapeKind::Parallelogram,
                    6 => ShapeKind::Hexagon,
                    8 => ShapeKind::Octagon,
                    _ => ShapeKind::Freeform,
                };
                let points = pts.iter().map(|p| [(p[0] - minx) / w, (p[1] - miny) / h]).collect();
                d.add_node(Node { shape, x: minx, y: miny, w, h, style, points, ..Default::default() });
            }
            "line" | "polyline" | "path" => {
                let pts: Vec<[f32; 2]> = if tag == "line" {
                    vec![
                        [parse_num(n.attribute("x1").unwrap_or("0")) + tx, parse_num(n.attribute("y1").unwrap_or("0")) + ty],
                        [parse_num(n.attribute("x2").unwrap_or("0")) + tx, parse_num(n.attribute("y2").unwrap_or("0")) + ty],
                    ]
                } else if tag == "polyline" {
                    let v: Vec<f32> = n.attribute("points").unwrap_or("").split([',', ' ']).filter(|s| !s.is_empty()).map(parse_num).collect();
                    v.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0] + tx, c[1] + ty]).collect()
                } else {
                    // closed filled paths are shapes, not connectors
                    let dd = n.attribute("d").unwrap_or("");
                    if fill.is_some() && dd.contains(['Z', 'z']) {
                        continue;
                    }
                    path_points(dd).into_iter().map(|p| [p[0] + tx, p[1] + ty]).collect()
                };
                if pts.len() >= 2 {
                    let has_end = n.attribute("marker-end").is_some() || style_attr(&n, "marker-end").is_some();
                    let dashed = style_attr(&n, "stroke-dasharray").map(|s| s != "none").unwrap_or(false);
                    lines.push((pts, stroke.unwrap_or([60, 60, 60, 255]), has_end, dashed));
                }
            }
            "text" => {
                let content: String = n.descendants().filter(|c| c.is_text()).filter_map(|c| c.text()).collect::<Vec<_>>().join(" ");
                if content.trim().is_empty() {
                    continue;
                }
                let x = parse_num(n.attribute("x").unwrap_or("0")) + tx;
                let y = parse_num(n.attribute("y").unwrap_or("0")) + ty;
                let size = style_attr(&n, "font-size").map(|s| parse_num(&s)).unwrap_or(12.0);
                texts.push((x, y, content.trim().to_string(), size, fill.unwrap_or([30, 30, 30, 255])));
            }
            _ => {}
        }
    }
    // put text into the smallest shape that contains it
    for (x, y, t, size, col) in texts {
        let best = d
            .nodes
            .iter_mut()
            .filter(|n| n.contains([x + 2.0, y - size * 0.4]))
            .min_by(|a, b| (a.w * a.h).partial_cmp(&(b.w * b.h)).unwrap());
        match best {
            Some(n) => {
                if !n.text.is_empty() {
                    n.text.push('\n');
                }
                n.text.push_str(&t);
                n.style.font_size = size;
                n.style.text_color = col;
            }
            None => {
                let w = crate::content::approx_text_width(&t, size, false) + 8.0;
                let style = Style { font_size: size, text_color: col, border_width: 0.0, h_align: HAlign::Left, ..Default::default() };
                d.add_node(Node { shape: ShapeKind::Text, x: x - 4.0, y: y - size, w, h: size * 1.6, text: t, style, ..Default::default() });
            }
        }
    }
    // connect lines to the shapes at their ends
    for (pts, col, arrow, dashed) in lines {
        let near = |p: [f32; 2]| -> Option<Id> {
            d.nodes
                .iter()
                .filter(|n| n.shape != ShapeKind::Text)
                .map(|n| {
                    let dx = (n.x - p[0]).max(p[0] - (n.x + n.w)).max(0.0);
                    let dy = (n.y - p[1]).max(p[1] - (n.y + n.h)).max(0.0);
                    (n.id, (dx * dx + dy * dy).sqrt())
                })
                .filter(|x| x.1 < 14.0)
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                .map(|x| x.0)
        };
        let (a, b) = (near(pts[0]), near(*pts.last().unwrap()));
        if let (Some(a), Some(b)) = (a, b) {
            if a != b {
                d.add_edge(Edge {
                    from: a,
                    to: b,
                    color: col,
                    end_arrow: if arrow { ArrowKind::Arrow } else { ArrowKind::None },
                    dash: if dashed { Dash::Dashed } else { Dash::Solid },
                    routing: if pts.len() > 2 { Routing::Orthogonal } else { Routing::Straight },
                    ..Default::default()
                });
            }
        }
    }
    if d.nodes.is_empty() {
        return Err("no shapes found in the SVG".into());
    }
    let mut p = Project::default();
    p.meta.name = "Imported SVG".into();
    p.diagrams = vec![d];
    Ok(p)
}
