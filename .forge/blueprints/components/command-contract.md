# Component Blueprint: Command Contract

## Responsibility
Typed activation vocabulary shared by desktop and headless callers. Gives actions typed IDs and owned typed payloads, and separates session-semantic operations from host effects that need an app adapter.
Consumers: desktop dispatcher, menus/toolbar/shortcuts, any future non-UI caller.

## Code
- `crates/scriptcraft-commands/src/command.rs` — `CommandId`, `Command`, `CommandOrigin`
- `crates/scriptcraft-commands/src/values.rs` — domain values (paths, surfaces, selections, formatting patches, template ids)
- `crates/scriptcraft-commands/src/conversions.rs` — typed conversions and errors
- `crates/scriptcraft-commands/src/executor.rs` — `execute_editor_command`, `CommandOutcome`
- `apps/scriptcraft/src/commands/dispatch.rs` — desktop dispatcher

## Contracts
- **Invariants:**
  - `CommandId` is a closed Rust enum with one variant per `Command` variant; commands have no string or serialized form.
  - The dispatcher rechecks availability at execution. Invalid parameters, stale selection, unavailable and modal-blocked commands fail or no-op without semantic mutation.
  - Disabled placeholders have no ID or dispatch.
  - Payloads carry no GUI/native handles, pointer coordinates, or rectangles. Commands, origins, and view state are not screenplay persistence.
  - Text is owned UTF-8; paths are validated `DocumentPath`; selections and positions are checked UTF-8 byte offsets on the named surface; element types are exact open strings (never trimmed, case-folded, or given a fallback).
  - Editor payloads that declare a surface default to Body; explicit surfaces are authoritative.
- **Interfaces:**
  - `CommandOrigin` (menu, toolbar, shortcut, keyboard, pointer, IME, native OS, etc.) is routing/diagnostic metadata and never changes semantics.
  - `CommandOutcome` distinguishes `Changed`, `NoOp`, `Unavailable`, `Rejected`, and failure with the original error.
  - Execution requires `editor.element.change` targets to be exact members of the current project registry; rejection details omit the supplied key and document content.
  - The executor decides `Changed` vs `NoOp` only by comparing the session's mutation token before and after; it never clones or value-compares session state or infers from revision/dirty.
  - Host-only and presentation-only commands (status, quit, Script View mode, pickers, print, focus/window/viewport effects, timer, command palette, preferences, navigator, Macros window open/close) are rejected or unsupported by the headless executor and stay adapter-owned.
  - Built-in template Apply maps the closed `BuiltinTemplateValue` to its catalog ID and calls `EditingSession::apply_builtin_template` once, with no second candidate. See [editing-session](editing-session.md).
  - Element definition edits, including added, renamed and deleted definitions, are one `Command::FormatElementsSet` carrying the expected and updated registries and type remappings as `ElementDefinitionsSetValue`; the executor calls `EditingSession::set_element_definitions` once.
  - Macro insertion is `Command::EditorMacroInsert` carrying a bounded `MacroSlotValue`; the executor rejects a slot whose element or transition key is not in the registry. Macro settings edits are one `Command::DocumentMacrosSet` carrying the expected and updated `MacroSettings` as `MacroSettingsSetValue`; the executor calls `EditingSession::set_macro_settings` once.
  - `InlineFontValue::Family` holds a process-lifetime family name, bounded by `InlineFontValue::family`.
  - `PdfExportOptions` is a typed value; `include_title_page` defaults to `true`.
- **Must not:**
  - Depend on the desktop app, native storage, dialogs, layout, or rendering. It depends on [document-model](document-model.md), [editing-session](editing-session.md), and FDX only for the closed built-in template ID conversion.
  - Carry raw XML, attribute names, or free-form values for model-owned settings; additions are typed commands.
  - Own feature-specific command semantics; owning feature blueprints describe those.

## Decisions
- Vocabulary is UI-independent and typed, with a headless executor and one desktop dispatcher for all activation — so UI, shortcuts, and non-UI callers share one path.
- Desktop dispatcher rechecks current availability and registry membership at dispatch; semantic commands then go through the headless executor, host effects stay in the adapter. See [desktop-adapters](desktop-adapters.md).
- `EffectDispatched` asserts routing only, not dialog/file/print/window success. Pickers dispatch a distinct direct-path command after input; cancellation dispatches none.
- Cut deletes only after a successful clipboard write; Paste inserts only after a successful nonempty read.
- Menu, native menu, and owned accelerators enqueue through one FIFO; text, IME, deletion, navigation, and pointer commits stay synchronous in source event order.
- Enter/Tab decisions and guidance belong to the session/model projection, not adapters.
- There is no serialization boundary. The versioned envelope, descriptor catalog and dotted IDs were removed as unused; add them back together with the first real non-UI caller.
