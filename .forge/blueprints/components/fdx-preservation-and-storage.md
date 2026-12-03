# Component Blueprint: FDX Preservation and Storage

## Responsibility
- Maps bounded FDX input into the canonical model and emits native FDX Version 6 from it, preserving unknown source.
- The model's Project owns retained source trees, identities and preservation state; session storage owns file access and the transactional save.
- Native FDX is the durable semantic format. Byte-identical XML and universal Final Draft compatibility are not goals.
- Consumers: [Editing Session](editing-session.md), [Document Model](document-model.md), desktop open/save/template flows.

## Code
- `crates/scriptcraft-fdx/src/reader.rs` — bounded XML ingress; `read_v6` is the single full-document reader (also used by built-in template instantiation).
- `crates/scriptcraft-fdx/src/version.rs` — import outcome (`import_fdx`), version preflight, older-version preparation.
- `crates/scriptcraft-fdx/src/writer.rs` — serialization: `write_v6_for_transactional_save`; source-backed and preservation-free paths.
- `crates/scriptcraft-fdx/src/reconcile.rs` — projects the Project into cloned retained nodes; `crates/scriptcraft-fdx/src/new_document.rs`, `crates/scriptcraft-fdx/src/content.rs`, `crates/scriptcraft-fdx/src/title_page.rs` generate nodes.
- `crates/scriptcraft-fdx/src/verification.rs` — semantic, identity, budget and normalized-source reread comparison (cite by symbol only; large).
- `crates/scriptcraft-fdx/src/identity.rs`, `crates/scriptcraft-fdx/src/tree.rs` — identity-name/raw attribute mapping; raw/retained node conversion and shared element-name and unique-attribute helpers.
- `crates/scriptcraft-fdx/src/element_settings_import.rs`, `crates/scriptcraft-fdx/src/element_settings.rs`, `crates/scriptcraft-fdx/src/element_settings_serialization.rs` — import drafts and registry completion; winning anchors and replacement; shared serialization.
- `crates/scriptcraft-fdx/src/settings.rs`, `crates/scriptcraft-fdx/src/lineage.rs`, `crates/scriptcraft-fdx/src/window_state.rs`, `crates/scriptcraft-fdx/src/text_state.rs`, `crates/scriptcraft-fdx/src/split_state.rs` — PageLayout, DocumentRef/XRef lineage, root view-state projections.
- `crates/scriptcraft-fdx/src/builtin_templates.rs`, `crates/scriptcraft-fdx/src/builtin_screenplay.rs`, `crates/scriptcraft-fdx/src/apply_template.rs` — built-in catalog, `instantiate_builtin_template`, Preview description, required-base definitions, `extract_element_template_settings`.
- `crates/scriptcraft-fdx/src/document.rs`, `crates/scriptcraft-fdx/src/context.rs`, `crates/scriptcraft-fdx/src/diagnostics.rs` — `FdxDocument`, `SaveContext`, error and Save diagnostic types.
- Feature projections hosted here (rules in the feature blueprints): `crates/scriptcraft-fdx/src/beat_board*.rs`, `crates/scriptcraft-fdx/src/story_map*.rs`, `crates/scriptcraft-fdx/src/script_notes*.rs`, `crates/scriptcraft-fdx/src/dialogue_alts*.rs`, `crates/scriptcraft-fdx/src/smart_type*.rs`, `crates/scriptcraft-fdx/src/ignored_words.rs`, `crates/scriptcraft-fdx/src/dialogue_continuation_output.rs`, `crates/scriptcraft-fdx/src/mores_and_continueds.rs`, `crates/scriptcraft-fdx/src/macros.rs`.
- `crates/scriptcraft-model/src/project.rs`, `crates/scriptcraft-model/src/preservation/tree.rs`, `crates/scriptcraft-model/src/preservation/identity.rs`, `crates/scriptcraft-model/src/preservation/reconciliation.rs` — retained state, identities, managed-source projection (FDX interprets and emits; it does not own them).
- `crates/scriptcraft-session/src/storage/` — `filesystem.rs`, `publication.rs`, `save.rs`, `target.rs`.
- Entry points: `read_v6`, `write_v6_for_transactional_save`, `FdxDocument`, `SaveContext`, `save_session_with_view_state`, `PreparedFdx`, `FdxSaveTarget`, `FdxBaseline`.

## Contracts
- **Invariants — source:** the ordered retained tree is authoritative for unknown data; safe unknown nodes, attributes and namespaces are retained as generic opaque source with no typed meaning, including descendants named Paragraph, Text, DualDialogue or Image.
- Only recognized same-namespace Text character data supplies canonical runs; opaque payload never enters text, layout or exports.
- Malformed, hostile, over-bound, invalid root/version/Content, ambiguous managed identity and missing required references are bounded errors; unsupported-but-unambiguous shapes stay opaque.
- Direct root `Preview` children are dropped by the reader's retained projection; original bytes stay in the source snapshot.
- Body paragraphs with one unique bounded nonempty `Type` are managed with that exact open key; only `TitlePage/Content` paragraphs are managed titles. Other title structures stay opaque.
- **Invariants — identity:** typed definitions and references come only from managed or explicitly supported contexts; ID-like values under opaque ancestry stay verbatim and reserved for collision-safe allocation.
- Existing source IDs survive on surviving owners; new IDs use bounded collision-checked allocation. Split keeps the left ID, join/delete drops consumed owners, undo/redo restores snapshots.
- Paragraph identities are unique per document in the registry; a Beat paragraph never co-owns one.
- Raw references may orphan on explicit owner deletion; required board references stay strict. Session-local IDs, anchors and revisions are never serialized or used as equality evidence.
- **Invariants — settings:** the Project's ordered element-definition registry is the only mutable settings authority; the retained tree is a projection through one winning anchor per exact label. Later duplicates stay retained and inert.
- The reader completes the registry: winning source definitions, then first-use managed types, then missing required bases. Out-of-bound keys fail rather than truncate. Import duplicate diagnostics are bounded and carry only ordinals.
- Whole direct-root `ElementSettings` replacement preserves other root children and order; removing a definition removes its exact-label family only.
- Definition strikeout round-trips as the `Strikeout` token of the FontSpec `Style` attribute.
- Definition highlight round-trips as the FontSpec `Background` attribute, All Lowercase as the `AllLowercase` `Style` token, and Spacing as 1, 1.5 or 2.
- FontSpec `Color` of exact 12-digit black and `Background` of exact 12-digit white import as absent and are removed from the retained winner. Color and Background are never inherited from General.
- **Invariants — save:** Save and Save As operate on a detached candidate. Source is cloned and reconciled, serialized, then reread. The reread is compared semantically (definitions, Body/Title, dual groups, macros), by identity set, and by normalized source tree.
- Normalization removes only session-local ownership/anchor keys and serializer-invisible empty text; comparison failures return no bytes and leave the Project and original bytes unchanged.
- Native output is Version 6 and marker-free: the writer projection sets root `Version` to 6 and drops the direct unqualified `Template` attribute without touching original bytes.
- Lineage: Save updates the root DocumentRef DateTime, creates its ID if absent, and appends an XRef (Save As always; Save only if none exists).
- **Invariants — view state:** `InvisiblesState`, `InvisiblesColor`, WindowState, root/Title TextState and `ScriptPanelDisplayMode` live in `FdxDocument` and `SaveContext`, never in Project, session, history, dirty state or the clean baseline. Missing or ambiguous inputs default without rejecting Open.
- Transactional save projects current view state onto the detached candidate; direct serialization leaves existing source-backed view state unchanged.
- PageLayout: Project owns effective geometry and leading; malformed fields use defaults, ambiguous duplicates yield standard geometry, and existing PageLayout nodes are never normalized.
- Save rebase maps selections and members by stable ID, then unique foreign ID, then unique exact content; ambiguity blocks publication. Success installs the reread Project and clean baseline and keeps history.
- **Invariants — storage:** reads are bounded, no-follow, and refuse non-regular or symlink paths. Save As to an absent path is create-only; replacing an existing path needs explicit consent.
- Replacement captures a bounded byte baseline and permissions, rechecks them before same-directory atomic replace, and falls back to create-only if the target vanished. Temp bytes are flushed and synced first; a racing creator is never overwritten.
- Any preparation, codec, reread, conflict or publication failure leaves the prior valid file and the live session, path, baseline, selection and dirty state unchanged.
- **Interfaces:** `scriptcraft-session` depends on `scriptcraft-fdx` only for native-storage composition; pure editing stays FDX-independent.
- Built-in templates: three compile-time FDXT entries (`screenplay` default, `stageplay`, `dramatists-guild-musical`) loaded through `read_v6` into a fresh source-backed `FdxDocument`; the Preview description accessor reads bounded metadata without the full reader.
- Apply Template extracts definitions plus retained winning settings only; target content, PageLayout, view state and identities never transfer. The session candidate owns publication; lifecycle in [Native Document Lifecycle](../features/native-document-lifecycle.md).
- `whitespace::format_unformatted_insertions` indents any generated child of an element-only container by depth; existing whitespace and text content are never changed.
- Generated inch values carry at least two decimals.
- Save diagnostics are append-only integer codes with value-free categories; stable names and numbering live in `crates/scriptcraft-fdx/src/diagnostics.rs`.
- **Must not:** expose screenplay text, XML values, IDs, image data or paths in diagnostics; hold view state in the Project; own editing/history ([Editing Session](editing-session.md)) or layout ([Layout and Pagination](layout-and-pagination.md)); define a second catalog or full-document parser.

## Decisions
- Preserve the source tree beside narrowly managed projections — unsupported data stays opaque rather than guessed or discarded.
- Detached preparation, reread comparison, conflict detection, atomic publication and session rebase are separate gates — any failure leaves the destination and live session untouched.
- View state is disposable and codec/save-scoped — it must not make documents dirty or alter semantic equality.
