# Feature Blueprint: Screenplay Editing

Requirements: [features/screenplay-editing.md](../../requirements/features/screenplay-editing.md)

## Composition
- [Document model](../components/document-model.md) — exact open element-type keys, ordered definitions, formatted-text runs and the shared run normalizer, SmartType values
- [Editing session](../components/editing-session.md) — every edit as one transaction; history, live selection, typing patch, SmartType learning and projections
- [Command contract](../components/command-contract.md) — typed activations for keyboard, menu, toolbar, and Elements paths
- [Desktop adapters](../components/desktop-adapters.md) — input ownership, modal routing, typed dispatch bridge
- [User settings](../components/user-settings.md) — global SmartType option defaults
- `crates/scriptcraft-model/src/smart_type.rs` — Project-owned lists, separators, per-category suppression, normalized identities
- `crates/scriptcraft-model/src/smart_type_components.rs` — shared component ranges: heading classification, completion component, location candidate
- `crates/scriptcraft-session/src/editing/smart_type.rs` — disposable projection, suggestions, exact-match check, runtime policy
- `crates/scriptcraft-session/src/editing/smart_type_ranking.rs` — dialogue-count ordering view
- `crates/scriptcraft-session/src/editing/smart_type_learning.rs` — learning, New, Delete, Alphabetize, Rebuild, catch-up
- `crates/scriptcraft-session/src/editing/smart_type_settings.rs` — guarded list/suppression publication
- `crates/scriptcraft-fdx/src/smart_type.rs` — import, packaged defaults, generation
- `crates/scriptcraft-fdx/src/smart_type_output.rs` — source-aware Save reconciliation
- `apps/scriptcraft/src/commands/smart_type.rs` — Lists/Options intents and draft submission
- `crates/scriptcraft-model/src/macros.rs` — `MacroSettings`, `MacroSlot`, bounds
- `crates/scriptcraft-fdx/src/macros.rs` — import, packaged defaults, retained projection, reconciliation, generation
- `crates/scriptcraft-session/src/editing/macros.rs` — `EditingSession::insert_macro`, `EditingSession::set_macro_settings`
- `apps/scriptcraft/src/chrome/shortcuts.rs::macro_slot_for_key_event` — fixed slot chords
- `apps/scriptcraft/src/widgets/macros.rs` — Macros window and draft; `apps/scriptcraft/src/commands/elements.rs` — open, close, submission
- `apps/scriptcraft/src/views/script/smart_type_popup.rs` — popup state, keys, explicit Tab, acceptance
- `apps/scriptcraft/src/widgets/smart_type_lists.rs` — detached Lists/Options window
- `apps/scriptcraft/src/views/script/invisibles.rs::paint_overlay` — Body/Title invisibles painter

## Flow

### Typing, element flow, type change
1. Keyboard or IME events become typed text, paragraph, or type commands; menus, toolbar, shortcuts, and Elements controls issue the same command (REQ-EDIT-002, REQ-EDIT-005, REQ-EDIT-006).
2. The session applies it as one transaction; widgets never mutate state.
3. Return and Tab resolve the current definition's exact-key Behavior target (REQ-EDIT-008, REQ-EDIT-009). Absent or unresolved targets are consumed no-ops; no Action, General, current-type, or static fallback.
4. Key guidance runs the same decision as execution (REQ-EDIT-010).
5. A different-key type change clears direct paragraph formatting and keeps text, runs, identity (REQ-EDIT-024).

### Run formatting
1. Font, Size, Color, and Highlight edit only the selected UTF-8 ranges in one transaction (REQ-EDIT-018).
2. At a collapsed caret they patch the transient typing state; the next insertion overlays it and caret movement clears it (REQ-EDIT-019).
3. Default, None, and Plain Text remove only their own attribute (REQ-EDIT-020).
4. Touched Body and Title Page paragraphs pass through the model run normalizer (REQ-EDIT-022).

### SmartType
1. Committed component input yields a candidate from the session projection; the popup filters and shows it (REQ-EDIT-025, REQ-EDIT-026).
2. Menu, modal, focus, and IME ownership precede popup keys (REQ-EDIT-031).
3. Accept re-checks membership, range, and freshness, then applies one typed edit (REQ-EDIT-027, REQ-EDIT-032).
4. Explicit gated Tab preparation precedes ordinary Tab and falls through when ineligible (REQ-EDIT-030).
5. Document → SmartType edits a detached draft; OK publishes one document transaction, then one global preference batch (REQ-EDIT-033, REQ-EDIT-034).

### Macros
1. The Script body key path matches the physical digit with the slot modifiers before any other binding, issues `Command::EditorMacroInsert`, and drops the Text event of the same keypress (REQ-EDIT-035).
2. The session applies the slot as one structural transaction built on split and Tab-owner insertion (REQ-EDIT-036).
3. Document → Macros edits a detached draft; OK issues `Command::DocumentMacrosSet` once (REQ-EDIT-037).

### Invisibles
The painter draws dots and pilcrows for Editor-purpose layouts on a surface whose flag is set, from canonical presentation positions (REQ-EDIT-017).

## Feature rules
- Widgets send typed commands only; canonical text, display transformation, and transient input state stay separate.
- Exact-label capabilities alone give Scene Heading, Character, Transition, Dialogue, and Parenthetical semantics; arbitrary and case-variant labels get none and `PaginateAs` is layout-only.
- Highlight is the run Background attribute: saved, part of run equivalence. Layout resolves it to `EffectiveTextStyle::background`; `presentation/span_paint.rs::paint_line_highlights` paints it per span before selection and glyphs. Excluded from PDF, print and text output.
- Project owns SmartType lists, separators, and suppression; Session owns learning and publication; desktop owns popup and draft.
- Popup, draft, ranking, and extraction state is transient and never saved content.
- Master-off dismisses the popup, cancels deadlines, and gates Session work before any scan; stored lists and suppression stay. Re-enable schedules one bounded catch-up; explicit Rebuild stays allowed.
- Sort-off skips ranking-only counts.
- FDX import reads only the first direct root-namespace SmartType container and its first supported category children. Duplicates and foreign lookalikes stay retained and inert.
- Missing SmartType values use packaged Screenplay defaults; explicitly empty stays empty; a malformed or over-bound category is unavailable, never defaulted. Apply Template does not touch SmartType.
- Save reconciles only explicit or learned changes on a detached candidate; it never scans Body or rebuilds lists.
- Project owns macro slots; slot identity is `<Macro>` document order and the `Shortcut` attribute is never interpreted.
- FDX import reads the first direct root-namespace `Macros` container and its first 20 `Macro` children. An absent container uses packaged Screenplay defaults; an existing container leaves missing slots empty. Extra entries stay retained and inert.
- Save changes only the `Element`, `Name`, `Text` and `Transition` attributes of the slot's `Macro`; `Alias`, `Shortcut` and all other content are untouched. A missing `Macro` or `Macros` node is created from the packaged Screenplay node.
- Macro element and transition keys are not validated against the registry; an unresolved key rejects the insertion. Apply Template and element renames do not touch macros.
- Body and Title invisibles flags are independent FDX view state, not Project or history state; toggling changes no layout, revision, or dirty state.
- Invisibles are paint-only: no effect on layout, selection, IME, clipboard, or Print-purpose layouts. [Exports and print](exports-and-print.md) owns output exclusion.
- A focused hand-built editor (Script view, Title Page, Beat Board card text, script-note text) publishes its caret rectangle as the platform IME area every frame through `PlatformOutput::ime`; without it the platform input method is switched off for that window. A focused egui text field takes precedence.

## Decisions
- Return/Tab and guidance share one pure decision — guidance cannot promise what execution refuses.
- Highlight paints its exact color with no contrast adjustment — text color stays the writer's choice.
- Lists changes commit as one document transaction before global options — a rejected document change leaves options unapplied.
