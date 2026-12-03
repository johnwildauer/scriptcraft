# Requirements: Screenplay Editing

## Purpose
Writers create and revise screenplay text with document-defined element behavior, precise selection and navigation, SmartType completion, and reversible edits.
Keyboard, pointer, and menu paths produce the same canonical content. Pagination, spell check, clipboard, and Title Page editing are owned by other docs.

## Requirements

### Element types and content
- **REQ-EDIT-001:** The system creates a new project from the complete default Screenplay template, including example body and title content, unsaved, with the caret at the start of the first Scene Heading.
- **REQ-EDIT-002:** The system gives each paragraph one exact, case-sensitive element type from the current document's ordered definitions. Arbitrary and case-distinct keys stay editable and are never replaced by General or Action.
- **REQ-EDIT-003:** The system gives built-in semantics only to the exact labels Scene Heading, Character, Dialogue, Parenthetical, Transition, and Cast List. Other labels gain none, even as Behavior or pagination targets.
- **REQ-EDIT-004:** The system keeps typed, pasted, and imported text exactly as authored; All Caps changes display only, and opening a project never rewrites text. An in-app Body paste keeps element types and inline formatting; alternates and dual-dialogue grouping are not carried.
  - *Accept:* Given an Action paragraph containing only `int`, `ext`, or `i/e` (any ASCII case), when the writer types a single period at its end, then it becomes a Scene Heading with `INT.`, `EXT.`, or `I/E.`, regardless of SmartType options.
- **REQ-EDIT-005:** The writer can change a paragraph's element type through menu or shortcut. Only the type key changes; text, runs, identity, attachments, and inline formatting are kept. Same-key assignment is a no-op.
- **REQ-EDIT-006:** The system binds each definition's platform shortcut to its element type while Body editing has focus. Blank, malformed, reserved, or conflicting shortcuts are disabled, all members of a conflict included. They never override menu accelerators or Quit.
- **REQ-EDIT-007:** The system keeps unknown source children and attributes (including Bookmark) with their owning paragraph. Split keeps them on the left paragraph only; join or deletion discards the removed owner's.

### Typing and element flow
- **REQ-EDIT-008:** Enter splits at the caret. The original keeps its prefix and identity, the new paragraph takes the current definition's ReturnKey target with the suffix, and the caret moves to its start.
  - Enter inside Dialogue stays Dialogue; empty or end-position Dialogue uses ReturnKey. Absent or unresolved targets are a consumed no-op.
- **REQ-EDIT-009:** Tab never inserts a literal tab. An empty paragraph cycles to the TabKey target; a populated paragraph with the caret at effective end gets a new target paragraph after it.
  - An interior caret, range, or unresolved target is a consumed no-op; an empty same-key cycle is a no-op.
- **REQ-EDIT-010:** Modified Enter/Tab do not trigger element flow. User-facing key guidance uses the same decision as execution and never promises success where limits prevent it.
- **REQ-EDIT-011:** When automatic Parenthetical behavior is enabled, moving an empty paragraph to Parenthetical through typing flow inserts a transient `()` with the caret inside. Only that still-generated pair is cleaned up; pasted parentheses are authored text.
- **REQ-EDIT-012:** Collapsed Backspace/Delete at a paragraph boundary removes an empty paragraph before considering a join. A nonempty join needs identical type keys, keeps the left paragraph, and otherwise rejects without any change.
  - Range deletion is not type-gated. A lone empty paragraph and document edges are silent no-ops.
- **REQ-EDIT-013:** Up/Down move between wrapped visual lines, keep the preferred horizontal position across repeated moves, and clamp at edges; Shift extends selection. Other navigation or edits reset the position.
- **REQ-EDIT-014:** Click or drag selects a valid position; double-click selects the Unicode word; triple-click selects one paragraph. Selections respect UTF-8 boundaries and never cross paragraphs in word or paragraph select.
- **REQ-EDIT-015:** A secondary click in Body focuses it and keeps a noncollapsed selection only if the hit lies inside it; otherwise it collapses the caret at the hit. A failed hit keeps the selection.
- **REQ-EDIT-016:** Invalid, out-of-range, or unavailable actions fail with a bounded error and change nothing. Edits, undo, and redo follow the same rules with or without imported source. Hover, caret blink, preedit, and scrolling never change content.
- **REQ-EDIT-017:** When Body invisibles are on, the editor paints dots at spaces and pilcrows at paragraph ends and line breaks, scaled with zoom. The overlay never alters layout, selection, clipboard, history, dirty state, or any output.

### Inline formatting
- **REQ-EDIT-018:** Font, Size, Color, and Highlight apply to exactly the selected ranges, including across paragraphs, as one undoable edit that changes only the requested attribute.
- **REQ-EDIT-019:** At a collapsed caret, formatting sets a transient typing patch for later insertion. Moving the caret clears it, and it is never saved or recorded in history.
- **REQ-EDIT-020:** Element Default removes the direct Font, Size, or Color to restore definition inheritance; Color None removes only Color; Highlight None removes only Highlight; Plain Text clears only the five Style flags.
- **REQ-EDIT-021:** Highlight is independent of Color and is preserved on save. On screen it paints as a solid rectangle of its exact color behind the text, under selection; text color is unchanged. It is not exported. Adjacent runs with different Highlight stay separate.
- **REQ-EDIT-022:** The system normalizes runs identically in Body and Title Page: no empty runs, exact text kept, and equivalent adjacent runs merged. Normalization is idempotent.
  - Unknown style tokens and run attributes are kept. Invalid Size stays source-owned. All Caps is display only.
- **REQ-EDIT-023:** The first direct paragraph-format edit (Alignment, Spacing, Space Before, Leading) captures the complete definition baseline and changes only the requested field. Later edits keep earlier custom fields.
- **REQ-EDIT-024:** A real change to a different element type clears the paragraph's direct paragraph formatting so the new definition supplies defaults. Text, runs, and identity are kept.

### SmartType
- **REQ-EDIT-025:** The system suggests Character names and extensions, Scene Heading intros, locations and times, and Transitions at the editable component end with a collapsed caret. Each of the six categories is a persistent document-owned ordered list.
- **REQ-EDIT-026:** The popup opens only after committed input to a component and filters the ordered choices. It hides on a case-insensitive full match, shows at most 100 rows, and Up/Down wraps the highlight.
- **REQ-EDIT-027:** Accepting a choice is one reversible edit that keeps the choice's original spelling. Stale or ineligible choices change neither text nor selection nor history.
- **REQ-EDIT-028:** The system learns completed Body components, never active prefixes. Delete removes an entry and blocks relearning until New or additive Rebuild; refresh, reenable, and Save do not restore it.
- **REQ-EDIT-029:** Alphabetize reorders the stored list. Sorting Characters by dialogue count is a view only; ties and zero-count names keep stored order.
- **REQ-EDIT-030:** Tab requests Times only for a Scene Heading with intro, nonempty location, separator typed once, and no recognized time. Character-extension Tab works only when that option is on. Otherwise Tab is ordinary, and Tab never accepts an arbitrary row.
- **REQ-EDIT-031:** Popup navigation yields to menus, modals, focus, and active IME composition. Preedit is never a suggestion source or accepted text.
- **REQ-EDIT-032:** Return accepts one highlighted choice without also running ordinary Return; a popup hidden by an exact match does not capture it. Escape dismisses without undoing text. Popup clicks never reach Body selection and accept at most once.
- **REQ-EDIT-033:** Document → SmartType opens a window with Lists (six categories, entry field, New, additive selected-category Rebuild, Alphabetize, Delete) and Options (the six toggles).
  - Changes stay staged until OK; Cancel, Escape, or close discards them. OK applies list changes first, then options; a rejected list change keeps the draft and leaves options unapplied.
- **REQ-EDIT-034:** Scene matching governs Scene Heading suggestions, Character matching governs names and extensions, and Transition matching governs Transitions. The master option governs all autonomous SmartType work. Persistence is in [User Settings](user-settings.md).

### Macros
- **REQ-EDIT-035:** A document owns 20 macro slots, each with a name, text, an optional element and an optional transition element. Option+1 … Option+0 insert slots 1–10 and Option+Shift+1 … Option+Shift+0 insert slots 11–20 in the Script body (Ctrl+Alt and Ctrl+Alt+Shift elsewhere). The keys are fixed and the keypress types no character.
- **REQ-EDIT-036:** A macro insertion is one undoable edit that first replaces the selection.
  - No element, or the caret paragraph's own element, and no transition: the text is inserted at the caret.
  - No element, or the caret paragraph's own element, with a transition: the text is inserted at the caret, text after it moves to a following paragraph of the same element, and a new empty transition paragraph follows the caret paragraph and takes the caret.
  - A different element: the paragraph splits at the caret and a new paragraph of that element holds the text; with a transition a new empty transition paragraph follows it and takes the caret, otherwise the caret ends after the text.
  - No empty paragraph is left behind: an empty caret paragraph takes the macro element, a caret at paragraph start inserts above, and whitespace-only trailing text is removed.
  - Automatic Parenthetical behavior applies as for Tab.
  - A macro naming an element the document does not define changes nothing. An empty slot does nothing.
- **REQ-EDIT-037:** Document → Macros opens a window listing the 20 slots by hotkey and name, with fields for the selected slot's name, text, element and transition. Changes stay staged until OK, which applies them as one undoable edit; Cancel, Escape, or close discards them. Name is at most 128 bytes and text at most 1024 bytes of single-line text.

## Non-goals
- Full Final Draft SmartType parity.
- No macro aliases, editable macro hotkeys, or macros outside the Script body.

## Constraints
- Canonical text and element keys are distinct from display capitalization, typography, selection, and transient state. Keys are never trimmed or case-folded.
- An edit that cannot preserve authored content leaves the screenplay unchanged.

Blueprint: [features/screenplay-editing.md](../../blueprints/features/screenplay-editing.md)
