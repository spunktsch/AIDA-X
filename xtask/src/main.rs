//! `cargo xtask bundle aidadx_plugin --release` builds the plugin cdylib + standalone binary
//! and lays them out under `target/bundled/`:
//! - `AIDA-X.clap` and `AIDA-X.vst3`
//! - `AIDA-X` (Linux), `AIDA-X.exe` (Windows), or `AIDA-X.app` (macOS, complete with
//!   `NSMicrophoneUsageDescription` in `Info.plist` and `com.apple.security.device.audio-input`
//!   in `Entitlements.plist`, `TICKET-010`).
//!
//! This wraps `nih_plug_xtask::{build, bundle}` instead of calling `nih_plug_xtask::main()`
//! because the latter locates the workspace as the *outermost* ancestor directory containing
//! a `Cargo.toml`. That breaks for checkouts nested inside another Cargo project (e.g. git
//! worktrees under `.claude/worktrees/` of the main checkout), where it would silently build
//! and bundle the outer project instead. Here the workspace root is this crate's parent.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

const USAGE: &str = "Usage:
  cargo xtask bundle <package> [cargo build args]
  cargo xtask bundle -p <package1> -p <package2> ... [cargo build args]

Example: cargo xtask bundle aidadx_plugin --release";

fn main() -> Result<()> {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in a workspace subdirectory");
    std::env::set_current_dir(workspace_root)
        .with_context(|| format!("Could not change to '{}'", workspace_root.display()))?;

    let metadata = cargo_metadata::MetadataCommand::new()
        .manifest_path("./Cargo.toml")
        .no_deps()
        .exec()
        .context("Could not run `cargo metadata`")?;
    let target_dir = metadata.target_directory.as_std_path();

    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("bundle") => {
            let (packages, other_args) = split_bundle_args(args)?;
            nih_plug_xtask::build(&packages, &other_args)?;
            for package in &packages {
                nih_plug_xtask::bundle(target_dir, package, &other_args, false)?;
                if package == "aidadx_plugin" {
                    let app_bundle = target_dir.join("bundled").join("AIDA-X.app");
                    if app_bundle.is_dir() {
                        patch_macos_standalone_app_bundle(&app_bundle)?;
                    }
                }
            }
            Ok(())
        }
        Some(command) => bail!("Unknown command '{command}'\n\n{USAGE}"),
        None => bail!("Missing command name\n\n{USAGE}"),
    }
}

/// Writes canonical `Info.plist` (with `NSMicrophoneUsageDescription`) and `Entitlements.plist`
/// (with `com.apple.security.device.audio-input`) into `AIDA-X.app/Contents/` and ad-hoc signs
/// with `--entitlements` when `codesign` is available on macOS (`TICKET-010`).
fn patch_macos_standalone_app_bundle(app_bundle: &Path) -> Result<()> {
    let contents = app_bundle.join("Contents");
    fs::create_dir_all(&contents)
        .with_context(|| format!("Could not create '{}'", contents.display()))?;

    let info_plist_path = contents.join("Info.plist");
    fs::write(&info_plist_path, macos_standalone_info_plist())
        .with_context(|| format!("Could not write '{}'", info_plist_path.display()))?;

    let entitlements_path = app_bundle.with_extension("entitlements.plist");
    fs::write(&entitlements_path, macos_standalone_entitlements_plist())
        .with_context(|| format!("Could not write '{}'", entitlements_path.display()))?;

    if cfg!(target_os = "macos") {
        let status = Command::new("codesign")
            .arg("--force")
            .arg("--sign")
            .arg("-")
            .arg("--entitlements")
            .arg(&entitlements_path)
            .arg(app_bundle)
            .status();
        if !matches!(status, Ok(s) if s.success()) {
            eprintln!(
                "WARNING: Could not re-sign '{}' with audio-input entitlements",
                app_bundle.display()
            );
        }
    }

    Ok(())
}

fn macos_standalone_info_plist() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
  <dict>
    <key>CFBundleExecutable</key>
    <string>AIDA-X</string>
    <key>CFBundleIdentifier</key>
    <string>cc.aidadsp.AIDA-X</string>
    <key>CFBundleName</key>
    <string>AIDA-X</string>
    <key>CFBundleDisplayName</key>
    <string>AIDA-X Standalone v1.2.0</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleSignature</key>
    <string>????</string>
    <key>CFBundleShortVersionString</key>
    <string>1.2.0</string>
    <key>CFBundleVersion</key>
    <string>1.2.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSMicrophoneUsageDescription</key>
    <string>AIDA-X requires audio input access to process live guitar and audio interface signals through the neural amplifier.</string>
  </dict>
</plist>
"#
}

fn macos_standalone_entitlements_plist() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
  <dict>
    <key>com.apple.security.device.audio-input</key>
    <true/>
  </dict>
</plist>
"#
}

/// `bundle foo --release` or `bundle -p foo -p bar --release`, as in `nih_plug_xtask`.
fn split_bundle_args(args: impl Iterator<Item = String>) -> Result<(Vec<String>, Vec<String>)> {
    let mut args = args.peekable();
    let mut packages = Vec::new();
    if let Some(first) = args.next_if(|a| !a.starts_with('-')) {
        packages.push(first);
    } else {
        while args.next_if(|a| a == "-p" || a == "--package").is_some() {
            match args.next() {
                Some(package) => packages.push(package),
                None => bail!("Missing package name after '-p'\n\n{USAGE}"),
            }
        }
    }
    if packages.is_empty() {
        bail!("Missing package name\n\n{USAGE}");
    }
    Ok((packages, args.collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_standalone_plists_include_mic_usage_and_audio_input_entitlement() {
        let info = macos_standalone_info_plist();
        assert!(info.contains("<key>NSMicrophoneUsageDescription</key>"));
        assert!(info.contains("AIDA-X Standalone v1.2.0"));
        assert!(info.contains("<string>1.2.0</string>"));
        assert!(info.contains("cc.aidadsp.AIDA-X"));

        let ent = macos_standalone_entitlements_plist();
        assert!(ent.contains("<key>com.apple.security.device.audio-input</key>"));
        assert!(ent.contains("<true/>"));
    }
}
