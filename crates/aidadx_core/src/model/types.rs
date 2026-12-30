//! Plain data types describing an AIDA-X / RTNeural model JSON file.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Error type for model parsing, validation and inference.
#[derive(Debug)]
pub enum ModelError {
    /// The JSON could not be parsed or does not follow the expected schema.
    Parse(String),
    /// The JSON is well-formed but describes a model AIDA-X cannot run.
    Unsupported(String),
    /// The inference backend (RTNeural) rejected the model.
    Backend(String),
    /// A tensor operation failed during model construction or inference.
    #[cfg(feature = "candle")]
    Candle(candle_core::Error),
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::Parse(msg) => write!(f, "model parse error: {msg}"),
            ModelError::Unsupported(msg) => write!(f, "unsupported model: {msg}"),
            ModelError::Backend(msg) => write!(f, "inference backend error: {msg}"),
            #[cfg(feature = "candle")]
            ModelError::Candle(e) => write!(f, "tensor error: {e}"),
        }
    }
}

impl std::error::Error for ModelError {}

#[cfg(feature = "candle")]
impl From<candle_core::Error> for ModelError {
    fn from(e: candle_core::Error) -> Self {
        ModelError::Candle(e)
    }
}

pub type ModelResult<T> = Result<T, ModelError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LayerType {
    Gru,
    Lstm,
    Dense,
}

impl LayerType {
    /// Number of stacked gates in the kernel/recurrent matrices (Keras layout).
    pub fn gate_count(self) -> usize {
        match self {
            LayerType::Gru => 3,
            LayerType::Lstm => 4,
            LayerType::Dense => 1,
        }
    }
}

impl fmt::Display for LayerType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayerType::Gru => write!(f, "gru"),
            LayerType::Lstm => write!(f, "lstm"),
            LayerType::Dense => write!(f, "dense"),
        }
    }
}

/// A dense, row-major N-dimensional array of weights as found in the JSON
/// (`[[...], [...]]` becomes `shape = [rows, cols]`).
#[derive(Debug, Clone, PartialEq)]
pub struct WeightArray {
    pub shape: Vec<usize>,
    pub data: Vec<f32>,
}

impl WeightArray {
    /// Row `i` of a 2-D array.
    pub fn row(&self, i: usize) -> &[f32] {
        let cols = self.shape[1];
        &self.data[i * cols..(i + 1) * cols]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerConfig {
    pub layer_type: LayerType,
    /// Activation name from the JSON (ignored by the RNN/Dense layers AIDA-X uses).
    pub activation: String,
    /// Raw `shape` field, e.g. `[null, null, 12]`.
    pub shape: Vec<Option<i64>>,
    /// Weight arrays in file order.
    pub weights: Vec<WeightArray>,
}

impl LayerConfig {
    /// Output size of the layer (`shape.back()` in RTNeural's parser).
    pub fn units(&self) -> usize {
        self.shape.last().copied().flatten().map(|n| n.max(0) as usize).unwrap_or(0)
    }
}

/// Descriptive, evaluation, and parameter-label metadata stored in `.aidax` / `.json` models.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear_make: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub esr: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snr_db: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_names: Vec<String>,
}

impl ModelMetadata {
    /// Returns `true` when all optional metadata fields are absent and `param_names` is empty.
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.author.is_none()
            && self.gear_make.is_none()
            && self.license.is_none()
            && self.esr.is_none()
            && self.snr_db.is_none()
            && self.param_names.is_empty()
    }
}

/// Off-RT snapshot of the active neural model's identity, calibration, sample rate,
/// and [`ModelMetadata`], published by `FileLoader` for UI / CLI / iOS consumers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveModelMetadata {
    pub architecture: String,
    pub input_size: usize,
    pub sample_rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_level_dbu: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_level_dbu: Option<f32>,
    #[serde(default)]
    pub metadata: ModelMetadata,
}

/// Standard nominal reference instrument level (+12.0 dBu, MOD Dwarf / standard Hi-Z).
pub const STANDARD_REF_DBU: f32 = 12.0;

/// Parsed model file. Gains are kept in dB exactly as stored in the JSON.
#[derive(Debug, Clone)]
pub struct ModelConfig {
    pub in_shape: Vec<Option<i64>>,
    /// `in_skip` (0 or 1): model output is added to the (gained) input signal.
    pub in_skip: i64,
    /// Input gain in dB (0.0 when absent).
    pub in_gain: f32,
    /// Output gain in dB (0.0 when absent).
    pub out_gain: f32,
    /// Optional capture input calibration level in dBu (`metadata.input_level_dbu` or top-level).
    pub input_level_dbu: Option<f32>,
    /// Optional capture output calibration level in dBu (`metadata.output_level_dbu` or top-level).
    pub output_level_dbu: Option<f32>,
    /// Native training sample rate in Hz (`48_000.0` when omitted).
    pub sample_rate: f64,
    /// Descriptive, evaluation, and parameter-label metadata (`metadata.*` or top-level).
    pub metadata: ModelMetadata,
    pub layers: Vec<LayerConfig>,
}

impl ModelConfig {
    /// Network input size (`in_shape.back()`): 1 = audio only, 2/3 = audio + params.
    pub fn input_size(&self) -> usize {
        self.in_shape.last().copied().flatten().map(|n| n.max(0) as usize).unwrap_or(0)
    }

    /// Hidden size of the recurrent (first) layer.
    pub fn hidden_size(&self) -> usize {
        self.layers.first().map(LayerConfig::units).unwrap_or(0)
    }

    /// Input gain in dB including `input_level_dbu` compensation vs [`STANDARD_REF_DBU`].
    pub fn effective_in_gain_db(&self) -> f32 {
        match self.input_level_dbu {
            Some(dbu) => self.in_gain + (STANDARD_REF_DBU - dbu),
            None => self.in_gain,
        }
    }

    /// Output gain in dB including `output_level_dbu` compensation vs [`STANDARD_REF_DBU`].
    pub fn effective_out_gain_db(&self) -> f32 {
        match self.output_level_dbu {
            Some(dbu) => self.out_gain + (dbu - STANDARD_REF_DBU),
            None => self.out_gain,
        }
    }
}

/// dB to linear coefficient, identical to `DB_CO` in `aidadsp-plugin.cpp`.
pub fn db_to_coef(db: f32) -> f32 {
    if db > -90.0 {
        10f32.powf(db * 0.05)
    } else {
        0.0
    }
}

pub const SUPPORTED_HIDDEN_SIZES: [usize; 9] = [8, 12, 16, 20, 24, 32, 40, 64, 80];
pub const MAX_INPUT_SIZE: usize = 3;

macro_rules! model_archs {
    (
        legacy: { $( $lvar:ident => ($llt:ident, $lh:literal, $li:literal, $lname:literal, $llayers:literal) ),* $(,)? },
        v1_2:   { $( $evar:ident => ($elt:ident, $eh:literal, $ei:literal, $ename:literal, $elayers:literal) ),* $(,)? }
    ) => {
        /// Model architectures supported by AIDA-X (`src/model_variant.hpp`).
        ///
        /// [`ModelArch::ALL`] holds the original 54 single-layer RNNs (matching
        /// `ModelVariantType` indices `1..=54`); [`ModelArch::ALL_V1_2`] holds all
        /// 99 v1.2.0 architectures (adding the 36 stacked 2/3-layer RNNs at `55..=90`
        /// and 9 WaveNet A1/A2/A2Nano topologies at `91..=99`).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[allow(non_camel_case_types)]
        pub enum ModelArch {
            $( $lvar, )*
            $( $evar, )*
        }

        impl ModelArch {
            pub const ALL: [ModelArch; 54] = [ $( ModelArch::$lvar, )* ];
            pub const ALL_V1_2: [ModelArch; 102] = [ $( ModelArch::$lvar, )* $( ModelArch::$evar, )* ];

            fn parts(self) -> (LayerType, usize, usize, &'static str, usize) {
                match self {
                    $( ModelArch::$lvar => (LayerType::$llt, $lh, $li, $lname, $llayers), )*
                    $( ModelArch::$evar => (LayerType::$elt, $eh, $ei, $ename, $elayers), )*
                }
            }
        }
    };
}

model_archs! {
    legacy: {
        Gru8_1 => (Gru, 8, 1, "GRU_8_1", 1),    Gru8_2 => (Gru, 8, 2, "GRU_8_2", 1),    Gru8_3 => (Gru, 8, 3, "GRU_8_3", 1),
        Gru12_1 => (Gru, 12, 1, "GRU_12_1", 1), Gru12_2 => (Gru, 12, 2, "GRU_12_2", 1), Gru12_3 => (Gru, 12, 3, "GRU_12_3", 1),
        Gru16_1 => (Gru, 16, 1, "GRU_16_1", 1), Gru16_2 => (Gru, 16, 2, "GRU_16_2", 1), Gru16_3 => (Gru, 16, 3, "GRU_16_3", 1),
        Gru20_1 => (Gru, 20, 1, "GRU_20_1", 1), Gru20_2 => (Gru, 20, 2, "GRU_20_2", 1), Gru20_3 => (Gru, 20, 3, "GRU_20_3", 1),
        Gru24_1 => (Gru, 24, 1, "GRU_24_1", 1), Gru24_2 => (Gru, 24, 2, "GRU_24_2", 1), Gru24_3 => (Gru, 24, 3, "GRU_24_3", 1),
        Gru32_1 => (Gru, 32, 1, "GRU_32_1", 1), Gru32_2 => (Gru, 32, 2, "GRU_32_2", 1), Gru32_3 => (Gru, 32, 3, "GRU_32_3", 1),
        Gru40_1 => (Gru, 40, 1, "GRU_40_1", 1), Gru40_2 => (Gru, 40, 2, "GRU_40_2", 1), Gru40_3 => (Gru, 40, 3, "GRU_40_3", 1),
        Gru64_1 => (Gru, 64, 1, "GRU_64_1", 1), Gru64_2 => (Gru, 64, 2, "GRU_64_2", 1), Gru64_3 => (Gru, 64, 3, "GRU_64_3", 1),
        Gru80_1 => (Gru, 80, 1, "GRU_80_1", 1), Gru80_2 => (Gru, 80, 2, "GRU_80_2", 1), Gru80_3 => (Gru, 80, 3, "GRU_80_3", 1),
        Lstm8_1 => (Lstm, 8, 1, "LSTM_8_1", 1),    Lstm8_2 => (Lstm, 8, 2, "LSTM_8_2", 1),    Lstm8_3 => (Lstm, 8, 3, "LSTM_8_3", 1),
        Lstm12_1 => (Lstm, 12, 1, "LSTM_12_1", 1), Lstm12_2 => (Lstm, 12, 2, "LSTM_12_2", 1), Lstm12_3 => (Lstm, 12, 3, "LSTM_12_3", 1),
        Lstm16_1 => (Lstm, 16, 1, "LSTM_16_1", 1), Lstm16_2 => (Lstm, 16, 2, "LSTM_16_2", 1), Lstm16_3 => (Lstm, 16, 3, "LSTM_16_3", 1),
        Lstm20_1 => (Lstm, 20, 1, "LSTM_20_1", 1), Lstm20_2 => (Lstm, 20, 2, "LSTM_20_2", 1), Lstm20_3 => (Lstm, 20, 3, "LSTM_20_3", 1),
        Lstm24_1 => (Lstm, 24, 1, "LSTM_24_1", 1), Lstm24_2 => (Lstm, 24, 2, "LSTM_24_2", 1), Lstm24_3 => (Lstm, 24, 3, "LSTM_24_3", 1),
        Lstm32_1 => (Lstm, 32, 1, "LSTM_32_1", 1), Lstm32_2 => (Lstm, 32, 2, "LSTM_32_2", 1), Lstm32_3 => (Lstm, 32, 3, "LSTM_32_3", 1),
        Lstm40_1 => (Lstm, 40, 1, "LSTM_40_1", 1), Lstm40_2 => (Lstm, 40, 2, "LSTM_40_2", 1), Lstm40_3 => (Lstm, 40, 3, "LSTM_40_3", 1),
        Lstm64_1 => (Lstm, 64, 1, "LSTM_64_1", 1), Lstm64_2 => (Lstm, 64, 2, "LSTM_64_2", 1), Lstm64_3 => (Lstm, 64, 3, "LSTM_64_3", 1),
        Lstm80_1 => (Lstm, 80, 1, "LSTM_80_1", 1), Lstm80_2 => (Lstm, 80, 2, "LSTM_80_2", 1), Lstm80_3 => (Lstm, 80, 3, "LSTM_80_3", 1),
    },
    v1_2: {
        // Order matches ModelVariantType in src/model_variant.hpp (indices 55..=99).
        Gru8x2_1 => (Gru, 8, 1, "GRU_8x2_1", 2),    Gru8x2_2 => (Gru, 8, 2, "GRU_8x2_2", 2),    Gru8x2_3 => (Gru, 8, 3, "GRU_8x2_3", 2),
        Gru12x2_1 => (Gru, 12, 1, "GRU_12x2_1", 2), Gru12x2_2 => (Gru, 12, 2, "GRU_12x2_2", 2), Gru12x2_3 => (Gru, 12, 3, "GRU_12x2_3", 2),
        Gru16x2_1 => (Gru, 16, 1, "GRU_16x2_1", 2), Gru16x2_2 => (Gru, 16, 2, "GRU_16x2_2", 2), Gru16x2_3 => (Gru, 16, 3, "GRU_16x2_3", 2),
        Lstm8x2_1 => (Lstm, 8, 1, "LSTM_8x2_1", 2),    Lstm8x2_2 => (Lstm, 8, 2, "LSTM_8x2_2", 2),    Lstm8x2_3 => (Lstm, 8, 3, "LSTM_8x2_3", 2),
        Lstm12x2_1 => (Lstm, 12, 1, "LSTM_12x2_1", 2), Lstm12x2_2 => (Lstm, 12, 2, "LSTM_12x2_2", 2), Lstm12x2_3 => (Lstm, 12, 3, "LSTM_12x2_3", 2),
        Lstm16x2_1 => (Lstm, 16, 1, "LSTM_16x2_1", 2), Lstm16x2_2 => (Lstm, 16, 2, "LSTM_16x2_2", 2), Lstm16x2_3 => (Lstm, 16, 3, "LSTM_16x2_3", 2),
        Gru8x3_1 => (Gru, 8, 1, "GRU_8x3_1", 3),    Gru8x3_2 => (Gru, 8, 2, "GRU_8x3_2", 3),    Gru8x3_3 => (Gru, 8, 3, "GRU_8x3_3", 3),
        Gru12x3_1 => (Gru, 12, 1, "GRU_12x3_1", 3), Gru12x3_2 => (Gru, 12, 2, "GRU_12x3_2", 3), Gru12x3_3 => (Gru, 12, 3, "GRU_12x3_3", 3),
        Gru16x3_1 => (Gru, 16, 1, "GRU_16x3_1", 3), Gru16x3_2 => (Gru, 16, 2, "GRU_16x3_2", 3), Gru16x3_3 => (Gru, 16, 3, "GRU_16x3_3", 3),
        Lstm8x3_1 => (Lstm, 8, 1, "LSTM_8x3_1", 3),    Lstm8x3_2 => (Lstm, 8, 2, "LSTM_8x3_2", 3),    Lstm8x3_3 => (Lstm, 8, 3, "LSTM_8x3_3", 3),
        Lstm12x3_1 => (Lstm, 12, 1, "LSTM_12x3_1", 3), Lstm12x3_2 => (Lstm, 12, 2, "LSTM_12x3_2", 3), Lstm12x3_3 => (Lstm, 12, 3, "LSTM_12x3_3", 3),
        Lstm16x3_1 => (Lstm, 16, 1, "LSTM_16x3_1", 3), Lstm16x3_2 => (Lstm, 16, 2, "LSTM_16x3_2", 3), Lstm16x3_3 => (Lstm, 16, 3, "LSTM_16x3_3", 3),
        WaveNetA1_1 => (Dense, 0, 1, "WaveNet_A1_1", 0),
        WaveNetA2_1 => (Dense, 0, 1, "WaveNet_A2_1", 0),
        WaveNetA2Nano_1 => (Dense, 0, 1, "WaveNet_A2Nano_1", 0),
        WaveNetA1_2 => (Dense, 0, 2, "WaveNet_A1_2", 0),
        WaveNetA2_2 => (Dense, 0, 2, "WaveNet_A2_2", 0),
        WaveNetA2Nano_2 => (Dense, 0, 2, "WaveNet_A2Nano_2", 0),
        WaveNetA1_3 => (Dense, 0, 3, "WaveNet_A1_3", 0),
        WaveNetA2_3 => (Dense, 0, 3, "WaveNet_A2_3", 0),
        WaveNetA2Nano_3 => (Dense, 0, 3, "WaveNet_A2Nano_3", 0),
        // Extended hidden size (indices 100..=102)
        Lstm48_1 => (Lstm, 48, 1, "LSTM_48_1", 1),
        Lstm48_2 => (Lstm, 48, 2, "LSTM_48_2", 1),
        Lstm48_3 => (Lstm, 48, 3, "LSTM_48_3", 1),
    }
}

impl ModelArch {
    /// Equivalent of the `is_model_type_*` checks for the 54 single-layer RNNs.
    pub fn from_parts(layer_type: LayerType, hidden_size: usize, input_size: usize) -> Option<Self> {
        Self::from_parts_with_layers(layer_type, hidden_size, input_size, 1)
    }

    /// Matches single-layer (1) or stacked (2/3) RNN architectures in [`Self::ALL_V1_2`].
    pub fn from_parts_with_layers(
        layer_type: LayerType,
        hidden_size: usize,
        input_size: usize,
        num_layers: usize,
    ) -> Option<Self> {
        if num_layers == 0 {
            return None;
        }
        Self::ALL_V1_2.iter().copied().find(|a| {
            let (lt, h, i, _, nl) = a.parts();
            lt == layer_type && h == hidden_size && i == input_size && nl == num_layers
        })
    }

    /// Maps a 1-based `ModelVariantType` index (`1..=99`) to its [`ModelArch`].
    pub fn from_variant_index(variant_index: usize) -> Option<Self> {
        variant_index
            .checked_sub(1)
            .and_then(|i| Self::ALL_V1_2.get(i).copied())
    }

    /// 1-based index into `ModelVariantType` (`src/model_variant.hpp`).
    pub fn variant_index(self) -> usize {
        Self::ALL_V1_2
            .iter()
            .position(|&a| a == self)
            .expect("arch is in ALL_V1_2")
            + 1
    }

    pub fn layer_type(&self) -> LayerType {
        self.parts().0
    }

    pub fn hidden_size(&self) -> usize {
        self.parts().1
    }

    pub fn input_size(&self) -> usize {
        self.parts().2
    }

    pub fn arch_name(&self) -> &'static str {
        self.parts().3
    }

    /// Number of recurrent layers (`1`, `2`, `3`), or `0` for WaveNet models.
    pub fn num_layers(&self) -> usize {
        self.parts().4
    }

    pub fn is_wavenet(&self) -> bool {
        self.num_layers() == 0
    }
}

impl fmt::Display for ModelArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.arch_name())
    }
}
