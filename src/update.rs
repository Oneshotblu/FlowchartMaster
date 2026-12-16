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

// ------------------------------------------------------------------ where the program lives

/// Folder name inside "Program Files" and "Programs" (versions 1.1 and 1.2.0 used `APP_NAME`, with a space).
pub const DIR_NAME: &str = "FlowchartMaster";
const UNINSTALL_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\FlowchartMaster";

/// Who the installation is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// Program Files, common Start menu, HKLM: needs administrator rights.
    AllUsers,
    /// The person's profile, HKCU: never needs administrator rights.
    CurrentUser,
}

impl Scope {
    fn hive(self) -> &'static str {
        if self == Scope::AllUsers { "HKLM" } else { "HKCU" }
    }
    fn uninstall_key(self) -> String {
        format!("{}\\{}", self.hive(), UNINSTALL_SUBKEY)
    }
    fn classes(self) -> String {
        format!("{}\\Software\\Classes", self.hive())
    }
    fn arg(self) -> &'static str {
        if self == Scope::AllUsers { "all" } else { "user" }
    }
    fn from_arg(s: &str) -> Option<Scope> {
        match s {
            "all" => Some(Scope::AllUsers),
            "user" => Some(Scope::CurrentUser),
            _ => None,
        }
    }
}

/// The Windows folders the installer works with (replaceable by test folders).
#[derive(Clone, Debug)]
pub struct Roots {
    pub program_files: PathBuf,
    pub local_programs: PathBuf,
    pub start_menu_user: PathBuf,
    pub start_menu_common: PathBuf,
    pub desktop_user: PathBuf,
    pub desktop_public: PathBuf,
}

impl Roots {
    /// The real folders of this PC (the real "Program Files", whatever Explorer calls it).
    pub fn real() -> Roots {
        let env = |n: &str| std::env::var_os(n).map(PathBuf::from);
        let profile = env("USERPROFILE").unwrap_or_else(std::env::temp_dir);
        let start = "Microsoft\\Windows\\Start Menu\\Programs";
        Roots {
            program_files: env("ProgramW6432").or_else(|| env("ProgramFiles")).unwrap_or_else(|| PathBuf::from("C:\\Program Files")),
            local_programs: env("LOCALAPPDATA").unwrap_or_else(|| profile.join("AppData\\Local")).join("Programs"),
            start_menu_user: env("APPDATA").unwrap_or_else(|| profile.join("AppData\\Roaming")).join(start),
            start_menu_common: env("ProgramData").unwrap_or_else(|| PathBuf::from("C:\\ProgramData")).join(start),
            desktop_user: profile.join("Desktop"),
            desktop_public: env("PUBLIC").unwrap_or_else(|| PathBuf::from("C:\\Users\\Public")).join("Desktop"),
        }
    }

    /// Test folders under `base` (nothing real is touched).
    pub fn under(base: &Path) -> Roots {
        Roots {
            program_files: base.join("Program Files"),
            local_programs: base.join("Local\\Programs"),
            start_menu_user: base.join("Roaming\\Start Menu"),
            start_menu_common: base.join("ProgramData\\Start Menu"),
            desktop_user: base.join("User\\Desktop"),
            desktop_public: base.join("Public\\Desktop"),
        }
    }

    /// Standard folder for each mode.
    pub fn install_dir(&self, scope: Scope) -> PathBuf {
        match scope {
            Scope::AllUsers => self.program_files.join(DIR_NAME),
            Scope::CurrentUser => self.local_programs.join(DIR_NAME),
        }
    }

    /// Where versions 1.1 / 1.2.0 installed (name with a space).
    pub fn legacy_dir(&self) -> PathBuf {
        self.local_programs.join(APP_NAME)
    }

    fn start_link(&self, scope: Scope) -> PathBuf {
        let base = if scope == Scope::AllUsers { &self.start_menu_common } else { &self.start_menu_user };
        base.join(format!("{}.lnk", APP_NAME))
    }

    fn desktop_link(&self, scope: Scope) -> PathBuf {
        let base = if scope == Scope::AllUsers { &self.desktop_public } else { &self.desktop_user };
        base.join(format!("{}.lnk", APP_NAME))
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.display().to_string().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(a) == norm(b)
}

/// An installation found on this PC.
#[derive(Clone, Debug, PartialEq)]
pub struct Install {
    pub dir: PathBuf,
    pub scope: Scope,
    pub version: String,
}

/// Installations found, in this order: registry of the person, registry of the PC
/// (`reg` = what those two entries say: InstallLocation and DisplayVersion), then the
/// standard folders. Only folders that really hold the program count.
pub fn find_installs(roots: &Roots, reg: [Option<(PathBuf, String)>; 2]) -> Vec<Install> {
    let [user, all] = reg;
    let mut cands: Vec<(PathBuf, Scope, String)> = Vec::new();
    if let Some((d, v)) = user {
        cands.push((d, Scope::CurrentUser, v));
    }
    if let Some((d, v)) = all {
        cands.push((d, Scope::AllUsers, v));
    }
    cands.push((roots.install_dir(Scope::CurrentUser), Scope::CurrentUser, String::new()));
    cands.push((roots.install_dir(Scope::AllUsers), Scope::AllUsers, String::new()));
    cands.push((roots.legacy_dir(), Scope::CurrentUser, String::new()));
    let mut out: Vec<Install> = Vec::new();
    for (dir, scope, v) in cands {
        if !dir.join(EXE_NAME).is_file() || out.iter().any(|i| same_path(&i.dir, &dir)) {
            continue;
        }
        let version = if v.is_empty() {
            std::fs::read_to_string(dir.join("install.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|j| j["version"].as_str().map(|s| s.to_string()))
                .unwrap_or_default()
        } else {
            v
        };
        out.push(Install { dir, scope, version });
    }
    out
}

/// Installations of this PC right now (reads the real registry, changes nothing).
pub fn current_installs(roots: &Roots) -> Vec<Install> {
    let read = |s: Scope| reg_query(&s.uninstall_key(), "InstallLocation").map(|d| (PathBuf::from(d), reg_query(&s.uninstall_key(), "DisplayVersion").unwrap_or_default()));
    find_installs(roots, [read(Scope::CurrentUser), read(Scope::AllUsers)])
}

/// Update mode: same mode and folder as the installation in use. The folder of
/// versions 1.1 / 1.2.0 becomes the new standard one; a folder the person chose is kept.
pub fn update_target(installs: &[Install], roots: &Roots) -> Option<(Scope, PathBuf)> {
    let i = installs.first()?;
    let dir = if same_path(&i.dir, &roots.legacy_dir()) { roots.install_dir(i.scope) } else { i.dir.clone() };
    Some((i.scope, dir))
}

// ------------------------------------------------------------------ system helpers

fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    cmd
}

fn reg_add(key: &str, name: Option<&str>, kind: &str, data: &str) -> bool {
    let mut c = std::process::Command::new("reg");
    c.arg("add").arg(key);
    match name {
        Some(n) => c.arg("/v").arg(n),
        None => c.arg("/ve"),
    };
    c.arg("/t").arg(kind).arg("/d").arg(data).arg("/f");
    hidden(&mut c).output().map(|o| o.status.success()).unwrap_or(false)
}

fn reg_query(key: &str, name: &str) -> Option<String> {
    let mut c = std::process::Command::new("reg");
    c.args(["query", key, "/v", name]);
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

/// True when this process has administrator rights (the key is readable only then).
pub fn is_elevated() -> bool {
    let mut c = std::process::Command::new("reg");
    c.args(["query", "HKU\\S-1-5-19"]);
    hidden(&mut c).output().map(|o| o.status.success()).unwrap_or(false)
}

fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.to_string();
    }
    format!("\"{}\"", a.replace('"', "\\\""))
}

/// Start this program again with administrator rights (Windows asks the person to confirm).
/// False when the person says no or has no such rights.
#[cfg(windows)]
pub fn relaunch_elevated(args: &[String]) -> bool {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let Ok(exe) = std::env::current_exe() else { return false };
    let params = args.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ");
    let r = unsafe { ShellExecuteW(HWND::default(), w!("runas"), &HSTRING::from(exe.as_os_str()), &HSTRING::from(params), PCWSTR::null(), SW_SHOWNORMAL) };
    (r.0 as isize) > 32
}

#[cfg(not(windows))]
pub fn relaunch_elevated(_args: &[String]) -> bool {
    false
}

fn ps_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "''"))
}

fn shortcut(lnk: &Path, target: &Path) {
    if let Some(parent) = lnk.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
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

/// Start the program; a setup running with administrator rights lets Explorer do it so the program does not inherit them.
fn launch_program(exe: &Path, elevated: bool) {
    let _ = if elevated { std::process::Command::new("explorer").arg(exe).spawn() } else { std::process::Command::new(exe).spawn() };
}

// ------------------------------------------------------------------ what to remove

/// Sample files written by setup (`<key>_en|it.orgm|png`): only these are removed from `samples`.
fn is_setup_sample(name: &str) -> bool {
    let low = name.to_lowercase();
    ["_en.orgm", "_it.orgm", "_en.png", "_it.png"].iter().any(|suf| low.strip_suffix(suf).map(|k| crate::samples::TEMPLATES.iter().any(|t| t.key == k)).unwrap_or(false))
}

/// What removing an installation deletes. Never settings, recent files, recovery or documents.
#[derive(Debug, Default)]
pub struct Cleanup {
    pub files: Vec<PathBuf>,
    pub links: Vec<PathBuf>,
    /// Removed only when empty (deepest first): a folder with the person's own files stays.
    pub dirs: Vec<PathBuf>,
    pub reg_keys: Vec<String>,
}

/// Plan the removal of `old`. `keep_links` are the shortcuts the new installation just made;
/// `keep_registry` is true when the new installation shares the old one's registry keys.
pub fn plan_cleanup(old: &Install, roots: &Roots, keep_links: &[PathBuf], keep_registry: bool) -> Cleanup {
    let mut c = Cleanup::default();
    for n in [EXE_NAME, "USER_GUIDE.md", "install.json"] {
        let p = old.dir.join(n);
        if p.is_file() {
            c.files.push(p);
        }
    }
    let samples = old.dir.join("samples");
    if let Ok(rd) = std::fs::read_dir(&samples) {
        for f in rd.flatten() {
            if f.path().is_file() && is_setup_sample(&f.file_name().to_string_lossy()) {
                c.files.push(f.path());
            }
        }
    }
    for l in [roots.start_link(old.scope), roots.desktop_link(old.scope)] {
        if l.is_file() && !keep_links.iter().any(|k| same_path(k, &l)) {
            c.links.push(l);
        }
    }
    c.dirs = vec![samples, old.dir.clone()];
    if !keep_registry {
        let classes = old.scope.classes();
        c.reg_keys = vec![old.scope.uninstall_key(), format!("{}\\FlowchartMaster.Project", classes), format!("{}\\.orgm", classes)];
    }
    c
}

/// Delete the files and shortcuts, then the folders that are empty. Returns what could not be deleted (in use).
pub fn apply_files(c: &Cleanup) -> Vec<PathBuf> {
    let mut left = Vec::new();
    for f in c.files.iter().chain(&c.links) {
        if f.exists() && std::fs::remove_file(f).is_err() {
            left.push(f.clone());
        }
    }
    for d in &c.dirs {
        let _ = std::fs::remove_dir(d); // fails (and leaves it) when not empty
    }
    left
}

fn apply_registry(c: &Cleanup) {
    for key in &c.reg_keys {
        let mut cmd = std::process::Command::new("reg");
        cmd.args(["delete", key, "/f"]);
        let _ = hidden(&mut cmd).output();
    }
}

/// Files still in use (the running program): a hidden `cmd` retries for ~20 s after this process ends, then removes the empty folders.
fn schedule_removal(files: &[PathBuf], dirs: &[PathBuf]) {
    let mut parts: Vec<String> = files
        .iter()
        .map(|f| format!("(for /l %i in (1,1,20) do @if exist \"{0}\" (del /f /q \"{0}\" >nul 2>&1 & ping -n 2 127.0.0.1 >nul))", f.display()))
        .collect();
    parts.extend(dirs.iter().map(|d| format!("rmdir \"{}\" >nul 2>&1", d.display())));
    let mut c = std::process::Command::new("cmd");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.raw_arg(format!("/c {}", parts.join(" & ")));
    }
    let _ = hidden(&mut c).spawn();
}

fn describe_scope(it: bool, s: Scope) -> &'static str {
    match (s, it) {
        (Scope::AllUsers, true) => "per tutti gli utenti",
        (Scope::AllUsers, false) => "for all users",
        (Scope::CurrentUser, true) => "solo per te",
        (Scope::CurrentUser, false) => "for you only",
    }
}

/// Remove the installations that are not the new one. An all-users installation is left alone (and reported) without administrator rights.
fn remove_old(old: &[Install], new_dir: &Path, new_scope: Scope, roots: &Roots, links: &[PathBuf], elevated: bool) -> Vec<String> {
    let it = crate::i18n::is_italian();
    let mut notes = Vec::new();
    for o in old.iter().filter(|o| !same_path(&o.dir, new_dir)) {
        let (d, w) = (o.dir.display(), describe_scope(it, o.scope));
        if o.scope == Scope::AllUsers && !elevated {
            notes.push(if it {
                format!("L'installazione precedente ({}) in {} non è stata toccata: servono i diritti di amministratore.", w, d)
            } else {
                format!("The previous installation ({}) in {} was not touched: it needs administrator rights.", w, d)
            });
            continue;
        }
        let plan = plan_cleanup(o, roots, links, o.scope == new_scope);
        let left = apply_files(&plan);
        apply_registry(&plan);
        if !left.is_empty() {
            schedule_removal(&left, &plan.dirs);
        }
        notes.push(if it { format!("Installazione precedente ({}) rimossa da {}.", w, d) } else { format!("Previous installation ({}) removed from {}.", w, d) });
    }
    notes
}

// ------------------------------------------------------------------ install and uninstall

pub struct InstallOptions {
    pub dir: PathBuf,
    pub scope: Scope,
    pub desktop: bool,
    pub start_menu: bool,
}

/// Copy this program into `dir` (waiting for a running copy to close), add the
/// guide and samples, shortcuts, the .orgm file type and the Windows
/// "Installed apps" entry with the version, all in the registry and folders of
/// the chosen mode; then remove the previous installation if it was elsewhere.
/// Returns the program and notes for the person.
pub fn install(o: &InstallOptions) -> Result<(PathBuf, Vec<String>), String> {
    let it = crate::i18n::is_italian();
    let elevated = is_elevated();
    if o.scope == Scope::AllUsers && !elevated {
        return Err(if it { "servono i diritti di amministratore".into() } else { "administrator rights are needed".into() });
    }
    let roots = Roots::real();
    let old = current_installs(&roots); // before the registry is rewritten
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
        "scope": o.scope.arg(),
        "source_folder": source_folder,
    });
    let _ = std::fs::write(o.dir.join("install.json"), serde_json::to_string_pretty(&info).unwrap_or_default());
    let mut links = Vec::new();
    if o.start_menu {
        let l = roots.start_link(o.scope);
        shortcut(&l, &target);
        links.push(l);
    }
    if o.desktop {
        let l = roots.desktop_link(o.scope);
        shortcut(&l, &target);
        links.push(l);
    }
    let exe = target.display().to_string();
    let (uninst, classes) = (o.scope.uninstall_key(), o.scope.classes());
    let mut ok = reg_add(&uninst, Some("DisplayName"), "REG_SZ", APP_NAME);
    ok &= reg_add(&uninst, Some("DisplayVersion"), "REG_SZ", VERSION_LABEL);
    ok &= reg_add(&uninst, Some("Publisher"), "REG_SZ", APP_NAME);
    ok &= reg_add(&uninst, Some("InstallLocation"), "REG_SZ", &o.dir.display().to_string());
    ok &= reg_add(&uninst, Some("DisplayIcon"), "REG_SZ", &format!("{},0", exe));
    ok &= reg_add(&uninst, Some("UninstallString"), "REG_SZ", &format!("\"{}\" --uninstall", exe));
    ok &= reg_add(&uninst, Some("NoModify"), "REG_DWORD", "1");
    ok &= reg_add(&uninst, Some("NoRepair"), "REG_DWORD", "1");
    ok &= reg_add(&format!("{}\\.orgm", classes), None, "REG_SZ", "FlowchartMaster.Project");
    ok &= reg_add(&format!("{}\\FlowchartMaster.Project", classes), None, "REG_SZ", "Flowchart Master project");
    ok &= reg_add(&format!("{}\\FlowchartMaster.Project\\DefaultIcon", classes), None, "REG_SZ", &format!("{},0", exe));
    ok &= reg_add(&format!("{}\\FlowchartMaster.Project\\shell\\open\\command", classes), None, "REG_SZ", &format!("\"{}\" \"%1\"", exe));
    if !ok {
        return Err(if it { "il registro di Windows non si è lasciato scrivere".into() } else { "Windows would not let the registry be written".into() });
    }
    Ok((target, remove_old(&old, &o.dir, o.scope, &roots, &links, elevated)))
}

/// `--uninstall`: remove the program, shortcuts, file type and the Installed-apps
/// entry of the installation this copy belongs to (asking for administrator rights
/// when it is an all-users one). Settings and documents are never touched.
pub fn uninstall() {
    let it = crate::util::system_is_italian();
    let args: Vec<String> = std::env::args().collect();
    let roots = Roots::real();
    let installs = current_installs(&roots);
    let here = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
    let Some(inst) = installs.iter().find(|i| here.as_deref().map(|h| same_path(h, &i.dir)).unwrap_or(false)).or(installs.first()).cloned() else {
        rfd::MessageDialog::new()
            .set_title(APP_NAME)
            .set_description(if it { "Flowchart Master non risulta installato su questo PC." } else { "Flowchart Master is not installed on this PC." })
            .show();
        return;
    };
    let needs_admin = inst.scope == Scope::AllUsers && !is_elevated();
    if !args.iter().any(|a| a == "--yes") {
        let mut text = if it { "Disinstallare Flowchart Master? I tuoi file di progetto non vengono toccati.".to_string() } else { "Uninstall Flowchart Master? Your project files are not touched.".to_string() };
        if needs_admin {
            text.push_str(if it { "\n\nServono i diritti di amministratore: Windows chiederà conferma." } else { "\n\nAdministrator rights are needed: Windows will ask you to confirm." });
        }
        let ok = rfd::MessageDialog::new().set_title(APP_NAME).set_description(text).set_buttons(rfd::MessageButtons::YesNo).show();
        if ok != rfd::MessageDialogResult::Yes {
            return;
        }
    }
    if needs_admin {
        if !relaunch_elevated(&["--uninstall".to_string(), "--yes".to_string()]) {
            rfd::MessageDialog::new()
                .set_title(APP_NAME)
                .set_description(if it {
                    "Disinstallazione annullata: per rimuovere l'installazione per tutti gli utenti servono i diritti di amministratore. Flowchart Master resta installato."
                } else {
                    "Uninstall cancelled: removing the all-users installation needs administrator rights. Flowchart Master stays installed."
                })
                .show();
        }
        return;
    }
    let plan = plan_cleanup(&inst, &roots, &[], false);
    let left = apply_files(&plan);
    apply_registry(&plan);
    if !left.is_empty() {
        schedule_removal(&left, &plan.dirs);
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

/// Choices passed on the command line, so the copy started with administrator rights does what the person chose.
#[derive(Default, Debug, PartialEq)]
struct SetupArgs {
    scope: Option<Scope>,
    dir: Option<String>,
    desktop: Option<bool>,
    start_menu: Option<bool>,
    launch: Option<bool>,
    /// Install at once, without waiting for a click.
    run_now: bool,
    update: bool,
}

impl SetupArgs {
    fn parse(args: &[String]) -> SetupArgs {
        let val = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).map(|s| s.as_str());
        let flag = |n: &str| val(n).map(|v| v == "1");
        SetupArgs {
            scope: val("--scope").and_then(Scope::from_arg),
            dir: val("--dir").filter(|d| !d.is_empty()).map(|d| d.to_string()),
            desktop: flag("--desktop"),
            start_menu: flag("--start-menu"),
            launch: flag("--launch"),
            run_now: args.iter().any(|a| a == "--run-now"),
            update: args.iter().any(|a| a == "--update"),
        }
    }

    fn to_args(&self) -> Vec<String> {
        let mut v = vec!["--install".to_string()];
        if self.update {
            v.push("--update".into());
        }
        if self.run_now {
            v.push("--run-now".into());
        }
        if let Some(s) = self.scope {
            v.extend(["--scope".to_string(), s.arg().to_string()]);
        }
        if let Some(d) = &self.dir {
            v.extend(["--dir".to_string(), d.trim_end_matches('\\').to_string()]);
        }
        for (n, b) in [("--desktop", self.desktop), ("--start-menu", self.start_menu), ("--launch", self.launch)] {
            if let Some(b) = b {
                v.extend([n.to_string(), (if b { "1" } else { "0" }).to_string()]);
            }
        }
        v
    }
}

enum Phase {
    Ready,
    /// A few frames with the notice on screen, then Windows is asked for administrator rights.
    Elevating(u64),
    /// Administrator rights refused (or not available).
    Declined,
    Done(Result<PathBuf, String>),
}

pub struct SetupApp {
    scope: Scope,
    dir: String,
    desktop: bool,
    start_menu: bool,
    launch: bool,
    roots: Roots,
    installs: Vec<Install>,
    elevated: bool,
    /// `--update`: same mode and folder as the installation in use.
    update: bool,
    run_now: bool,
    phase: Phase,
    notes: Vec<String>,
    close: bool,
    frame: u64,
    shot: Option<PathBuf>,
}

impl SetupApp {
    pub fn new(cc: &eframe::CreationContext, auto_update: bool, shot: Option<PathBuf>) -> SetupApp {
        crate::fonts::install(&cc.egui_ctx);
        crate::fonts::apply_ui_theme(&cc.egui_ctx, if shot.is_some() { "light" } else { "system" });
        crate::i18n::set_italian(crate::util::system_is_italian());
        let args: Vec<String> = std::env::args().collect();
        let cli = SetupArgs::parse(&args);
        let roots = Roots::real();
        let installs = current_installs(&roots);
        let (mut scope, mut dir) = (Scope::AllUsers, roots.install_dir(Scope::AllUsers));
        if auto_update {
            if let Some((s, d)) = update_target(&installs, &roots) {
                (scope, dir) = (s, d);
            }
        }
        if let Some(s) = cli.scope {
            (scope, dir) = (s, roots.install_dir(s));
        }
        if let Some(d) = &cli.dir {
            dir = PathBuf::from(d);
        }
        // keep a desktop shortcut the person already has
        let had_desktop = installs.iter().any(|i| roots.desktop_link(i.scope).is_file());
        SetupApp {
            scope,
            dir: dir.display().to_string(),
            desktop: cli.desktop.unwrap_or(installs.is_empty() || had_desktop),
            start_menu: cli.start_menu.unwrap_or(true),
            launch: cli.launch.unwrap_or(true),
            roots,
            installs,
            elevated: is_elevated(),
            update: auto_update,
            run_now: auto_update || cli.run_now,
            phase: Phase::Ready,
            notes: Vec::new(),
            close: false,
            frame: 0,
            shot,
        }
    }

    /// Install now, or first ask for administrator rights when the chosen mode needs them.
    fn start(&mut self) {
        if self.scope == Scope::AllUsers && !self.elevated {
            self.phase = Phase::Elevating(self.frame);
            return;
        }
        let o = InstallOptions { dir: PathBuf::from(self.dir.trim()), scope: self.scope, desktop: self.desktop, start_menu: self.start_menu };
        self.phase = Phase::Done(match install(&o) {
            Ok((exe, notes)) => {
                self.notes = notes;
                if self.launch || self.update {
                    launch_program(&exe, self.elevated);
                    self.close = true;
                }
                Ok(exe)
            }
            Err(e) => Err(e),
        });
    }

    /// Start this setup again with administrator rights and the same choices; this window closes.
    fn elevate(&mut self) {
        let a = SetupArgs {
            scope: Some(self.scope),
            dir: Some(self.dir.trim().to_string()),
            desktop: Some(self.desktop),
            start_menu: Some(self.start_menu),
            launch: Some(self.launch),
            run_now: true,
            update: self.update,
        };
        if relaunch_elevated(&a.to_args()) {
            self.close = true;
        } else {
            self.phase = Phase::Declined;
        }
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        let it = crate::i18n::is_italian();
        if self.frame == 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(640.0, 580.0)));
        }
        if self.run_now && self.frame == 3 && matches!(self.phase, Phase::Ready) {
            self.start();
        }
        if let Phase::Elevating(since) = self.phase {
            if self.frame >= since + 3 {
                self.elevate();
            }
            ctx.request_repaint();
        }
        let orange = egui::Color32::from_rgb(200, 110, 20);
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
                    let target = PathBuf::from(self.dir.trim());
                    if let Some(first) = self.installs.first() {
                        let (ver, d) = (&first.version, first.dir.display());
                        let who = describe_scope(it, first.scope);
                        let msg = if is_newer_version(ver, VERSION) {
                            if it {
                                format!("È già installata una versione più recente ({}) in {} ({}). Puoi comunque installare questa.", ver, d, who)
                            } else {
                                format!("A newer version ({}) is already installed in {} ({}). You can still install this one.", ver, d, who)
                            }
                        } else if !same_path(&first.dir, &target) {
                            // moving elsewhere: the lines below say what happens to this installation
                            if it { format!("È già installata la versione {} in {} ({}).", ver, d, who) } else { format!("Version {} is already installed in {} ({}).", ver, d, who) }
                        } else if !is_newer_version(VERSION, ver) && !version_parts(ver).is_empty() {
                            if it {
                                format!("Questa versione è già installata in {} ({}): verrà reinstallata.", d, who)
                            } else {
                                format!("This version is already installed in {} ({}): it will be reinstalled.", d, who)
                            }
                        } else if it {
                            format!("Aggiornamento: la versione installata ({}) in {} ({}) verrà sostituita. I tuoi progetti e le impostazioni restano.", ver, d, who)
                        } else {
                            format!("Update: the installed version ({}) in {} ({}) will be replaced. Your projects and settings stay.", ver, d, who)
                        };
                        ui.label(egui::RichText::new(msg).strong());
                        for o in self.installs.iter().filter(|o| !same_path(&o.dir, &target)) {
                            let can = o.scope != Scope::AllUsers || self.elevated || self.scope == Scope::AllUsers;
                            let (d, who) = (o.dir.display(), describe_scope(it, o.scope));
                            let line = match (can, it) {
                                (true, true) => format!("La versione in {} ({}) verrà rimossa dopo l'installazione; progetti e impostazioni restano.", d, who),
                                (true, false) => format!("The version in {} ({}) is removed after installing; your projects and settings stay.", d, who),
                                (false, true) => format!("L'installazione in {} ({}) non verrà toccata: servono i diritti di amministratore.", d, who),
                                (false, false) => format!("The installation in {} ({}) will not be touched: it needs administrator rights.", d, who),
                            };
                            ui.label(egui::RichText::new(line).small().color(if can { egui::Color32::GRAY } else { orange }));
                        }
                        ui.add_space(6.0);
                    }
                    ui.label(egui::RichText::new(if it { "Per chi installare" } else { "Who is it for" }).strong());
                    let before = self.scope;
                    ui.radio_value(&mut self.scope, Scope::AllUsers, if it { "Per tutti gli utenti (consigliato)" } else { "For all users (recommended)" });
                    ui.indent("all-users", |ui| {
                        ui.label(
                            egui::RichText::new(if it {
                                "Nella cartella Programmi di Windows: il programma è disponibile a tutti gli utenti di questo PC, con collegamenti nel menu Start comune e apertura dei file .orgm per tutti. Richiede i diritti di amministratore."
                            } else {
                                "In the Windows Program Files folder: available to every user of this PC, with shortcuts in the common Start menu and .orgm files opening for everyone. Needs administrator rights."
                            })
                            .small()
                            .weak(),
                        );
                        if !self.elevated {
                            ui.label(
                                egui::RichText::new(if it { "Servono i diritti di amministratore: Windows chiederà conferma." } else { "Administrator rights are needed: Windows will ask you to confirm." })
                                    .small()
                                    .color(orange),
                            );
                        }
                    });
                    ui.radio_value(&mut self.scope, Scope::CurrentUser, if it { "Solo per me" } else { "Only for me" });
                    ui.indent("current-user", |ui| {
                        ui.label(
                            egui::RichText::new(if it {
                                "Nel tuo profilo utente: collegamenti e apertura dei file .orgm solo per te. Non richiede i diritti di amministratore."
                            } else {
                                "In your user profile: shortcuts and .orgm files opening only for you. No administrator rights needed."
                            })
                            .small()
                            .weak(),
                        );
                    });
                    if self.scope != before && same_path(Path::new(self.dir.trim()), &self.roots.install_dir(before)) {
                        self.dir = self.roots.install_dir(self.scope).display().to_string();
                    }
                    ui.add_space(6.0);
                    ui.label(if it { "Cartella di installazione" } else { "Install folder" });
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.dir).desired_width(400.0));
                        if ui.button(if it { "Sfoglia…" } else { "Browse…" }).clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                self.dir = p.join(DIR_NAME).display().to_string();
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
                            "Gli aggiornamenti futuri vengono cercati su GitHub (se attivo nelle Impostazioni) e nella cartella da cui avvii questa installazione (modificabile nelle Impostazioni)."
                        } else {
                            "Future updates are looked for on GitHub (if enabled in Settings) and in the folder you run this setup from (changeable in Settings)."
                        })
                        .small()
                        .weak(),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(egui::RichText::new(if it { "Installa" } else { "Install" }).strong()).min_size(egui::vec2(110.0, 30.0))).clicked() {
                            self.start();
                        }
                        if ui.add(egui::Button::new(if it { "Annulla" } else { "Cancel" }).min_size(egui::vec2(90.0, 30.0))).clicked() {
                            self.close = true;
                        }
                    });
                }
                Phase::Elevating(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new(if it { "Servono i diritti di amministratore: Windows chiederà conferma." } else { "Administrator rights are needed: Windows will ask you to confirm." }).strong());
                    });
                    ui.label(egui::RichText::new(if it { "Conferma la finestra di Windows per continuare l'installazione." } else { "Confirm the Windows window to continue the installation." }).small().weak());
                }
                Phase::Declined => {
                    ui.colored_label(orange, if it { "Servono i diritti di amministratore, ma Windows non li ha concessi." } else { "Administrator rights are needed, but Windows did not grant them." });
                    if self.update {
                        ui.label(if it {
                            "Aggiornamento annullato: il programma installato non è stato modificato e funziona come prima."
                        } else {
                            "Update cancelled: the installed program was not changed and works as before."
                        });
                        if ui.button(if it { "Chiudi" } else { "Close" }).clicked() {
                            self.close = true;
                        }
                    } else {
                        ui.label(if it {
                            "L'installazione per tutti gli utenti non è stata eseguita. Puoi installare «Solo per me»: funziona senza diritti di amministratore."
                        } else {
                            "The installation for all users was not done. You can install \"Only for me\" instead: it works without administrator rights."
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new(egui::RichText::new(if it { "Installa solo per me" } else { "Install only for me" }).strong()).min_size(egui::vec2(160.0, 30.0))).clicked() {
                                if same_path(Path::new(self.dir.trim()), &self.roots.install_dir(Scope::AllUsers)) {
                                    self.dir = self.roots.install_dir(Scope::CurrentUser).display().to_string();
                                }
                                self.scope = Scope::CurrentUser;
                                self.start();
                            }
                            if ui.button(if it { "Indietro" } else { "Back" }).clicked() {
                                self.phase = Phase::Ready;
                            }
                        });
                    }
                }
                Phase::Done(Ok(exe)) => {
                    ui.label(egui::RichText::new(if it { "Installazione completata." } else { "Installation complete." }).strong().size(16.0));
                    ui.label(exe.display().to_string());
                    for n in &self.notes {
                        ui.label(egui::RichText::new(n).small());
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button(if it { "Avvia Flowchart Master" } else { "Start Flowchart Master" }).clicked() {
                            launch_program(exe, self.elevated);
                            self.close = true;
                        }
                        if ui.button(if it { "Chiudi" } else { "Close" }).clicked() {
                            self.close = true;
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
        if self.close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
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

// ------------------------------------------------------------------ checks of the install logic (test folders only)

type Checks = Vec<(&'static str, bool)>;

fn touch(p: &Path) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, "x");
}

/// A pretend PC under `base` with a version 1.2.0 installation (old folder name), the
/// person's own files next to it, shortcuts and a settings file.
fn fixture(base: &Path) -> Roots {
    let _ = std::fs::remove_dir_all(base);
    let r = Roots::under(base);
    for f in ["FlowchartMaster.exe", "USER_GUIDE.md", "install.json", "samples\\org_corporate_en.orgm", "samples\\flow_process_it.png", "samples\\my own.orgm", "notes.txt"] {
        touch(&r.legacy_dir().join(f));
    }
    touch(&r.start_link(Scope::CurrentUser));
    touch(&r.desktop_link(Scope::CurrentUser));
    touch(&base.join("Roaming\\Flowchart Master\\settings.json"));
    r
}

fn check_dirs(base: &Path) -> Checks {
    let r = Roots::under(base);
    let real = Roots::real();
    let pf = std::env::var("ProgramFiles").unwrap_or_default().to_lowercase();
    let c = vec![
        ("all users folder is Program Files\\FlowchartMaster", r.install_dir(Scope::AllUsers) == base.join("Program Files").join("FlowchartMaster")),
        ("current user folder is Programs\\FlowchartMaster", r.install_dir(Scope::CurrentUser) == base.join("Local\\Programs").join("FlowchartMaster")),
        ("old folder keeps the name with a space", r.legacy_dir().ends_with("Flowchart Master") && r.legacy_dir() != r.install_dir(Scope::CurrentUser)),
        ("shortcuts follow the mode", r.start_link(Scope::AllUsers).starts_with(&r.start_menu_common) && r.desktop_link(Scope::CurrentUser).starts_with(&r.desktop_user) && r.desktop_link(Scope::AllUsers).starts_with(&r.desktop_public)),
        ("real all users folder is inside the real Program Files", pf.is_empty() || real.install_dir(Scope::AllUsers).display().to_string().to_lowercase().starts_with(&pf)),
        ("registry keys per mode", Scope::AllUsers.uninstall_key().starts_with("HKLM\\") && Scope::CurrentUser.classes() == "HKCU\\Software\\Classes"),
    ];
    let _ = std::fs::remove_dir_all(base);
    c
}

fn check_detect(base: &Path) -> Checks {
    let r = fixture(base);
    let old = r.legacy_dir();
    let none = find_installs(&r, [None, None]);
    let reg = find_installs(&r, [Some((old.clone(), "1.2.0".into())), None]);
    let stale = find_installs(&r, [Some((base.join("missing"), "1.0.0".into())), None]);
    let empty = find_installs(&Roots::under(&base.join("other")), [None, None]);
    touch(&r.install_dir(Scope::AllUsers).join(EXE_NAME));
    let both = find_installs(&r, [None, None]);
    let custom = Install { dir: base.join("D\\Tools\\FM"), scope: Scope::CurrentUser, version: String::new() };
    let c = vec![
        ("old folder found without registry", none.len() == 1 && none[0].dir == old && none[0].scope == Scope::CurrentUser),
        ("registry entry not listed twice, version read", reg.len() == 1 && reg[0].version == "1.2.0"),
        ("registry entry without program is ignored", stale.len() == 1 && stale[0].dir == old),
        ("nothing found on a clean PC", empty.is_empty()),
        ("all users folder found and told apart", both.iter().any(|i| i.scope == Scope::AllUsers && i.dir == r.install_dir(Scope::AllUsers))),
        ("update from the old folder moves to the new standard one", update_target(&none[..1], &r) == Some((Scope::CurrentUser, r.install_dir(Scope::CurrentUser)))),
        ("update keeps an all users installation", update_target(&both[..1], &r) == Some((Scope::AllUsers, r.install_dir(Scope::AllUsers)))),
        ("update keeps a folder the person chose", update_target(&[custom.clone()], &r) == Some((Scope::CurrentUser, custom.dir.clone()))),
        ("no update target without installation", update_target(&[], &r).is_none()),
    ];
    let _ = std::fs::remove_dir_all(base);
    c
}

fn check_cleanup(base: &Path) -> Checks {
    let r = fixture(base);
    let old = Install { dir: r.legacy_dir(), scope: Scope::CurrentUser, version: "1.2.0".into() };
    let start = r.start_link(Scope::CurrentUser);
    let plan = plan_cleanup(&old, &r, &[start.clone()], true);
    let all = Install { dir: r.install_dir(Scope::AllUsers), scope: Scope::AllUsers, version: String::new() };
    let full = plan_cleanup(&old, &r, &[], false);
    let full_all = plan_cleanup(&all, &r, &[], false);
    let names: Vec<String> = plan.files.iter().map(|f| f.file_name().unwrap().to_string_lossy().to_string()).collect();
    let left = apply_files(&plan);
    let (settings, mine, notes) = (base.join("Roaming\\Flowchart Master\\settings.json"), old.dir.join("samples\\my own.orgm"), old.dir.join("notes.txt"));
    let kept = settings.is_file() && mine.is_file() && notes.is_file() && old.dir.is_dir() && start.is_file();
    let gone = !old.dir.join(EXE_NAME).exists() && !old.dir.join("install.json").exists() && !old.dir.join("samples\\org_corporate_en.orgm").exists() && !r.desktop_link(Scope::CurrentUser).exists();
    let _ = std::fs::remove_file(&mine);
    let _ = std::fs::remove_file(&notes);
    let _ = apply_files(&plan);
    let c = vec![
        ("plan lists only program files and setup samples", plan.files.len() == 5 && !names.iter().any(|n| n == "my own.orgm" || n == "notes.txt")),
        ("shortcut the new install made is kept, the other goes", plan.links == vec![r.desktop_link(Scope::CurrentUser)]),
        ("same mode: registry keys are left to the new install", plan.reg_keys.is_empty()),
        ("other mode: its three registry keys go", full.reg_keys.len() == 3 && full.reg_keys.iter().all(|k| k.starts_with("HKCU\\")) && full_all.reg_keys.iter().all(|k| k.starts_with("HKLM\\"))),
        ("nothing in use: nothing left to schedule", left.is_empty()),
        ("program files and old shortcut deleted", gone),
        ("settings and the person's files stay, folder stays", kept),
        ("once empty the old folder disappears", !old.dir.exists() && settings.is_file()),
    ];
    let _ = std::fs::remove_dir_all(base);
    c
}

fn check_args() -> Checks {
    let a = SetupArgs { scope: Some(Scope::AllUsers), dir: Some("C:\\Program Files\\FlowchartMaster".into()), desktop: Some(true), start_menu: Some(false), launch: Some(true), run_now: true, update: true };
    let back = SetupArgs::parse(&a.to_args());
    vec![
        ("choices survive the administrator relaunch", back == a),
        ("a path with spaces is quoted", quote_arg("C:\\Program Files\\x") == "\"C:\\Program Files\\x\"" && quote_arg("--install") == "--install"),
        ("plain --install --update carries no choices", SetupArgs::parse(&["x".to_string(), "--install".to_string(), "--update".to_string()]) == SetupArgs { update: true, ..Default::default() }),
    ]
}

/// Self-test: the folder choice, detection of the old installation and what is removed,
/// on test folders under `base` (nothing real is read or written).
pub fn selftest_install(base: &Path) -> (bool, String) {
    let mut all = check_dirs(&base.join("dirs"));
    all.extend(check_detect(&base.join("detect")));
    all.extend(check_cleanup(&base.join("cleanup")));
    all.extend(check_args());
    let _ = std::fs::remove_dir_all(base);
    let failed: Vec<&str> = all.iter().filter(|c| !c.1).map(|c| c.0).collect();
    let detail = if failed.is_empty() { format!("{} checks passed (folders per mode, old installation found, what is removed, administrator relaunch arguments)", all.len()) } else { format!("failed: {}", failed.join("; ")) };
    (failed.is_empty(), detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> PathBuf {
        std::env::temp_dir().join(format!("fm_install_test_{}_{}", std::process::id(), n))
    }

    fn all_ok(checks: Checks) {
        let bad: Vec<&str> = checks.iter().filter(|c| !c.1).map(|c| c.0).collect();
        assert!(bad.is_empty(), "failed: {:?}", bad);
    }

    #[test]
    fn folders_per_mode() {
        all_ok(check_dirs(&tmp("dirs")));
    }

    #[test]
    fn old_installation_is_detected() {
        all_ok(check_detect(&tmp("detect")));
    }

    #[test]
    fn only_program_files_are_removed() {
        all_ok(check_cleanup(&tmp("cleanup")));
    }

    #[test]
    fn administrator_relaunch_arguments() {
        all_ok(check_args());
    }

    #[test]
    fn selftest_passes() {
        let (ok, detail) = selftest_install(&tmp("self"));
        assert!(ok, "{}", detail);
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
