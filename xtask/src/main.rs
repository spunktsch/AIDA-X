//! `cargo xtask bundle aidadx_plugin --release` builds the plugin cdylib + standalone binary
//! and lays them out under `target/bundled/`:
//! - `AIDA-X.clap` and `AIDA-X.vst3`
//! - `AIDA-X.lv2` (`AIDA-X_dsp.{so,dylib,dll}`, `AIDA-X_ui.{so,dylib,dll}`, `manifest.ttl`,
//!   `AIDA-X_dsp.ttl`, `AIDA-X_ui.ttl`, `TICKET-009`)
//! - `AIDA-X.component` (macOS Audio Unit v2 bundle with `Info.plist`, `PkgInfo`, and
//!   `Contents/MacOS/AIDA-X`, `TICKET-009`)
//! - `AIDA-X` (Linux), `AIDA-X.exe` (Windows), or `AIDA-X.app` (macOS, complete with
//!   `NSMicrophoneUsageDescription` in `Info.plist` and `com.apple.security.device.audio-input`
//!   in `Entitlements.plist`, `TICKET-010`).
//!
//! This wraps `nih_plug_xtask::{build, bundle}` instead of calling `nih_plug_xtask::main()`
//! because the latter locates the workspace as the *outermost* ancestor directory containing
//! a `Cargo.toml`. That breaks for checkouts nested inside another Cargo project (e.g. git
//! worktrees under `.claude/worktrees/` of the main checkout), where it would silently build
//! and bundle the outer project instead. Here the workspace root is this crate's parent.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use aidadx_core::pipeline::{ParameterIndex, PARAMETERS};
use anyhow::{bail, Context, Result};

const USAGE: &str = "Usage:
  cargo xtask bundle <package> [cargo build args]
  cargo xtask bundle -p <package1> -p <package2> ... [cargo build args]
  cargo xtask bundle-universal <package> [cargo build args]
  cargo xtask bundle-universal -p <package1> -p <package2> ... [cargo build args]

Examples:
  cargo xtask bundle aidadx_plugin --release
  cargo xtask bundle-universal aidadx_plugin --release";

const UNIVERSAL_MACOS_TARGETS: [&str; 2] = ["x86_64-apple-darwin", "aarch64-apple-darwin"];

const PLUGIN_NAME: &str = "AIDA-X";
const PLUGIN_BRAND: &str = "AIDA DSP";
const PLUGIN_CLAP_ID: &str = "cc.aidadsp.rt-neural-loader";
const PLUGIN_URI: &str = "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader";
const PLUGIN_UI_URI: &str = "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#DPF_UI";
const PLUGIN_STATE_JSON_URI: &str =
    "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#json";
const PLUGIN_STATE_CABINET_URI: &str =
    "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#cabinet";
const PLUGIN_MONO_GROUP_URI: &str =
    "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#portGroup_dpf_mono";
const PLUGIN_DESCRIPTION: &str = "Simple loader for neural models using RTNeural inference engine.";
const PLUGIN_HOMEPAGE: &str = "https://aidadsp.github.io/";
const PLUGIN_RELEASE_VERSION: &str = "1.2.0";
const PLUGIN_AU_VERSION_INT: u32 = 0x0001_0200; // 66048 (d_version(1, 2, 0))

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BundleTargetOs {
    LinuxOrUnix,
    MacOs,
    Windows,
}

impl BundleTargetOs {
    fn from_target_triple(triple: Option<&str>) -> Self {
        match triple {
            Some(t) if t.contains("windows") => Self::Windows,
            Some(t) if t.contains("apple-darwin") => Self::MacOs,
            Some(_) => Self::LinuxOrUnix,
            None => {
                if cfg!(target_os = "windows") {
                    Self::Windows
                } else if cfg!(target_os = "macos") {
                    Self::MacOs
                } else {
                    Self::LinuxOrUnix
                }
            }
        }
    }

    fn cdylib_filename(self, crate_name: &str) -> String {
        match self {
            Self::LinuxOrUnix => format!("lib{crate_name}.so"),
            Self::MacOs => format!("lib{crate_name}.dylib"),
            Self::Windows => format!("{crate_name}.dll"),
        }
    }

    fn lv2_shared_ext(self) -> &'static str {
        match self {
            Self::LinuxOrUnix => "so",
            Self::MacOs => "dylib",
            Self::Windows => "dll",
        }
    }

    fn lv2_ui_class(self) -> &'static str {
        match self {
            Self::LinuxOrUnix => "ui:X11UI",
            Self::MacOs => "ui:CocoaUI",
            Self::Windows => "ui:WindowsUI",
        }
    }
}

#[derive(Debug, Clone)]
struct ParsedCargoBuildOpts {
    target_triple: Option<String>,
    profile_dir: String,
    lv2_enabled: bool,
    au_enabled: bool,
    ui_enabled: bool,
}

impl ParsedCargoBuildOpts {
    fn parse(args: &[String]) -> Self {
        let mut target_triple = None;
        let mut profile_dir = "debug".to_owned();
        let mut no_default_features = false;
        let mut features: Vec<String> = Vec::new();

        let mut i = 0;
        while i < args.len() {
            let arg = args[i].as_str();
            if arg == "--release" || arg == "-r" {
                profile_dir = "release".to_owned();
            } else if arg == "--profile" {
                if let Some(p) = args.get(i + 1) {
                    profile_dir = if p == "dev" {
                        "debug".to_owned()
                    } else {
                        p.clone()
                    };
                    i += 1;
                }
            } else if let Some(p) = arg.strip_prefix("--profile=") {
                profile_dir = if p == "dev" {
                    "debug".to_owned()
                } else {
                    p.to_owned()
                };
            } else if arg == "--target" {
                if let Some(t) = args.get(i + 1) {
                    target_triple = Some(t.clone());
                    i += 1;
                }
            } else if let Some(t) = arg.strip_prefix("--target=") {
                target_triple = Some(t.to_owned());
            } else if arg == "--no-default-features" {
                no_default_features = true;
            } else if arg == "--features" || arg == "-F" {
                if let Some(f) = args.get(i + 1) {
                    features.extend(
                        f.split([',', ' '])
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                    );
                    i += 1;
                }
            } else if let Some(f) = arg.strip_prefix("--features=") {
                features.extend(
                    f.split([',', ' '])
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                );
            }
            i += 1;
        }

        let has_feat = |name: &str| features.iter().any(|f| f == name);
        let (lv2_enabled, au_enabled, ui_enabled) = if no_default_features {
            (
                has_feat("lv2"),
                has_feat("au"),
                has_feat("ui") || has_feat("standalone"),
            )
        } else {
            (true, true, true)
        };

        Self {
            target_triple,
            profile_dir,
            lv2_enabled,
            au_enabled,
            ui_enabled,
        }
    }

    fn cdylib_path(&self, target_dir: &Path, crate_name: &str) -> PathBuf {
        let os = BundleTargetOs::from_target_triple(self.target_triple.as_deref());
        let mut dir = target_dir.to_path_buf();
        if let Some(triple) = &self.target_triple {
            dir.push(triple);
        }
        dir.push(&self.profile_dir);
        dir.push(os.cdylib_filename(crate_name));
        dir
    }
}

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
    let runner = ProcessRunner;
    match args.next().as_deref() {
        Some("bundle") => {
            let (packages, other_args) = split_bundle_args(args)?;
            let build_opts = ParsedCargoBuildOpts::parse(&other_args);
            let target_os = BundleTargetOs::from_target_triple(build_opts.target_triple.as_deref());
            let normalized_args = normalize_profile_args(&other_args);

            nih_plug_xtask::build(&packages, &other_args)?;
            for package in &packages {
                nih_plug_xtask::bundle(target_dir, package, &normalized_args, false)?;
                if package == "aidadx_plugin" {
                    let bundled_dir = target_dir.join("bundled");
                    let cdylib = build_opts.cdylib_path(target_dir, "aidadx_plugin");

                    if build_opts.lv2_enabled && cdylib.is_file() {
                        let lv2_bundle = bundled_dir.join("AIDA-X.lv2");
                        bundle_lv2_plugin(
                            &[cdylib.as_path()],
                            &lv2_bundle,
                            target_os,
                            build_opts.ui_enabled,
                            &runner,
                        )?;
                        println!("Created a LV2 bundle at '{}'", lv2_bundle.display());
                    }

                    if target_os == BundleTargetOs::MacOs
                        && build_opts.au_enabled
                        && cdylib.is_file()
                    {
                        let au_bundle = bundled_dir.join("AIDA-X.component");
                        bundle_macos_au_component(&[cdylib.as_path()], &au_bundle, &runner)?;
                        println!("Created an AUv2 bundle at '{}'", au_bundle.display());
                    }

                    let app_bundle = bundled_dir.join("AIDA-X.app");
                    if app_bundle.is_dir() {
                        patch_macos_standalone_app_bundle(&app_bundle)?;
                    }
                }
            }
            Ok(())
        }
        Some("bundle-universal") => {
            let (packages, other_args) = split_bundle_args(args)?;
            reject_target_arg(&other_args)?;
            let build_opts = ParsedCargoBuildOpts::parse(&other_args);
            let normalized_args = normalize_profile_args(&other_args);

            for triple in UNIVERSAL_MACOS_TARGETS {
                let mut target_args = other_args.clone();
                target_args.push(format!("--target={triple}"));
                nih_plug_xtask::build(&packages, &target_args)?;
            }

            for package in &packages {
                nih_plug_xtask::bundle(target_dir, package, &normalized_args, true)?;
                if package == "aidadx_plugin" {
                    let bundled_dir = target_dir.join("bundled");
                    if build_opts.lv2_enabled || build_opts.au_enabled {
                        let cdylib_bufs =
                            resolve_universal_cdylibs(target_dir, &build_opts, "aidadx_plugin")?;
                        let cdylibs: Vec<&Path> =
                            cdylib_bufs.iter().map(PathBuf::as_path).collect();

                        if build_opts.lv2_enabled {
                            let lv2_bundle = bundled_dir.join("AIDA-X.lv2");
                            bundle_lv2_plugin(
                                &cdylibs,
                                &lv2_bundle,
                                BundleTargetOs::MacOs,
                                build_opts.ui_enabled,
                                &runner,
                            )?;
                            println!(
                                "Created a universal LV2 bundle at '{}'",
                                lv2_bundle.display()
                            );
                        }

                        if build_opts.au_enabled {
                            let au_bundle = bundled_dir.join("AIDA-X.component");
                            bundle_macos_au_component(&cdylibs, &au_bundle, &runner)?;
                            println!(
                                "Created a universal AUv2 bundle at '{}'",
                                au_bundle.display()
                            );
                        }
                    }

                    let app_bundle = bundled_dir.join("AIDA-X.app");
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

trait ToolRunner {
    fn run(&self, program: &str, args: &[&OsStr]) -> Result<()>;
}

struct ProcessRunner;

impl ToolRunner for ProcessRunner {
    fn run(&self, program: &str, args: &[&OsStr]) -> Result<()> {
        let status = Command::new(program)
            .args(args)
            .status()
            .with_context(|| format!("Failed to spawn '{program}'"))?;
        if !status.success() {
            bail!("'{program}' exited with status {status}");
        }
        Ok(())
    }
}

fn reject_target_arg(args: &[String]) -> Result<()> {
    for arg in args {
        if arg == "--target" || arg.starts_with("--target=") {
            bail!("'cargo xtask bundle-universal' is incompatible with the '{arg}' option.");
        }
    }
    Ok(())
}

/// Normalizes profile flags for `nih_plug_xtask::bundle`, which does not recognize `-r`
/// and maps `--profile dev` literally to `target/dev` instead of `target/debug`.
fn normalize_profile_args(args: &[String]) -> Vec<String> {
    let mut normalized = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-r" {
            normalized.push("--release".to_owned());
        } else if arg == "--profile" {
            if args.get(i + 1).map(String::as_str) == Some("dev") {
                normalized.push("--profile=debug".to_owned());
                i += 1;
            } else {
                normalized.push(args[i].clone());
            }
        } else if arg == "--profile=dev" {
            normalized.push("--profile=debug".to_owned());
        } else {
            normalized.push(args[i].clone());
        }
        i += 1;
    }
    normalized
}

fn resolve_universal_cdylibs(
    target_dir: &Path,
    build_opts: &ParsedCargoBuildOpts,
    crate_name: &str,
) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::with_capacity(UNIVERSAL_MACOS_TARGETS.len());
    let mut missing = Vec::new();
    for triple in UNIVERSAL_MACOS_TARGETS {
        let mut opts = build_opts.clone();
        opts.target_triple = Some(triple.to_owned());
        let path = opts.cdylib_path(target_dir, crate_name);
        if !path.is_file() {
            missing.push(path.clone());
        }
        paths.push(path);
    }
    if !missing.is_empty() {
        let formatted = missing
            .iter()
            .map(|p| format!("'{}'", p.display()))
            .collect::<Vec<_>>()
            .join(", ");
        bail!("Missing universal macOS cdylib(s): {formatted}");
    }
    Ok(paths)
}

fn install_binary(inputs: &[&Path], dst: &Path, runner: &impl ToolRunner) -> Result<()> {
    match inputs {
        [] => bail!("No input binaries provided for '{}'", dst.display()),
        [single] => {
            fs::copy(single, dst).with_context(|| {
                format!(
                    "Could not copy '{}' to '{}'",
                    single.display(),
                    dst.display()
                )
            })?;
            Ok(())
        }
        multiple => {
            if dst.exists() {
                fs::remove_file(dst)
                    .with_context(|| format!("Could not remove existing '{}'", dst.display()))?;
            }
            let mut args: Vec<&OsStr> = Vec::with_capacity(multiple.len() + 3);
            args.push(OsStr::new("-create"));
            args.push(OsStr::new("-output"));
            args.push(dst.as_os_str());
            for input in multiple {
                args.push(input.as_os_str());
            }
            runner
                .run("lipo", &args)
                .with_context(|| format!("Could not create universal binary '{}'", dst.display()))
        }
    }
}

/// Bundles `target/bundled/AIDA-X.lv2/` with DSP + UI binaries and DPF-compatible `.ttl` files.
fn bundle_lv2_plugin(
    cdylib_paths: &[&Path],
    lv2_dir: &Path,
    target_os: BundleTargetOs,
    include_ui: bool,
    runner: &impl ToolRunner,
) -> Result<()> {
    if lv2_dir.exists() {
        fs::remove_dir_all(lv2_dir)
            .with_context(|| format!("Could not clean '{}'", lv2_dir.display()))?;
    }
    fs::create_dir_all(lv2_dir)
        .with_context(|| format!("Could not create '{}'", lv2_dir.display()))?;

    let ext = target_os.lv2_shared_ext();
    let dsp_bin_name = format!("AIDA-X_dsp.{ext}");
    let ui_bin_name = format!("AIDA-X_ui.{ext}");

    let dsp_dst = lv2_dir.join(&dsp_bin_name);
    install_binary(cdylib_paths, &dsp_dst, runner)?;

    let ui_opt = if include_ui {
        let ui_dst = lv2_dir.join(&ui_bin_name);
        install_binary(cdylib_paths, &ui_dst, runner)?;
        Some((ui_bin_name.as_str(), target_os.lv2_ui_class()))
    } else {
        None
    };

    let (manifest_ttl, dsp_ttl, ui_ttl) = generate_lv2_ttls(&dsp_bin_name, ui_opt);
    fs::write(lv2_dir.join("manifest.ttl"), manifest_ttl)?;
    fs::write(lv2_dir.join("AIDA-X_dsp.ttl"), dsp_ttl)?;
    if let Some(ui_ttl_content) = ui_ttl {
        fs::write(lv2_dir.join("AIDA-X_ui.ttl"), ui_ttl_content)?;
    }

    if cfg!(target_os = "macos") && target_os == BundleTargetOs::MacOs {
        let dsp_args = [
            OsStr::new("--force"),
            OsStr::new("--sign"),
            OsStr::new("-"),
            dsp_dst.as_os_str(),
        ];
        if let Err(err) = runner.run("codesign", &dsp_args) {
            eprintln!(
                "WARNING: Could not ad-hoc sign '{}': {err:#}",
                dsp_dst.display()
            );
        }
        if include_ui {
            let ui_dst = lv2_dir.join(&ui_bin_name);
            let ui_args = [
                OsStr::new("--force"),
                OsStr::new("--sign"),
                OsStr::new("-"),
                ui_dst.as_os_str(),
            ];
            if let Err(err) = runner.run("codesign", &ui_args) {
                eprintln!(
                    "WARNING: Could not ad-hoc sign '{}': {err:#}",
                    ui_dst.display()
                );
            }
        }
    }

    Ok(())
}

/// Bundles `target/bundled/AIDA-X.component/` (`aufx` / `aida` / `Aida`, `PluginAUFactory`).
fn bundle_macos_au_component(
    cdylib_paths: &[&Path],
    component_dir: &Path,
    runner: &impl ToolRunner,
) -> Result<()> {
    if component_dir.exists() {
        fs::remove_dir_all(component_dir)
            .with_context(|| format!("Could not clean '{}'", component_dir.display()))?;
    }
    let contents_dir = component_dir.join("Contents");
    let macos_dir = contents_dir.join("MacOS");
    fs::create_dir_all(&macos_dir)
        .with_context(|| format!("Could not create '{}'", macos_dir.display()))?;

    fs::write(
        contents_dir.join("Info.plist"),
        macos_au_component_info_plist(),
    )?;
    fs::write(contents_dir.join("PkgInfo"), b"BNDL????")?;

    let bin_dst = macos_dir.join(PLUGIN_NAME);
    install_binary(cdylib_paths, &bin_dst, runner)?;

    // Bundle AVL acoustic drum kits (`files/drums/`) into `AIDA-X.component/Contents/Resources/drums/`
    // when present in the repository root so AU hosts load `AVL Tiny Black Pearl` as default.
    let drums_src = Path::new("files").join("drums");
    if drums_src.is_dir() {
        let drums_dst = contents_dir.join("Resources").join("drums");
        copy_dir_recursive(&drums_src, &drums_dst)?;
    }

    if cfg!(target_os = "macos") {
        let sign_args = [
            OsStr::new("--force"),
            OsStr::new("--sign"),
            OsStr::new("-"),
            component_dir.as_os_str(),
        ];
        if let Err(err) = runner.run("codesign", &sign_args) {
            eprintln!(
                "WARNING: Could not ad-hoc sign '{}': {err:#}",
                component_dir.display()
            );
        }
    }

    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)
        .with_context(|| format!("Could not create '{}'", dst.display()))?;
    for entry in fs::read_dir(src)
        .with_context(|| format!("Could not read '{}'", src.display()))?
    {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if src_path.is_file() {
            fs::copy(&src_path, &dst_path).with_context(|| {
                format!(
                    "Could not copy '{}' to '{}'",
                    src_path.display(),
                    dst_path.display()
                )
            })?;
        }
    }
    Ok(())
}

fn generate_lv2_ttls(
    dsp_binary_filename: &str,
    ui_binary_and_type: Option<(&str, &str)>,
) -> (String, String, Option<String>) {
    let include_ui = ui_binary_and_type.is_some();

    let mut manifest = String::with_capacity(512);
    let _ = writeln!(manifest, "@prefix lv2:  <http://lv2plug.in/ns/lv2core#> .");
    let _ = writeln!(
        manifest,
        "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> ."
    );
    if include_ui {
        let _ = writeln!(
            manifest,
            "@prefix ui:   <http://lv2plug.in/ns/extensions/ui#> ."
        );
    }
    let _ = writeln!(manifest);
    let _ = writeln!(manifest, "<{PLUGIN_URI}>");
    let _ = writeln!(manifest, "    a lv2:Plugin ;");
    let _ = writeln!(manifest, "    lv2:binary <{dsp_binary_filename}> ;");
    let _ = writeln!(manifest, "    rdfs:seeAlso <AIDA-X_dsp.ttl> .");

    if let Some((ui_bin, ui_class)) = ui_binary_and_type {
        let _ = writeln!(manifest);
        let _ = writeln!(manifest, "<{PLUGIN_UI_URI}>");
        let _ = writeln!(manifest, "    a {ui_class} ;");
        let _ = writeln!(manifest, "    ui:binary <{ui_bin}> ;");
        let _ = writeln!(manifest, "    rdfs:seeAlso <AIDA-X_ui.ttl> .");
    }

    let mut dsp = String::with_capacity(8192);
    let _ = writeln!(dsp, "@prefix atom:  <http://lv2plug.in/ns/ext/atom#> .");
    let _ = writeln!(dsp, "@prefix bufsz: <http://lv2plug.in/ns/ext/buf-size#> .");
    let _ = writeln!(dsp, "@prefix doap:  <http://usefulinc.com/ns/doap#> .");
    let _ = writeln!(dsp, "@prefix foaf:  <http://xmlns.com/foaf/0.1/> .");
    let _ = writeln!(dsp, "@prefix lv2:   <http://lv2plug.in/ns/lv2core#> .");
    let _ = writeln!(dsp, "@prefix opts:  <http://lv2plug.in/ns/ext/options#> .");
    let _ = writeln!(
        dsp,
        "@prefix param: <http://lv2plug.in/ns/ext/parameters#> ."
    );
    let _ = writeln!(dsp, "@prefix patch: <http://lv2plug.in/ns/ext/patch#> .");
    let _ = writeln!(
        dsp,
        "@prefix pg:    <http://lv2plug.in/ns/ext/port-groups#> ."
    );
    let _ = writeln!(
        dsp,
        "@prefix rdf:   <http://www.w3.org/1999/02/22-rdf-syntax-ns#> ."
    );
    let _ = writeln!(
        dsp,
        "@prefix rdfs:  <http://www.w3.org/2000/01/rdf-schema#> ."
    );
    let _ = writeln!(
        dsp,
        "@prefix rsz:   <http://lv2plug.in/ns/ext/resize-port#> ."
    );
    let _ = writeln!(dsp, "@prefix state: <http://lv2plug.in/ns/ext/state#> .");
    if include_ui {
        let _ = writeln!(
            dsp,
            "@prefix ui:    <http://lv2plug.in/ns/extensions/ui#> ."
        );
    }
    let _ = writeln!(
        dsp,
        "@prefix unit:  <http://lv2plug.in/ns/extensions/units#> ."
    );
    let _ = writeln!(dsp, "@prefix urid:  <http://lv2plug.in/ns/ext/urid#> .");
    let _ = writeln!(dsp, "@prefix work:  <http://lv2plug.in/ns/ext/worker#> .");
    let _ = writeln!(dsp);

    let _ = writeln!(dsp, "<{PLUGIN_STATE_JSON_URI}>");
    let _ = writeln!(dsp, "    a lv2:Parameter ;");
    let _ = writeln!(dsp, "    rdfs:label \"Model File\" ;");
    let _ = writeln!(dsp, "    rdfs:range atom:Path .");
    let _ = writeln!(dsp);
    let _ = writeln!(dsp, "<{PLUGIN_STATE_CABINET_URI}>");
    let _ = writeln!(dsp, "    a lv2:Parameter ;");
    let _ = writeln!(dsp, "    rdfs:label \"Impulse File\" ;");
    let _ = writeln!(dsp, "    rdfs:range atom:Path .");
    let _ = writeln!(dsp);

    let _ = writeln!(dsp, "<{PLUGIN_URI}>");
    let _ = writeln!(
        dsp,
        "    a lv2:SimulatorPlugin , lv2:Plugin , doap:Project ;"
    );
    let _ = writeln!(
        dsp,
        "    lv2:extensionData opts:interface , state:interface , work:interface ;"
    );
    let _ = writeln!(
        dsp,
        "    lv2:optionalFeature lv2:hardRTCapable , bufsz:boundedBlockLength , opts:options , state:mapPath , state:freePath , urid:map , work:schedule ;"
    );
    let _ = writeln!(
        dsp,
        "    opts:supportedOption bufsz:nominalBlockLength , bufsz:maxBlockLength , param:sampleRate ;"
    );
    let _ = writeln!(dsp, "    patch:writable <{PLUGIN_STATE_JSON_URI}> ,");
    let _ = writeln!(dsp, "                   <{PLUGIN_STATE_CABINET_URI}> ;");
    if include_ui {
        let _ = writeln!(dsp, "    ui:ui <{PLUGIN_UI_URI}> ;");
    }
    let _ = writeln!(dsp);

    let _ = writeln!(dsp, "    lv2:port [");
    let _ = writeln!(dsp, "        a lv2:InputPort , lv2:AudioPort ;");
    let _ = writeln!(dsp, "        lv2:index 0 ;");
    let _ = writeln!(dsp, "        lv2:symbol \"lv2_audio_in_1\" ;");
    let _ = writeln!(dsp, "        lv2:name \"Audio Input 1\" ;");
    let _ = writeln!(dsp, "        pg:group <{PLUGIN_MONO_GROUP_URI}> ;");
    let _ = writeln!(dsp, "        lv2:designation pg:center ;");
    let _ = writeln!(dsp, "    ] , [");
    let _ = writeln!(dsp, "        a lv2:OutputPort , lv2:AudioPort ;");
    let _ = writeln!(dsp, "        lv2:index 1 ;");
    let _ = writeln!(dsp, "        lv2:symbol \"lv2_audio_out_1\" ;");
    let _ = writeln!(dsp, "        lv2:name \"Audio Output 1\" ;");
    let _ = writeln!(dsp, "        pg:group <{PLUGIN_MONO_GROUP_URI}> ;");
    let _ = writeln!(dsp, "        lv2:designation pg:center ;");
    let _ = writeln!(dsp, "    ] , [");
    let _ = writeln!(dsp, "        a lv2:InputPort , atom:AtomPort ;");
    let _ = writeln!(dsp, "        lv2:index 2 ;");
    let _ = writeln!(dsp, "        lv2:name \"Events Input\" ;");
    let _ = writeln!(dsp, "        lv2:symbol \"lv2_events_in\" ;");
    let _ = writeln!(dsp, "        rsz:minimumSize 2048 ;");
    let _ = writeln!(dsp, "        atom:bufferType atom:Sequence ;");
    let _ = writeln!(dsp, "        atom:supports atom:String , patch:Message ;");
    let _ = writeln!(dsp, "        lv2:designation lv2:control ;");
    let _ = writeln!(dsp, "    ] , [");
    let _ = writeln!(dsp, "        a lv2:OutputPort , atom:AtomPort ;");
    let _ = writeln!(dsp, "        lv2:index 3 ;");
    let _ = writeln!(dsp, "        lv2:name \"Events Output\" ;");
    let _ = writeln!(dsp, "        lv2:symbol \"lv2_events_out\" ;");
    let _ = writeln!(dsp, "        rsz:minimumSize 2048 ;");
    let _ = writeln!(dsp, "        atom:bufferType atom:Sequence ;");
    let _ = writeln!(dsp, "        atom:supports atom:String , patch:Message ;");
    let _ = writeln!(dsp, "        lv2:designation lv2:control ;");

    for (i, desc) in PARAMETERS.iter().enumerate() {
        let port_index = 4 + i;
        let is_output = desc.output;
        let is_int = desc.integer;
        let is_bool = desc.boolean;

        let _ = writeln!(dsp, "    ] , [");
        if is_output {
            let _ = writeln!(dsp, "        a lv2:OutputPort , lv2:ControlPort ;");
        } else {
            let _ = writeln!(dsp, "        a lv2:InputPort , lv2:ControlPort ;");
        }
        let _ = writeln!(dsp, "        lv2:index {port_index} ;");

        if desc.index == ParameterIndex::GLOBALBYPASS {
            let _ = writeln!(dsp, "        lv2:name \"Enabled\" ;");
            let _ = writeln!(dsp, "        lv2:symbol \"lv2_enabled\" ;");
            let _ = writeln!(dsp, "        lv2:default 1 ;");
            let _ = writeln!(dsp, "        lv2:minimum 0 ;");
            let _ = writeln!(dsp, "        lv2:maximum 1 ;");
            let _ = writeln!(dsp, "        lv2:portProperty lv2:toggled , lv2:integer ;");
            let _ = writeln!(dsp, "        lv2:designation lv2:enabled ;");
            continue;
        }

        let _ = writeln!(dsp, "        lv2:name \"{}\" ;", desc.name);
        let _ = writeln!(dsp, "        lv2:symbol \"{}\" ;", desc.symbol);

        if is_int {
            if !is_output {
                let _ = writeln!(dsp, "        lv2:default {} ;", desc.default.round() as i32);
            }
            let _ = writeln!(dsp, "        lv2:minimum {} ;", desc.min.round() as i32);
            let _ = writeln!(dsp, "        lv2:maximum {} ;", desc.max.round() as i32);
        } else {
            if !is_output {
                let _ = writeln!(
                    dsp,
                    "        lv2:default {} ;",
                    format_ttl_float(desc.default)
                );
            }
            let _ = writeln!(dsp, "        lv2:minimum {} ;", format_ttl_float(desc.min));
            let _ = writeln!(dsp, "        lv2:maximum {} ;", format_ttl_float(desc.max));
        }

        if !desc.enum_labels.is_empty() {
            if desc.enum_labels.len() >= 2 && is_int && !is_bool {
                let _ = writeln!(dsp, "        lv2:portProperty lv2:enumeration ;");
            }
            for (j, label) in desc.enum_labels.iter().enumerate() {
                if j == 0 {
                    let _ = writeln!(dsp, "        lv2:scalePoint [");
                } else {
                    let _ = writeln!(dsp, "        [");
                }
                let _ = writeln!(dsp, "            rdfs:label \"{label}\" ;");
                let _ = writeln!(dsp, "            rdf:value {j} ;");
                if j + 1 == desc.enum_labels.len() {
                    let _ = writeln!(dsp, "        ] ;");
                } else {
                    let _ = writeln!(dsp, "        ] ,");
                }
            }
        }

        match desc.unit {
            "dB" => {
                let _ = writeln!(dsp, "        unit:unit unit:db ;");
            }
            "Hz" => {
                let _ = writeln!(dsp, "        unit:unit unit:hz ;");
            }
            "%" => {
                let _ = writeln!(dsp, "        unit:unit unit:pc ;");
            }
            _ => {}
        }

        if is_bool {
            let _ = writeln!(dsp, "        lv2:portProperty lv2:toggled ;");
        }
        if is_int {
            let _ = writeln!(dsp, "        lv2:portProperty lv2:integer ;");
        }
    }
    let _ = writeln!(dsp, "    ] ;");
    let _ = writeln!(dsp);

    let _ = writeln!(dsp, "    rdfs:comment \"{PLUGIN_DESCRIPTION}\" ;");
    let _ = writeln!(dsp, "    doap:name \"{PLUGIN_NAME}\" ;");
    let _ = writeln!(
        dsp,
        "    doap:license <http://spdx.org/licenses/GPL-3.0-or-later.html> ;"
    );
    let _ = writeln!(dsp, "    doap:maintainer [");
    let _ = writeln!(dsp, "        foaf:name \"{PLUGIN_BRAND}\" ;");
    let _ = writeln!(dsp, "        foaf:homepage <{PLUGIN_HOMEPAGE}> ;");
    let _ = writeln!(dsp, "    ] ;");
    let _ = writeln!(dsp, "    lv2:microVersion 0 ;");
    let _ = writeln!(dsp, "    lv2:minorVersion 2 .");
    let _ = writeln!(dsp);

    let _ = writeln!(dsp, "<{PLUGIN_MONO_GROUP_URI}>");
    let _ = writeln!(dsp, "    a pg:Group , pg:MonoGroup ;");
    let _ = writeln!(dsp, "    lv2:name \"Mono\" ;");
    let _ = writeln!(dsp, "    lv2:symbol \"dpf_mono\" .");

    let ui_ttl = if include_ui {
        let mut ui = String::with_capacity(512);
        let _ = writeln!(ui, "@prefix lv2:   <http://lv2plug.in/ns/lv2core#> .");
        let _ = writeln!(ui, "@prefix opts:  <http://lv2plug.in/ns/ext/options#> .");
        let _ = writeln!(
            ui,
            "@prefix param: <http://lv2plug.in/ns/ext/parameters#> ."
        );
        let _ = writeln!(ui, "@prefix ui:    <http://lv2plug.in/ns/extensions/ui#> .");
        let _ = writeln!(ui, "@prefix urid:  <http://lv2plug.in/ns/ext/urid#> .");
        let _ = writeln!(ui);
        let _ = writeln!(ui, "<{PLUGIN_UI_URI}>");
        let _ = writeln!(
            ui,
            "    lv2:extensionData ui:idleInterface , ui:showInterface ;"
        );
        let _ = writeln!(
            ui,
            "    lv2:optionalFeature ui:noUserResize , ui:parent , ui:resize , ui:touch , opts:options , urid:map ;"
        );
        let _ = writeln!(
            ui,
            "    opts:supportedOption param:sampleRate , ui:scaleFactor ."
        );
        Some(ui)
    } else {
        None
    };

    (manifest, dsp, ui_ttl)
}

fn format_ttl_float(v: f32) -> String {
    let s = format!("{v:.6}");
    let trimmed = s.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_owned()
    }
}

fn macos_au_component_info_plist() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
  <dict>
    <key>CFBundleExecutable</key>
    <string>{PLUGIN_NAME}</string>
    <key>CFBundleIconFile</key>
    <string></string>
    <key>CFBundleIdentifier</key>
    <string>{PLUGIN_CLAP_ID}</string>
    <key>CFBundleName</key>
    <string>{PLUGIN_NAME}</string>
    <key>CFBundleDisplayName</key>
    <string>{PLUGIN_NAME}</string>
    <key>CFBundlePackageType</key>
    <string>BNDL</string>
    <key>CFBundleSignature</key>
    <string>????</string>
    <key>CFBundleShortVersionString</key>
    <string>{PLUGIN_RELEASE_VERSION}</string>
    <key>CFBundleVersion</key>
    <string>{PLUGIN_RELEASE_VERSION}</string>
    <key>NSHumanReadableCopyright</key>
    <string>http://spdx.org/licenses/GPL-3.0-or-later.html</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>AudioComponents</key>
    <array>
      <dict>
        <key>name</key>
        <string>{PLUGIN_BRAND}: {PLUGIN_NAME}</string>
        <key>description</key>
        <string>{PLUGIN_DESCRIPTION}</string>
        <key>factoryFunction</key>
        <string>PluginAUFactory</string>
        <key>type</key>
        <string>aufx</string>
        <key>subtype</key>
        <string>aida</string>
        <key>manufacturer</key>
        <string>Aida</string>
        <key>version</key>
        <integer>{PLUGIN_AU_VERSION_INT}</integer>
        <key>sandboxSafe</key>
        <true/>
        <key>resourceUsage</key>
        <dict>
          <key>network.client</key>
          <true/>
          <key>temporary-exception.files.all.read-write</key>
          <true/>
        </dict>
      </dict>
    </array>
  </dict>
</plist>
"#
    )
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
    <key>LSMinimumSystemVersion</key>
    <string>10.15</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSMicrophoneUsageDescription</key>
    <string>AIDA-X requires audio input access to process live guitar and audio interface signals through the neural amplifier.</string>
    <key>CFBundleDocumentTypes</key>
    <array>
      <dict>
        <key>CFBundleTypeName</key>
        <string>AIDA-X Neural Model</string>
        <key>CFBundleTypeRole</key>
        <string>Viewer</string>
        <key>LSHandlerRank</key>
        <string>Alternate</string>
        <key>LSItemContentTypes</key>
        <array>
          <string>cc.aidadsp.aidax-model</string>
          <string>public.json</string>
        </array>
      </dict>
    </array>
    <key>UTImportedTypeDeclarations</key>
    <array>
      <dict>
        <key>UTTypeIdentifier</key>
        <string>cc.aidadsp.aidax-model</string>
        <key>UTTypeDescription</key>
        <string>AIDA-X Neural Amp Model</string>
        <key>UTTypeConformsTo</key>
        <array>
          <string>public.json</string>
          <string>public.data</string>
        </array>
        <key>UTTypeTagSpecification</key>
        <dict>
          <key>public.filename-extension</key>
          <array>
            <string>aidax</string>
          </array>
        </dict>
      </dict>
    </array>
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

    #[test]
    fn macos_au_component_plist_matches_dpf_identifiers() {
        let plist = macos_au_component_info_plist();
        assert!(plist.contains("<string>PluginAUFactory</string>"));
        assert!(plist.contains("<string>aufx</string>"));
        assert!(plist.contains("<string>aida</string>"));
        assert!(plist.contains("<string>Aida</string>"));
        assert!(plist.contains("<integer>66048</integer>"));
        assert!(plist.contains("<key>sandboxSafe</key>"));
        assert!(plist.contains("<string>AIDA DSP: AIDA-X</string>"));
    }

    #[test]
    fn lv2_ttls_declare_all_28_ports_and_dpf_uris() {
        let (manifest, dsp, ui) =
            generate_lv2_ttls("AIDA-X_dsp.so", Some(("AIDA-X_ui.so", "ui:X11UI")));
        assert!(manifest.contains("<http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader>"));
        assert!(manifest.contains("lv2:binary <AIDA-X_dsp.so>"));
        assert!(manifest.contains("a ui:X11UI"));
        assert!(dsp.contains("a lv2:SimulatorPlugin , lv2:Plugin"));
        assert!(dsp.contains("lv2:symbol \"lv2_enabled\""));
        assert!(dsp.contains("lv2:index 27 ;"));
        assert!(dsp.contains("lv2:symbol \"MeterOut\""));
        assert!(ui.expect("ui ttl").contains("ui:idleInterface"));
    }

    #[test]
    fn parsed_cargo_build_opts_detects_target_profile_and_features() {
        let args = vec![
            "--release".to_owned(),
            "--target".to_owned(),
            "x86_64-apple-darwin".to_owned(),
            "--no-default-features".to_owned(),
            "--features".to_owned(),
            "lv2,au".to_owned(),
        ];
        let opts = ParsedCargoBuildOpts::parse(&args);
        assert_eq!(opts.profile_dir, "release");
        assert_eq!(opts.target_triple.as_deref(), Some("x86_64-apple-darwin"));
        assert!(opts.lv2_enabled);
        assert!(opts.au_enabled);
        assert!(!opts.ui_enabled);
        assert_eq!(
            BundleTargetOs::from_target_triple(opts.target_triple.as_deref()),
            BundleTargetOs::MacOs
        );
    }

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("aidadx-xtask-test-{}-{label}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create test dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[derive(Default)]
    struct MockRunner {
        calls: std::cell::RefCell<Vec<(String, Vec<String>)>>,
        fail_program: Option<&'static str>,
    }

    impl ToolRunner for MockRunner {
        fn run(&self, program: &str, args: &[&OsStr]) -> Result<()> {
            let str_args: Vec<String> = args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            self.calls.borrow_mut().push((program.to_owned(), str_args));
            if self.fail_program == Some(program) {
                bail!("mock failure for '{program}'");
            }
            if program == "lipo" {
                if let Some(pos) = args.iter().position(|a| *a == OsStr::new("-output")) {
                    if let Some(dst) = args.get(pos + 1) {
                        fs::write(Path::new(dst), b"universal-mock")?;
                    }
                }
            }
            Ok(())
        }
    }

    #[test]
    fn reject_target_arg_blocks_target_flags_and_allows_others() {
        let ok_args = vec!["--release".to_owned(), "--locked".to_owned()];
        assert!(reject_target_arg(&ok_args).is_ok());

        let separate = vec![
            "--release".to_owned(),
            "--target".to_owned(),
            "x86_64-apple-darwin".to_owned(),
        ];
        let err = reject_target_arg(&separate).unwrap_err().to_string();
        assert!(err.contains("--target"));

        let inline = vec!["--target=aarch64-apple-darwin".to_owned()];
        let err = reject_target_arg(&inline).unwrap_err().to_string();
        assert!(err.contains("--target=aarch64-apple-darwin"));
    }

    #[test]
    fn normalize_profile_args_maps_short_release_and_dev_profile() {
        let args = vec![
            "-r".to_owned(),
            "--profile".to_owned(),
            "dev".to_owned(),
            "--profile=dev".to_owned(),
            "--profile".to_owned(),
            "custom".to_owned(),
            "--locked".to_owned(),
        ];
        assert_eq!(
            normalize_profile_args(&args),
            vec![
                "--release",
                "--profile=debug",
                "--profile=debug",
                "--profile",
                "custom",
                "--locked",
            ]
        );
    }

    #[test]
    fn split_bundle_args_supports_positional_and_package_flags() {
        let (pkgs, rest) = split_bundle_args(
            ["aidadx_plugin", "--release", "--locked"]
                .into_iter()
                .map(str::to_owned),
        )
        .unwrap();
        assert_eq!(pkgs, vec!["aidadx_plugin"]);
        assert_eq!(rest, vec!["--release", "--locked"]);

        let (pkgs, rest) = split_bundle_args(
            ["-p", "aidadx_plugin", "--package", "aidadx_cli", "-r"]
                .into_iter()
                .map(str::to_owned),
        )
        .unwrap();
        assert_eq!(pkgs, vec!["aidadx_plugin", "aidadx_cli"]);
        assert_eq!(rest, vec!["-r"]);

        assert!(split_bundle_args(std::iter::empty()).is_err());
        assert!(split_bundle_args(["-p"].into_iter().map(str::to_owned)).is_err());
    }

    #[test]
    fn resolve_universal_cdylibs_checks_both_darwin_architectures() {
        let tmp = TestDir::new("resolve-cdylibs");
        let opts = ParsedCargoBuildOpts::parse(&["--release".to_owned()]);
        let x64 = tmp
            .path()
            .join("x86_64-apple-darwin/release/libaidadx_plugin.dylib");
        let arm64 = tmp
            .path()
            .join("aarch64-apple-darwin/release/libaidadx_plugin.dylib");

        let both_missing = resolve_universal_cdylibs(tmp.path(), &opts, "aidadx_plugin")
            .unwrap_err()
            .to_string();
        assert!(both_missing.contains("x86_64-apple-darwin"));
        assert!(both_missing.contains("aarch64-apple-darwin"));

        fs::create_dir_all(x64.parent().unwrap()).unwrap();
        fs::write(&x64, b"x64").unwrap();
        let one_missing = resolve_universal_cdylibs(tmp.path(), &opts, "aidadx_plugin")
            .unwrap_err()
            .to_string();
        assert!(!one_missing.contains("x86_64-apple-darwin"));
        assert!(one_missing.contains("aarch64-apple-darwin"));

        fs::create_dir_all(arm64.parent().unwrap()).unwrap();
        fs::write(&arm64, b"arm64").unwrap();
        let resolved = resolve_universal_cdylibs(tmp.path(), &opts, "aidadx_plugin").unwrap();
        assert_eq!(resolved, vec![x64, arm64]);
    }

    #[test]
    fn install_binary_removes_existing_dst_before_lipo_and_rejects_empty_inputs() {
        let tmp = TestDir::new("install-binary");
        let runner = MockRunner::default();
        let dst = tmp.path().join("AIDA-X");

        assert!(install_binary(&[], &dst, &runner).is_err());

        let x64 = tmp.path().join("x64.dylib");
        let arm64 = tmp.path().join("arm64.dylib");
        fs::write(&x64, b"x64").unwrap();
        fs::write(&arm64, b"arm64").unwrap();
        fs::write(&dst, b"stale").unwrap();

        install_binary(&[x64.as_path(), arm64.as_path()], &dst, &runner).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"universal-mock");

        let calls = runner.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "lipo");
        assert_eq!(
            calls[0].1,
            vec![
                "-create".to_owned(),
                "-output".to_owned(),
                dst.to_string_lossy().into_owned(),
                x64.to_string_lossy().into_owned(),
                arm64.to_string_lossy().into_owned(),
            ]
        );
    }

    #[test]
    fn bundle_lv2_plugin_single_copies_without_lipo_and_dual_uses_lipo() {
        let tmp = TestDir::new("bundle-lv2");
        let x64 = tmp.path().join("x64.dylib");
        let arm64 = tmp.path().join("arm64.dylib");
        fs::write(&x64, b"x64-bin").unwrap();
        fs::write(&arm64, b"arm64-bin").unwrap();

        let lv2_dir = tmp.path().join("AIDA-X.lv2");
        fs::create_dir_all(&lv2_dir).unwrap();
        fs::write(lv2_dir.join("stale.txt"), b"remove-me").unwrap();

        // Single input: copies directly without invoking lipo
        let single_runner = MockRunner::default();
        bundle_lv2_plugin(
            &[x64.as_path()],
            &lv2_dir,
            BundleTargetOs::MacOs,
            true,
            &single_runner,
        )
        .unwrap();
        assert!(!lv2_dir.join("stale.txt").exists());
        assert_eq!(
            fs::read(lv2_dir.join("AIDA-X_dsp.dylib")).unwrap(),
            b"x64-bin"
        );
        assert_eq!(
            fs::read(lv2_dir.join("AIDA-X_ui.dylib")).unwrap(),
            b"x64-bin"
        );
        assert!(lv2_dir.join("manifest.ttl").is_file());
        assert!(lv2_dir.join("AIDA-X_dsp.ttl").is_file());
        assert!(lv2_dir.join("AIDA-X_ui.ttl").is_file());
        assert!(single_runner
            .calls
            .borrow()
            .iter()
            .all(|(prog, _)| prog != "lipo"));

        // Dual input: invokes lipo for both DSP and UI binaries
        let dual_runner = MockRunner::default();
        bundle_lv2_plugin(
            &[x64.as_path(), arm64.as_path()],
            &lv2_dir,
            BundleTargetOs::MacOs,
            true,
            &dual_runner,
        )
        .unwrap();
        let lipo_calls: Vec<_> = dual_runner
            .calls
            .borrow()
            .iter()
            .filter(|(prog, _)| prog == "lipo")
            .cloned()
            .collect();
        assert_eq!(lipo_calls.len(), 2);
        assert_eq!(
            lipo_calls[0].1,
            vec![
                "-create".to_owned(),
                "-output".to_owned(),
                lv2_dir
                    .join("AIDA-X_dsp.dylib")
                    .to_string_lossy()
                    .into_owned(),
                x64.to_string_lossy().into_owned(),
                arm64.to_string_lossy().into_owned(),
            ]
        );
        assert_eq!(
            lipo_calls[1].1,
            vec![
                "-create".to_owned(),
                "-output".to_owned(),
                lv2_dir
                    .join("AIDA-X_ui.dylib")
                    .to_string_lossy()
                    .into_owned(),
                x64.to_string_lossy().into_owned(),
                arm64.to_string_lossy().into_owned(),
            ]
        );

        // lipo error propagation
        let fail_runner = MockRunner {
            fail_program: Some("lipo"),
            ..MockRunner::default()
        };
        let err = bundle_lv2_plugin(
            &[x64.as_path(), arm64.as_path()],
            &lv2_dir,
            BundleTargetOs::MacOs,
            false,
            &fail_runner,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("Could not create universal binary"));
    }

    #[test]
    fn bundle_macos_au_component_single_copies_and_dual_uses_lipo() {
        let tmp = TestDir::new("bundle-au");
        let x64 = tmp.path().join("x64.dylib");
        let arm64 = tmp.path().join("arm64.dylib");
        fs::write(&x64, b"x64-bin").unwrap();
        fs::write(&arm64, b"arm64-bin").unwrap();

        let component_dir = tmp.path().join("AIDA-X.component");
        fs::create_dir_all(&component_dir).unwrap();
        fs::write(component_dir.join("stale.txt"), b"remove-me").unwrap();

        let single_runner = MockRunner::default();
        bundle_macos_au_component(&[x64.as_path()], &component_dir, &single_runner).unwrap();
        assert!(!component_dir.join("stale.txt").exists());
        assert!(component_dir.join("Contents").join("Info.plist").is_file());
        assert_eq!(
            fs::read(component_dir.join("Contents").join("PkgInfo")).unwrap(),
            b"BNDL????"
        );
        assert_eq!(
            fs::read(component_dir.join("Contents").join("MacOS").join("AIDA-X")).unwrap(),
            b"x64-bin"
        );
        assert!(single_runner
            .calls
            .borrow()
            .iter()
            .all(|(prog, _)| prog != "lipo"));

        let dual_runner = MockRunner::default();
        bundle_macos_au_component(
            &[x64.as_path(), arm64.as_path()],
            &component_dir,
            &dual_runner,
        )
        .unwrap();
        let lipo_calls: Vec<_> = dual_runner
            .calls
            .borrow()
            .iter()
            .filter(|(prog, _)| prog == "lipo")
            .cloned()
            .collect();
        assert_eq!(lipo_calls.len(), 1);
        assert_eq!(
            lipo_calls[0].1,
            vec![
                "-create".to_owned(),
                "-output".to_owned(),
                component_dir
                    .join("Contents")
                    .join("MacOS")
                    .join("AIDA-X")
                    .to_string_lossy()
                    .into_owned(),
                x64.to_string_lossy().into_owned(),
                arm64.to_string_lossy().into_owned(),
            ]
        );

        let fail_runner = MockRunner {
            fail_program: Some("lipo"),
            ..MockRunner::default()
        };
        let err = bundle_macos_au_component(
            &[x64.as_path(), arm64.as_path()],
            &component_dir,
            &fail_runner,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("Could not create universal binary"));
    }
}
