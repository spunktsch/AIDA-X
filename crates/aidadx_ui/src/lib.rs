//! AIDA-X Comp 3 Boutique Amp-Head UI crate (`aidadx_ui`).
//!
//! Exposes the shared embedded asset catalog ([`assets`]) consumed by desktop
//! (`egui` + `wgpu`, `TICKET-006`), iOS (`SwiftUI`, `TICKET-011` via `aidadx_ios`),
//! and Web/WASM (`TICKET-012`), with zero dependency on `nih_plug` or legacy C++
//! `graphics/png/*` pedal bitmaps.

pub mod assets;
