# Component Blueprint: Desktop Adapters

## Responsibility
App shell of `apps/scriptcraft`: Script View page geometry and presentation modes, document fonts and span paint, menu presentation, input ownership and modal routing, the typed dispatch bridge, native dialogs, clipboard and window state.
Every desktop view, widget and feature projection consumes it. Its state is transient presentation or host state; semantic changes go through typed commands ([Command Contract](command-contract.md)) into [Editing Session](editing-session.md).

## Code
- `apps/scriptcraft/src/main.rs` — process entry, module root.
- `apps/scriptcraft/src/app/` — `ScriptCraftApp` state, startup, update loop, window, surface/render, schedule, errors, responsiveness.
- `apps/scriptcraft/src/commands/` — availability and command families; `dispatch.rs` is the single dispatcher.
- `apps/scriptcraft/src/chrome/` — menu, toolbar, status bar, shortcuts, dynamic controls, focus mode. Tokens, theme, kit and gallery: [Chrome Design System](chrome-design-system.md).
- `apps/scriptcraft/src/presentation/` — document fonts, host catalog, renderer registration, span paint, geometry, wheel zoom, icons.
- `apps/scriptcraft/src/views/script/` — Script View frame, paint, pointer, keyboard/IME, caret/reveal, zoom/scroll, ruler, context menu.
- `apps/scriptcraft/src/views/title_page/` — Title Page native viewport.
- `apps/scriptcraft/src/widgets/` — transient windows (`elements/`, `sprint_timer/`, settings and list windows).
- `apps/scriptcraft/src/documents/` — lifecycle, open, save, replacement, output, print.
- `apps/scriptcraft/src/platform/` — target-gated `macos/` and `windows/` adapters; the only home of host APIs.
- Feature projections hosted here, rules in the feature blueprints: `apps/scriptcraft/src/views/beat_board/`, `apps/scriptcraft/src/views/story_map/`, `apps/scriptcraft/src/views/script/alt_dialogue_overlay.rs`, `apps/scriptcraft/src/views/script/note_overlay.rs`, `apps/scriptcraft/src/widgets/script_note/`.
- Also feature-owned: `apps/scriptcraft/src/views/script/smart_type_popup.rs`, `apps/scriptcraft/src/widgets/smart_type_lists.rs`, `apps/scriptcraft/src/widgets/dialogue_continuation_settings.rs`, `apps/scriptcraft/src/widgets/spelling_window.rs`, `apps/scriptcraft/src/app/spelling.rs`, `apps/scriptcraft/src/presentation/spelling_wave.rs`.
- Entry points: `apps/scriptcraft/src/commands/dispatch.rs::dispatch_command`, `apps/scriptcraft/src/presentation/document_font.rs::DocumentFontStore`, `apps/scriptcraft/src/views/script/zoom_scroll.rs::ViewportPageTracker`, `apps/scriptcraft/src/platform/macos/macos_native_dialogs.rs::NativeOperationCoordinator`, `apps/scriptcraft/src/documents/output.rs::output_layout_environment`.

## Contracts
- **Page geometry:** Script View allocates every layout page row for full scroll extent and paints only the viewport range plus one page of overscan each side.
- Each row is one `PresentedPage` in `apps/scriptcraft/src/views/script/zoom_scroll.rs`: allocated rect plus unscaled document-Y offset. Hit testing, selection, caret reveal, page status and zoom anchors use that collection.
- Y conversion is `rect.top + (document_y - offset) * scale` and its inverse; text, selection, caret, IME and reveal share it.
- `ViewportPageTracker::publish` compares full old/new page values with revision, viewport, scale, clip and scroll offset, and requests repaint on change.
- Render layout comes from validated-session cache entry points; zoom, palette, viewport, font atlas and galley state stay outside the layout key.
- **Three modes:** Body mode (Page, Normal, Speed) is one root field, default Page per window; Title Page always resolves Page. Policy lives in `apps/scriptcraft/src/views/script/zoom_scroll.rs`.
- Modes change only row height, gap, spacing and backdrop; they never repaginate, reflow or touch layout/output. Mode is initialized from and captured into FDX view state, not Project or session.
- A real mode change captures the old center anchor before invalidating geometry; same-mode selection invalidates nothing. Presentation rules: [Page Layout](../features/page-layout.md).
- **Transient state:** zoom, scroll, mode, appearance, focus mode, timer, menu, toolbar and status state never enter screenplay data, layout cache or exports.
- **Scrollbars:** Body and Title Page central regions use one wrapper that saves/restores scroll style and paints the sole handle from `EditorScrollbarPalette`; the editor hit rect excludes the strip only on overflow.
- **Fonts:** `DocumentFontStore` in `document_font.rs` is the facade and owns bundled startup install, which also registers the chrome typeface (`apps/scriptcraft/src/chrome/tokens.rs::Typeface::register`); exact preparation and renderer registration live in `document_font_preparation.rs` and `renderer_font_registration.rs` under `apps/scriptcraft/src/presentation/`. A host face that would exceed the preparation byte budget is skipped; that style uses the bundled face.
- `apps/scriptcraft/src/presentation/host_font_catalog.rs` is the single bounded host-discovery authority. Host paths and document text never enter identities or diagnostics.
- `apps/scriptcraft/src/presentation/host_font_catalog.rs::system_font_families` lists installed family names plus Courier Final Draft, once per run, for the Elements font dropdown and the Format → Font menu; it reads no font bytes.
- Declared families are document data; resolved faces, metrics and renderer bindings are transient. One resolved identity feeds layout and paint; the environment changes only on family, scalar or catalog-generation change.
- Fallback order: sans Arial, Helvetica, Liberation Sans, Segoe UI; serif Times New Roman, Times, Liberation Serif, Georgia; Courier names and unavailable styles resolve to matching bundled Courier Prime.
- Malformed, oversized or metric-invalid host fonts fail over to the next candidate, then Courier; a defect in bundled Courier Prime fails preparation.
- Paint, selection, caret, pointer, decorations and IME use canonical display-boundary offsets; the galley supplies glyph rasterization only and never changes wrapping, pagination or geometry. `apps/scriptcraft/src/presentation/geometry.rs::singleline_galley` lays out one character per layout section, so the shaper cannot substitute, kern, or reorder across characters.
- `apps/scriptcraft/src/presentation/span_paint.rs` paints from the resolved style on each positioned span; caret/IME fonts use the span style, with the neutral prepared font as last fallback.
- Document text uses named document families only; egui's proportional family belongs to chrome.
- Decoration metrics come from the exact selected face bytes; rectangles use the canonical baseline and span advance and widen only broad-phase culling. Absent color follows the theme; unsupported color falls back with a value-free diagnostic.
- Shared finite, snap and clamp geometry helpers live in `apps/scriptcraft/src/presentation/geometry.rs`; views and widgets import them rather than defining local copies.
- PDF and print receive the environment prepared once by `output_layout_environment`; workers never discover fonts. Pipeline: [Exports and Print](../features/exports-and-print.md).
- **Menu presentation (in-window):** each popup gets a leading icon/check gutter only if its direct rows have icons or checks; parent and nested popups classify independently and share one indentation per popup.
- Checks use the registered Material Symbols check; unchecked check-capable rows keep an equal-size empty atom. Color/Highlight swatches take a separate slot after the gutter, counted in measurement and paint.
- Popup height counts rows, separators and gaps; fitting content renders without a scroll area, only true overflow scrolls inside the viewport. Submenu disclosure aligns to the measured content width.
- The Body context popup is an egui overlay on the editor response, Body-only, Pointer-origin dispatch; selection resolves before composition; modal, replacement, native-output and element locks suppress it.
- **Menu presentation (macOS):** native items update in place; only Change Element To is rebuilt, when its ordered-choice snapshot changes. Font rows are built once at install from the family list. Install seeds Zoom/Appearance checks provisionally; the first root update synchronizes them.
- Swatches (`macos_menu_swatches.rs`) and SF Symbols (`macos_sf_symbols.rs`) are optional: failure keeps label, command, availability and check, with bounded value-free diagnostics.
- After assigning a custom image, `request_visible_menu_item_image` in `apps/scriptcraft/src/platform/macos/mod.rs` sets Visible behind a `respondsToSelector:` guard.
- Both backends share one projection; exactly one backend owns activation. Disabled placeholders get no hover, focus, keyboard, accessibility, popup or activation behavior.
- **Input ownership:** one transient controls snapshot keyed by document identity, session mutation token, platform and accelerator owner; no stale reuse, never stored in Project, history, FDX or layout identity.
- Precedence: menu accelerator owner and dual-dialogue owner, then fixed deletion/navigation and unmodified Enter/Tab, then dynamic named bindings, then navigation fallback. An accepted binding dispatches once and is never also inserted.
- Dynamic bindings are Body-only and suppressed for Title Page focus, unfocused Body, replacement/modal/native-output locks, and active or same-frame IME. Shortcut conflict issues are reported as bounded count-only summaries.
- An open in-window top-level popup keeps keyboard routing; editor event dispatch is suspended until dismissal. Migration, replacement and native-output locks outrank every other gate.
- `egui` `zoom_with_keyboard` is disabled at startup (`apps/scriptcraft/src/app/startup.rs`); ScriptCraft owns zoom policy.
- **Dispatch bridge:** keyboard, IME, pointer, menus, toolbar, status controls and native menu events converge on typed commands through `apps/scriptcraft/src/commands/dispatch.rs`.
- Dispatch recomputes current availability; a shared projection is reused only while mutation token, active surface and migration/replacement/native-output gates match.
- Menu accelerators have one backend owner and FIFO dispatch; focused editing input keeps source order synchronously. macOS native-menu setters run only when availability, Script View mode or label changes.
- Generated element and formatting actions name Body explicitly and never retarget to Title Page. Editor input commits Positions/Selections through the headless session executor.
- **Native dialogs (macOS):** Open, Save As, Fountain export, both PDF routes and Print share `NativeOperationCoordinator` and asynchronous owner-window sheets; AppKit work stays on the main thread.
- Owner comes from the live eframe AppKit window handle each root update; an unavailable owner fails the start through the operation's bounded channel, with no foreground-window or synchronous picker fallback.
- One active operation with a checked, non-reused identity, typed retained resources and a bounded single-completion slot. Callbacks carry only identity and primitive response, request repaint, and touch no UI or session.
- A later ordinary update routes the matching completion ahead of pending commands; the native-operation gate follows active state and completion invalidates the command projection.
- Serialization, PDF construction and writes start only after acceptance. Print builds one immutable snapshot before the panel and starts exactly one PDFKit operation after acceptance; success does not claim physical delivery.
- Dirty-close `NSAlert` and lifecycle error dialogs sit outside the coordinator. Close/Quit and open flows: [Native Document Lifecycle](../features/native-document-lifecycle.md).
- **Clipboard and window state:** clipboard I/O happens only on explicit activation; Cut deletes only after write success; Paste inserts only nonempty text that was read successfully.
- Viewport coordinates convert to semantic positions before dispatch. Scroll, focus, zoom, appearance, fullscreen and window position/size are host-owned and never dirty Project, history or revision.
- Root `WindowState` is disposable FDX state captured only by the native save transaction.
- **Interfaces:** global preferences are read through `apps/scriptcraft/src/settings.rs` ([User Settings](user-settings.md)); packaging and resource delivery: [ScriptCraft Desktop](../containers/scriptcraft-desktop.md).
- **Must not:** own document semantics, canonical geometry, persistence or history; hold a second document, session, template registry, font environment or layout cache.
- **Must not:** let model, layout or export code enumerate host fonts, call platform APIs or see native handles; host APIs live under `apps/scriptcraft/src/platform/`.

## Decisions
- Menu checks are projections of app state, not native state — both backends stay consistent from one source.
- Native swatches and symbols are optional — an image failure must never disable a command.
- One `NativeOperationCoordinator` for every macOS panel — async sheets avoid nested modal run-loop reentrancy.
- Galley supplies glyphs only — host advances would make geometry host-dependent.
- Presentation state stays outside Project and session — navigation and zoom never dirty or fork history.
- Module roots hold declarations; implementations stay app-private — no reusable UI library or service locator.
