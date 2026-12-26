//! Spatial Impulse Response (IR) Grid Loader and Trilinear Interpolator,
//! ported from upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (`src/SpatialIRGrid.hpp`,
//! commits `f6f852c` and `f4861d5`).
//!
//! Reference (swept-sine IR measurement technique):
//!   Angelo Farina, *"Simultaneous Measurement of Impulse Response and Distortion
//!   with a Swept-Sine Technique"*, AES 108th Convention, Paris, Feb. 2000, Preprint 5093.
//!
//! Filename convention:
//!   `<CabinetPrefix>_<MicName>_<XX>_<ZZ>_<Angle>.<wav|flac>`
//!   - `XX`:    2-digit lateral cone position (`00` = cap/center .. `14` = outer edge)
//!   - `ZZ`:    2-digit mic distance from grille (`00` = close .. `04` = far)
//!   - `Angle`: mic angle in degrees (e.g. `90.0`, `45.0`)
//!
//! Grids are expected to be pre-time-aligned across all coordinates so direct
//! time-domain trilinear interpolation introduces no phase-shift comb filtering.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::ir::decode::decode_ir_bytes;

/// Soft memory cap for loaded grid cells (`64 MiB` of mono `f32` samples).
pub const MAX_SPATIAL_GRID_BYTES: usize = 64 * 1024 * 1024;

/// Axis mask bit for varying distance coordinates (`upstream getAxisMask()` bit 0).
pub const SPATIAL_AXIS_DISTANCE: u8 = 1 << 0;
/// Axis mask bit for varying lateral position coordinates (`upstream getAxisMask()` bit 1).
pub const SPATIAL_AXIS_POSITION: u8 = 1 << 1;
/// Axis mask bit for varying microphone angle coordinates (`upstream getAxisMask()` bit 2).
pub const SPATIAL_AXIS_ANGLE: u8 = 1 << 2;

/// Upstream `kIRMicTypes` enumeration values (`0..=4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum IrMicType {
    #[default]
    None = 0,
    Sm57 = 1,
    R121 = 2,
    Akg414 = 3,
    Other = 4,
}

impl IrMicType {
    /// All microphone type variants in canonical enum order (`0..=4`).
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Sm57,
        Self::R121,
        Self::Akg414,
        Self::Other,
    ];

    /// Display labels matching upstream `kIRMicTypes` (`0..=4`).
    pub const LABELS: [&'static str; 5] = ["None", "SM57", "R121", "AKG414", "Other"];

    /// Converts a raw `u32` parameter/atomic value into [`IrMicType`], mapping unknown values
    /// to [`Self::None`].
    #[inline]
    pub const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Sm57,
            2 => Self::R121,
            3 => Self::Akg414,
            4 => Self::Other,
            _ => Self::None,
        }
    }

    /// Mirrors upstream `micNameToEnum()`.
    pub fn from_mic_name(name: &str) -> Self {
        if name.is_empty() {
            Self::None
        } else if name.contains("57") {
            Self::Sm57
        } else if name.contains("121") {
            Self::R121
        } else if name.contains("414") {
            Self::Akg414
        } else {
            Self::Other
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Sm57 => "SM57",
            Self::R121 => "R121",
            Self::Akg414 => "AKG414",
            Self::Other => "Other",
        }
    }
}

/// Parsed filename metadata for a single spatial IR capture cell.
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialIrCoords {
    pub cab_prefix: String,
    pub mic_name: String,
    pub pos_x: i32,
    pub dist_z: i32,
    pub angle_deg: f32,
}

impl SpatialIrCoords {
    /// Quantized angle key matching upstream `lround(angle * 10.0)`.
    #[inline]
    pub fn angle_key(&self) -> i32 {
        (self.angle_deg * 10.0).round() as i32
    }
}

/// Loaded multi-position IR grid for a single microphone.
#[derive(Debug, Clone, Default)]
pub struct SpatialIrGrid {
    active: bool,
    sample_rate: u32,
    num_frames: usize,
    mic_name: String,
    positions: Vec<i32>,
    distances: Vec<i32>,
    angles: Vec<i32>,
    cells: BTreeMap<(i32, i32, i32), Vec<f32>>,
}

impl SpatialIrGrid {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_loaded(&self) -> bool {
        self.active
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn num_frames(&self) -> usize {
        self.num_frames
    }

    pub fn mic_name(&self) -> &str {
        &self.mic_name
    }

    pub fn mic_type(&self) -> IrMicType {
        IrMicType::from_mic_name(&self.mic_name)
    }

    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// Bitmask of axes that have more than one value in the loaded set:
    /// bit 0 distance (`SPATIAL_AXIS_DISTANCE`), bit 1 position (`SPATIAL_AXIS_POSITION`),
    /// bit 2 angle (`SPATIAL_AXIS_ANGLE`).
    pub fn axis_mask(&self) -> u8 {
        let mut mask = 0u8;
        if self.distances.len() > 1 {
            mask |= SPATIAL_AXIS_DISTANCE;
        }
        if self.positions.len() > 1 {
            mask |= SPATIAL_AXIS_POSITION;
        }
        if self.angles.len() > 1 {
            mask |= SPATIAL_AXIS_ANGLE;
        }
        mask
    }

    pub fn clear(&mut self) {
        self.active = false;
        self.sample_rate = 0;
        self.num_frames = 0;
        self.mic_name.clear();
        self.positions.clear();
        self.distances.clear();
        self.angles.clear();
        self.cells.clear();
    }

    /// Parses `<CabinetPrefix>_<MicName>_<XX>_<ZZ>_<Angle>.<wav|flac>`.
    pub fn parse_filename(basename: &str) -> Option<SpatialIrCoords> {
        let dot = basename.rfind('.')?;
        let ext = &basename[dot..];
        if !ext.eq_ignore_ascii_case(".wav") && !ext.eq_ignore_ascii_case(".flac") {
            return None;
        }
        let stem = &basename[..dot];
        let u_angle = stem.rfind('_')?;
        if u_angle == 0 {
            return None;
        }
        let u_dist = stem[..u_angle].rfind('_')?;
        if u_dist == 0 {
            return None;
        }
        let u_pos = stem[..u_dist].rfind('_')?;
        if u_pos == 0 {
            return None;
        }
        let u_mic = stem[..u_pos].rfind('_')?;
        if u_mic == 0 {
            return None;
        }

        let pos_str = &stem[u_pos + 1..u_dist];
        let dist_str = &stem[u_dist + 1..u_angle];
        let ang_str = &stem[u_angle + 1..];

        if pos_str.len() != 2 || dist_str.len() != 2 || ang_str.is_empty() {
            return None;
        }
        if !pos_str.bytes().all(|b| b.is_ascii_digit())
            || !dist_str.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }

        let angle_deg = ang_str.parse::<f32>().ok().filter(|v| v.is_finite())?;
        let pos_x = pos_str.parse::<i32>().ok()?;
        let dist_z = dist_str.parse::<i32>().ok()?;

        Some(SpatialIrCoords {
            cab_prefix: stem[..u_mic].to_owned(),
            mic_name: stem[u_mic + 1..u_pos].to_owned(),
            pos_x,
            dist_z,
            angle_deg,
        })
    }

    /// Scans the parent directory of `path` and returns sorted sibling mic names for the
    /// same cabinet prefix.
    pub fn discover_mics(path: &Path) -> Vec<String> {
        let Some(dir) = path.parent() else {
            return Vec::new();
        };
        let Some(base) = path.file_name().and_then(|s| s.to_str()) else {
            return Vec::new();
        };
        let Some(picked) = Self::parse_filename(base) else {
            return Vec::new();
        };
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };

        let mut mics = BTreeSet::new();
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if let Some(coords) = Self::parse_filename(name) {
                    if coords.cab_prefix == picked.cab_prefix {
                        mics.insert(coords.mic_name);
                    }
                }
            }
        }
        mics.into_iter().collect()
    }

    /// Loads all grid cells for `target_mic` (or the selected file's mic if empty) from
    /// `path`'s parent directory. Returns `Some((grid, [init_dist_norm, init_pos_norm, init_angle_norm]))`.
    /// Falls back to `None` when fewer than 2 matching cells exist.
    pub fn load_for_mic(path: &Path, target_mic: &str) -> Option<(Self, [f32; 3])> {
        let dir = path.parent()?;
        let base = path.file_name().and_then(|s| s.to_str())?;
        let picked = Self::parse_filename(base)?;
        let wanted_mic = if target_mic.is_empty() {
            picked.mic_name.as_str()
        } else {
            target_mic
        };

        let entries = fs::read_dir(dir).ok()?;
        let mut candidates: Vec<(SpatialIrCoords, PathBuf)> = Vec::new();

        for entry in entries.flatten() {
            let entry_path = entry.path();
            if let Some(name) = entry.file_name().to_str() {
                if let Some(coords) = Self::parse_filename(name) {
                    if coords.cab_prefix == picked.cab_prefix && coords.mic_name == wanted_mic {
                        candidates.push((coords, entry_path));
                    }
                }
            }
        }

        if candidates.len() < 2 {
            return None;
        }

        // Deterministic decode order across filesystems (especially relevant if
        // MAX_SPATIAL_GRID_BYTES caps the grid or cells have mixed sample rates).
        candidates.sort_by_key(|(c, _)| (c.pos_x, c.dist_z, c.angle_key()));

        let mut grid = Self {
            active: false,
            sample_rate: 0,
            num_frames: 0,
            mic_name: wanted_mic.to_owned(),
            positions: Vec::new(),
            distances: Vec::new(),
            angles: Vec::new(),
            cells: BTreeMap::new(),
        };

        let mut pos_set = BTreeSet::new();
        let mut dist_set = BTreeSet::new();
        let mut ang_set = BTreeSet::new();
        let mut total_bytes = 0usize;
        for (coords, cell_path) in candidates {
            let Ok(bytes) = fs::read(&cell_path) else {
                continue;
            };
            let Ok(decoded) = decode_ir_bytes(&bytes) else {
                continue;
            };
            if decoded.samples.is_empty() {
                continue;
            }
            let mut mono = decoded.samples;
            if grid.sample_rate == 0 {
                grid.sample_rate = decoded.sample_rate;
                grid.num_frames = mono.len();
            } else {
                if decoded.sample_rate != grid.sample_rate {
                    let Ok(resampled) = crate::ir::resample(
                        &mono,
                        f64::from(decoded.sample_rate),
                        f64::from(grid.sample_rate),
                    ) else {
                        continue;
                    };
                    mono = resampled;
                }
                if mono.len() != grid.num_frames {
                    mono.resize(grid.num_frames, 0.0);
                }
            }
            total_bytes = total_bytes.saturating_add(mono.len() * std::mem::size_of::<f32>());
            if total_bytes > MAX_SPATIAL_GRID_BYTES {
                break;
            }
            let ang_key = coords.angle_key();
            grid.cells.insert((coords.pos_x, coords.dist_z, ang_key), mono);
            pos_set.insert(coords.pos_x);
            dist_set.insert(coords.dist_z);
            ang_set.insert(ang_key);
        }

        if grid.cells.len() < 2 || grid.num_frames == 0 {
            return None;
        }
        grid.positions = pos_set.into_iter().collect();
        grid.distances = dist_set.into_iter().collect();
        grid.angles = ang_set.into_iter().collect();
        grid.active = true;

        let norm_of = |axis: &[i32], val: i32| -> f32 {
            if axis.len() <= 1 {
                return 0.5;
            }
            match axis.iter().position(|&v| v == val) {
                Some(idx) => idx as f32 / (axis.len() - 1) as f32,
                None => 0.5,
            }
        };

        let init = [
            norm_of(&grid.distances, picked.dist_z),
            norm_of(&grid.positions, picked.pos_x),
            norm_of(&grid.angles, picked.angle_key()),
        ];
        Some((grid, init))
    }

    /// Inserts a cell directly (useful for unit tests and synthetic grids).
    #[cfg(test)]
    pub fn from_cells(
        sample_rate: u32,
        mic_name: &str,
        cells: impl IntoIterator<Item = ((i32, i32, i32), Vec<f32>)>,
    ) -> Self {
        let mut pos_set = BTreeSet::new();
        let mut dist_set = BTreeSet::new();
        let mut ang_set = BTreeSet::new();
        let mut map = BTreeMap::new();
        let mut num_frames = 0usize;
        for (k, mut v) in cells {
            if num_frames == 0 {
                num_frames = v.len();
            } else {
                v.resize(num_frames, 0.0);
            }
            pos_set.insert(k.0);
            dist_set.insert(k.1);
            ang_set.insert(k.2);
            map.insert(k, v);
        }
        Self {
            active: !map.is_empty() && num_frames > 0,
            sample_rate,
            num_frames,
            mic_name: mic_name.to_owned(),
            positions: pos_set.into_iter().collect(),
            distances: dist_set.into_iter().collect(),
            angles: ang_set.into_iter().collect(),
            cells: map,
        }
    }

    /// Trilinear time-domain interpolation over `(dist_norm, pos_norm, angle_norm)` in `[0, 1]³`.
    /// Missing cube corners are skipped and remaining weights re-normalized.
    pub fn interpolate(&self, dist_norm: f32, pos_norm: f32, angle_norm: f32, out: &mut Vec<f32>) {
        out.clear();
        out.resize(self.num_frames, 0.0);
        if !self.active
            || self.num_frames == 0
            || self.distances.is_empty()
            || self.positions.is_empty()
            || self.angles.is_empty()
        {
            return;
        }

        let axis_coord = |axis: &[i32], norm: f32| -> (usize, usize, f32) {
            let n = if norm.is_finite() {
                norm.clamp(0.0, 1.0)
            } else {
                0.5
            };
            if axis.len() <= 1 {
                return (0, 0, 0.0);
            }
            let f = n * (axis.len() - 1) as f32;
            let i0 = f as usize;
            let i1 = (i0 + 1).min(axis.len() - 1);
            (i0, i1, f - i0 as f32)
        };

        let (id0, id1, wd) = axis_coord(&self.distances, dist_norm);
        let (ip0, ip1, wp) = axis_coord(&self.positions, pos_norm);
        let (ia0, ia1, wa) = axis_coord(&self.angles, angle_norm);

        let dw = [1.0 - wd, wd];
        let pw = [1.0 - wp, wp];
        let aw = [1.0 - wa, wa];
        let di = [id0, id1];
        let pi = [ip0, ip1];
        let ai = [ia0, ia1];

        let mut total_weight = 0.0_f32;
        for a in 0..2 {
            if aw[a] <= 0.0 {
                continue;
            }
            for d in 0..2 {
                if dw[d] <= 0.0 {
                    continue;
                }
                for p in 0..2 {
                    let w = aw[a] * dw[d] * pw[p];
                    if w <= 0.0 {
                        continue;
                    }
                    let key = (
                        self.positions[pi[p]],
                        self.distances[di[d]],
                        self.angles[ai[a]],
                    );
                    let Some(ir) = self.cells.get(&key) else {
                        continue;
                    };
                    total_weight += w;
                    for (dst, &src) in out.iter_mut().zip(ir.iter()) {
                        *dst += w * src;
                    }
                }
            }
        }

        if total_weight > 0.0 && (total_weight - 1.0).abs() > 1e-5 {
            let inv = 1.0 / total_weight;
            for v in out.iter_mut() {
                *v *= inv;
            }
        } else if total_weight == 0.0 {
            if let Some(first) = self.cells.values().next() {
                out.copy_from_slice(first);
            }
        }
    }
}

/// Blends two rendered mono IR buffers (`out = (1 - blend) * ir1 + blend * ir2`).
pub fn blend_irs(ir1: &[f32], ir2: &[f32], blend: f32, out: &mut Vec<f32>) {
    let b = if blend.is_finite() {
        blend.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let n = ir1.len().min(ir2.len());
    out.clear();
    out.reserve(n);
    let w1 = 1.0 - b;
    for i in 0..n {
        out.push(w1 * ir1[i] + b * ir2[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_filename_handles_valid_and_invalid_names() {
        let c = SpatialIrGrid::parse_filename("V30_4x12_SM57_03_01_45.0.wav").unwrap();
        assert_eq!(c.cab_prefix, "V30_4x12");
        assert_eq!(c.mic_name, "SM57");
        assert_eq!(c.pos_x, 3);
        assert_eq!(c.dist_z, 1);
        assert!((c.angle_deg - 45.0).abs() < 1e-6);
        assert_eq!(c.angle_key(), 450);

        assert!(SpatialIrGrid::parse_filename("Cab_R121_00_04_90.WAV").is_some());
        assert!(SpatialIrGrid::parse_filename("Cab_AKG414_02_00_0.flac").is_some());

        assert!(SpatialIrGrid::parse_filename("plain_ir.wav").is_none());
        assert!(SpatialIrGrid::parse_filename("Cab_SM57_3_1_90.wav").is_none());
        assert!(SpatialIrGrid::parse_filename("Cab_SM57_00_01_90.mp3").is_none());
        assert!(SpatialIrGrid::parse_filename("Cab_SM57_00_01_notnum.wav").is_none());
    }

    #[test]
    fn mic_type_mapping_matches_upstream() {
        assert_eq!(IrMicType::from_mic_name(""), IrMicType::None);
        assert_eq!(IrMicType::from_mic_name("SM57"), IrMicType::Sm57);
        assert_eq!(IrMicType::from_mic_name("Royer121"), IrMicType::R121);
        assert_eq!(IrMicType::from_mic_name("AKG414"), IrMicType::Akg414);
        assert_eq!(IrMicType::from_mic_name("MD421"), IrMicType::Other);
    }

    #[test]
    fn trilinear_interpolation_corners_midpoints_and_sparse_renorm() {
        let grid = SpatialIrGrid::from_cells(
            48_000,
            "SM57",
            [
                ((0, 0, 900), vec![1.0, 0.0]),
                ((10, 0, 900), vec![0.0, 1.0]),
                // Sparse: omit (0, 2, 900), keep (10, 2, 900)
                ((10, 2, 900), vec![0.5, 0.5]),
            ],
        );
        let mut out = Vec::new();

        // Exact corners
        grid.interpolate(0.0, 0.0, 0.0, &mut out);
        assert_eq!(out, vec![1.0, 0.0]);
        grid.interpolate(0.0, 1.0, 0.0, &mut out);
        assert_eq!(out, vec![0.0, 1.0]);

        // Midpoint along position at dist=0
        grid.interpolate(0.0, 0.5, 0.0, &mut out);
        assert!((out[0] - 0.5).abs() < 1e-6);
        assert!((out[1] - 0.5).abs() < 1e-6);

        // Sparse corner query re-normalizes total weight to 1.0
        grid.interpolate(1.0, 0.5, 0.0, &mut out);
        assert!((out[0] - 0.5).abs() < 1e-6);
        assert!((out[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn blend_irs_interpolates_linearly() {
        let mut out = Vec::new();
        blend_irs(&[1.0, 0.0], &[0.0, 1.0], 0.0, &mut out);
        assert_eq!(out, vec![1.0, 0.0]);
        blend_irs(&[1.0, 0.0], &[0.0, 1.0], 1.0, &mut out);
        assert_eq!(out, vec![0.0, 1.0]);
        blend_irs(&[1.0, 0.0], &[0.0, 1.0], 0.25, &mut out);
        assert!((out[0] - 0.75).abs() < 1e-6);
        assert!((out[1] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn discover_mics_and_load_for_mic_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let write_wav = |name: &str, v: f32| {
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: 48_000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut w = hound::WavWriter::create(dir.path().join(name), spec).unwrap();
            w.write_sample(v).unwrap();
            w.write_sample(0.0_f32).unwrap();
            w.finalize().unwrap();
        };
        write_wav("Mesa_SM57_00_00_90.wav", 1.0);
        write_wav("Mesa_SM57_04_00_90.wav", 0.5);
        write_wav("Mesa_R121_00_00_90.wav", 0.25);
        write_wav("OtherCab_SM57_00_00_90.wav", 0.9);

        let anchor = dir.path().join("Mesa_SM57_00_00_90.wav");
        let mics = SpatialIrGrid::discover_mics(&anchor);
        assert_eq!(mics, vec!["R121".to_owned(), "SM57".to_owned()]);

        let (grid, init) = SpatialIrGrid::load_for_mic(&anchor, "").unwrap();
        assert!(grid.is_loaded());
        assert_eq!(grid.mic_type(), IrMicType::Sm57);
        assert_eq!(grid.cell_count(), 2);
        assert_eq!(init, [0.5, 0.0, 0.5]);

        let mut out = Vec::new();
        grid.interpolate(init[0], init[1], init[2], &mut out);
        assert!((out[0] - 1.0).abs() < 1e-6);

        // Single file for R121 -> fallback None
        assert!(SpatialIrGrid::load_for_mic(&anchor, "R121").is_none());
    }

    #[test]
    fn axis_mask_reports_varying_axes_and_clears() {
        let mut grid = SpatialIrGrid::new();
        assert_eq!(grid.axis_mask(), 0);

        // Position only (bit 1)
        let pos_grid = SpatialIrGrid::from_cells(
            48_000,
            "SM57",
            [((0, 0, 900), vec![1.0]), ((10, 0, 900), vec![0.5])],
        );
        assert_eq!(pos_grid.axis_mask(), SPATIAL_AXIS_POSITION);

        // Distance only (bit 0)
        let dist_grid = SpatialIrGrid::from_cells(
            48_000,
            "SM57",
            [((0, 0, 900), vec![1.0]), ((0, 4, 900), vec![0.5])],
        );
        assert_eq!(dist_grid.axis_mask(), SPATIAL_AXIS_DISTANCE);

        // Angle only (bit 2)
        let ang_grid = SpatialIrGrid::from_cells(
            48_000,
            "SM57",
            [((0, 0, 450), vec![1.0]), ((0, 0, 900), vec![0.5])],
        );
        assert_eq!(ang_grid.axis_mask(), SPATIAL_AXIS_ANGLE);

        // All three axes (bits 0 | 1 | 2 == 7)
        grid = SpatialIrGrid::from_cells(
            48_000,
            "SM57",
            [
                ((0, 0, 450), vec![1.0]),
                ((10, 0, 450), vec![0.8]),
                ((0, 4, 450), vec![0.6]),
                ((0, 0, 900), vec![0.4]),
            ],
        );
        assert_eq!(
            grid.axis_mask(),
            SPATIAL_AXIS_DISTANCE | SPATIAL_AXIS_POSITION | SPATIAL_AXIS_ANGLE
        );
        assert_eq!(grid.axis_mask(), 7);

        grid.clear();
        assert_eq!(grid.axis_mask(), 0);
    }

    #[test]
    fn mic_type_from_u32_all_and_labels_match() {
        assert_eq!(IrMicType::ALL.len(), 5);
        assert_eq!(IrMicType::LABELS.len(), 5);
        for (i, &mic) in IrMicType::ALL.iter().enumerate() {
            assert_eq!(mic as usize, i);
            assert_eq!(IrMicType::from_u32(i as u32), mic);
            assert_eq!(mic.label(), IrMicType::LABELS[i]);
        }
        assert_eq!(IrMicType::from_u32(5), IrMicType::None);
        assert_eq!(IrMicType::from_u32(u32::MAX), IrMicType::None);
    }

    #[test]
    fn load_for_mic_avoids_phantom_axes_on_corrupt_cell_and_resamples_mixed_sr() {
        let dir = tempfile::tempdir().unwrap();
        let write_wav = |name: &str, sr: u32, samples: &[f32]| {
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: sr,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut w = hound::WavWriter::create(dir.path().join(name), spec).unwrap();
            for &s in samples {
                w.write_sample(s).unwrap();
            }
            w.finalize().unwrap();
        };

        // Two valid cells varying only in position (00 and 04), with mixed sample rates (48k and 96k).
        write_wav("Mix_SM57_00_00_90.wav", 48_000, &[1.0, 0.0, 0.0, 0.0]);
        write_wav(
            "Mix_SM57_04_00_90.wav",
            96_000,
            &[0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        );
        // Corrupt cell with a different distance (04) and angle (45) — must NOT add phantom axis bits!
        fs::write(dir.path().join("Mix_SM57_00_04_45.wav"), b"not a wav file").unwrap();

        let anchor = dir.path().join("Mix_SM57_00_00_90.wav");
        let (grid, init) = SpatialIrGrid::load_for_mic(&anchor, "").unwrap();
        assert_eq!(grid.cell_count(), 2);
        assert_eq!(grid.sample_rate(), 48_000);
        assert_eq!(grid.num_frames(), 4);
        assert_eq!(grid.axis_mask(), SPATIAL_AXIS_POSITION);
        assert_eq!(init, [0.5, 0.0, 0.5]);

        let mut out = Vec::new();
        grid.interpolate(0.5, 1.0, 0.5, &mut out);
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(|s| s.is_finite()));
    }
}
