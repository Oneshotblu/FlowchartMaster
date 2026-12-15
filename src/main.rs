#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Flowchart Master – professional flowchart, org chart & diagram designer.
//!
//! Usage:
//!   FlowchartMaster [project.orgm | image.png | drawing.svg | document.pdf | staff.csv]
//!   FlowchartMaster --screenshot <file.png>     draw ~120 frames, save the window, exit
//!   FlowchartMaster --self-test <file.json>     scripted check of the core features
//!   FlowchartMaster --export-samples <folder>   write the sample projects and pictures
//!   FlowchartMaster --install [--update]        installer (also when the file is named *Setup*)
//!   FlowchartMaster --uninstall                 remove the installed program
//!   FlowchartMaster --setup-screenshot <file>   picture of the installer window

mod app;
mod canvas;
mod content;
mod export_pdf;
mod export_svg;
mod fonts;
mod geometry;
mod i18n;
mod icons;
mod interop;
mod layout;
mod model;
mod ocr;
mod panels;
mod recog;
mod render;
mod samples;
mod selftest;
mod settings;
mod single;
mod theme;
mod ui_dialogs;
mod ui_main;
mod update;
mod util;
mod vision;
mod wizard;

use eframe::egui;

/// Window and taskbar icon: the picture the person chose for the program.
fn app_icon() -> egui::IconData {
    let (rgba, s) = update::icon_rgba(128);
    egui::IconData { rgba, width: s, height: s }
}

/// Installer mode: `--install`, or an executable whose file name says "setup".
fn run_setup(auto_update: bool, shot: Option<std::path::PathBuf>) -> eframe::Result<()> {
    let mut vp = egui::ViewportBuilder::default()
        .with_title(format!("{} – {}", update::APP_NAME, if util::system_is_italian() { "Installazione" } else { "Setup" }))
        .with_inner_size([620.0, 420.0])
        .with_resizable(false)
        .with_icon(std::sync::Arc::new(app_icon()));
    if shot.is_some() {
        vp = vp.with_active(false);
    }
    let options = eframe::NativeOptions { viewport: vp, ..Default::default() };
    eframe::run_native("FlowchartMasterSetup", options, Box::new(move |cc| Ok(Box::new(update::SetupApp::new(cc, auto_update, shot)))))
}

fn export_samples(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let m = content::ApproxMeasure;
    for italian in [false, true] {
        i18n::set_italian(italian);
        let suffix = if italian { "it" } else { "en" };
        for tpl in samples::TEMPLATES.iter() {
            let d = samples::build(tpl.key);
            let mut p = model::Project::default();
            p.meta.name = d.name.clone();
            p.meta.category = if tpl.key.starts_with("org") || tpl.key == "project_org" { "Org charts".into() } else { "Flowcharts".into() };
            p.diagrams = vec![d.clone()];
            p.save(&dir.join(format!("{}_{}.orgm", tpl.key, suffix)))?;
            if tpl.key == "org_corporate" || tpl.key == "flow_process" || tpl.key == "org_industrial" {
                let labels = content::Labels { vacant: i18n::t("org.vacant_label").into(), temporary: i18n::t("org.temp_label").into() };
                let cx = export_svg::ExportCtx { project: &p, measure: &m, labels: &labels };
                export_svg::export_png(&d, &cx, &dir.join(format!("{}_{}.png", tpl.key, suffix)), 120.0, false, None)?;
            }
        }
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--uninstall") {
        update::uninstall();
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--github-check") {
        // diagnostic: what the update check reads from GitHub
        let repo = args.get(i + 1).cloned().unwrap_or_else(|| update::DEFAULT_REPO.to_string());
        println!("this program: {}; repository: {}", update::VERSION_LABEL, repo);
        match update::check_github(&repo) {
            Ok((Some(r), latest)) => println!("UPDATE AVAILABLE: {} → {} ({} bytes) {}", latest, r.download_url, r.size, r.page_url),
            Ok((None, latest)) => println!("up to date; latest published: {}", latest),
            Err(e) => println!("cannot check: {}", e),
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--find-update") {
        // diagnostic: which installer in this folder would be offered as an update
        let folder = args.get(i + 1).map(std::path::PathBuf::from).or_else(|| update::update_folder(""));
        println!("this program: {} → would be installed as {}", update::VERSION_LABEL, update::setup_file_name());
        match folder.as_deref().and_then(update::scan) {
            Some(f) => println!("update found: {} (version {}, release {})", f.path.display(), f.version, f.release),
            None => println!("no newer release in {:?}", folder),
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--setup-screenshot") {
        return run_setup(false, args.get(i + 1).map(std::path::PathBuf::from));
    }
    let named_setup = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .map(|s| s.contains("setup"))
        .unwrap_or(false);
    let automated = args.iter().any(|a| a == "--screenshot" || a == "--self-test" || a == "--export-samples" || a == "--recognize");
    if args.iter().any(|a| a == "--install") || (named_setup && !automated) {
        return run_setup(args.iter().any(|a| a == "--update"), None);
    }
    let mut mode = app::Mode::Normal;
    let mut open: Vec<std::path::PathBuf> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" if i + 1 < args.len() => {
                mode = app::Mode::Screenshot(args[i + 1].clone().into());
                i += 1;
            }
            "--self-test" if i + 1 < args.len() => {
                mode = app::Mode::SelfTest(args[i + 1].clone().into());
                i += 1;
            }
            "--export-samples" if i + 1 < args.len() => {
                match export_samples(std::path::Path::new(&args[i + 1])) {
                    Ok(()) => println!("samples written to {}", args[i + 1]),
                    Err(e) => eprintln!("error: {}", e),
                }
                return Ok(());
            }
            "--recognize" if i + 1 < args.len() => {
                // diagnostic: run the reconstruction engine on a picture and print the result
                let img = match image::open(&args[i + 1]) {
                    Ok(i) => ocr::flatten(&i),
                    Err(e) => {
                        eprintln!("error: {}", e);
                        return Ok(());
                    }
                };
                let cfg = ocr::OcrConfig::default();
                println!("OCR: {}", ocr::describe(&cfg));
                let rec = wizard::Wizard::run_headless(&img, Some(&cfg));
                for b in &rec.blocks {
                    println!("block #{} {:?} {:?} conf {:.2} unc {} text {:?}", b.id, b.shape, b.rect.map(|v| v as i32), b.confidence, b.uncertain, b.text);
                }
                for c in &rec.conns {
                    println!("conn #{} {} -> {} arrows {}/{} dashed {} unc {}", c.id, c.from, c.to, c.arrow_start, c.arrow_end, c.dashed, c.uncertain);
                }
                println!("{}", rec.log.join("; "));
                return Ok(());
            }
            a if !a.starts_with("--") => open.push(std::path::PathBuf::from(a)),
            _ => {}
        }
        i += 1;
    }
    // one program window: a second normal start hands its files to the first and leaves.
    // Check runs (--screenshot, --self-test, …) never take part, so they start whatever is open.
    if mode == app::Mode::Normal && !single::first_or_forward(&open) {
        return Ok(());
    }
    let mut vp = egui::ViewportBuilder::default()
        .with_title(update::APP_NAME)
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([900.0, 600.0])
        .with_icon(std::sync::Arc::new(app_icon()));
    if mode != app::Mode::Normal {
        // automated runs: never steal focus from the person, stay behind other windows
        vp = vp.with_active(false);
        #[cfg(windows)]
        {
            vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions { viewport: vp, ..Default::default() };
    eframe::run_native("FlowchartMaster", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, mode, open)))))
}
