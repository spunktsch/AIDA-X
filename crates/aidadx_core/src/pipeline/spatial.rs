//! Spatial Impulse Response (IR) Grid parameter metadata (`87..=97`, after Drums `77..=86`)
//! and plain-value parameter snapshot (`SpatialIrParams`), ported from upstream
//! `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (`src/DistrhoPluginCommon.hpp`, commits
//! `f6f852c` and `5bbe6d1`).
//!
//! - Host-writable input parameters (`87..=93`, [`SPATIAL_IR_INPUT_PARAMETERS`]):
//!   `IR1Dist`, `IR1Pos`, `IR1Angle`, `IR2Dist`, `IR2Pos`, `IR2Angle`, `IRBlend`.
//! - Read-only output parameters (`94..=97`, [`SPATIAL_IR_OUTPUT_PARAMETERS`]):
//!   `IRMic1Type`, `IRMic2Type`, `IR1Axes`, `IR2Axes` (mirrored via [`super::EngineOutputs`]).

use super::tuner::ExtendedParamDescriptor;

/// Number of host-writable Spatial IR Grid input parameters (`87..=93`).
pub const SPATIAL_IR_INPUT_PARAM_COUNT: usize = 7;

/// Number of read-only Spatial IR Grid output parameters (`94..=97`).
pub const SPATIAL_IR_OUTPUT_PARAM_COUNT: usize = 4;

/// Total number of Spatial IR Grid parameters (`87..=97`, inputs + outputs).
pub const SPATIAL_IR_PARAM_COUNT: usize =
    SPATIAL_IR_INPUT_PARAM_COUNT + SPATIAL_IR_OUTPUT_PARAM_COUNT;

/// Canonical parameter ID for `IR1Dist` (Float `0.0..=1.0`, default `0.5`).
pub const IR1_DIST_ID: u32 = 87;
/// Canonical parameter ID for `IR1Pos` (Float `0.0..=1.0`, default `0.5`).
pub const IR1_POS_ID: u32 = 88;
/// Canonical parameter ID for `IR1Angle` (Float `0.0..=1.0`, default `0.5`).
pub const IR1_ANGLE_ID: u32 = 89;
/// Canonical parameter ID for `IR2Dist` (Float `0.0..=1.0`, default `0.5`).
pub const IR2_DIST_ID: u32 = 90;
/// Canonical parameter ID for `IR2Pos` (Float `0.0..=1.0`, default `0.5`).
pub const IR2_POS_ID: u32 = 91;
/// Canonical parameter ID for `IR2Angle` (Float `0.0..=1.0`, default `0.5`).
pub const IR2_ANGLE_ID: u32 = 92;
/// Canonical parameter ID for `IRBlend` (Float `0.0..=1.0`, default `0.0`).
pub const IR_BLEND_ID: u32 = 93;

/// Canonical output parameter ID for `IRMic1Type` (Enum `0..=4`, read-only).
pub const IR_MIC1_TYPE_ID: u32 = 94;
/// Canonical output parameter ID for `IRMic2Type` (Enum `0..=4`, read-only).
pub const IR_MIC2_TYPE_ID: u32 = 95;
/// Canonical output parameter ID for `IR1Axes` (Integer bitmask `0..=7`, read-only).
pub const IR1_AXES_ID: u32 = 96;
/// Canonical output parameter ID for `IR2Axes` (Integer bitmask `0..=7`, read-only).
pub const IR2_AXES_ID: u32 = 97;

/// Canonical Spatial IR Grid parameter IDs (`87..=97`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SpatialIrParamId {
    /// Mic 1 distance (`87`).
    Ir1Dist = IR1_DIST_ID,
    /// Mic 1 lateral cone position (`88`).
    Ir1Pos = IR1_POS_ID,
    /// Mic 1 angle (`89`).
    Ir1Angle = IR1_ANGLE_ID,
    /// Mic 2 distance (`90`).
    Ir2Dist = IR2_DIST_ID,
    /// Mic 2 lateral cone position (`91`).
    Ir2Pos = IR2_POS_ID,
    /// Mic 2 angle (`92`).
    Ir2Angle = IR2_ANGLE_ID,
    /// Dual-mic blend (`93`: `0.0` = Mic 1, `1.0` = Mic 2).
    IrBlend = IR_BLEND_ID,
    /// Active Mic 1 type (`94`: `0..=4`, read-only output).
    IrMic1Type = IR_MIC1_TYPE_ID,
    /// Active Mic 2 type (`95`: `0..=4`, read-only output).
    IrMic2Type = IR_MIC2_TYPE_ID,
    /// Active Mic 1 varying-axis bitmask (`96`: `0..=7`, read-only output).
    Ir1Axes = IR1_AXES_ID,
    /// Active Mic 2 varying-axis bitmask (`97`: `0..=7`, read-only output).
    Ir2Axes = IR2_AXES_ID,
}

impl SpatialIrParamId {
    /// All 11 Spatial IR Grid parameter IDs in canonical order (`86..=96`).
    pub const ALL: [Self; SPATIAL_IR_PARAM_COUNT] = [
        Self::Ir1Dist,
        Self::Ir1Pos,
        Self::Ir1Angle,
        Self::Ir2Dist,
        Self::Ir2Pos,
        Self::Ir2Angle,
        Self::IrBlend,
        Self::IrMic1Type,
        Self::IrMic2Type,
        Self::Ir1Axes,
        Self::Ir2Axes,
    ];

    /// The 7 host-writable Spatial IR Grid input parameter IDs (`86..=92`).
    pub const INPUTS: [Self; SPATIAL_IR_INPUT_PARAM_COUNT] = [
        Self::Ir1Dist,
        Self::Ir1Pos,
        Self::Ir1Angle,
        Self::Ir2Dist,
        Self::Ir2Pos,
        Self::Ir2Angle,
        Self::IrBlend,
    ];

    /// The 4 read-only Spatial IR Grid output parameter IDs (`93..=96`).
    pub const OUTPUTS: [Self; SPATIAL_IR_OUTPUT_PARAM_COUNT] = [
        Self::IrMic1Type,
        Self::IrMic2Type,
        Self::Ir1Axes,
        Self::Ir2Axes,
    ];

    /// Returns the numeric canonical parameter ID (`86..=96`).
    #[inline]
    pub const fn id(self) -> u32 {
        self as u32
    }

    /// Returns `true` for the 4 read-only output parameters (`93..=96`).
    #[inline]
    pub const fn is_output(self) -> bool {
        (self as u32) >= IR_MIC1_TYPE_ID
    }

    /// Converts a raw numeric parameter ID into a [`SpatialIrParamId`], if in `86..=96`.
    #[inline]
    pub const fn from_id(id: u32) -> Option<Self> {
        match id {
            IR1_DIST_ID => Some(Self::Ir1Dist),
            IR1_POS_ID => Some(Self::Ir1Pos),
            IR1_ANGLE_ID => Some(Self::Ir1Angle),
            IR2_DIST_ID => Some(Self::Ir2Dist),
            IR2_POS_ID => Some(Self::Ir2Pos),
            IR2_ANGLE_ID => Some(Self::Ir2Angle),
            IR_BLEND_ID => Some(Self::IrBlend),
            IR_MIC1_TYPE_ID => Some(Self::IrMic1Type),
            IR_MIC2_TYPE_ID => Some(Self::IrMic2Type),
            IR1_AXES_ID => Some(Self::Ir1Axes),
            IR2_AXES_ID => Some(Self::Ir2Axes),
            _ => None,
        }
    }

    /// Returns the static descriptor for this parameter ID.
    #[inline]
    pub const fn descriptor(self) -> &'static ExtendedParamDescriptor {
        let id = self as u32;
        if id <= IR_BLEND_ID {
            &SPATIAL_IR_INPUT_PARAMETERS[(id - IR1_DIST_ID) as usize]
        } else {
            &SPATIAL_IR_OUTPUT_PARAMETERS[(id - IR_MIC1_TYPE_ID) as usize]
        }
    }
}

/// Canonical metadata for the 7 host-writable Spatial IR Grid input parameters (`86..=92`).
pub const SPATIAL_IR_INPUT_PARAMETERS: [ExtendedParamDescriptor; SPATIAL_IR_INPUT_PARAM_COUNT] = [
    ExtendedParamDescriptor {
        id: IR1_DIST_ID,
        symbol: "IR1Dist",
        name: "IR Mic 1 Distance",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR1_POS_ID,
        symbol: "IR1Pos",
        name: "IR Mic 1 Position",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR1_ANGLE_ID,
        symbol: "IR1Angle",
        name: "IR Mic 1 Angle",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR2_DIST_ID,
        symbol: "IR2Dist",
        name: "IR Mic 2 Distance",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR2_POS_ID,
        symbol: "IR2Pos",
        name: "IR Mic 2 Position",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR2_ANGLE_ID,
        symbol: "IR2Angle",
        name: "IR Mic 2 Angle",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR_BLEND_ID,
        symbol: "IRBlend",
        name: "IR Mic Blend",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
];

/// Canonical metadata for the 4 read-only Spatial IR Grid output parameters (`93..=96`).
pub const SPATIAL_IR_OUTPUT_PARAMETERS: [ExtendedParamDescriptor; SPATIAL_IR_OUTPUT_PARAM_COUNT] = [
    ExtendedParamDescriptor {
        id: IR_MIC1_TYPE_ID,
        symbol: "IRMic1Type",
        name: "IR Mic 1 Type",
        min: 0.0,
        max: 4.0,
        default: 0.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR_MIC2_TYPE_ID,
        symbol: "IRMic2Type",
        name: "IR Mic 2 Type",
        min: 0.0,
        max: 4.0,
        default: 0.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR1_AXES_ID,
        symbol: "IR1Axes",
        name: "IR Mic 1 Axes",
        min: 0.0,
        max: 7.0,
        default: 0.0,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: IR2_AXES_ID,
        symbol: "IR2Axes",
        name: "IR Mic 2 Axes",
        min: 0.0,
        max: 7.0,
        default: 0.0,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
];

/// Plain-value snapshot of the 7 host-writable Spatial IR Grid coordinates (`86..=92`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialIrParams {
    /// Mic 1 normalized distance (`0.0..=1.0`, default `0.5`).
    pub ir1_dist: f32,
    /// Mic 1 normalized cone position (`0.0..=1.0`, default `0.5`).
    pub ir1_pos: f32,
    /// Mic 1 normalized angle (`0.0..=1.0`, default `0.5`).
    pub ir1_angle: f32,
    /// Mic 2 normalized distance (`0.0..=1.0`, default `0.5`).
    pub ir2_dist: f32,
    /// Mic 2 normalized cone position (`0.0..=1.0`, default `0.5`).
    pub ir2_pos: f32,
    /// Mic 2 normalized angle (`0.0..=1.0`, default `0.5`).
    pub ir2_angle: f32,
    /// Dual-mic blend (`0.0` = 100% Mic 1, `1.0` = 100% Mic 2, default `0.0`).
    pub ir_blend: f32,
}

impl SpatialIrParams {
    /// Returns the default Spatial IR coordinates (`0.5` for all mic axes, `0.0` blend).
    pub const fn new() -> Self {
        Self {
            ir1_dist: 0.5,
            ir1_pos: 0.5,
            ir1_angle: 0.5,
            ir2_dist: 0.5,
            ir2_pos: 0.5,
            ir2_angle: 0.5,
            ir_blend: 0.0,
        }
    }

    /// Reads one host-writable Spatial IR input parameter (`86..=92`).
    /// Returns `None` for read-only output IDs (`93..=96`) and all other IDs.
    #[inline]
    pub const fn get(&self, id: u32) -> Option<f32> {
        match id {
            IR1_DIST_ID => Some(self.ir1_dist),
            IR1_POS_ID => Some(self.ir1_pos),
            IR1_ANGLE_ID => Some(self.ir1_angle),
            IR2_DIST_ID => Some(self.ir2_dist),
            IR2_POS_ID => Some(self.ir2_pos),
            IR2_ANGLE_ID => Some(self.ir2_angle),
            IR_BLEND_ID => Some(self.ir_blend),
            _ => None,
        }
    }

    /// Writes one host-writable Spatial IR input parameter (`86..=92`), rejecting `NaN`
    /// and clamping to `0.0..=1.0`. Returns `false` for read-only output IDs (`93..=96`),
    /// unknown IDs, or `NaN`.
    #[inline]
    pub fn set(&mut self, id: u32, value: f32) -> bool {
        if value.is_nan() {
            return false;
        }
        let v = value.clamp(0.0, 1.0);
        match id {
            IR1_DIST_ID => self.ir1_dist = v,
            IR1_POS_ID => self.ir1_pos = v,
            IR1_ANGLE_ID => self.ir1_angle = v,
            IR2_DIST_ID => self.ir2_dist = v,
            IR2_POS_ID => self.ir2_pos = v,
            IR2_ANGLE_ID => self.ir2_angle = v,
            IR_BLEND_ID => self.ir_blend = v,
            _ => return false,
        }
        true
    }

    /// Returns a copy with Mic 1 (and optional Mic 2) `[dist, pos, angle]` initialized
    /// from a newly loaded [`crate::ir::SpatialIrGrid`] while preserving `ir_blend`.
    pub fn with_initial_mic_coords(&self, mic1: [f32; 3], mic2: Option<[f32; 3]>) -> Self {
        let clamp_norm = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
        let mut next = *self;
        next.ir1_dist = clamp_norm(mic1[0]);
        next.ir1_pos = clamp_norm(mic1[1]);
        next.ir1_angle = clamp_norm(mic1[2]);
        if let Some(m2) = mic2 {
            next.ir2_dist = clamp_norm(m2[0]);
            next.ir2_pos = clamp_norm(m2[1]);
            next.ir2_angle = clamp_norm(m2[2]);
        } else {
            next.ir2_dist = 0.5;
            next.ir2_pos = 0.5;
            next.ir2_angle = 0.5;
        }
        next
    }

    /// Packs all 7 coordinates into an ordered array `[ir1_dist..=ir_blend]`.
    #[inline]
    pub const fn to_array(self) -> [f32; SPATIAL_IR_INPUT_PARAM_COUNT] {
        [
            self.ir1_dist,
            self.ir1_pos,
            self.ir1_angle,
            self.ir2_dist,
            self.ir2_pos,
            self.ir2_angle,
            self.ir_blend,
        ]
    }

    /// Unpacks an ordered array `[ir1_dist..=ir_blend]`, clamping each entry to `0.0..=1.0`.
    #[inline]
    pub fn from_array(arr: [f32; SPATIAL_IR_INPUT_PARAM_COUNT]) -> Self {
        let sanitize = |v: f32, def: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                def
            }
        };
        Self {
            ir1_dist: sanitize(arr[0], 0.5),
            ir1_pos: sanitize(arr[1], 0.5),
            ir1_angle: sanitize(arr[2], 0.5),
            ir2_dist: sanitize(arr[3], 0.5),
            ir2_pos: sanitize(arr[4], 0.5),
            ir2_angle: sanitize(arr[5], 0.5),
            ir_blend: sanitize(arr[6], 0.0),
        }
    }
}

impl Default for SpatialIrParams {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptors_match_upstream_ids_symbols_and_defaults() {
        assert_eq!(SpatialIrParamId::ALL.len(), 11);
        assert_eq!(SpatialIrParamId::INPUTS.len(), 7);
        assert_eq!(SpatialIrParamId::OUTPUTS.len(), 4);

        for (offset, &pid) in SpatialIrParamId::ALL.iter().enumerate() {
            let expected_id = 87 + offset as u32;
            assert_eq!(pid.id(), expected_id);
            assert_eq!(SpatialIrParamId::from_id(expected_id), Some(pid));
            assert_eq!(pid.descriptor().id, expected_id);
            assert_eq!(pid.is_output(), expected_id >= 94);
        }

        // Gap IDs and out-of-range IDs return None.
        for bad in [0, 76, 77, 86, 98, 999] {
            assert_eq!(SpatialIrParamId::from_id(bad), None);
        }

        let symbols: Vec<&str> = SPATIAL_IR_INPUT_PARAMETERS
            .iter()
            .chain(SPATIAL_IR_OUTPUT_PARAMETERS.iter())
            .map(|d| d.symbol)
            .collect();
        assert_eq!(
            symbols,
            vec![
                "IR1Dist",
                "IR1Pos",
                "IR1Angle",
                "IR2Dist",
                "IR2Pos",
                "IR2Angle",
                "IRBlend",
                "IRMic1Type",
                "IRMic2Type",
                "IR1Axes",
                "IR2Axes",
            ]
        );
    }

    #[test]
    fn spatial_ir_params_round_trip_clamp_reject_nan_and_preserve_blend() {
        let mut p = SpatialIrParams::default();
        for desc in &SPATIAL_IR_INPUT_PARAMETERS {
            assert_eq!(p.get(desc.id), Some(desc.default));
        }
        for desc in &SPATIAL_IR_OUTPUT_PARAMETERS {
            assert_eq!(p.get(desc.id), None);
            assert!(!p.set(desc.id, 1.0));
        }

        assert!(p.set(IR1_DIST_ID, -0.5));
        assert_eq!(p.ir1_dist, 0.0);
        assert!(p.set(IR1_POS_ID, 2.5));
        assert_eq!(p.ir1_pos, 1.0);
        assert!(p.set(IR_BLEND_ID, 0.35));
        assert_eq!(p.ir_blend, 0.35);
        assert!(!p.set(IR_BLEND_ID, f32::NAN));
        assert_eq!(p.ir_blend, 0.35);

        let init = p.with_initial_mic_coords([0.1, 0.2, 0.3], Some([0.4, 0.6, 0.8]));
        assert_eq!(init.ir1_dist, 0.1);
        assert_eq!(init.ir1_pos, 0.2);
        assert_eq!(init.ir1_angle, 0.3);
        assert_eq!(init.ir2_dist, 0.4);
        assert_eq!(init.ir2_pos, 0.6);
        assert_eq!(init.ir2_angle, 0.8);
        assert_eq!(init.ir_blend, 0.35, "ir_blend must be preserved");

        let single_mic = init.with_initial_mic_coords([0.9, 0.8, 0.7], None);
        assert_eq!(single_mic.ir2_dist, 0.5);
        assert_eq!(single_mic.ir2_pos, 0.5);
        assert_eq!(single_mic.ir2_angle, 0.5);
        assert_eq!(single_mic.ir_blend, 0.35);
    }
}
