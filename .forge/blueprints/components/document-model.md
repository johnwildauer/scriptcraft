# Component Blueprint: Document Model

## Responsibility
- `scriptcraft-model` owns the canonical `Project` value: ordered Body, separate Title Page, ordered element definitions, page layout, identities, dual-dialogue groups, and retained source-preservation state.
- Consumed by FDX, session, layout, export, commands, and the desktop app. It depends on no other ScriptCraft crate; edges are in [technical context](../technical-context.md).

## Code
- `crates/scriptcraft-model/src/project.rs` — `Project`, `Project::element_semantics`, `Project::resolve_paragraph_behavior_target`, `Project::session_layout_inputs`
- `crates/scriptcraft-model/src/element.rs`, `title_page.rs` — Body elements and Title Page paragraphs holding exact `ElementTypeKey` (title key optional)
- `crates/scriptcraft-model/src/element_type.rs`, `element_definition.rs`, `element_definitions.rs` — `ElementTypeKey`, complete definitions, `SemanticCapabilities`, `DocumentElementDefinitions`, `ElementSemantics`, `ParagraphBehaviorKey`, `BehaviorTargetResolution`
- `crates/scriptcraft-model/src/formatting.rs`, `formatted_text/` — `TextRun`, `ParagraphLeading`, `ParagraphSpacing`, run normalization (`formatted_text/normalize.rs::normalize_runs`)
- `crates/scriptcraft-model/src/layout_inputs.rs` — `DocumentPageLayout`, `DocumentLeading`, `PageLayoutInputs`
- `crates/scriptcraft-model/src/typography.rs` — transient resolved-font values, `EffectiveTextStyle`, `LeadingResolverKind`
- `crates/scriptcraft-model/src/position.rs`, `identity.rs`, `paragraph_id.rs` — `Position`, `Selection` (`Selection::ordered`), model/source identities
- `crates/scriptcraft-model/src/dual_dialogue.rs`, `scene_metadata.rs`, `cast_list.rs` — dual groups, scene and cast derivations
- `crates/scriptcraft-model/src/validation.rs` — project, definition-order, typed-reference, layout-input validation
- `crates/scriptcraft-model/src/preservation/` — `PreservationState`, retained source values, validation, model-side reconciliation
- Feature projections hosted here (rules in the feature blueprints): `beat_board.rs`, `story_map.rs`, `dialogue_alts.rs`, `script_notes.rs`, `smart_type.rs`, `smart_type_components.rs`, `spelling.rs`, `dialogue_continuation.rs`, `macros.rs`, `speech_relationship.rs`, `body_offsets.rs`, `cue_heading_parser.rs`

## Contracts
- **Invariants:** Body text is exact UTF-8; when runs exist their concatenation equals the text.
- **Invariants:** Element type keys are exact, case-sensitive, never trimmed, normalized, or mapped to a fallback; see REQ-EDIT-002.
- **Invariants:** `DocumentElementDefinitions` is ordered with unique exact keys. Order and every definition value participate in equality, dirty, snapshots, undo/redo, validation, and save comparison.
- **Invariants:** `SemanticCapabilities` derive only from the exact labels Scene Heading, Character, Dialogue, Parenthetical, Transition, Cast List; see REQ-EDIT-003. `PaginateAs` never grants structure.
- **Invariants:** Behavior ReturnKey/TabKey targets resolve only by exact lookup in the registry. Absent and unresolved targets stay distinguishable and get no fallback.
- **Invariants:** Typed paragraph keys must resolve in the registry; type-less Title Page paragraphs are exempt.
- **Invariants:** Only TitlePage Content paragraphs are semantic titles. Direct TitlePage/Paragraph nodes, Header/Footer, wrappers, and other title structures stay opaque and preserved.
- **Invariants:** Position offsets are UTF-8 byte boundaries; helpers reject non-boundaries. Stable model IDs are distinct from imported source provenance and foreign IDs.
- **Invariants:** Dual groups store ordered member IDs plus wrapper provenance. Sides are derived only when exactly two Character-cue members each have Dialogue/Parenthetical followers. An inactive group stays valid and lays out sequentially; see [dual dialogue](../features/dual-dialogue.md).
- **Invariants:** A split keeps the exact key. Join requires exact key equality. Generic Type changes and definition remapping alter Type only; an explicit Body Type change clears direct paragraph formatting (REQ-EDIT-024).
- **Invariants:** Direct paragraph overrides use bounded `ParagraphLeading` (Very Tight, Regular, Tight, Loose) and `ParagraphSpacing`; absence inherits the definition. The first field edit starts from the full definition baseline (REQ-EDIT-023, REQ-LAYOUT-017).
- **Invariants:** `TextRun` keeps ordered raw name/value attributes. Normalization drops empty runs, preserves text, is idempotent, and merges adjacent runs by Style set, semantic Size, and retained other attributes (REQ-EDIT-022, REQ-LAYOUT-018).
- **Invariants:** Definition `spacing` is `ParagraphSpacing`. `element_definition::is_default_definition_color` and `is_default_definition_background` name the spellings that mean Default; a definition never stores them.
- **Invariants:** Color and Background are independent durable run attributes. Background blocks merges; it resolves to `EffectiveTextStyle::background` for paint and never affects measurement.
- **Invariants:** `Project` owns a validated `DocumentPageLayout`. Page layout participates in equality, dirty, and history. `Project::session_layout_inputs` is the only derivation consumed by session/layout.
- **Invariants:** Preservation is part of `Project` value and equality; ephemeral preservation indexes are excluded. Body owners are shared immutable values with copy-on-write mutation.
- **Invariants:** The definition registry is the sole authority for definition values. Each source-backed definition has at most one winning anchor; duplicate settings nodes stay retained but inert. See [FDX preservation and storage](fdx-preservation-and-storage.md).
- **Invariants:** Resolved faces, metrics, effective color, and `EffectiveTextStyle` are transient layout inputs. They are never Project, FDX, dirty, history, or preservation data; `typography.rs` holds no font bytes or host paths.
- **Interfaces:** `Project::element_semantics` returns a borrowed view of the definition and capabilities for a key. `Project::resolve_paragraph_behavior_target` distinguishes unknown definition, absent target, unresolved key, and resolved key.
- **Interfaces:** Common FDX reader assembles the complete registry and the model exposes an empty import projection plus validated whole-registry replacement. It has no application new-document constructor and no template catalog, selection, or fallback policy.
- **Interfaces:** Definition remapping and Type-projection primitives are detached-candidate operations. Session publishes them as one history entry; see [editing session](editing-session.md).
- **Interfaces:** Command `element_type` values are exact open keys resolved against the current registry; see [command contract](command-contract.md).
- **Must not:** Take dependencies on other ScriptCraft crates, XML parsing/writing, filesystem access, editing history, pagination caches, PDF/text emission, command wire types, `egui`, native dialogs, or desktop state.
- **Must not:** Store selection, history, dirty/revision tokens, layout caches, zoom, mode, native handles, or invisibles state as Project content.
- **Must not:** Offer a Role enum, static formatting table, or JSON codec; native FDX is the durable format.

## Decisions
- **Retained preservation state lives in the model.** It joins canonical semantics in equality, snapshots, undo/redo, and save rebase, and lets FDX depend on the model without a cycle. FDX interprets and emits; it does not own the state.
- **Native storage lives in session.** It composes with session transactions and keeps filesystem and codec ownership out of the model.
