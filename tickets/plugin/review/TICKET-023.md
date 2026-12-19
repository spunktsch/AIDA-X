---
id: TICKET-023
status: review
assignee:
priority: medium
created: 2026-11-07
updated: 2026-12-19
---

# nih-plug patch: import DPF state and report real CLAP parameter ranges

## Description
Follow-up of TICKET-020. Plugin/parameter IDs already match DPF, but projects saved with the C++ build lose model/IR paths and parameter values, because nih-plug only accepts its own JSON state. CLAP continuous parameters are exposed as 0..1 while DPF reports real ranges.

## Acceptance Criteria
- [x] Vendored/forked nih-plug (pinned) with optional hook `deserialize_foreign_state(&[u8]) -> Option<PluginState>` called when JSON parsing fails (`wrapper/state.rs`)
- [x] AIDA-X parses the DPF blob (`__dpf_state_begin__` json/cabinet ... `__dpf_parameters_begin__` symbol/value pairs ... `\xfe`) for VST3 and CLAP
- [x] CLAP param info reports plain ranges for continuous params (opt-in in the fork)
- [x] Bound the state length prefix: a huge prefix (e.g. u64::MAX) currently makes nih-plug allocate before reading and aborts the host (found in TICKET-021)
- [x] Tests with exact wire-format DPF state blobs (note: no pre-built C++ binaries or captured DAW blobs exist in this workspace, so blobs are constructed byte-for-byte from `modules/dpf/distrho/src/DistrhoPluginVST3.cpp` & `DistrhoPluginCLAP.cpp`)
- [ ] Patch proposed upstream to nih-plug (ready as `patches/nih-plug-dpf-compat.patch`, not yet submitted)

## Implementation Notes
See "## Findings" in TICKET-020.

- Vendored `nih-plug` pinned at commit `de421011f41a6d10fc8c7a6084e4f4dee0143683` under `vendor/nih-plug/` (excluding `.git/`, keeping `vendor/nih-plug/Cargo.toml` unmodified), wired via `[patch."https://github.com/robbert-vdh/nih-plug"]` in the root `Cargo.toml`.
- Exported clean upstream unified diff at `patches/nih-plug-dpf-compat.patch` covering 6 files:
  - `src/plugin.rs`: `Plugin::deserialize_foreign_state(bytes: &[u8]) -> Option<PluginState> { None }`.
  - `src/plugin/clap.rs`: `ClapPlugin::CLAP_USE_PLAIN_PARAM_RANGES: bool = false`.
  - `src/wrapper/state.rs`: exported `MAX_STATE_SIZE` (64 MiB); `deserialize_json<P: Plugin>` invokes `P::deserialize_foreign_state` on parse failure before `nih_debug_assert_failure!`.
  - `src/wrapper/vst3/wrapper.rs`: bounded `eof_pos - current_pos` (`0..=MAX_STATE_SIZE`) and `num_bytes_read` in `IComponent::set_state`; calls `state::deserialize_json::<P>`.
  - `src/wrapper/clap/wrapper.rs`: bounded chunked state reads in `ext_state_load` (prefixes `> MAX_STATE_SIZE`, including unprefixed DPF blobs starting with `__dpf_st` ≈ 8.39 EB, stream up to `MAX_STATE_SIZE` and call `P::deserialize_foreign_state` directly); added `normalized_to_clap_value`, `clap_value_to_normalized`, and `clap_mod_delta_to_normalized` (using `preview_plain(1.0) - preview_plain(0.0)` for modulation deltas) across params extension, `update_plain_value_by_hash`, and `handle_in_event`.
  - `src/wrapper/clap/context.rs`: `ClapGuiContext::raw_set_parameter_normalized` uses `normalized_to_clap_value`.
- Added `crates/aidadx_plugin/src/dpf_state.rs` implementing `parse_dpf_state(&[u8]) -> Option<PluginState>` for both CLAP and VST3 (wired in `lib.rs` with `CLAP_USE_PLAIN_PARAM_RANGES = true`).
- Updated existing CLAP tests in `crates/aidadx_plugin/tests/host_behaviour.rs`:
  - `antialiasing_off_label_round_trips`: expects plain `0..100` values (`100.0` -> `"100.0 %"`, `"50 %"` -> `50.0`) instead of normalized `0..1`.
  - `state_round_trip_is_reproducible`: uses in-range plain `ID_MFREQ = 1200.0` instead of `0.1`.
  - `empty_and_garbage_state_is_rejected`: now also exercises `u64::MAX` and `60 MiB` bogus length prefixes.
- Added integration tests for unprefixed DPF CLAP blobs, plain parameter ranges + `CLAP_EVENT_PARAM_MOD` deltas (including non-zero min `BFREQ`), and oversized (>64 MiB) unprefixed streams.
- Iter2 hardening: `dpf_state.rs` clamps out-of-range finite floats (rejecting non-finite values) and normalizes `-0.0` to `0.0`; `src/wrapper/vst3/wrapper.rs` uses `eof_pos.checked_sub(current_pos)` so backwards `Seek` streams are safely rejected without panicking.
- Verification: `54 passed; 0 failed; 1 ignored` for both default features and `--features vst3` (`cargo test -p aidadx_plugin`).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [ ] PR created (repo PR #1 already open; upstream nih-plug PR not yet submitted)
- [ ] Merged
