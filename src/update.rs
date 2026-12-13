//! Name and release number, the installer, and updates.
//!
//! One executable does everything: saved as `FlowchartMaster-Setup-<version>-r<release>.exe`
//! (or started with `--install`) it is the installer; installed it is the program.
//! Updates are looked for in a folder (local or on the company network) where new
//! setup files are dropped: by default the folder the program was installed from.
//! Nothing goes on the internet.

use eframe::egui;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Flowchart Master";
pub const EXE_NAME: &str = "FlowchartMaster.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASE_STR: &str = env!("FM_RELEASE");
pub const VERSION_LABEL: &str = concat!(env!("CARGO_PKG_VERSION"), " (release ", env!("FM_RELEASE"), ")");
const REG_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\FlowchartMaster";

pub fn release() -> u32 {
    RELEASE_STR.parse().unwrap_or(1)
}

/// File name of this build's installer.
pub fn setup_file_name() -> String {
    format!("FlowchartMaster-Setup-{}-r{}.exe", VERSION, RELEASE_STR)
}

/// A newer installer found in the update folder.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub version: String,
    pub release: u32,
}

/// Version and release from an installer's file name.
pub fn parse_setup_name(name: &str) -> Option<(String, u32)> {
    let low = name.to_lowercase();
    let rest = low.strip_prefix("flowchartmaster-setup-")?.strip_suffix(".exe")?;
    let (ver, rel) = rest.rsplit_once("-r")?;
    Some((ver.to_string(), rel.parse().ok()?))
}

/// The newest installer in `folder` with a higher release than this program.
pub fn scan(folder: &Path) -> Option<Found> {
    let rd = std::fs::read_dir(folder).ok()?;
    let mut best: Option<Found> = None;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some((version, rel)) = parse_setup_name(&name) {
            if rel > release() && best.as_ref().map(|b| rel > b.release).unwrap_or(true) {
                best = Some(Found { path: e.path(), version, release: rel });
            }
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

/// The installed copy, if any: (folder, release, version).
pub fn installed() -> Option<(PathBuf, u32, String)> {
    let dir = reg_query("InstallLocation")?;
    let rel = reg_query("Release").and_then(|r| u32::from_str_radix(r.trim_start_matches("0x"), 16).ok()).unwrap_or(0);
    let ver = reg_query("DisplayVersion").unwrap_or_default();
    Some((PathBuf::from(dir), rel, ver))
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
/// "Installed apps" entry with the release number.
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
        "release": release(),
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
    reg_add(REG_KEY, Some("Release"), "REG_DWORD", &release().to_string());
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

/// Numbers in a version text ("v1.2.0" → [1, 2, 0]).
fn version_parts(v: &str) -> Vec<u32> {
    v.trim_start_matches(|c: char| !c.is_ascii_digit()).split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).take(3).collect()
}

/// Release number written in a tag or file name as "r<N>" ("v1.2.0-r3", "r3", "release-3").
fn release_in(text: &str) -> Option<u32> {
    let low = text.to_lowercase();
    if let Some((_, rel)) = low.rsplit_once("-r").or_else(|| low.rsplit_once("release-")) {
        let digits: String = rel.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse() {
            return Some(n);
        }
    }
    let digits: String = low.strip_prefix('r')?.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Newer than this program: a higher version, or the same version with a higher release number
/// (a higher release number alone also counts when the version isn't written).
fn is_newer(version: &str, rel: Option<u32>) -> bool {
    let (a, b) = (version_parts(version), version_parts(VERSION));
    if !a.is_empty() && a > b {
        return true;
    }
    if !a.is_empty() && a < b {
        return false;
    }
    rel.map(|r| r > release()).unwrap_or(false)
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
/// for an uploaded FlowchartMaster-Setup-<version>-r<N>.exe in its main folders.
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
                let from_name = parse_setup_name(&file_name);
                let version = from_name.as_ref().map(|x| x.0.clone()).unwrap_or_else(|| tag.trim_start_matches(|c: char| !c.is_ascii_digit()).to_string());
                let rel = from_name.map(|x| x.1).or_else(|| release_in(&tag));
                let remote = Remote {
                    tag: tag.clone(),
                    version,
                    release: rel,
                    download_url: url,
                    file_name,
                    size,
                    page_url: r["html_url"].as_str().unwrap_or("").to_string(),
                    notes: r["body"].as_str().unwrap_or("").chars().take(3000).collect(),
                };
                let rank = |x: &Remote| (x.release.unwrap_or(0), version_parts(&x.version));
                if best.as_ref().map(|b| rank(&remote) > rank(b)).unwrap_or(true) {
                    best = Some(remote);
                }
            }
            if let Some(b) = best {
                let label = match b.release {
                    Some(r) => format!("{} (release {})", b.version, r),
                    None => b.version.clone(),
                };
                let newer = is_newer(&b.version, b.release);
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
            let Some((version, rel)) = parse_setup_name(&name) else { continue };
            let Some(dl) = f["download_url"].as_str() else { continue };
            if best.as_ref().map(|b| Some(rel) > b.release).unwrap_or(true) {
                best = Some(Remote {
                    tag: format!("r{}", rel),
                    version,
                    release: Some(rel),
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
            let label = format!("{} (release {})", b.version, b.release.unwrap_or(0));
            let newer = is_newer(&b.version, b.release);
            Ok((if newer { Some(b) } else { None }, label))
        }
        None => Err(if crate::i18n::is_italian() {
            "nel repository non c'è ancora nessuna release con il file del programma".to_string()
        } else {
            "the repository has no release with the program file yet".to_string()
        }),
    }
}

/// Check GitHub in the background and record the outcome in `state`.
pub fn spawn_check(repo: String, state: Shared, ctx: egui::Context) {
    if let Ok(mut s) = state.lock() {
        if matches!(*s, UpdateState::Checking | UpdateState::Downloading { .. }) {
            return;
        }
        *s = UpdateState::Checking;
    }
    std::thread::spawn(move || {
        let result = check_github(&repo);
        if let Ok(mut s) = state.lock() {
            *s = match result {
                Ok((Some(r), _)) => UpdateState::Available(r),
                Ok((None, latest)) => UpdateState::UpToDate { checked: now_label(), latest },
                Err(reason) => UpdateState::Failed { checked: now_label(), reason },
            };
        }
        ctx.request_repaint();
    });
}

/// Download the release's program file to the temporary folder (as a Setup file)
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
                .timeout(std::time::Duration::from_secs(600))
                .call()
                .map_err(|e| e.to_string())?;
            let total = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(remote.size);
            let dir = std::env::temp_dir().join("FlowchartMaster-update");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let rel = remote.release.map(|r| format!("-r{}", r)).unwrap_or_default();
            let path = dir.join(format!("FlowchartMaster-Setup-{}{}.exe", remote.version, rel));
            let part = path.with_extension("part");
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
            if done < 100_000 {
                return Err(format!("download too small ({} bytes)", done));
            }
            let mut head = [0u8; 2];
            if std::fs::File::open(&part).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_err() || &head != b"MZ" {
                return Err("the downloaded file is not a Windows program".into());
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
                    if let Some((d, rel, ver)) = &self.installed {
                        let msg = if *rel > release() {
                            if it {
                                format!("È già installata una release più recente ({}) in {}. Puoi comunque installare questa.", ver, d.display())
                            } else {
                                format!("A newer release ({}) is already installed in {}. You can still install this one.", ver, d.display())
                            }
                        } else if *rel == release() {
                            if it {
                                format!("Questa release è già installata in {}: verrà reinstallata.", d.display())
                            } else {
                                format!("This release is already installed in {}: it will be reinstalled.", d.display())
                            }
                        } else if it {
                            format!("Aggiornamento: la release installata ({}) in {} verrà sostituita. I tuoi progetti e le impostazioni restano.", ver, d.display())
                        } else {
                            format!("Update: the installed release ({}) in {} will be replaced. Your projects and settings stay.", ver, d.display())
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
