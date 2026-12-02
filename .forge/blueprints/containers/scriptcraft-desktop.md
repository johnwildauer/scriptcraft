# Container Blueprint: ScriptCraft Desktop

## Boundary
- Desktop app `apps/scriptcraft`: the one runnable, one-writer local process. Users open and edit screenplays in Body, Title Page, and Beat Board windows.
- Inputs: `.fdx` and `.fdxt` files, keyboard/pointer/IME, typed commands. Outputs: FDX, PDF, plain text, Fountain, print.
- Inside: window coordination, input adaptation, host effects. Outside (headless crates): model, session, FDX, layout, export, commands.

## Runtime
- **Stack:** Rust, eframe/egui 0.38 with target-gated native adapters in `apps/scriptcraft/src/platform/`.
- **Build/package:** macOS `packaging/macos/package.sh` with `packaging/macos/Info.plist` builds an arm64 `.app` and compressed DMG with SHA-256 sidecar; ad-hoc signed, not notarized. Windows `packaging/windows-x64/package.ps1` builds a portable x64 ZIP with checksum.
- **Distribution:** Local artifacts only; no installer, notarization, or file-association registration on Windows. Packaging leaves unrelated build output untouched.
- **Config/settings:** One global settings file, see [User Settings](../components/user-settings.md). `--reset-settings` restores defaults at startup (`apps/scriptcraft/src/app/startup.rs`). `--gallery` opens the chrome gallery window beside the app. No credentials or service config.
- **Key dependencies:** `eframe =0.38.0` (default features off; `accesskit`, `clipboard`, `default_fonts`, `wayland`, `wgpu`, `x11`; `system_fonts` off so egui never substitutes host fonts), `serde =1.0.229`, `toml =1.2.1`, `directories` 6.x, `ab_glyph =0.2.32`, `font-kit =0.14.3`, `ttf-parser =0.25.1`; macOS `objc2*` and `block2 =0.6.2`, Windows `windows =0.62.2`, Linux `winit =0.30.13` (restores winit default features). See `apps/scriptcraft/Cargo.toml`.

## Composition
- [Document model](../components/document-model.md) — semantic content, formatted runs, preservation
- [Editing session](../components/editing-session.md) — edits, history, native storage
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — FDX/FDXT read, write, verify
- [Layout and pagination](../components/layout-and-pagination.md) — canonical geometry
- [Command contract](../components/command-contract.md) — typed activations, headless executor
- [Desktop adapters](../components/desktop-adapters.md) — presentation, input ownership, host effects
- [Chrome design system](../components/chrome-design-system.md) — tokens, palettes, typeface, kit
- [User Settings](../components/user-settings.md) — global preferences
- [Exports and print](../features/exports-and-print.md) — bounded PDF/text/print output (no export component)

## Contracts
- Every enabled user action is a typed command through one dispatcher that rechecks availability.
- Host APIs (paths, dialogs, clipboard, window ops, print, notifications) live only in `apps/scriptcraft/src/platform/` and desktop adapters; headless crates never touch GUI or native handles.
- Body and Title Page share one session per process; each process has its own document and lifetime.
- Two document types: FDX (Editor role) and FDXT (Viewer role, source never writable), each by extension fallback only; no UTI, `LSItemContentTypes`, or `NSDocumentClass`.
- Both types use Alternate handler rank; the app never claims the default.
- Runtime resources (Courier Prime, Inter, Material Symbols, built-in FDXT templates) are embedded; lookup is independent of CWD and repository paths.
- The macOS bundle and the Windows ZIP carry license records for Courier Prime, Inter and Material Symbols; the macOS bundle has no Cargo runtime dependency. Packaging output stays under the packaging artifact root.
- Diagnostics are bounded and omit screenplay payloads and unneeded paths.
- Packaging asserts the plist declarations, arm64 executable, and ad-hoc signature before creating the DMG.

## Decisions
- Packaging is not a separate container — it is a delivery adapter around the one runnable target, with no runtime behavior of its own.
- Extension fallback instead of UTIs — keeps the app an alternate handler and avoids claiming file types system-wide.
- Templates embedded at compile time — relocated bundles and portable ZIPs need no resource directory.
