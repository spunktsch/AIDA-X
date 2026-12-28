//! Lock-free atomic engine outputs (`ModelInSize`, `MeterIn`, `MeterOut`, and meter reset
//! request), implemented with `std::sync::atomic` only.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::ir::IrMicType;

use super::drums::AtomicDrumTelemetry;
use super::gate::AtomicGateTelemetry;
use super::params::{ModelInputSize, ParameterIndex};
use super::spatial::{IR1_AXES_ID, IR2_AXES_ID, IR_MIC1_TYPE_ID, IR_MIC2_TYPE_ID};
use super::tuner::AtomicTunerTelemetry;

/// Lock-free `f32` backed by [`AtomicU32`] bit casts (`f32::to_bits` / `f32::from_bits`).
///
/// Kept MSRV-1.75 safe without requiring external crates such as `atomic_float`.
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    /// Creates a new [`AtomicF32`] holding `value`.
    #[inline]
    pub fn new(value: f32) -> Self {
        Self(AtomicU32::new(value.to_bits()))
    }

    /// Loads the stored `f32` with the given memory ordering.
    #[inline]
    pub fn load(&self, order: Ordering) -> f32 {
        f32::from_bits(self.0.load(order))
    }

    /// Stores `value` with the given memory ordering.
    #[inline]
    pub fn store(&self, value: f32, order: Ordering) {
        self.0.store(value.to_bits(), order);
    }

    /// Atomically swaps `value` in and returns the previous value.
    #[inline]
    pub fn swap(&self, value: f32, order: Ordering) -> f32 {
        f32::from_bits(self.0.swap(value.to_bits(), order))
    }
}

impl Default for AtomicF32 {
    #[inline]
    fn default() -> Self {
        Self(AtomicU32::new(0))
    }
}

impl fmt::Debug for AtomicF32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.load(Ordering::Relaxed), f)
    }
}

/// Values DPF exposed as *output* parameters (`ModelInSize`, `MeterIn`, `MeterOut`), plus
/// the `setState("reset-meters", ...)` command flag.
#[derive(Debug)]
pub struct EngineOutputs {
    /// `kParameterModelInputSize` (`21`): `0 = ERROR`, `1 = SNAPSHOT`,
    /// `2 = WITH 1 PARAM`, `3 = WITH 2 PARAMS`.
    pub model_input_size: AtomicU32,
    /// `kParameterMeterIn` (`22`): linear input peak amplitude.
    pub meter_in: AtomicF32,
    /// `kParameterMeterOut` (`23`): linear output peak amplitude.
    pub meter_out: AtomicF32,
    /// Equivalent of DPF `setState("reset-meters", "")`.
    pub reset_meters: AtomicBool,
    /// Set when `AidaEngine` publishes a new 60 Hz meter window so [`Self::take_meters`]
    /// only arms [`Self::reset_meters`] once per published window (matching DPF
    /// `parameterChanged` -> `resetOnNextIdle` -> `uiIdle`).
    meter_published: AtomicBool,
    /// Lock-free Key-Input Noise Gate telemetry (`TICKET-027`).
    gate: AtomicGateTelemetry,
    /// Lock-free Chromatic Tuner pitch telemetry (`TICKET-028`).
    tuner: AtomicTunerTelemetry,
    /// Linear delay tail energy level for UI pill glow (`TICKET-029`).
    delay_tail_level: AtomicF32,
    /// Linear reverb tail energy level for UI pill glow (`TICKET-030`).
    reverb_tail_level: AtomicF32,
    reverb2_tail_level: AtomicF32,
    /// `kParameterIRMic1Type` (`94`): `0 = None`, `1 = SM57`, `2 = R121`, `3 = AKG414`, `4 = Other`.
    pub ir_mic1_type: AtomicU32,
    /// `kParameterIRMic2Type` (`95`): `0 = None`, `1 = SM57`, `2 = R121`, `3 = AKG414`, `4 = Other`.
    pub ir_mic2_type: AtomicU32,
    /// `kParameterIR1Axes` (`96`): varying-axis bitmask `0..=7` (bit 0=DIST, bit 1=POS, bit 2=ANG).
    pub ir1_axes: AtomicU32,
    /// `kParameterIR2Axes` (`97`): varying-axis bitmask `0..=7` (bit 0=DIST, bit 1=POS, bit 2=ANG).
    pub ir2_axes: AtomicU32,
    /// Lock-free Rock & Metal Drum Machine telemetry (`TICKET-031`).
    drums: AtomicDrumTelemetry,
}

impl EngineOutputs {
    /// Creates a new [`EngineOutputs`] with zeroed peaks and `reset_meters = true`
    /// (matching `AidaDSPLoaderPlugin` startup state).
    pub fn new() -> Self {
        Self {
            model_input_size: AtomicU32::new(0),
            meter_in: AtomicF32::new(0.0),
            meter_out: AtomicF32::new(0.0),
            reset_meters: AtomicBool::new(true),
            meter_published: AtomicBool::new(false),
            gate: AtomicGateTelemetry::new(),
            tuner: AtomicTunerTelemetry::new(),
            delay_tail_level: AtomicF32::new(0.0),
            reverb_tail_level: AtomicF32::new(0.0),
            reverb2_tail_level: AtomicF32::new(0.0),
            ir_mic1_type: AtomicU32::new(0),
            ir_mic2_type: AtomicU32::new(0),
            ir1_axes: AtomicU32::new(0),
            ir2_axes: AtomicU32::new(0),
            drums: AtomicDrumTelemetry::new(),
        }
    }

    /// Returns the active model's typed [`ModelInputSize`].
    #[inline]
    pub fn model_input_size(&self) -> ModelInputSize {
        ModelInputSize::from_input_size(self.model_input_size.load(Ordering::Relaxed))
    }

    /// Reads `(meter_in, meter_out)` as linear peak amplitudes without requesting a reset.
    #[inline]
    pub fn meters(&self) -> (f32, f32) {
        (
            self.meter_in.load(Ordering::Relaxed),
            self.meter_out.load(Ordering::Relaxed),
        )
    }

    /// Arms a meter reset (`setState("reset-meters", "")`) for the next processed block.
    #[inline]
    pub fn request_meter_reset(&self) {
        self.reset_meters.store(true, Ordering::Relaxed);
    }

    /// Stores newly published `(meter_in, meter_out)` peaks and marks a fresh meter window
    /// available for [`Self::take_meters`].
    #[cfg(any(feature = "rtneural", feature = "candle", test))]
    #[inline]
    pub(crate) fn publish_meters(&self, meter_in: f32, meter_out: f32) {
        self.meter_in.store(meter_in, Ordering::Relaxed);
        self.meter_out.store(meter_out, Ordering::Relaxed);
        self.meter_published.store(true, Ordering::Release);
    }

    /// Clears the published-window latch when a meter reset fires on the audio thread.
    #[cfg(any(feature = "rtneural", feature = "candle", test))]
    #[inline]
    pub(crate) fn clear_meter_published(&self) {
        self.meter_published.store(false, Ordering::Relaxed);
    }

    /// Reads `(meter_in, meter_out)` and requests a meter reset when a new meter window has
    /// been published since the last consume/reset, matching the DPF UI `parameterChanged`
    /// + `uiIdle` consume-and-reset cycle (`src/aidadsp-ui.cpp:313-320, 676-682`).
    #[inline]
    pub fn take_meters(&self) -> (f32, f32) {
        let published = self.meter_published.swap(false, Ordering::AcqRel);
        let peaks = self.meters();
        if published {
            self.request_meter_reset();
        }
        peaks
    }

    /// Reads one of the output parameters (`21..=23`) as a plain `f32`, or returns `None`
    /// for input parameters (`0..=20`).
    #[inline]
    pub fn value(&self, index: ParameterIndex) -> Option<f32> {
        match index {
            ParameterIndex::ModelInputSize => {
                Some(self.model_input_size.load(Ordering::Relaxed) as f32)
            }
            ParameterIndex::MeterIn => Some(self.meter_in.load(Ordering::Relaxed)),
            ParameterIndex::MeterOut => Some(self.meter_out.load(Ordering::Relaxed)),
            _ => None,
        }
    }

    /// Returns a reference to the lock-free Key-Input Noise Gate telemetry bridge.
    #[inline]
    pub fn gate(&self) -> &AtomicGateTelemetry {
        &self.gate
    }

    /// Returns a reference to the lock-free Chromatic Tuner telemetry bridge.
    #[inline]
    pub fn tuner(&self) -> &AtomicTunerTelemetry {
        &self.tuner
    }

    /// Returns a reference to the lock-free Rock & Metal Drum Machine telemetry bridge.
    #[inline]
    pub fn drums(&self) -> &AtomicDrumTelemetry {
        &self.drums
    }

    /// Returns the latest linear delay tail energy level (`>= 0.0`).
    #[inline]
    pub fn delay_tail_level(&self) -> f32 {
        self.delay_tail_level.load(Ordering::Relaxed)
    }

    /// Publishes the latest linear delay tail energy level (RT-safe; non-finite or
    /// negative values are sanitized to `0.0`).
    #[inline]
    pub fn set_delay_tail_level(&self, level: f32) {
        let sanitized = if level.is_finite() && level > 0.0 {
            level
        } else {
            0.0
        };
        self.delay_tail_level.store(sanitized, Ordering::Relaxed);
    }

    /// Returns the latest linear reverb tail energy level (`>= 0.0`).
    #[inline]
    pub fn reverb_tail_level(&self) -> f32 {
        self.reverb_tail_level.load(Ordering::Relaxed)
    }

    /// Publishes the latest linear reverb tail energy level (RT-safe; non-finite or
    /// negative values are sanitized to `0.0`).
    #[inline]
    pub fn set_reverb_tail_level(&self, level: f32) {
        let sanitized = if level.is_finite() && level > 0.0 {
            level
        } else {
            0.0
        };
        self.reverb_tail_level.store(sanitized, Ordering::Relaxed);
    }

    /// Returns the latest linear Reverb 2 (Taj Mahal) tail energy level (`>= 0.0`).
    #[inline]
    pub fn reverb2_tail_level(&self) -> f32 {
        self.reverb2_tail_level.load(Ordering::Relaxed)
    }

    /// Publishes the latest linear Reverb 2 (Taj Mahal) tail energy level (RT-safe).
    #[inline]
    pub fn set_reverb2_tail_level(&self, level: f32) {
        let sanitized = if level.is_finite() && level > 0.0 {
            level
        } else {
            0.0
        };
        self.reverb2_tail_level.store(sanitized, Ordering::Relaxed);
    }

    /// Returns the active Spatial IR Mic 1 type (`IrMicType::None` when not in spatial mode).
    #[inline]
    pub fn ir_mic1_type(&self) -> IrMicType {
        IrMicType::from_u32(self.ir_mic1_type.load(Ordering::Relaxed))
    }

    /// Returns the active Spatial IR Mic 2 type (`IrMicType::None` when no companion mic is loaded).
    #[inline]
    pub fn ir_mic2_type(&self) -> IrMicType {
        IrMicType::from_u32(self.ir_mic2_type.load(Ordering::Relaxed))
    }

    /// Returns the active Spatial IR Mic 1 varying-axis bitmask (`0..=7`).
    #[inline]
    pub fn ir1_axes(&self) -> u8 {
        (self.ir1_axes.load(Ordering::Relaxed) & 0x7) as u8
    }

    /// Returns the active Spatial IR Mic 2 varying-axis bitmask (`0..=7`).
    #[inline]
    pub fn ir2_axes(&self) -> u8 {
        (self.ir2_axes.load(Ordering::Relaxed) & 0x7) as u8
    }

    /// Publishes Spatial IR Grid mic types and axis masks atomically (lock-free).
    #[inline]
    pub fn set_spatial_ir_state(
        &self,
        mic1: IrMicType,
        mic2: IrMicType,
        ir1_axes: u8,
        ir2_axes: u8,
    ) {
        self.ir_mic1_type.store(mic1 as u32, Ordering::Relaxed);
        self.ir_mic2_type.store(mic2 as u32, Ordering::Relaxed);
        self.ir1_axes
            .store(u32::from(ir1_axes & 0x7), Ordering::Relaxed);
        self.ir2_axes
            .store(u32::from(ir2_axes & 0x7), Ordering::Relaxed);
    }

    /// Clears all Spatial IR Grid outputs back to `0` (`IrMicType::None`, axis masks `0`).
    #[inline]
    pub fn clear_spatial_ir_state(&self) {
        self.set_spatial_ir_state(IrMicType::None, IrMicType::None, 0, 0);
    }

    /// Reads an extended read-only output parameter (`93..=96` for Spatial IR Grid) as `f32`,
    /// or returns `None` for any other ID.
    #[inline]
    pub fn extended_value(&self, id: u32) -> Option<f32> {
        match id {
            IR_MIC1_TYPE_ID => Some(self.ir_mic1_type() as u32 as f32),
            IR_MIC2_TYPE_ID => Some(self.ir_mic2_type() as u32 as f32),
            IR1_AXES_ID => Some(f32::from(self.ir1_axes())),
            IR2_AXES_ID => Some(f32::from(self.ir2_axes())),
            _ => None,
        }
    }
}

impl Default for EngineOutputs {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_f32_round_trips_and_formats() {
        let a = AtomicF32::default();
        assert_eq!(a.load(Ordering::Relaxed), 0.0);
        a.store(-0.75, Ordering::SeqCst);
        assert_eq!(a.load(Ordering::SeqCst), -0.75);
        assert_eq!(a.swap(1.25, Ordering::AcqRel), -0.75);
        assert_eq!(a.load(Ordering::Acquire), 1.25);
        assert_eq!(format!("{a:?}"), "1.25");
    }

    #[test]
    fn outputs_value_and_helpers_report_21_to_23() {
        let out = EngineOutputs::default();
        assert_eq!(out.model_input_size(), ModelInputSize::Error);
        assert_eq!(out.meters(), (0.0, 0.0));
        assert!(out.reset_meters.load(Ordering::Relaxed));

        out.reset_meters.store(false, Ordering::Relaxed);
        out.model_input_size.store(2, Ordering::Relaxed);
        out.meter_in.store(0.42, Ordering::Relaxed);
        out.meter_out.store(0.84, Ordering::Relaxed);

        assert_eq!(out.model_input_size(), ModelInputSize::WithOneParam);
        assert_eq!(out.value(ParameterIndex::ModelInputSize), Some(2.0));
        assert_eq!(out.value(ParameterIndex::MeterIn), Some(0.42));
        assert_eq!(out.value(ParameterIndex::MeterOut), Some(0.84));
        assert_eq!(out.value(ParameterIndex::INLPF), None);
        assert_eq!(out.value(ParameterIndex::DCBLOCKER), None);

        // Polling `take_meters()` before `publish_meters` does not spuriously arm `reset_meters`.
        assert_eq!(out.take_meters(), (0.42, 0.84));
        assert!(!out.reset_meters.load(Ordering::Relaxed));

        // Once the engine publishes a window, `take_meters()` arms `reset_meters` exactly once.
        out.publish_meters(0.42, 0.84);
        assert_eq!(out.take_meters(), (0.42, 0.84));
        assert!(out.reset_meters.load(Ordering::Relaxed));
        out.reset_meters.store(false, Ordering::Relaxed);
        assert_eq!(out.take_meters(), (0.42, 0.84));
        assert!(!out.reset_meters.load(Ordering::Relaxed));

        // Audio-thread reset clears any unconsumed publish latch.
        out.publish_meters(0.5, 0.6);
        out.clear_meter_published();
        assert_eq!(out.take_meters(), (0.5, 0.6));
        assert!(!out.reset_meters.load(Ordering::Relaxed));
        assert!(format!("{out:?}").contains("0.5"));
    }

    #[test]
    fn outputs_tuner_and_reverb_tail_level_round_trip_and_sanitize() {
        use super::super::tuner::TunerTelemetrySnapshot;

        let out = EngineOutputs::new();
        assert_eq!(out.tuner().snapshot(), TunerTelemetrySnapshot::unlocked());
        assert_eq!(out.reverb_tail_level(), 0.0);

        let snap = TunerTelemetrySnapshot {
            freq_hz: 440.0,
            cents: -0.25,
            clarity: 0.96,
            midi_note: 69,
            locked: true,
        };
        out.tuner().publish(&snap);
        assert_eq!(out.tuner().snapshot(), snap);
        out.tuner().clear();
        assert_eq!(out.tuner().snapshot(), TunerTelemetrySnapshot::unlocked());

        out.set_delay_tail_level(0.42);
        assert_eq!(out.delay_tail_level(), 0.42);
        out.set_delay_tail_level(-0.2);
        assert_eq!(out.delay_tail_level(), 0.0);
        out.set_delay_tail_level(f32::NAN);
        assert_eq!(out.delay_tail_level(), 0.0);
        out.set_delay_tail_level(f32::INFINITY);
        assert_eq!(out.delay_tail_level(), 0.0);
        assert!(format!("{out:?}").contains("delay_tail_level"));

        out.set_reverb_tail_level(0.35);
        assert_eq!(out.reverb_tail_level(), 0.35);
        out.set_reverb_tail_level(-0.5);
        assert_eq!(out.reverb_tail_level(), 0.0);
        out.set_reverb_tail_level(f32::NAN);
        assert_eq!(out.reverb_tail_level(), 0.0);
        out.set_reverb_tail_level(f32::INFINITY);
        assert_eq!(out.reverb_tail_level(), 0.0);
        assert!(format!("{out:?}").contains("reverb_tail_level"));

        use super::super::gate::{GateState, GateTelemetrySnapshot};
        assert_eq!(out.gate().snapshot(), GateTelemetrySnapshot::default());
        out.gate().store(-24.5, -36.0, GateState::HoldRelease);
        assert_eq!(out.gate().gain_reduction_db(), -24.5);
        assert_eq!(out.gate().key_level_db(), -36.0);
        assert_eq!(out.gate().state(), GateState::HoldRelease);
        out.gate().store(-150.0, -200.0, GateState::Open);
        assert_eq!(out.gate().gain_reduction_db(), -80.0);
        assert_eq!(out.gate().key_level_db(), -120.0);
        assert_eq!(out.gate().state(), GateState::Open);
        out.gate().store(f32::NAN, f32::INFINITY, GateState::Closed);
        assert_eq!(out.gate().gain_reduction_db(), 0.0);
        assert_eq!(out.gate().key_level_db(), -120.0);
        assert_eq!(out.gate().state(), GateState::Closed);
        out.gate().store(-12.0, -10.0, GateState::Open);
        out.gate().reset();
        assert_eq!(out.gate().snapshot(), GateTelemetrySnapshot::default());
        assert!(format!("{out:?}").contains("gate"));
    }

    #[test]
    fn outputs_spatial_ir_state_round_trips_masks_and_clears() {
        let out = EngineOutputs::new();
        assert_eq!(out.ir_mic1_type(), IrMicType::None);
        assert_eq!(out.ir_mic2_type(), IrMicType::None);
        assert_eq!(out.ir1_axes(), 0);
        assert_eq!(out.ir2_axes(), 0);
        assert_eq!(out.extended_value(IR_MIC1_TYPE_ID), Some(0.0));
        assert_eq!(out.extended_value(IR_MIC2_TYPE_ID), Some(0.0));
        assert_eq!(out.extended_value(IR1_AXES_ID), Some(0.0));
        assert_eq!(out.extended_value(IR2_AXES_ID), Some(0.0));
        assert_eq!(out.extended_value(93), None);
        assert_eq!(out.extended_value(98), None);

        out.set_spatial_ir_state(IrMicType::Sm57, IrMicType::R121, 0b1111_0111, 0b1010_0010);
        assert_eq!(out.ir_mic1_type(), IrMicType::Sm57);
        assert_eq!(out.ir_mic2_type(), IrMicType::R121);
        assert_eq!(out.ir1_axes(), 7);
        assert_eq!(out.ir2_axes(), 2);
        assert_eq!(out.extended_value(IR_MIC1_TYPE_ID), Some(1.0));
        assert_eq!(out.extended_value(IR_MIC2_TYPE_ID), Some(2.0));
        assert_eq!(out.extended_value(IR1_AXES_ID), Some(7.0));
        assert_eq!(out.extended_value(IR2_AXES_ID), Some(2.0));

        out.clear_spatial_ir_state();
        assert_eq!(out.ir_mic1_type(), IrMicType::None);
        assert_eq!(out.ir_mic2_type(), IrMicType::None);
        assert_eq!(out.ir1_axes(), 0);
        assert_eq!(out.ir2_axes(), 0);
    }
}
