//! Local image pre-processing for image-to-diagram reconstruction:
//! resolution optimisation, perspective correction, background cleanup,
//! contrast enhancement, noise reduction, deskew/rotation, sharpening, cropping.
//! Also the binary-mask tools used by the recogniser.

use image::{Rgb, RgbImage};

#[derive(Clone, Debug)]
pub struct PreSettings {
    pub autocrop: bool,
    pub deskew: bool,
    pub extra_rotation: f32,
    pub contrast: bool,
    pub denoise: bool,
    pub sharpen: bool,
    pub background: bool,
    pub optimize_res: bool,
    /// Perspective corners (tl, tr, br, bl) normalised 0..1 in the source image.
    pub perspective: Option<[[f32; 2]; 4]>,
}

impl Default for PreSettings {
    fn default() -> Self {
        PreSettings {
            autocrop: true,
            deskew: true,
            extra_rotation: 0.0,
            contrast: true,
            denoise: true,
            sharpen: false,
            background: true,
            optimize_res: true,
            perspective: None,
        }
    }
}

pub struct Processed {
    pub img: RgbImage,
    pub rotation: f32,
    pub log: Vec<String>,
}

#[inline]
pub fn lum(p: &Rgb<u8>) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

fn bilinear(img: &RgbImage, x: f32, y: f32, bg: Rgb<u8>) -> Rgb<u8> {
    let (w, h) = (img.width() as i32, img.height() as i32);
    if x < 0.0 || y < 0.0 || x > (w - 1) as f32 || y > (h - 1) as f32 {
        return bg;
    }
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let p00 = img.get_pixel(x0 as u32, y0 as u32);
    let p10 = img.get_pixel(x1 as u32, y0 as u32);
    let p01 = img.get_pixel(x0 as u32, y1 as u32);
    let p11 = img.get_pixel(x1 as u32, y1 as u32);
    let mut o = [0u8; 3];
    for c in 0..3 {
        let a = p00[c] as f32 * (1.0 - fx) + p10[c] as f32 * fx;
        let b = p01[c] as f32 * (1.0 - fx) + p11[c] as f32 * fx;
        o[c] = (a * (1.0 - fy) + b * fy).round().clamp(0.0, 255.0) as u8;
    }
    Rgb(o)
}

/// Most common colour (quantised), i.e. the paper/background colour.
pub fn background_color(img: &RgbImage) -> Rgb<u8> {
    let mut hist = vec![0u32; 4096];
    let step = ((img.width() * img.height()) / 200_000).max(1) as usize;
    let key = |p: &Rgb<u8>| ((p[0] as usize >> 4) << 8) | ((p[1] as usize >> 4) << 4) | (p[2] as usize >> 4);
    for (i, p) in img.pixels().enumerate() {
        if i % step == 0 {
            hist[key(p)] += 1;
        }
    }
    let best = hist.iter().enumerate().max_by_key(|x| x.1).map(|x| x.0).unwrap_or(4095);
    let (mut s, mut n) = ([0u64; 3], 0u64);
    for (i, p) in img.pixels().enumerate() {
        if i % step == 0 && key(p) == best {
            s[0] += p[0] as u64;
            s[1] += p[1] as u64;
            s[2] += p[2] as u64;
            n += 1;
        }
    }
    let n = n.max(1);
    Rgb([(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8])
}

fn solve8(mut a: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for c in 0..8 {
        let piv = (c..8).max_by(|i, j| a[*i][c].abs().partial_cmp(&a[*j][c].abs()).unwrap())?;
        if a[piv][c].abs() < 1e-12 {
            return None;
        }
        a.swap(c, piv);
        for r in 0..8 {
            if r != c {
                let f = a[r][c] / a[c][c];
                for k in c..9 {
                    a[r][k] -= f * a[c][k];
                }
            }
        }
    }
    let mut x = [0.0; 8];
    for i in 0..8 {
        x[i] = a[i][8] / a[i][i];
    }
    Some(x)
}

/// Homography mapping destination-rectangle coordinates onto the source quad.
fn homography(dst: [[f64; 2]; 4], src: [[f64; 2]; 4]) -> Option<[f64; 8]> {
    let mut a = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let (x, y) = (dst[i][0], dst[i][1]);
        let (u, v) = (src[i][0], src[i][1]);
        a[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        a[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    solve8(a)
}

pub fn perspective_warp(img: &RgbImage, corners: [[f32; 2]; 4], bg: Rgb<u8>) -> RgbImage {
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let src: Vec<[f64; 2]> = corners.iter().map(|c| [c[0] as f64 * iw, c[1] as f64 * ih]).collect();
    let dist = |a: [f64; 2], b: [f64; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let w = ((dist(src[0], src[1]) + dist(src[3], src[2])) * 0.5).max(10.0);
    let h = ((dist(src[0], src[3]) + dist(src[1], src[2])) * 0.5).max(10.0);
    let dst = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    let Some(hm) = homography(dst, [src[0], src[1], src[2], src[3]]) else { return img.clone() };
    let mut out = RgbImage::new(w as u32, h as u32);
    for y in 0..out.height() {
        for x in 0..out.width() {
            let (xf, yf) = (x as f64, y as f64);
            let den = hm[6] * xf + hm[7] * yf + 1.0;
            let u = (hm[0] * xf + hm[1] * yf + hm[2]) / den;
            let v = (hm[3] * xf + hm[4] * yf + hm[5]) / den;
            out.put_pixel(x, y, bilinear(img, u as f32, v as f32, bg));
        }
    }
    out
}

pub fn rotate(img: &RgbImage, deg: f32, bg: Rgb<u8>) -> RgbImage {
    if deg.abs() < 0.01 {
        return img.clone();
    }
    let (s, c) = deg.to_radians().sin_cos();
    let (w, h) = (img.width() as f32, img.height() as f32);
    let nw = (w * c.abs() + h * s.abs()).ceil();
    let nh = (w * s.abs() + h * c.abs()).ceil();
    let mut out = RgbImage::from_pixel(nw as u32, nh as u32, bg);
    let (cx, cy, ncx, ncy) = (w * 0.5, h * 0.5, nw * 0.5, nh * 0.5);
    for y in 0..out.height() {
        for x in 0..out.width() {
            let dx = x as f32 - ncx;
            let dy = y as f32 - ncy;
            let sx = c * dx + s * dy + cx;
            let sy = -s * dx + c * dy + cy;
            out.put_pixel(x, y, bilinear(img, sx, sy, bg));
        }
    }
    out
}

/// Estimate the skew angle (degrees) by maximising the row-projection energy of dark pixels.
pub fn estimate_skew(img: &RgbImage) -> f32 {
    let bg = background_color(img);
    let bl = lum(&bg);
    let step = ((img.width().max(img.height()) as f32 / 800.0).ceil() as u32).max(1);
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let mut y = 0;
    while y < img.height() {
        let mut x = 0;
        while x < img.width() {
            if (bl - lum(img.get_pixel(x, y))).abs() > 60.0 {
                pts.push(((x / step) as f32, (y / step) as f32));
            }
            x += step;
        }
        y += step;
    }
    if pts.len() < 50 {
        return 0.0;
    }
    if pts.len() > 60_000 {
        let k = pts.len() / 60_000 + 1;
        pts = pts.into_iter().step_by(k).collect();
    }
    let score = |deg: f32| -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let mut bins = std::collections::HashMap::<i32, u32>::new();
        for (x, y) in &pts {
            *bins.entry((-x * s + y * c).round() as i32).or_default() += 1;
        }
        bins.values().map(|v| (*v as f64).powi(2)).sum()
    };
    let mut best = (0.0f32, score(0.0));
    let mut a = -10.0f32;
    while a <= 10.0 {
        let s = score(a);
        if s > best.1 * 1.0005 {
            best = (a, s);
        }
        a += 0.5;
    }
    let center = best.0;
    let mut a = center - 0.5;
    while a <= center + 0.5 {
        let s = score(a);
        if s > best.1 {
            best = (a, s);
        }
        a += 0.1;
    }
    if best.0.abs() < 0.15 {
        0.0
    } else {
        best.0
    }
}

fn median3(img: &RgbImage) -> RgbImage {
    let (w, h) = (img.width(), img.height());
    let mut out = img.clone();
    let mut buf = [[0u8; 9]; 3];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let mut k = 0;
            for dy in 0..3 {
                for dx in 0..3 {
                    let p = img.get_pixel(x + dx - 1, y + dy - 1);
                    buf[0][k] = p[0];
                    buf[1][k] = p[1];
                    buf[2][k] = p[2];
                    k += 1;
                }
            }
            let mut o = [0u8; 3];
            for c in 0..3 {
                buf[c].sort_unstable();
                o[c] = buf[c][4];
            }
            out.put_pixel(x, y, Rgb(o));
        }
    }
    out
}

/// Fraction of isolated "salt and pepper" pixels (scanner / JPEG noise).
pub fn noise_level(img: &RgbImage) -> f32 {
    let (w, h) = (img.width(), img.height());
    if w < 3 || h < 3 {
        return 0.0;
    }
    let step = ((w * h) / 300_000).max(1);
    let (mut n, mut tot) = (0u32, 0u32);
    let mut i = 0u32;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            i += 1;
            if i % step != 0 {
                continue;
            }
            tot += 1;
            let c = lum(img.get_pixel(x, y));
            let nb = [lum(img.get_pixel(x - 1, y)), lum(img.get_pixel(x + 1, y)), lum(img.get_pixel(x, y - 1)), lum(img.get_pixel(x, y + 1))];
            if nb.iter().all(|v| (v - c).abs() > 40.0) {
                n += 1;
            }
        }
    }
    n as f32 / tot.max(1) as f32
}

fn box_blur3(img: &RgbImage) -> RgbImage {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let mut out = img.clone();
    for y in 0..h {
        for x in 0..w {
            let mut s = [0u32; 3];
            let mut n = 0;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx >= 0 && yy >= 0 && xx < w && yy < h {
                        let p = img.get_pixel(xx as u32, yy as u32);
                        s[0] += p[0] as u32;
                        s[1] += p[1] as u32;
                        s[2] += p[2] as u32;
                        n += 1;
                    }
                }
            }
            out.put_pixel(x as u32, y as u32, Rgb([(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8]));
        }
    }
    out
}

fn sharpen(img: &RgbImage, amount: f32) -> RgbImage {
    let blur = box_blur3(img);
    let mut out = img.clone();
    for (o, (p, b)) in out.pixels_mut().zip(img.pixels().zip(blur.pixels())) {
        for c in 0..3 {
            o[c] = (p[c] as f32 + amount * (p[c] as f32 - b[c] as f32)).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn stretch_contrast(img: &mut RgbImage) {
    let mut hist = [0u32; 256];
    for p in img.pixels() {
        hist[(lum(p) as usize).min(255)] += 1;
    }
    let total: u32 = hist.iter().sum();
    let (mut lo, mut hi) = (0usize, 255usize);
    let mut acc = 0;
    for (i, v) in hist.iter().enumerate() {
        acc += v;
        if acc as f32 > total as f32 * 0.005 {
            lo = i;
            break;
        }
    }
    acc = 0;
    for i in (0..256).rev() {
        acc += hist[i];
        if acc as f32 > total as f32 * 0.005 {
            hi = i;
            break;
        }
    }
    // only faded / low-contrast pictures are stretched; good originals keep their true colours
    if hi <= lo + 20 || hi - lo > 170 {
        return;
    }
    let k = 255.0 / (hi - lo) as f32;
    for p in img.pixels_mut() {
        for c in 0..3 {
            p[c] = ((p[c] as f32 - lo as f32) * k).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Flatten uneven lighting (shadows, yellowed paper) by dividing by a background map.
fn clean_background(img: &mut RgbImage) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let bs = 24usize;
    let (sw, sh) = (w.div_ceil(bs), h.div_ceil(bs));
    let mut small = vec![0f32; sw * sh];
    for by in 0..sh {
        for bx in 0..sw {
            let mut v: Vec<f32> = Vec::new();
            for y in (by * bs..((by + 1) * bs).min(h)).step_by(2) {
                for x in (bx * bs..((bx + 1) * bs).min(w)).step_by(2) {
                    v.push(lum(img.get_pixel(x as u32, y as u32)));
                }
            }
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            small[by * sw + bx] = v.get(v.len() * 9 / 10).copied().unwrap_or(255.0);
        }
    }
    // tiles inside large coloured shapes are content, not paper: use the paper level there
    let mut sorted_tiles = small.clone();
    sorted_tiles.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let paper = sorted_tiles[sorted_tiles.len() * 9 / 10];
    for v in small.iter_mut() {
        if *v < paper * 0.72 {
            *v = paper;
        }
    }
    // evenly lit pictures need no correction
    let spread = small.iter().fold(0.0f32, |m, v| m.max((paper - v).abs()));
    if spread < paper * 0.06 {
        return;
    }
    for _ in 0..2 {
        let src = small.clone();
        for y in 0..sh {
            for x in 0..sw {
                let (mut s, mut n) = (0.0, 0.0);
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                        if xx >= 0 && yy >= 0 && (xx as usize) < sw && (yy as usize) < sh {
                            s += src[yy as usize * sw + xx as usize];
                            n += 1.0;
                        }
                    }
                }
                small[y * sw + x] = s / n;
            }
        }
    }
    let mut v = small.clone();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v[v.len() / 2] < 120.0 {
        return; // dark-background drawing: leave as is
    }
    for y in 0..h {
        for x in 0..w {
            let fx = (x as f32 / bs as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
            let fy = (y as f32 / bs as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
            let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let a = small[y0 * sw + x0] * (1.0 - tx) + small[y0 * sw + x1] * tx;
            let b = small[y1 * sw + x0] * (1.0 - tx) + small[y1 * sw + x1] * tx;
            let k = (250.0 / (a * (1.0 - ty) + b * ty).max(40.0)).clamp(0.8, 3.0);
            let p = img.get_pixel_mut(x as u32, y as u32);
            for c in 0..3 {
                p[c] = (p[c] as f32 * k).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn autocrop(img: &RgbImage) -> RgbImage {
    let bg = background_color(img);
    let (w, h) = (img.width(), img.height());
    let mut rows = vec![0u32; h as usize];
    let mut cols = vec![0u32; w as usize];
    for (x, y, p) in img.enumerate_pixels() {
        let d = (p[0] as i32 - bg[0] as i32).abs() + (p[1] as i32 - bg[1] as i32).abs() + (p[2] as i32 - bg[2] as i32).abs();
        if d > 90 {
            rows[y as usize] += 1;
            cols[x as usize] += 1;
        }
    }
    let thr_r = 2.max(w / 400);
    let thr_c = 2.max(h / 400);
    let edge = (w.min(h) / 100).max(2) as usize;
    let first = |v: &[u32], thr: u32| v.iter().enumerate().skip(edge).find(|(_, c)| **c >= thr).map(|x| x.0);
    let last = |v: &[u32], thr: u32| {
        let n = v.len();
        (0..n.saturating_sub(edge)).rev().find(|i| v[*i] >= thr)
    };
    if let (Some(x0), Some(x1), Some(y0), Some(y1)) = (first(&cols, thr_c), last(&cols, thr_c), first(&rows, thr_r), last(&rows, thr_r)) {
        if x1 > x0 + 20 && y1 > y0 + 20 {
            let m = 16i64;
            let ax = (x0 as i64 - m).max(0) as u32;
            let ay = (y0 as i64 - m).max(0) as u32;
            let bx = ((x1 as i64 + m) as u32).min(w - 1);
            let by = ((y1 as i64 + m) as u32).min(h - 1);
            return image::imageops::crop_imm(img, ax, ay, bx - ax + 1, by - ay + 1).to_image();
        }
    }
    img.clone()
}

pub fn preprocess(src: &RgbImage, s: &PreSettings) -> Processed {
    let mut log = Vec::new();
    let mut img = src.clone();
    let bg0 = background_color(&img);
    if s.optimize_res {
        let m = img.width().max(img.height());
        if m > 2200 {
            let k = 2200.0 / m as f32;
            img = image::imageops::resize(&img, (img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32, image::imageops::FilterType::Triangle);
            log.push(format!("resolution: downscaled x{:.2}", k));
        } else if m < 900 {
            let k = (1400.0 / m as f32).min(3.0);
            img = image::imageops::resize(&img, (img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32, image::imageops::FilterType::CatmullRom);
            log.push(format!("resolution: upscaled x{:.2}", k));
        }
    }
    if let Some(c) = s.perspective {
        let ident = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let moved = c.iter().zip(ident.iter()).any(|(a, b)| (a[0] - b[0]).abs() > 0.002 || (a[1] - b[1]).abs() > 0.002);
        if moved {
            img = perspective_warp(&img, c, bg0);
            log.push("perspective corrected".into());
        }
    }
    if s.background {
        clean_background(&mut img);
        log.push("background cleaned".into());
    }
    if s.contrast {
        stretch_contrast(&mut img);
        log.push("contrast enhanced".into());
    }
    if s.denoise {
        let nl = noise_level(&img);
        if nl > 0.004 {
            img = median3(&img);
            log.push(format!("noise reduced (median 3x3, noise {:.1}%)", nl * 100.0));
        } else {
            log.push("noise low: no filtering needed".into());
        }
    }
    let mut rotation = s.extra_rotation;
    if s.deskew {
        let a = estimate_skew(&img);
        if a != 0.0 {
            log.push(format!("skew detected: {:.1} deg", a));
        }
        rotation += a;
    }
    if rotation.abs() > 0.01 {
        let bg = background_color(&img);
        img = rotate(&img, rotation, bg);
        log.push(format!("rotated {:.1} deg", rotation));
    }
    if s.sharpen {
        img = sharpen(&img, 0.7);
        log.push("sharpened".into());
    }
    if s.autocrop {
        let before = (img.width(), img.height());
        img = autocrop(&img);
        if before != (img.width(), img.height()) {
            log.push(format!("cropped to {}x{}", img.width(), img.height()));
        }
    }
    Processed { img, rotation, log }
}

// ---------------------------------------------------------------- binary tools

pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub d: Vec<bool>,
}

impl Mask {
    pub fn new(w: usize, h: usize) -> Self {
        Mask { w, h, d: vec![false; w * h] }
    }
    #[inline]
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.d[y * self.w + x]
    }
    fn integral(&self) -> Vec<u32> {
        let (w, h) = (self.w, self.h);
        let mut s = vec![0u32; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0u32;
            for x in 0..w {
                row += self.d[y * w + x] as u32;
                s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1] + row;
            }
        }
        s
    }
    fn window_sums(&self, r: usize) -> Vec<u32> {
        let ii = self.integral();
        let (w, h) = (self.w, self.h);
        let mut out = vec![0u32; w * h];
        for y in 0..h {
            let y0 = y.saturating_sub(r);
            let y1 = (y + r + 1).min(h);
            for x in 0..w {
                let x0 = x.saturating_sub(r);
                let x1 = (x + r + 1).min(w);
                out[y * w + x] = ii[y1 * (w + 1) + x1] + ii[y0 * (w + 1) + x0] - ii[y0 * (w + 1) + x1] - ii[y1 * (w + 1) + x0];
            }
        }
        out
    }
    pub fn erode(&self, r: usize) -> Mask {
        let s = self.window_sums(r);
        let (w, h) = (self.w, self.h);
        let mut m = Mask::new(w, h);
        for y in 0..h {
            let wy = (y + r + 1).min(h) - y.saturating_sub(r);
            for x in 0..w {
                let wx = (x + r + 1).min(w) - x.saturating_sub(r);
                m.d[y * w + x] = s[y * w + x] as usize == wx * wy;
            }
        }
        m
    }
    pub fn dilate(&self, r: usize) -> Mask {
        let s = self.window_sums(r);
        Mask { w: self.w, h: self.h, d: s.iter().map(|v| *v > 0).collect() }
    }
}

#[derive(Clone, Debug)]
pub struct Comp {
    pub area: usize,
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
    pub pixels: Vec<u32>,
    pub touches_border: bool,
}

impl Comp {
    pub fn bw(&self) -> usize {
        self.x1 - self.x0 + 1
    }
    pub fn bh(&self) -> usize {
        self.y1 - self.y0 + 1
    }
}

/// Connected components of a mask (4- or 8-connected), dropping those below `min_area`.
pub fn components(m: &Mask, eight: bool, min_area: usize) -> Vec<Comp> {
    let (w, h) = (m.w, m.h);
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    let mut stack: Vec<u32> = Vec::new();
    for start in 0..w * h {
        if !m.d[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start as u32);
        let mut c = Comp { area: 0, x0: usize::MAX, y0: usize::MAX, x1: 0, y1: 0, pixels: Vec::new(), touches_border: false };
        while let Some(i) = stack.pop() {
            let i = i as usize;
            let (x, y) = (i % w, i / w);
            c.area += 1;
            c.pixels.push(i as u32);
            c.x0 = c.x0.min(x);
            c.y0 = c.y0.min(y);
            c.x1 = c.x1.max(x);
            c.y1 = c.y1.max(y);
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                c.touches_border = true;
            }
            let (xi, yi) = (x as i64, y as i64);
            let n4 = [(1, 0), (-1, 0), (0, 1), (0, -1)];
            let n8 = [(1, 1), (-1, -1), (1, -1), (-1, 1)];
            for (dx, dy) in n4.iter().chain(if eight { n8.iter() } else { [].iter() }) {
                let (xx, yy) = (xi + dx, yi + dy);
                if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                    let j = yy as usize * w + xx as usize;
                    if m.d[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j as u32);
                    }
                }
            }
        }
        if c.area >= min_area {
            out.push(c);
        }
    }
    out
}
