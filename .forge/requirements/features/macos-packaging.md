# Requirements: macOS Packaging

## Purpose
A repeatable source-owned path produces a macOS app and disk image the writer can run and share for review. Covers the artifact only, not the complete platform support matrix.

## Requirements

### App and disk image
- **REQ-PKG-001:** The writer can double-click a ScriptCraft app with its own name and icon, with no Cargo or repository checkout needed.
- **REQ-PKG-002:** The writer can install the app from a compressed disk image offering the app and an Applications shortcut.
- **REQ-PKG-003:** The app shows its bundle icon in Finder and Dock through startup and document open.
- **REQ-PKG-004:** The writer can open `.fdx` and `.fdxt` files from Finder or Dock. The app is eligible as an alternate handler and does not take over the default for either type.
- **REQ-PKG-005:** The app runs relocated, with fonts and built-in templates embedded and font licenses included.
- **REQ-PKG-006:** The packaging command leaves unrelated build output untouched and gives a version-named disk image with a checksum.

## Non-goals
- Developer ID signing, notarization, installer, updater, sandboxing.
- Windows packaging.

## Constraints
- The app is ad-hoc signed, not notarized. Recipients may see a Gatekeeper warning.
- Rust dependency license review is a separate gate before broader distribution.

Code: `packaging/macos/package.sh`
