//! Host automation bridge connecting `aidadx_ui::model::{UiModel, ParamEditSink}` to
//! `nih_plug::prelude::ParamSetter`, [`crate::AidaParams`], and [`crate::FileLoader`]
//! (`TICKET-007`).

use aidadx_core::pipeline::{
    DelayMode, DelaySubdiv, EqPosition, GateMode, GatePosition, MidType, ParameterIndex,
    ReverbColor, ReverbMode, TunerAccidentals, TunerDisplayMode, DELAY_BYPASS_ID, DELAY_DRIVE_ID,
    DELAY_DUCK_ID, DELAY_FEEDBACK_ID, DELAY_HICUT_ID, DELAY_LOCUT_ID, DELAY_MIX_ID, DELAY_MODE_ID,
    DELAY_MOD_DEPTH_ID, DELAY_MOD_RATE_ID, DELAY_PARAMETERS, DELAY_RATIO_ID, DELAY_SUBDIV_ID,
    DELAY_SYNC_ID, DELAY_TIME_MS_ID, DELAY_TRAILS_ID, DELAY_WIDTH_ID, GATE_ATTACK_ID,
    GATE_BYPASS_ID, GATE_HOLD_ID, GATE_HYST_ID, GATE_LOOKAHEAD_ID, GATE_MODE_ID, GATE_PARAMETERS,
    GATE_POS_ID, GATE_RANGE_ID, GATE_RELEASE_ID, GATE_SC_HPF_ID, GATE_THRESH_ID, IR1_ANGLE_ID,
    IR1_DIST_ID, IR1_POS_ID, IR2_ANGLE_ID, IR2_DIST_ID, IR2_POS_ID, IR_BLEND_ID, REVERB_ATTACK_ID,
    REVERB_BYPASS_ID, REVERB_COLOR_ID, REVERB_DAMP_BF_ID, REVERB_DAMP_BM_ID, REVERB_DAMP_HF_ID,
    REVERB_DAMP_HS_ID, REVERB_DECAY_ID, REVERB_DIFF_EARLY_ID, REVERB_DIFF_LATE_ID,
    REVERB_FREEZE_ID, REVERB_HICUT_ID, REVERB_LOCUT_ID, REVERB_MIX_ID, REVERB_MODE_ID,
    REVERB_MOD_DEPTH_ID, REVERB_MOD_RATE_ID, REVERB_PARAMETERS, REVERB_PREDELAY_ID, REVERB_SIZE_ID,
    REVERB_TRAILS_ID, SPATIAL_IR_INPUT_PARAMETERS, TUNER_ACCIDENTALS_ID, TUNER_ACTIVE_ID,
    TUNER_DISPLAY_ID, TUNER_MUTE_ID, TUNER_PARAMETERS, TUNER_REF_A4_ID,
};
use aidadx_ui::model::{FileSlotKind, ParamEditSink, UiModel};
use nih_plug::prelude::*;

use crate::loader::{FileLoader, FileSource};
use crate::parameters::{
    AidaParams, DelayModeParam, DelaySubdivParam, EqPositionParam, ExtendedParamDescriptor,
    GateModeParam, GatePosParam, MidTypeParam, ReverbColorParam, ReverbModeParam,
    TunerAccidentalsParam, TunerDisplayModeParam,
};
use crate::PluginHostTelemetry;

fn extended_descriptor(id: u32) -> Option<&'static ExtendedParamDescriptor> {
    if (GATE_BYPASS_ID..=GATE_LOOKAHEAD_ID).contains(&id) {
        Some(&GATE_PARAMETERS[(id - GATE_BYPASS_ID) as usize])
    } else if (TUNER_ACTIVE_ID..=TUNER_ACCIDENTALS_ID).contains(&id) {
        Some(&TUNER_PARAMETERS[(id - TUNER_ACTIVE_ID) as usize])
    } else if (DELAY_BYPASS_ID..=DELAY_TRAILS_ID).contains(&id) {
        Some(&DELAY_PARAMETERS[(id - DELAY_BYPASS_ID) as usize])
    } else if (REVERB_BYPASS_ID..=REVERB_TRAILS_ID).contains(&id) {
        Some(&REVERB_PARAMETERS[(id - REVERB_BYPASS_ID) as usize])
    } else if (IR1_DIST_ID..=IR_BLEND_ID).contains(&id) {
        Some(&SPATIAL_IR_INPUT_PARAMETERS[(id - IR1_DIST_ID) as usize])
    } else {
        None
    }
}

/// Optional callback invoked when the user clicks the folder `LOAD` icon in one of the
/// top-bar file slots (`NeuralModel` or `CabinetIr`).
pub type FileDialogTrigger<'a> = &'a mut dyn FnMut(FileSlotKind);

/// Forwards `aidadx_ui` widget edit gestures (`begin_edit`, `set_parameter`, `end_edit`)
/// directly to `nih-plug` host automation (`ParamSetter`) and dispatches `.json` / `.wav`
/// file selection requests to [`FileLoader`].
pub struct NihPlugEditSink<'a, 'cx> {
    setter: &'a ParamSetter<'cx>,
    params: &'a AidaParams,
    loader: &'a FileLoader,
    telemetry: Option<&'a PluginHostTelemetry>,
    on_open_dialog: Option<FileDialogTrigger<'a>>,
}

impl<'a, 'cx> NihPlugEditSink<'a, 'cx> {
    /// Creates a new [`NihPlugEditSink`] bound to `setter`, `params`, and `loader`.
    pub fn new(
        setter: &'a ParamSetter<'cx>,
        params: &'a AidaParams,
        loader: &'a FileLoader,
    ) -> Self {
        Self {
            setter,
            params,
            loader,
            telemetry: None,
            on_open_dialog: None,
        }
    }

    /// Attaches a [`PluginHostTelemetry`] handle so Tap Tempo / manual BPM updates reach the DSP
    /// thread when host tempo is unavailable.
    pub fn with_telemetry(mut self, telemetry: &'a PluginHostTelemetry) -> Self {
        self.telemetry = Some(telemetry);
        self
    }

    /// Attaches an optional host file-picker callback triggered by [`ParamEditSink::open_file_dialog`].
    pub fn with_file_dialog(mut self, callback: FileDialogTrigger<'a>) -> Self {
        self.on_open_dialog = Some(callback);
        self
    }
}

impl ParamEditSink for NihPlugEditSink<'_, '_> {
    fn begin_edit(&mut self, index: ParameterIndex) {
        match index {
            ParameterIndex::INLPF => self.setter.begin_set_parameter(&self.params.antialiasing),
            ParameterIndex::INLEVEL => self.setter.begin_set_parameter(&self.params.input),
            ParameterIndex::NETBYPASS => self.setter.begin_set_parameter(&self.params.net_bypass),
            ParameterIndex::EQBYPASS => self.setter.begin_set_parameter(&self.params.eq_bypass),
            ParameterIndex::EQPOS => self.setter.begin_set_parameter(&self.params.eq_pos),
            ParameterIndex::BASSGAIN => self.setter.begin_set_parameter(&self.params.bass),
            ParameterIndex::BASSFREQ => self.setter.begin_set_parameter(&self.params.bass_freq),
            ParameterIndex::MIDGAIN => self.setter.begin_set_parameter(&self.params.mid),
            ParameterIndex::MIDFREQ => self.setter.begin_set_parameter(&self.params.mid_freq),
            ParameterIndex::MIDQ => self.setter.begin_set_parameter(&self.params.mid_q),
            ParameterIndex::MTYPE => self.setter.begin_set_parameter(&self.params.mid_type),
            ParameterIndex::TREBLEGAIN => self.setter.begin_set_parameter(&self.params.treble),
            ParameterIndex::TREBLEFREQ => self.setter.begin_set_parameter(&self.params.treble_freq),
            ParameterIndex::DEPTH => self.setter.begin_set_parameter(&self.params.depth),
            ParameterIndex::PRESENCE => self.setter.begin_set_parameter(&self.params.presence),
            ParameterIndex::OUTLEVEL => self.setter.begin_set_parameter(&self.params.output),
            ParameterIndex::CABSIMBYPASS => {
                self.setter.begin_set_parameter(&self.params.cabsim_bypass)
            }
            ParameterIndex::GLOBALBYPASS => self.setter.begin_set_parameter(&self.params.bypass),
            ParameterIndex::PARAM1 => self.setter.begin_set_parameter(&self.params.param1),
            ParameterIndex::PARAM2 => self.setter.begin_set_parameter(&self.params.param2),
            ParameterIndex::DCBLOCKER => self.setter.begin_set_parameter(&self.params.dc_blocker),
            ParameterIndex::ModelInputSize | ParameterIndex::MeterIn | ParameterIndex::MeterOut => {
            }
        }
    }

    fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32) {
        if !plain_value.is_finite() {
            return;
        }
        let desc = index.descriptor();
        let v = plain_value.clamp(desc.min, desc.max);
        match index {
            ParameterIndex::INLPF => self.setter.set_parameter(&self.params.antialiasing, v),
            ParameterIndex::INLEVEL => self.setter.set_parameter(&self.params.input, v),
            ParameterIndex::NETBYPASS => {
                self.setter.set_parameter(&self.params.net_bypass, v > 0.5)
            }
            ParameterIndex::EQBYPASS => self.setter.set_parameter(&self.params.eq_bypass, v > 0.5),
            ParameterIndex::EQPOS => self.setter.set_parameter(
                &self.params.eq_pos,
                EqPositionParam::from(EqPosition::from_value(v)),
            ),
            ParameterIndex::BASSGAIN => self.setter.set_parameter(&self.params.bass, v),
            ParameterIndex::BASSFREQ => self.setter.set_parameter(&self.params.bass_freq, v),
            ParameterIndex::MIDGAIN => self.setter.set_parameter(&self.params.mid, v),
            ParameterIndex::MIDFREQ => self.setter.set_parameter(&self.params.mid_freq, v),
            ParameterIndex::MIDQ => self.setter.set_parameter(&self.params.mid_q, v),
            ParameterIndex::MTYPE => self.setter.set_parameter(
                &self.params.mid_type,
                MidTypeParam::from(MidType::from_value(v)),
            ),
            ParameterIndex::TREBLEGAIN => self.setter.set_parameter(&self.params.treble, v),
            ParameterIndex::TREBLEFREQ => self.setter.set_parameter(&self.params.treble_freq, v),
            ParameterIndex::DEPTH => self.setter.set_parameter(&self.params.depth, v),
            ParameterIndex::PRESENCE => self.setter.set_parameter(&self.params.presence, v),
            ParameterIndex::OUTLEVEL => self.setter.set_parameter(&self.params.output, v),
            ParameterIndex::CABSIMBYPASS => self
                .setter
                .set_parameter(&self.params.cabsim_bypass, v > 0.5),
            ParameterIndex::GLOBALBYPASS => self.setter.set_parameter(&self.params.bypass, v > 0.5),
            ParameterIndex::PARAM1 => self.setter.set_parameter(&self.params.param1, v),
            ParameterIndex::PARAM2 => self.setter.set_parameter(&self.params.param2, v),
            ParameterIndex::DCBLOCKER => {
                self.setter.set_parameter(&self.params.dc_blocker, v > 0.5)
            }
            ParameterIndex::ModelInputSize | ParameterIndex::MeterIn | ParameterIndex::MeterOut => {
            }
        }
    }

    fn end_edit(&mut self, index: ParameterIndex) {
        match index {
            ParameterIndex::INLPF => self.setter.end_set_parameter(&self.params.antialiasing),
            ParameterIndex::INLEVEL => self.setter.end_set_parameter(&self.params.input),
            ParameterIndex::NETBYPASS => self.setter.end_set_parameter(&self.params.net_bypass),
            ParameterIndex::EQBYPASS => self.setter.end_set_parameter(&self.params.eq_bypass),
            ParameterIndex::EQPOS => self.setter.end_set_parameter(&self.params.eq_pos),
            ParameterIndex::BASSGAIN => self.setter.end_set_parameter(&self.params.bass),
            ParameterIndex::BASSFREQ => self.setter.end_set_parameter(&self.params.bass_freq),
            ParameterIndex::MIDGAIN => self.setter.end_set_parameter(&self.params.mid),
            ParameterIndex::MIDFREQ => self.setter.end_set_parameter(&self.params.mid_freq),
            ParameterIndex::MIDQ => self.setter.end_set_parameter(&self.params.mid_q),
            ParameterIndex::MTYPE => self.setter.end_set_parameter(&self.params.mid_type),
            ParameterIndex::TREBLEGAIN => self.setter.end_set_parameter(&self.params.treble),
            ParameterIndex::TREBLEFREQ => self.setter.end_set_parameter(&self.params.treble_freq),
            ParameterIndex::DEPTH => self.setter.end_set_parameter(&self.params.depth),
            ParameterIndex::PRESENCE => self.setter.end_set_parameter(&self.params.presence),
            ParameterIndex::OUTLEVEL => self.setter.end_set_parameter(&self.params.output),
            ParameterIndex::CABSIMBYPASS => {
                self.setter.end_set_parameter(&self.params.cabsim_bypass)
            }
            ParameterIndex::GLOBALBYPASS => self.setter.end_set_parameter(&self.params.bypass),
            ParameterIndex::PARAM1 => self.setter.end_set_parameter(&self.params.param1),
            ParameterIndex::PARAM2 => self.setter.end_set_parameter(&self.params.param2),
            ParameterIndex::DCBLOCKER => self.setter.end_set_parameter(&self.params.dc_blocker),
            ParameterIndex::ModelInputSize | ParameterIndex::MeterIn | ParameterIndex::MeterOut => {
            }
        }
    }

    fn begin_extended_edit(&mut self, id: u32) {
        match id {
            GATE_BYPASS_ID => self.setter.begin_set_parameter(&self.params.gate_bypass),
            GATE_THRESH_ID => self.setter.begin_set_parameter(&self.params.gate_thresh),
            GATE_HYST_ID => self.setter.begin_set_parameter(&self.params.gate_hyst),
            GATE_ATTACK_ID => self.setter.begin_set_parameter(&self.params.gate_attack),
            GATE_HOLD_ID => self.setter.begin_set_parameter(&self.params.gate_hold),
            GATE_RELEASE_ID => self.setter.begin_set_parameter(&self.params.gate_release),
            GATE_RANGE_ID => self.setter.begin_set_parameter(&self.params.gate_range),
            GATE_SC_HPF_ID => self.setter.begin_set_parameter(&self.params.gate_sc_hpf),
            GATE_POS_ID => self.setter.begin_set_parameter(&self.params.gate_pos),
            GATE_MODE_ID => self.setter.begin_set_parameter(&self.params.gate_mode),
            GATE_LOOKAHEAD_ID => self.setter.begin_set_parameter(&self.params.gate_lookahead),
            TUNER_ACTIVE_ID => self.setter.begin_set_parameter(&self.params.tuner_active),
            TUNER_MUTE_ID => self.setter.begin_set_parameter(&self.params.tuner_mute),
            TUNER_REF_A4_ID => self.setter.begin_set_parameter(&self.params.tuner_ref_a4),
            TUNER_DISPLAY_ID => self.setter.begin_set_parameter(&self.params.tuner_display),
            TUNER_ACCIDENTALS_ID => self
                .setter
                .begin_set_parameter(&self.params.tuner_accidentals),
            DELAY_BYPASS_ID => self.setter.begin_set_parameter(&self.params.delay_bypass),
            DELAY_MODE_ID => self.setter.begin_set_parameter(&self.params.delay_mode),
            DELAY_SYNC_ID => self.setter.begin_set_parameter(&self.params.delay_sync),
            DELAY_TIME_MS_ID => self.setter.begin_set_parameter(&self.params.delay_time_ms),
            DELAY_SUBDIV_ID => self.setter.begin_set_parameter(&self.params.delay_subdiv),
            DELAY_RATIO_ID => self.setter.begin_set_parameter(&self.params.delay_ratio),
            DELAY_FEEDBACK_ID => self.setter.begin_set_parameter(&self.params.delay_feedback),
            DELAY_MIX_ID => self.setter.begin_set_parameter(&self.params.delay_mix),
            DELAY_LOCUT_ID => self.setter.begin_set_parameter(&self.params.delay_locut),
            DELAY_HICUT_ID => self.setter.begin_set_parameter(&self.params.delay_hicut),
            DELAY_MOD_RATE_ID => self.setter.begin_set_parameter(&self.params.delay_mod_rate),
            DELAY_MOD_DEPTH_ID => self
                .setter
                .begin_set_parameter(&self.params.delay_mod_depth),
            DELAY_DRIVE_ID => self.setter.begin_set_parameter(&self.params.delay_drive),
            DELAY_DUCK_ID => self.setter.begin_set_parameter(&self.params.delay_duck),
            DELAY_WIDTH_ID => self.setter.begin_set_parameter(&self.params.delay_width),
            DELAY_TRAILS_ID => self.setter.begin_set_parameter(&self.params.delay_trails),
            REVERB_BYPASS_ID => self.setter.begin_set_parameter(&self.params.reverb_bypass),
            REVERB_MODE_ID => self.setter.begin_set_parameter(&self.params.reverb_mode),
            REVERB_COLOR_ID => self.setter.begin_set_parameter(&self.params.reverb_color),
            REVERB_MIX_ID => self.setter.begin_set_parameter(&self.params.reverb_mix),
            REVERB_PREDELAY_ID => self
                .setter
                .begin_set_parameter(&self.params.reverb_predelay),
            REVERB_DECAY_ID => self.setter.begin_set_parameter(&self.params.reverb_decay),
            REVERB_SIZE_ID => self.setter.begin_set_parameter(&self.params.reverb_size),
            REVERB_ATTACK_ID => self.setter.begin_set_parameter(&self.params.reverb_attack),
            REVERB_DIFF_EARLY_ID => self
                .setter
                .begin_set_parameter(&self.params.reverb_diff_early),
            REVERB_DIFF_LATE_ID => self
                .setter
                .begin_set_parameter(&self.params.reverb_diff_late),
            REVERB_DAMP_HF_ID => self.setter.begin_set_parameter(&self.params.reverb_damp_hf),
            REVERB_DAMP_HS_ID => self.setter.begin_set_parameter(&self.params.reverb_damp_hs),
            REVERB_DAMP_BF_ID => self.setter.begin_set_parameter(&self.params.reverb_damp_bf),
            REVERB_DAMP_BM_ID => self.setter.begin_set_parameter(&self.params.reverb_damp_bm),
            REVERB_MOD_RATE_ID => self
                .setter
                .begin_set_parameter(&self.params.reverb_mod_rate),
            REVERB_MOD_DEPTH_ID => self
                .setter
                .begin_set_parameter(&self.params.reverb_mod_depth),
            REVERB_LOCUT_ID => self.setter.begin_set_parameter(&self.params.reverb_locut),
            REVERB_HICUT_ID => self.setter.begin_set_parameter(&self.params.reverb_hicut),
            REVERB_FREEZE_ID => self.setter.begin_set_parameter(&self.params.reverb_freeze),
            REVERB_TRAILS_ID => self.setter.begin_set_parameter(&self.params.reverb_trails),
            IR1_DIST_ID => self.setter.begin_set_parameter(&self.params.ir1_dist),
            IR1_POS_ID => self.setter.begin_set_parameter(&self.params.ir1_pos),
            IR1_ANGLE_ID => self.setter.begin_set_parameter(&self.params.ir1_angle),
            IR2_DIST_ID => self.setter.begin_set_parameter(&self.params.ir2_dist),
            IR2_POS_ID => self.setter.begin_set_parameter(&self.params.ir2_pos),
            IR2_ANGLE_ID => self.setter.begin_set_parameter(&self.params.ir2_angle),
            IR_BLEND_ID => self.setter.begin_set_parameter(&self.params.ir_blend),
            _ => {}
        }
    }

    fn set_extended_parameter(&mut self, id: u32, plain_value: f32) {
        if !plain_value.is_finite() {
            return;
        }
        let Some(desc) = extended_descriptor(id) else {
            return;
        };
        let v = plain_value.clamp(desc.min, desc.max);
        match id {
            GATE_BYPASS_ID => self.setter.set_parameter(&self.params.gate_bypass, v > 0.5),
            GATE_THRESH_ID => self.setter.set_parameter(&self.params.gate_thresh, v),
            GATE_HYST_ID => self.setter.set_parameter(&self.params.gate_hyst, v),
            GATE_ATTACK_ID => self.setter.set_parameter(&self.params.gate_attack, v),
            GATE_HOLD_ID => self.setter.set_parameter(&self.params.gate_hold, v),
            GATE_RELEASE_ID => self.setter.set_parameter(&self.params.gate_release, v),
            GATE_RANGE_ID => self.setter.set_parameter(&self.params.gate_range, v),
            GATE_SC_HPF_ID => self.setter.set_parameter(&self.params.gate_sc_hpf, v),
            GATE_POS_ID => self.setter.set_parameter(
                &self.params.gate_pos,
                GatePosParam::from(GatePosition::from_value(v)),
            ),
            GATE_MODE_ID => self.setter.set_parameter(
                &self.params.gate_mode,
                GateModeParam::from(GateMode::from_value(v)),
            ),
            GATE_LOOKAHEAD_ID => self
                .setter
                .set_parameter(&self.params.gate_lookahead, v > 0.5),
            TUNER_ACTIVE_ID => self.setter.set_parameter(&self.params.tuner_active, v > 0.5),
            TUNER_MUTE_ID => self.setter.set_parameter(&self.params.tuner_mute, v > 0.5),
            TUNER_REF_A4_ID => self.setter.set_parameter(&self.params.tuner_ref_a4, v),
            TUNER_DISPLAY_ID => self.setter.set_parameter(
                &self.params.tuner_display,
                TunerDisplayModeParam::from(TunerDisplayMode::from_value(v)),
            ),
            TUNER_ACCIDENTALS_ID => self.setter.set_parameter(
                &self.params.tuner_accidentals,
                TunerAccidentalsParam::from(TunerAccidentals::from_value(v)),
            ),
            DELAY_BYPASS_ID => self
                .setter
                .set_parameter(&self.params.delay_bypass, v > 0.5),
            DELAY_MODE_ID => {
                let idx = if v.is_finite() {
                    v.round().clamp(0.0, (DelayMode::COUNT - 1) as f32) as u32
                } else {
                    DelayMode::Tape.as_index()
                };
                self.setter
                    .set_parameter(&self.params.delay_mode, DelayModeParam::from(DelayMode::from_index(idx)));
            }
            DELAY_SYNC_ID => self.setter.set_parameter(&self.params.delay_sync, v > 0.5),
            DELAY_TIME_MS_ID => self.setter.set_parameter(&self.params.delay_time_ms, v),
            DELAY_SUBDIV_ID => {
                let idx = if v.is_finite() {
                    v.round().clamp(0.0, (DelaySubdiv::COUNT - 1) as f32) as u32
                } else {
                    DelaySubdiv::EighthDotted.as_index()
                };
                self.setter.set_parameter(
                    &self.params.delay_subdiv,
                    DelaySubdivParam::from(DelaySubdiv::from_index(idx)),
                );
            }
            DELAY_RATIO_ID => self.setter.set_parameter(&self.params.delay_ratio, v),
            DELAY_FEEDBACK_ID => self.setter.set_parameter(&self.params.delay_feedback, v),
            DELAY_MIX_ID => self.setter.set_parameter(&self.params.delay_mix, v),
            DELAY_LOCUT_ID => self.setter.set_parameter(&self.params.delay_locut, v),
            DELAY_HICUT_ID => self.setter.set_parameter(&self.params.delay_hicut, v),
            DELAY_MOD_RATE_ID => self.setter.set_parameter(&self.params.delay_mod_rate, v),
            DELAY_MOD_DEPTH_ID => self.setter.set_parameter(&self.params.delay_mod_depth, v),
            DELAY_DRIVE_ID => self.setter.set_parameter(&self.params.delay_drive, v),
            DELAY_DUCK_ID => self.setter.set_parameter(&self.params.delay_duck, v),
            DELAY_WIDTH_ID => self.setter.set_parameter(&self.params.delay_width, v),
            DELAY_TRAILS_ID => self
                .setter
                .set_parameter(&self.params.delay_trails, v > 0.5),
            REVERB_BYPASS_ID => self
                .setter
                .set_parameter(&self.params.reverb_bypass, v > 0.5),
            REVERB_MODE_ID => self.setter.set_parameter(
                &self.params.reverb_mode,
                ReverbModeParam::from(ReverbMode::from_index(v.round() as u32)),
            ),
            REVERB_COLOR_ID => self.setter.set_parameter(
                &self.params.reverb_color,
                ReverbColorParam::from(ReverbColor::from_index(v.round() as u32)),
            ),
            REVERB_MIX_ID => self.setter.set_parameter(&self.params.reverb_mix, v),
            REVERB_PREDELAY_ID => self.setter.set_parameter(&self.params.reverb_predelay, v),
            REVERB_DECAY_ID => self.setter.set_parameter(&self.params.reverb_decay, v),
            REVERB_SIZE_ID => self.setter.set_parameter(&self.params.reverb_size, v),
            REVERB_ATTACK_ID => self.setter.set_parameter(&self.params.reverb_attack, v),
            REVERB_DIFF_EARLY_ID => self.setter.set_parameter(&self.params.reverb_diff_early, v),
            REVERB_DIFF_LATE_ID => self.setter.set_parameter(&self.params.reverb_diff_late, v),
            REVERB_DAMP_HF_ID => self.setter.set_parameter(&self.params.reverb_damp_hf, v),
            REVERB_DAMP_HS_ID => self.setter.set_parameter(&self.params.reverb_damp_hs, v),
            REVERB_DAMP_BF_ID => self.setter.set_parameter(&self.params.reverb_damp_bf, v),
            REVERB_DAMP_BM_ID => self.setter.set_parameter(&self.params.reverb_damp_bm, v),
            REVERB_MOD_RATE_ID => self.setter.set_parameter(&self.params.reverb_mod_rate, v),
            REVERB_MOD_DEPTH_ID => self.setter.set_parameter(&self.params.reverb_mod_depth, v),
            REVERB_LOCUT_ID => self.setter.set_parameter(&self.params.reverb_locut, v),
            REVERB_HICUT_ID => self.setter.set_parameter(&self.params.reverb_hicut, v),
            REVERB_FREEZE_ID => self
                .setter
                .set_parameter(&self.params.reverb_freeze, v > 0.5),
            REVERB_TRAILS_ID => self
                .setter
                .set_parameter(&self.params.reverb_trails, v > 0.5),
            IR1_DIST_ID => {
                self.setter.set_parameter(&self.params.ir1_dist, v);
                self.loader
                    .notify_spatial_coords_rt(self.params.snapshot().spatial);
            }
            IR1_POS_ID => {
                self.setter.set_parameter(&self.params.ir1_pos, v);
                self.loader
                    .notify_spatial_coords_rt(self.params.snapshot().spatial);
            }
            IR1_ANGLE_ID => {
                self.setter.set_parameter(&self.params.ir1_angle, v);
                self.loader
                    .notify_spatial_coords_rt(self.params.snapshot().spatial);
            }
            IR2_DIST_ID => {
                self.setter.set_parameter(&self.params.ir2_dist, v);
                self.loader
                    .notify_spatial_coords_rt(self.params.snapshot().spatial);
            }
            IR2_POS_ID => {
                self.setter.set_parameter(&self.params.ir2_pos, v);
                self.loader
                    .notify_spatial_coords_rt(self.params.snapshot().spatial);
            }
            IR2_ANGLE_ID => {
                self.setter.set_parameter(&self.params.ir2_angle, v);
                self.loader
                    .notify_spatial_coords_rt(self.params.snapshot().spatial);
            }
            IR_BLEND_ID => {
                self.setter.set_parameter(&self.params.ir_blend, v);
                self.loader
                    .notify_spatial_coords_rt(self.params.snapshot().spatial);
            }
            _ => {}
        }
    }

    fn end_extended_edit(&mut self, id: u32) {
        match id {
            GATE_BYPASS_ID => self.setter.end_set_parameter(&self.params.gate_bypass),
            GATE_THRESH_ID => self.setter.end_set_parameter(&self.params.gate_thresh),
            GATE_HYST_ID => self.setter.end_set_parameter(&self.params.gate_hyst),
            GATE_ATTACK_ID => self.setter.end_set_parameter(&self.params.gate_attack),
            GATE_HOLD_ID => self.setter.end_set_parameter(&self.params.gate_hold),
            GATE_RELEASE_ID => self.setter.end_set_parameter(&self.params.gate_release),
            GATE_RANGE_ID => self.setter.end_set_parameter(&self.params.gate_range),
            GATE_SC_HPF_ID => self.setter.end_set_parameter(&self.params.gate_sc_hpf),
            GATE_POS_ID => self.setter.end_set_parameter(&self.params.gate_pos),
            GATE_MODE_ID => self.setter.end_set_parameter(&self.params.gate_mode),
            GATE_LOOKAHEAD_ID => self.setter.end_set_parameter(&self.params.gate_lookahead),
            TUNER_ACTIVE_ID => self.setter.end_set_parameter(&self.params.tuner_active),
            TUNER_MUTE_ID => self.setter.end_set_parameter(&self.params.tuner_mute),
            TUNER_REF_A4_ID => self.setter.end_set_parameter(&self.params.tuner_ref_a4),
            TUNER_DISPLAY_ID => self.setter.end_set_parameter(&self.params.tuner_display),
            TUNER_ACCIDENTALS_ID => self
                .setter
                .end_set_parameter(&self.params.tuner_accidentals),
            DELAY_BYPASS_ID => self.setter.end_set_parameter(&self.params.delay_bypass),
            DELAY_MODE_ID => self.setter.end_set_parameter(&self.params.delay_mode),
            DELAY_SYNC_ID => self.setter.end_set_parameter(&self.params.delay_sync),
            DELAY_TIME_MS_ID => self.setter.end_set_parameter(&self.params.delay_time_ms),
            DELAY_SUBDIV_ID => self.setter.end_set_parameter(&self.params.delay_subdiv),
            DELAY_RATIO_ID => self.setter.end_set_parameter(&self.params.delay_ratio),
            DELAY_FEEDBACK_ID => self.setter.end_set_parameter(&self.params.delay_feedback),
            DELAY_MIX_ID => self.setter.end_set_parameter(&self.params.delay_mix),
            DELAY_LOCUT_ID => self.setter.end_set_parameter(&self.params.delay_locut),
            DELAY_HICUT_ID => self.setter.end_set_parameter(&self.params.delay_hicut),
            DELAY_MOD_RATE_ID => self.setter.end_set_parameter(&self.params.delay_mod_rate),
            DELAY_MOD_DEPTH_ID => self.setter.end_set_parameter(&self.params.delay_mod_depth),
            DELAY_DRIVE_ID => self.setter.end_set_parameter(&self.params.delay_drive),
            DELAY_DUCK_ID => self.setter.end_set_parameter(&self.params.delay_duck),
            DELAY_WIDTH_ID => self.setter.end_set_parameter(&self.params.delay_width),
            DELAY_TRAILS_ID => self.setter.end_set_parameter(&self.params.delay_trails),
            REVERB_BYPASS_ID => self.setter.end_set_parameter(&self.params.reverb_bypass),
            REVERB_MODE_ID => self.setter.end_set_parameter(&self.params.reverb_mode),
            REVERB_COLOR_ID => self.setter.end_set_parameter(&self.params.reverb_color),
            REVERB_MIX_ID => self.setter.end_set_parameter(&self.params.reverb_mix),
            REVERB_PREDELAY_ID => self.setter.end_set_parameter(&self.params.reverb_predelay),
            REVERB_DECAY_ID => self.setter.end_set_parameter(&self.params.reverb_decay),
            REVERB_SIZE_ID => self.setter.end_set_parameter(&self.params.reverb_size),
            REVERB_ATTACK_ID => self.setter.end_set_parameter(&self.params.reverb_attack),
            REVERB_DIFF_EARLY_ID => self
                .setter
                .end_set_parameter(&self.params.reverb_diff_early),
            REVERB_DIFF_LATE_ID => self.setter.end_set_parameter(&self.params.reverb_diff_late),
            REVERB_DAMP_HF_ID => self.setter.end_set_parameter(&self.params.reverb_damp_hf),
            REVERB_DAMP_HS_ID => self.setter.end_set_parameter(&self.params.reverb_damp_hs),
            REVERB_DAMP_BF_ID => self.setter.end_set_parameter(&self.params.reverb_damp_bf),
            REVERB_DAMP_BM_ID => self.setter.end_set_parameter(&self.params.reverb_damp_bm),
            REVERB_MOD_RATE_ID => self.setter.end_set_parameter(&self.params.reverb_mod_rate),
            REVERB_MOD_DEPTH_ID => self.setter.end_set_parameter(&self.params.reverb_mod_depth),
            REVERB_LOCUT_ID => self.setter.end_set_parameter(&self.params.reverb_locut),
            REVERB_HICUT_ID => self.setter.end_set_parameter(&self.params.reverb_hicut),
            REVERB_FREEZE_ID => self.setter.end_set_parameter(&self.params.reverb_freeze),
            REVERB_TRAILS_ID => self.setter.end_set_parameter(&self.params.reverb_trails),
            IR1_DIST_ID => self.setter.end_set_parameter(&self.params.ir1_dist),
            IR1_POS_ID => self.setter.end_set_parameter(&self.params.ir1_pos),
            IR1_ANGLE_ID => self.setter.end_set_parameter(&self.params.ir1_angle),
            IR2_DIST_ID => self.setter.end_set_parameter(&self.params.ir2_dist),
            IR2_POS_ID => self.setter.end_set_parameter(&self.params.ir2_pos),
            IR2_ANGLE_ID => self.setter.end_set_parameter(&self.params.ir2_angle),
            IR_BLEND_ID => self.setter.end_set_parameter(&self.params.ir_blend),
            _ => {}
        }
    }

    fn set_internal_bpm(&mut self, bpm: f64) {
        if let Some(telemetry) = self.telemetry {
            telemetry.set_manual_bpm(bpm);
        }
    }

    fn select_model(&mut self, source: &str) {
        if let Ok(mut s) = self.params.model_file.write() {
            *s = source.to_owned();
        }
        let snap = self.params.snapshot();
        self.loader.request_model(
            FileSource::from_state(source),
            snap.param1,
            snap.param2,
            true,
        );
    }

    fn select_cabinet(&mut self, source: &str) {
        if let Ok(mut s) = self.params.cabinet_file.write() {
            *s = source.to_owned();
        }
        if let Some(sr) = self.loader.sample_rate() {
            self.loader
                .request_cabinet(FileSource::from_state(source), sr, true);
        }
    }

    fn open_file_dialog(&mut self, slot: FileSlotKind) {
        if let Some(cb) = self.on_open_dialog.as_mut() {
            cb(slot);
        }
    }

    fn capture_load_trained_model(&mut self, path: &str) {
        self.select_model(path);
    }
}

/// Synchronizes `ui_model.params` from host-automated [`AidaParams`] values prior to painting a frame.
pub fn sync_ui_model_from_plugin(ui_model: &mut UiModel, params: &AidaParams) {
    ui_model.params = params.snapshot();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parameters::ParamIdScheme;
    use aidadx_core::pipeline::EngineOutputs;
    use std::sync::Arc;

    #[test]
    fn sync_ui_model_reflects_host_parameter_changes() {
        let params = AidaParams::new(ParamIdScheme::Clap);
        let outputs = Arc::new(EngineOutputs::new());
        let mut ui = UiModel::new(outputs);

        sync_ui_model_from_plugin(&mut ui, &params);
        assert_eq!(ui.format_trim_readout(ParameterIndex::INLPF), "66.22%");
        assert_eq!(ui.format_knob_readout(ParameterIndex::INLEVEL), "0.0 dB");
        assert!(ui.params.gate.bypass);
        assert!(!ui.params.tuner.active);
        assert!(ui.params.delay.bypass);
        assert!(ui.params.reverb.bypass);
    }

    struct MockGuiContext {
        begins: std::sync::Mutex<Vec<ParamPtr>>,
        sets: std::sync::Mutex<Vec<(ParamPtr, f32)>>,
        ends: std::sync::Mutex<Vec<ParamPtr>>,
    }

    impl MockGuiContext {
        fn new() -> Self {
            Self {
                begins: std::sync::Mutex::new(Vec::new()),
                sets: std::sync::Mutex::new(Vec::new()),
                ends: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    impl GuiContext for MockGuiContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }

        fn request_resize(&self) -> bool {
            false
        }

        unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
            self.begins.lock().unwrap().push(param);
        }

        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
            self.sets.lock().unwrap().push((param, normalized));
        }

        unsafe fn raw_end_set_parameter(&self, param: ParamPtr) {
            self.ends.lock().unwrap().push(param);
        }

        fn get_state(&self) -> PluginState {
            PluginState {
                version: String::new(),
                params: Default::default(),
                fields: Default::default(),
            }
        }

        fn set_state(&self, _state: PluginState) {}
    }

    #[test]
    fn nih_plug_edit_sink_round_trips_all_59_extended_params_and_rejects_nan() {
        let engine = crate::AidaEngine::new();
        let loader = crate::loader::spawn_loader(&engine);
        let params = AidaParams::new(ParamIdScheme::Clap);
        let telemetry = PluginHostTelemetry::default();
        let ctx = MockGuiContext::new();
        let setter = ParamSetter::new(&ctx);
        let mut sink = NihPlugEditSink::new(&setter, &params, &loader).with_telemetry(&telemetry);

        for desc in GATE_PARAMETERS
            .iter()
            .chain(TUNER_PARAMETERS.iter())
            .chain(DELAY_PARAMETERS.iter())
            .chain(REVERB_PARAMETERS.iter())
            .chain(SPATIAL_IR_INPUT_PARAMETERS.iter())
        {
            let target = if desc.is_bool {
                if desc.default > 0.5 {
                    0.0
                } else {
                    1.0
                }
            } else if desc.is_enum {
                desc.max
            } else {
                (desc.min + desc.max) * 0.5
            };
            sink.begin_extended_edit(desc.id);
            sink.set_extended_parameter(desc.id, target);
            sink.end_extended_edit(desc.id);

            let (ptr, norm) = *ctx.sets.lock().unwrap().last().expect("set recorded");
            // SAFETY: `params` outlives `ptr`.
            let plain = unsafe { ptr.preview_plain(norm) };
            assert!(
                (plain - target).abs() < 1e-2,
                "{} ({}): expected {target}, got {plain}",
                desc.symbol,
                desc.id
            );

            // Non-finite values must be ignored without dispatching any host automation event.
            let sets_before = ctx.sets.lock().unwrap().len();
            sink.set_extended_parameter(desc.id, f32::NAN);
            sink.set_extended_parameter(desc.id, f32::INFINITY);
            assert_eq!(ctx.sets.lock().unwrap().len(), sets_before);
        }

        assert_eq!(ctx.begins.lock().unwrap().len(), 59);
        assert_eq!(ctx.sets.lock().unwrap().len(), 59);
        assert_eq!(ctx.ends.lock().unwrap().len(), 59);

        // Clamping check: out-of-range values clamp to [min, max].
        sink.set_extended_parameter(GATE_THRESH_ID, -999.0);
        let (ptr, norm) = *ctx.sets.lock().unwrap().last().unwrap();
        assert!((unsafe { ptr.preview_plain(norm) } - (-90.0)).abs() < 1e-3);

        sink.set_extended_parameter(TUNER_REF_A4_ID, 999.0);
        let (ptr, norm) = *ctx.sets.lock().unwrap().last().unwrap();
        assert!((unsafe { ptr.preview_plain(norm) } - 465.0).abs() < 1e-3);

        sink.set_extended_parameter(DELAY_FEEDBACK_ID, 250.0);
        let (ptr, norm) = *ctx.sets.lock().unwrap().last().unwrap();
        assert!((unsafe { ptr.preview_plain(norm) } - 110.0).abs() < 1e-3);

        sink.set_extended_parameter(REVERB_MIX_ID, -50.0);
        let (ptr, norm) = *ctx.sets.lock().unwrap().last().unwrap();
        assert!((unsafe { ptr.preview_plain(norm) } - 0.0).abs() < 1e-3);

        sink.set_extended_parameter(IR_BLEND_ID, 2.5);
        let (ptr, norm) = *ctx.sets.lock().unwrap().last().unwrap();
        assert!((unsafe { ptr.preview_plain(norm) } - 1.0).abs() < 1e-3);

        // Unknown / gap / read-only output IDs must be ignored cleanly.
        let sets_before = ctx.sets.lock().unwrap().len();
        for gap_id in [23u32, 76, 77, 85, 93, 96, 999] {
            sink.set_extended_parameter(gap_id, 0.5);
        }
        assert_eq!(ctx.sets.lock().unwrap().len(), sets_before);

        // Tap tempo / manual BPM updates forward to PluginHostTelemetry with clamping & NaN guard.
        sink.set_internal_bpm(142.5);
        assert!((telemetry.manual_bpm() - 142.5).abs() < 1e-9);
        sink.set_internal_bpm(f64::NAN);
        assert!((telemetry.manual_bpm() - 142.5).abs() < 1e-9);
        sink.set_internal_bpm(999.0);
        assert!((telemetry.manual_bpm() - 300.0).abs() < 1e-9);
        sink.set_internal_bpm(10.0);
        assert!((telemetry.manual_bpm() - 40.0).abs() < 1e-9);

        // Verify sync_ui_model_from_plugin propagates extended params into UiModel.
        let outputs = Arc::new(EngineOutputs::new());
        let mut ui = UiModel::new(outputs);
        sync_ui_model_from_plugin(&mut ui, &params);
        assert_eq!(ui.params, params.snapshot());
    }
}

