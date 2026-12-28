//! Normative Comp 3 design tokens and 4-zone proportional stage geometry
//! (`DESIGN.md` — *"The Acid-Lime Boutique Head"*, `.impeccable/design.json`,
//! and `docs/ui-preview/styles.css`).
//!
//! Shared across desktop (`egui` + `wgpu`), Web/WASM, and iOS (`SwiftUI` via `aidadx_ios`).

use aidadx_core::pipeline::{GateState, MeterColor, ReverbColor};

/// Simple `[R, G, B, A]` sRGB color token usable with or without `egui`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RgbaColor(pub [u8; 4]);

impl RgbaColor {
    /// Constructs an opaque sRGB color from `(r, g, b)`.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b, 255])
    }

    /// Constructs a straight-alpha sRGB color from `(r, g, b, a)`.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }

    /// Returns `[r, g, b, a]`.
    pub const fn to_array(self) -> [u8; 4] {
        self.0
    }

    #[cfg(feature = "gpu")]
    /// Converts into an `egui::Color32` (`from_rgba_unmultiplied`).
    pub fn to_color32(self) -> egui::Color32 {
        let [r, g, b, a] = self.0;
        egui::Color32::from_rgba_unmultiplied(r, g, b, a)
    }
}

// ==================== NORMATIVE PALETTE (DESIGN.MD) ====================
// Note: `The No-Purple-Frame Rule` — legacy C++ inverted-purple window borders are banned.

/// Ambient studio stage obsidian backdrop (`#121210`).
pub const STAGE_OBSIDIAN: RgbaColor = RgbaColor::rgb(0x12, 0x12, 0x10);
/// Center radial studio stage highlight (`#1F1F1C`).
pub const STAGE_RADIAL_CENTER: RgbaColor = RgbaColor::rgb(0x1F, 0x1F, 0x1C);
/// Top utility header bar charcoal (`#222220`).
pub const HEADER_CHARCOAL: RgbaColor = RgbaColor::rgb(0x22, 0x22, 0x20);
/// Bottom `FINE-TUNE` bar charcoal (`#171716`).
pub const FOOTER_CHARCOAL: RgbaColor = RgbaColor::rgb(0x17, 0x17, 0x16);
/// Utility bar structural 1px divider (`#33322E`).
pub const BAR_BORDER: RgbaColor = RgbaColor::rgb(0x33, 0x32, 0x2E);
/// Recessed `.json`/`.wav` file-loader slot background (`#181816`).
pub const SLOT_RECESS: RgbaColor = RgbaColor::rgb(0x18, 0x18, 0x16);
/// Recessed file-loader slot border (`#3A3934`).
pub const SLOT_BORDER: RgbaColor = RgbaColor::rgb(0x3A, 0x39, 0x34);
/// File-loader slot hover border (`#57564E`).
pub const SLOT_BORDER_HOVER: RgbaColor = RgbaColor::rgb(0x57, 0x56, 0x4E);
/// Signal-chain node & meter pill surface (`#1F201D`).
pub const PILL_SURFACE: RgbaColor = RgbaColor::rgb(0x1F, 0x20, 0x1D);
/// Signal-chain node & meter pill neutral border (`#3E3F39`).
pub const PILL_BORDER: RgbaColor = RgbaColor::rgb(0x3E, 0x3F, 0x39);
/// Engaged signal-chain stage pill dark olive ground (`#2A3911`).
pub const PILL_ACTIVE_OLIVE: RgbaColor = RgbaColor::rgb(0x2A, 0x39, 0x11);
/// Recessed warm-bronze faceplate dark ground (`#1C170C`).
pub const FACEPLATE_BRONZE_DARK: RgbaColor = RgbaColor::rgb(0x1C, 0x17, 0x0C);
/// Recessed warm-bronze faceplate warm highlight (`#2A220F`).
pub const FACEPLATE_BRONZE_WARM: RgbaColor = RgbaColor::rgb(0x2A, 0x22, 0x0F);

/// Canonical AIDA-X vivid acid-lime (`#9EF902`).
pub const ACID_LIME: RgbaColor = RgbaColor::rgb(0x9E, 0xF9, 0x02);
/// Bright acid-lime focus/active highlight (`#CDFF05`).
pub const ACID_LIME_BRIGHT: RgbaColor = RgbaColor::rgb(0xCD, 0xFF, 0x05);
/// Deep acid-lime mosaic anchor (`#8BF700`).
pub const ACID_LIME_DEEP: RgbaColor = RgbaColor::rgb(0x8B, 0xF7, 0x00);
/// Signal-chain horizontal wire muted olive endpoint (`#5E8414`).
pub const SIGNAL_WIRE_OLIVE: RgbaColor = RgbaColor::rgb(0x5E, 0x84, 0x14);
/// Upper baffle forest-black primary display ink (`#162406`, `>= 7.5:1` on lime).
pub const BAFFLE_INK: RgbaColor = RgbaColor::rgb(0x16, 0x24, 0x06);
/// Upper baffle forest-black subtitle ink (`#243807`).
pub const BAFFLE_SUB_INK: RgbaColor = RgbaColor::rgb(0x24, 0x38, 0x07);

/// Safe peak meter green (`#A4F44D`).
pub const METER_GREEN: RgbaColor = RgbaColor::rgb(0xA4, 0xF4, 0x4D);
/// Headroom warning peak meter yellow (`#F4F14D`).
pub const METER_YELLOW: RgbaColor = RgbaColor::rgb(0xF4, 0xF1, 0x4D);
/// Clipping peak meter red (`#F44D50`).
pub const METER_RED: RgbaColor = RgbaColor::rgb(0xF4, 0x4D, 0x50);
/// Unlit segmented meter cell (`#252621`).
pub const METER_UNLIT: RgbaColor = RgbaColor::rgb(0x25, 0x26, 0x21);
/// Recessed segmented meter well (`#10100E`).
pub const METER_WELL: RgbaColor = RgbaColor::rgb(0x10, 0x10, 0x0E);

/// Primary warm ivory silkscreen lettering (`#DBD8CE`).
pub const SILKSCREEN_IVORY: RgbaColor = RgbaColor::rgb(0xDB, 0xD8, 0xCE);
/// Secondary warm brass silkscreen headers, ticks, and numeric readouts (`#CFC7B2`).
pub const SILKSCREEN_BRASS: RgbaColor = RgbaColor::rgb(0xCF, 0xC7, 0xB2);
/// Minor dial tick stroke (`#8F8875`).
pub const DIAL_TICK_MINOR: RgbaColor = RgbaColor::rgb(0x8F, 0x88, 0x75);
/// Silkscreened dial numeral stroke (`#B5AD98`).
pub const DIAL_NUMERAL_STROKE: RgbaColor = RgbaColor::rgb(0xB5, 0xAD, 0x98);
/// Muted inactive switch pole & secondary status ink (`#A6A59C`).
pub const SILKSCREEN_MUTED: RgbaColor = RgbaColor::rgb(0xA6, 0xA5, 0x9C);
/// Riveted gunmetal cabinet badge lettering (`#A7A295`).
pub const CABINET_BADGE_INK: RgbaColor = RgbaColor::rgb(0xA7, 0xA2, 0x95);
/// Locked conditioning knob tint (`#7E7A70`).
pub const KNOB_LOCKED: RgbaColor = RgbaColor::rgb(0x7E, 0x7A, 0x70);

// ==================== SIGNAL-CHAIN BLOCK PALETTE (1:1 MOD DWARF HMI LED <-> UI) ====================
// Mirrors `mode_aidax.c` on MOD Dwarf (7 discrete RGB-LEDs: YELLOW, GREEN, RED, WHITE, CYAN, MAGENTA, BLUE).

/// Signal-chain `GATE` block accent — Dwarf `YELLOW` -> Amber (`#F5A623`).
pub const BLOCK_GATE_ACCENT: RgbaColor = RgbaColor::rgb(0xF5, 0xA6, 0x23);
/// Signal-chain `GATE` block active recessed fill (`#2F230C`).
pub const BLOCK_GATE_FILL: RgbaColor = RgbaColor::rgb(0x2F, 0x23, 0x0C);
/// Signal-chain `NEURAL AMP` block accent — Dwarf `GREEN` -> Acid-Lime (`#9EF902`).
pub const BLOCK_AMP_ACCENT: RgbaColor = ACID_LIME;
/// Signal-chain `NEURAL AMP` block active recessed fill (`#2A3911`).
pub const BLOCK_AMP_FILL: RgbaColor = PILL_ACTIVE_OLIVE;
/// Signal-chain `TONE EQ` block accent — Dwarf `RED` -> Crimson (`#F04E4E`).
pub const BLOCK_EQ_ACCENT: RgbaColor = RgbaColor::rgb(0xF0, 0x4E, 0x4E);
/// Signal-chain `TONE EQ` block active recessed fill (`#311414`).
pub const BLOCK_EQ_FILL: RgbaColor = RgbaColor::rgb(0x31, 0x14, 0x14);
/// Signal-chain `CAB IR` block accent — Dwarf `WHITE` -> Silkscreen (`#E8DFC8`).
pub const BLOCK_CAB_ACCENT: RgbaColor = RgbaColor::rgb(0xE8, 0xDF, 0xC8);
/// Signal-chain `CAB IR` block active recessed fill (`#2A2823`).
pub const BLOCK_CAB_FILL: RgbaColor = RgbaColor::rgb(0x2A, 0x28, 0x23);
/// Signal-chain `DELAY` block accent — Dwarf `CYAN` -> Cyan (`#7CE8FF`).
pub const BLOCK_DELAY_ACCENT: RgbaColor = RgbaColor::rgb(0x7C, 0xE8, 0xFF);
/// Signal-chain `DELAY` block bright pulse highlight (`#B8F4FF`).
pub const BLOCK_DELAY_BRIGHT: RgbaColor = RgbaColor::rgb(0xB8, 0xF4, 0xFF);
/// Signal-chain `DELAY` block active recessed fill (`#12272F`).
pub const BLOCK_DELAY_FILL: RgbaColor = RgbaColor::rgb(0x12, 0x27, 0x2F);
/// Signal-chain `REVERB 1` (Aether) block accent — Dwarf `MAGENTA` -> Purple/Magenta (`#C77DFF`).
pub const BLOCK_REVERB1_ACCENT: RgbaColor = RgbaColor::rgb(0xC7, 0x7D, 0xFF);
/// Signal-chain `REVERB 1` (Aether) block active recessed fill (`#271734`).
pub const BLOCK_REVERB1_FILL: RgbaColor = RgbaColor::rgb(0x27, 0x17, 0x34);
/// Signal-chain `REVERB 2` (Taj Mahal) block accent — Dwarf `BLUE` -> Cobalt Blue (`#4DA6FF`).
pub const BLOCK_REVERB2_ACCENT: RgbaColor = RgbaColor::rgb(0x4D, 0xA6, 0xFF);
/// Signal-chain `REVERB 2` (Taj Mahal) block active recessed fill (`#122336`).
pub const BLOCK_REVERB2_FILL: RgbaColor = RgbaColor::rgb(0x12, 0x23, 0x36);

// ==================== TUNER & REVERB COMP 3 TOKENS ====================

/// Acid-Lime in-tune center lock (`#53F700`, `|cents| <= 2.0`, `TICKET-028`).
pub const TUNER_IN_TUNE: RgbaColor = RgbaColor::rgb(0x53, 0xF7, 0x00);
/// Tuner mild flat/sharp warning amber (`#F5A623`, `2.0 < |cents| <= 15.0`).
pub const TUNER_AMBER: RgbaColor = RgbaColor::rgb(0xF5, 0xA6, 0x23);
/// Tuner strong flat/sharp crimson (`#E83B45`, `|cents| > 15.0`).
pub const TUNER_CRIMSON: RgbaColor = RgbaColor::rgb(0xE8, 0x3B, 0x45);
/// Tuner dimmed hold-last-note & idle (`—`) readout ink (`#6E6D66`).
pub const TUNER_HOLD_DIM: RgbaColor = RgbaColor::rgb(0x6E, 0x6D, 0x66);
/// Tuner active `MUTE` pill recessed crimson ground (`#3B1618`).
pub const TUNER_MUTE_CRIMSON_BG: RgbaColor = RgbaColor::rgb(0x3B, 0x16, 0x18);

/// Reverb `1970s` era warm amber-cream accent (`#E8B96A`, `TICKET-030`).
pub const REVERB_ERA_1970S_ACCENT: RgbaColor = RgbaColor::rgb(0xE8, 0xB9, 0x6A);
/// Reverb `1970s` era dark warm recessed surface (`#2D2414`).
pub const REVERB_ERA_1970S_FILL: RgbaColor = RgbaColor::rgb(0x2D, 0x24, 0x14);
/// Reverb `1980s` era cool retro cyan-slate accent (`#6EC4D8`).
pub const REVERB_ERA_1980S_ACCENT: RgbaColor = RgbaColor::rgb(0x6E, 0xC4, 0xD8);
/// Reverb `1980s` era dark cool recessed surface (`#16272E`).
pub const REVERB_ERA_1980S_FILL: RgbaColor = RgbaColor::rgb(0x16, 0x27, 0x2E);
/// Reverb `NOW` era canonical Reverb 1 Magenta accent (`#C77DFF`, Dwarf `MAGENTA`).
pub const REVERB_ERA_NOW_ACCENT: RgbaColor = BLOCK_REVERB1_ACCENT;
/// Reverb `NOW` era dark recessed Magenta surface (`#271734`).
pub const REVERB_ERA_NOW_FILL: RgbaColor = BLOCK_REVERB1_FILL;
/// Reverb `FREEZE` latch icy-cyan accent (`#7CE8FF`).
pub const REVERB_FREEZE_ACCENT: RgbaColor = RgbaColor::rgb(0x7C, 0xE8, 0xFF);
/// Reverb `FREEZE` latch recessed icy-blue surface (`#142933`).
pub const REVERB_FREEZE_FILL: RgbaColor = RgbaColor::rgb(0x14, 0x29, 0x33);

/// Reverb 2 (NHE Taj Mahal) `VINTAGE` 1988 accent — Dwarf `BLUE` -> Cobalt Blue (`#4DA6FF`).
pub const REVERB2_VINTAGE_ACCENT: RgbaColor = BLOCK_REVERB2_ACCENT;
/// Reverb 2 (NHE Taj Mahal) `VINTAGE` dark cobalt recessed fill (`#122336`).
pub const REVERB2_VINTAGE_FILL: RgbaColor = BLOCK_REVERB2_FILL;
/// Reverb 2 (NHE Taj Mahal) clean modern bright ice-blue accent (`#78BEFF`).
pub const REVERB2_CLEAN_ACCENT: RgbaColor = RgbaColor::rgb(0x78, 0xBE, 0xFF);
/// Reverb 2 (NHE Taj Mahal) clean dark slate-blue fill (`#162A3D`).
pub const REVERB2_CLEAN_FILL: RgbaColor = RgbaColor::rgb(0x16, 0x2A, 0x3D);

/// Maps a [`ReverbColor`] era to its `(accent, fill)` Comp 3 tint pair.
pub const fn reverb_era_colors(color: ReverbColor) -> (RgbaColor, RgbaColor) {
    match color {
        ReverbColor::Era1970s => (REVERB_ERA_1970S_ACCENT, REVERB_ERA_1970S_FILL),
        ReverbColor::Era1980s => (REVERB_ERA_1980S_ACCENT, REVERB_ERA_1980S_FILL),
        ReverbColor::Now => (REVERB_ERA_NOW_ACCENT, REVERB_ERA_NOW_FILL),
    }
}

// ==================== NOISE GATE COMP 3 TOKENS (TICKET-027) ====================

/// Noise Gate `Open` / `Attack` tri-color LED: canonical Acid-Lime (`#9EF902`).
pub const GATE_LED_OPEN: RgbaColor = ACID_LIME;
/// Noise Gate `Hold` / `Release` tri-color LED: warm Amber (`#F5A623`).
pub const GATE_LED_HOLD: RgbaColor = TUNER_AMBER;
/// Noise Gate `Closed` tri-color LED: Dim Slate (`#50565E`).
pub const GATE_LED_CLOSED: RgbaColor = RgbaColor::rgb(0x50, 0x56, 0x5E);
/// Noise Gate `Bypassed` tri-color LED: unlit charcoal (`#363530`).
pub const GATE_LED_OFF: RgbaColor = RgbaColor::rgb(0x36, 0x35, 0x30);
/// Noise Gate Gain Reduction meter start fill (moderate GR, amber `#F5A623`).
pub const GATE_GR_FILL_START: RgbaColor = TUNER_AMBER;
/// Noise Gate Gain Reduction meter deep fill (heavy GR, crimson `#E83B45`).
pub const GATE_GR_FILL_DEEP: RgbaColor = TUNER_CRIMSON;
/// Noise Gate live post-SC-HPF key-level outer ring (`#8BF700`).
pub const GATE_KEY_RING: RgbaColor = ACID_LIME_DEEP;
/// Noise Gate threshold marker tick on the key-level ring (`#CDFF05`).
pub const GATE_THRESH_MARKER: RgbaColor = ACID_LIME_BRIGHT;
/// Noise Gate Lookahead active latency-hint accent (`#7CE8FF`).
pub const GATE_LOOKAHEAD_ACCENT: RgbaColor = REVERB_FREEZE_ACCENT;
/// Noise Gate Lookahead active surface fill (`#142933`).
pub const GATE_LOOKAHEAD_FILL: RgbaColor = REVERB_FREEZE_FILL;

/// Maps a [`GateState`] and bypass flag to its Comp 3 tri-color LED token.
pub const fn gate_state_color(state: GateState, bypassed: bool) -> RgbaColor {
    if bypassed {
        return GATE_LED_OFF;
    }
    match state {
        GateState::Open => GATE_LED_OPEN,
        GateState::HoldRelease => GATE_LED_HOLD,
        GateState::Closed => GATE_LED_CLOSED,
    }
}

// ==================== STEREO DELAY COMP 3 TOKENS (TICKET-029) ====================

/// Stereo Delay tempo-pulsing LED bright core (`#B8F4FF`, Dwarf `CYAN`).
pub const DELAY_PULSE_CORE: RgbaColor = BLOCK_DELAY_BRIGHT;
/// Stereo Delay active LED base color: Dwarf `CYAN` (`#7CE8FF`).
pub const DELAY_LED_ON: RgbaColor = BLOCK_DELAY_ACCENT;
/// Stereo Delay bypassed LED color: unlit charcoal (`#363530`).
pub const DELAY_LED_OFF: RgbaColor = GATE_LED_OFF;
/// Stereo Delay `FEEDBACK > 100%` self-oscillation warning arc amber (`#F5A623`).
pub const DELAY_SELF_OSC_WARN: RgbaColor = TUNER_AMBER;
/// Stereo Delay `HOST` tempo-sync indicator icy-cyan accent (`#7CE8FF`).
pub const DELAY_HOST_SYNC_ACCENT: RgbaColor = REVERB_FREEZE_ACCENT;
/// Stereo Delay `HOST` tempo-sync subtle recessed fill (`#142933`).
pub const DELAY_HOST_SYNC_FILL: RgbaColor = REVERB_FREEZE_FILL;
/// Stereo Delay `TAP` / `SYNC` / `TRAILS` active cyan recessed surface (`#12272F`).
pub const DELAY_ACTIVE_FILL: RgbaColor = BLOCK_DELAY_FILL;

// ==================== DRUM SEQUENCER COMP 3 TOKENS (TICKET-031) ====================

/// Drum step Accent (`vel >= 120`): canonical Acid-Lime (`#9EF902`).
pub const DRUM_STEP_ACCENT: RgbaColor = ACID_LIME;
/// Drum step Normal (`70..120`): warm Amber (`#F5A623`).
pub const DRUM_STEP_NORMAL: RgbaColor = TUNER_AMBER;
/// Drum step Ghost (`1..70`): muted Warm Olive (`#4D6001`, no cold slate-green).
pub const DRUM_STEP_GHOST: RgbaColor = RgbaColor::rgb(0x4D, 0x60, 0x01);
/// Drum step Ghost recessed surface (`#2A3911`).
pub const DRUM_STEP_GHOST_BG: RgbaColor = PILL_ACTIVE_OLIVE;
/// Drum pad Mute badge crimson (`#E83B45`).
pub const DRUM_MUTE_RED: RgbaColor = TUNER_CRIMSON;
/// Drum pad Solo badge warm Amber (`#F5A623`).
pub const DRUM_SOLO_AMBER: RgbaColor = TUNER_AMBER;
/// Drum `HOST SYNC` icy-cyan accent (`#7CE8FF`).
pub const DRUM_HOST_SYNC_ACCENT: RgbaColor = DELAY_HOST_SYNC_ACCENT;
/// Drum `HOST SYNC` recessed icy-blue fill (`#142933`).
pub const DRUM_HOST_SYNC_FILL: RgbaColor = DELAY_HOST_SYNC_FILL;

/// Maps a core [`MeterColor`] directly to its single-source `DESIGN.md` [`RgbaColor`].
pub const fn meter_color_rgba(color: MeterColor) -> RgbaColor {
    let [r, g, b] = color.rgb();
    RgbaColor::rgb(r, g, b)
}

// ==================== STAGE & TYPOGRAPHY CONSTANTS ====================

/// Default logical `16:9` desktop stage width in points (`1280x720`).
pub const DEFAULT_STAGE_WIDTH: f32 = 1280.0;
/// Default logical `16:9` desktop stage height in points (`1280x720`).
pub const DEFAULT_STAGE_HEIGHT: f32 = 720.0;
/// Compact `16:9` desktop stage width (`1120x630`).
pub const COMPACT_STAGE_WIDTH: f32 = 1120.0;
/// Compact `16:9` desktop stage height (`1120x630`).
pub const COMPACT_STAGE_HEIGHT: f32 = 630.0;
/// Minimum resizable `16:9` desktop window width (`960x540`).
pub const MIN_STAGE_WIDTH: f32 = 960.0;
/// Minimum resizable `16:9` desktop window height (`960x540`).
pub const MIN_STAGE_HEIGHT: f32 = 540.0;
/// Target desktop aspect ratio (`16.0 / 9.0`).
pub const STAGE_ASPECT_RATIO: f32 = 16.0 / 9.0;
/// Minimum functional UI font size in logical points (`The 11px Silkscreen Floor Rule`).
pub const MIN_UI_FONT_PX: f32 = 11.0;

/// Axis-aligned rectangle in logical points (`x`, `y`, `w`, `h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LogicalRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    /// Evaluates a sub-rectangle expressed as `[0.0..1.0]` fractions of `self`.
    pub fn sub_rect(
        self,
        left_frac: f32,
        top_frac: f32,
        width_frac: f32,
        height_frac: f32,
    ) -> Self {
        Self {
            x: self.x + self.w * left_frac,
            y: self.y + self.h * top_frac,
            w: self.w * width_frac,
            h: self.h * height_frac,
        }
    }

    /// Evaluates a 2D point expressed as `[0.0..1.0]` fractions of `self`.
    pub fn point_at(self, x_frac: f32, y_frac: f32) -> (f32, f32) {
        (self.x + self.w * x_frac, self.y + self.h * y_frac)
    }

    #[cfg(feature = "gpu")]
    pub fn to_egui(self) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(self.x, self.y), egui::vec2(self.w, self.h))
    }
}

/// Five silkscreened faceplate section bays `(title, left_frac, right_frac)` rendered dynamically
/// onto the clean brushed bronze faceplate so dividers & hairlines match knob spacing pixel-for-pixel.
pub const FACEPLATE_BAYS: [(&str, f32, f32); 5] = [
    ("POWER & INPUT", 0.064, 0.254),
    ("NEURAL", 0.254, 0.406),
    ("TONE STACK", 0.406, 0.703),
    ("POWER AMP", 0.703, 0.855),
    ("MASTER", 0.855, 0.936),
];

/// Five silkscreened faceplate section header centers (`y = 62.0%`).
pub const FACEPLATE_HEADERS: [(&str, f32); 5] = [
    ("POWER & INPUT", 0.1590),
    ("NEURAL", 0.3300),
    ("TONE STACK", 0.5545),
    ("POWER AMP", 0.7790),
    ("MASTER", 0.8955),
];

/// Mastered dark-studio `amp-head-chassis.png` (`1920x902`) vertical UV split where the recessed baffle begins.
pub const CHASSIS_BAFFLE_TOP_UV: f32 = 0.15948;
/// Mastered dark-studio `amp-head-chassis.png` (`1920x902`) vertical UV split where the bronze faceplate begins.
pub const CHASSIS_FACEPLATE_TOP_UV: f32 = 0.59483;
/// `lime-triangle-baffle.png` vertical UV bounds for distortion-free 3-slice rendering.
pub const BAFFLE_TOP_BEVEL_START_UV: f32 = 0.048;
pub const BAFFLE_TOP_BEVEL_END_UV: f32 = 0.108;
pub const BAFFLE_INNER_TOP_UV: f32 = 0.180;
pub const BAFFLE_INNER_BOT_UV: f32 = 0.820;
pub const BAFFLE_BOT_BEVEL_START_UV: f32 = 0.950;

/// Computed 4-zone Comp 3 stage geometry fitted inside an arbitrary host viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageLayout {
    /// Full host viewport bounds.
    pub viewport: LogicalRect,
    /// Fitted `16:9` plugin stage bounds (letterboxed/pillarboxed on `#121210` if host ratio differs).
    pub stage: LogicalRect,
    /// Proportional horizontal scale relative to [`DEFAULT_STAGE_WIDTH`] (`1280.0`).
    pub scale: f32,
    /// Zone 1: Top Studio Utility Header (`6.667%` of stage height, ~48 px at 720p).
    pub top_bar: LogicalRect,
    /// Zone 2: Centered Signal-Chain Strip (`left: 17.5%, top: 8.056%, width: 65.0%, height: 6.944%`).
    pub signal_chain_strip: LogicalRect,
    /// Zone 3: Physical Black-Tolex Amp-Head Cabinet (`left: 2.381%, top: 16.389%, width: 95.238%, height: 70.0%`).
    pub amp_head_unit: LogicalRect,
    /// Upper Recessed Acid-Lime Triangle-Mosaic Baffle inside `amp_head_unit` (~200 px at 720p, 1:1 unstretched).
    pub baffle_stage: LogicalRect,
    /// Lower Bronze Faceplate & Bottom Tolex band (`v: CHASSIS_FACEPLATE_TOP_UV..1.0`).
    pub faceplate_band: LogicalRect,
    /// Faceted Emerald Pilot Jewel bounds inside `amp_head_unit`.
    pub pilot_jewel: LogicalRect,
    /// Zone 4: Bottom `FINE-TUNE` Studio Trim Bar (`bottom 11.389%` of stage height, ~82 px at 720p).
    pub bottom_bar: LogicalRect,
}

impl StageLayout {
    /// Computes the `16:9` Comp 3 4-zone geometry for a logical viewport `(viewport_w, viewport_h)`,
    /// enforcing the `960x540` minimum stage floor when clamping is requested.
    pub fn compute(viewport_w: f32, viewport_h: f32) -> Self {
        let vw = viewport_w.max(MIN_STAGE_WIDTH);
        let vh = viewport_h.max(MIN_STAGE_HEIGHT);
        let viewport = LogicalRect::new(0.0, 0.0, vw, vh);

        let (stage_w, stage_h) = if vw / vh > STAGE_ASPECT_RATIO {
            let h = vh;
            (h * STAGE_ASPECT_RATIO, h)
        } else {
            let w = vw;
            (w, w / STAGE_ASPECT_RATIO)
        };

        let stage = LogicalRect::new((vw - stage_w) * 0.5, (vh - stage_h) * 0.5, stage_w, stage_h);
        let scale = stage.w / DEFAULT_STAGE_WIDTH;

        let top_bar = stage.sub_rect(0.0, 0.0, 1.0, 0.06667);
        let signal_chain_strip = stage.sub_rect(0.175, 0.08056, 0.650, 0.06944);
        // Lock `amp_head_unit` to the exact 1:1 natural aspect ratio of `amp-head-chassis.png`
        // (`1920x902` = 2.128603) so the handle, Tolex, corner protectors, bronze faceplate,
        // rubber feet, and floor shadow render with ZERO horizontal or vertical distortion.
        let chassis_aspect = 1920.0_f32 / 902.0_f32;
        let max_h = stage.h * 0.742;
        let max_w = stage.w * 0.960;
        let (amp_w, amp_h) = if max_h * chassis_aspect <= max_w {
            (max_h * chassis_aspect, max_h)
        } else {
            (max_w, max_w / chassis_aspect)
        };
        let amp_top = stage.y + stage.h * 0.155 + (max_h - amp_h) * 0.5;
        let amp_head_unit = LogicalRect::new(
            stage.x + (stage.w - amp_w) * 0.5,
            amp_top,
            amp_w,
            amp_h,
        );
        // Exact visible woven acid-lime baffle UV bounds of `amp-head-chassis.png` (`3840x1804`):
        // - woven baffle: `u = 0.0643..0.9341` (center `0.4992`), `v = 0.1685..0.5865` (center `0.3775`)
        // - bronze faceplate + bottom Tolex + feet + floor shadow: `v = 0.59483..1.00000`
        let baffle_stage = amp_head_unit.sub_rect(
            0.0643,
            0.1685,
            0.8698,
            0.5865 - 0.1685,
        );
        let faceplate_band = amp_head_unit.sub_rect(
            0.0,
            CHASSIS_FACEPLATE_TOP_UV,
            1.0,
            1.0 - CHASSIS_FACEPLATE_TOP_UV,
        );

        let orig_span = 1.0 - CHASSIS_FACEPLATE_TOP_UV;
        let map_y = |orig_y: f32| {
            faceplate_band.y + ((orig_y - CHASSIS_FACEPLATE_TOP_UV) / orig_span) * faceplate_band.h
        };
        let map_h = |orig_h: f32| (orig_h / orig_span) * faceplate_band.h;

        let jewel_w = amp_head_unit.w * 0.0430;
        let jewel_h = map_h(0.0890);
        let control_cy = map_y(0.7140);
        let pilot_jewel = LogicalRect::new(
            amp_head_unit.x + amp_head_unit.w * 0.1040 - jewel_w * 0.5,
            control_cy - jewel_h * 0.5,
            jewel_w,
            jewel_h,
        );
        let bottom_bar = stage.sub_rect(0.0, 1.0 - 0.09444, 1.0, 0.09444);

        Self {
            viewport,
            stage,
            scale,
            top_bar,
            signal_chain_strip,
            amp_head_unit,
            baffle_stage,
            faceplate_band,
            pilot_jewel,
            bottom_bar,
        }
    }

    /// Maps an original `amp-head-chassis.png` vertical fraction (`CHASSIS_FACEPLATE_TOP_UV..=1.0`)
    /// into screen-space `y` inside the 3-slice [`Self::faceplate_band`].
    pub fn faceplate_y(&self, orig_chassis_y_frac: f32) -> f32 {
        let orig_span = 1.0 - CHASSIS_FACEPLATE_TOP_UV;
        self.faceplate_band.y
            + ((orig_chassis_y_frac - CHASSIS_FACEPLATE_TOP_UV) / orig_span) * self.faceplate_band.h
    }

    /// Maps an original `amp-head-chassis.png` vertical height fraction into screen-space height
    /// inside the 3-slice [`Self::faceplate_band`].
    pub fn faceplate_h(&self, orig_chassis_h_frac: f32) -> f32 {
        let orig_span = 1.0 - CHASSIS_FACEPLATE_TOP_UV;
        (orig_chassis_h_frac / orig_span) * self.faceplate_band.h
    }

    /// Scales a `cqw`-like font size (`pct_of_stage_width`, e.g. `0.0080` for `0.80cqw`)
    /// while enforcing [`MIN_UI_FONT_PX`] (`11.0` logical px) for functional UI copy.
    pub fn ui_font_px(&self, cqw_fraction: f32) -> f32 {
        (self.stage.w * cqw_fraction).max(MIN_UI_FONT_PX)
    }

    /// Scales a display headline font size (`AIDA DSP`, `AI CRAFTED TONE`, `AIDA-X` wordmark).
    pub fn display_font_px(&self, cqw_fraction: f32) -> f32 {
        (self.stage.w * cqw_fraction).max(MIN_UI_FONT_PX)
    }
}

/// Pure Zone 1 `top_bar` layout geometry including the `DRUMS` Split-Button (`TICKET-031`).
///
/// Computed without `egui` so both `app.rs` and headless `--no-default-features` tests verify
/// non-overlapping hit targets across `960x540`, `1120x630`, and `1280x720`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopBarDrumGeometry {
    pub compact_header: bool,
    pub show_drums_bpm: bool,
    pub model_slot: LogicalRect,
    pub cab_slot: LogicalRect,
    pub preset_manager_rect: LogicalRect,
    pub os_rect: LogicalRect,
    pub reset_rect: LogicalRect,
    pub cpu_bar_rect: LogicalRect,
    pub cpu_label_left: f32,
    pub host_right: f32,
    pub use_full_host_status: bool,
}

/// Computes non-overlapping Zone 1 `top_bar` rects for `AMP`, `CAB`, `FINE-TUNE ⌄`, `CAB IR ⌄`,
/// host audio status readout, `OS 1x`, `CPU` bar, and gear/reset button.
/// (`DRUMS` transport & bay trigger live in the Zone 4 Bottom Bar alongside the Inline Tuner.)
pub fn compute_top_bar_drum_geometry(
    top_bar: LogicalRect,
    cpu_label_w: f32,
    host_status_full_w: f32,
) -> TopBarDrumGeometry {
    let w = top_bar.w;
    let h = top_bar.h;
    let cy = top_bar.y + h * 0.5;
    let compact_header = w < 1080.0;
    let show_drums_bpm = w >= COMPACT_STAGE_WIDTH;
    let pad_x = w * 0.011;

    let slot_h = (h * 0.72).max(24.0);
    let slot_y = cy - slot_h * 0.5;

    // Balanced AMP + CAB + segmented PRESETS (<name>* ⌄ | < | >) cluster in Zone 1 Top Bar.
    let (model_slot, cab_slot) = if compact_header {
        let model_w = w * 0.215;
        let cab_w = w * 0.180;
        let m = LogicalRect::new(top_bar.x + w * 0.140, slot_y, model_w, slot_h);
        let c = LogicalRect::new(m.right() + 34.0, slot_y, cab_w, slot_h);
        (m, c)
    } else {
        let model_w = w * 0.215;
        let cab_w = w * 0.172;
        let cab_gap = if w < 1200.0 { 38.0 } else { 42.0 };
        let m = LogicalRect::new(top_bar.x + w * 0.176, slot_y, model_w, slot_h);
        let c = LogicalRect::new(m.right() + cab_gap, slot_y, cab_w, slot_h);
        (m, c)
    };

    let btn_h = (slot_h * 0.92).max(24.0);
    let btn_y = cy - btn_h * 0.5;

    let preset_w = if compact_header {
        152.0
    } else if w < 1200.0 {
        172.0
    } else {
        (w * 0.148).clamp(174.0, 200.0)
    };
    let btn_gap = if compact_header { 8.0 } else { 10.0 };
    let preset_manager_rect = LogicalRect::new(cab_slot.right() + btn_gap, btn_y, preset_w, btn_h);

    let right_edge = top_bar.right() - if compact_header { 6.0 } else { pad_x };
    let gear_w = (w * 0.020).max(24.0);
    let gear_h = slot_h * 0.84;
    let reset_rect = LogicalRect::new(right_edge - gear_w, cy - gear_h * 0.5, gear_w, gear_h);

    let cpu_bar_w = if compact_header {
        22.0
    } else {
        (w * 0.024).max(26.0)
    };
    let cpu_bar_h = (h * 0.16).max(6.0);
    let cpu_gap = if compact_header { 5.0 } else { w * 0.008 };
    let cpu_bar_rect = LogicalRect::new(
        reset_rect.x - cpu_gap - cpu_bar_w,
        cy - cpu_bar_h * 0.5,
        cpu_bar_w,
        cpu_bar_h,
    );

    let cpu_label_gap = if compact_header { 4.0 } else { 6.0 };
    let cpu_label_left = cpu_bar_rect.x - cpu_label_gap - cpu_label_w;

    // Oversampling (`OS 1x/2x/4x`) pill positioned right between `48k/128` and `CPU`.
    let os_w = if compact_header {
        40.0
    } else if w < 1200.0 {
        42.0
    } else {
        46.0
    };
    let os_h = (slot_h * 0.80).max(22.0);
    let os_gap_right = if compact_header { 6.0 } else { 8.0 };
    let os_rect = LogicalRect::new(
        cpu_label_left - os_gap_right - os_w,
        cy - os_h * 0.5,
        os_w,
        os_h,
    );

    let host_gap = if compact_header { 6.0 } else { 8.0 };
    let host_right = os_rect.x - host_gap;
    let use_full_host_status =
        !compact_header && (host_right - host_status_full_w >= preset_manager_rect.right() + 8.0);

    TopBarDrumGeometry {
        compact_header,
        show_drums_bpm,
        model_slot,
        cab_slot,
        preset_manager_rect,
        os_rect,
        reset_rect,
        cpu_bar_rect,
        cpu_label_left,
        host_right,
        use_full_host_status,
    }
}
