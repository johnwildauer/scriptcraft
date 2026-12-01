# Requirements: Spelling

## Purpose
Writers see misspellings as they type, using the operating system's own spell checker, without any effect on the screenplay's text, layout, or output. Covers detection, presentation, the document ignored-word list, and the enable setting.

## Requirements

### Detection and presentation
- **REQ-SPELL-001:** The system checks spelling with the native local OS spell checker on macOS and Windows. On Linux spell checking is unsupported and nothing is marked.
- **REQ-SPELL-002:** The system marks misspelled words with red waves that exist only in the editor.
- **REQ-SPELL-003:** The system checks Body, Title Page, Beat Board card titles and body, and ScriptNote titles and body.
- **REQ-SPELL-004:** The system does not check or mark generated labels, inactive alternate dialogue, application chrome, or Story Map previews.
- **REQ-SPELL-005:** A word is checked once complete: on Space, Tab, Enter, or the caret leaving the word. Punctuation alone does not complete it. Existing and imported text, including paragraph-final words, is checked.
- **REQ-SPELL-006:** Spelling waves never change authored text, formatting, typography, pagination, print, PDF, or text output.

### Ignored words
- **REQ-SPELL-007:** The writer can Ignore All on a selected whole misspelled word, adding it to one case-insensitive ignored-word list owned by the document. It suppresses matching marks on every checked surface.
- **REQ-SPELL-008:** The writer can add and delete ignored words in the Tools › Spelling window.
- **REQ-SPELL-009:** Ignored-word changes are undoable and are saved only with a normal FDX Save.
- **REQ-SPELL-010:** The system never modifies the OS dictionary.

### Setting
- **REQ-SPELL-011:** The writer can enable or disable spell checking application-wide from the Tools › Spelling window. It defaults to on and applies to all documents.
- **REQ-SPELL-012:** Toggling spell checking does not change document content, history, or dirty state.

## Non-goals
- Network spelling, bundled dictionaries, or a language selector; languages come from the OS.
- A correction-suggestions UI.
- Ignore Once.

Blueprint: [features/spelling.md](../../blueprints/features/spelling.md)
