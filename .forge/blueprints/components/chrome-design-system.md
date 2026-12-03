# Component Blueprint: Chrome Design System

## Responsibility
Owns every colour, scale and typeface the application chrome uses, and the kit of controls built on them. Every chrome surface consumes it through `ApplicationPalette` and `egui::Visuals`; the gallery consumes it directly.

## Code
- `apps/scriptcraft/src/chrome/theme_specs.rs` — `ThemeSpec`: one function per appearance holding its 12-step neutral ramp, semantic `Colors`, page, beat and ruler palettes and Story Map lane colours.
- `apps/scriptcraft/src/chrome/tokens.rs` — `Tokens` per appearance: ramp and `Colors` from the spec, plus spacing, radius, type, size, stroke, shadow and motion scales; chrome typeface.
- `apps/scriptcraft/src/chrome/theme.rs` — appearance resolution, surface palettes, the one writer of `egui::Visuals`.
- `apps/scriptcraft/src/chrome/kit.rs` — token-styled controls: button, icon button, toolbar item, toolbar group, toolbar select, select, select menu, list row, text field, color field, color picker, stepper field, segmented control, menu (with context menu, rows, separator, submenu, menu swatch grid, row swatch), popover, modal, checkbox, slider, form row, section header, dialog frame, well, footer, text.
- `apps/scriptcraft/src/chrome/gallery.rs` — `--gallery` window: token sheet and every kit control in every state.
- Entry points: `ThemeSpec::for_appearance`, `Tokens::new`, `Typeface::register`, `Typeface::chrome`, `theme::configure_appearance`, `theme::resolved_appearance`, `ApplicationPalette::for_appearance`.

## Contracts
- **Invariants:**
  - Colour flows one way: `ThemeSpec` → `Tokens` and `ApplicationPalette` → `egui::Visuals`. No palette value is derived from `Visuals`.
  - `chrome/theme_specs.rs` is the only place `tokens.rs` and `theme.rs` get per-appearance colour values; neither file branches on appearance to pick a colour literal.
  - Chrome greys come from the neutral ramp; step 0 is the far background end and step 11 the text end in every appearance.
  - `ToolbarPalette`, `StatusPalette`, `ControlPalette`, `OverlayPalette`, `FeedbackPalette` and the workspace background hold token values only.
  - Content palettes hold their own literals in the spec and stay outside the ramp: `PagePalette`, `BeatPaintPalette`, `RulerPalette`, and the Story Map lane and separator colours. The Story Map scene caret is the `focus` token.
  - Toolbar geometry (tile height, toolbar height, minimum tile width) is constants in `chrome/kit.rs`; `chrome/toolbar.rs` paints nothing itself.
  - Kit controls take `&Tokens`; they never read `egui::Visuals` or a `theme` palette.
  - Chrome text is bundled Inter: weight 400 leads egui's proportional family, weight 600 is the `Typeface::chrome().strong` family, both falling back to egui's bundled fonts. Sub-pixel positioning is on everywhere; hinting is on only on Windows.
- **Interfaces:** `configure_appearance(ctx, mode, currently_applied)` installs both theme visuals when the mode or resolved theme changes and returns the resolved theme, the applied state and the active `ApplicationPalette`; each native viewport tracks its applied state in an `AppearanceApplications` slot keyed by `AppearanceContext`. `ScriptCraftApp::tokens` holds the root viewport's `Tokens`, rebuilt when the resolved appearance changes; kit surfaces in the root viewport read it. Native-viewport dialogs built on the kit receive a clone of it.
- **Must not:** persist the appearance choice ([User Settings](user-settings.md)), read settings, or paint document content.

## Decisions
- Semantic tokens index one ramp — one edit retunes every surface.
- Surface palettes keep their shapes over tokens — hand-painted surfaces and kit-built ones share colours.
- Inter is bundled, not a host font — chrome metrics are identical on every OS and `system_fonts` stays off.
- Each appearance is one fully written-out block — a new theme is one new block plus its `ResolvedAppearance` arm and mode wiring.
- The gallery ships behind a flag — a control is reviewed there before a surface adopts it.
