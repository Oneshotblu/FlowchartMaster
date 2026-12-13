//! Small helpers: time stamps, paths, colours, shell integration.

use std::path::PathBuf;

/// Current date/time (UTC) as "YYYY-MM-DD HH:MM:SS".
pub fn now_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Per-user data folder (settings, autosave/recovery, custom shapes).
pub fn data_dir() -> PathBuf {
    // portable mode: a folder named "data" next to the executable wins
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("portable_data");
            if p.is_dir() {
                return p;
            }
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    let p = base.join(crate::update::APP_NAME);
    if !p.exists() {
        // the program used to be called ORGANIGRAM: bring its settings along once
        let old = base.join("Organigram");
        let _ = std::fs::create_dir_all(&p);
        if let Ok(rd) = std::fs::read_dir(&old) {
            for f in rd.flatten() {
                if f.path().is_file() {
                    let _ = std::fs::copy(f.path(), p.join(f.file_name()));
                }
            }
        }
    }
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn parse_hex(s: &str) -> Option<[u8; 4]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some([r, g, b, 255])
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
        Some([r, g, b, 255])
    } else {
        None
    }
}

pub fn luminance(c: [u8; 4]) -> f32 {
    (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32) / 255.0
}

/// Black or white, whichever reads better on `bg`.
pub fn contrast_text(bg: [u8; 4]) -> [u8; 4] {
    if luminance(bg) > 0.55 {
        [25, 30, 38, 255]
    } else {
        [255, 255, 255, 255]
    }
}

pub fn mix(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])]
}

pub fn darker(c: [u8; 4], t: f32) -> [u8; 4] {
    mix(c, [0, 0, 0, c[3]], t)
}

pub fn lighter(c: [u8; 4], t: f32) -> [u8; 4] {
    mix(c, [255, 255, 255, c[3]], t)
}

/// Open a file with the system's default program ("open") or print it ("print").
pub fn shell_open(path: &std::path::Path, verb: &str) -> bool {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let r = unsafe {
            ShellExecuteW(
                None,
                &HSTRING::from(verb),
                &HSTRING::from(path.as_os_str()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        return r.0 as isize > 32;
    }
    #[cfg(not(windows))]
    {
        let _ = verb;
        std::process::Command::new("xdg-open").arg(path).spawn().is_ok()
    }
}

/// System UI language starts with "it"?
pub fn system_is_italian() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
        if n > 0 {
            let s = String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]);
            return s.to_lowercase().starts_with("it");
        }
        false
    }
    #[cfg(not(windows))]
    {
        std::env::var("LANG").map(|l| l.starts_with("it")).unwrap_or(false)
    }
}

pub fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}
