//! JSON parser for AIDA-X model files (RTNeural / Keras-style export).
//!
//! Format (as read by `loadModelFromStream` in `aidadsp-plugin.cpp` and
//! `RTNeural::json_parser`):
//!
//! ```json
//! {
//!   "in_shape": [null, null, 1],
//!   "in_skip": 0,          // optional number, 0 or 1
//!   "in_gain": 0.0,        // optional number, dB
//!   "out_gain": 0.0,       // optional number, dB
//!   "layers": [
//!     { "type": "lstm", "activation": "", "shape": [null, null, 12],
//!       "weights": [ W[in][4H], U[H][4H], b[4H] ] },
//!     { "type": "dense", "activation": "", "shape": [null, null, 1],
//!       "weights": [ W[H][1], b[1] ] }
//!   ]
//! }
//! ```
//!
//! Other top-level keys (`metadata`, `input_batch`, `output_batch`, ...) are ignored.

use crate::model::types::{
    LayerConfig, LayerType, ModelConfig, ModelError, ModelMetadata, ModelResult, WeightArray,
};

use serde_json::Value;

fn parse_err(msg: impl Into<String>) -> ModelError {
    ModelError::Parse(msg.into())
}

fn parse_shape(v: &Value, what: &str) -> ModelResult<Vec<Option<i64>>> {
    let arr = v
        .as_array()
        .ok_or_else(|| parse_err(format!("`{what}` must be an array")))?;
    arr.iter()
        .map(|d| match d {
            Value::Null => Ok(None),
            Value::Number(n) => n
                .as_i64()
                .map(Some)
                .ok_or_else(|| parse_err(format!("`{what}` contains a non-integer dimension"))),
            _ => Err(parse_err(format!("`{what}` contains an invalid dimension"))),
        })
        .collect()
}

/// Flattens a (possibly nested) rectangular JSON array of numbers.
fn parse_weight_array(v: &Value) -> ModelResult<WeightArray> {
    fn walk(v: &Value, depth: usize, shape: &mut Vec<usize>, data: &mut Vec<f32>) -> ModelResult<()> {
        match v {
            Value::Number(n) => {
                if depth != shape.len() {
                    return Err(parse_err("ragged weight array"));
                }
                data.push(n.as_f64().ok_or_else(|| parse_err("invalid weight value"))? as f32);
                Ok(())
            }
            Value::Array(items) => {
                if depth == shape.len() {
                    // First time we reach this depth: it defines the extent.
                    if !data.is_empty() {
                        return Err(parse_err("ragged weight array"));
                    }
                    shape.push(items.len());
                } else if depth > shape.len() || shape[depth] != items.len() {
                    return Err(parse_err("ragged weight array"));
                }
                for item in items {
                    walk(item, depth + 1, shape, data)?;
                }
                Ok(())
            }
            _ => Err(parse_err("weights must be numbers")),
        }
    }

    let mut shape = Vec::new();
    let mut data = Vec::new();
    walk(v, 0, &mut shape, &mut data)?;
    if shape.iter().product::<usize>() != data.len() {
        return Err(parse_err("ragged weight array"));
    }
    Ok(WeightArray { shape, data })
}

fn parse_layer(v: &Value) -> ModelResult<LayerConfig> {
    let type_str = v
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| parse_err("layer is missing `type`"))?;
    let layer_type = match type_str {
        "gru" => LayerType::Gru,
        "lstm" => LayerType::Lstm,
        "dense" | "time-distributed-dense" => LayerType::Dense,
        other => return Err(ModelError::Unsupported(format!("layer type `{other}`"))),
    };
    let activation = v
        .get("activation")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let shape = parse_shape(v.get("shape").ok_or_else(|| parse_err("layer is missing `shape`"))?, "shape")?;
    let weights = v
        .get("weights")
        .and_then(Value::as_array)
        .ok_or_else(|| parse_err("layer is missing `weights` array"))?
        .iter()
        .map(parse_weight_array)
        .collect::<ModelResult<Vec<_>>>()?;

    Ok(LayerConfig {
        layer_type,
        activation,
        shape,
        weights,
    })
}

fn parse_non_empty_str(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn parse_finite_f32(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32).filter(|x| x.is_finite())
}

/// Parses and validates optional `in_skip` (`0` or `1`; missing or non-numeric defaults to `0`).
pub fn parse_in_skip(root: &Value) -> ModelResult<i64> {
    let in_skip = match root.get("in_skip") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) as i64,
        _ => 0,
    };
    if !(0..=1).contains(&in_skip) {
        return Err(ModelError::Unsupported(format!(
            "in_skip = {in_skip} (only 0 or 1 supported)"
        )));
    }
    Ok(in_skip)
}

/// Parses a finite numeric gain field in dB from `root[key]`, defaulting to `0.0`.
pub fn parse_gain_db(root: &Value, key: &str) -> f32 {
    root.get(key).and_then(parse_finite_f32).unwrap_or(0.0)
}

/// Parses an optional finite numeric calibration level in dBu (`metadata.<key>` takes
/// precedence over top-level `root.<key>`). Strictly numeric: string/bool/null/non-finite
/// values return `None`.
pub fn parse_level_dbu(root: &Value, key: &str) -> Option<f32> {
    let metadata = root.get("metadata").and_then(Value::as_object);
    metadata
        .and_then(|m| m.get(key))
        .and_then(parse_finite_f32)
        .or_else(|| root.get(key).and_then(parse_finite_f32))
}

/// Parses the native training sample rate (`root.samplerate` -> `root.sample_rate` ->
/// `metadata.samplerate` -> `metadata.sample_rate`), accepting numeric values first with
/// a trimmed numeric string fallback for legacy models (e.g. `"48000"`).
/// Defaults to [`crate::model::sr_correction::DEFAULT_MODEL_SAMPLE_RATE`] (`48_000.0`).
pub fn parse_sample_rate(root: &Value) -> f64 {
    let parse_positive_sr = |v: &Value| -> Option<f64> {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            .filter(|&sr| sr.is_finite() && sr > 0.0)
    };
    let metadata = root.get("metadata").and_then(Value::as_object);
    root.get("samplerate")
        .and_then(parse_positive_sr)
        .or_else(|| root.get("sample_rate").and_then(parse_positive_sr))
        .or_else(|| {
            metadata
                .and_then(|m| m.get("samplerate"))
                .and_then(parse_positive_sr)
        })
        .or_else(|| {
            metadata
                .and_then(|m| m.get("sample_rate"))
                .and_then(parse_positive_sr)
        })
        .unwrap_or(crate::model::sr_correction::DEFAULT_MODEL_SAMPLE_RATE)
}

/// Parses descriptive, evaluation, and positional parameter-label [`ModelMetadata`]
/// shared across RNN and WaveNet models (`metadata.*` takes precedence over top-level `root.*`).
///
/// - `gear_make` falls back to legacy AIDA-X `based` when `gear_make` is absent.
/// - `esr` and `snr_db` are strictly numeric & finite (`!is_finite()` or non-number -> `None`).
/// - `param_names` preserves positional conditioning channel mapping (`index 0` = `PARAM1`,
///   `index 1` = `PARAM2`), clamping to at most 2 entries and trimming trailing empty entries
///   while preserving a leading empty slot (e.g. `["", "Tone"]` keeps `"Tone"` at `PARAM2`).
pub fn parse_model_metadata(root: &Value) -> ModelMetadata {
    let meta = root.get("metadata").and_then(Value::as_object);
    let get_str = |key: &str| -> Option<String> {
        meta.and_then(|m| m.get(key))
            .and_then(parse_non_empty_str)
            .or_else(|| root.get(key).and_then(parse_non_empty_str))
    };
    let get_f32 = |key: &str| -> Option<f32> {
        meta.and_then(|m| m.get(key))
            .and_then(parse_finite_f32)
            .or_else(|| root.get(key).and_then(parse_finite_f32))
    };

    let param_names = meta
        .and_then(|m| m.get("param_names"))
        .and_then(Value::as_array)
        .or_else(|| root.get("param_names").and_then(Value::as_array))
        .map(|arr| {
            let mut names: Vec<String> = arr
                .iter()
                .take(2)
                .map(|v| parse_non_empty_str(v).unwrap_or_default())
                .collect();
            while names.last().is_some_and(|s| s.is_empty()) {
                names.pop();
            }
            names
        })
        .unwrap_or_default();

    ModelMetadata {
        name: get_str("name"),
        author: get_str("author"),
        gear_make: get_str("gear_make").or_else(|| get_str("based")),
        license: get_str("license"),
        esr: get_f32("esr"),
        snr_db: get_f32("snr_db"),
        param_names,
    }
}

/// Parses a model JSON document. Optional fields follow the C++ loader:
/// a non-numeric or missing `in_skip`/`in_gain`/`out_gain` falls back to 0 / 0 dB / 0 dB.
pub fn parse_model(json_str: &str) -> ModelResult<ModelConfig> {
    let trimmed = json_str.strip_prefix('\u{FEFF}').unwrap_or(json_str);
    let root: Value =
        serde_json::from_str(trimmed).map_err(|e| parse_err(format!("invalid JSON: {e}")))?;
    parse_model_value(&root)
}

pub fn parse_model_value(root: &Value) -> ModelResult<ModelConfig> {
    let in_shape = parse_shape(
        root.get("in_shape").ok_or_else(|| parse_err("missing `in_shape`"))?,
        "in_shape",
    )?;
    if in_shape.last().copied().flatten().is_none() {
        return Err(parse_err("last dimension of `in_shape` must be an integer"));
    }

    let in_skip = parse_in_skip(root)?;
    let in_gain = parse_gain_db(root, "in_gain");
    let out_gain = parse_gain_db(root, "out_gain");
    let input_level_dbu = parse_level_dbu(root, "input_level_dbu");
    let output_level_dbu = parse_level_dbu(root, "output_level_dbu");
    let sample_rate = parse_sample_rate(root);
    let metadata = parse_model_metadata(root);

    let layers = root
        .get("layers")
        .and_then(Value::as_array)
        .ok_or_else(|| parse_err("missing `layers` array"))?
        .iter()
        .map(parse_layer)
        .collect::<ModelResult<Vec<_>>>()?;

    Ok(ModelConfig {
        in_shape,
        in_skip,
        in_gain,
        out_gain,
        input_level_dbu,
        output_level_dbu,
        sample_rate,
        metadata,
        layers,
    })
}
