//! Local OCR. Uses the OCR engine built into Windows 10/11 (offline, free,
//! Italian/English depending on installed language packs) and, as an
//! alternative, a local Tesseract installation if one is found.
//! Also renders PDF pages to images with the Windows PDF renderer.

use image::RgbImage;

#[derive(Clone, Debug)]
pub struct OcrLine {
    pub text: String,
    /// x0, y0, x1, y1 in pixels of the analysed image
    pub rect: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct OcrConfig {
    /// "auto", "windows", "tesseract", "none"
    pub engine: String,
    /// "it", "en" or "auto"
    pub lang: String,
}

impl Default for OcrConfig {
    fn default() -> Self {
        OcrConfig { engine: "auto".into(), lang: "auto".into() }
    }
}

#[cfg(windows)]
fn winrt_init() {
    thread_local!(static INIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    INIT.with(|i| {
        if !i.get() {
            unsafe {
                let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
            }
            i.set(true);
        }
    });
}

#[cfg(windows)]
fn win_lang_tag(lang: &str) -> Option<String> {
    use windows::Media::Ocr::OcrEngine;
    let langs = OcrEngine::AvailableRecognizerLanguages().ok()?;
    let mut tags = Vec::new();
    for l in langs {
        if let Ok(t) = l.LanguageTag() {
            tags.push(t.to_string());
        }
    }
    if lang == "auto" {
        return None;
    }
    tags.into_iter().find(|t| t.to_lowercase().starts_with(lang))
}

/// Windows OCR languages installed on this PC.
pub fn windows_languages() -> Vec<String> {
    #[cfg(windows)]
    {
        winrt_init();
        use windows::Media::Ocr::OcrEngine;
        if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
            return langs.into_iter().filter_map(|l| l.LanguageTag().ok().map(|t| t.to_string())).collect();
        }
    }
    Vec::new()
}

#[cfg(windows)]
fn windows_ocr(img: &RgbImage, lang: &str) -> Result<Vec<OcrLine>, String> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    winrt_init();
    let e = |x: windows::core::Error| x.message().to_string();
    let engine = match win_lang_tag(lang) {
        Some(tag) => OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(tag)).map_err(e)?).map_err(e)?,
        None => OcrEngine::TryCreateFromUserProfileLanguages().map_err(e)?,
    };
    let maxd = OcrEngine::MaxImageDimension().unwrap_or(2600).max(100);
    let (w, h) = (img.width(), img.height());
    let k = (maxd as f32 / w.max(h) as f32).min(1.0);
    let scaled;
    let src = if k < 1.0 {
        scaled = image::imageops::resize(img, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle);
        &scaled
    } else {
        img
    };
    let (sw, sh) = (src.width(), src.height());
    let mut bgra = Vec::with_capacity((sw * sh * 4) as usize);
    for p in src.pixels() {
        bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
    }
    let writer = DataWriter::new().map_err(e)?;
    writer.WriteBytes(&bgra).map_err(e)?;
    let buffer = writer.DetachBuffer().map_err(e)?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, sw as i32, sh as i32).map_err(e)?;
    let result = engine.RecognizeAsync(&bmp).map_err(e)?.get().map_err(e)?;
    let mut out = Vec::new();
    for line in result.Lines().map_err(e)? {
        let text = line.Text().map(|t| t.to_string()).unwrap_or_default();
        let mut r = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        if let Ok(words) = line.Words() {
            for wd in words {
                if let Ok(b) = wd.BoundingRect() {
                    r[0] = r[0].min(b.X);
                    r[1] = r[1].min(b.Y);
                    r[2] = r[2].max(b.X + b.Width);
                    r[3] = r[3].max(b.Y + b.Height);
                }
            }
        }
        if !r[0].is_finite() || text.trim().is_empty() {
            continue;
        }
        out.push(OcrLine { text, rect: [r[0] / k, r[1] / k, r[2] / k, r[3] / k] });
    }
    Ok(out)
}

pub fn tesseract_path() -> Option<std::path::PathBuf> {
    let mut cands = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("tesseract").join("tesseract.exe"));
        }
    }
    cands.push("C:\\Program Files\\Tesseract-OCR\\tesseract.exe".into());
    cands.push("C:\\Program Files (x86)\\Tesseract-OCR\\tesseract.exe".into());
    if let Some(p) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&p) {
            cands.push(d.join("tesseract.exe"));
            cands.push(d.join("tesseract"));
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

fn tesseract_ocr(img: &RgbImage, lang: &str) -> Result<Vec<OcrLine>, String> {
    let exe = tesseract_path().ok_or("Tesseract not found")?;
    let tmp = std::env::temp_dir().join(format!("organigram_ocr_{}.png", std::process::id()));
    img.save(&tmp).map_err(|e| e.to_string())?;
    let langs: Vec<&str> = match lang {
        "it" => vec!["ita", "ita+eng", "eng"],
        "en" => vec!["eng"],
        _ => vec!["ita+eng", "eng"],
    };
    let mut last_err = String::new();
    for l in langs {
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg(&tmp).arg("stdout").arg("-l").arg(l).arg("--psm").arg("11").arg("tsv");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.output() {
            Ok(o) if o.status.success() => {
                let _ = std::fs::remove_file(&tmp);
                return Ok(parse_tsv(&String::from_utf8_lossy(&o.stdout)));
            }
            Ok(o) => last_err = String::from_utf8_lossy(&o.stderr).to_string(),
            Err(e) => last_err = e.to_string(),
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(last_err)
}

fn parse_tsv(s: &str) -> Vec<OcrLine> {
    let mut map: std::collections::BTreeMap<(i32, i32, i32), (String, [f32; 4])> = Default::default();
    for line in s.lines().skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 12 || f[0] != "5" {
            continue;
        }
        let conf: f32 = f[10].parse().unwrap_or(-1.0);
        let text = f[11].trim();
        if text.is_empty() || conf < 10.0 {
            continue;
        }
        let key = (f[2].parse().unwrap_or(0), f[3].parse().unwrap_or(0), f[4].parse().unwrap_or(0));
        let (x, y, w, h): (f32, f32, f32, f32) = (f[6].parse().unwrap_or(0.0), f[7].parse().unwrap_or(0.0), f[8].parse().unwrap_or(0.0), f[9].parse().unwrap_or(0.0));
        let e = map.entry(key).or_insert((String::new(), [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY]));
        if !e.0.is_empty() {
            e.0.push(' ');
        }
        e.0.push_str(text);
        e.1 = [e.1[0].min(x), e.1[1].min(y), e.1[2].max(x + w), e.1[3].max(y + h)];
    }
    map.into_values().map(|(text, rect)| OcrLine { text, rect }).collect()
}

/// OCR of a whole image. Returns the lines and the name of the engine used.
pub fn ocr_image(img: &RgbImage, cfg: &OcrConfig) -> Result<(Vec<OcrLine>, String), String> {
    let mut errs = Vec::new();
    if cfg.engine == "none" {
        return Err("OCR disabled".into());
    }
    #[cfg(windows)]
    if cfg.engine == "auto" || cfg.engine == "windows" {
        match windows_ocr(img, &cfg.lang) {
            Ok(l) => return Ok((l, "Windows OCR".into())),
            Err(e) => errs.push(format!("Windows OCR: {}", e)),
        }
    }
    if cfg.engine == "auto" || cfg.engine == "tesseract" {
        match tesseract_ocr(img, &cfg.lang) {
            Ok(l) => return Ok((l, "Tesseract".into())),
            Err(e) => errs.push(format!("Tesseract: {}", e)),
        }
    }
    Err(errs.join("; "))
}

/// OCR of one block: enlarges small crops and inverts light-on-dark text first.
pub fn ocr_block(crop: &RgbImage, cfg: &OcrConfig) -> Option<Vec<OcrLine>> {
    let (w, h) = (crop.width(), crop.height());
    if w < 4 || h < 4 {
        return None;
    }
    let k = (170.0 / h as f32).clamp(1.0, 5.0).min(2400.0 / w.max(1) as f32).max(1.0);
    let mut img = if k > 1.05 {
        image::imageops::resize(crop, (w as f32 * k) as u32, (h as f32 * k) as u32, image::imageops::FilterType::CatmullRom)
    } else {
        crop.clone()
    };
    // high-contrast greyscale: dark text on white whatever the box colour was
    let mut lums: Vec<u8> = img.pixels().map(|p| crate::vision::lum(p).round() as u8).collect();
    let mut sorted = lums.clone();
    sorted.sort_unstable();
    let n = sorted.len();
    let (lo, hi, med) = (sorted[n / 50] as f32, sorted[n - 1 - n / 50] as f32, sorted[n / 2]);
    let invert = med < 128;
    let span = (hi - lo).max(20.0);
    for (p, l) in img.pixels_mut().zip(lums.iter_mut()) {
        let mut v = ((*l as f32 - lo) / span * 255.0).clamp(0.0, 255.0);
        if invert {
            v = 255.0 - v;
        }
        // push the paper to pure white so coloured backgrounds disappear
        let v = if v > 200.0 { 255.0 } else { v * 255.0 / 200.0 * 0.9 };
        let v = v.clamp(0.0, 255.0) as u8;
        *p = image::Rgb([v, v, v]);
    }
    // add a white margin: OCR engines dislike text touching the border
    let pad = 16;
    let mut padded = RgbImage::from_pixel(img.width() + pad * 2, img.height() + pad * 2, image::Rgb([255, 255, 255]));
    image::imageops::overlay(&mut padded, &img, pad as i64, pad as i64);
    if let Some(dir) = std::env::var_os("ORGANIGRAM_OCR_DEBUG") {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _ = padded.save(std::path::Path::new(&dir).join(format!("crop_{:03}.png", n)));
    }
    let (mut lines, _) = ocr_image(&padded, cfg).ok()?;
    lines.sort_by(|a, b| a.rect[1].partial_cmp(&b.rect[1]).unwrap_or(std::cmp::Ordering::Equal));
    for l in lines.iter_mut() {
        l.rect = [(l.rect[0] - pad as f32) / k, (l.rect[1] - pad as f32) / k, (l.rect[2] - pad as f32) / k, (l.rect[3] - pad as f32) / k];
    }
    // merge fragments on the same row (OCR sometimes splits a line)
    let mut merged: Vec<OcrLine> = Vec::new();
    for l in lines {
        if let Some(m) = merged.last_mut() {
            let lh = (l.rect[3] - l.rect[1]).max(1.0);
            if (l.rect[1] - m.rect[1]).abs() < lh * 0.5 {
                if l.rect[0] >= m.rect[0] {
                    m.text = format!("{} {}", m.text, l.text);
                } else {
                    m.text = format!("{} {}", l.text, m.text);
                }
                m.rect = [m.rect[0].min(l.rect[0]), m.rect[1].min(l.rect[1]), m.rect[2].max(l.rect[2]), m.rect[3].max(l.rect[3])];
                continue;
            }
        }
        merged.push(l);
    }
    // icons near the box edge produce a few stray letters: drop them
    let cw = w as f32;
    merged.retain(|l| {
        let cx = (l.rect[0] + l.rect[2]) * 0.5;
        let short = l.text.trim().chars().filter(|c| !c.is_whitespace()).count() <= 4;
        !(short && (cx < cw * 0.22 || cx > cw * 0.78))
    });
    Some(merged)
}

/// Short description of what OCR is available on this PC.
pub fn describe(cfg: &OcrConfig) -> String {
    let mut parts = Vec::new();
    let wl = windows_languages();
    if !wl.is_empty() {
        parts.push(format!("Windows OCR ({})", wl.join(", ")));
    }
    if let Some(p) = tesseract_path() {
        parts.push(format!("Tesseract ({})", p.display()));
    }
    if parts.is_empty() {
        "none".into()
    } else {
        format!("{} – engine: {}, language: {}", parts.join(" + "), cfg.engine, cfg.lang)
    }
}

/// Render the pages of a PDF to images with the Windows PDF renderer.
pub fn render_pdf(path: &std::path::Path, max_pages: u32, width_px: u32) -> Result<Vec<RgbImage>, String> {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
        use windows::Storage::StorageFile;
        use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
        winrt_init();
        let e = |x: windows::core::Error| x.message().to_string();
        let abs = std::fs::canonicalize(path).map_err(|x| x.to_string())?;
        let mut s = abs.to_string_lossy().to_string();
        if let Some(stripped) = s.strip_prefix("\\\\?\\") {
            s = stripped.to_string();
        }
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(s)).map_err(e)?.get().map_err(e)?;
        let doc = PdfDocument::LoadFromFileAsync(&file).map_err(e)?.get().map_err(e)?;
        let n = doc.PageCount().map_err(e)?.min(max_pages);
        let mut out = Vec::new();
        for i in 0..n {
            let page = doc.GetPage(i).map_err(e)?;
            let stream = InMemoryRandomAccessStream::new().map_err(e)?;
            let opts = PdfPageRenderOptions::new().map_err(e)?;
            opts.SetDestinationWidth(width_px).map_err(e)?;
            page.RenderWithOptionsToStreamAsync(&stream, &opts).map_err(e)?.get().map_err(e)?;
            let size = stream.Size().map_err(e)? as u32;
            let input = stream.GetInputStreamAt(0).map_err(e)?;
            let reader = DataReader::CreateDataReader(&input).map_err(e)?;
            reader.LoadAsync(size).map_err(e)?.get().map_err(e)?;
            let mut buf = vec![0u8; size as usize];
            reader.ReadBytes(&mut buf).map_err(e)?;
            let img = image::load_from_memory(&buf).map_err(|x| x.to_string())?;
            out.push(flatten(&img));
        }
        Ok(out)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, max_pages, width_px);
        Err("PDF rendering requires Windows".into())
    }
}

/// Convert any image to RGB on white (transparent areas become white).
pub fn flatten(img: &image::DynamicImage) -> RgbImage {
    let rgba = img.to_rgba8();
    let mut out = RgbImage::new(rgba.width(), rgba.height());
    for (o, p) in out.pixels_mut().zip(rgba.pixels()) {
        let a = p[3] as f32 / 255.0;
        for c in 0..3 {
            o[c] = (p[c] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        }
    }
    out
}
