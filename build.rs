//! Build script: the progressive release number (release.txt) and, on Windows,
//! the program icon and version information embedded in the executable.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=release.txt");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let release: u32 = std::fs::read_to_string("release.txt").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(1);
    println!("cargo:rustc-env=FM_RELEASE={}", release);

    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !(windows && msvc) {
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe (Windows SDK) not found: the executable is built without its icon");
        return;
    };
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon = manifest.join("assets").join("icon.ico");
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".into());
    let mut parts: Vec<u32> = ver.split('.').filter_map(|p| p.parse().ok()).collect();
    parts.resize(3, 0);
    let (a, b, c) = (parts[0], parts[1], parts[2]);
    let label = format!("{} (release {})", ver, release);
    let rc_text = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},{release}
PRODUCTVERSION {a},{b},{c},{release}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "041004b0"
        BEGIN
            VALUE "CompanyName", "Flowchart Master"
            VALUE "FileDescription", "Flowchart Master - diagrammi, organigrammi e schemi a blocchi"
            VALUE "FileVersion", "{label}"
            VALUE "InternalName", "FlowchartMaster"
            VALUE "LegalCopyright", "MIT"
            VALUE "OriginalFilename", "FlowchartMaster.exe"
            VALUE "ProductName", "Flowchart Master"
            VALUE "ProductVersion", "{label}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x410, 1200
    END
END
"#,
        icon = icon.display().to_string().replace('\\', "\\\\"),
    );
    let rc_path = out.join("app.rc");
    let res_path = out.join("app.res");
    if std::fs::write(&rc_path, rc_text).is_err() {
        return;
    }
    let ok = std::process::Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    } else {
        println!("cargo:warning=rc.exe failed: the executable is built without its icon");
    }
}

fn find_rc() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RC").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    for root in ["C:\\Program Files (x86)\\Windows Kits\\10\\bin", "C:\\Program Files\\Windows Kits\\10\\bin"] {
        let Ok(rd) = std::fs::read_dir(root) else { continue };
        let mut versions: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.join("x64").join("rc.exe").is_file()).collect();
        versions.sort();
        if let Some(v) = versions.last() {
            return Some(v.join("x64").join("rc.exe"));
        }
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join("rc.exe")).find(|p| p.is_file())
}
