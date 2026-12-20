//! Host automation bridge connecting `aidadx_ui::model::{UiModel, ParamEditSink}` to
//! `nih_plug::prelude::ParamSetter`, [`crate::AidaParams`], and [`crate::FileLoader`]
//! (`TICKET-007`).

use aidadx_core::pipeline::{EqPosition, MidType, ParameterIndex};
use aidadx_ui::model::{FileSlotKind, ParamEditSink, UiModel};
use nih_plug::prelude::*;

use crate::loader::{FileLoader, FileSource};
use crate::parameters::{AidaParams, EqPositionParam, MidTypeParam};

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
            on_open_dialog: None,
        }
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
        assert_eq!(ui.format_trim_readout(ParameterIndex::INLPF), "66%");
        assert_eq!(ui.format_knob_readout(ParameterIndex::INLEVEL), "0.0 dB");
    }
}
