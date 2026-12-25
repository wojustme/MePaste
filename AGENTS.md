# Repository Guidelines

## Project Structure & Module Organization

MePaste is a cross-platform clipboard history app supporting macOS (native Swift + Swift Package Manager) and Windows (Rust + Tauri v2 + React/TypeScript portable `.exe`).

macOS source code lives under `Sources/MePaste/`:

- `App/` contains app lifecycle, shared state, windows, and the history panel controller.
- `Views/` contains SwiftUI and AppKit-backed UI components.
- `Models/` defines clipboard records, hot keys, and retention policy types.
- `Services/` contains clipboard monitoring, persistence, launch-at-login, and global hot key logic.
- `Resources/` stores `Info.plist` (shared version source of truth) and app icon assets.
- `scripts/` contains macOS packaging and release helpers.
- `docs/releases/` stores per-tag GitHub Release notes.

macOS regression tests live in `Tests/MePasteTests/` and run through the SwiftPM `MePasteTests` target.

Windows source code lives under `windows/`:

- `windows/crates/mepaste-core/` contains the cross-platform Rust core crate (models, `history.json` persistence, search, retention, plain text conversion, privacy rules, direct-paste guard, version formatting, and platform traits).
- `windows/src-tauri/` contains the Tauri v2 shell, system tray, IPC commands, `build.rs` version/PE stamping, icons, and Win32 platform implementation (`src/platform/windows_impl.rs` with `stub_impl.rs` for non-Windows `cargo check`/`cargo test`).
- `windows/src/` contains the React + TypeScript + Vite frontend (bottom-anchored History panel and 4-tab Settings window) plus Vitest tests.
- `windows/scripts/` contains Windows build and release packaging helpers (`build-windows-release.ps1`).

CI and release automation live in `.github/workflows/ci.yml` and `.github/workflows/release.yml`.

## Build, Test, and Development Commands

### macOS

- `swift build` builds the debug executable and catches compile errors.
- `swift test` runs the automated regression tests using isolated temporary data and pasteboards.
- `swift run MePaste` builds and launches the local app.
- `swift package clean` clears SwiftPM build artifacts when module caches become stale.
- `./scripts/build-app.sh` creates a Universal 2 `.app` bundle in `build/`.
- `./scripts/build-dmg.sh` packages `build/MePaste.app` into `build/MePaste.dmg`.
- `./scripts/prepare-release.sh 0.0.x` builds macOS release assets and SHA-256 files in `build/release/`.

If sandboxed tools cannot write Swift compiler caches, rerun the same build command with the required local permission rather than changing project paths.

### Windows

- `cargo test --manifest-path windows/crates/mepaste-core/Cargo.toml` runs Rust core unit tests (works on both macOS and Windows).
- `cargo test --manifest-path windows/src-tauri/Cargo.toml` runs Tauri shell tests (uses stub platform implementation off Windows).
- `cd windows && npm ci && npm test` installs dependencies cleanly and runs Vitest frontend tests.
- `cd windows && npm run build` runs TypeScript type-checking and builds the Vite bundle into `windows/dist/`.
- `cargo build --manifest-path windows/src-tauri/Cargo.toml --release --features custom-protocol` compiles the standalone portable `MePaste.exe` on Windows (requires `windows/dist/`).
- `.\windows\scripts\build-windows-release.ps1` runs all Windows tests, builds the standalone portable `.exe`, verifies PE metadata, and writes `build/release/MePaste-v<version>-win-x64.exe` and `.sha256`.

## Coding Style & Naming Conventions

- **macOS (Swift)**: Use Swift 6 style with 4-space indentation. Keep UI code in `Views/`, app coordination in `App/`, and platform services in `Services/`. Prefer descriptive type names such as `HistoryPanelController`, `ClipboardMonitor`, and `RetentionPolicy`. Keep `@MainActor` on UI-facing model/controller types that mutate SwiftUI-observed state. Use small helper extensions for repeated platform checks or event handling rather than scattering magic numbers.
- **Windows (Rust & TypeScript)**: Keep platform-agnostic domain logic and serde IPC DTOs in `windows/crates/mepaste-core/`, Win32/Tauri integration in `windows/src-tauri/`, and UI components/hooks in `windows/src/`. Maintain strict behavioral and `history.json` schema parity with the macOS app.

## Testing Guidelines

- For macOS changes, run `swift build` and `swift test` at minimum. Tests cover search, selection, retention, clipboard formats, history compatibility, thumbnail caching, and build-version metadata. Manually verify user-facing behavior with `swift run MePaste`, especially global hot keys, clipboard writes, search, keyboard navigation, focus restoration, and settings persistence. Add tests to the existing SwiftPM test target and name them by behavior, for example `testMoveSelectionSkipsOutsideFilteredRecords`.
- For Windows changes, run `cargo test` in both `windows/crates/mepaste-core` and `windows/src-tauri`, plus `npm test` and `npm run build` in `windows/`. On Windows, verify the portable `.exe` via `.\windows\scripts\build-windows-release.ps1` and manually check tray behavior, global hot key (`Ctrl+Shift+V`), clipboard capture, direct paste, and settings persistence.
- PRs and pushes to `main` automatically run `.github/workflows/ci.yml` across `macos-15` and `windows-latest`.

## Commit & Pull Request Guidelines

History uses concise Conventional Commit-style messages: `fix: ...`, `feat: ...`, `chore: ...`, `ci: ...`, and `refactor: ...`. Keep commits scoped and user-visible when possible, for example `fix: restore focus after history panel dismissal`.

For PRs, include a short summary, validation steps, linked issues if any, and screenshots or screen recordings for UI changes. For releases, update `Resources/Info.plist`, add `docs/releases/vX.Y.Z.md`, create an annotated `vX.Y.Z` tag, and push it to trigger the Release workflow, which publishes both macOS (`MePaste-vX.Y.Z.dmg` + `.sha256`) and Windows (`MePaste-vX.Y.Z-win-x64.exe` + `.sha256`) assets in a single GitHub Release.
