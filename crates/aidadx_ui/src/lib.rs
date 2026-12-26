//! AIDA-X Comp 3 Boutique Amp-Head UI crate (`aidadx_ui`, `TICKET-006`, `TICKET-007`, `TICKET-014`,
//! `TICKET-027`, `TICKET-028`, `TICKET-029`, `TICKET-030`).
//!
//! - **Always available** (including `--no-default-features` for `aidadx_ios` / headless tests):
//!   - [`assets`]: 7 provenance-embedded HiDPI 3D hardware plates, 3 canonical brand SVGs,
//!     and 5 self-hosted TrueType (`.ttf`) + opt-in Web (`.woff2`) fonts.
//!   - [`theme`]: Normative `DESIGN.md` sRGB tokens and 4-zone `16:9` Comp 3 [`theme::StageLayout`].
//!   - [`model`]: Host-agnostic [`model::UiModel`] & [`model::ParamEditSink`] reading
//!     `aidadx_core::pipeline` (`PARAMETERS`, `GATE_PARAMETERS`, `TUNER_PARAMETERS`,
//!     `DELAY_PARAMETERS`, `REVERB_PARAMETERS`, `ParamSnapshot`, `EngineOutputs`,
//!     `MeterBallistics`, `TunerTelemetrySnapshot`).
//! - **GPU-enabled** (`feature = "gpu"`, enabled by default on desktop/plugin targets):
//!   - [`widgets`]: Dedicated interactive Comp 3 widgets (`AidaKnob`, `AidaPowerJewel`,
//!     `AidaBatSwitch`, `AidaMeter`, `AidaSignalChainStrip`, `AidaHeaderFileSlot`, `AidaFineTuneBar`,
//!     `AidaTunerOverlay`, `AidaGateDrawer`, `AidaDelayBay`, `AidaReverbBay`).
//!   - [`app`]: [`app::AidaUiApp`] `egui` Comp 3 4-zone Amp-Head application shell.
//!   - [`backend`]: [`backend::WgpuUiBackend`] `wgpu` + `egui-wgpu` hardware/offscreen renderer
//!     with trilinear-mipmapped `Rgba8UnormSrgb` plate textures.

pub mod assets;
pub mod capture;
pub mod model;
pub mod theme;

#[cfg(feature = "gpu")]
pub mod app;
#[cfg(feature = "gpu")]
pub mod backend;
#[cfg(feature = "gpu")]
pub mod capture_ui;
#[cfg(feature = "gpu")]
pub mod widgets;
