# Component Blueprint: Editing Session

## Responsibility
- Owns in-memory editing of one open document: transactional edits over the [Document Model](document-model.md) `Project`, selections, typing state, history, revision/dirty state, and atomic publication.
- UI-independent. Consumed by the [Command Contract](command-contract.md) executor, desktop adapters, and [FDX preservation and storage](fdx-preservation-and-storage.md) save/rebase.
- Transient state (selections, typing styles, generated marks, mutation token) is never persisted as document content.

## Code
- `crates/scriptcraft-session/src/editing/state.rs::EditingSession` — live Project, clean baseline, selections, typing state, history stacks, revision, dirty, mutation token.
- `crates/scriptcraft-session/src/editing/mod.rs::EditError` — public editing API and error type.
- `crates/scriptcraft-session/src/editing/candidate.rs` — detached candidate construction, scoped/full validation, publication.
- `crates/scriptcraft-session/src/editing/history.rs` — `Snapshot`, undo/redo. `editing/selection.rs` — selection validation/remap.
- `crates/scriptcraft-session/src/editing/body.rs`, `text.rs`, `rich_paragraph.rs`, `formatting.rs`, `title.rs` — text, run, and formatting edits per surface.
- `crates/scriptcraft-session/src/editing/structure.rs` — split, join, delete, exact-key Type change. `editing/policy.rs` — Enter/Tab Behavior decisions, generated Parentheticals.
- `crates/scriptcraft-session/src/editing/definitions.rs` — definition-registry replacement with explicit key remap. `editing/derived.rs` — derived invalidation and safe-stop refresh.
- `crates/scriptcraft-session/src/editing/completion.rs` — evidence-bound completion acceptance and Tab preparation.
- Feature projections hosted here, rules in the feature blueprints: `editing/beat_board.rs`, `editing/beat_rebase.rs`, `editing/dialogue_alts.rs`, `editing/dual_dialogue.rs`, `editing/script_notes.rs`, `editing/script_note_rebase.rs`, `editing/story_map.rs`, `editing/smart_type.rs`, `editing/smart_type_learning.rs`, `editing/smart_type_ranking.rs`, `editing/smart_type_settings.rs`, `editing/ignored_words.rs`, `editing/dialogue_continuation_settings.rs`, `editing/macros.rs`, `editing/speech_relationships.rs`.
- `crates/scriptcraft-session/src/editing/find.rs` — `find_body_matches`, `FindOptions`, `EditingSession::replace_body_matches`; pure Body search and one-transaction replace ([Find and replace](../features/find-replace.md)).
- Native save/rebase and storage live in `crates/scriptcraft-session/src/storage/save.rs`.

## Contracts
- **Invariants:**
  - Session APIs are the only mutation boundary. Readers receive immutable Project/layout inputs.
  - Every edit builds a detached candidate, validates it, then publishes content, source projection, selections, identity state, snapshot, revision, and dirty together.
  - No-op, validation failure, identity or capacity failure, and preservation failure change nothing: no history, redo, revision, dirty, selection, or token change.
  - One chronological history spans Body, Title Page, and feature surfaces. Each snapshot carries its own surface selections. Undo/redo restore exact Project/source/identity/selection state.
  - Selection-only and typing-state changes advance the mutation token without revision, history, or dirty change.
  - Dirty is derived by comparing the live Project with the clean baseline, so manual restoration to the clean value reads clean. Revisions and pointers never force equality.
  - Auto-correction rebaselines clean only when the session was clean immediately before it and the correction completed without deferral.
  - Body and Title Page keep independent selections and typing styles but share one Project, revision, dirty baseline, and history. Positions are UTF-8 byte boundaries validated against their surface.
  - Canonical text is never normalized by casing, whitespace, or presentation; `AllCaps` and font policy are display-only.
  - Body is `Vec<Arc<BodyOwner>>`. Clones, candidates, snapshots, and baselines share unchanged owners. `BodyOwner::update` replaces an owner only when its canonical semantics change.
  - Owner revisions are local runtime metadata, excluded from equality and serialization.
  - Inline runs: the model's shared normalizer (`normalize_runs` in `crates/scriptcraft-model/src/formatted_text/normalize.rs`) is the sole authority. Every touched paragraph is normalized after run, text, or structure edits.
  - Enter/Tab resolve the current definition's ReturnKey/TabKey by exact open key through `Project::resolve_paragraph_behavior_target`. Absent or unresolved targets are consumed no-ops with no fallback to Action or the current type.
  - Special rules key on exact semantic capabilities (Scene Heading, Character, Transition, Parenthetical), never on arbitrary labels or `PaginateAs`.
  - Split keeps the current exact key. Join and collapsed Delete/Backspace join only equal keys. Empty-element removal is tried first. Range deletion is not type-gated.
  - A real Body Type change to a different exact key clears direct paragraph overrides. Same-key assignment is a no-op. Generic Title Type changes apply only to TitlePage Content paragraphs.
  - Generated-Parenthetical marks are session-only, undoable, and never serialized. Successful content edits invalidate them. They survive save rebase only while the mapped owner is still a Parenthetical with text `()`.
  - Definition replacement takes the complete ordered registry plus explicit body/title key mappings. Every managed key must stay defined or be mapped. Failure publishes nothing.
  - `set_element_definitions` takes the expected and updated registries plus remappings from removed or renamed keys to present keys, and filters them to the keys in use on each surface. A stale baseline, a renamed, removed or re-paginated required base element, an invalid remapping or new key, or an explicit default colour or highlight publishes nothing.
  - Derived scene/cast refresh is owner-local and nonblocking. Deferral never rejects an edit or blocks Save.
  - An edit may skip derived classification only when a scoped validator proves a nonstructural single-element candidate with unchanged identity and registry, and neither before nor after key has Scene Heading or Character capability.
  - Identity-use and paragraph-location indexes are transient and lazily ensured by each identity-sensitive consumer before removal or ID allocation.
  - Save rebase maps selections by stable ID, then unique foreign ID, then bounded exact-type/text fallback. The reread Project becomes live and clean baseline. History stays. Failed identity mapping fails before publication.
  - Fresh template-backed sessions start semantic-clean with no native path or baseline. Ordinary Save needs a matching path/baseline pair, otherwise it routes to Save As.
  - Effective `DocumentPageLayout` lives in the Project and participates in equality, dirty, history, and rebase. Session layout inputs are derived read-only from the Project.
  - Completion acceptance binds document identity, mutation token, projection generation, owner ID/text, and caret. Stale evidence is rejected without mutation.
- **Interfaces:**
  - `EditingSession::mutation_token` is an ephemeral cursor for executor outcome detection. It is excluded from semantic equality and snapshots, and is not a document revision.
  - `EditingSession::change_element_type` and `EditingSession::change_title_element_type` take exact `ElementTypeKey` values. Same-key is a no-op. Unknown keys publish nothing.
  - Layout and pagination read published Projects only. Cache identity rules are in [Layout and pagination](layout-and-pagination.md).
- **Must not:**
  - Depend on FDX or GUI coordinates in pure editing modules. Layout adapters resolve coordinates to semantic positions before calling the session.
  - Own a parallel definition registry or history. Definitions travel with Project clones.
  - Create structural capability from Behavior targets or `PaginateAs`.
- **Rules:**
  - `body_fragment::insert_fragment_at` and `macros.rs::insert_macro` are the only typed multi-element insertions. Neither removes the caret paragraph; `insert_macro` retypes it only when it is empty.
  - Direct paragraph overrides recorded for an element inserted in the same transaction are projected to its managed source paragraph after body reconciliation (`formatted_text::sync_inserted_paragraph_overrides`).
  - Write an FDXT source, template path, or save baseline.
  - Hold feature rules. Dual dialogue, Alts, Beat, ScriptNote, SmartType, and spelling rules live in [Dual Dialogue](../features/dual-dialogue.md), [Alt Dialogue](../features/alt-dialogue.md), [Beat Board](../features/beat-board.md), [Script Notes](../features/script-notes.md), and [Screenplay Editing](../features/screenplay-editing.md).

## Decisions
- One session boundary for canonical semantics, surfaces, and transient state — selections and typing styles share lifetimes with history.
- Atomic candidate publication. Scoped validation is allowed only against a complete-valid baseline, with full validation as fallback.
- Canonical-first edits — the same legal operation gives the same canonical result with or without imported preservation state. Source projection follows.
- Unchanged live Project is borrowed as the candidate baseline and moved into the undo snapshot on publish, so success clones only the shell.
