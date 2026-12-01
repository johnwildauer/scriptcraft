# Feature Blueprint: Title Page Editing

Requirements: [features/title-page-editing.md](../../requirements/features/title-page-editing.md)

## Composition
- [Document Model](../components/document-model.md) — title paragraph values in `crates/scriptcraft-model/src/title_page.rs`
- [Editing session](../components/editing-session.md) — title edits, selection/typing state, shared history in `crates/scriptcraft-session/src/editing/title.rs`
- [Command contract](../components/command-contract.md) — surface-aware edit commands
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — title codec and source projection in `crates/scriptcraft-fdx/src/title_page.rs`; transactional save
- [Layout and pagination](../components/layout-and-pagination.md) — title composition in `crates/scriptcraft-layout/src/title_page.rs`; geometry and leading are owned there
- [Desktop adapters](../components/desktop-adapters.md) — singleton native Title Page window, toolbar and status in `apps/scriptcraft/src/views/title_page/`

## Flow
### Open and view
1. Title Page command creates or focuses the managed window bound to the existing project and session (REQ-TITLE-001, REQ-TITLE-003).
2. The view requests title layout; zoom and selection are transient per window; Appearance and timer are shared (REQ-TITLE-009, REQ-TITLE-010).
3. A focused collapsed caret paints through the shared Body caret renderer (REQ-TITLE-012).
4. Closing the view closes only the viewport; root document close tears it down (REQ-TITLE-003).

### Edit and save
1. Formatting controls issue Title Page surface style and alignment commands into the shared session and history (REQ-TITLE-016, REQ-TITLE-017).
2. Type changes on Content paragraphs keep text, runs, identity, formatting and opaque source (REQ-TITLE-018).
3. Save and Save As project editable Content through the detached candidate path, then rebase the same session keeping both surface selections (REQ-TITLE-022, REQ-TITLE-023).
4. Apply Template and New from Template flows are owned by [native-document-lifecycle.md](native-document-lifecycle.md) (REQ-TITLE-004, REQ-TITLE-021).

### Invisibles
1. The shared typed toggle resolves the active surface at execution time; menu, shortcut and toolbar target Title Page while it is active (REQ-TITLE-013).
2. The flag survives closing the window (REQ-TITLE-014).
3. FDX import reads only the bounded TitlePage/TextState ShowInvisibles value; Save writes the current Title flag in the candidate.
4. Marks use the shared editor-only overlay and never reach output (REQ-TITLE-015).

## Feature rules
- The main Script View is body-only; opaque title structure is never converted into editable Content.
- Only Content paragraphs are editable; type key is optional and resolves through the open definition registry; type-less Content is valid.
- Apply Template keeps matching typed Content keys, remaps unmatched typed keys to Action, and leaves type-less Content and opaque structure unchanged.
- Title zoom and selection never initialize from nested TitlePage TextState.
- Title invisibles are an independent FDX view-state flag, not Content or Project semantics.
- Title widgets neither persist independently nor fabricate element types.
- Headers, footers, non-Content structure, opaque paragraphs and foreign IDs stay with FDX preservation.
- Managed Content uses the Project effective PageLayout and canonical per-line geometry shared with Body and Print (REQ-TITLE-011, REQ-TITLE-019).

## Decisions
- One semantic session and history with explicit surface identity — no second document or editor model.
- The native title window is a desktop adapter concern; values live in the model, edits in session, composition in layout, encoding in FDX.
