# Requirements: User Settings

## Purpose
A writer's app-wide preferences persist across launches and stay separate from any screenplay or FDX document. Changing them never dirties a document or affects undo, layout, or exports.

## Requirements

### Scope and persistence
- **REQ-SET-001:** The system keeps global preferences separate from documents: appearance, default new-document template, toolbar composition, view toggles (including ruler), SmartType toggles, spell-check enable, and Story Map visibility.
- **REQ-SET-002:** The system saves real preference changes automatically, with no Save action or confirmation dialog.
- **REQ-SET-003:** Preference changes do not dirty the document or alter undo/history, layout, or exports. Document Undo does not undo them.
- **REQ-SET-004:** Preference changes that match the current value cause no write.
- **REQ-SET-005:** Changes made just before quit may be lost, and concurrent app processes do not merge settings; the last completed save wins.

### Startup
- **REQ-SET-006:** The system loads settings before the first window content renders.
- **REQ-SET-007:** A no-document launch and File → New use the saved default template. An explicit New from Template choice or a supplied document path takes precedence and is never altered by the saved preference.
- **REQ-SET-008:** The default template is stored as a stable built-in catalog ID. An unknown ID falls back to Screenplay for that launch without rewriting settings.
- **REQ-SET-009:** The saved default template changes only after New from Template successfully launches its new window.

### Recovery and reset
- **REQ-SET-010:** Missing settings use defaults without creating a file at launch. Missing fields use their defaults and unknown keys are tolerated.
- **REQ-SET-011:** Unreadable, malformed, or unsupported-version settings are backed up non-destructively before defaults load. If the backup fails, persistence is disabled for that run.
- **REQ-SET-012:** Unknown theme values resolve to System. Unknown toolbar item IDs are omitted from the effective toolbar, and an empty result uses that toolbar's default.
- **REQ-SET-013:** Loading, filtering, or falling back never writes settings by itself.
- **REQ-SET-014:** The writer can reset all preferences to defaults without a manual save or success dialog. Reset is not a document operation.

## Non-goals
- A toolbar editor, live settings reload, or cross-process sync.

## Constraints
- Toolbar item catalog and defaults: [desktop-workspace.md](desktop-workspace.md).
- Default-template precedence for opened documents: [native-document-lifecycle.md](native-document-lifecycle.md).

Code: `apps/scriptcraft/src/settings.rs::SettingsStore`
