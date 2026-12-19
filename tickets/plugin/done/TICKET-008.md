---
id: TICKET-008
status: done
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-15
---

# Implement VST3 and CLAP plugin backends

## Description
Create plugin entry points for VST3 and CLAP formats. The core audio pipeline from `aidadx_core` is format-agnostic; this ticket wraps it in the required plugin framework and embeds the GPU-accelerated Comp 3 amp-head editor.

## Acceptance Criteria
- [x] `aidadx_plugin` crate with VST3 and CLAP features (`clap`, `vst3`, `ui`, `standalone`)
- [x] VST3 implementation (`nih-plug` `AidaXVst3` + `IPlugView` / `IPlugViewContentScaleSupport` GUI editor)
- [x] CLAP implementation (`nih-plug` `AidaXClap` + `CLAP_EXT_GUI` / `clap_plugin_gui` GUI editor)
- [x] Plugin label: `"AIDA_X"`, unique ID: `"aida"` (DPF-identical VST3 class ID / CLAP id, `TICKET-020`)
- [x] Brand: `"AIDA DSP"`, URI: `"http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader"`
- [x] All 24 parameters initialized with correct names, units, ranges, enums (21 host parameters `0..=20` with DPF-compatible host IDs + 3 read-only outputs `ModelInSize`, `MeterIn`, `MeterOut` via `PluginOutputs` and live-rendered in `AidaPluginEditor`)
- [x] State serialization/deserialization (JSON state persisting all 21 parameters + DPF state keys `json`/`cabinet` and `filter_state` bare-symbol migration; foreign C++ DPF NUL-blob import tracked separately in `TICKET-023`)
- [x] Sample rate and buffer size change callbacks (`AidaX::initialize` + lock-free `PluginHostTelemetry` feeding the GUI top utility bar)
- [x] Audio input/output port configuration (1 in / 1 out, optional stereo 2/2)
- [x] CLAP features: `"audio-effect"`, `"multi-effects"`, `"mono"`
- [x] VST3 categories: `"Fx|Dynamics|Mono"`
- [x] Built and validated against host ABI & live GUI editor lifecycle (`clap-validator 0.3.2` + `pluginval 1.0.4 --strictness-level 5` including `Editor`, `Open editor whilst processing`, and `Editor Automation`; interactive DAW smoke test tracked in `TICKET-021`)

## Implementation Notes
- **DSP & Loader Integration:** `AidaX<F: HostFormat>` drives the lock-free `aidadx_core::pipeline::AidaEngine` (anti-aliasing LPF, RTNeural dynamic LSTM/GRU model, 5-band tone stack + presence/depth, DC blocker, two-stage partitioned cabinet IR convolver) and background `FileLoader` (`Arc<FileLoader>`).
- **Embedded Comp 3 GUI Editor (`crates/aidadx_plugin/src/editor.rs`):**
  - `AidaPluginEditor` implements `nih_plug::prelude::Editor` (`1280x720` default 16:9 logical stage, HiDPI `set_scale_factor` support) backed directly by `aidadx_ui::backend::WgpuUiBackend` (`wgpu 23` + `egui 0.30` + `egui-wgpu 0.30` with all 7 trilinear-mipmapped `Rgba8UnormSrgb` hardware plates and 5 self-hosted `.ttf` fonts).
  - Native parent-window embedding across all 3 desktop OSes without legacy `baseview`/OpenGL dependencies:
    - **Linux/Unix (`X11Window`):** dedicated `x11-dl` `Display*` child window & 60 Hz Vulkan/GL render thread.
    - **Windows (`Win32Hwnd`):** child `HWND` (`windows-sys`) with `WM_TIMER` 60 Hz DX12/Vulkan swapchain and mouse/wheel/keyboard forwarding.
    - **macOS (`AppKitNsView`):** flipped `AidaXPluginEditorMacView` (`NSView` subclass via Objective-C runtime FFI) with Retina `backingScaleFactor`, `NSRunLoopCommonModes` timer, and Metal swapchain.
  - Prefer `wgpu::Backends::PRIMARY` (`Vulkan` / `DX12` / `Metal`) before `GL` fallback so opening the plugin editor never disturbs an OpenGL context bound on the DAW's GUI thread.
  - Non-blocking native file dialogs (`rfd` on a detached worker thread) and automatic sibling-directory preset scanning (`crates/aidadx_plugin/src/files.rs`) wired to `NihPlugEditSink`.

## Checklist
- [x] Code implemented
- [x] Tests written (`tests/host_behaviour.rs`, `tests/no_alloc.rs`, `tests/plugin_editor.rs`)
- [x] Self-review passed (`clippy -D warnings`, `clap-validator`, `pluginval --strictness-level 5`, Windows MinGW cross-bundle)
- [x] PR created (PR #1 `integration/rust-core` -> `main`)
- [ ] Merged
