# Feature Blueprint: Story Map

Requirements: [features/story-map.md](../../requirements/features/story-map.md)

## Composition
- [Document model](../components/document-model.md) — `crates/scriptcraft-model/src/story_map.rs`: Project aggregate (board UUID, target pages, lanes); placement lives on BeatCard.
- [Editing session](../components/editing-session.md) — `crates/scriptcraft-session/src/editing/story_map.rs`: placement planner and target operation.
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — `crates/scriptcraft-fdx/src/story_map.rs` (import), `story_map_candidate.rs` (finalization), `story_map_output.rs` (output). Winner and reconcile rules live there.
- [Layout and pagination](../components/layout-and-pagination.md) — `crates/scriptcraft-layout/src/story_map.rs`: timeline geometry and scene projection inputs; canonical Body layout is the source.
- [Command contract](../components/command-contract.md) — `crates/scriptcraft-commands/src/command.rs::StoryMapTargetSet` and `StoryMapBeatPlacementSet`.
- `apps/scriptcraft/src/views/story_map/` — root-level strip: viewport, ruler, scrollbar, script track, scene preview, target dialog, pointer/interaction.
- `apps/scriptcraft/src/views/beat_drag.rs` — shared drag coordinator.
- [Beat Board](beat-board.md) — card owner and drag source; Beat Board owns card text, selection, and FDX DisplayBoard rules.

## Flow
- Place or move (REQ-MAP-008–012): drag release sends card identity, destination lane UUID, start and length eighths; the session planner computes the full result and publishes once.
- Set target (REQ-MAP-006–007): ruler action and context menu share one dialog; the session operation rejects a reduction below the maximum placement end.
- Scene projection (REQ-MAP-019–020): canonical Body layout, quiet deadline, atomic snapshot replacement.
- Save (REQ-MAP-023–025): detached output reconciles the winning board; Save/Save As is the only write path.

## Feature rules
- Placement is owned by the BeatCard; there is no parallel placement map, history, dirty flag, or StableId namespace. Board and lane UUIDs are not StableIds.
- Lane Level is metadata only; lane identity is the UUID, order is source order, and placement resolves lanes by exact Type.
- Placements are checked integer eighth-page values bounded by the target.
- Session placement takes a primary card, lane UUID, start, length; it never accepts a precomputed displaced list.
- The planner computes the full follower and displacement cascade or rejects all changes; a rejection or no-op changes no Project, selection, history, or dirty state.
- A card moves at most once per planner pass; a lower-lane move never pulls upward; resize collects no followers.
- Target edit (`story-map.target.set`) is a non-Body, selection-independent edit: one typed value, one publication, no planner participation.
- Visibility is a desktop presentation command with no semantic path.
- Strip height, viewport width, ScrollOrigin, and ZoomLevel are disposable FDX view state captured on Save; hover, selection, capture, previews, and caches are never Project data.
- Open never rewrites source, normalizes duplicates, dirties Project, or creates history; import fallbacks affect only the in-memory projection.
- Whole-card deletion removes its placement; no independent placement deletion exists.
- Single drag owner: a valid Story Map release claims the candidate and emits one placement operation; the Beat Board adapter cancels its local gesture. Invalid drops cancel without fallback.
- Scene projection is a lightweight immutable derivation of canonical Body `ScreenplayLayout`, not a second paginator; zoom, scroll, height, and Beat-only actions do not rebuild it.
- The scene projection is scheduled while the Outline Editor or the Navigator is visible; the Navigator reads the same snapshot.
- Failed refresh keeps the last valid same-document snapshot; document identity prevents cross-document reuse.
- The scene preview is read-only: no editing, selection, caret, clipboard, IME, or native viewport.
- Selection, focus, and text editing never migrate from the Beat card to the strip.
- The strip composes below the toolbar and above the active root viewport, depending only on Project data, document view state, theme, and interaction interfaces.

## Decisions
- Placement on the existing BeatCard — one semantic Beat owner shared by both roots, no copy to keep in sync.
- Reject-all on cascade overflow — partial placement results would silently reorder the writer's plan.
