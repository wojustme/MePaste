/// Application version formatting with exact parity to macOS `AppVersion.swift`.
///
/// - Official CI release builds set `release_version` to the exact Git tag (`vX.Y.Z`).
/// - Local / non-release builds format as `dev-<short-sha>` (or `dev-unknown` if unavailable).
pub struct AppVersion;

impl AppVersion {
    /// Resolves the display version string from a git short commit ID and optional release version tag.
    pub fn resolve(commit_id: &str, release_version: Option<&str>) -> String {
        if let Some(version) = release_version.map(str::trim).filter(|v| !v.is_empty()) {
            return version.to_string();
        }
        let commit = commit_id.trim();
        let commit = if commit.is_empty() { "unknown" } else { commit };
        format!("dev-{commit}")
    }

    /// Validates that an official GitHub Release tag (`vX.Y.Z`) matches the app version (`X.Y.Z`).
    pub fn validate_release_tag(app_version: &str, release_tag: &str) -> Result<String, String> {
        let app_version = app_version.trim();
        let release_tag = release_tag.trim();
        let expected = format!("v{app_version}");
        if app_version.is_empty() || release_tag != expected {
            return Err(format!(
                "Release tag '{release_tag}' must match app version '{app_version}' (expected '{expected}')."
            ));
        }
        Ok(expected)
    }
}
