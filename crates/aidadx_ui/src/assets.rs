//! Embedded Comp 3 UI assets: 7 HiDPI 3D hardware plates, canonical brand SVGs,
//! and self-hosted display/UI/monospace fonts (`TICKET-014`).
//!
//! Legacy C++/DPF pedal bitmaps in `graphics/png/*` are intentionally **never**
//! embedded here; they remain on disk solely so the legacy CMake reference build
//! (`build.yml`) continues compiling untouched.
//!
//! ## Embedded Asset Byte Budget
//!
//! | Category | Files | Total Bytes |
//! |---|---|---:|
//! | Comp 3 HiDPI 3D Plates (`docs/ui-preview/plates/*.png`) | 7 | 2,820,966 B (~2.69 MiB) |
//! | Canonical Brand SVGs (`graphics/{background,ax,gear}.svg`) | 3 | 13,932 B (~13.6 KiB) |
//! | Native TrueType Fonts (`graphics/fonts/*.ttf`) | 5 | 265,068 B (~258.9 KiB) |
//! | Web WOFF2 Fonts (`graphics/fonts/*.woff2`, feature `woff2`) | 5 | 117,856 B (~115.1 KiB) |
//! | Core Default Model + IR (`aidadx_core::pipeline`) | 2 | 186,982 B (~182.6 KiB) |

use std::fmt;
use std::io::Cursor;

use aidadx_core::pipeline::{DEFAULT_CABINET_WAV, DEFAULT_MODEL_JSON};

/// Identifier for each of the 7 provenance-embedded Comp 3 HiDPI hardware plates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PlateAssetId {
    /// Black-tolex amp-head cabinet, stitched leather handle, corner protectors,
    /// 5-section brushed warm-bronze faceplate, and lower-right gunmetal badge (`1920x861`).
    AmpHeadChassis = 0,
    /// Recessed vivid acid-lime low-poly triangle-mosaic upper baffle with centered `AX` (`1920x462`).
    LimeTriangleBaffle = 1,
    /// Active emerald faceted crystal pilot lamp inside knurled chrome bezel (`224x224`).
    PilotJewelLamp = 2,
    /// Unlit smoked forest-emerald faceted crystal pilot lamp for `GLOBALBYPASS` (`224x224`).
    PilotJewelOff = 3,
    /// Delit two-tier cream-ivory Bakelite rotary knob (`256x256` RGBA) rotated beneath
    /// a stationary world-space lighting overlay.
    KnobCream = 4,
    /// 6-sided CNC brushed-steel hex-nut chrome bat toggle switch in UP position (`224x224` RGBA).
    BatSwitchUp = 5,
    /// 6-sided CNC brushed-steel hex-nut chrome bat toggle switch in DOWN position (`224x224` RGBA).
    BatSwitchDown = 6,
}

impl PlateAssetId {
    /// All 7 Comp 3 hardware plate IDs in canonical registration order.
    pub const ALL: [Self; 7] = [
        Self::AmpHeadChassis,
        Self::LimeTriangleBaffle,
        Self::PilotJewelLamp,
        Self::PilotJewelOff,
        Self::KnobCream,
        Self::BatSwitchUp,
        Self::BatSwitchDown,
    ];

    /// Converts a `u8` index (`0..7`) into a [`PlateAssetId`].
    pub const fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(Self::AmpHeadChassis),
            1 => Some(Self::LimeTriangleBaffle),
            2 => Some(Self::PilotJewelLamp),
            3 => Some(Self::PilotJewelOff),
            4 => Some(Self::KnobCream),
            5 => Some(Self::BatSwitchUp),
            6 => Some(Self::BatSwitchDown),
            _ => None,
        }
    }

    /// Returns the static [`PlateDescriptor`] for this plate.
    pub const fn descriptor(self) -> &'static PlateDescriptor {
        &PLATES[self as usize]
    }
}

/// Static metadata and embedded PNG bytes for a Comp 3 hardware plate.
#[derive(Debug, Clone, Copy)]
pub struct PlateDescriptor {
    /// Typed identifier.
    pub id: PlateAssetId,
    /// Asset catalog stem (used for `wgpu` texture debug labels and SwiftUI `.imageset` names).
    pub name: &'static str,
    /// Repository-relative source path.
    pub relative_path: &'static str,
    /// Expected pixel width.
    pub width: u32,
    /// Expected pixel height.
    pub height: u32,
    /// Whether the source PNG carries meaningful non-opaque alpha cutout pixels.
    pub has_alpha_cutout: bool,
    /// Raw embedded PNG file bytes.
    pub png_bytes: &'static [u8],
}

/// All 7 embedded Comp 3 HiDPI hardware plates.
pub static PLATES: [PlateDescriptor; 7] = [
    PlateDescriptor {
        id: PlateAssetId::AmpHeadChassis,
        name: "amp-head-chassis",
        relative_path: "docs/ui-preview/plates/amp-head-chassis.png",
        width: 3840,
        height: 1804,
        has_alpha_cutout: true,
        png_bytes: include_bytes!("../../../docs/ui-preview/plates/amp-head-chassis.png"),
    },
    PlateDescriptor {
        id: PlateAssetId::LimeTriangleBaffle,
        name: "lime-triangle-baffle",
        relative_path: "docs/ui-preview/plates/lime-triangle-baffle.png",
        width: 1920,
        height: 462,
        has_alpha_cutout: false,
        png_bytes: include_bytes!("../../../docs/ui-preview/plates/lime-triangle-baffle.png"),
    },
    PlateDescriptor {
        id: PlateAssetId::PilotJewelLamp,
        name: "pilot-jewel-lamp",
        relative_path: "docs/ui-preview/plates/pilot-jewel-lamp.png",
        width: 224,
        height: 224,
        has_alpha_cutout: false,
        png_bytes: include_bytes!("../../../docs/ui-preview/plates/pilot-jewel-lamp.png"),
    },
    PlateDescriptor {
        id: PlateAssetId::PilotJewelOff,
        name: "pilot-jewel-off",
        relative_path: "docs/ui-preview/plates/pilot-jewel-off.png",
        width: 224,
        height: 224,
        has_alpha_cutout: false,
        png_bytes: include_bytes!("../../../docs/ui-preview/plates/pilot-jewel-off.png"),
    },
    PlateDescriptor {
        id: PlateAssetId::KnobCream,
        name: "knob-cream",
        relative_path: "docs/ui-preview/plates/knob-cream.png",
        width: 256,
        height: 256,
        has_alpha_cutout: true,
        png_bytes: include_bytes!("../../../docs/ui-preview/plates/knob-cream.png"),
    },
    PlateDescriptor {
        id: PlateAssetId::BatSwitchUp,
        name: "bat-switch-up",
        relative_path: "docs/ui-preview/plates/bat-switch-up.png",
        width: 224,
        height: 224,
        has_alpha_cutout: true,
        png_bytes: include_bytes!("../../../docs/ui-preview/plates/bat-switch-up.png"),
    },
    PlateDescriptor {
        id: PlateAssetId::BatSwitchDown,
        name: "bat-switch-down",
        relative_path: "docs/ui-preview/plates/bat-switch-down.png",
        width: 224,
        height: 224,
        has_alpha_cutout: true,
        png_bytes: include_bytes!("../../../docs/ui-preview/plates/bat-switch-down.png"),
    },
];

/// Static metadata and embedded PNG bytes for a pre-rendered world-space-lit rotary filmstrip.
#[derive(Debug, Clone, Copy)]
pub struct FilmstripDescriptor {
    /// Asset catalog stem (used for `wgpu` texture debug labels).
    pub name: &'static str,
    /// Repository-relative source path.
    pub relative_path: &'static str,
    /// Full sprite-sheet pixel width.
    pub sheet_width: u32,
    /// Full sprite-sheet pixel height.
    pub sheet_height: u32,
    /// Grid columns in the sprite-sheet.
    pub cols: u32,
    /// Grid rows in the sprite-sheet.
    pub rows: u32,
    /// Total discrete rotation frames (`cols * rows`), spanning `-135°..+135°`.
    pub frame_count: u32,
    /// Width and height of each square frame in pixels.
    pub frame_size: u32,
    /// Raw embedded PNG file bytes.
    pub png_bytes: &'static [u8],
}

impl FilmstripDescriptor {
    /// Maps a normalized parameter value (`0.0..=1.0`) to `(frame_index, [u0, v0, u1, v1])`.
    ///
    /// Applies a half-texel UV inset so bilinear and trilinear mipmap sampling never bleeds
    /// across neighboring cells in the sprite-sheet grid.
    pub fn frame_uv(&self, normalized: f32) -> (u32, [f32; 4]) {
        let clamped = normalized.clamp(0.0, 1.0);
        let max_idx = self.frame_count.saturating_sub(1);
        let idx = (clamped * max_idx as f32).round() as u32;
        let idx = idx.min(max_idx);
        let col = idx % self.cols;
        let row = idx / self.cols;

        let du = 1.0 / (self.cols as f32);
        let dv = 1.0 / (self.rows as f32);
        let pad_u = 0.5 / (self.sheet_width as f32);
        let pad_v = 0.5 / (self.sheet_height as f32);

        let u0 = col as f32 * du + pad_u;
        let v0 = row as f32 * dv + pad_v;
        let u1 = (col + 1) as f32 * du - pad_u;
        let v1 = (row + 1) as f32 * dv - pad_v;
        (idx, [u0, v0, u1, v1])
    }
}

/// 81-frame (9×9 grid, native 256×256 px/frame -> 2304×2304 RGBA) zero-averaging harmonic-delit
/// cream-ivory Bakelite rotary knob sprite sheet (`-135°..+135°`, `3.375°`/step) with stationary
/// world-space studio lighting and directional cast shadow.
pub static KNOB_CREAM_FILMSTRIP: FilmstripDescriptor = FilmstripDescriptor {
    name: "knob-cream-strip",
    relative_path: "docs/ui-preview/plates/knob-cream-strip.png",
    sheet_width: 2304,
    sheet_height: 2304,
    cols: 9,
    rows: 9,
    frame_count: 81,
    frame_size: 256,
    png_bytes: include_bytes!("../../../docs/ui-preview/plates/knob-cream-strip.png"),
};

/// Embroidered matte-black woven twill baffle patch (`768x600` RGBA) with merrowed stitched border,
/// acid-lime embroidered `AX`, cream `AIDA DSP`, and antique-brass `AI CRAFTED TONE`.
pub static AX_BAFFLE_PATCH: (&str, u32, u32, &[u8]) = (
    "ax-baffle-patch",
    768,
    600,
    include_bytes!("../../../docs/ui-preview/plates/ax-baffle-patch.png"),
);

/// Identifier for canonical vector brand SVG assets in `graphics/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SvgAssetId {
    /// Original AIDA-X vivid acid-lime low-poly triangle-mosaic pattern (`graphics/background.svg`).
    BackgroundTriangleMosaic = 0,
    /// Centered `AX` geometric brand emblem (`graphics/ax.svg`).
    AxEmblem = 1,
    /// Utility gear vector icon (`graphics/gear.svg`).
    GearIcon = 2,
}

impl SvgAssetId {
    /// All canonical SVG vector asset IDs.
    pub const ALL: [Self; 3] = [
        Self::BackgroundTriangleMosaic,
        Self::AxEmblem,
        Self::GearIcon,
    ];

    /// Returns the static [`SvgDescriptor`] for this SVG asset.
    pub const fn descriptor(self) -> &'static SvgDescriptor {
        &SVGS[self as usize]
    }
}

/// Static metadata and UTF-8 source for an embedded SVG vector asset.
#[derive(Debug, Clone, Copy)]
pub struct SvgDescriptor {
    /// Typed identifier.
    pub id: SvgAssetId,
    /// Short logical asset name.
    pub name: &'static str,
    /// Repository-relative source path.
    pub relative_path: &'static str,
    /// Raw UTF-8 SVG XML string.
    pub svg_str: &'static str,
}

/// Canonical embedded SVG vector assets.
pub static SVGS: [SvgDescriptor; 3] = [
    SvgDescriptor {
        id: SvgAssetId::BackgroundTriangleMosaic,
        name: "background",
        relative_path: "graphics/background.svg",
        svg_str: include_str!("../../../graphics/background.svg"),
    },
    SvgDescriptor {
        id: SvgAssetId::AxEmblem,
        name: "ax",
        relative_path: "graphics/ax.svg",
        svg_str: include_str!("../../../graphics/ax.svg"),
    },
    SvgDescriptor {
        id: SvgAssetId::GearIcon,
        name: "gear",
        relative_path: "graphics/gear.svg",
        svg_str: include_str!("../../../graphics/gear.svg"),
    },
];

/// Identifier for self-hosted AIDA-X typography faces (`DESIGN.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FontAssetId {
    /// Display brand wordmark face (`Lexend`, variable weight `600..800`).
    LexendDisplay = 0,
    /// Primary faceplate silkscreen & studio chrome face (`Public Sans`, variable weight `500..700`).
    PublicSansUi = 1,
    /// Condensed trim header face (`Barlow Condensed`, weight `700`).
    BarlowCondensedBold = 2,
    /// Condensed heavy emphasis face (`Barlow Condensed`, weight `800`).
    BarlowCondensedExtraBold = 3,
    /// Tabular telemetry & filename monospace face (`JetBrains Mono`, weight `500`).
    JetBrainsMonoMedium = 4,
}

impl FontAssetId {
    /// All 5 embedded self-hosted font faces.
    pub const ALL: [Self; 5] = [
        Self::LexendDisplay,
        Self::PublicSansUi,
        Self::BarlowCondensedBold,
        Self::BarlowCondensedExtraBold,
        Self::JetBrainsMonoMedium,
    ];

    /// Converts a `u8` index (`0..5`) into a [`FontAssetId`].
    pub const fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(Self::LexendDisplay),
            1 => Some(Self::PublicSansUi),
            2 => Some(Self::BarlowCondensedBold),
            3 => Some(Self::BarlowCondensedExtraBold),
            4 => Some(Self::JetBrainsMonoMedium),
            _ => None,
        }
    }

    /// Returns the static [`FontDescriptor`] for this font face.
    pub const fn descriptor(self) -> &'static FontDescriptor {
        &FONTS[self as usize]
    }
}

/// Static metadata and embedded TrueType (`.ttf`) + optional Web (`.woff2`) font bytes.
#[derive(Debug, Clone, Copy)]
pub struct FontDescriptor {
    /// Typed identifier.
    pub id: FontAssetId,
    /// Logical family name matching `DESIGN.md`.
    pub family_name: &'static str,
    /// Canonical file stem (without extension).
    pub file_stem: &'static str,
    /// Nominal CSS/OpenType weight (`500`, `700`, `800`).
    pub nominal_weight: u16,
    /// True for tabular telemetry monospace faces (`JetBrains Mono`).
    pub is_monospace: bool,
    /// Repository-relative path to the TrueType `.ttf` font (used by `egui` and iOS CoreText).
    pub ttf_relative_path: &'static str,
    /// Raw TrueType `.ttf` bytes ready for `egui::FontData::from_static` and iOS CoreText.
    pub ttf_bytes: &'static [u8],
    /// Repository-relative path to the `.woff2` web subset.
    pub woff2_relative_path: &'static str,
    /// Optional embedded `.woff2` bytes (present when feature `woff2` is enabled).
    pub woff2_bytes: Option<&'static [u8]>,
}

#[cfg(feature = "woff2")]
const WOFF2_LEXEND: Option<&[u8]> =
    Some(include_bytes!("../../../graphics/fonts/lexend-latin.woff2"));
#[cfg(not(feature = "woff2"))]
const WOFF2_LEXEND: Option<&[u8]> = None;

#[cfg(feature = "woff2")]
const WOFF2_PUBLIC_SANS: Option<&[u8]> = Some(include_bytes!(
    "../../../graphics/fonts/public-sans-latin.woff2"
));
#[cfg(not(feature = "woff2"))]
const WOFF2_PUBLIC_SANS: Option<&[u8]> = None;

#[cfg(feature = "woff2")]
const WOFF2_BARLOW_700: Option<&[u8]> = Some(include_bytes!(
    "../../../graphics/fonts/barlow-condensed-700-latin.woff2"
));
#[cfg(not(feature = "woff2"))]
const WOFF2_BARLOW_700: Option<&[u8]> = None;

#[cfg(feature = "woff2")]
const WOFF2_BARLOW_800: Option<&[u8]> = Some(include_bytes!(
    "../../../graphics/fonts/barlow-condensed-800-latin.woff2"
));
#[cfg(not(feature = "woff2"))]
const WOFF2_BARLOW_800: Option<&[u8]> = None;

#[cfg(feature = "woff2")]
const WOFF2_JETBRAINS_MONO: Option<&[u8]> = Some(include_bytes!(
    "../../../graphics/fonts/jetbrains-mono-500-latin.woff2"
));
#[cfg(not(feature = "woff2"))]
const WOFF2_JETBRAINS_MONO: Option<&[u8]> = None;

/// All 5 embedded self-hosted faceplate font faces.
pub static FONTS: [FontDescriptor; 5] = [
    FontDescriptor {
        id: FontAssetId::LexendDisplay,
        family_name: "Lexend",
        file_stem: "lexend-latin",
        nominal_weight: 700,
        is_monospace: false,
        ttf_relative_path: "graphics/fonts/lexend-latin.ttf",
        ttf_bytes: include_bytes!("../../../graphics/fonts/lexend-latin.ttf"),
        woff2_relative_path: "graphics/fonts/lexend-latin.woff2",
        woff2_bytes: WOFF2_LEXEND,
    },
    FontDescriptor {
        id: FontAssetId::PublicSansUi,
        family_name: "Public Sans",
        file_stem: "public-sans-latin",
        nominal_weight: 600,
        is_monospace: false,
        ttf_relative_path: "graphics/fonts/public-sans-latin.ttf",
        ttf_bytes: include_bytes!("../../../graphics/fonts/public-sans-latin.ttf"),
        woff2_relative_path: "graphics/fonts/public-sans-latin.woff2",
        woff2_bytes: WOFF2_PUBLIC_SANS,
    },
    FontDescriptor {
        id: FontAssetId::BarlowCondensedBold,
        family_name: "Barlow Condensed",
        file_stem: "barlow-condensed-700-latin",
        nominal_weight: 700,
        is_monospace: false,
        ttf_relative_path: "graphics/fonts/barlow-condensed-700-latin.ttf",
        ttf_bytes: include_bytes!("../../../graphics/fonts/barlow-condensed-700-latin.ttf"),
        woff2_relative_path: "graphics/fonts/barlow-condensed-700-latin.woff2",
        woff2_bytes: WOFF2_BARLOW_700,
    },
    FontDescriptor {
        id: FontAssetId::BarlowCondensedExtraBold,
        family_name: "Barlow Condensed",
        file_stem: "barlow-condensed-800-latin",
        nominal_weight: 800,
        is_monospace: false,
        ttf_relative_path: "graphics/fonts/barlow-condensed-800-latin.ttf",
        ttf_bytes: include_bytes!("../../../graphics/fonts/barlow-condensed-800-latin.ttf"),
        woff2_relative_path: "graphics/fonts/barlow-condensed-800-latin.woff2",
        woff2_bytes: WOFF2_BARLOW_800,
    },
    FontDescriptor {
        id: FontAssetId::JetBrainsMonoMedium,
        family_name: "JetBrains Mono",
        file_stem: "jetbrains-mono-500-latin",
        nominal_weight: 500,
        is_monospace: true,
        ttf_relative_path: "graphics/fonts/jetbrains-mono-500-latin.ttf",
        ttf_bytes: include_bytes!("../../../graphics/fonts/jetbrains-mono-500-latin.ttf"),
        woff2_relative_path: "graphics/fonts/jetbrains-mono-500-latin.woff2",
        woff2_bytes: WOFF2_JETBRAINS_MONO,
    },
];

/// Decoded straight-alpha RGBA8 image buffer (`width * height * 4` bytes) ready for
/// `egui::ColorImage` or `wgpu` mipmapped texture upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRgbaImage {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Tightly packed row-major `[R, G, B, A]` pixels (`len == width * height * 4`).
    pub pixels: Vec<u8>,
}

impl DecodedRgbaImage {
    /// Returns the `[R, G, B, A]` pixel at `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        assert!(x < self.width && y < self.height);
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        [
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        ]
    }

    /// Generates a full `1x -> 1/2x -> ... -> 1x1` RGBA8 mipmap chain using
    /// premultiplied-alpha box filtering so alpha cutouts (`knob-cream`, `bat-switch-*`)
    /// never exhibit dark fringe halos when downsampled on the GPU (`wgpu` in `TICKET-006`).
    pub fn generate_mipmaps(&self) -> Vec<DecodedRgbaImage> {
        let mut chain = Vec::new();
        chain.push(self.clone());
        while let Some(prev) = chain.last() {
            if prev.width <= 1 && prev.height <= 1 {
                break;
            }
            let next_w = (prev.width / 2).max(1);
            let next_h = (prev.height / 2).max(1);
            let mut next_px = vec![0u8; (next_w as usize) * (next_h as usize) * 4];

            for ny in 0..next_h {
                for nx in 0..next_w {
                    let mut sum_pr = 0.0f32;
                    let mut sum_pg = 0.0f32;
                    let mut sum_pb = 0.0f32;
                    let mut sum_a = 0.0f32;
                    let mut count = 0.0f32;

                    for dy in 0..2u32 {
                        for dx in 0..2u32 {
                            let sx = (nx * 2 + dx).min(prev.width - 1);
                            let sy = (ny * 2 + dy).min(prev.height - 1);
                            let [r, g, b, a] = prev.pixel(sx, sy);
                            let af = (a as f32) / 255.0;
                            sum_pr += (r as f32) * af;
                            sum_pg += (g as f32) * af;
                            sum_pb += (b as f32) * af;
                            sum_a += af;
                            count += 1.0;
                        }
                    }

                    let out_a = sum_a / count;
                    let (out_r, out_g, out_b) = if sum_a > 1e-5 {
                        (sum_pr / sum_a, sum_pg / sum_a, sum_pb / sum_a)
                    } else {
                        (0.0, 0.0, 0.0)
                    };

                    let dst = ((ny as usize) * (next_w as usize) + (nx as usize)) * 4;
                    next_px[dst] = out_r.round().clamp(0.0, 255.0) as u8;
                    next_px[dst + 1] = out_g.round().clamp(0.0, 255.0) as u8;
                    next_px[dst + 2] = out_b.round().clamp(0.0, 255.0) as u8;
                    next_px[dst + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }

            chain.push(DecodedRgbaImage {
                width: next_w,
                height: next_h,
                pixels: next_px,
            });
        }
        chain
    }
}

/// Validated metrics extracted from an embedded TrueType `.ttf` font face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedFontMetrics {
    /// Total number of glyphs in the font face.
    pub glyph_count: u16,
    /// OpenType units per em.
    pub units_per_em: u16,
    /// Typographic ascender.
    pub ascender: i16,
    /// Typographic descender.
    pub descender: i16,
    /// True if all required AIDA-X uppercase labels, digits, signs, and telemetry characters map to non-zero glyph IDs.
    pub has_required_ui_glyphs: bool,
}

/// Byte-size summary across all embedded UI and core default assets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetBundleStats {
    /// Total bytes across the 7 Comp 3 HiDPI PNG plates (`docs/ui-preview/plates/*.png`).
    pub plates_bytes: usize,
    /// Total bytes across the 3 canonical SVG vectors (`graphics/{background,ax,gear}.svg`).
    pub svgs_bytes: usize,
    /// Total bytes across the 5 TrueType `.ttf` fonts (`graphics/fonts/*.ttf`).
    pub fonts_ttf_bytes: usize,
    /// Total bytes across optional `.woff2` web fonts (`0` when `woff2` feature is disabled).
    pub fonts_woff2_bytes: usize,
    /// Embedded default neural model JSON size (`aidadx_core::pipeline::DEFAULT_MODEL_JSON`).
    pub core_default_model_bytes: usize,
    /// Embedded default cabinet IR WAV size (`aidadx_core::pipeline::DEFAULT_CABINET_WAV`).
    pub core_default_cabinet_bytes: usize,
}

impl AssetBundleStats {
    /// Total UI bytes embedded by `aidadx_ui` (plates + SVGs + TTF + active WOFF2 slices).
    pub const fn total_ui_bytes(&self) -> usize {
        self.plates_bytes + self.svgs_bytes + self.fonts_ttf_bytes + self.fonts_woff2_bytes
    }

    /// Total bytes across both `aidadx_ui` assets and `aidadx_core` default model/IR.
    pub const fn total_combined_bytes(&self) -> usize {
        self.total_ui_bytes() + self.core_default_model_bytes + self.core_default_cabinet_bytes
    }
}

/// Errors returned while decoding or validating embedded UI assets.
#[derive(Debug)]
pub enum AssetError {
    /// PNG decode failure or dimension mismatch.
    Png { asset: &'static str, detail: String },
    /// SVG XML/tree parse failure.
    Svg { asset: &'static str, detail: String },
    /// TrueType font parse failure or missing required glyph coverage.
    Font { asset: &'static str, detail: String },
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Png { asset, detail } => write!(f, "PNG asset '{asset}' failed: {detail}"),
            Self::Svg { asset, detail } => write!(f, "SVG asset '{asset}' failed: {detail}"),
            Self::Font { asset, detail } => write!(f, "Font asset '{asset}' failed: {detail}"),
        }
    }
}

impl std::error::Error for AssetError {}

/// Computes exact embedded byte totals for the current feature configuration.
pub fn bundle_stats() -> AssetBundleStats {
    let plates_bytes = PLATES.iter().map(|p| p.png_bytes.len()).sum();
    let svgs_bytes = SVGS.iter().map(|s| s.svg_str.len()).sum();
    let fonts_ttf_bytes = FONTS.iter().map(|f| f.ttf_bytes.len()).sum();
    let fonts_woff2_bytes = FONTS
        .iter()
        .filter_map(|f| f.woff2_bytes.map(|b| b.len()))
        .sum();

    AssetBundleStats {
        plates_bytes,
        svgs_bytes,
        fonts_ttf_bytes,
        fonts_woff2_bytes,
        core_default_model_bytes: DEFAULT_MODEL_JSON.len(),
        core_default_cabinet_bytes: DEFAULT_CABINET_WAV.len(),
    }
}

/// Decodes an embedded Comp 3 PNG plate into straight-alpha RGBA8 pixels.
pub fn decode_plate(id: PlateAssetId) -> Result<DecodedRgbaImage, AssetError> {
    let desc = id.descriptor();
    decode_png_bytes(desc.name, desc.png_bytes, desc.width, desc.height)
}

/// Decodes the embedded 81-frame 3D-lit cream Bakelite knob filmstrip into straight-alpha RGBA8 pixels.
pub fn decode_knob_cream_filmstrip() -> Result<DecodedRgbaImage, AssetError> {
    decode_png_bytes(
        KNOB_CREAM_FILMSTRIP.name,
        KNOB_CREAM_FILMSTRIP.png_bytes,
        KNOB_CREAM_FILMSTRIP.sheet_width,
        KNOB_CREAM_FILMSTRIP.sheet_height,
    )
}

/// Decodes the embedded embroidered `AX` baffle cloth patch (`768x600`) into straight-alpha RGBA8 pixels.
pub fn decode_ax_baffle_patch() -> Result<DecodedRgbaImage, AssetError> {
    let (name, w, h, bytes) = AX_BAFFLE_PATCH;
    decode_png_bytes(name, bytes, w, h)
}

fn decode_png_bytes(
    name: &'static str,
    png_bytes: &[u8],
    expected_width: u32,
    expected_height: u32,
) -> Result<DecodedRgbaImage, AssetError> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| AssetError::Png {
        asset: name,
        detail: e.to_string(),
    })?;

    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| AssetError::Png {
        asset: name,
        detail: e.to_string(),
    })?;
    let frame = &buf[..info.buffer_size()];

    if info.width != expected_width || info.height != expected_height {
        return Err(AssetError::Png {
            asset: name,
            detail: format!(
                "expected {}x{}, decoded {}x{}",
                expected_width, expected_height, info.width, info.height
            ),
        });
    }

    let pixel_count = (info.width as usize) * (info.height as usize);
    let pixels = match info.color_type {
        png::ColorType::Rgba => frame.to_vec(),
        png::ColorType::Rgb => {
            let mut rgba = Vec::with_capacity(pixel_count * 4);
            for chunk in frame.chunks_exact(3) {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            rgba
        }
        png::ColorType::GrayscaleAlpha => {
            let mut rgba = Vec::with_capacity(pixel_count * 4);
            for chunk in frame.chunks_exact(2) {
                rgba.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            rgba
        }
        png::ColorType::Grayscale => {
            let mut rgba = Vec::with_capacity(pixel_count * 4);
            for &lum in frame {
                rgba.extend_from_slice(&[lum, lum, lum, 255]);
            }
            rgba
        }
        other => {
            return Err(AssetError::Png {
                asset: name,
                detail: format!("unsupported PNG color type {other:?}"),
            });
        }
    };

    if pixels.len() != pixel_count * 4 {
        return Err(AssetError::Png {
            asset: name,
            detail: format!(
                "unexpected RGBA buffer size {} (expected {})",
                pixels.len(),
                pixel_count * 4
            ),
        });
    }

    Ok(DecodedRgbaImage {
        width: info.width,
        height: info.height,
        pixels,
    })
}

/// Parses an embedded canonical SVG vector asset into a [`usvg::Tree`].
pub fn parse_svg(id: SvgAssetId) -> Result<usvg::Tree, AssetError> {
    let desc = id.descriptor();
    // `graphics/background.svg` specifies `width="100%"` without a fixed root height,
    // resolving cleanly against `default_size` (matching the 1920x462 Comp 3 baffle aspect).
    let opts = usvg::Options {
        default_size: usvg::Size::from_wh(1920.0, 462.0).expect("valid non-zero default size"),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(desc.svg_str, &opts).map_err(|e| AssetError::Svg {
        asset: desc.name,
        detail: e.to_string(),
    })?;
    if !tree.root().has_children() {
        return Err(AssetError::Svg {
            asset: desc.name,
            detail: "parsed SVG tree contains zero drawable child nodes".to_owned(),
        });
    }
    Ok(tree)
}

/// Parses and validates an embedded TrueType (`.ttf`) font face and checks AIDA-X UI glyph coverage.
pub fn inspect_font_ttf(id: FontAssetId) -> Result<DecodedFontMetrics, AssetError> {
    const REQUIRED_CHARS: &str =
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+-./:%&_";

    let desc = id.descriptor();
    let face = ttf_parser::Face::parse(desc.ttf_bytes, 0).map_err(|e| AssetError::Font {
        asset: desc.file_stem,
        detail: e.to_string(),
    })?;

    let glyph_count = face.number_of_glyphs();
    if glyph_count == 0 {
        return Err(AssetError::Font {
            asset: desc.file_stem,
            detail: "font face reports 0 glyphs".to_owned(),
        });
    }

    let has_required_ui_glyphs = REQUIRED_CHARS
        .chars()
        .all(|ch| face.glyph_index(ch).map(|gid| gid.0 != 0).unwrap_or(false));

    if !has_required_ui_glyphs {
        return Err(AssetError::Font {
            asset: desc.file_stem,
            detail: "missing one or more required ASCII/telemetry glyphs".to_owned(),
        });
    }

    Ok(DecodedFontMetrics {
        glyph_count,
        units_per_em: face.units_per_em(),
        ascender: face.ascender(),
        descender: face.descender(),
        has_required_ui_glyphs,
    })
}

/// Startup self-test that decodes all 7 HiDPI PNG hardware plates, parses all 3 canonical SVGs,
/// and validates all 5 TrueType font faces.
pub fn verify_all_embedded_assets() -> Result<AssetBundleStats, AssetError> {
    for id in PlateAssetId::ALL {
        let img = decode_plate(id)?;
        let desc = id.descriptor();
        if desc.has_alpha_cutout && img.pixel(0, 0)[3] != 0 {
            return Err(AssetError::Png {
                asset: desc.name,
                detail: format!(
                    "expected transparent corner cutout at (0,0), got alpha={}",
                    img.pixel(0, 0)[3]
                ),
            });
        }
    }

    for id in SvgAssetId::ALL {
        let _tree = parse_svg(id)?;
    }

    for id in FontAssetId::ALL {
        let _metrics = inspect_font_ttf(id)?;
        if let Some(woff2) = id.descriptor().woff2_bytes {
            if woff2.len() < 4 || &woff2[..4] != b"wOF2" {
                return Err(AssetError::Font {
                    asset: id.descriptor().file_stem,
                    detail: "invalid WOFF2 magic header".to_owned(),
                });
            }
        }
    }

    Ok(bundle_stats())
}
