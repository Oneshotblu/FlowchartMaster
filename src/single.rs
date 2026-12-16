//! One program window at a time (Windows): a second start hands its files to the
//! running copy through a request file in the data folder, brings that window
//! forward and exits. Only normal starts take part: `--screenshot`, `--self-test`
//! and the other check runs never come here.

use std::path::{Path, PathBuf};

pub const MUTEX_NAME: &str = "Local\\FlowchartMaster.SingleInstance";

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }
    /// True when this process is the first to hold the named mutex (the handle is kept until the process ends).
    pub fn claim(name: &str) -> bool {
        let w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let h = unsafe { CreateMutexW(std::ptr::null(), 0, w.as_ptr()) };
        let already = unsafe { GetLastError() } == 183; // ERROR_ALREADY_EXISTS
        h.is_null() || !already // if the mutex cannot be made, just start normally
    }

    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, EnumWindows, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, SW_RESTORE};

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let (pid, found) = &mut *(lp.0 as *mut (u32, Vec<isize>));
        let mut p = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut p));
        if p == *pid && IsWindowVisible(hwnd).as_bool() {
            found.push(hwnd.0 as isize);
        }
        BOOL(1)
    }

    /// Visible top-level windows of a process.
    pub fn windows_of(pid: u32) -> Vec<isize> {
        let mut st: (u32, Vec<isize>) = (pid, Vec::new());
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut st as *mut _ as isize));
        }
        st.1
    }

    /// Restore and raise the windows of `pid` (this process was just started by the person, so Windows lets it).
    pub fn bring_forward(pid: u32) {
        unsafe {
            let _ = AllowSetForegroundWindow(pid);
            for h in windows_of(pid) {
                let h = HWND(h as *mut c_void);
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                let _ = SetForegroundWindow(h);
            }
        }
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn claim(_name: &str) -> bool {
        true
    }
    pub fn windows_of(_pid: u32) -> Vec<isize> {
        Vec::new()
    }
    pub fn bring_forward(_pid: u32) {}
}

pub use sys::{claim, windows_of};

/// One window per data folder: a portable copy (own `portable_data` folder) runs beside an installed one.
fn instance_name() -> String {
    let dir = crate::util::data_dir();
    if dir.file_name().map(|n| n == "portable_data").unwrap_or(false) {
        let h = dir.to_string_lossy().bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
        return format!("{}.{:08x}", MUTEX_NAME, h);
    }
    MUTEX_NAME.to_string()
}

pub fn requests_dir() -> PathBuf {
    crate::util::data_dir().join("open-requests")
}

fn pid_file() -> PathBuf {
    crate::util::data_dir().join("instance.pid")
}

/// Leave a request for the running copy: `files` to open (possibly none: just come forward).
pub fn send_request(dir: &Path, files: &[PathBuf]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let name = format!("{:030}-{}", stamp, std::process::id());
    let tmp = dir.join(format!("{}.tmp", name));
    let body: Vec<String> = files.iter().map(|f| f.to_string_lossy().to_string()).collect();
    std::fs::write(&tmp, body.join("\n"))?;
    std::fs::rename(&tmp, dir.join(format!("{}.req", name)))
}

/// Collect (and delete) the waiting requests, oldest first. None = no request at all.
pub fn take_requests(dir: &Path) -> Option<Vec<PathBuf>> {
    let mut reqs: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "req").unwrap_or(false)).collect();
    if reqs.is_empty() {
        return None;
    }
    reqs.sort();
    let mut out = Vec::new();
    for r in reqs {
        if let Ok(s) = std::fs::read_to_string(&r) {
            out.extend(s.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from));
        }
        let _ = std::fs::remove_file(r);
    }
    Some(out)
}

/// First copy: true (and written down as the running one). Another copy is running: its work is
/// handed over, its window brought forward, and false is returned (the caller exits).
pub fn first_or_forward(files: &[PathBuf]) -> bool {
    if claim(&instance_name()) {
        let _ = std::fs::write(pid_file(), std::process::id().to_string());
        // requests left by a copy that is gone must not open files later
        let _ = std::fs::remove_dir_all(requests_dir());
        return true;
    }
    let abs: Vec<PathBuf> = files.iter().map(|f| std::path::absolute(f).unwrap_or_else(|_| f.clone())).collect();
    if send_request(&requests_dir(), &abs).is_err() {
        return true; // cannot hand over: better a second window than nothing
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|s| s.trim().parse::<u32>().ok()) {
        sys::bring_forward(pid);
    }
    false
}

/// Running copy: look for requests twice a second and send them to the window.
pub fn watch(ctx: eframe::egui::Context) -> std::sync::mpsc::Receiver<Vec<PathBuf>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = requests_dir();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(400));
        if let Some(files) = take_requests(&dir) {
            if tx.send(files).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    rx
}
