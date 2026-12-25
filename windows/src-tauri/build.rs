use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=MEPASTE_RELEASE_VERSION");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| manifest_dir.clone());

    let plist_path = repo_root.join("Resources").join("Info.plist");
    if plist_path.exists() {
        println!("cargo:rerun-if-changed={}", plist_path.display());
    }

    emit_git_rerun_hints(&repo_root);

    let git_sha = resolve_git_short_sha(&repo_root).unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=MEPASTE_GIT_SHA={git_sha}");

    let plist_version = read_plist_short_version(&plist_path);
    if let Some(ref version) = plist_version {
        println!("cargo:rustc-env=MEPASTE_PLIST_VERSION={version}");
    }

    let release_version = env::var("MEPASTE_RELEASE_VERSION")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    if let Some(ref rv) = release_version {
        println!("cargo:rustc-env=MEPASTE_RELEASE_VERSION={rv}");
    }

    // Stamp Windows PE FileVersion/ProductVersion from MEPASTE_RELEASE_VERSION or Info.plist.
    // tauri-build reads `TAURI_CONFIG` and merges it over `tauri.conf.json` before invoking winres.
    let pe_version = resolve_pe_semver(release_version.as_deref(), plist_version.as_deref());
    if let Some(ver) = pe_version {
        merge_tauri_config_version(&ver);
    }

    let windows = tauri_build::WindowsAttributes::new()
        .window_icon_path("icons/icon.ico")
        .static_vc_runtime(true);
    let attrs = tauri_build::Attributes::new().windows_attributes(windows);
    tauri_build::try_build(attrs).expect("failed to run tauri-build");
}

fn emit_git_rerun_hints(repo_root: &Path) {
    let git_dir = resolve_git_dir(repo_root);
    let Some(git_dir) = git_dir else {
        return;
    };
    let head_path = git_dir.join("HEAD");
    if !head_path.exists() {
        return;
    }
    println!("cargo:rerun-if-changed={}", head_path.display());
    if let Ok(head_contents) = fs::read_to_string(&head_path) {
        if let Some(ref_rel) = head_contents.trim().strip_prefix("ref: ") {
            let ref_path = git_dir.join(ref_rel.trim());
            if ref_path.exists() {
                println!("cargo:rerun-if-changed={}", ref_path.display());
            }
        }
    }
}

fn resolve_git_dir(repo_root: &Path) -> Option<PathBuf> {
    let dot_git = repo_root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    if dot_git.is_file() {
        let content = fs::read_to_string(&dot_git).ok()?;
        let gitdir = content.trim().strip_prefix("gitdir:")?.trim();
        let path = PathBuf::from(gitdir);
        return Some(if path.is_absolute() {
            path
        } else {
            repo_root.join(path)
        });
    }
    None
}

fn resolve_git_short_sha(repo_root: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let sha = String::from_utf8(output.stdout).ok()?.trim().to_string();
    if sha.is_empty() {
        None
    } else {
        Some(sha)
    }
}

fn read_plist_short_version(plist_path: &Path) -> Option<String> {
    let content = fs::read_to_string(plist_path).ok()?;
    let key_marker = "<key>CFBundleShortVersionString</key>";
    let after_key = content.split_once(key_marker)?.1;
    let after_string_open = after_key.split_once("<string>")?.1;
    let version = after_string_open.split_once("</string>")?.0.trim();
    if version.is_empty() {
        None
    } else {
        Some(version.to_string())
    }
}

fn resolve_pe_semver(release_version: Option<&str>, plist_version: Option<&str>) -> Option<String> {
    if let Some(rv) = release_version {
        let stripped = rv.strip_prefix('v').unwrap_or(rv).trim();
        if is_semver_triplet(stripped) {
            return Some(stripped.to_string());
        }
    }
    if let Some(pv) = plist_version {
        let trimmed = pv.trim();
        if is_semver_triplet(trimmed) {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn is_semver_triplet(s: &str) -> bool {
    let core = s.split('-').next().unwrap_or(s);
    let mut parts = core.split('.');
    let Some(a) = parts.next() else { return false };
    let Some(b) = parts.next() else { return false };
    let Some(c) = parts.next() else { return false };
    parts.next().is_none()
        && a.parse::<u16>().is_ok()
        && b.parse::<u16>().is_ok()
        && c.parse::<u16>().is_ok()
}

fn merge_tauri_config_version(version: &str) {
    let merged = match env::var("TAURI_CONFIG") {
        Ok(existing) if !existing.trim().is_empty() => {
            let trimmed = existing.trim();
            if let Some(inner) = trimmed.strip_prefix('{') {
                let inner_trimmed = inner.trim();
                if inner_trimmed == "}" || inner_trimmed.is_empty() {
                    format!("{{\"version\":\"{version}\"}}")
                } else {
                    format!("{{\"version\":\"{version}\",{inner_trimmed}")
                }
            } else {
                format!("{{\"version\":\"{version}\"}}")
            }
        }
        _ => format!("{{\"version\":\"{version}\"}}"),
    };
    env::set_var("TAURI_CONFIG", merged);
}
