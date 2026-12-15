//! Name and version, the installer, and updates.
//!
//! One executable does everything: saved as `FlowchartMaster-Setup-<version>.exe`
//! (or started with `--install`) it is the installer; installed it is the program.
//! Updates come from GitHub releases; installers can also be looked for in a
//! folder (local or on the company network).

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const APP_NAME: &str = "Flowchart Master";
pub const EXE_NAME: &str = "FlowchartMaster.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const VERSION_LABEL: &str = env!("CARGO_PKG_VERSION");
const REG_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\FlowchartMaster";

/// File name of this build's installer.
pub fn setup_file_name() -> String {
    format!("FlowchartMaster-Setup-{}.exe", VERSION)
}

/// A newer installer found in the update folder.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub version: String,
    pub release: u32,
}

/// Numbers in a version text ("v1.2.0", "1.1.0-r3" → [1, 2, 0], [1, 1, 0]).
pub fn version_parts(v: &str) -> Vec<u32> {
    v.trim_start_matches(|c: char| !c.is_ascii_digit()).split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).take(3).collect()
}

/// True when `candidate` is a newer semver version than `current`.
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    let (a, b) = (version_parts(candidate), version_parts(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// Version from an installer's file name: `FlowchartMaster-Setup-1.2.0.exe`
/// and the old `FlowchartMaster-Setup-1.1.0-r3.exe` (counts as 1.1.0).
pub fn parse_setup_version(name: &str) -> Option<String> {
    let low = name.trim().to_lowercase();
    let rest = low.strip_prefix("flowchartmaster-setup-")?.strip_suffix(".exe")?;
    let base = match rest.rsplit_once("-r") {
        Some((ver, rel)) if !rel.is_empty() && rel.chars().all(|c| c.is_ascii_digit()) => ver,
        _ => rest,
    };
    let nums: Vec<u32> = base.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<_>>>()?;
    if nums.len() < 2 || nums.len() > 3 {
        return None;
    }
    Some(base.to_string())
}

/// The newest installer in `folder` newer than this program.
pub fn scan(folder: &Path) -> Option<Found> {
    let rd = std::fs::read_dir(folder).ok()?;
    let mut best: Option<Found> = None;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(version) = parse_setup_version(&name) else { continue };
        if is_newer_version(&version, VERSION) && best.as_ref().map(|b| is_newer_version(&version, &b.version)).unwrap_or(true) {
            best = Some(Found { path: e.path(), version, release: 0 });
        }
    }
    best
}

/// Where to look for updates: the person's folder, else where the program was installed from.
pub fn update_folder(setting: &str) -> Option<PathBuf> {
    if !setting.trim().is_empty() {
        return Some(PathBuf::from(setting.trim()));
    }
    let exe = std::env::current_exe().ok()?;
    let info = std::fs::read_to_string(exe.parent()?.join("install.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&info).ok()?;
    v["source_folder"].as_str().filter(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn default_install_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Programs").join(APP_NAME)
}

fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    cmd
}

fn reg_add(key: &str, name: Option<&str>, kind: &str, data: &str) {
    let mut c = std::process::Command::new("reg");
    c.arg("add").arg(key);
    match name {
        Some(n) => c.arg("/v").arg(n),
        None => c.arg("/ve"),
    };
    c.arg("/t").arg(kind).arg("/d").arg(data).arg("/f");
    let _ = hidden(&mut c).output();
}

fn reg_query(name: &str) -> Option<String> {
    let mut c = std::process::Command::new("reg");
    c.args(["query", REG_KEY, "/v", name]);
    let out = hidden(&mut c).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with(name) {
            let mut parts = line.splitn(3, "    ").map(|s| s.trim()).filter(|s| !s.is_empty());
            let _ = parts.next();
            let _ = parts.next();
            return parts.next().map(|s| s.to_string());
        }
    }
    None
}

/// The installed copy, if any: (folder, 0, version).
pub fn installed() -> Option<(PathBuf, u32, String)> {
    let dir = reg_query("InstallLocation")?;
    let ver = reg_query("DisplayVersion").unwrap_or_default();
    Some((PathBuf::from(dir), 0, ver))
}

fn ps_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "''"))
}

fn shortcut(lnk: &Path, target: &Path) {
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut({});$s.TargetPath={};$s.WorkingDirectory={};$s.IconLocation={};$s.Description='{}';$s.Save()",
        ps_quote(lnk),
        ps_quote(target),
        ps_quote(target.parent().unwrap_or(Path::new("."))),
        ps_quote(target),
        APP_NAME
    );
    let mut c = std::process::Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    let _ = hidden(&mut c).output();
}

fn start_menu_link() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Microsoft\\Windows\\Start Menu\\Programs").join(format!("{}.lnk", APP_NAME)))
}

fn desktop_link() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join("Desktop").join(format!("{}.lnk", APP_NAME)))
}

pub struct InstallOptions {
    pub dir: PathBuf,
    pub desktop: bool,
    pub start_menu: bool,
}

/// Copy this program into `dir` (waiting for a running copy to close), add the
/// guide and samples, shortcuts, the .orgm file type and the Windows
/// "Installed apps" entry with the version.
pub fn install(o: &InstallOptions) -> Result<PathBuf, String> {
    let src = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&o.dir).map_err(|e| format!("{}: {}", o.dir.display(), e))?;
    let target = o.dir.join(EXE_NAME);
    let same = src.canonicalize().ok() == target.canonicalize().ok();
    if !same {
        // the program being updated may still be closing: try for up to 20 s
        let mut last = String::new();
        let mut done = false;
        for _ in 0..80 {
            match std::fs::copy(&src, &target) {
                Ok(_) => {
                    done = true;
                    break;
                }
                Err(e) => {
                    last = e.to_string();
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            }
        }
        if !done {
            return Err(format!("{}: {}", target.display(), last));
        }
    }
    let _ = std::fs::write(o.dir.join("USER_GUIDE.md"), include_str!("../USER_GUIDE.md"));
    let _ = crate::export_samples(&o.dir.join("samples"));
    let source_folder = src.parent().map(|p| p.display().to_string()).unwrap_or_default();
    let info = serde_json::json!({
        "product": APP_NAME,
        "version": VERSION,
        "source_folder": source_folder,
    });
    let _ = std::fs::write(o.dir.join("install.json"), serde_json::to_string_pretty(&info).unwrap_or_default());
    if o.start_menu {
        if let Some(l) = start_menu_link() {
            shortcut(&l, &target);
        }
    }
    if o.desktop {
        if let Some(l) = desktop_link() {
            shortcut(&l, &target);
        }
    }
    let exe = target.display().to_string();
    reg_add(REG_KEY, Some("DisplayName"), "REG_SZ", APP_NAME);
    reg_add(REG_KEY, Some("DisplayVersion"), "REG_SZ", VERSION_LABEL);
    reg_add(REG_KEY, Some("Publisher"), "REG_SZ", APP_NAME);
    reg_add(REG_KEY, Some("InstallLocation"), "REG_SZ", &o.dir.display().to_string());
    reg_add(REG_KEY, Some("DisplayIcon"), "REG_SZ", &format!("{},0", exe));
    reg_add(REG_KEY, Some("UninstallString"), "REG_SZ", &format!("\"{}\" --uninstall", exe));
    reg_add(REG_KEY, Some("NoModify"), "REG_DWORD", "1");
    reg_add(REG_KEY, Some("NoRepair"), "REG_DWORD", "1");
    reg_add("HKCU\\Software\\Classes\\.orgm", None, "REG_SZ", "FlowchartMaster.Project");
    reg_add("HKCU\\Software\\Classes\\FlowchartMaster.Project", None, "REG_SZ", "Flowchart Master project");
    reg_add("HKCU\\Software\\Classes\\FlowchartMaster.Project\\DefaultIcon", None, "REG_SZ", &format!("{},0", exe));
    reg_add("HKCU\\Software\\Classes\\FlowchartMaster.Project\\shell\\open\\command", None, "REG_SZ", &format!("\"{}\" \"%1\"", exe));
    Ok(target)
}

/// `--uninstall`: remove shortcuts, file type and the Installed-apps entry,
/// then delete the program folder once this copy has closed.
pub fn uninstall() {
    let it = crate::util::system_is_italian();
    let dir = installed().map(|i| i.0).or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())));
    let ok = rfd::MessageDialog::new()
        .set_title(APP_NAME)
        .set_description(if it { "Disinstallare Flowchart Master? I tuoi file di progetto non vengono toccati." } else { "Uninstall Flowchart Master? Your project files are not touched." })
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if ok != rfd::MessageDialogResult::Yes {
        return;
    }
    for l in [start_menu_link(), desktop_link()].into_iter().flatten() {
        let _ = std::fs::remove_file(l);
    }
    for key in [REG_KEY, "HKCU\\Software\\Classes\\FlowchartMaster.Project", "HKCU\\Software\\Classes\\.orgm"] {
        let mut c = std::process::Command::new("reg");
        c.args(["delete", key, "/f"]);
        let _ = hidden(&mut c).output();
    }
    if let Some(d) = dir.filter(|d| d.join(EXE_NAME).is_file()) {
        let mut c = std::process::Command::new("cmd");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.raw_arg(format!("/c timeout /t 3 /nobreak >nul & rmdir /s /q \"{}\"", d.display()));
        }
        let _ = hidden(&mut c).spawn();
    }
}

/// Start an installer found in the update folder in update mode.
pub fn run_installer(f: &Found) -> Result<(), String> {
    std::process::Command::new(&f.path).args(["--install", "--update"]).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ GitHub releases

/// The project's GitHub repository (owner/name), where new releases are published.
pub const DEFAULT_REPO: &str = "Oneshotblu/FlowchartMaster";

fn user_agent() -> String {
    format!("FlowchartMaster-updater/{}", VERSION)
}

/// A release published on GitHub that is newer than this program.
#[derive(Clone, Debug)]
pub struct Remote {
    pub tag: String,
    pub version: String,
    pub release: Option<u32>,
    pub download_url: String,
    pub file_name: String,
    pub size: u64,
    pub page_url: String,
    pub notes: String,
}

/// What the program knows about updates right now (shown in the toolbar and in About).
#[derive(Clone, Debug)]
pub enum UpdateState {
    NotChecked,
    Checking,
    UpToDate { checked: String, latest: String },
    Available(Remote),
    Failed { checked: String, reason: String },
    Downloading { remote: Remote, done: u64, total: u64 },
    Downloaded { remote: Remote, path: PathBuf },
    DownloadFailed { remote: Remote, reason: String },
}

pub type Shared = std::sync::Arc<std::sync::Mutex<UpdateState>>;

fn now_label() -> String {
    // local wall-clock time is not available without extra crates: show the UTC time
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (h, m) = ((secs / 3600) % 24, (secs / 60) % 60);
    format!("{:02}:{:02} UTC", h, m)
}

fn version_from_tag(tag: &str) -> String {
    tag.trim().trim_start_matches(|c: char| !c.is_ascii_digit()).split(|c: char| !c.is_ascii_digit() && c != '.').next().unwrap_or("").to_string()
}

fn get_json(url: &str) -> Result<serde_json::Value, String> {
    let resp = ureq::get(url)
        .set("User-Agent", &user_agent())
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(20))
        .call();
    match resp {
        Ok(r) => r.into_string().map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())),
        Err(ureq::Error::Status(404, _)) => Err("404".into()),
        Err(ureq::Error::Status(code, _)) => Err(format!("GitHub HTTP {}", code)),
        Err(e) => Err(e.to_string()),
    }
}

/// Pick the program file of a release: the Setup file first, else any Windows executable.
fn pick_asset(assets: &[serde_json::Value]) -> Option<(String, String, u64)> {
    let entry = |a: &serde_json::Value| {
        Some((a["name"].as_str()?.to_string(), a["browser_download_url"].as_str()?.to_string(), a["size"].as_u64().unwrap_or(0)))
    };
    let mut exes: Vec<(String, String, u64)> = assets.iter().filter_map(entry).filter(|(n, _, _)| n.to_lowercase().ends_with(".exe")).collect();
    // this program is built for 64-bit Intel/AMD Windows: prefer the Setup file, never an ARM or 32-bit build
    let score = |n: &str| {
        let n = n.to_lowercase();
        let mut s = 0i32;
        if n.contains("setup") || n.contains("install") {
            s += 4;
        }
        if n.contains("flowchartmaster") {
            s += 2;
        }
        if n.contains("arm64") || n.contains("x86.") || n.contains("win32") || n.contains("-32") {
            s -= 10;
        }
        s
    };
    exes.sort_by_key(|(n, _, _)| -score(n));
    exes.into_iter().find(|(n, _, _)| score(n) > -5)
}

/// Ask GitHub for the newest release of `repo`. Ok(None) = this program is the latest.
/// Looks at published releases first; a repository without releases is searched
/// for an uploaded FlowchartMaster-Setup-<version>.exe in its main folders.
pub fn check_github(repo: &str) -> Result<(Option<Remote>, String), String> {
    let repo = repo.trim().trim_start_matches("https://github.com/").trim_end_matches('/').trim_end_matches(".git");
    let api = format!("https://api.github.com/repos/{}", repo);
    match get_json(&format!("{}/releases?per_page=10", api)) {
        Ok(v) => {
            let list = v.as_array().cloned().unwrap_or_default();
            let mut best: Option<Remote> = None;
            for r in list.iter().filter(|r| !r["draft"].as_bool().unwrap_or(false) && !r["prerelease"].as_bool().unwrap_or(false)) {
                let tag = r["tag_name"].as_str().unwrap_or("").to_string();
                let assets = r["assets"].as_array().cloned().unwrap_or_default();
                let Some((file_name, url, size)) = pick_asset(&assets) else { continue };
                let version = parse_setup_version(&file_name).unwrap_or_else(|| version_from_tag(&tag));
                if version.is_empty() {
                    continue;
                }
                let remote = Remote {
                    tag,
                    version,
                    release: None,
                    download_url: url,
                    file_name,
                    size,
                    page_url: r["html_url"].as_str().unwrap_or("").to_string(),
                    notes: r["body"].as_str().unwrap_or("").chars().take(3000).collect(),
                };
                if best.as_ref().map(|b| is_newer_version(&remote.version, &b.version)).unwrap_or(true) {
                    best = Some(remote);
                }
            }
            if let Some(b) = best {
                let label = b.version.clone();
                let newer = is_newer_version(&b.version, VERSION);
                return Ok((if newer { Some(b) } else { None }, label));
            }
        }
        Err(e) if e == "404" => {
            return Err(if crate::i18n::is_italian() {
                format!("il repository {} non è raggiungibile: è privato o non esiste (gli aggiornamenti si leggono solo da un repository pubblico)", repo)
            } else {
                format!("the repository {} can't be reached: it is private or doesn't exist (updates can only be read from a public repository)", repo)
            });
        }
        Err(e) => return Err(e),
    }
    // no releases with a program file: look for an uploaded setup file in the repository itself
    let mut best: Option<Remote> = None;
    for folder in ["", "dist", "release", "releases", "bin"] {
        let url = if folder.is_empty() { format!("{}/contents", api) } else { format!("{}/contents/{}", api, folder) };
        let Ok(v) = get_json(&url) else { continue };
        for f in v.as_array().cloned().unwrap_or_default() {
            let name = f["name"].as_str().unwrap_or("").to_string();
            let Some(version) = parse_setup_version(&name) else { continue };
            let Some(dl) = f["download_url"].as_str() else { continue };
            if best.as_ref().map(|b| is_newer_version(&version, &b.version)).unwrap_or(true) {
                best = Some(Remote {
                    tag: format!("v{}", version),
                    version,
                    release: None,
                    download_url: dl.to_string(),
                    file_name: name,
                    size: f["size"].as_u64().unwrap_or(0),
                    page_url: f["html_url"].as_str().unwrap_or("").to_string(),
                    notes: String::new(),
                });
            }
        }
    }
    match best {
        Some(b) => {
            let label = b.version.clone();
            let newer = is_newer_version(&b.version, VERSION);
            Ok((if newer { Some(b) } else { None }, label))
        }
        None => Err(if crate::i18n::is_italian() {
            "nel repository non c'è ancora nessuna release con il file del programma".to_string()
        } else {
            "the repository has no release with the program file yet".to_string()
        }),
    }
}

static PENDING: AtomicBool = AtomicBool::new(false);
static CHECK_ENABLED: AtomicBool = AtomicBool::new(true);

fn last_slot() -> &'static Mutex<Option<Instant>> {
    static L: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(None))
}

fn last_check() -> Option<Instant> {
    *last_slot().lock().ok()?
}

fn set_last_check(t: Instant) {
    if let Ok(mut g) = last_slot().lock() {
        *g = Some(t);
    }
}

fn spawn_check_with(repo: String, state: Shared, ctx: egui::Context, delay: Option<Duration>, wait_enabled: bool) {
    if let Ok(s) = state.lock() {
        if matches!(*s, UpdateState::Checking | UpdateState::Downloading { .. }) {
            return;
        }
    }
    if PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        if let Some(d) = delay {
            std::thread::sleep(d);
        }
        if wait_enabled && !CHECK_ENABLED.load(Ordering::Relaxed) {
            PENDING.store(false, Ordering::SeqCst);
            return;
        }
        if let Ok(mut s) = state.lock() {
            *s = UpdateState::Checking;
        }
        set_last_check(Instant::now());
        ctx.request_repaint();
        let result = check_github(&repo);
        if let Ok(mut s) = state.lock() {
            *s = match result {
                Ok((Some(r), _)) => UpdateState::Available(r),
                Ok((None, latest)) => UpdateState::UpToDate { checked: now_label(), latest },
                Err(reason) => UpdateState::Failed { checked: now_label(), reason },
            };
        }
        PENDING.store(false, Ordering::SeqCst);
        ctx.request_repaint();
    });
}

/// Check GitHub in the background and record the outcome in `state`.
/// The first check waits ~4 s after start-up; later calls start at once.
pub fn spawn_check(repo: String, state: Shared, ctx: egui::Context) {
    let first = last_check().is_none();
    spawn_check_with(repo, state, ctx, if first { Some(Duration::from_secs(4)) } else { None }, first);
}

/// Check GitHub now (manual "Check for updates").
pub fn spawn_check_now(repo: String, state: Shared, ctx: egui::Context) {
    spawn_check_with(repo, state, ctx, None, false);
}

/// First check ~4 s after start-up, then every 12 hours (normal mode only).
pub fn tick(app: &crate::app::App, ctx: &egui::Context) {
    if app.mode != crate::app::Mode::Normal {
        return;
    }
    let enabled = app.settings.update_check && app.settings.update_online;
    CHECK_ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled {
        return;
    }
    let busy = app.online.lock().map(|s| matches!(*s, UpdateState::Checking | UpdateState::Downloading { .. })).unwrap_or(false);
    if busy {
        return;
    }
    let twelve = Duration::from_secs(12 * 3600);
    match last_check() {
        None => {
            if !PENDING.load(Ordering::SeqCst) {
                spawn_check(app.settings.update_repo.clone(), app.online.clone(), ctx.clone());
            }
        }
        Some(t) => {
            let elapsed = t.elapsed();
            if elapsed >= twelve {
                spawn_check(app.settings.update_repo.clone(), app.online.clone(), ctx.clone());
            } else {
                ctx.request_repaint_after((twelve - elapsed).min(Duration::from_secs(3600)));
            }
        }
    }
}

fn downloads_folder() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Downloads")
}

/// Download the release's Setup file into Downloads as `.part`, then rename it,
/// in the background, with progress in `state`.
pub fn spawn_download(remote: Remote, state: Shared, ctx: egui::Context) {
    if let Ok(mut s) = state.lock() {
        *s = UpdateState::Downloading { remote: remote.clone(), done: 0, total: remote.size };
    }
    std::thread::spawn(move || {
        let res = (|| -> Result<PathBuf, String> {
            let resp = ureq::get(&remote.download_url)
                .set("User-Agent", &user_agent())
                .set("Accept", "application/octet-stream")
                .timeout(Duration::from_secs(600))
                .call()
                .map_err(|e| e.to_string())?;
            let header_total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
            let total = if remote.size > 0 { remote.size } else { header_total };
            let dir = downloads_folder();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(&remote.file_name);
            let part = dir.join(format!("{}.part", remote.file_name));
            let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
            let mut reader = resp.into_reader();
            let mut buf = vec![0u8; 64 * 1024];
            let mut done = 0u64;
            loop {
                let n = std::io::Read::read(&mut reader, &mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                std::io::Write::write_all(&mut out, &buf[..n]).map_err(|e| e.to_string())?;
                done += n as u64;
                if let Ok(mut s) = state.lock() {
                    *s = UpdateState::Downloading { remote: remote.clone(), done, total };
                }
                ctx.request_repaint();
            }
            drop(out);
            let fail = |msg: String| -> Result<PathBuf, String> {
                let _ = std::fs::remove_file(&part);
                Err(msg)
            };
            if total > 0 && done != total {
                return fail(format!("incomplete file ({} of {} bytes)", done, total));
            }
            let mut head = [0u8; 2];
            if std::fs::File::open(&part).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_err() || &head != b"MZ" {
                return fail("the downloaded file is not a Windows program".into());
            }
            let _ = std::fs::remove_file(&path);
            std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
            Ok(path)
        })();
        if let Ok(mut s) = state.lock() {
            *s = match res {
                Ok(path) => UpdateState::Downloaded { remote: remote.clone(), path },
                Err(reason) => UpdateState::DownloadFailed { remote: remote.clone(), reason },
            };
        }
        ctx.request_repaint();
    });
}

/// Start a downloaded installer in update mode.
pub fn run_downloaded(path: &Path) -> Result<(), String> {
    std::process::Command::new(path).args(["--install", "--update"]).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ update button and window

fn window_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::new("fm-update-window")).unwrap_or(false))
}

fn set_window_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| {
        if open {
            d.insert_temp(egui::Id::new("fm-update-window"), true);
        } else {
            d.remove_temp::<bool>(egui::Id::new("fm-update-window"));
        }
    });
}

fn remote_of(state: &UpdateState) -> Option<&Remote> {
    match state {
        UpdateState::Available(r)
        | UpdateState::Downloading { remote: r, .. }
        | UpdateState::Downloaded { remote: r, .. }
        | UpdateState::DownloadFailed { remote: r, .. } => Some(r),
        _ => None,
    }
}

fn is_skipped(remote: &Remote, skip: &str) -> bool {
    let s = skip.trim();
    if s.is_empty() {
        return false;
    }
    if s == remote.version || remote.release.map(|n| n.to_string() == s).unwrap_or(false) {
        return true;
    }
    !version_parts(s).is_empty() && !is_newer_version(&remote.version, s) && !is_newer_version(s, &remote.version)
}

fn human_size(n: u64) -> String {
    if n >= 1_048_576 {
        format!("{:.1} MB", n as f64 / 1_048_576.0)
    } else if n >= 1024 {
        format!("{:.0} KB", n as f64 / 1024.0)
    } else {
        format!("{} B", n)
    }
}

/// Manual "Check for updates" from the Help menu: open the window and check now.
pub fn manual_check(app: &mut crate::app::App) {
    let ctx = app.measure_ctx.clone();
    set_window_open(&ctx, true);
    spawn_check_now(app.settings.update_repo.clone(), app.online.clone(), ctx);
}

/// Red update button in the toolbar and the update window.
pub fn ui(app: &mut crate::app::App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    tick(app, &ctx);
    let state = app.online.lock().map(|s| s.clone()).unwrap_or(UpdateState::NotChecked);
    if let Some(r) = remote_of(&state) {
        if !is_skipped(r, &app.settings.update_skip) {
            let red = egui::Color32::from_rgb(214, 48, 49);
            let red_hover = egui::Color32::from_rgb(235, 60, 60);
            let t = ui.ctx().input(|i| i.time) as f32;
            let glow = 0.75 + 0.25 * (t * 2.5).sin().abs();
            let label = crate::i18n::t("upd.update");
            let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(13.0), egui::Color32::WHITE);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 40.0, 26.0), egui::Sense::click());
            let fill = if resp.hovered() { red_hover } else { red.gamma_multiply(glow).to_opaque() };
            let p = ui.painter();
            p.rect_filled(rect, 6.0, fill);
            // download arrow, drawn
            let c = egui::pos2(rect.left() + 15.0, rect.center().y);
            let s = egui::Stroke::new(1.8, egui::Color32::WHITE);
            p.line_segment([c + egui::vec2(0.0, -6.0), c + egui::vec2(0.0, 4.0)], s);
            p.line_segment([c + egui::vec2(-4.0, 0.0), c + egui::vec2(0.0, 4.5)], s);
            p.line_segment([c + egui::vec2(4.0, 0.0), c + egui::vec2(0.0, 4.5)], s);
            p.line_segment([c + egui::vec2(-6.0, 7.0), c + egui::vec2(6.0, 7.0)], s);
            p.text(egui::pos2(rect.left() + 28.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), egui::Color32::WHITE);
            ui.ctx().request_repaint_after(Duration::from_millis(60));
            app.hud.update_button = true;
            if resp.on_hover_text(crate::i18n::t("upd.button_tip")).clicked() {
                set_window_open(&ctx, true);
            }
        }
    }
    update_window(app, &ctx);
}

fn update_window(app: &mut crate::app::App, ctx: &egui::Context) {
    use crate::update::UpdateState as U;
    if !window_open(ctx) {
        return;
    }
    let state = app.online.lock().map(|s| s.clone()).unwrap_or(U::NotChecked);
    let remote = remote_of(&state).cloned();
    let mut keep = true;
    let mut start_dl = false;
    let mut install: Option<PathBuf> = None;
    let mut skip = false;
    let mut close = false;
    let mut recheck = false;
    let red = egui::Color32::from_rgb(214, 48, 49);
    egui::Window::new(crate::i18n::t("upd.title"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .open(&mut keep)
        .show(ctx, |ui| {
            ui.set_min_width(460.0);
            ui.label(format!("{} {}", crate::i18n::t("upd.version"), VERSION_LABEL));
            if let Some(r) = &remote {
                ui.label(egui::RichText::new(format!("{} {}", crate::i18n::t("upd.new_version"), r.version)).strong().color(red));
            }
            match &state {
                U::NotChecked | U::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(crate::i18n::t("upd.checking"));
                    });
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
                U::UpToDate { checked, latest } => {
                    ui.label(egui::RichText::new(crate::i18n::t("upd.up_to_date")).strong().color(egui::Color32::from_rgb(40, 150, 70)));
                    ui.label(egui::RichText::new(format!("{} {} · {} {}", crate::i18n::t("upd.latest_online"), latest, crate::i18n::t("upd.checked_at"), checked)).small().weak());
                }
                U::Failed { checked, reason } => {
                    ui.label(egui::RichText::new(crate::i18n::t("upd.failed")).strong().color(egui::Color32::from_rgb(200, 110, 20)));
                    ui.label(egui::RichText::new(format!("{} ({} {})", reason, crate::i18n::t("upd.checked_at"), checked)).small().weak());
                }
                _ => {}
            }
            if let Some(r) = &remote {
                if !r.notes.trim().is_empty() {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(crate::i18n::t("upd.notes")).strong());
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        ui.label(egui::RichText::new(r.notes.trim()).small());
                    });
                }
                ui.add_space(6.0);
                match &state {
                    U::Downloading { done, total, .. } => {
                        let f = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
                        ui.add(egui::ProgressBar::new(f).show_percentage().animate(true));
                        ui.label(egui::RichText::new(format!("{} / {}", human_size(*done), human_size(*total))).small().weak());
                        ctx.request_repaint_after(Duration::from_millis(100));
                    }
                    U::Downloaded { path, .. } => {
                        ui.label(egui::RichText::new(format!("{}: {}", crate::i18n::t("upd.downloaded"), path.display())).small());
                        ui.label(egui::RichText::new(crate::i18n::t("upd.ready")).small().weak());
                    }
                    U::DownloadFailed { reason, .. } => {
                        ui.colored_label(egui::Color32::from_rgb(200, 50, 30), format!("{} {}", crate::i18n::t("upd.download_failed"), reason));
                    }
                    _ => {}
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    match &state {
                        U::Available(_) | U::DownloadFailed { .. } => {
                            let b = egui::Button::new(egui::RichText::new(crate::i18n::t("upd.download_update")).strong().color(egui::Color32::WHITE)).fill(red).min_size(egui::vec2(170.0, 30.0));
                            if ui.add(b).clicked() {
                                start_dl = true;
                            }
                            if ui.button(crate::i18n::t("upd.skip")).clicked() {
                                skip = true;
                            }
                        }
                        U::Downloaded { path, .. } => {
                            let b = egui::Button::new(egui::RichText::new(crate::i18n::t("upd.install")).strong().color(egui::Color32::WHITE)).fill(red).min_size(egui::vec2(150.0, 30.0));
                            if ui.add(b).clicked() {
                                install = Some(path.clone());
                            }
                        }
                        _ => {}
                    }
                    let later = if matches!(state, U::Downloading { .. }) { crate::i18n::t("upd.background") } else { crate::i18n::t("upd.later") };
                    if ui.button(later).clicked() {
                        close = true;
                    }
                    if !r.page_url.is_empty() && ui.link(crate::i18n::t("upd.open_page")).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(&r.page_url));
                    }
                });
                if matches!(state, U::Available(_)) {
                    ui.label(egui::RichText::new(crate::i18n::t("upd.download_hint")).small().weak());
                }
            } else if matches!(state, U::NotChecked | U::UpToDate { .. } | U::Failed { .. }) {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::t("upd.check_now")).clicked() {
                        recheck = true;
                    }
                    if ui.button(crate::i18n::t("upd.later")).clicked() {
                        close = true;
                    }
                });
            }
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || !keep {
        close = true;
    }
    if start_dl {
        if let Some(r) = &remote {
            spawn_download(r.clone(), app.online.clone(), ctx.clone());
        }
    }
    if skip {
        if let Some(r) = &remote {
            app.settings.update_skip = r.version.clone();
            if app.mode == crate::app::Mode::Normal {
                app.settings.save();
            }
            if let Ok(mut s) = app.online.lock() {
                *s = U::UpToDate { checked: String::new(), latest: format!("{} ({})", r.version, crate::i18n::t("upd.skipped")) };
            }
        }
        close = true;
    }
    if recheck {
        let c = app.measure_ctx.clone();
        spawn_check_now(app.settings.update_repo.clone(), app.online.clone(), c);
    }
    if let Some(path) = install {
        match run_downloaded(&path) {
            Ok(()) => {
                close = true;
                app.request(crate::app::PendingAction::Quit);
            }
            Err(e) => {
                app.dialog = crate::app::Dialog::Message(crate::i18n::t("upd.title").into(), e);
                close = true;
            }
        }
    }
    if close {
        set_window_open(ctx, false);
    }
}

/// Self-test helpers: semver comparison and asset file names.
pub fn selftest() -> (bool, String) {
    let legacy = parse_setup_version("FlowchartMaster-Setup-1.1.0-r3.exe");
    let current = parse_setup_version("FlowchartMaster-Setup-1.2.0.exe");
    let gt = legacy.as_deref().map(|v| is_newer_version("1.2.0", v)).unwrap_or(false) && is_newer_version("1.2.0", "1.1.0-r3");
    let eq = !is_newer_version("1.2.0", "1.2.0") && !is_newer_version("1.2.0", "1.2.0");
    let ten = is_newer_version("1.10.0", "1.9.9");
    let ok = legacy.as_deref() == Some("1.1.0") && current.as_deref() == Some("1.2.0") && gt && eq && ten && parse_setup_version("other-1.2.0.exe").is_none();
    let detail = format!(
        "asset names: {:?} → {:?}, {:?} → {:?}; semver: 1.2.0 > 1.1.0-r3 {}, 1.2.0 = 1.2.0 {}, 1.10.0 > 1.9.9 {}",
        "FlowchartMaster-Setup-1.2.0.exe", current, "FlowchartMaster-Setup-1.1.0-r3.exe", legacy, gt, eq, ten
    );
    (ok, detail)
}

// ------------------------------------------------------------------ installer window

enum Phase {
    Ready,
    Done(Result<PathBuf, String>),
}

pub struct SetupApp {
    dir: String,
    desktop: bool,
    start_menu: bool,
    launch: bool,
    installed: Option<(PathBuf, u32, String)>,
    auto: bool,
    phase: Phase,
    frame: u64,
    shot: Option<PathBuf>,
}

impl SetupApp {
    pub fn new(cc: &eframe::CreationContext, auto_update: bool, shot: Option<PathBuf>) -> SetupApp {
        crate::fonts::install(&cc.egui_ctx);
        crate::fonts::apply_ui_theme(&cc.egui_ctx, if shot.is_some() { "light" } else { "system" });
        crate::i18n::set_italian(crate::util::system_is_italian());
        let installed = installed();
        let dir = installed.as_ref().map(|i| i.0.clone()).unwrap_or_else(default_install_dir);
        SetupApp {
            dir: dir.display().to_string(),
            desktop: installed.is_none(),
            start_menu: true,
            launch: true,
            installed,
            auto: auto_update,
            phase: Phase::Ready,
            frame: 0,
            shot,
        }
    }

    fn run(&mut self) {
        let o = InstallOptions { dir: PathBuf::from(&self.dir), desktop: self.desktop, start_menu: self.start_menu };
        self.phase = Phase::Done(install(&o));
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        let it = crate::i18n::is_italian();
        if self.auto && self.frame == 3 && matches!(self.phase, Phase::Ready) {
            self.run();
            if let Phase::Done(Ok(exe)) = &self.phase {
                let _ = std::process::Command::new(exe).spawn();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        egui::TopBottomPanel::top("head").show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let tex = icon_texture(ctx);
                ui.image((tex.id(), egui::vec2(56.0, 56.0)));
                ui.vertical(|ui| {
                    ui.heading(egui::RichText::new(APP_NAME).strong().size(24.0));
                    ui.label(format!("{} {}", if it { "Installazione · versione" } else { "Setup · version" }, VERSION_LABEL));
                });
            });
            ui.add_space(8.0);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            match &self.phase {
                Phase::Ready => {
                    if let Some((d, _rel, ver)) = &self.installed {
                        let inst_newer = is_newer_version(ver, VERSION);
                        let this_newer = is_newer_version(VERSION, ver);
                        let msg = if inst_newer {
                            if it {
                                format!("È già installata una versione più recente ({}) in {}. Puoi comunque installare questa.", ver, d.display())
                            } else {
                                format!("A newer version ({}) is already installed in {}. You can still install this one.", ver, d.display())
                            }
                        } else if !this_newer && !version_parts(ver).is_empty() {
                            if it {
                                format!("Questa versione è già installata in {}: verrà reinstallata.", d.display())
                            } else {
                                format!("This version is already installed in {}: it will be reinstalled.", d.display())
                            }
                        } else if it {
                            format!("Aggiornamento: la versione installata ({}) in {} verrà sostituita. I tuoi progetti e le impostazioni restano.", ver, d.display())
                        } else {
                            format!("Update: the installed version ({}) in {} will be replaced. Your projects and settings stay.", ver, d.display())
                        };
                        ui.label(egui::RichText::new(msg).strong());
                        ui.add_space(6.0);
                    }
                    ui.label(if it { "Cartella di installazione" } else { "Install folder" });
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.dir).desired_width(400.0));
                        if ui.button(if it { "Sfoglia…" } else { "Browse…" }).clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                self.dir = p.join(APP_NAME).display().to_string();
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.checkbox(&mut self.start_menu, if it { "Collegamento nel menu Start" } else { "Start menu shortcut" });
                    ui.checkbox(&mut self.desktop, if it { "Collegamento sul desktop" } else { "Desktop shortcut" });
                    ui.checkbox(&mut self.launch, if it { "Avvia Flowchart Master alla fine" } else { "Start Flowchart Master when done" });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(if it {
                            "Nessun diritto di amministratore, nessuna connessione internet. Gli aggiornamenti futuri vengono cercati nella cartella da cui avvii questa installazione (modificabile nelle Impostazioni)."
                        } else {
                            "No administrator rights, no internet connection. Future updates are looked for in the folder you run this setup from (changeable in Settings)."
                        })
                        .small()
                        .weak(),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(egui::RichText::new(if it { "Installa" } else { "Install" }).strong()).min_size(egui::vec2(110.0, 30.0))).clicked() {
                            self.run();
                            if let Phase::Done(Ok(exe)) = &self.phase {
                                if self.launch {
                                    let _ = std::process::Command::new(exe).spawn();
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                        }
                        if ui.add(egui::Button::new(if it { "Annulla" } else { "Cancel" }).min_size(egui::vec2(90.0, 30.0))).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                }
                Phase::Done(Ok(exe)) => {
                    ui.label(egui::RichText::new(if it { "Installazione completata." } else { "Installation complete." }).strong().size(16.0));
                    ui.label(exe.display().to_string());
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button(if it { "Avvia Flowchart Master" } else { "Start Flowchart Master" }).clicked() {
                            let _ = std::process::Command::new(exe).spawn();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button(if it { "Chiudi" } else { "Close" }).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                }
                Phase::Done(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(200, 50, 30), if it { "Installazione non riuscita:" } else { "Installation failed:" });
                    ui.label(e);
                    if ui.button(if it { "Riprova" } else { "Try again" }).clicked() {
                        self.phase = Phase::Ready;
                    }
                }
            }
        });
        // diagnostic picture of the installer window
        if let Some(out) = self.shot.clone() {
            if self.frame == 30 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let img = ctx.input(|i| {
                i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
            });
            if let Some(img) = img {
                let (w, h) = (img.size[0] as u32, img.size[1] as u32);
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(buf) = image::RgbaImage::from_raw(w, h, bytes) {
                    let _ = buf.save(&out);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
    }
}

/// The program icon (the person's picture) for windows and the installer.
pub fn icon_rgba(size: u32) -> (Vec<u8>, u32) {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png")).map(|i| i.to_rgba8()).ok();
    match img {
        Some(i) => {
            let i = if i.width() != size { image::imageops::resize(&i, size, size, image::imageops::FilterType::Triangle) } else { i };
            (i.into_raw(), size)
        }
        None => (vec![0; (size * size * 4) as usize], size),
    }
}

fn icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("setup-icon");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let (rgba, s) = icon_rgba(128);
    let tex = ctx.load_texture("setup-icon", egui::ColorImage::from_rgba_unmultiplied([s as usize, s as usize], &rgba), Default::default());
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}
