# Feature Blueprint: Writing Stats

Requirements: [features/writing-stats.md](../../requirements/features/writing-stats.md)

## Composition
- [User Settings](../components/user-settings.md) — `stats_timeout_minutes`
- [Chrome Design System](../components/chrome-design-system.md) — `Tokens` for every chart colour
- [Layout and Pagination](../components/layout-and-pagination.md) — `crates/scriptcraft-layout/src/story_map.rs::body_page_extent`
- `apps/scriptcraft/src/stats/store.rs::StatsStore` — worker thread owning the SQLite connection; schema, writes, snapshot, import
- `apps/scriptcraft/src/stats/mod.rs::Tracker` — session state machine on the app thread
- `apps/scriptcraft/src/stats/mod.rs::WritingStats` — store, tracker, latest snapshot; `ScriptCraftApp::stats_tick`, `stats_note_edit`, `stats_document_replaced`, `stats_shutdown`
- `apps/scriptcraft/src/stats/aggregate.rs` — pure bucketing, streaks, peaks, heat levels, ridge slices
- `apps/scriptcraft/src/widgets/writing_stats/mod.rs::show_if_open` — native viewport; `widgets/writing_stats/charts.rs` — bars, heat map, ridgeline

## Flow
- Record (REQ-STATS-001–006): `commands/dispatch.rs::dispatch_command` calls `stats_note_edit` → `stats_tick` advances the tracker each frame, samples words and pages at most every 5 s in Script view, and sends a `SessionWrite` at most every 15 s and at close → the worker inserts or updates the row.
- Exit (REQ-STATS-002, 008): eframe `on_exit` → `stats_shutdown` finishes the session and sprint, then waits for the worker.
- Sprint (REQ-STATS-007): `stats_tick` watches `SprintTimer::sprint_progress` and sends start and end.
- View (REQ-STATS-009–015): the window asks for a snapshot every 5 s; the worker replies only when the file, its own writes or the GMT offset changed; aggregates are rebuilt when the snapshot generation or the selection changes.
- Goals (REQ-STATS-016–017): `Intent::SetGoals` → `StatsRequest::SetGoals`.
- Import (REQ-STATS-018): `commands/dispatch.rs` routes `Command::FileImportWritingStats` to `ScriptCraftApp::stats_import_from_final_draft` → `StatsRequest::Import` → `StatsEvent::Imported` → notice in the window.

## Feature rules
- The file is `ProjectDirs("com","ScriptCraft","ScriptCraft").data_dir()/productivity.db` with Final Draft's `db_version` 2 tables verbatim and the default journal mode.
- Only the worker thread touches the file; the app thread never waits on it except for at most 3 s in `on_exit`.
- Timestamps are Unix seconds UTC; `GMTOffset` is read from SQLite at insert time; all bucketing uses `StartDate + GMTOffset`.
- A written `EndDate` is `min(now, last edit + timeout, next top-of-hour)`.
- A session's first write inserts the row; later writes with the same token update it.
- `DocumentIndex` is the `documents` rowid of the project's first Document-domain foreign identity, or 0.
- Nothing aggregates while painting; one response per chart, hit-testing by pointer position.
- `productivity_goals` holds at most one row per `GoalTypeId`, with `GoalId = GoalTypeId + 1`, `EndDate` NULL and one shared `StartDate`; every change rewrites the table, and legacy rows are normalised when the store opens.
- Time `GoalValue` is seconds, as Final Draft writes it; the dialog shows hours when the value is a whole number of hours.
- The window anchor is a local hour index; every range derives its edges, title and ridge slices from it.
- Chart scale is `stats/aggregate.rs::peak_bucket` for the metric and range, cached per snapshot generation; it never depends on the anchor.

## Decisions
- Final Draft's schema unchanged — history moves in through the import.
- Edits only, with the idle tail — matches how Final Draft stores a session while leaving out its edit-free sessions.
- Top-of-hour split — Final Draft does it, and hourly charts need no proportional guess for most sessions.
- Local time as recorded — Final Draft's UTC hour buckets misplace peaks.
- Sampling instead of per-keystroke diffing — word and page counts are whole-document values; a 5 s sample bounds the cost.
- Sessions spread uniformly for minute slices — the format holds no finer data.
- One range and anchor for Bars and Ridge — the two charts are views of the same period, so navigation, totals and goals need one code path.
