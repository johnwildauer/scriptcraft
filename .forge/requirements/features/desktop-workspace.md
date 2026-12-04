# Requirements: Desktop Workspace

## Purpose
The workspace chrome around the editing surfaces: menus, toolbars, status bar, Sprint Timer, Focus Mode, Views dropdown, Elements window, clipboard actions, and windows. It exposes commands and guidance and owns no screenplay meaning. Typing, layout, lifecycle, and settings semantics live in their own docs.

## Requirements

### Toolbar
- **REQ-WORK-001:** The main and Title Page toolbars show the ordered built-in items chosen by the writer's global settings ([User Settings](user-settings.md)). Repeated items, including flexible spaces, are kept; unknown items are omitted.
- **REQ-WORK-002:** The toolbar keeps the leftmost items that fit. Overflow holds the remaining actionable items and appears only when needed and only if the configured list includes it. Flexible space is never in overflow.
- **REQ-WORK-003:** Items show a consistent graphic, accessible caption, and enabled state. Disabled items ignore pointer and keyboard activation, take no focus, open no popup, and read as disabled to accessibility tools.
- **REQ-WORK-004:** Show/Hide opens a three-action dropdown, in the toolbar and in overflow: Ruler, Outline Editor, then, after a separator, Invisibles for the active surface. Labels reflect current visibility; each choice dispatches once.
- **REQ-WORK-005:** The Views dropdown lists Script - Normal View, Script - Page View, Script - Speed View, Beat Board, Scene View, Index Cards - Script, and Index Cards - Summary. It uses the same list in overflow, sized to its content and scrolling only when needed.
  - The first four are real choices; exactly one is checked, projected from the current root and Script mode. Choosing the checked Beat Board entry returns to the Script root. The last three are disabled placeholders.
- **REQ-WORK-006:** A standalone Beat Board toolbar item toggles between the Beat Board root and the Script root. It follows Views in the default main toolbar.
- **REQ-WORK-007:** The Elements control shows the exact element type of the focused Body paragraph. Its list shows every current document element type in registry order with exact labels. It never invents a selection when none resolves.
  - Choosing a type changes the focused paragraph once; the document is untouched if the change is rejected.
- **REQ-WORK-054:** A toolbar item responds to hover, press and keyboard focus over its whole area, icon and caption. Items that represent a current state (script view, Beat Board, Navigator, Stats, text style, alignment) show it.
- **REQ-WORK-008:** On macOS the OS-owned window header sits above the toolbar. The toolbar aligns flush with the Script View. Toolbar controls use the arrow cursor; the editing surface uses the text cursor.

### Window title
- **REQ-WORK-009:** A fresh document is titled `Untitled ` plus its template name; an opened FDX shows its file name with extension; a document from an FDXT shows `Untitled ` plus the template file stem. The title has no path, dirty marker, or app-name suffix. Lifecycle rules: [Native Document Lifecycle](native-document-lifecycle.md).

### Status bar
- **REQ-WORK-010:** The status bar shows the visible page at left, one line of cursor guidance in the center, and Timer, Focus Mode, Appearance, page-zoom slider, and zoom percentage at right, in that order.
  - Right-hand controls stay inline at every width; page and guidance text clip rather than wrap. The bar keeps a stable height.
- **REQ-WORK-011:** Status items are either plain text or interactive. Interactive items have accessible names plus keyboard and pointer activation; plain text has no focus or activation.
- **REQ-WORK-012:** Zoom is target-aware: Script and Title Page use 75–300%, Beat Board 5–300%. Out-of-range requests change nothing. Presets and Zoom In/Out step through the preset list.
- **REQ-WORK-013:** Guidance reads Ready when the editor is unfocused, composing text, or locked by a modal, replacement, or native output. Otherwise it shows only what the held modifier chord would do, or the Enter/Tab outcome at the caret.
  - Held element-type chords list the enabled bindings in definition order.
  - Enter and Tab hints show the exact target type and distinguish cycling an empty paragraph from inserting a new one.
  - Guidance is presentation only and never changes editing state.
- **REQ-WORK-014:** Development diagnostics appear only with the `--dev` startup option, in a collapsed Diagnostics row below the bar. When off, no diagnostics UI exists. Diagnostics never expose screenplay content or unnecessary paths.
  - The expanded body shows single-line update-time and edit-to-paint summaries (average, p95, maximum) and the latest status diagnostic; a population with no samples reads as collecting.
- **REQ-WORK-015:** Save failures state that the document is unchanged. A rejected Delete/Backspace join of mismatched element types plays one best-effort rejection sound where supported; the sound never affects success or failure.

### Sprint Timer
- **REQ-WORK-016:** The Sprint Timer is an accessible per-window popup with Countdown and Stopwatch modes. Countdown defaults to 25 minutes; Stopwatch starts at 00:00:00.
  - A centered selector switches mode by pointer or Enter/Space; it is disabled while running or paused.
  - Reset restores the idle view of the current mode. End Sprint cancels a Countdown, or ends a Stopwatch keeping its elapsed time.
- **REQ-WORK-017:** Completion replaces the controls with a centered message: "Great Work! You completed a 1 Minute Sprint.", "Great Work! You completed a {minutes} Minutes Sprint.", or "Great Work! You completed a {HH:MM:SS} writing sprint."
- **REQ-WORK-018:** Natural Countdown expiry opens the popup once if closed. A later dismissal stays dismissed. Higher-priority dialogs may defer opening; Title Page unavailability falls back to Body.
- **REQ-WORK-019:** The popup sits above its status icon with a notch pointing at it and a fixed size. It opens and closes with a brief scale-and-fade, and controls are inert during opening and closing.
  - Any dismissal (icon toggle, outside click, Escape, host move or resize) closes it once. Running and paused timers keep counting.
  - Idle and completed states reset at close.
- **REQ-WORK-020:** Action buttons keep stable identity and focus across modes and states, and the popup never changes size or grows. Focus rings, display panels, and Countdown editor colors follow popup-local theme-aware styling.
- **REQ-WORK-021:** Timer state is transient per window and never enters screenplay, session, FDX, or command data.

### Focus Mode
- **REQ-WORK-022:** Focus Mode is an accessible per-window action, available only when the window reports a known fullscreen state. A request stays pending until window reports confirm the state; it is not retried or toggled by repeats.
- **REQ-WORK-023:** Focus Mode changes no screenplay data, editor state, zoom, pagination, or export.

### Menus
- **REQ-WORK-024:** The desktop shows File, Edit, View, Format, Insert, Document, Tools, Production, Window, and Help menus with a stable catalog of labels, order, groups, accelerators, and checkmarks. Edit has no Edit Dual Dialogue item.
- **REQ-WORK-025:** macOS uses native menus; Windows uses in-window menus. Exactly one presentation handles an activation and owns its accelerators. A requested but unavailable native menu is reported, not silently replaced.
  - Clicking a top-level menu opens it; hovering another one switches it without activating anything.
- **REQ-WORK-026:** Menu actions target the active document, not popup focus. Edit actions return focus to the editor if it held focus. Menu state is transient and never enters document, layout, history, or exports.
- **REQ-WORK-027:** Menu accelerators, fixed editing keys, focus, IME, and modal or native-output locks take precedence over document-defined element shortcuts.
- **REQ-WORK-028:** Rows without an assigned action are disabled placeholders with no effect, even when annotated with a shortcut. Help Search is a disabled labelled placeholder. Print is enabled on macOS and Windows only.
- **REQ-WORK-029:** File menu rows include New, New from Template, Open, Close, Save, Save As, and Save As PDF. File → Close closes only the Title Page window when it is active; otherwise it closes the root window. Close and Quit protection: [Native Document Lifecycle](native-document-lifecycle.md).
- **REQ-WORK-030:** View → Script - Normal, Page, and Speed View select a Script View mode; checks project the current root and mode ([Page Layout](page-layout.md)). Beat Board is checked only for the Beat root. View → Beat Board (primary+Shift+E) is a toggle: from the Beat Board it returns to the Script root in its last Script View mode and gives the Body editor focus.
- **REQ-WORK-031:** View → Document → Show/Hide Invisibles toggles the active surface's independent per-document flag, with a primary+J accelerator. It is view state only: no content, selection, history, or dirty change, and no print or export effect.
- **REQ-WORK-032:** View → Show/Hide Ruler toggles the global ruler preference ([User Settings](user-settings.md)) and has no accelerator.
- **REQ-WORK-033:** View → Zoom offers Zoom In, Zoom Out, and presets 75, 90, 100, 125, 150, 175, 200, 250, and 300%. Stepping picks the next preset above or below current zoom, clamped to the bounds. Only the exactly matching preset is checked.
- **REQ-WORK-034:** View → Appearance offers System, Day, Night, and Midnight and checks the current global choice. Document → Title Page opens or focuses the Title Page window.
- **REQ-WORK-035:** Format → Change Element To lists each current element type once in registry order, checking the focused paragraph's type. It is enabled for a Body caret or a selection within one paragraph. With Beat body text focused it applies to the touched Beat paragraphs instead.
  - A same-type choice is a no-op; a different type keeps text, runs, and attachments.
- **REQ-WORK-036:** Format menus Style, Alignment, Font, Size, Color, Highlight, Spacing, Space Before, and Leading apply Body formatting; Title Page has no formatting menu. Semantics: [Screenplay Editing](screenplay-editing.md), [Page Layout](page-layout.md).
  - Font lists Element Default and every font family installed on the system, plus Courier Final Draft.
- **REQ-WORK-037:** Insert → Add Alt and Remove Alt follow Alt Dialogue eligibility ([Alt Dialogue](alt-dialogue.md)); Insert → New Beat is available in the Beat Board root; Send to Beat Board needs a Script Body selection; Send to Script needs a selected Beat card ([Beat Board](beat-board.md)). Other Insert rows stay disabled.
- **REQ-WORK-038:** Document → SmartType and Document → Mores and Continueds open their windows, specified in [Screenplay Editing](screenplay-editing.md) and [Page Layout](page-layout.md).
- **REQ-WORK-039:** The Body secondary-click menu lists Cut, Copy, Paste, Delete, ScriptNote, Send to Beat Board, Undo, Redo, Select All, and Change Element To, in that order, with separators. Title Page has no context menu.
  - The click focuses Body. A hit inside the selection keeps it; otherwise it places a caret there. A failed hit keeps the selection. A lock suppresses opening.
- **REQ-WORK-040:** In-window popups size width to the widest row and height to all entries, scrolling only when content exceeds the viewport.
  - A popup that can hold checks or icons reserves one aligned leading slot on every row; one that cannot omits it. Submenu indicators align at the content edge.
- **REQ-WORK-041:** Native macOS menus share dispatch and fresh availability with in-window menus. Optional symbols and swatch images never block display or activation.
- **REQ-WORK-057:** View → Enter Full Screen toggles window fullscreen through the Focus Mode action and reads Exit Full Screen while the window reports fullscreen. Its Control+Command+F accelerator is macOS only.

### Clipboard
- **REQ-WORK-042:** Cut and Copy place the selected canonical text in document order with one newline per crossed paragraph boundary, without export transforms. A failed clipboard write leaves a Cut unchanged. Body Cut and Copy also keep an in-app copy carrying each paragraph's element type, inline formatting and direct paragraph formatting.
- **REQ-WORK-043:** Paste reads the clipboard only on request. Empty or unreadable content changes nothing and gives a privacy-safe notice. Clipboard contents never drive control enablement. When the clipboard still holds the text ScriptCraft last copied from the Body, Body Paste inserts the in-app copy: inline for text copied within one paragraph, otherwise as whole paragraphs of their original element types around the caret.
- **REQ-WORK-044:** Clipboard, Delete, and Select All act on the focused surface (Body, Title Page, or Beat text). Undo and Redo are shared across them.

### Elements window
- **REQ-WORK-045:** Format → Elements opens a resizable Elements window in the same session. A list shows every current element definition once in registry order, with the first selected initially.
  - Basic, Font, and Paragraph tabs edit the selected definition. Basic: start new page, paginate as, shortcut, next element for Enter and for Tab. Font: family from the fonts installed on the system, size, colour, highlight, bold, italic, underline, strikeout, hidden text, capitalization (as typed, all caps, all lowercase). Paragraph: alignment, spacing (1, 1.5, 2), space before in lines, first, left and right indent.
  - Colour and highlight are swatch fields that open Default, the twelve palette colours, and a custom colour picker. Black text and white highlight are Default.
  - Indent fields step by 1/8 inch. The font list opens at the current family.
  - New, Delete, and a name field for the selected element sit under the list.
  - Yes/no settings are checkboxes and choices are dropdowns. Paginate as is disabled for General, Scene Heading, Action, Character, Parenthetical, Dialogue, Transition, Shot, and Cast List.
  - Apply a Template sits bottom-left; Cancel and OK bottom-right.
- **REQ-WORK-055:** Edits are held in the window and change nothing until OK. OK applies every changed definition to the current document as one undoable edit and closes the window. Cancel, Escape, and the title-bar close discard them.
  - An invalid indent, font size, space before, shortcut key or element name is reported inline and disables OK.
  - Elements cannot be reordered. Applying a template replaces the pending edits with the document's new definitions.
- **REQ-WORK-056:** New adds an element named New Element (then New Element 2, …) as a copy of General without a shortcut. The name field renames the selected element. Delete removes it after the writer picks the element its paragraphs and next-element links switch to. All three are part of the OK edit.
  - General, Scene Heading, Action, Character, Parenthetical, Dialogue, Transition, Shot, and Cast List cannot be renamed or deleted.
  - A name is non-empty, unique ignoring case, and not the original name of another element of the open document.
- **REQ-WORK-046:** Apply a Template opens a selector over the built-in catalog: Screenplay, Stageplay, and Dramatists Guild Musical, in that order. Selecting an entry shows its name and the description from its FDXT resource.
  - Apply mode starts on Screenplay. New mode, opened by File → New from Template, starts on the saved default template ([User Settings](user-settings.md)) and its action is New.
  - Opening and browsing mutate nothing; Cancel, close, and Escape change nothing.
- **REQ-WORK-047:** Apply requests the template change once ([Native Document Lifecycle](native-document-lifecycle.md)). Changed or unchanged results close only the selector. Failure keeps the selector open with a short value-free error and the document intact.
- **REQ-WORK-048:** The Elements and selector windows are application-modal but not OS modal. The selector is topmost, and parent widgets are disabled behind it. Escape closes only the topmost.
  - While either is open, editor input, shortcuts, IME, and timer interaction cannot reach Body or Title Page, and focus activation redirects to the topmost window.
- **REQ-WORK-049:** Rows and controls have accessible names, selected and enabled states, and keyboard navigation. Row selection and tab choice are presentation only and dispatch no edit.
- **REQ-WORK-050:** Closing the last dialog returns focus to Title Page if its window is still open, otherwise Body. Opening Elements from Title Page keeps that window open.
- **REQ-WORK-051:** Inspector and selector visibility, mode, selection, pending edits, and error are transient app state, never document, session, or preference data. Opening again keeps a pending choice; closing Elements clears nested state.
- **REQ-WORK-052:** Document activation closes both windows and resets their state, so no pending edit of the previous document remains.

### Responsiveness
- **REQ-WORK-053:** The system targets 60 application updates per second (16.67 ms budget) during continuous scrolling and typing in large documents, without trading away editing, layout, save, or export correctness.
  - Development diagnostics report average, p95, and maximum update time and edit-to-paint latency separately.
  - Large-document comparisons use the same document, build, view, zoom, and operations, covering edits at the start, middle, and end plus scrolling.

## Non-goals
- No Focus Mode, Sprint Timer, Select Scene, Toggle Case, Set Font, or host-window or tab rows in menus.
- No Title Page context menu.
- No reordering of elements.

## Constraints
- Menu, toolbar, status, timer, and Focus Mode state is presentation or per-window state, never screenplay semantics.
- Toolbar item appearance is built in; only item membership and order are persisted.

Blueprint: [features/desktop-workspace.md](../../blueprints/features/desktop-workspace.md)
