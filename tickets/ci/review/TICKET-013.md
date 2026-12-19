---
id: TICKET-013
status: review
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-19
---

# Set up CI/CD GitHub Actions with multi-platform build matrix

## Description
Create comprehensive GitHub Actions workflow that builds all plugin formats for all supported platforms. Replaces the current CMake-based build.yml with a Rust/cargo-based pipeline.

## Acceptance Criteria
- [ ] `.github/workflows/build.yml` with matrix covering: linux-x64, linux-arm64, linux-riscv64, macos, windows, ios, android, wasm
- [ ] Each job runs `cargo build` with appropriate target and feature flags
- [ ] Linux jobs: build VST3, CLAP, LV2, standalone; run `cargo test`
- [ ] macOS job: build VST3, AU, CLAP, standalone; run `pluginval` on VST3 and AU
- [ ] Windows job: build VST3, CLAP, standalone; generate Inno Setup installer
- [ ] iOS job: build AUv3 + standalone ipa using `cargo-lipo` and Xcode toolchain
- [ ] WASM job: build with emscripten or wasm32 target; produce optimized zip
- [x] Artifact upload with SHA256 checksums
- [ ] Tag-based releases (v*) trigger full release pipeline with codesigning + notarization

## Implementation Notes
- Current workflow uses `distrho/dpf-cmake-action` for each platform
- New workflow uses `dtolnay/rust-toolchain` + `taiki-e/cargo-action` for cross-compilation
- QEMU for ARM64/RISC-V cross-compilation on Ubuntu runners
- macOS runner must have Xcode command line tools installed for AU builds
- codesigning requires stored secrets (`APPLE_CERT`, `APPLE_CERT_PASSWORD`, `APPLE_PROVISIONAL_PROFILE`)

## Results

New workflow `.github/workflows/rust.yml` (the C++/DPF `build.yml` is untouched and keeps
building the shipping plugin; replacing it is deferred until the Rust plugin ships with
feature parity). Everything below is **unverified until the first CI run** on GitHub; locally
(Windows/MSVC) `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets
--locked -- -D warnings` (clean, no fixes needed) and `cargo xtask bundle aidadx_plugin
--release --locked` were run successfully.

Workflow structure:
- Triggers: push (all branches, tags `v*`), pull_request. `permissions: contents: read`;
  concurrency group per PR/ref, cancel-in-progress for PRs only.
- `clippy` (ubuntu-24.04): `cargo clippy --workspace --all-targets --locked -- -D warnings`.
- `build` matrix: linux-x64 (ubuntu-24.04), linux-arm64 (native ubuntu-24.04-arm, no QEMU),
  windows-x64 (windows-latest, MSVC), macos-arm64 (macos-14), macos-x64 (cross-compiled
  `x86_64-apple-darwin` on macos-14, tests skipped). Each: checkout + only
  `modules/rtneural` (shallow, non-recursive: Eigen/json are in-tree, xsimd unused),
  `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`, `cargo test --workspace`,
  `cargo xtask bundle aidadx_plugin --release`, zip `AIDA-X.clap` + `AIDA-X.vst3` into
  `AIDA-X-<name>.zip` + `.sha256`, `actions/upload-artifact@v4`.
- `validate` (needs build; linux-x64 under xvfb, windows-x64): runs
  `scripts/validate-plugin.{sh,ps1} --skip-bundle` on the downloaded artifact,
  `continue-on-error: true` because the validator download URLs are unverified.
- `release` (tags `v*`, needs build, `contents: write`): downloads all artifacts, verifies
  checksums, writes `SHA256SUMS`, attaches zips + sums via `softprops/action-gh-release@v2`.
- No Linux apt packages: nih-plug is used with default features off (no GUI, no
  standalone/JACK/ALSA); Cargo.lock has no `*-sys` system-library crates.

Criteria status:
- [x] Artifact upload with SHA256 checksums (unverified until first CI run).
- [ ] build.yml matrix: implemented as separate `rust.yml` for linux-x64, linux-arm64,
  windows, macos (arm64 + x64). Blockers: replacing `build.yml` would drop the shipping C++
  build; linux-riscv64 needs a cross toolchain/QEMU (no native runner) and is not supported
  yet; ios/android/wasm targets do not exist in the Rust codebase (`aidadx_ios` is a stub).
- [ ] `cargo build` per target with feature flags: done via `cargo xtask bundle` (incl.
  `--target x86_64-apple-darwin`), but only for the targets above.
- [ ] Linux VST3/CLAP/LV2/standalone + `cargo test`: VST3, CLAP and tests done; LV2 is not
  supported by nih-plug and standalone is not implemented.
- [ ] macOS VST3/AU/CLAP/standalone + pluginval: VST3/CLAP built per arch; no universal
  binary because `xtask/src/main.rs` only implements `bundle`, not nih_plug_xtask's
  `bundle-universal` (follow-up: add it, then lipo in CI); AU and standalone do not exist
  in the Rust plugin; pluginval only runs on Linux/Windows (non-blocking).
- [ ] Windows VST3/CLAP/standalone + Inno Setup installer: VST3/CLAP done; no standalone,
  no installer script.
- [ ] iOS AUv3 job: blocked, no iOS target in the Rust codebase.
- [ ] WASM job: blocked, no WASM target in the Rust codebase.
- [ ] Tag releases with codesigning + notarization: release job exists (unsigned);
  codesigning/notarization need Apple/Windows signing secrets.

Risks for the first CI run: validator URLs/asset names in `scripts/validate-plugin.*` are
unverified (non-blocking); pluginval on Linux may need more X/audio libs than xvfb; both
`build.yml` and `rust.yml` publish to the same GitHub release on `v*` tags; MSRV
(`rust-version = 1.75`) is not tested, only stable.

## Checklist
- [x] Code implemented
- [ ] Tests written
- [x] Self-review passed
- [x] PR created (PR #1: integration/rust-core -> main, open)
- [ ] Merged

## Review 2026-11-07
First CI run (push of `integration/rust-core`, run 42407904841): clippy, linux-x64, linux-arm64, windows-x64 **green** (tests + bundle + upload). macos-arm64/macos-x64 **failed to start**: runner image `macos-14` no longer supported -> switched to `macos-15`. `validate` and `release` were skipped because `build` was not fully green; validators therefore still never ran. Node 20 deprecation warning on `actions/checkout@v4`.
The C++ `build.yml` is broken independently of this branch (no C++ inputs changed): retired runners `ubuntu-20.04`/`macos-13` never start, win64 fails in `dpf-cmake-action` -> TICKET-026.

## CI result 2026-11-07 (second run)
Run 42413331345 on 6b3eeea: all jobs green — clippy, build on linux-x64, linux-arm64, windows-x64, macos-arm64 (macos-15), macos-x64 (cross-compiled from arm64, C++ shim included), validate on linux-x64/windows-x64. Validate job made blocking. Artifact upload with SHA256 now verified by a real run (release job only runs on tags, still untested). Remaining warning: Node.js 20 deprecation for `actions/checkout@v4` and `actions/download-artifact@v4` — bump when the newer majors are confirmed.

## CI result 2026-12-17 (action majors bumped)
Commit befd5c2 (stop duplicate push+PR runs) verified in the field: since then each push only
triggers one `rust` run per workflow scope (one `build` run is the separate C++ workflow,
branched off TICKET-026 and out of scope here).

Node 20 deprecations cleared by committing 89a79c3 — confirmed majors via the GitHub API
(releases/latest):
- `actions/checkout` v4 -> **v7** (latest v7.0.1)
- `actions/upload-artifact` v4 -> **v7** (latest v7.0.2)
- `actions/download-artifact` v4 -> **v8** (latest v8.0.2)
- Unchanged: `Swatinem/rust-cache@v2` (still the current major, v2.9.3 — no Node 20 warning),
  `dtolnay/rust-toolchain@stable` (rolling branch, no version pin), no `setup-python` in use.

After the bump, run 50171302590 on 89a79c3: **0 Node.js-20 deprecation annotations on every
job** (was present on nearly all jobs before). Jobs: clippy, build linux-x64/linux-arm64/
windows-x64/windows-x64-gnu, validate linux-x64/windows-x64 **green**; build (macos-x64)
**fails in the auval smoke-test step with exit 255 — same step and same exit code already
before the bump** (run 49894685231 on befd5c2), i.e. pre-existing auval issue, unrelated to
the version bumps; build (macos-arm64) and ios **cancelled** by "job was not acquired by
Runner" macOS-arm64 capacity exhaustion (known, free plan). The release job is skipped on
pull_request and remains untested (no tag pushed, intentionally).

Validator URLs: still confirmed by green validate jobs on linux-x64 and windows-x64 in this
run (blocking since 2026-11-07, green again here).

Open rest: macos-x64 auval failure (pre-existing, needs its own investigation), release-job
untested without a v* tag, build.yml replacement/riscv64/iOS-android-WASM/codesigning/
standalone/Inno unchanged per acceptance-criteria status above.

## CI result 2026-12-19 (`d9c335c`)
- **`build.yml` (legacy C++)**: **100% green** (all 4 Linux targets, `win64`, `wasm` standalone + mod, `macos-universal-10.15`, `pluginval`, `source`).
- **`rust.yml`**: **9/10 green** — `clippy`, `build (linux-x64)`, `build (linux-arm64)`, `build (windows-x64)`, `build (windows-x64-gnu)`, `build (macos-universal)` (incl. `lipo`, `auval` after `7553b4f` fix, `MACOSX_DEPLOYMENT_TARGET=10.15`), `validate (linux-x64)`, `validate (windows-x64)`.
- **Only remaining failure**: `ios (AUv3 + Standalone)` — Swift now compiles cleanly (after `OpaquePointer` fix in `d9c335c`); only missing `AppIcon` asset set in `ios/AidaX/Shared/GeneratedAssets/Assets.xcassets`.
- Still open: `release` job untested without a `v*` tag, codesigning/notarization (needs secrets), `linux-riscv64` / `android` / `wasm` (TICKET-012) in `rust.yml`, Windows Inno Setup installer.

