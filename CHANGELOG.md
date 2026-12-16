# Changelog

Version history of Flowchart Master, newest first; the setup and the update window read the "### New in X.Y.Z" sections below.

### New in 1.2.1
- Idle fix: the window no longer redraws continuously when nothing changes, so CPU and memory stay flat while the program is open.
- At start the last opened file is reopened; otherwise a single empty "Untitled" tab.
- Setup offers two modes: "For all users" (default, installs into Program Files, common Start menu, HKLM entries, file type for everyone; asks for administrator rights and relaunches itself elevated) and "Only for me" (your profile, never needs administrator rights).
- If administrator rights are refused, the setup explains it and offers the other mode; an update of an all-users installation is cancelled cleanly and the installed program keeps working.
- Installing into a different folder than before removes the old installation (program files, shortcuts, uninstall entry, file type), including the old `Programs\Flowchart Master` folder of 1.1 / 1.2.0; settings, recent files, recovery files and documents are never touched.
- Updates reinstall in the same mode and folder as the installation in use.
- Uninstall works for both modes (all-users asks for administrator rights); an exe still in use is removed right after the program closes.

### New in 1.2.0
- Org data fields shown in boxes with a checkbox, two-line fields.
- Text alignment fixed (also in existing files).
- Snapping to recurring spacing with highlight.
- Connectors selectable, movable and reconnectable.
- Copy/paste format for every element.
- Deleting a box no longer moves the rest.
- Rounded and square themes drawn cleanly.
- Type hex colours and reuse them in the palette.
- Single program instance.
- New diagrams open as tabs, tabs reorder by dragging.
- Save confirmation.
- Ribbon: new Connect icon next to Subordinate, "Auto-Layout" button.
- Sample list only in File menu.
- "Save a copy" removed.
- Update button and progressive version numbers in file names.

### New in 1.1.0
- First public release.
