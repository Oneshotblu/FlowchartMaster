# Flowchart Master – mechanics sheet

Flowchart Master (formerly ORGANIGRAM) is a desktop editor rather than a game, so this sheet lists the numbers that shape how it *behaves*: how the canvas moves and zooms, how editing snaps, how layouts space blocks, how files are saved, and the thresholds the picture-reconstruction engine uses.
There was no original program to measure (the person supplied a written specification only), so every value comes from this code base. The **source** column names the file/function where the value lives; "spec" means the value was required by the specification; "estimated" means it is a design choice that should be tuned with real user pictures.

## Canvas and navigation
| Value | Number | Source |
|---|---|---|
| Zoom range | 5 % – 600 % | `canvas.rs` `zoom_at` (clamp 0.05..6.0) – estimated |
| Zoom step (buttons, Ctrl + / −) | ×1.2 | `canvas.rs` `zoom_controls`, `ui_main.rs` – estimated |
| Mouse zoom | **wheel** (also Ctrl + wheel / pinch), centred on the pointer: factor = e^(0.003 × scrolled points), one notch (~50 pt) ≈ ×1.16 | `canvas.rs` `WHEEL_ZOOM_RATE` – person's request; rate estimated |
| Scroll | Shift + wheel = horizontal, Alt + wheel = vertical | `canvas.rs` `canvas_ui` |
| Pan | middle-drag, Space + drag, Pan tool (H) | `canvas.rs` `Drag::Pan` |
| Fit-to-screen zoom limits | 10 % – 140 %, 40-unit margin; toolbar button after the Pan tool, Ctrl+0 | `canvas.rs` `fit_now`, `ui_main.rs` toolbar – estimated |
| Actual size | 100 %, toolbar "1:1" after Fit, Ctrl+1 | `ui_main.rs` toolbar |
| Minimap (project map) | 200 × 140 px, bottom-right, click/drag to navigate; see-through background (≈ 40 % white / 43 % dark), blocks at 75 % | `canvas.rs` `draw_minimap`, `fonts.rs` `minimap` – person's request; alpha estimated |
| Drawing units | 1 unit = 1 px at 96 DPI (0.75 pt) | `export_pdf.rs` |

## Editing
| Value | Number | Source |
|---|---|---|
| Grid step (default) | 10 units, snap on | `model.rs` `Diagram::default` – estimated |
| Smart alignment guide capture | 6 screen px | `canvas.rs` `snap_move` – estimated |
| Arrow-key nudge | 1 unit; Shift = 1 grid step | `ui_main.rs` `shortcuts` |
| Minimum block size when resizing | 20 × 14 units | `canvas.rs` `Drag::Resize` |
| Resize with Shift | keeps proportions | `canvas.rs` |
| Resize several blocks | handles on every selected block (up to 60); the same sides move by the same amount on all of them | `canvas.rs` `Drag::Resize { others }` – person's request |
| Layers | Page Up / Page Down = one step forward / back; Shift = to front / back | `ui_main.rs` `shortcuts` – person's request |
| Clipboard | Ctrl+C / Ctrl+X / Ctrl+V (also Ctrl+Ins, Shift+Del, Shift+Ins); copies selected blocks, container contents, groups, connectors between them; travels through the Windows clipboard as tagged text; plain text pastes as a text block | `app.rs` `copy` / `paste_text`, `CLIP_TAG` – person's request |
| Overlapping connectors | straight runs within 2.5 units of an earlier parallel overlapping run are pulled onto it; runs already drawn by a connector of the same colour, width and style are drawn once; identical arrowheads drawn once | `geometry.rs` `routed_edges`, `OVERLAP_SNAP` – person's request; tolerance estimated |
| Line styles | 9: solid, dashed, dotted, long dash, dash-dot, dash-dot-dot, short dash, sparse dots, double (two lines 0.45 × width, ±0.9 × width apart) | `model.rs` `Dash::pattern` – estimated patterns |
| Arrowheads | 8: none, filled, open, diamond, open diamond, dot, open circle, bar | `model.rs` `ArrowKind`, `geometry.rs` `arrow_shape` |
| Close a diagram tab | × on the tab; asks when it has blocks; undoable; the last tab becomes an empty diagram | `ui_main.rs` `close_diagram` – person's request |
| Alt while dragging | disables snapping | `canvas.rs` `snap_move` |
| Undo history | 200 steps (10–2000 in Settings) | `settings.rs` `undo_limit` – spec "extensive history" |
| Property-edit coalescing | edits of the same field within 1.2 s = one undo step | `app.rs` `push_undo` – estimated |
| Paste offset | +24, +24 units (grows with repeated pastes) | `app.rs` `paste` |
| Default block | 150 × 64 units, rounded 8, 13 pt text | `app.rs` `make_node`, `model.rs` `Style` |
| Org card / assistant | 190 × 76 / 170 × 62 units | `app.rs` `make_node` |
| Connection handles | 4 dots, 12 px outside the block, 8 px hit radius | `canvas.rs` `conn_handles` |
| Text line height | 1.28 × font size | `content.rs` `LINE_H` |

## Org-chart rules
| Value | Number | Source |
|---|---|---|
| Deleting a position | its subordinates move up to its manager | `app.rs` `delete_selection` – spec |
| Drop a position on another | it becomes that position's subordinate (cycles refused) | `canvas.rs` release of `Drag::Move`, `app.rs` `reparent` |
| Second solid manager | becomes a dotted functional line | `app.rs` `create_edge`, `wizard.rs` |
| Automatic re-layout | on by default for org charts; only the affected tree moves, anchored at its top position | `layout.rs` `relayout_around` – spec "minimise changes" |
| Assistants | placed beside the manager, alternate right/left, in a band of (height + 0.3 × level gap) | `layout.rs` `tree_layout` |

## Layout engine
| Value | Number | Source |
|---|---|---|
| Horizontal gap / level gap (default) | 30 / 60 units | `model.rs` `LayoutSettings` – estimated |
| Directions | top-down, bottom-up, left-right, right-left | spec |
| Balanced tree | subtrees side by side, parent centred | `layout.rs` `TreeCtx::subtree` |
| Compact tree | contour packing + leaf lists of ≥ 3 stacked ("hanging"), indent 14 | `layout.rs` – estimated |
| Layered (flow) layout | longest-path layers, 12 barycentre sweeps (best kept), 10 positioning passes | `layout.rs` `layered_layout` – estimated |
| Grid / circular | √n columns / circle sized to the blocks | `layout.rs` |
| Connector stub | 16 units before the first bend | `geometry.rs` `route_edge` |
| Obstacle avoidance | middle segment shifted in 4 % steps (11 tries) to miss blocks | `geometry.rs` `route_edge` – estimated |
| Arrowhead length | 9 + 2 × line width | `geometry.rs` `arrow_shape` |

## Files, saving, recovery
| Value | Number | Source |
|---|---|---|
| Native format | `.orgm` (JSON, pictures embedded) | `model.rs` `Project` – spec |
| Recovery autosave | every 60 s (10–3600 s) when something changed | `settings.rs`, `app.rs` `tick_autosave` – spec |
| Project-file autosave | on (when the project has a file) | `settings.rs` `autosave_file` |
| Crash detection | session lock file; backup offered at next start | `settings.rs` `Recovery` – spec |
| Version history | up to 50 named versions stored in the project | `app.rs` `save_version` – estimated |
| Safe save | write to `.tmp`, then rename | `model.rs` `Project::save` |
| Photos | downscaled to ≤ 600 px, JPEG | `app.rs` `pick_image_bytes` – estimated |

## Export and printing
| Value | Number | Source |
|---|---|---|
| PNG/JPG resolution | 96 / 150 / 200 / 300 / 600 DPI (default 200) | `ui_dialogs.rs` |
| JPG quality | 92 | `export_svg.rs` `export_jpg` |
| Page sizes | A4, A3, A2, A1, A0, Letter, custom (mm) | `export_pdf.rs` `PAGE_SIZES` – spec |
| PDF default | landscape, 10 mm margin, fit to page | `export_pdf.rs` `PdfOpts` |
| Multi-page tiling | 100 % = 96 units per inch; pages labelled row/column with trim boxes | `export_pdf.rs` |
| PowerPoint | 16:9 slide, native shapes + connectors, one slide per diagram | `interop.rs` `export_pptx` |
| Lossless round trip | SVG and PDF carry the native project inside | `export_svg.rs`, `export_pdf.rs` |

## Picture-to-diagram reconstruction
| Value | Number | Source |
|---|---|---|
| Working resolution | downscale above 2200 px; upscale below 900 px to ~1400 px | `vision.rs` `preprocess` – estimated |
| Deskew search | ±10° in 0.5° steps, refined in 0.1° steps | `vision.rs` `estimate_skew` |
| Noise reduction | median 3×3 only if > 0.4 % isolated pixels | `vision.rs` `noise_level` – estimated |
| Contrast stretch | only if the tonal range ≤ 170 levels | `vision.rs` `stretch_contrast` – estimated |
| Background cleanup | 24 px tiles, skipped if lighting varies < 6 % | `vision.rs` `clean_background` – estimated |
| Filled-shape opening radius | min(w,h)/280, clamped 3–9 px | `recog.rs` `recognize` – estimated |
| Minimum block area | 0.06 % of the picture (≥ 300 px) | `recog.rs` – estimated |
| Uncertain shape | confidence < 0.45 | `recog.rs` – estimated |
| Line-to-block touch tolerance | max(2 × line width + 5 px, 0.2 % of diagonal) | `recog.rs` – estimated |
| Dashed-line chaining gap | max(4 px, 0.6 % of diagonal) | `recog.rs` – estimated |
| Arrowhead detection | ink density near the end > 2 × a plain line | `recog.rs` `arrow_at` – estimated |
| OCR | Windows built-in OCR (offline), Tesseract if installed; Italian / English | `ocr.rs` – spec |
| OCR crop | greyscale, contrast-normalised, enlarged to ~170 px high (≤ 5×) | `ocr.rs` `ocr_block` – estimated |
| Diagram scale | median block height → 70 units (0.25×–3×) | `wizard.rs` `scale_factor` – estimated |
| Font size from picture | OCR line height × 0.78 (8–30 pt) | `wizard.rs` `recog_to_diagram` – estimated |

## Controls (key bindings)
Ctrl+N new · Ctrl+O open · Ctrl+S save · Ctrl+Shift+S save as · Ctrl+P print · Ctrl+E export PDF · Ctrl+I reconstruct from picture · Ctrl+Z / Ctrl+Y undo/redo · Ctrl+X/C/V · Ctrl+D duplicate · Del delete · Ctrl+A select all · Ctrl/Shift+click multi-select · Ctrl+G / Ctrl+Shift+G group/ungroup · Ctrl+L lock · Ctrl+]/[ forward/backward · Ctrl+Shift+]/[ front/back · F2 or double-click edit text · Tab add subordinate · Enter add colleague · Ctrl+Shift+L automatic layout · Ctrl+0 fit · Ctrl+1 100 % · V / C / H select / connect / pan tool · Esc clear selection · Ctrl+Shift+D light/dark interface.

## On screen
Menu bar (File, Edit, View, Insert, Layout, Format, Tools, Help) · toolbar · shape library (left) · diagram tabs + canvas + zoom controls (bottom-left) + minimap (bottom-right) · properties panel (right) · status bar (hints, object counts, selection, unsaved marker, zoom %). Language switch EN/IT at the top right.

## Interface look (light / dark)
Asked for by the person ("aggiungi la versione dark dell'interfaccia").

| Value | Setting | Source |
|---|---|---|
| Choices | Light · Dark · Follow Windows (*View › Interface*) | `fonts.rs` `apply_ui_theme` |
| Default | Follow Windows (automated runs: light unless `ORGANIGRAM_UI=dark`) | `settings.rs` `ui_theme` – estimated |
| Toggle key | Ctrl+Shift+D (works while typing too) | `ui_main.rs` shortcuts – estimated |
| Remembered | yes, in settings.json | `ui_main.rs` `set_ui_theme` |
| Window title bar | follows the choice (Windows dark title bar) | `ViewportCommand::SetTheme` |
| Dark panels / windows / workspace | #202227 / #26292f / #181a1e | `fonts.rs` – estimated |
| Accent (selection) | #2d68ba dark, #2d70c8 light | `fonts.rs` – estimated |
| Diagrams | keep their own colours (prints and exports unchanged) | design choice |
| Dark diagram theme | page #1b1e24, top level #2668b2, others slate, borders #6096d6, connectors #96a4b8, no shadows | `theme.rs` `dark` – estimated |
| Dark page softening | vacant/department/container fills blend towards the page instead of white | `theme.rs` `apply_theme` |
| Grid on dark pages | opaque lines 5 % / 11 % lighter than the page | `render.rs` `draw_grid` – estimated |
| Start-up sample | uses the dark diagram theme while the interface is dark, until the person edits it or opens another file | `ui_main.rs` `match_welcome_look` |
| Toolbar switch | moon (to dark) / sun (to light) at the top right | `ui_main.rs` toolbar – person's request |
| Custom interface colours | accent, panels, windows & menus, area around the drawing, text – kept separately for the light and the dark look | `settings.rs` `UiCustom`, `fonts.rs` `apply_ui_colors` – person's request |
| "Original" theme | the diagram's look before the first theme (picture colours or own styling), saved in the project and restorable | `theme.rs` `apply_theme_by_person` – person's request |

## Fonts
| Value | Setting | Source |
|---|---|---|
| Fonts offered | 3 most used in the open file (counted over all blocks), then built-in names, then every installed Windows font | `fonts.rs` `fonts_by_use` / `system_fonts` – person's request |
| Loading | font list read in the background at start-up; a font file is read the first time a diagram uses it | `fonts.rs` `ensure_fonts` |
| PDF | maps to its standard Sans/Serif/Mono fonts (system fonts are not embedded) | `export_pdf.rs` – limitation |

## Release, installer, updates
| Value | Setting | Source |
|---|---|---|
| Product name | Flowchart Master (executable FlowchartMaster.exe) | `update.rs` `APP_NAME` – person's request |
| Version / release | 1.1.0, release 2 (progressive, `release.txt`; file version 1.1.0.2) | `Cargo.toml`, `build.rs` |
| Installer name | FlowchartMaster-Setup-<version>-r<release>.exe | `update.rs`, `package.ps1` |
| Install folder | %LOCALAPPDATA%\Programs\Flowchart Master (no admin rights) | `update.rs` `default_install_dir` |
| Update folder | the folder installed from, or the one set in Settings | `update.rs` `update_folder` |
| Update check | at start-up (background) and Help › Check for updates; a higher release number counts as newer | `update.rs` `scan` |
| Program icon | the person's picture (rounded corners), 16–256 px | `assets/icon.ico`, `build.rs` |
| Online update source | GitHub releases of Oneshotblu/FlowchartMaster (API `/releases`, then uploaded Setup files in the repo's main folders); 20 s timeout; only when the repository is public | `update.rs` `check_github` – person's request |
| Newer means | higher version, or same version with higher release number (`-r<N>` in the file name or tag) | `update.rs` `is_newer` |
| File picked from a release | Setup/installer .exe first, never ARM64 or 32-bit builds | `update.rs` `pick_asset` |
| Red update button | top right, only while an update is available / downloading / ready; hidden otherwise or for a skipped release | `ui_main.rs` `update_button` – person's request |
| Download | background, progress in the button and dialog, saved to %TEMP%\FlowchartMaster-update, must start with "MZ" and be > 100 KB | `update.rs` `spawn_download` |
| About disclaimer | update status (up to date / not up to date / could not check / not checked) + what the check sends | `ui_dialogs.rs` About – person's request |
