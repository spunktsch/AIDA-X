---
id: TICKET-009
status: done
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-15
---

# Implement AU (macOS) and LV2 plugin backends

## Description
Add Apple Audio Unit and LV2 plugin format support in the Rust `aidadx_plugin` crate (`docs/PRD.md`). AUv2 (`.component`) for macOS native host integration (Logic Pro, GarageBand, Reaper, `auval`), LV2 (`.lv2` + header-only C11/C++17 embedded wrapper) for Linux/macOS/Windows and embedded platforms (MOD Dwarf, Arduino Portenta-X8) with 100% C++/DPF session compatibility.

## Acceptance Criteria
- [x] AU implementation in Rust (`crates/aidadx_plugin/src/au.rs`: `PluginAUFactory`, `AudioComponentPlugInInterface`, `aufx` / `aida` / `Aida`, `{1,1}` & `{2,2}` streams, all 24 parameters, DPF-compatible `ClassInfo` `CFDictionary` save/restore, and macOS `kAudioUnitProperty_CocoaUI` `CocoaAUView_aufx_aida_Aida` embedding the Comp 3 Metal `wgpu` + `egui` UI)
- [x] LV2 implementation with pure-Rust DPF-identical TTL manifest generator (`crates/aidadx_plugin/src/lv2.rs`: `lv2_descriptor`, `lv2ui_descriptor`, `LV2_State_Interface` with `mapPath`/`freePath`, `LV2_Worker_Interface`, `LV2_Options_Interface`, `atom:Sequence` `patch:Set`/`patch:Get`) and C header (`src/aidadx-lv2-plugin.h`)
- [x] AU bundle structure (`target/bundled/AIDA-X.component/Contents/{Info.plist,PkgInfo,MacOS/AIDA-X}`) and LV2 bundle (`target/bundled/AIDA-X.lv2/`) integrated into `cargo xtask bundle aidadx_plugin` (`xtask/src/main.rs`) and `.github/workflows/rust.yml`
- [x] LV2 control port (`4..=24` with port `21` `lv2_enabled` inverted bypass + `25..=27` `ModelInSize`/`MeterIn`/`MeterOut`) and audio/atom port (`0..=3`) mappings match DPF URIs 1:1 (`http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader`, `#DPF_UI`, `#json`, `#cabinet`, `#portGroup_dpf_mono`)
- [x] Validated with `sord_validate` (0 errors across 2,260 OWL restrictions), `lv2info`, `lv2bench`, `clap-validator`, `pluginval --strictness-level 5`, C-ABI `auval`-style test suite (`crates/aidadx_plugin/tests/lv2_and_au.rs`), and `auval -v aufx aida Aida` in macOS CI
- [x] Header-only LV2 wrapper for embedded systems (MOD Dwarf, Portenta-X8) — `src/aidadx-lv2-plugin.h` (verified under strict `-std=c11` standalone + `<lv2/core/lv2.h>` and `-std=c++17 -Wall -Wextra -Werror -pedantic`)

## Implementation Notes
- `crates/aidadx_plugin/src/editor.rs` exposes `DirectEditorHost` and `spawn_direct_editor`, allowing both LV2 (`lv2ui_descriptor` -> `ui:X11UI` / `ui:WindowsUI` / `ui:CocoaUI`) and macOS AUv2 (`kAudioUnitProperty_CocoaUI` -> `CocoaAUView_aufx_aida_Aida`) to embed the exact same Comp 3 `WgpuUiBackend` editor as VST3 and CLAP.
- LV2 category: `lv2:SimulatorPlugin , lv2:Plugin , doap:Project`.
- Headless embedded builds are supported via `cargo build -p aidadx_plugin --no-default-features --features lv2`.

## Audit 2026-11-07
Branch `ticket-009-au-lv2-backends` (commit 3263d88) changes the **C++/DPF** code (only a C header src/aidadx-lv2-plugin.h + Info.plist) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — re-implemented cleanly in Rust (`crates/aidadx_plugin` + `xtask`).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
