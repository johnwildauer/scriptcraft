# Component Blueprint: Command Contract

## Responsibility
Stable typed activation vocabulary shared by desktop and headless callers. Gives actions stable IDs and owned typed payloads, and separates session-semantic operations from host effects that need an app adapter.
Consumers: desktop dispatcher, menus/toolbar/shortcuts, any future non-UI caller.

## Code
- `crates/scriptcraft-commands/src/command.rs` — `CommandId`, `Command`, `HostEffectDescription`
- `crates/scriptcraft-commands/src/values.rs` — domain values (paths, surfaces, selections, formatting patches, template ids)
- `crates/scriptcraft-commands/src/conversions.rs` — typed conversions and errors
- `crates/scriptcraft-commands/src/wire.rs` — `CommandEnvelope`, `CommandOrigin`, `COMMAND_WIRE_VERSION`, `EnvelopeError`
- `crates/scriptcraft-commands/src/catalog.rs` — descriptors, `descriptor_for`, `validate_descriptor_catalog`; the authoritative list of stable IDs
- `crates/scriptcraft-commands/src/executor.rs` — `execute_editor_command`, `CommandOutcome`
- `apps/scriptcraft/src/commands/dispatch.rs` — desktop dispatcher

## Contracts
- **Invariants:**
  - Dotted IDs are explicit wire names, independent of Rust variant spelling. IDs are never renumbered, reused, or reshaped; new commands append.
  - Payload meanings and defaults of existing commands never change; additive commands leave the envelope version unchanged and unknown IDs are rejected by older peers.
  - Descriptors recheck availability at execution. Unknown IDs, invalid parameters, stale selection, unavailable and modal-blocked commands fail or no-op without semantic mutation.
  - Disabled placeholders have no ID, descriptor, or dispatch.
  - Payloads carry no GUI/native handles, pointer coordinates, or rectangles. Commands, origins, and view state are not screenplay persistence.
  - Text is owned UTF-8; paths are validated `DocumentPath`; selections and positions are checked UTF-8 byte offsets on the named surface; element types are exact open strings (never trimmed, case-folded, or given a fallback).
  - Editor payloads that declare a surface default to Body; explicit surfaces are authoritative.
- **Interfaces:**
  - `CommandEnvelope` carries `version`, `origin`, `command`; serde keys `id` and `params`. Unknown IDs, fields, and unsupported versions are rejected before execution.
  - Current wire version is `COMMAND_WIRE_VERSION` (2), independent of FDX. Version 1 is accepted only for `editor.element.change` with its legacy `role` field mapped from 17 fixed spellings to exact labels; version 2 accepts only `element_type`. Mixed, missing, duplicate, or version-inappropriate forms fail.
  - `CommandOrigin` (menu, toolbar, shortcut, keyboard, pointer, IME, native OS, etc.) is routing/diagnostic metadata and never changes semantics.
  - `CommandOutcome` distinguishes `Changed`, `NoOp`, `Unavailable`, `Rejected`, and failure with the original error.
  - Envelope validation and direct execution each require `editor.element.change` targets to be exact members of the current project registry; rejection details omit the supplied key and document content.
  - The executor decides `Changed` vs `NoOp` only by comparing the session's mutation token before and after; it never clones or value-compares session state or infers from revision/dirty.
  - Host-only and presentation-only commands (status, quit, Script View mode, pickers, print, focus/window/viewport effects, timer) are rejected or unsupported by the headless executor and stay adapter-owned.
  - Built-in template Apply maps the closed `BuiltinTemplateValue` to its catalog ID and calls `EditingSession::apply_builtin_template` once, with no second candidate. See [editing-session](editing-session.md).
  - `PdfExportOptions` is a typed `deny_unknown_fields` value; `include_title_page` defaults to `true`.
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
- Enter/Tab decisions and guidance belong to the session/model projection, not descriptors or adapters.
