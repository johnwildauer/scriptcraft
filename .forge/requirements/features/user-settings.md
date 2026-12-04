# Requirements: User Settings

## Purpose
A writer's app-wide preferences persist across launches and stay separate from any screenplay or FDX document. Changing them never dirties a document or affects undo, layout, or exports.

## Requirements

### Scope and persistence
- **REQ-SET-001:** The system keeps global preferences separate from documents: appearance, default new-document template, scroll speed, toolbar composition, view toggles (including ruler), SmartType toggles, spell-check enable, Writing Stats timeout, Writing Stats ridge slice count, Story Map visibility, and Navigator visibility.
- **REQ-SET-002:** The system saves real preference changes automatically, with no Save action or confirmation dialog.
- **REQ-SET-003:** Preference changes do not dirty the document or alter undo/history, layout, or exports. Document Undo does not undo them.
- **REQ-SET-004:** Preference changes that match the current value cause no write.
- **REQ-SET-005:** Changes made just before quit may be lost, and concurrent app processes do not merge settings; the last completed save wins.

### Startup
- **REQ-SET-006:** The system loads settings before the first window content renders.
- **REQ-SET-007:** A no-document launch and File → New use the saved default template. An explicit New from Template choice or a supplied document path takes precedence and is never altered by the saved preference.
- **REQ-SET-008:** The default template is stored as a stable built-in catalog ID. An unknown ID falls back to Screenplay for that launch without rewriting settings.
- **REQ-SET-009:** The saved default template changes when New from Template successfully launches its new window, or when the writer picks one in Preferences.

### Recovery and reset
- **REQ-SET-010:** Missing settings use defaults without creating a file at launch. Missing fields use their defaults and unknown keys are tolerated.
- **REQ-SET-011:** Unreadable, malformed, or unsupported-version settings are backed up non-destructively before defaults load. If the backup fails, persistence is disabled for that run.
- **REQ-SET-012:** Unknown theme values resolve to System. Unknown toolbar item IDs are omitted from the effective toolbar, and an empty result uses that toolbar's default.
- **REQ-SET-013:** Loading, filtering, or falling back never writes settings by itself.
- **REQ-SET-014:** The writer can reset all preferences to defaults without a manual save or success dialog. Reset is not a document operation.

### Preferences window
- **REQ-SET-015:** Tools → Preferences opens an overlay in the main window with General, Editing, and SmartType sections. Done, the close button, Escape, a click outside, or the same command closes it.
- **REQ-SET-016:** Every control shows the current saved value and applies a change at once; there is no OK, Cancel, or Apply.
- **REQ-SET-017:** General offers Appearance (System, Day, Night, Midnight), the default new-document template (the built-in catalog, in order), and scroll speed from 0.5× to 5× in steps of 0.5.
- **REQ-SET-018:** Editing offers spell checking, ruler, and Outline Editor visibility. SmartType offers the six SmartType options with the labels the SmartType window uses.
- **REQ-SET-019:** A preference changed here and the same preference changed from its menu, status control, or dialog are one value; each shows the other's change.
- **REQ-SET-020:** While the overlay is open, no keystroke reaches the editor and no command runs except its own, Close, and Quit. Closing returns focus to the Body editor if it held focus before.

## Non-goals
- A toolbar editor, live settings reload, or cross-process sync.
- A Restore Defaults control, or document-level settings in Preferences.

## Constraints
- Toolbar item catalog and defaults: [desktop-workspace.md](desktop-workspace.md).
- Default-template precedence for opened documents: [native-document-lifecycle.md](native-document-lifecycle.md).

Code: `apps/scriptcraft/src/settings.rs::SettingsStore`, `apps/scriptcraft/src/chrome/preferences.rs::show_if_open`
