# Component Blueprint: User Settings

## Responsibility
Owns durable app-wide preferences: location, load, recovery, schema, and debounced atomic persistence. Consumed by the desktop app, which projects values into UI state. Requirements: [User Settings](../../requirements/features/user-settings.md).

## Code
- `apps/scriptcraft/src/settings.rs` — Serde/TOML `Settings`, `ThemeChoice`, `SettingsStore`, load/recovery, writer thread
- Entry points: `apps/scriptcraft/src/settings.rs::SettingsStore`, `SettingsStore::load`, `SettingsStore::reset_to_defaults`, `load_from_path`, `recover_existing_file`, `backup_existing_file`, `start_writer`, `writer_loop`, `save_atomically`

## Contracts
- **Invariants:**
  - Settings are not Project, EditingSession, FDX, layout, command-wire, or export state; changes never dirty or alter document history.
  - One `SettingsStore` is owned by the app and used on the app thread only; filesystem work runs on one named writer thread.
  - Location: `directories::ProjectDirs` ("com", "ScriptCraft", "ScriptCraft") config dir plus `settings.toml`; the resolved path is logged at startup.
  - No project dirs: in-memory defaults, persistence off for the process; never the repo or working directory.
  - Missing file loads defaults and creates nothing; partial files fill from struct defaults; unknown keys are tolerated and may be dropped on the next save.
  - Missing schema version means 1; unknown theme strings resolve to System; unknown template IDs stay raw and fall back to Screenplay as an effective value only.
  - Loading, fallback, and toolbar filtering never write settings.
  - Malformed, unreadable, or incompatible files are moved to `settings.toml.bak` or the first free bounded numeric suffix via no-clobber hard link then unlink; recovery is synchronous before first render.
  - Failed backup keeps defaults in memory and disables persistence for the process, so unrecovered data is never overwritten.
  - Setters are no-op-aware: an unchanged value queues no write.
  - Real changes publish owned snapshots over an MPSC channel; the writer waits a 350 ms quiet period (restarting on newer snapshots) and saves only the latest.
  - Save is atomic: complete snapshot to a unique same-directory temp file, sync, rename over destination; a failure warns, removes only its own temp file, and keeps the prior file.
  - Raw toolbar arrays are saved as held; filtering never mutates them.
  - Reset restores all defaults and queues a snapshot even if already default; memory-only when persistence is unavailable.
  - There is no shutdown flush: recent changes may be lost on exit. Concurrent processes do not merge; last completed save wins.
- **Interfaces:**
  - `schema_version` (1), `theme`, `template` (stable built-in ID string), `scroll_sensitivity`, `show_ruler`, `show_story_map`, `show_navigator`, `spell_checking_enabled`, `stats_timeout_minutes`, `stats_ridge_slices`, six `smart_type_*` booleans, `toolbar`, `title_page_toolbar` (ordered ID string lists).
  - Defaults live in `Settings::default`; wrong field types or non-string toolbar members trigger whole-file recovery.
  - Template validation and loading belong to `crates/scriptcraft-fdx/src/builtin_templates.rs::BuiltinTemplateId`; the effective template is `SettingsStore::effective_template`.
  - Toolbar ID resolution belongs to the toolbar item catalog in `apps/scriptcraft/src/chrome/toolbar_items.rs`; settings carry no labels, commands, or widget state.
  - A supplied document path or explicit New from Template ID outranks the saved template; the saved template changes after a successful New from Template spawn or a Preferences choice.
  - `SettingsStore::stats_timeout_minutes` returns 3 for any stored value outside 3, 5, 10, 15, 30, 60.
  - `SettingsStore::set_scroll_sensitivity` stores the raw multiplier; `SettingsStore::scroll_sensitivity` still falls back to the default for a non-finite or non-positive value.
  - `--reset-settings` at startup calls `SettingsStore::reset_to_defaults`; Lists/Options SmartType Reset only stages values until OK.
- **Must not:** Own egui policy, item definitions, or template content; use an async runtime, locks, file watchers, or live broadcast; block the UI thread on writes.

## Decisions
- Debounced background writer — real changes are frequent and the UI must never wait on disk.
- Raw values kept in the snapshot — unknown IDs and out-of-range values survive unrelated saves and fall back only at read time.
- Backup and persistence-off on recovery failure — a later save must not destroy a file the user might repair.
