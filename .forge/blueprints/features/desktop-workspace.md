# Feature Blueprint: Desktop Workspace

Requirements: [features/desktop-workspace.md](../../requirements/features/desktop-workspace.md)

## Composition
- [Command contract](../components/command-contract.md) — typed activations, stable IDs, headless execution behind every action
- [Desktop adapters](../components/desktop-adapters.md) — typed dispatch bridge, menu presentation policy, input ownership and modal routing, native menus
- [User settings](../components/user-settings.md) — persisted toolbar arrays, theme, ruler flag, default template
- [Chrome design system](../components/chrome-design-system.md) — tokens, palettes, appearance application, kit
- [Editing session](../components/editing-session.md) — the one session all chrome projects and mutates only through commands
- `apps/scriptcraft/src/chrome/menu.rs`, `apps/scriptcraft/src/chrome/menu_items.rs` — shared menu catalog, in-window renderer, check projection, pending command queue
- `apps/scriptcraft/src/chrome/command_palette.rs` — command palette ([requirements](../../requirements/features/command-palette.md)): flattened menu catalog, filter, modal overlay
- `apps/scriptcraft/src/chrome/preferences.rs` — Preferences overlay: projects [User settings](../components/user-settings.md) and writes through commands or store setters
- `apps/scriptcraft/src/chrome/navigator.rs` — Navigator panel ([requirements](../../requirements/features/navigator.md)): scene list over the Story Map scene projection, jump by selection command
- `apps/scriptcraft/src/chrome/find_bar.rs` — find bar ([Find and replace](find-replace.md))
- `apps/scriptcraft/src/chrome/toolbar_items.rs::ConfiguredToolbars` — resolved main and Title Page item vectors
- `apps/scriptcraft/src/chrome/toolbar.rs` — toolbar row, item dispatch, overflow menu, Show/Hide and Views dropdowns, built from kit toolbar controls
- `apps/scriptcraft/src/chrome/toolbar_layout.rs` — width measurement, overflow allocation, live enablement
- `apps/scriptcraft/src/chrome/status_bar.rs` — status bar, guidance projection, diagnostics row
- `apps/scriptcraft/src/chrome/focus_mode.rs::FocusModeController` — pending/confirmed fullscreen state
- `apps/scriptcraft/src/commands/dispatch.rs` — the single desktop dispatcher
- `apps/scriptcraft/src/commands/timer.rs` — Sprint Timer popup open/close/finalize and completion notification
- `apps/scriptcraft/src/widgets/sprint_timer/state.rs::SprintTimer` — timer state machine and one-shot completion open request
- `apps/scriptcraft/src/widgets/elements/inspector.rs` — Elements window viewport
- `apps/scriptcraft/src/widgets/elements/selector.rs` — template selector viewport
- `apps/scriptcraft/src/widgets/elements/state.rs::ElementWindowState` — transient dialog state
- `apps/scriptcraft/src/widgets/elements/draft.rs::ElementsDraft` — pending definition edits, field buffers, validation
- `apps/scriptcraft/src/app/responsiveness.rs::Responsiveness` — `--dev` update and edit-to-paint timings

## Flow

### Action dispatch (REQ-WORK-024–028, REQ-WORK-041)
1. Menu items, native menu events, toolbar items, shortcuts, status controls, and context-menu rows become typed commands with an origin.
2. They queue in `apps/scriptcraft/src/chrome/menu.rs::PendingDesktopCommands`, preserving order.
3. `apps/scriptcraft/src/commands/dispatch.rs::dispatch_command` rechecks availability, routes semantic commands to the headless executor, and handles host-effect commands (windows, timer, zoom, appearance) locally.
4. Picker commands only collect a path; an accepted result dispatches a separate direct-path command.

### Toolbar resolution (REQ-WORK-001–003)
1. `Settings` holds the raw main and Title Page ID arrays ([User settings](../components/user-settings.md)).
2. `ConfiguredToolbars::resolve` maps each array once against the built-in item catalog when `ScriptCraftApp` is constructed.
3. The app owns the resolved pair; the toolbar projects live availability from the selected vector every frame.
4. Overflow is itself a configurable item; flexible spaces never enter it.

### Menu checks (REQ-WORK-030–034, REQ-WORK-057)
1. Checks are computed per frame from root, Script mode, active surface, zoom, appearance, and the focused paragraph type.
2. In-window menus render them; native macOS menus receive the same projection through retained items.
3. `ViewMenuProjection` also carries `find_open` and `fullscreen`; `menu_item_label` reads them for the Find and Full Screen rows in both menu presentations and the command palette.

### Views dropdown (REQ-WORK-005, REQ-WORK-006)
1. `apps/scriptcraft/src/chrome/toolbar.rs::views_toolbar_item` renders the Views item; main popup and overflow submenu share one row catalog.
2. A real row dispatches the existing Script-view or Beat Board command; placeholder rows have no command.
3. Parent enablement is the union of real-row availability.
4. `ViewBeatBoardShow` toggles: from the Beat root it selects the Script root and restores Body editor focus.

### Sprint Timer (REQ-WORK-016–021)
1. The status-bar button toggles the popup through typed timer commands handled in `apps/scriptcraft/src/commands/timer.rs`.
2. `SprintTimer` (`reconcile`) raises the one-shot open request on natural Countdown expiry; Body or Title Page consumes it at its own status icon.
3. Higher-priority modal ownership defers consumption without clearing it.
4. Close animates out; final cleanup runs once at finalization, or immediately if the owning viewport is gone.

### Elements window and template selector (REQ-WORK-045–052, REQ-WORK-055, REQ-WORK-056)
1. Format → Elements opens the window over an `ElementsDraft` copied from the registry. Controls edit only the draft. OK dispatches `Command::FormatElementsSet` with the draft's expected and updated registries and the type remappings of renamed and deleted elements; Cancel dispatches close and drops the draft.
2. Apply a Template opens the selector viewport; New from Template opens it in New mode.
3. Apply dispatches one template-change request ([Native document lifecycle](native-document-lifecycle.md)); New launches an independent child.
4. While either viewport is open, editor input, shortcuts, IME, and timer interaction are suppressed and focus redirects to the topmost one.

## Feature rules
- Chrome state (timer, Focus Mode, dialogs, popups, menu checks) is per-window presentation; none enters Project, session, FDX, or command data.
- Every enabled application-owned action reaches `dispatch_command`; widgets never mutate the session directly.
- Menu and native accelerator ownership is singular; the active menu backend owns its shortcuts.
- Toolbar settings choose and order built-in items only; labels, graphics, and commands stay built in.
- Unknown toolbar IDs are omitted; missing, empty, or all-unknown arrays resolve to the default layout.
- Resolution never rewrites the raw arrays.
- The Views check is projected from root and mode; no view state is persisted.
- A successful template apply rebuilds the Elements draft from the document.
- Each Elements draft row records its original key; renames and deletes rewrite Enter/Tab targets in the draft before submit.
- Elements and selector windows are kit-built `CentralPanel` native immediate viewports with per-dialog appearance; unsupported viewport classes give value-free feedback and no embedded fallback.
- The Macros window is a kit-built native immediate viewport whose draft lives in `ElementWindowState`; while it is open `ElementWindowState::owns_input` is true, and document activation discards it.
- Elements and selector state is cleared on document activation and authorized root close.
- The command palette runs only menu-catalog activations: it snapshots labels and availability when it opens, and on run it closes, restores editor focus, then enqueues the activation in `PendingDesktopCommands`.
- While the palette is open `AppCommandAvailability::command_palette_open` disables every command except its toggle, File Close and Quit, and the in-window accelerator pass consumes only the toggle.
- The Navigator is a left `egui::Panel` shown before the central panel in the Script root only; it reads scenes from `StoryMapProjectionState::snapshot` and navigates with `Command::EditorSelectionSet`.
- The Preferences overlay holds no draft: it diffs one frame's control values against the store and applies each difference through its existing command or setter. While it is open `AppCommandAvailability::preferences_open` leaves only its toggle, the commands it issues, File Close and Quit enabled.
- Diagnostics exist only under `--dev`, show timings only, and never gate behavior.

## Decisions
- One typed dispatcher for all actions — availability and routing are decided once, whatever the source.
- Toolbar resolved once at startup — per-frame work is availability only.
- Dialogs are application-modal over native viewports, not OS modal — the editor stays painted while input is locked.
