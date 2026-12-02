# Feature Blueprint: Native Document Lifecycle

Requirements: [features/native-document-lifecycle.md](../../requirements/features/native-document-lifecycle.md)

## Composition
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — bounded read/write, FDX parsing, preservation, transactional publication, rebase.
- [Editing session](../components/editing-session.md) — replacement session, detached save candidates, dirty/history, derived refresh, Apply Template edit.
- [Desktop adapters](../components/desktop-adapters.md) — picker/modal presentation, native operation coordinator, host APIs.
- [Document model](../components/document-model.md) — canonical Project and retained source state.
- [User settings](../components/user-settings.md) — saved default template.
- `crates/scriptcraft-fdx/src/builtin_templates.rs::builtin_templates` — ordered compile-time catalog (screenplay, stageplay, dramatists-guild-musical); `instantiate_builtin_template` loads through the common reader.
- `crates/scriptcraft-fdx/src/apply_template.rs::extract_element_template_settings` and `crates/scriptcraft-session/src/editing/apply_template.rs::apply_builtin_template` — Apply Template extraction and edit.
- `apps/scriptcraft/src/documents/open.rs` — staged open, disposition, activation, initial document slot.
- `apps/scriptcraft/src/documents/replacement_transport.rs` — acknowledged child spawn and terminal events.
- `apps/scriptcraft/src/documents/replacement.rs` — template child launch for New from Template.
- `apps/scriptcraft/src/documents/native_operations.rs` — resumes Open/Save As panel completions on a later update.
- `apps/scriptcraft/src/documents/lifecycle.rs` — root-close coordinator, lifecycle Save outcome.
- `apps/scriptcraft/src/app/startup.rs::parse_startup_args` — Windows positional path, handoff and startup options.
- `apps/scriptcraft/src/platform/macos/macos_open_documents.rs` — Open Documents Apple-event target.
- `apps/scriptcraft/src/platform/macos/macos_document_open.rs` — bounded inbox and initial-slot allocation.
- `apps/scriptcraft/src/platform/macos/macos_lifecycle.rs` — native Quit handler.
- `crates/scriptcraft-session/src/storage/save.rs::save_session_with_view_state` — detached candidate, reread compare, publication, rebase.

## Flow

### Staged open and replacement
- Picker and direct-path Open stage the path in the parent (REQ-DOC-001, REQ-DOC-006).
- Parent runs the dirty gate first: clean proceeds; Cancel stops; Save proceeds only on a clean successful save; Don't Save is transient authorization, no revert (REQ-DOC-006).
- Parent spawns one child with a handoff identity and keeps a pending record; the child reads the bounded source and stages validation/import independently.
- Explicit non-version-6 input holds the child at Continue/Cancel; Cancel or any failure is a non-Opened terminal outcome (REQ-DOC-002, REQ-DOC-003).
- Child emits Opened only after the replacement session is installed; parent accepts only the matching identity, then reuses the one-shot root-Close path.
- Failure, Cancel, channel error, child exit, poll error and timeout clear the parent lock and keep its session and title; late acknowledgements never close it (REQ-DOC-007).
- Only the parent shows the failure dialog for acknowledged replacement; cold-start and independent-child failures show in the child (REQ-DOC-008).
- Picker and migration UI never parse FDX or touch the active document.

### macOS panels
- Open and Save As present as asynchronous owner-window sheets from the shared native-operation coordinator; no owner window means a bounded failure, never a synchronous fallback.
- The callback hands only a scoped identity and primitive response to a completion slot; the next ordinary update validates an accepted Open selection and enters the staged pipeline. Cancel reads and mutates nothing.
- Save As picker presentation is `Pending`; only the typed transactional publication result is `Saved`. Repeated native close requests are cancelled meanwhile.
- Lifecycle Save arms root Close only on `Saved` with a clean session; direct File Save/Save As never arms it (REQ-DOC-046).

### New, New from Template, FDXT
- Startup without a path and File → New instantiate the saved default template, Screenplay when unset or unknown, in an independent instance (REQ-DOC-015, REQ-DOC-019).
- New from Template launches one independent child through the common loader with the chosen template's body, title and settings; the parent is untouched; launch failure keeps the selector (REQ-DOC-016, REQ-DOC-018).
- Template-backed documents are clean, have no native path or storage baseline, and route Save to Save As (REQ-DOC-017, REQ-DOC-025).
- Fresh title is `Untitled ` plus the catalog display name, or the FDXT source file stem for external templates.
- FDXT is detected only by ASCII case-insensitive `.fdxt` extension, computed once at staged-open entry and kept across Continue/Cancel (REQ-DOC-005).
- Every ingress (picker, startup path, replacement, macOS, Windows) shares that disposition. `Template=Yes` is never inferred and other extensions never restrict content-detected open.
- Fresh-unsaved activation drops the read baseline and leaves path and baseline absent; the source is never a Save target.
- Ordinary FDX output strips only direct-root unqualified `Template` attributes from the detached writer output (REQ-DOC-031).

### Apply Template
- The Elements inspector selector offers Apply and New modes over the one catalog; no second loader or semantic authority (REQ-DOC-020, REQ-DOC-024).
- Apply uses only normalized target definitions and settings: exact keys survive; unmatched managed Body and typed title keys map to Action; type-less title Content and opaque lookalikes stay (REQ-DOC-021).
- Text, runs, identities, order, formatting, attachments, opaque source, inactive dual membership, PageLayout and unrelated settings are unchanged (REQ-DOC-020, REQ-DOC-023).
- Apply is one undoable edit; it opens no picker, replaces no session, saves nothing and leaves path and storage baseline alone (REQ-DOC-022).

### OS ingress
- macOS: one retained main-thread Open Documents target accepts a bare descriptor or a single-item list, resolves it through `fileURLValue`, and accepts only a local valid UTF-8 `DocumentPath` (REQ-DOC-010).
- Events enter a bounded 16-event FIFO that requests repaint; the callback reads no content, spawns nothing and touches no session.
- The target registers before eframe startup and re-registers on `NSApplicationWillFinishLaunchingNotification`; the winit delegate is kept and no `NSDocumentController` is installed.
- The initial slot is finalized at the first root update: absent a startup document, the first valid queued request takes it; later requests each launch an independent child in order (REQ-DOC-009).
- Windows: the argv vector is parsed without rejoining a command string; exactly one positional path is an independent source, exclusive with the handoff option. Violations are rejected before GUI construction with path-free feedback (REQ-DOC-012, REQ-DOC-013).
- OS and shell opens never run the dirty gate or replacement transport and never prompt, save, revert, close, or change a receiver's document, path, baseline, title, selection or dirty state (REQ-DOC-011).
- Intake or spawn failure shows in the receiver; read, import and activation failure show in the opened process, which stays independent. Migration Cancel leaves it untitled (REQ-DOC-011, REQ-DOC-013).
- Content reads share the same bounded path as in-app Open; associations never validate content (REQ-DOC-014).

### Detached save
- Save and Save As resolve a destination in the desktop adapter and enter storage with the session's source baseline (REQ-DOC-025, REQ-DOC-026).
- Session preparation refreshes supported derived scene and cast data on a detached candidate (REQ-DOC-029).
- Preservation reconciliation and the version 6 codec serialize the candidate, then independently reread and compare it (REQ-DOC-028, REQ-DOC-033).
- Storage checks destination safety and conflicts, publishes atomically, and a receipt rebases the session baseline and clean project to the published candidate.
- Any failed stage reports a bounded failure and leaves destination, path, baseline, selection and live state unchanged (REQ-DOC-027).
- View state (Body display mode, invisibles, window geometry) is passed through the session API as save context and reconciled on the candidate only (REQ-DOC-036, REQ-DOC-037).

### Close and Quit
- The root update passes `EditingSession::dirty()` to the root-close coordinator; clean requests close directly (REQ-DOC-044).
- A dirty unauthorized request is cancelled before the synchronous native prompt runs; macOS Cmd-Q and Dock Quit enter through the same path.
- The prompt returns Save, Don't Save or Cancel and performs no session, save or filesystem work; an unavailable prompt or unknown choice is Cancel (REQ-DOC-044, REQ-DOC-045).
- Confirmed choices reissue root Close; authorization is consumed at the next root update and expires if no close request arrives (REQ-DOC-047).

## Feature rules
- Staged open and detached save are separate transactions; neither publishes partial work.
- Parent session, path, baseline and title stay unchanged until the replacement acknowledges Opened.
- A successful automatic derived correction advances the clean baseline only if the session was clean immediately before it; unchanged, failed and deferred refreshes never rebaseline (REQ-DOC-043).
- Session clean baseline and FDX storage conflict baseline are separate; automatic correction leaves the conflict baseline alone.
- A safe-stop for unsupported derived data is not a save failure; validation, reread, conflict and publication failures remain failures (REQ-DOC-042).

## Decisions
- Open-as-new keys on filename extension only, never on `Template=Yes` content.
- Closed catalog IDs do not close the editable element-type vocabulary.
- OS opens spawn independent processes with no broker or forwarding, so receivers' documents stay untouched.
