---
id: TICKET-026
status: done
assignee: sesch
priority: high
created: 2026-11-07
updated: 2026-12-06
---

# Repair C++ build.yml (retired runners, failing win64 build)

## Description
The C++/DPF plugin is still the shipping product, but its workflow `.github/workflows/build.yml` no longer works. First observed in run 42407904904 (push of `integration/rust-core`, which does not touch any C++ build input): linux jobs on `ubuntu-20.04` and the macOS job on `macos-13` never start (runner images retired), and `windows (win64)` fails inside `distrho/dpf-cmake-action@v1` (exit code 2, log needs authenticated access). wasm and pluginval jobs pass.

## Acceptance Criteria
- [x] Linux matrix on a supported Ubuntu image (`ubuntu-24.04`, arm64 via native runner if dpf-cmake-action allows)
- [x] macOS job on a supported image, still producing the universal 10.15 build
- [x] Root cause of the win64 failure identified (check whether it also fails on upstream `AidaDSP/AIDA-X` main) and fixed
- [x] `softprops/action-gh-release@v1` updated; release publishing coordinated with `rust.yml` (both upload to the same tag release)
- [x] All jobs green on a push

## Implementation Notes
- Last change to build.yml upstream: 41eb988 (Dec 2024); runner retirements since then.
- Keep the C++ build working until the Rust plugin replaces it (TICKET-013).

## Findings & Fixes (2026-12-06)
- **Upstream parity:** Upstream `AidaDSP/AIDA-X` `main` is still at `41eb988` (Dec 2024) with zero C++ diffs against `integration/rust-core`, so the exact same failures affect upstream `main`.
- **Runners:**
  - Moved `linux` (`x86_64`, `arm64`, `armhf`, `riscv64`), `pluginval`, and `source` to `ubuntu-24.04`. Note: `distrho/dpf-cmake-action@v1` (`action.yml:106`) hardcodes `Architectures: amd64 i386` into `/etc/apt/sources.list.d/ubuntu.sources` and cross-compiles `arm64`/`armhf`/`riscv64` via `qemu-user-static`, so `linux-arm64` cannot run on `ubuntu-24.04-arm`.
  - Moved `macos` (`macos-universal-10.15`) from retired `macos-13` to `macos-15` with `PKG_CONFIG=false` so universal `arm64;x86_64` builds never pick up arm64-only `/opt/homebrew` libraries.
  - Kept `windows (win64)` and `wasm` on `ubuntu-22.04` (`ubuntu-24.04` has broken 32-bit/Wine support per Launchpad #2071445, required for LV2 TTL generation and Inno Setup).
- **`win64` exit code 2 root causes & fixes:**
  1. `pawpaw: true` in `build.yml` caused `dpf-cmake-action@v1` to bootstrap `DISTRHO/PawPaw` at pinned commit `ff037e1` (`2025-06-30`), where `fluidsynth` and `mxml` fail to compile on MinGW (`make` exit code 2). Since JUCE was removed in `41eb988`, AIDA-X vendors all DSP/UI libraries (`modules/*`, OpenGL, RtAudio/weakjack) and does not use any PawPaw library (`pluginval` already built without `pawpaw`). Removed `pawpaw: true` across `linux`, `macos`, and `windows`.
  2. `utils/inno/win64.iss:46` referenced `@BINDIR@/AIDA-X.vst3` as a flat file (predating DPF's bundle layout `bin/AIDA-X.vst3/Contents/x86_64-win/AIDA-X.vst3`), which causes Inno Setup `ISCC.exe` to fail with exit code 2. Updated to `@BINDIR@/AIDA-X.vst3/*` -> `{commoncf64}\VST3\AIDA-X.vst3` with `createallsubdirs`.
  3. `utils/windows-installer.sh:40` downloaded an unpinned `jrsoftware.org/download.php/is.exe` URL (now serving Inno Setup 7); pinned to official GitHub release `innosetup-6.7.4.exe` (`is-6_7_4`) with silent `/SP- /SUPPRESSMSGBOXES` flags and `xvfb-run -a`, and aligned `CMakeLists.txt` `AIDA-X-Installer` `OUTPUT` path to `${CMAKE_BINARY_DIR}`.
- **Release coordination:** Set `release: false` on all `dpf-cmake-action@v1` invocations (preventing internal `softprops/action-gh-release@v1` Node 16 calls and matrix race conditions) and added a single `release` job on `refs/tags/v*` (`permissions: contents: write`) using `softprops/action-gh-release@v2` with non-overlapping filenames (`AIDA-X-<tag>-*`, `*-installer.exe`, `AIDA-X-wasm-*.zip`, `AIDA-X-<tag>-SHA256SUMS`) alongside `rust.yml` (`AIDA-X-{linux,macos,windows}-*.zip`, `SHA256SUMS`).
- **CMake 4.x compatibility (`macos-15`):** Exported `CMAKE_POLICY_VERSION_MINIMUM=3.5` in `CMakeLists.txt` and `build.yml` so CMake 4.x on `macos-15` accepts `modules/rtneural`'s `cmake_minimum_required(VERSION 3.1)`.
- **CI verification:** Commit `5a9e253` passed all 10 build/validation/packaging jobs in `build.yml` (run `47693294718`) and all 8 jobs in `rust.yml` (run `47693294790`).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [ ] PR created
- [x] Merged (into integration/rust-core)
