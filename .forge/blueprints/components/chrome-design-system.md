# Component Blueprint: Chrome Design System

## Responsibility
Owns every colour, scale and typeface the application chrome uses, and the kit of controls built on them. Every chrome surface consumes it through `ApplicationPalette` and `egui::Visuals`; the gallery consumes it directly.

## Code
- `apps/scriptcraft/src/chrome/tokens.rs` — `Tokens` per appearance: 12-step neutral ramp, semantic `Colors`, spacing, radius, type, size, stroke, shadow and motion scales; chrome typeface.
- `apps/scriptcraft/src/chrome/theme.rs` — appearance resolution, surface palettes, the one writer of `egui::Visuals`.
- `apps/scriptcraft/src/chrome/kit.rs` — token-styled controls: button, icon button, toolbar item, toolbar group, toolbar select, list row, text field, segmented control, menu (with context menu, rows, separator, submenu), popover, modal, checkbox, slider, form row, section header, dialog frame, well, footer, text.
- `apps/scriptcraft/src/chrome/gallery.rs` — `--gallery` window: token sheet and every kit control in every state.
- Entry points: `Tokens::new`, `Typeface::register`, `Typeface::chrome`, `theme::configure_appearance`, `theme::resolved_appearance`, `ApplicationPalette::for_appearance`.

## Contracts
- **Invariants:**
  - Colour flows one way: `Tokens` → `ApplicationPalette` → `egui::Visuals`. No palette value is derived from `Visuals`.
  - Chrome greys come from the neutral ramp; step 0 is the far background end and step 11 the text end in every appearance.
  - `ToolbarPalette`, `StatusPalette`, `ControlPalette`, `OverlayPalette`, `FeedbackPalette` and the workspace background hold token values only.
  - Content palettes hold their own literals and stay outside the ramp: `PagePalette`, `BeatPaintPalette`, and the Story Map lane, separator and scene-caret colours.
  - Toolbar geometry (tile height, toolbar height, minimum tile width) is constants in `chrome/kit.rs`; `chrome/toolbar.rs` paints nothing itself.
  - Kit controls take `&Tokens`; they never read `egui::Visuals` or a `theme` palette.
  - Chrome text is bundled Inter: weight 400 leads egui's proportional family, weight 600 is the `Typeface::chrome().strong` family, both falling back to egui's bundled fonts. Sub-pixel positioning is on everywhere; hinting is on only on Windows.
- **Interfaces:** `configure_appearance(ctx, mode, currently_applied)` installs both theme visuals when the mode or resolved theme changes and returns the resolved theme, the applied state and the active `ApplicationPalette`; each native viewport tracks its applied state in an `AppearanceApplications` slot keyed by `AppearanceContext`. `ScriptCraftApp::tokens` holds the root viewport's `Tokens`, rebuilt when the resolved appearance changes; kit surfaces in the root viewport read it. Native-viewport dialogs built on the kit receive a clone of it.
- **Must not:** persist the appearance choice ([User Settings](user-settings.md)), read settings, or paint document content.

## Decisions
- Semantic tokens index one ramp — one edit retunes every surface.
- Surface palettes keep their shapes over tokens — hand-painted surfaces and kit-built ones share colours.
- Inter is bundled, not a host font — chrome metrics are identical on every OS and `system_fonts` stays off.
- The gallery ships behind a flag — a control is reviewed there before a surface adopts it.
