---
id: TICKET-025
status: review
assignee: sesch
priority: medium
created: 2026-11-07
updated: 2026-12-18
---

# macOS universal plugin bundle (bundle-universal in xtask)

## Description
`.github/workflows/rust.yml` previously built two separate macOS bundles (`macos-arm64` native on `macos-15`, and `macos-x64` — originally cross-compiled on arm64, later moved to `macos-15-intel` in `b6306da`). Users expect one universal macOS bundle, as the C++ build ships (`macos-universal-10.15` in `build.yml`). The `xtask` wrapper (`xtask/src/main.rs`) only implemented `bundle`; `bundle-universal` (lipo of `x86_64-apple-darwin` + `aarch64-apple-darwin`) was missing.

## Acceptance Criteria
- [ ] `cargo xtask bundle-universal aidadx_plugin --release` builds `x86_64-apple-darwin` and `aarch64-apple-darwin` and produces universal `target/bundled/AIDA-X.clap`, `AIDA-X.vst3`, `AIDA-X.lv2`, `AIDA-X.component`, and `AIDA-X.app` (`lipo -info` lists both archs) — *implemented in `xtask/src/main.rs` and unit-tested with mocked `ToolRunner` on Linux; macOS `lipo -info` verification awaits CI*
- [ ] Works with the C++ RTNeural build in `aidadx_rtneural` (cc crate compiles for both targets; set `MACOSX_DEPLOYMENT_TARGET`, matching the C++ build's 10.15 if feasible) — *`MACOSX_DEPLOYMENT_TARGET: "10.15"` configured in `rust.yml`; compilation feasibility with `wgpu`/`egui`/`cpal`/`winit`/`rfd` awaits macOS CI*
- [x] Wrapper keeps the fix that the workspace root is the xtask parent dir (no outer-workspace detection) — *wraps `nih_plug_xtask::{build, bundle}` directly instead of `main_with_args()`, keeping `env!("CARGO_MANIFEST_DIR").parent()`*
- [ ] `rust.yml`: replace the two macOS matrix entries with one `macos-universal` job (tests still run natively on arm64), artifact `AIDA-X-macos-universal.zip` + `.sha256` — *workflow updated and PyYAML-validated locally; end-to-end GitHub Actions run pending*
- [ ] Bundle loads in at least one host on Apple Silicon and on Intel (or Rosetta) — documented — *pending manual macOS host testing*

## Implementation Notes
- Wraps `nih_plug_xtask::{build, bundle}` (pinned rev `de42101`) directly instead of `main_with_args()` so nested worktrees resolve the workspace root via `CARGO_MANIFEST_DIR.parent()`.
- Rejects `--target` / `--target=...` before building, and normalizes `-r` -> `--release` and `--profile dev` / `--profile=dev` -> `--profile=debug` before forwarding to `nih_plug_xtask::bundle` (which does not handle `-r` and treats `--profile dev` literally as `target/dev`).
- Extends `bundle_lv2_plugin` and `bundle_macos_au_component` to accept `&[&Path]` and use a minimal `ToolRunner` trait (`install_binary` copies for 1 input, removes existing destination and runs `lipo -create -output <dst> <inputs...>` for multiple inputs). Aligns `bundle_lv2_plugin` `codesign` failure handling to warn on stderr like `bundle_macos_au_component`.
- Stale ticket text note (from 2026-11-07):
  - `xtask/src/main.rs` now also bundles `AIDA-X.lv2`, `AIDA-X.component` (TICKET-009), and `AIDA-X.app` (TICKET-010), all covered by the `lipo -info` CI check.
  - Prior to this change, `macos-x64` ran natively on `macos-15-intel` (`b6306da`), not cross-compiled on arm64.
  - Earlier CI run `42413331345` (noted in TICKET-013) did succeed cross-compiling the C++ RTNeural shim for `x86_64-apple-darwin` on `macos-15`.
- Risk: consolidating both macOS jobs onto `macos-15` (arm64) means a GitHub Free-plan arm64 capacity outage affects both architectures simultaneously; `validate` remains decoupled with `if: ${{ !cancelled() }}`.
- Codesigning/notarization stays out of scope (TICKET-013, needs secrets).
- Related: TICKET-013 (CI), TICKET-021 (bundling/validation), PR #1 (`integration/rust-core` -> `main`).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created *(tracked in open PR #1: `integration/rust-core` -> `main`)*
- [ ] Merged
