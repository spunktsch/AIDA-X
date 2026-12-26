//! Parser for DPF (DISTRHO Plugin Framework) VST3/CLAP state blobs.
//!
//! Both `DistrhoPluginVST3.cpp` and `DistrhoPluginCLAP.cpp` serialize plugin state
//! into identical NUL-separated text streams with no header or length prefix,
//! terminated by `\xfe` (followed by a trailing `\0`):
//!
//! - Optional `__dpf_program__\0<uint>\0` (ignored for AIDA-X)
//! - Optional `__dpf_state_begin__\0` `<key>\0<value>\0` ... `__dpf_state_end__\0`
//! - Optional `__dpf_parameters_begin__\0` `<symbol>\0<value>\0` ... `__dpf_parameters_end__\0`
//! - Terminator `\xfe` (optional trailing `\0`)

use std::collections::BTreeMap;

use nih_plug::params::persist;
use nih_plug::prelude::PluginState;
use nih_plug::wrapper::state::ParamValue;

use crate::parameters::{STATE_KEY_CABINET, STATE_KEY_MODEL};

const MARKER_PROGRAM: &str = "__dpf_program__";
const MARKER_STATE_BEGIN: &str = "__dpf_state_begin__";
const MARKER_STATE_END: &str = "__dpf_state_end__";
const MARKER_PARAMS_BEGIN: &str = "__dpf_parameters_begin__";
const MARKER_PARAMS_END: &str = "__dpf_parameters_end__";
const TERMINATOR: u8 = 0xfe;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    None,
    State,
    Parameters,
}

/// Map a DPF parameter symbol + raw ASCII value string to the typed plain
/// [`ParamValue`] expected by `nih-plug`.
///
/// Unknown symbols (such as output meters or future parameters) return `None`
/// and are silently skipped. Non-finite floats and invalid integers also return
/// `None`.
fn parse_dpf_param_value(symbol: &str, raw_value: &str) -> Option<ParamValue> {
    let float_range = match symbol {
        // Continuous float parameters (ranges match DistrhoPluginCommon.hpp & parameters.rs)
        "ANTIALIASING" => Some((0.0_f32, 100.0_f32)),
        "PREGAIN" => Some((-12.0, 12.0)),
        "BASS" | "MID" | "TREBLE" | "DEPTH" | "PRESENCE" => Some((-8.0, 8.0)),
        "BFREQ" => Some((75.0, 600.0)),
        "MFREQ" => Some((150.0, 5000.0)),
        "MIDQ" => Some((0.2, 5.0)),
        "TFREQ" => Some((1000.0, 4000.0)),
        "MASTER" => Some((-15.0, 15.0)),
        "PARAM1" | "PARAM2" => Some((0.0, 1.0)),
        "IR1Dist" | "IR1Pos" | "IR1Angle" | "IR2Dist" | "IR2Pos" | "IR2Angle" | "IRBlend" => {
            Some((0.0, 1.0))
        }
        _ => None,
    };
    if let Some((min, max)) = float_range {
        let v: f32 = raw_value.trim().parse().ok()?;
        if !v.is_finite() {
            return None;
        }
        let clamped = v.clamp(min, max);
        return Some(ParamValue::F32(if clamped == 0.0 { 0.0 } else { clamped }));
    }

    match symbol {
        // Boolean parameters (serialized by DPF as integer "0" or "1")
        "NETBYPASS" | "EQBYPASS" | "CABSIMBYPASS" | "dpf_bypass" | "DCBLOCKER" => {
            let v = parse_dpf_int(raw_value)?;
            Some(ParamValue::Bool(v != 0))
        }
        // Enum parameters (serialized by DPF as integer index "0" or "1")
        "EQPOS" => match parse_dpf_int(raw_value)? {
            0 => Some(ParamValue::String(String::from("post"))),
            1 => Some(ParamValue::String(String::from("pre"))),
            _ => None,
        },
        "MTYPE" => match parse_dpf_int(raw_value)? {
            0 => Some(ParamValue::String(String::from("peak"))),
            1 => Some(ParamValue::String(String::from("bandpass"))),
            _ => None,
        },
        _ => None,
    }
}

/// Parse a DPF integer token (accepts `"0"`, `"1"`, or rounded float strings like `"1.0"`).
fn parse_dpf_int(raw_value: &str) -> Option<i32> {
    let trimmed = raw_value.trim();
    if let Ok(i) = trimmed.parse::<i32>() {
        return Some(i);
    }
    let f: f64 = trimmed.parse().ok()?;
    if !f.is_finite() {
        return None;
    }
    let rounded = f.round();
    if rounded >= i32::MIN as f64 && rounded <= i32::MAX as f64 {
        Some(rounded as i32)
    } else {
        None
    }
}

/// Parse a DPF VST3/CLAP state blob into a [`PluginState`].
///
/// Bare DPF parameter symbols are stored directly in `PluginState::params`;
/// `nih-plug` invokes `AidaX::filter_state` before loading them, which migrates
/// them to the active format's ID scheme (`CLAP` or `VST3`).
///
/// State field values (`"json"` and `"cabinet"`) are JSON-encoded strings as
/// required by `AidaParams::deserialize_fields`.
///
/// Returns `None` if `bytes` does not contain valid DPF section markers and
/// framing terminated by `\xfe`.
pub fn parse_dpf_state(bytes: &[u8]) -> Option<PluginState> {
    if bytes.is_empty() {
        return None;
    }

    let term_pos = bytes.iter().position(|&b| b == TERMINATOR)?;
    let body = &bytes[..term_pos];

    // DPF allows either `\xfe` right at the end or `\xfe\0`.
    let trailing = &bytes[term_pos + 1..];
    if !trailing.is_empty() && trailing != [0u8] {
        return None;
    }

    // DPF terminates every token (including the last section marker) with '\0' before '\xfe'.
    if !body.ends_with(&[0u8]) {
        return None;
    }
    let tokens_bytes = &body[..body.len() - 1];
    if tokens_bytes.is_empty() {
        return None;
    }

    let mut tokens = tokens_bytes.split(|&b| b == 0u8);
    let mut section = Section::None;
    let mut saw_marker = false;
    let mut params = BTreeMap::new();
    let mut fields = BTreeMap::new();

    while let Some(tok_bytes) = tokens.next() {
        let token = std::str::from_utf8(tok_bytes).ok()?;

        match section {
            Section::None => match token {
                MARKER_PROGRAM => {
                    // Consume and skip the program index token.
                    let _program_val = std::str::from_utf8(tokens.next()?).ok()?;
                    saw_marker = true;
                }
                MARKER_STATE_BEGIN => {
                    section = Section::State;
                    saw_marker = true;
                }
                MARKER_PARAMS_BEGIN => {
                    section = Section::Parameters;
                    saw_marker = true;
                }
                _ => return None,
            },
            Section::State => {
                if token == MARKER_STATE_END {
                    section = Section::None;
                    continue;
                }
                let val_bytes = tokens.next()?;
                let raw_val = std::str::from_utf8(val_bytes).ok()?;
                if token == STATE_KEY_MODEL || token == STATE_KEY_CABINET {
                    let json_encoded = persist::serialize_field(raw_val).ok()?;
                    fields.insert(String::from(token), json_encoded);
                }
            }
            Section::Parameters => {
                if token == MARKER_PARAMS_END {
                    section = Section::None;
                    continue;
                }
                let val_bytes = tokens.next()?;
                let raw_val = std::str::from_utf8(val_bytes).ok()?;
                if let Some(value) = parse_dpf_param_value(token, raw_val) {
                    params.insert(String::from(token), value);
                }
            }
        }
    }

    if !saw_marker || section != Section::None {
        return None;
    }

    Some(PluginState {
        version: String::from(env!("CARGO_PKG_VERSION")),
        params,
        fields,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parameters::{
        AidaParams, EqPositionParam, MidTypeParam, ParamIdScheme, PARAMETER_SYMBOLS,
    };
    use nih_plug::params::Params;

    fn build_dpf_blob(
        program: Option<&str>,
        state_entries: &[(&str, &str)],
        param_entries: &[(&str, &str)],
        trailing_nul: bool,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(p) = program {
            out.extend_from_slice(MARKER_PROGRAM.as_bytes());
            out.push(0);
            out.extend_from_slice(p.as_bytes());
            out.push(0);
        }
        if !state_entries.is_empty() {
            out.extend_from_slice(MARKER_STATE_BEGIN.as_bytes());
            out.push(0);
            for (k, v) in state_entries {
                out.extend_from_slice(k.as_bytes());
                out.push(0);
                out.extend_from_slice(v.as_bytes());
                out.push(0);
            }
            out.extend_from_slice(MARKER_STATE_END.as_bytes());
            out.push(0);
        }
        if !param_entries.is_empty() {
            out.extend_from_slice(MARKER_PARAMS_BEGIN.as_bytes());
            out.push(0);
            for (k, v) in param_entries {
                out.extend_from_slice(k.as_bytes());
                out.push(0);
                out.extend_from_slice(v.as_bytes());
                out.push(0);
            }
            out.extend_from_slice(MARKER_PARAMS_END.as_bytes());
            out.push(0);
        }
        out.push(TERMINATOR);
        if trailing_nul {
            out.push(0);
        }
        out
    }

    fn all_sample_params() -> Vec<(&'static str, &'static str)> {
        vec![
            ("ANTIALIASING", "75.125"),
            ("PREGAIN", "-3.5"),
            ("NETBYPASS", "1"),
            ("EQBYPASS", "1"),
            ("EQPOS", "1"),
            ("BASS", "2.25"),
            ("BFREQ", "420.5"),
            ("MID", "-1.75"),
            ("MFREQ", "1234.56789012"),
            ("MIDQ", "1.414"),
            ("MTYPE", "1"),
            ("TREBLE", "3.1"),
            ("TFREQ", "2800"),
            ("DEPTH", "-4"),
            ("PRESENCE", "5.5"),
            ("MASTER", "-6.25"),
            ("CABSIMBYPASS", "1"),
            ("dpf_bypass", "1"),
            ("PARAM1", "0.333333343267"),
            ("PARAM2", "0.875"),
            ("DCBLOCKER", "0"),
        ]
    }

    #[test]
    fn parses_exact_dpf_wire_format_cabinet_before_json() {
        let blob = build_dpf_blob(
            None,
            &[
                ("cabinet", "/ir/cab.wav"),
                ("json", "/models/amp.json"),
            ],
            &all_sample_params(),
            true,
        );

        let state = parse_dpf_state(&blob).expect("valid DPF blob must parse");
        assert_eq!(
            state.fields.get("cabinet").map(String::as_str),
            Some("\"/ir/cab.wav\"")
        );
        assert_eq!(
            state.fields.get("json").map(String::as_str),
            Some("\"/models/amp.json\"")
        );
        assert_eq!(state.params.len(), PARAMETER_SYMBOLS.len());
        assert!(matches!(state.params.get("ANTIALIASING"), Some(ParamValue::F32(v)) if (*v - 75.125).abs() < 1e-4));
        assert!(matches!(state.params.get("PREGAIN"), Some(ParamValue::F32(v)) if (*v - (-3.5)).abs() < 1e-4));
        assert!(matches!(state.params.get("NETBYPASS"), Some(ParamValue::Bool(true))));
        assert!(matches!(state.params.get("EQBYPASS"), Some(ParamValue::Bool(true))));
        assert!(matches!(state.params.get("EQPOS"), Some(ParamValue::String(s)) if s == "pre"));
        assert!(matches!(state.params.get("MTYPE"), Some(ParamValue::String(s)) if s == "bandpass"));
        assert!(matches!(state.params.get("dpf_bypass"), Some(ParamValue::Bool(true))));
        assert!(matches!(state.params.get("DCBLOCKER"), Some(ParamValue::Bool(false))));
        #[allow(clippy::excessive_precision)]
        {
            assert!(matches!(state.params.get("MFREQ"), Some(ParamValue::F32(v)) if (*v - 1234.56789012_f32).abs() < 1e-4));
            assert!(matches!(state.params.get("PARAM1"), Some(ParamValue::F32(v)) if (*v - 0.333333343267_f32).abs() < 1e-6));
        }
    }

    #[test]
    fn parses_json_before_cabinet_and_without_trailing_nul() {
        let blob = build_dpf_blob(
            Some("0"),
            &[
                ("json", "C:\\models\\lead.json"),
                ("cabinet", ""),
            ],
            &[("PREGAIN", "6"), ("EQPOS", "0"), ("MTYPE", "0")],
            false,
        );

        let state = parse_dpf_state(&blob).expect("valid DPF blob must parse");
        assert_eq!(
            state.fields.get("json").map(String::as_str),
            Some("\"C:\\\\models\\\\lead.json\"")
        );
        assert_eq!(
            state.fields.get("cabinet").map(String::as_str),
            Some("\"\"")
        );
        assert!(matches!(state.params.get("PREGAIN"), Some(ParamValue::F32(v)) if (*v - 6.0).abs() < 1e-4));
        assert!(matches!(state.params.get("EQPOS"), Some(ParamValue::String(s)) if s == "post"));
        assert!(matches!(state.params.get("MTYPE"), Some(ParamValue::String(s)) if s == "peak"));
    }

    #[test]
    fn handles_missing_sections_unknown_symbols_and_non_finite_floats() {
        let only_state = build_dpf_blob(
            None,
            &[("unknown_key", "ignored"), ("json", "default")],
            &[],
            true,
        );
        let state = parse_dpf_state(&only_state).expect("state-only blob should parse");
        assert_eq!(state.fields.get("json").map(String::as_str), Some("\"default\""));
        assert!(!state.fields.contains_key("unknown_key"));
        assert!(state.params.is_empty());

        let only_params = build_dpf_blob(
            None,
            &[],
            &[
                ("MeterIn", "0.5"),
                ("UNKNOWN", "123"),
                ("BASS", "NaN"),
                ("MID", "inf"),
                ("TREBLE", "-inf"),
                ("DEPTH", "1.5"),
                ("EQPOS", "2"),
            ],
            true,
        );
        let state = parse_dpf_state(&only_params).expect("params-only blob should parse");
        assert!(state.fields.is_empty());
        assert_eq!(state.params.len(), 1);
        assert!(matches!(state.params.get("DEPTH"), Some(ParamValue::F32(v)) if (*v - 1.5).abs() < 1e-4));
    }

    #[test]
    fn rejects_malformed_truncated_and_garbage_inputs() {
        assert!(parse_dpf_state(b"").is_none());
        assert!(parse_dpf_state(b"{}").is_none());
        assert!(parse_dpf_state(b"\xfe\0").is_none());
        assert!(parse_dpf_state(b"__dpf_state_begin__\0json\0a\0").is_none()); // missing terminator
        assert!(parse_dpf_state(b"__dpf_state_begin__\0json\0a\0\xfe\0").is_none()); // unclosed section
        assert!(parse_dpf_state(b"__dpf_parameters_begin__\0BASS\0\xfe\0").is_none()); // odd token count
        assert!(parse_dpf_state(b"__dpf_state_begin__\0__dpf_state_end__\0\xfeextra").is_none());
        assert!(parse_dpf_state(b"not_a_marker\0foo\0\xfe\0").is_none());
        assert!(parse_dpf_state(b"__dpf_program__\0\xfe\0").is_none());
    }

    #[test]
    fn round_trips_into_aida_params_for_clap_and_vst3() {
        use nih_plug::params::Param;

        for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
            let blob = build_dpf_blob(
                None,
                &[
                    ("cabinet", "/tmp/ir.flac"),
                    ("json", "/tmp/model.json"),
                ],
                &all_sample_params(),
                true,
            );
            let mut state = parse_dpf_state(&blob).expect("parse should succeed");
            crate::parameters::migrate_symbol_keys(&mut state.params, scheme);

            let params = AidaParams::new(scheme);
            let param_map: std::collections::HashMap<_, _> = params
                .param_map()
                .into_iter()
                .map(|(id, ptr, _)| (id, ptr))
                .collect();

            assert_eq!(state.params.len(), crate::parameters::PARAMETER_SYMBOLS.len());
            assert_eq!(param_map.len(), crate::parameters::TOTAL_NIH_PLUG_PARAMETERS);
            for (id, value) in &state.params {
                let ptr = *param_map.get(id).expect("migrated ID must exist in param_map");
                unsafe {
                    match (ptr, value) {
                        (nih_plug::params::internals::ParamPtr::FloatParam(p), ParamValue::F32(v)) => {
                            let norm = (*p).preview_normalized(*v);
                            assert!((0.0..=1.0).contains(&norm), "{id} value {v} normalized to {norm}");
                        }
                        (nih_plug::params::internals::ParamPtr::BoolParam(_), ParamValue::Bool(_)) => {}
                        (nih_plug::params::internals::ParamPtr::EnumParam(p), ParamValue::String(s)) => {
                            assert!((*p).set_from_id(s), "{id} rejected enum id {s}");
                        }
                        other => panic!("unexpected param type match for {id}: {other:?}"),
                    }
                }
            }
            params.deserialize_fields(&state.fields);

            assert_eq!(*params.model_file.read().unwrap(), "/tmp/model.json");
            assert_eq!(*params.cabinet_file.read().unwrap(), "/tmp/ir.flac");
            assert_eq!(params.eq_pos.value(), EqPositionParam::Pre);
            assert_eq!(params.mid_type.value(), MidTypeParam::Bandpass);
            let snap = params.snapshot();
            assert!(snap.gate.bypass, "legacy preset must keep gate bypassed");
            assert!(!snap.tuner.active, "legacy preset must keep tuner inactive");
            assert!(snap.delay.bypass, "legacy preset must keep delay bypassed");
            assert!(snap.reverb.bypass, "legacy preset must keep reverb bypassed");
        }
    }

    #[test]
    fn clamps_out_of_range_finite_floats_and_normalizes_negative_zero() {
        let blob = build_dpf_blob(
            None,
            &[],
            &[
                ("PREGAIN", "999"),
                ("BFREQ", "-100"),
                ("ANTIALIASING", "1000"),
                ("MASTER", "-99"),
                ("BASS", "-0.0"),
                ("MID", "NaN"),
                ("TREBLE", "inf"),
                ("DEPTH", "-inf"),
            ],
            true,
        );

        let state = parse_dpf_state(&blob).expect("blob with out-of-range finite floats should parse");
        assert!(matches!(state.params.get("PREGAIN"), Some(ParamValue::F32(v)) if *v == 12.0));
        assert!(matches!(state.params.get("BFREQ"), Some(ParamValue::F32(v)) if *v == 75.0));
        assert!(matches!(state.params.get("ANTIALIASING"), Some(ParamValue::F32(v)) if *v == 100.0));
        assert!(matches!(state.params.get("MASTER"), Some(ParamValue::F32(v)) if *v == -15.0));
        assert!(matches!(state.params.get("BASS"), Some(ParamValue::F32(v)) if *v == 0.0 && v.is_sign_positive()));
        assert!(!state.params.contains_key("MID"));
        assert!(!state.params.contains_key("TREBLE"));
        assert!(!state.params.contains_key("DEPTH"));
    }

    #[test]
    fn dpf_v1_2_spatial_ir_params_parse_and_migrate() {
        let blob = build_dpf_blob(
            None,
            &[],
            &[
                ("IR1Dist", "0.25"),
                ("IR1Pos", "0.75"),
                ("IR1Angle", "0.1"),
                ("IR2Dist", "0.9"),
                ("IR2Pos", "0.2"),
                ("IR2Angle", "0.8"),
                ("IRBlend", "0.6"),
                ("IRMic1Type", "1"), // read-only output ignored cleanly
            ],
            true,
        );

        let mut state = parse_dpf_state(&blob).expect("v1.2.0 spatial DPF blob must parse");
        assert!(!state.params.contains_key("IRMic1Type"));
        crate::parameters::migrate_symbol_keys(&mut state.params, ParamIdScheme::Clap);
        crate::parameters::populate_missing_extended_defaults(&mut state.params);

        let blend_key = crate::parameters::dpf_compatible_param_id("IRBlend", 93);
        let dist_key = crate::parameters::dpf_compatible_param_id("IR1Dist", 87);
        assert!(matches!(state.params.get(&dist_key), Some(ParamValue::F32(v)) if (*v - 0.25).abs() < 1e-6));
        assert!(matches!(state.params.get(&blend_key), Some(ParamValue::F32(v)) if (*v - 0.6).abs() < 1e-6));
    }
}
