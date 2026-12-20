//! 60 fps peak metering and UI ballistics / color hysteresis ported from
//! `src/aidadsp-plugin.cpp:976-1084, 1112` and `src/Widgets.hpp:22-34, 234-354`.

/// Meter floor in dB (`kMinimumMeterDb = -60.f` in `src/DistrhoPluginCommon.hpp:68`).
///
/// `db_to_coeff(MINIMUM_METER_DB)` equals `0.001` (`-60 dB`), which is the linear reset
/// floor written on `resetMeters`.
pub const MINIMUM_METER_DB: f64 = -60.0;

/// Maximum meter publish period (`0.016666` s ≈ 60 fps, `src/aidadsp-plugin.cpp:1112`).
pub const METER_REFRESH_SECONDS: f64 = 0.016666;

/// Number of audio frames between meter publishes at `sample_rate`, matching
/// `(uint32_t)(sampleRate * 0.016666)` in `src/aidadsp-plugin.cpp:1112`
/// (`734` at 44.1 kHz, `799` at 48 kHz, `1599` at 96 kHz).
#[inline]
pub fn meter_frame_count(sample_rate: f64) -> u32 {
    if sample_rate <= 0.0 || !sample_rate.is_finite() {
        0
    } else {
        (sample_rate * METER_REFRESH_SECONDS) as u32
    }
}

/// Active meter color from `AidaMeter::onNanoDisplay` (`src/Widgets.hpp:300-316`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MeterColor {
    /// Normal operating level (`#A4F44D`).
    #[default]
    Green,
    /// Near-clipping warning (`#F4F14D`).
    Yellow,
    /// Clipping (`#F44D50`).
    Red,
}

impl MeterColor {
    /// Exact sRGB bytes used by `AidaMeter` (`src/Widgets.hpp:305, 310, 315`).
    pub const fn rgb(self) -> [u8; 3] {
        match self {
            Self::Green => [0xA4, 0xF4, 0x4D],
            Self::Yellow => [0xF4, 0xF1, 0x4D],
            Self::Red => [0xF4, 0x4D, 0x50],
        }
    }

    /// Hex color string (`"#A4F44D"`, `"#F4F14D"`, or `"#F44D50"`).
    pub const fn hex(self) -> &'static str {
        match self {
            Self::Green => "#A4F44D",
            Self::Yellow => "#F4F14D",
            Self::Red => "#F44D50",
        }
    }
}

/// Processed display state for one meter update (`src/Widgets.hpp:284-337`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterReading {
    /// Instantaneous peak in dB (`20 * log10(linear)`), clamped to a safe finite range.
    pub value_db: f32,
    /// Two-point smoothed dB value (`(value_db + prev_filtered_db) * 0.5`).
    pub filtered_db: f32,
    /// Active meter color after hysteresis (`0 / -3 / -6 dB`).
    pub color: MeterColor,
    /// Normalized bar width in `[0.0, 1.0]` (`0.0` when `value_db <= -60.0`, else
    /// `normalized_level(filtered_db)`).
    pub normalized: f32,
    /// `true` when `filtered_db <= -60.0` (`AidaMeter` displays `"-inf dB"`).
    pub is_silent: bool,
}

/// Piecewise dB-to-`[0.0, 1.0]` bar curve ported verbatim from
/// `normalizedLevelMeterValue` (`src/Widgets.hpp:22-34`).
#[inline]
pub fn normalized_level(db: f32) -> f32 {
    if db.is_nan() || db < -70.0 {
        return 0.0;
    }
    let pct = if db < -60.0 {
        (db + 70.0) * 0.25
    } else if db < -50.0 {
        (db + 60.0) * 0.50 + 2.5
    } else if db < -40.0 {
        (db + 50.0) * 0.75 + 7.5
    } else if db < -30.0 {
        (db + 40.0) * 1.50 + 15.0
    } else if db < -20.0 {
        (db + 30.0) * 2.00 + 30.0
    } else if db < 0.0 {
        (db + 20.0) * 2.50 + 50.0
    } else {
        100.0
    };
    pct / 100.0
}

/// Stateful meter display ballistics and color hysteresis ported from `AidaMeter`
/// (`src/Widgets.hpp:240-337`).
#[derive(Debug, Clone, PartialEq)]
pub struct MeterBallistics {
    filtered_db: f32,
    clipping: bool,
    near_clipping: bool,
}

impl MeterBallistics {
    /// Creates a meter initialized at `-60.0 dB` (`kMinimumMeterDb`) with clipping flags
    /// cleared, matching `AidaMeter` construction (`src/Widgets.hpp:240-245`).
    pub const fn new() -> Self {
        Self {
            filtered_db: MINIMUM_METER_DB as f32,
            clipping: false,
            near_clipping: false,
        }
    }

    /// Resets the filter and clipping hysteresis back to `-60.0 dB`.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Returns the current smoothed dB value (`valueDb2`).
    #[inline]
    pub const fn filtered_db(&self) -> f32 {
        self.filtered_db
    }

    /// Returns `true` when the clipping latch is active (red threshold lowered to `-3 dB`).
    #[inline]
    pub const fn is_clipping(&self) -> bool {
        self.clipping
    }

    /// Returns `true` when the near-clipping latch is active (yellow threshold lowered to `-6 dB`).
    #[inline]
    pub const fn is_near_clipping(&self) -> bool {
        self.near_clipping
    }

    /// Updates the meter from a linear peak amplitude (`0.0..`), safely clamping `<= 0.0`
    /// or `NaN` to `-60.0 dB` (`kMinimumMeterDb`) so `filtered_db` is never poisoned by
    /// `-inf` or `NaN`.
    pub fn update(&mut self, linear: f32) -> MeterReading {
        let value_db = if linear.is_nan() || linear <= 0.0 {
            MINIMUM_METER_DB as f32
        } else if !linear.is_finite() {
            120.0
        } else {
            (20.0 * linear.log10()).clamp(-120.0, 120.0)
        };
        self.update_db(value_db)
    }

    /// Updates the meter directly from an input value in dB.
    pub fn update_db(&mut self, raw_db: f32) -> MeterReading {
        let min_db = MINIMUM_METER_DB as f32;
        let value_db = if raw_db.is_nan() {
            min_db
        } else {
            raw_db.clamp(-120.0, 120.0)
        };

        // Widgets.hpp:284: `const float filteredDb = valueDb2 = (valueDb + valueDb2) / 2.f;`
        let filtered_db = (value_db + self.filtered_db) * 0.5;
        self.filtered_db = filtered_db;

        // Widgets.hpp:302-316: exact 0 / -3 / -6 dB hysteresis.
        // Note: entering Yellow intentionally preserves `self.clipping` if it was set,
        // keeping the Red re-entry threshold at -3 dB until the level drops to Green.
        let red_threshold = if self.clipping { -3.0 } else { 0.0 };
        let yellow_threshold = if self.near_clipping { -6.0 } else { -3.0 };

        let color = if value_db > 0.0 || filtered_db > red_threshold {
            self.clipping = true;
            self.near_clipping = true;
            MeterColor::Red
        } else if filtered_db > yellow_threshold {
            self.near_clipping = true;
            MeterColor::Yellow
        } else {
            self.clipping = false;
            self.near_clipping = false;
            MeterColor::Green
        };

        let is_silent = filtered_db <= min_db;
        let normalized = if value_db > min_db {
            normalized_level(filtered_db)
        } else {
            0.0
        };

        MeterReading {
            value_db,
            filtered_db,
            color,
            normalized,
            is_silent,
        }
    }
}

impl Default for MeterBallistics {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_to_lin(db: f32) -> f32 {
        10.0_f32.powf(db * 0.05)
    }

    #[test]
    fn meter_frame_count_matches_cpp_truncation() {
        assert_eq!(meter_frame_count(44_100.0), 734);
        assert_eq!(meter_frame_count(48_000.0), 799);
        assert_eq!(meter_frame_count(96_000.0), 1599);
        assert_eq!(meter_frame_count(22_050.0), 367);
        assert_eq!(meter_frame_count(0.0), 0);
        assert_eq!(meter_frame_count(-48_000.0), 0);
        assert_eq!(meter_frame_count(f64::NAN), 0);
    }

    #[test]
    fn normalized_level_matches_cpp_breakpoints() {
        assert_eq!(normalized_level(-80.0), 0.0);
        assert_eq!(normalized_level(-70.0), 0.0);
        assert!((normalized_level(-65.0) - 0.0125).abs() < 1e-6);
        assert!((normalized_level(-60.0) - 0.025).abs() < 1e-6);
        assert!((normalized_level(-50.0) - 0.075).abs() < 1e-6);
        assert!((normalized_level(-40.0) - 0.15).abs() < 1e-6);
        assert!((normalized_level(-30.0) - 0.30).abs() < 1e-6);
        assert!((normalized_level(-20.0) - 0.50).abs() < 1e-6);
        assert!((normalized_level(-10.0) - 0.75).abs() < 1e-6);
        assert!((normalized_level(0.0) - 1.0).abs() < 1e-6);
        assert_eq!(normalized_level(6.0), 1.0);
        assert_eq!(normalized_level(f32::NAN), 0.0);
    }

    #[test]
    fn silent_and_non_positive_inputs_do_not_poison_filter() {
        let mut m = MeterBallistics::default();
        assert_eq!(m.filtered_db(), -60.0);

        for bad in [0.0, -0.5, f32::NAN, f32::NEG_INFINITY] {
            let r = m.update(bad);
            assert!(r.filtered_db.is_finite());
            assert_eq!(r.color, MeterColor::Green);
            assert!(r.is_silent);
            assert_eq!(r.normalized, 0.0);
        }

        // Floor 0.001 (-60 dB) is still silent ("-inf dB") with 0 bar width.
        let floor = m.update(0.001);
        assert!(floor.is_silent);
        assert_eq!(floor.normalized, 0.0);
        assert_eq!(floor.color, MeterColor::Green);

        // Immediately recovers on a valid positive signal.
        let loud = m.update(db_to_lin(0.5));
        assert!(loud.filtered_db.is_finite());
        assert_eq!(loud.color, MeterColor::Red);
        assert!(!loud.is_silent);
    }

    #[test]
    fn meter_color_hysteresis_matches_widgets_hpp() {
        assert_eq!(MeterColor::Green.hex(), "#A4F44D");
        assert_eq!(MeterColor::Yellow.hex(), "#F4F14D");
        assert_eq!(MeterColor::Red.hex(), "#F44D50");
        assert_eq!(MeterColor::Green.rgb(), [0xA4, 0xF4, 0x4D]);
        assert_eq!(MeterColor::Yellow.rgb(), [0xF4, 0xF1, 0x4D]);
        assert_eq!(MeterColor::Red.rgb(), [0xF4, 0x4D, 0x50]);

        let settle = |m: &mut MeterBallistics, db: f32| -> MeterReading {
            let lin = db_to_lin(db);
            let mut last = m.update(lin);
            for _ in 0..31 {
                last = m.update(lin);
            }
            last
        };

        let mut m = MeterBallistics::new();
        // -10 dB -> Green.
        assert_eq!(settle(&mut m, -10.0).color, MeterColor::Green);
        // From fresh/Green state, -2 dB -> Yellow (filtered > -3, <= 0, valueDb <= 0).
        assert_eq!(settle(&mut m, -2.0).color, MeterColor::Yellow);
        assert!(!m.is_clipping() && m.is_near_clipping());

        // +0.5 dB -> Red immediately on first frame because `valueDb > 0`.
        let r = m.update(db_to_lin(0.5));
        assert_eq!(r.color, MeterColor::Red);
        assert!(m.is_clipping() && m.is_near_clipping());

        // Settle at -2 dB -> stays Red because `clipping` lowers Red threshold to -3 dB.
        assert_eq!(settle(&mut m, -2.0).color, MeterColor::Red);

        // Drop to -4 dB -> Yellow, and `clipping` remains latched!
        assert_eq!(settle(&mut m, -4.0).color, MeterColor::Yellow);
        assert!(m.is_clipping() && m.is_near_clipping());
        // Rising back to -2 dB therefore re-enters Red (threshold still -3 dB).
        assert_eq!(settle(&mut m, -2.0).color, MeterColor::Red);

        // Drop to -5 dB -> stays Yellow because `near_clipping` lowers Yellow threshold to -6 dB.
        assert_eq!(settle(&mut m, -5.0).color, MeterColor::Yellow);

        // Drop to -7 dB -> Green and clears both latches.
        assert_eq!(settle(&mut m, -7.0).color, MeterColor::Green);
        assert!(!m.is_clipping() && !m.is_near_clipping());
        // Now -5 dB stays Green (no near_clipping hysteresis).
        assert_eq!(settle(&mut m, -5.0).color, MeterColor::Green);
    }

    #[test]
    fn ballistics_matches_direct_cpp_oracle_over_random_sequence() {
        let mut m = MeterBallistics::new();
        let mut cpp_value_db2: f32 = -60.0;
        let mut cpp_clip = false;
        let mut cpp_near = false;

        let mut rng = 0x1234_5678_u32;
        for _ in 0..500 {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let u = (rng >> 8) as f32 / (1u32 << 24) as f32;
            // Span [-65 dB, +6 dB] in linear space (> 0).
            let db = -65.0 + u * 71.0;
            let linear = db_to_lin(db);

            let got = m.update(linear);

            let value_db = 20.0 * linear.log10();
            let filtered_db = (value_db + cpp_value_db2) * 0.5;
            cpp_value_db2 = filtered_db;
            let expected_color =
                if value_db > 0.0 || filtered_db > if cpp_clip { -3.0 } else { 0.0 } {
                    cpp_clip = true;
                    cpp_near = true;
                    MeterColor::Red
                } else if filtered_db > if cpp_near { -6.0 } else { -3.0 } {
                    cpp_near = true;
                    MeterColor::Yellow
                } else {
                    cpp_clip = false;
                    cpp_near = false;
                    MeterColor::Green
                };

            assert!((got.filtered_db - filtered_db).abs() < 1e-6);
            assert_eq!(got.color, expected_color);
            assert_eq!(got.is_silent, filtered_db <= -60.0);
        }
    }
}
