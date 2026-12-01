# Requirements: Native Document Lifecycle

## Purpose
Native FDX is the durable screenplay project. Opening, creating from templates, saving, replacing and closing preserve authored content and protect the last valid file on disk.

## Requirements

### Opening documents
- **REQ-DOC-001:** The writer can open an FDX project or FDXT template from the Open picker. Opening never modifies the source file.
- **REQ-DOC-002:** The system warns with Continue/Cancel before importing any explicit FDX version other than 6 and promises no conversion fidelity. Older versions import supported title and content; unfamiliar element types stay as exact editable types.
- **REQ-DOC-003:** The system rejects missing, malformed or duplicate version information and unrepresentable content with an incompatibility notice. The active document and source stay unchanged; no partial salvage.
- **REQ-DOC-004:** The system bounds untrusted input and never follows external entities, network references or local image paths. Diagnostics never reveal screenplay text, image data or unnecessary paths.
- **REQ-DOC-005:** An FDXT template is recognized by its filename extension, case-insensitively, and opens as fresh unsaved content titled from the file name. The disposition survives Continue/Cancel. The template file is never a Save target.
- **REQ-DOC-006:** Open replaces the current instance only after the new document is fully active. A dirty document first offers Save / Don't Save / Cancel; Don't Save writes and reverts nothing.
- **REQ-DOC-007:** Any failure, migration Cancel, closed channel, child exit or timeout during replacement resumes the original document and title unchanged. Late success signals cannot close it.
- **REQ-DOC-008:** The parent is the only owner of the failure dialog for an acknowledged replacement Open. Cold-start and independent-child failures are reported by the child.

### OS open requests
- **REQ-DOC-009:** On macOS, the first valid Finder/Dock open on a cold start takes the new process's initial document slot unless a startup document is given. Every later request opens in its own independent process.
- **REQ-DOC-010:** The system accepts a macOS open event only if it names exactly one local file with a valid path. A multi-file event is rejected in full, events are handled in arrival order, and queue-overflow errors never expose paths.
- **REQ-DOC-011:** An OS open never touches the receiving document: no prompt, save, replacement, close, or change to content, path, title, selection or dirty state. Intake or spawn failure is reported in the receiver; a content failure belongs to the opened process. A failed cold open leaves the initial instance untitled.
- **REQ-DOC-012:** On Windows, a shell-launched process takes exactly one positional document path, preserving spaces and Unicode. Multiple paths, a second path source or the replacement handoff are rejected before any window appears, with path-free feedback.
- **REQ-DOC-013:** A Windows shell-launched process owns its document independently and never contacts or affects another instance. Migration Continue/Cancel stays in that process; Cancel or failure leaves it untitled with path-free feedback.
- **REQ-DOC-014:** Extension and file-association metadata never validate content; OS and shell opens follow the same bounded read, version decision and import as in-app Open. A dropped single file counts as one positional launch.

### New documents and templates
- **REQ-DOC-015:** File → New starts an independent instance from the saved default template, Screenplay when unset or unknown. The originating document, clean or dirty, is untouched.
- **REQ-DOC-016:** File → New from Template shows the built-in catalog with a Preview description. The New-mode selector starts on the saved default. Browsing loads no document; New starts exactly one independent instance from the chosen template.
- **REQ-DOC-017:** A built-in template opens with its complete example body, title page and settings as editable content. The instance is titled "Untitled" plus the template name, has no file path or conflict baseline, and requires Save As.
- **REQ-DOC-018:** A launch failure keeps the selector and selection and shows one bounded error. Success closes the selector and leaves the parent unchanged.
- **REQ-DOC-019:** A supplied FDX or FDXT startup path always wins over the saved default template. The preference never changes opened content, definitions, path or baseline, and does not consume the macOS cold-open slot. See [User Settings](user-settings.md).

### Apply Template
- **REQ-DOC-020:** The writer can apply a built-in template's element definitions and their settings to the open document. Body, title page, page layout, headers/footers, view state, path and baseline stay unchanged.
- **REQ-DOC-021:** Each element keeps its type if the template defines the exact same key; any other body or typed title-page element becomes Action. Type-less title-page content and opaque structures are never remapped.
- **REQ-DOC-022:** Apply is one undoable edit on a clean or dirty document and recomputes dirty state. A true no-op changes nothing. Any failure leaves document, history and storage unchanged.
- **REQ-DOC-023:** Apply does not rewrite content derived from element types, such as cast lists, and does not ungroup dual dialogue. Text, runs, order, identities, formatting, selection and opaque data are preserved.
- **REQ-DOC-024:** The Apply selector offers the built-in catalog with Preview, starts on Screenplay, and loads nothing until Apply. Cancel and Escape change nothing; failure keeps the selector with one bounded error; Changed and NoOp close it.

### Saving
- **REQ-DOC-025:** The system saves ordinary native projects as FDX version 6 with no claim of universal Final Draft compatibility. A document from a template has no destination and routes Save to Save As.
- **REQ-DOC-026:** Save As to a new destination only creates; replacing an existing file needs explicit consent. A destination that is unreadable, oversized, externally changed, or newly created by someone else is never overwritten.
- **REQ-DOC-027:** Any save failure preserves the prior valid destination, the active document, path, baseline and dirty state, and reports "document unchanged" rather than success.
- **REQ-DOC-028:** After a successful save, the saved result becomes the live project and clean baseline; undo/redo continues. A saved result that does not match the intended content is never published.
- **REQ-DOC-029:** Save and Save As first correct supported derived information, so the file never holds a stale derived value that refresh would change.
- **REQ-DOC-030:** A native save contains screenplay meaning, ordered element definitions, FDX-owned metadata, paragraph identities, title-page structure, document settings and supported opaque content. Caret, undo history and session identities are not saved. Imported Preview content is excluded.
- **REQ-DOC-031:** Ordinary FDX output carries no template marker, so a saved document is never mistaken for a template.
- **REQ-DOC-032:** Reopening a saved project restores element types and text, ordered definitions, metadata, identities, title page and settings. Paragraph identities stay stable through edits, type changes and save/reopen; splits give the new paragraph a fresh identity.
- **REQ-DOC-033:** Authored text, whitespace, source order and safe unknown or opaque material survive open and save structurally, not byte-for-byte. Unsupported fields are never silently lost. Opaque content never gains screenplay meaning.
- **REQ-DOC-034:** After Open, canonical text, runs and element types are the editing authority. Source oddities such as repeated foreign IDs or opaque inline nodes never veto a legal edit, and sessions with and without source accept identical edits.
- **REQ-DOC-035:** Screenplay content is independent of Beat boards and other production material: changing one never changes the other. Orphaned cross-links never block edits. Unresolvable preservation conflicts are surfaced, not resolved by deletion.
- **REQ-DOC-036:** Imported window geometry is best-effort and never blocks opening. Save records valid current geometry. Window changes never alter content, revision or dirty state.
- **REQ-DOC-037:** View state such as Body display mode and invisibles is read on open and written on save, but never affects undo, dirty state or content. See [Page Layout](page-layout.md), [Screenplay Editing](screenplay-editing.md) and [Title Page Editing](title-page-editing.md).

### Derived scene information
- **REQ-DOC-038:** Each Scene Heading keeps a derived character list: Character cues up to the next heading, trimmed, without trailing delivery extension, de-duplicated case-insensitively in first-seen order, shown uppercase while cues keep their typed case.
- **REQ-DOC-039:** Scene-beat text stays attached to a character through unrelated additions, removals, reordering and case changes. Removing a character removes its entry; renaming creates a new blank entry.
- **REQ-DOC-040:** Imported Cast List text is kept as authored. Supported derived cast lists refresh from Character cues; Cast List text is uppercase. Refresh never creates a missing list.
- **REQ-DOC-041:** Scene and cast meaning derive from exact element-type capabilities, not label spelling or pagination behavior. A type change keeps attachments and authored text, and later refresh may correct them.
- **REQ-DOC-042:** A scene with unsupported or unsafe-to-correct derived data keeps it unchanged while other scenes update. Deferral never blocks an edit or save; real failures are never reported as deferral.
- **REQ-DOC-043:** An unchanged failing derived update is not retried until relevant content changes. An automatic correction advances the clean baseline only if the session was clean immediately before it.

### Close and Quit
- **REQ-DOC-044:** A clean root window closes without a prompt. Closing a dirty root window or quitting the application first asks Save / Don't Save / Cancel; macOS Cmd-Q and Dock Quit follow the same path. If the prompt cannot be shown or returns no recognized choice, it behaves as Cancel.
- **REQ-DOC-045:** Cancel keeps window and session open. Don't Save closes without writing, reverting or clearing dirty state.
- **REQ-DOC-046:** Save closes only if it succeeds and leaves the session clean. Picker cancellation, failure or a still-dirty session keeps the document open; failures are visibly reported.
- **REQ-DOC-047:** A confirmed close authorizes only the next root close request and expires if none follows.

## Non-goals
- No universal Final Draft compatibility and no byte-identical XML round-trip.
- No legacy JSON project format, migration or recovery; JSON input is ordinary unsupported input.
- No singleton, broker or forwarding of OS opens; no taskbar delivery or in-window file drops.
- No cancelling of forced process termination.

## Constraints
- Malformed input and operational failures produce bounded errors, never crashes or corrupted projects.
- Native serialization is deterministic for the same content and layout inputs.
- ScriptNotes persist as described in [ScriptNotes](script-notes.md); unsupported shapes stay opaque.

Blueprint: [features/native-document-lifecycle.md](../../blueprints/features/native-document-lifecycle.md)
