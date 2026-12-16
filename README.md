<p align="center">
  <img src="assets/icon.png" width="96" alt="Flowchart Master">
</p>

<h1 align="center">Flowchart Master</h1>

<p align="center">
  Offline org charts, flowcharts and block diagrams for Windows — with picture-to-diagram reconstruction.
</p>

<p align="center">
  <a href="https://github.com/Oneshotblu/FlowchartMaster/releases/latest"><img src="https://img.shields.io/github/v/release/Oneshotblu/FlowchartMaster" alt="Latest release"></a>
  <a href="https://github.com/Oneshotblu/FlowchartMaster/releases"><img src="https://img.shields.io/github/downloads/Oneshotblu/FlowchartMaster/total" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4" alt="Windows 10/11">
  <img src="https://img.shields.io/badge/Rust-stable-b7410e?logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/UI-egui-1f4257" alt="egui">
  <img src="https://img.shields.io/badge/offline-no%20cloud-success" alt="Offline, no cloud">
</p>

## Screenshots

![Main editor with an org chart](docs/screenshot.png)

*The editor with a corporate org chart open — light theme, Italian interface.*

![Picture-to-diagram import wizard](docs/wizard.png)

*The import wizard: a scanned or photographed diagram is cleaned up, recognised and rebuilt as editable shapes.*

## Download

Get the newest build from the [releases page](https://github.com/Oneshotblu/FlowchartMaster/releases/latest). A release contains:

| Asset | What it is |
|---|---|
| `FlowchartMaster-Setup-<version>.exe` | The installer. Double-click it and choose **For all users** (default: `C:\Program Files\FlowchartMaster`, shortcuts in the common Start menu and public desktop, uninstall entry and `.orgm` file type for everyone; needs administrator rights — the setup says so and Windows asks you to confirm) or **Only for me** (`%LOCALAPPDATA%\Programs\FlowchartMaster`, everything in your own profile, **no administrator rights** ever needed). If you refuse the administrator prompt, the setup offers *Only for me* at once. It also adds the `.orgm` file type and an entry in *Settings › Installed apps*; run over an older installation it upgrades it and keeps your projects and settings. When the program ends up in a different folder than before (for example the old `%LOCALAPPDATA%\Programs\Flowchart Master` of versions 1.1 / 1.2.0), the old copy is removed — program files, shortcuts, uninstall entry and file type, never your settings, recent files, recovery files or documents; an all-users installation is only removed by a setup that has administrator rights. |
| `FlowchartMaster-<version>-Portable.zip` | The portable build, no installation needed. Unzip it anywhere, keep your data next to it in `portable_data`, and run `FlowchartMaster-<version>.exe`. |

Versions follow the semver number in `Cargo.toml` and grow with every release; the same version is shown in *Help › About*, in the installer and in the file names.

### How updates are found

The program is one executable that also installs itself: a copy named `FlowchartMaster-Setup-<version>.exe` (or started with `--install`) is the installer.

- **Automatically**: about 4 s after start-up and then every 12 hours (also on *Help › Check for updates*) it asks GitHub for the newest published release of `Oneshotblu/FlowchartMaster` and compares its semver version with its own: a higher version wins. A release published without installers, or a repository without releases, is also searched for an uploaded Setup file. The check is plain HTTPS (`ureq`, pure-Rust TLS) and sends nothing but the request; the repository can be changed in *Tools › Settings › Updates*.
- **Red "Update" button**: when a newer version is published, a red *Update* button appears at the top right; it downloads the installer into your Downloads folder and offers *Install now* (or *Skip this release*, which hides the button until a newer version appears).
- **A setup file you drop in a folder** works too, for machines that are not allowed online: the update folder is the one you configured in *Tools › Settings › Updates* (local disk or a network share), otherwise the folder the program was installed from (`install.json`). A newer `FlowchartMaster-Setup-<version>.exe` found there is offered as *Install now / Later / Skip this release*.
- Installing saves the work, closes the program and starts the new installer in update mode (`--install --update`), which upgrades in place (same mode and folder as the installation in use; an all-users installation asks for administrator rights again, and if you refuse, the update is cancelled and the installed program keeps working) and restarts the program. The old per-user folder of versions 1.1 / 1.2.0 moves to `%LOCALAPPDATA%\Programs\FlowchartMaster`.

You can check what the updater would do without opening the window:

```
FlowchartMaster --github-check                 # what GitHub reports
FlowchartMaster --find-update [folder]         # which setup file would be offered
```

## Features

**Editor**
- Free canvas with zoom (wheel), pan, grid snapping, pink alignment guides and snapping to recurring distances shown with coloured dimension lines (Alt disables snapping), minimap, multi-selection and multi-resize.
- Blocks of every common shape with text, photos and icons laid out inside them; truly centred text (also in existing files and exports); connectors with straight, elbow or curved routing, arrowheads at either end, dashed lines and labels.
- Connectors can be selected with a click, moved by their middle handle (curves change curvature, straight segments become orthogonal) and reconnected to another block by their end handles; locked elements stay locked.
- Right-click any element for Copy format / Paste format (blocks onto blocks, connectors onto connectors); deleting a block also deletes its connectors without moving anything else.
- Unlimited undo/redo, clipboard, align/distribute, grouping into reusable custom shapes, style templates.
- Tabs at the top for every open file or new diagram, reordered by dragging; diagrams inside a file are pages along the bottom (also draggable). Project properties (name, category, author, tags, dates).

**Org charts**
- Positions and subordinates with one click, vacant and temporary posts, department colouring.
- Each organisational data field in the properties panel has a *Show in the box* checkbox, accepts two lines of text and the block grows in height to fit it; double-click an organisational block for a small form with the fields shown in the box (Ctrl+Enter confirms, Esc cancels).
- Employee lists from CSV (Italian or English headers) build a whole chart; export the list back to CSV.

**Picture and PDF reconstruction**
- Import a JPG, PNG or PDF (pick the page of a multi-page PDF) and rebuild it as editable shapes and connectors.
- Own pre-processing: crop, perspective correction, deskew, contrast, denoise, sharpen, background cleanup, morphology, connected components.
- OCR runs **locally** with the engine built into Windows 10/11 (Italian and English, according to the installed language packs) or an optional local Tesseract; without OCR the shapes and lines are still found and you type the text.
- Recognition results are marked where the engine is unsure, so you review instead of guessing.
- Flowchart Master's own SVG and PDF exports re-open exactly as editable diagrams.

**Layout**
- Hierarchical layout (balanced or compact contour) for org charts and trees, layered Sugiyama-style layout for flowcharts and block diagrams, plus align and distribute; the toolbar has an *Auto-Layout* button next to the layout algorithm.

**Look and output**
- Themes: Original (the look read from the imported picture), Corporate, Minimal, Modern, Industrial, Technical, Monochrome, Colour-coded departments, Dark; rounded and square themes drawn cleanly; custom palettes; an editable hex field in every colour picker whose typed colours join *Custom colours* (up to 12); light and dark interface; every installed Windows font.
- Export PNG/JPG (96–600 DPI, transparent option), editable SVG, vector PDF, PowerPoint PPTX (native shapes, one slide per diagram), CSV employee lists.
- Print A4, A3, A2, A1, A0, Letter or custom size, portrait/landscape, fit-to-page or multi-page tiling with row/column labels for posters.
- English and Italian interface.

**Your files**
- `.orgm` projects are a single JSON file with the diagrams, the embedded pictures and the version history.
- Auto-save every 60 s with a recovery copy offered at the next start after a crash or power cut; named versions inside the project; every save (manual or automatic) shows a confirmation notice.
- One program instance: files opened from Windows Explorer arrive as tabs in the window already open.
- Sample models are available from *File › New from template*.
- Portable mode: settings, recovery and samples stay in `portable_data` next to the executable.

## Build from source

Prerequisites:

- Windows 10 or 11 (64-bit).
- Rust stable through [rustup](https://rustup.rs/) with the MSVC toolchain (`x86_64-pc-windows-msvc`).
- Visual Studio Build Tools with the C++ workload, and the Windows SDK.
- The Windows SDK `rc.exe` for the icon and version information: `build.rs` looks for it in `%RC%`, in `C:\Program Files (x86)\Windows Kits\10\bin\<version>\x64\` and on `PATH`. Without it the build still succeeds and warns that the executable has no icon.

```
git clone https://github.com/Oneshotblu/FlowchartMaster.git
cd FlowchartMaster
cargo build --release
```

The result is `target/release/FlowchartMaster.exe` — one self-contained file, no runtime to install.

### Publishing a release

Set the version in `Cargo.toml` and add a `### New in X.Y.Z` section to `CHANGELOG.md`, then run:

```
powershell -ExecutionPolicy Bypass -File .\publish-release.ps1
```

It builds the packages with `build-dist.ps1` (which strips personal paths from the executable, runs the self-test and writes `dist/FlowchartMaster-Setup-<version>.exe` and `dist/FlowchartMaster-<version>-Portable.zip`), commits and pushes to `main`, creates the GitHub release with tag `v<version>` and title `Flowchart Master <version>`, and uploads both files. The GitHub login comes from Git Credential Manager.

Options:
- `-DryRun` prints the version, the tag and the release notes without building, committing or writing anything on GitHub.
- `-Bump` moves `Cargo.toml` to the next patch version when this version is already published on GitHub; without `-Bump` the script stops and suggests the next version.

For development, `cargo run` starts a debug build; use `cargo run --release` for full speed.

### Command line

| Option | What it does |
|---|---|
| `FlowchartMaster [file]` | Open a project (`.orgm`), picture (PNG/JPG), SVG, PDF or CSV employee list. |
| `--install [--update]` | Show the installer window (also when the file name contains "Setup"). With `--update` it reinstalls in the mode and folder of the installation in use. |
| `--uninstall` | Remove the program folder, shortcuts, file type and the Installed-apps entry of the installation this copy belongs to (all-users installations ask for administrator rights). Settings and documents stay. |
| `--screenshot <file.png>` | Automated check: draw ~120 frames, save the window, exit. |
| `--self-test <file.json>` | Automated check of editing, exports, reconstruction and shortcuts. |
| `--export-samples <folder>` | Write the sample projects and their rendered pictures. |
| `--recognize <picture>` | Print what the reconstruction engine finds in a picture. |
| `--find-update [folder]` | Print which installer would be offered as an update. |
| `--github-check [owner/repo]` | Print what the update check reads from GitHub. |
| `--setup-screenshot <file.png>` | Picture of the installer window. |

## Technology

Flowchart Master is written in **Rust** and ships as a single executable, so nothing has to be installed alongside it.

| Need | Implementation |
|---|---|
| GUI | egui / eframe (OpenGL), native Windows file dialogs (rfd); light, dark and custom-coloured interface |
| Rendering & export | own vector renderer shared by canvas, SVG, PDF and PowerPoint; PNG/JPG via resvg |
| Fonts | built-in families plus every installed Windows font, read on first use |
| Image processing | own implementation (crop, perspective, deskew, contrast, denoise, sharpen, background cleanup, morphology, connected components) |
| OCR | Windows built-in OCR engine (Windows.Media.Ocr — local, free, Italian/English); optional local Tesseract |
| PDF import | Windows built-in PDF renderer (Windows.Data.Pdf) + reconstruction; Flowchart Master PDFs re-open losslessly |
| Layout | own hierarchical (balanced/compact contour) and layered (Sugiyama-style) engines |
| Storage | `.orgm` JSON projects with embedded pictures and version history; settings as JSON in `%APPDATA%\Flowchart Master` (or `portable_data`) |
| Icon & version info | `assets/icon.ico` + VERSIONINFO compiled by `build.rs` with the Windows SDK `rc.exe` |
| Update check | GitHub releases over HTTPS with `ureq` |

<details>
<summary>Project structure</summary>

| File | Purpose |
|---|---|
| `src/model.rs` | projects, diagrams, blocks, connectors, line styles, arrowheads, org data |
| `src/geometry.rs` | shapes, anchors, routing, merging of overlapping connectors, arrowheads, double lines |
| `src/content.rs` | text/photo/icon layout inside blocks (shared by all outputs) |
| `src/render.rs`, `src/canvas.rs` | canvas drawing and interaction (wheel zoom, multi-resize, minimap) |
| `src/panels.rs`, `src/ui_main.rs`, `src/ui_dialogs.rs` | library, properties, menus, toolbar, tabs, dialogs |
| `src/app.rs` | state, undo/redo, org commands, clipboard, files, autosave |
| `src/layout.rs` | automatic layouts, align/distribute, validation |
| `src/theme.rs` | themes (incl. Original and Dark), palettes, department colours |
| `src/fonts.rs`, `src/icons.rs` | interface looks and colours, system fonts, icons |
| `src/update.rs` | name, version, installer, uninstaller, updates |
| `src/vision.rs`, `src/recog.rs`, `src/ocr.rs`, `src/wizard.rs` | picture pre-processing, recognition, OCR, import wizard |
| `src/export_svg.rs`, `src/export_pdf.rs`, `src/interop.rs` | SVG/PNG/JPG, PDF/print, PPTX, CSV, SVG import |
| `src/util.rs`, `src/samples.rs`, `src/i18n.rs`, `src/settings.rs`, `src/selftest.rs` | helpers, templates, Italian/English, settings & recovery, automated checks |
| `build.rs`, `build-dist.ps1`, `publish-release.ps1`, `CHANGELOG.md` | icon and version info, release packaging, release publishing, version history |

</details>

## Documentation

- [USER_GUIDE.md](USER_GUIDE.md) — the full user guide, English and Italian.
- [MECHANICS.md](MECHANICS.md) and `mechanics.json` — the numbers that shape the program's behaviour and where each comes from.
- [`samples/`](samples/) — org charts, flowcharts, swimlanes, a decision tree, an architecture diagram and a RACI matrix (`.orgm`, English and Italian) plus rendered PNGs to try the picture reconstruction.

## Support the project

Flowchart Master is developed independently and shared without commercial ambitions. If you find it useful and would like to support its development, you can spontaneously offer me a beer! There is absolutely no obligation. Every contribution, regardless of its size, is appreciated.

<table>
<tr>
<td align="center" width="50%">

**Satispay**

Send a voluntary donation to **@filippopanza**

<img src="assets/satispay-qr.png" width="200" alt="Satispay donation QR code">

</td>
<td align="center" width="50%">

**PayPal**

Prefer PayPal? Scan the QR code below to make a voluntary contribution

<img src="assets/paypal-qr.png" width="200" alt="PayPal donation QR code">

</td>
</tr>
</table>

Thanks for your support!

## License

Released under the MIT License, see [LICENSE](LICENSE). All dependencies are open source under MIT, Apache-2.0 or Zlib.
