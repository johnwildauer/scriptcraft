# Requirements: Command Palette

## Purpose
A keyboard-first way to find and run any menu command by name from the main window. It adds no commands of its own and owns no screenplay meaning.

## Requirements

### Opening and closing
- **REQ-PAL-001:** Tools → Command Palette (primary+Shift+A) opens a centred overlay in the main window with an empty query and keyboard focus in its search field. The same command closes it.
- **REQ-PAL-002:** Escape, a click outside the overlay, or running a command closes the palette. Closing returns focus to the Body editor if it held focus when the palette opened.
- **REQ-PAL-003:** While open, the palette owns keyboard and pointer input in the main window: no keystroke reaches the editor, and no command or accelerator runs except the palette toggle, Close and Quit. Text-editing keys act on the search field.
- **REQ-PAL-004:** The palette cannot open while a dialog, migration prompt, replacement, or native output owns input.

### Listing and search
- **REQ-PAL-005:** The palette lists every menu row that has an action, including each zoom preset and each Change Element To type; disabled placeholders are never listed. Each row shows the command label, its menu path, and its shortcut if it has one.
- **REQ-PAL-006:** Labels and enabled state are those the menus showed when the palette opened. Unavailable commands are listed dimmed, after available ones, and cannot be run.
- **REQ-PAL-007:** Typing filters the list: every whitespace-separated word of the query must appear, case-insensitively, in the command's menu path or label. Labels starting with the query come first, then labels with a word starting with the first query word, then the rest; ties keep menu order. An empty result reads "No matching commands".
- **REQ-PAL-008:** Up and Down move the selection and wrap; the first row is selected after every query change. Enter runs the selected command; a click runs the clicked one.

### Running
- **REQ-PAL-009:** Running a command closes the palette and dispatches that command once through the same path as its menu row, with availability rechecked; a command no longer available does nothing.
- **REQ-PAL-010:** Palette state is transient per window and never enters document, session, settings, or command data.

## Non-goals
- Fuzzy or typo-tolerant matching, recently-used ordering, or commands that are not menu rows.
- Searching document content, scenes, or files.
- A palette in the Title Page or dialog windows.

Code: `apps/scriptcraft/src/chrome/command_palette.rs::show_if_open`
