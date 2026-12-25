# Code Submission and Release Process

This document records the repository workflow used to commit code, push `main`, create a version tag, and publish a unified cross-platform GitHub Release (macOS `.dmg` + Windows portable `.exe`).

## 1. Review Current Changes

Start from the repository root and inspect the working tree before staging anything.

```bash
git status --short --branch
git diff --stat
git diff --
```

Confirm the diff belongs to the intended release. If there are unrelated files, stage only the files that are part of the release.

## 2. Update Version and Release Notes

`Resources/Info.plist` is the single version source of truth for both macOS and Windows builds. For a new version such as `v0.0.9`, update:

- `Resources/Info.plist`
  - `CFBundleShortVersionString`: `0.0.9`
  - `CFBundleVersion`: `9`
- `docs/releases/v0.0.9.md`
  - Include short user-facing notes.
  - Mention fixes, improvements, and any behavior changes across macOS and Windows.

The GitHub Actions release workflow reads `docs/releases/${tag}.md` and uses it as the Release body.

The runtime version label is stamped separately from the build configuration on both platforms:

- Local builds (including optimized APP/DMG builds on macOS and local portable `.exe` builds on Windows) and PR CI builds display `dev-<short commit ID>`.
- GitHub Actions tag builds display the exact release tag (for example, `v0.0.9`):
  - macOS stamps `MePasteReleaseVersion` in the packaged `Info.plist`.
  - Windows passes `MEPASTE_RELEASE_VERSION` into `windows/src-tauri/build.rs` and stamps Windows PE `FileVersion`/`ProductVersion` from `Resources/Info.plist`.
- The tag must equal `v` plus `CFBundleShortVersionString`. Both packaging scripts and CI verify this before building and publishing.
- Commit SHAs are embedded at build time (SwiftPM build plugin on macOS, `build.rs` on Windows), so moved/installed local binaries do not depend on the source checkout or Git at runtime.

## 3. Validate Locally

### macOS Validation

Run a build and test suite before committing:

```bash
swift build
swift test
```

If SwiftPM reports stale module cache paths, run:

```bash
swift package clean
swift build
```

For GUI behavior changes, also launch and manually verify:

```bash
swift run MePaste
```

For local packaging verification, run `./scripts/build-dmg.sh`. It rebuilds the app before packaging instead of reusing an old bundle. `./scripts/prepare-release.sh` also uses this path; an explicit version argument must match `Info.plist`. A local release rehearsal still displays a development version in the menu.

### Windows Validation

On macOS or Windows, you can run the Rust unit tests and frontend tests/build:

```bash
cargo test --manifest-path windows/crates/mepaste-core/Cargo.toml
cargo test --manifest-path windows/src-tauri/Cargo.toml
cd windows && npm ci && npm test && npm run build
```

On Windows, run the full portable release rehearsal script (runs Rust tests, frontend `npm ci` / `npm test` / `npm run build`, compiles standalone `MePaste.exe`, verifies PE version metadata, and writes `build/release/MePaste-v<version>-win-x64.exe` + `.sha256`):

```powershell
.\windows\scripts\build-windows-release.ps1
```

Passing `-Version` must match `Resources/Info.plist`. Local runs leave `MEPASTE_RELEASE_VERSION` unset so the binary reports `dev-<short commit ID>`.

Pushes and pull requests to `main` also run `.github/workflows/ci.yml`, which automatically validates macOS (`swift build` + `swift test`) and Windows (`build-windows-release.ps1` end-to-end).

## 4. Stage and Commit

Stage explicit files only:

```bash
git add Resources/Info.plist \
  Sources/MePaste/App/AppModel.swift \
  Sources/MePaste/App/HistoryPanelController.swift \
  docs/releases/v0.0.9.md
```

Use concise Conventional Commit-style messages:

```bash
git commit -m "fix: restore focus after history panel dismissal"
```

Common prefixes in this repository include `fix:`, `feat:`, `chore:`, `ci:`, and `refactor:`.

## 5. Sync, Push, and Tag

Fetch tags first to avoid duplicating a remote tag:

```bash
git fetch origin --tags
git tag --list
git push origin main
```

Create an annotated tag matching the app version:

```bash
git tag -a v0.0.9 -m "MePaste v0.0.9"
git push origin v0.0.9
```

Pushing the tag triggers `.github/workflows/release.yml`, which runs `build-macos` (`macos-15`) and `build-windows` (`windows-latest`) in parallel, verifies checksums, and publishes one unified GitHub Release via the `release` job.

## 6. Verify GitHub Release

Check that the Release workflow completed successfully:

```bash
curl -sS 'https://api.github.com/repos/wojustme/MePaste/actions/runs?per_page=5'
```

Then verify the release and uploaded assets:

```bash
curl -sS 'https://api.github.com/repos/wojustme/MePaste/releases/tags/v0.0.9'
```

A successful release should include all four assets:

- `MePaste-v0.0.9.dmg`
- `MePaste-v0.0.9.dmg.sha256`
- `MePaste-v0.0.9-win-x64.exe`
- `MePaste-v0.0.9-win-x64.exe.sha256`
- Release body copied from `docs/releases/v0.0.9.md`

## 7. Final Sanity Check

Confirm the local branch is clean and aligned with the remote:

```bash
git status --short --branch
git log --oneline --decorate -4
git tag -n --list v0.0.9
```

Expected result: `main` matches `origin/main`, the release tag points at `HEAD`, and the working tree has no unintended changes.
