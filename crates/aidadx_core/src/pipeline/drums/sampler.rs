//! Lock-free 32-voice polyphonic drum sampler with choke groups, non-kick/snare voice
//! stealing (3 ms anti-click fade-out), round-robin, and micro-humanization (`TICKET-031`).

use std::f32::consts::FRAC_PI_2;

use super::kit::{DrumKit, DrumPad, Xorshift32, NUM_DRUM_PADS};
use super::params::DrumRuntimeConfig;

/// Maximum simultaneous active drum voices (pre-allocated fixed pool, zero heap allocs).
pub const MAX_DRUM_VOICES: usize = 32;
/// Fixed auxiliary slots for stolen voices finishing their 3 ms anti-click linear fade-out.
const STEAL_TAIL_VOICES: usize = 8;
/// Choke group ramp duration in seconds (`25 ms`, `PRD-DRUMS.md` §4.2).
pub const CHOKE_RAMP_SECONDS: f64 = 0.025;
/// Voice-stealing anti-click linear fade-out duration in seconds (`3 ms`, `PRD-DRUMS.md` §4.2).
pub const STEAL_FADE_SECONDS: f64 = 0.003;

/// Single pre-allocated sampler voice (`Copy`, zero heap allocations).
#[derive(Debug, Clone, Copy, Default)]
struct DrumVoice {
    active: bool,
    pad: u8,
    layer_idx: u16,
    rr_idx: u16,
    choke_group: u8,
    phase: f64,
    phase_inc: f64,
    gain_l: f32,
    gain_r: f32,
    /// Remaining sample delay before playback begins (sub-block offset + micro-timing).
    delay_samples: u32,
    /// Current choke/steal envelope gain (`1.0` nominal, ramps linearly to `0.0`).
    fade_gain: f32,
    /// Per-sample fade decrement (`0.0` when not fading, negative when choking/stealing).
    fade_step: f32,
    /// Remaining samples before an armed choke fade starts ramping down.
    fade_delay_samples: u32,
    /// Monotonic birth counter for oldest-voice stealing.
    birth_seq: u64,
}

impl DrumVoice {
    #[inline]
    fn estimated_loudness(&self) -> f32 {
        (self.gain_l.abs().max(self.gain_r.abs())) * self.fade_gain
    }

    #[inline]
    fn start_fade(&mut self, duration_seconds: f64, sample_rate: f64) {
        self.start_fade_delayed(duration_seconds, sample_rate, 0);
    }

    #[inline]
    fn start_fade_delayed(&mut self, duration_seconds: f64, sample_rate: f64, delay_samples: u32) {
        if !self.active || self.fade_gain <= 0.0 {
            self.active = false;
            return;
        }
        let samples = (duration_seconds * sample_rate).max(1.0) as f32;
        let step = -(self.fade_gain / samples);
        // Only accelerate an existing fade (never slow down an already-faster fade).
        if self.fade_step == 0.0 {
            self.fade_step = step;
            self.fade_delay_samples = delay_samples;
        } else if step < self.fade_step {
            self.fade_step = step;
            self.fade_delay_samples = self.fade_delay_samples.min(delay_samples);
        } else if delay_samples < self.fade_delay_samples {
            self.fade_delay_samples = delay_samples;
        }
    }

    /// Renders this voice into `(left, right)` over `0..n` samples, optionally accumulating
    /// per-pad weighted reverb send into `(send_l, send_r)`.
    #[inline]
    fn render_with_send(
        &mut self,
        kit: &DrumKit,
        left: &mut [f32],
        right: &mut [f32],
        mut send: Option<(&mut [f32], &mut [f32])>,
    ) {
        if !self.active {
            return;
        }
        if !self.phase_inc.is_finite() || self.phase_inc <= 0.0 {
            self.active = false;
            return;
        }
        let Some(pad_samples) = kit.pad(self.pad as usize) else {
            self.active = false;
            return;
        };
        let Some(sample) = pad_samples.get_sample(self.layer_idx as usize, self.rr_idx as usize)
        else {
            self.active = false;
            return;
        };
        let sample_len = sample.len();
        if sample_len == 0 {
            self.active = false;
            return;
        }
        let send_weight = DrumPad::from_index(self.pad as usize)
            .map_or(0.0, DrumPad::reverb_send_weight);
        let max_phase = sample_len as f64;
        let n = left.len().min(right.len());
        let mut i = 0usize;

        if self.delay_samples > 0 {
            let skip = (self.delay_samples as usize).min(n);
            self.delay_samples -= skip as u32;
            self.fade_delay_samples = self.fade_delay_samples.saturating_sub(skip as u32);
            i = skip;
            if i >= n {
                return;
            }
        }

        while i < n {
            if !self.phase.is_finite() || self.phase >= max_phase {
                self.active = false;
                return;
            }
            let (sl, sr) = sample.sample_at_interp(self.phase);
            let env = self.fade_gain;
            let out_l = sl * self.gain_l * env;
            let out_r = sr * self.gain_r * env;
            left[i] += out_l;
            right[i] += out_r;
            if send_weight > 0.0 {
                if let Some((ref mut s_l, ref mut s_r)) = send {
                    s_l[i] += out_l * send_weight;
                    s_r[i] += out_r * send_weight;
                }
            }

            self.phase += self.phase_inc;
            if self.fade_step != 0.0 {
                if self.fade_delay_samples > 0 {
                    self.fade_delay_samples -= 1;
                } else {
                    self.fade_gain += self.fade_step;
                    if self.fade_gain <= 0.0 {
                        self.fade_gain = 0.0;
                        self.active = false;
                        return;
                    }
                }
            }
            i += 1;
        }
    }
}

/// 32-voice lock-free polyphonic drum sampler.
pub struct DrumSampler {
    sample_rate: f64,
    voices: [DrumVoice; MAX_DRUM_VOICES],
    steal_tails: [DrumVoice; STEAL_TAIL_VOICES],
    birth_counter: u64,
    last_rr: [usize; NUM_DRUM_PADS],
    last_hit_sample: [u64; NUM_DRUM_PADS],
    weak_hand_toggle: [bool; NUM_DRUM_PADS],
    sample_counter: u64,
    rng: Xorshift32,
}

impl DrumSampler {
    /// Creates a new [`DrumSampler`] prepared for `sample_rate`.
    pub fn new(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        Self {
            sample_rate: sr,
            voices: [DrumVoice::default(); MAX_DRUM_VOICES],
            steal_tails: [DrumVoice::default(); STEAL_TAIL_VOICES],
            birth_counter: 0,
            last_rr: [0; NUM_DRUM_PADS],
            last_hit_sample: [0; NUM_DRUM_PADS],
            weak_hand_toggle: [false; NUM_DRUM_PADS],
            sample_counter: 0,
            rng: Xorshift32::new(0xA1DA_D00D),
        }
    }

    /// Updates sample rate and clears active voices.
    pub fn prepare(&mut self, sample_rate: f64) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.reset();
    }

    /// Immediately silences all active and fading voices (zero allocations).
    pub fn reset(&mut self) {
        for v in &mut self.voices {
            v.active = false;
        }
        for v in &mut self.steal_tails {
            v.active = false;
        }
        self.last_hit_sample = [0; NUM_DRUM_PADS];
        self.weak_hand_toggle = [false; NUM_DRUM_PADS];
    }

    /// Stops all voices smoothly over a 3 ms anti-click fade (used on transport stop).
    pub fn stop_all_smooth(&mut self) {
        let sr = self.sample_rate;
        for v in &mut self.voices {
            if v.active {
                v.start_fade(STEAL_FADE_SECONDS, sr);
            }
        }
    }

    /// Returns `true` when zero voices and zero steal-tails are active.
    #[inline]
    pub fn is_idle(&self) -> bool {
        !self.voices.iter().any(|v| v.active) && !self.steal_tails.iter().any(|v| v.active)
    }

    /// Returns the number of currently active voices in the 32-voice pool.
    #[inline]
    pub fn active_voice_count(&self) -> u32 {
        self.voices.iter().filter(|v| v.active).count() as u32
    }

    /// Triggers a single pad hit at `offset_samples` within the current block.
    ///
    /// Applies:
    /// - Per-pad Mute / Solo / Volume / Pan / Pitch
    /// - Choke groups 1–3 (`25 ms` smooth linear fade-out)
    /// - Velocity layer + round-robin selection (no immediate repeats)
    /// - Auto anti-machine-gun micro-humanization (`humanize_pct` in `0.0..=100.0`):
    ///   - velocity jitter `±(h * 8%)` + alternating `-5%` weak-hand/foot bias on consecutive 16th kicks/snares
    ///   - micro-pitch `±(h * 18 cents)`
    ///   - non-negative micro-timing delay `0..+(h * 3.5 ms)`
    /// - Voice stealing of quietest/oldest non-kick/non-snare voice with `3 ms` fade-out
    ///
    /// Returns `true` if a voice was triggered.
    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        &mut self,
        kit: &DrumKit,
        pad: DrumPad,
        velocity: u8,
        offset_samples: usize,
        humanize_pct: f32,
        bpm: f64,
        config: &DrumRuntimeConfig,
        apply_humanize: bool,
    ) -> bool {
        if velocity == 0 {
            return false;
        }
        let pad_idx = pad.index();
        let pad_cfg = &config.pads[pad_idx];
        let any_solo = config.any_solo();

        // Respect Mute/Solo
        if pad_cfg.mute || (any_solo && !pad_cfg.solo) {
            return false;
        }

        // Choke group handling (`25 ms` ramp to 0.0 on any active voice in same group),
        // deferred until `offset_samples` so ringing voices are untouched before the hit.
        let choke_group = pad.choke_group();
        if choke_group != 0 {
            let sr = self.sample_rate;
            let choke_delay = offset_samples.min(u32::MAX as usize) as u32;
            for v in &mut self.voices {
                if v.active && v.choke_group == choke_group {
                    // For Hi-Hat Closed/Open (group 1), choke any ringing Open Hat (or prior
                    // voice in group 1). For crashes/china (groups 2 & 3), choke prior ring.
                    v.start_fade_delayed(CHOKE_RAMP_SECONDS, sr, choke_delay);
                }
            }
        }

        let Some(pad_samples) = kit.pad(pad_idx) else {
            return false;
        };

        let h = if apply_humanize && humanize_pct.is_finite() {
            (humanize_pct.clamp(0.0, 100.0)) * 0.01
        } else {
            0.0
        };

        // Velocity humanization: ±(h * 8%) + alternating -5% weak-hand/foot bias on consecutive
        // fast 16th-note kicks/snares.
        let mut vel_scale = (velocity.clamp(1, 127) as f32) / 127.0;
        let hit_sample = self.sample_counter.saturating_add(offset_samples as u64);
        let safe_bpm = if bpm.is_finite() {
            bpm.clamp(40.0, 260.0)
        } else {
            135.0
        };
        if h > 0.0 {
            let jitter = 1.0 + self.rng.next_bipolar() * (0.08 * h);
            vel_scale *= jitter;

            if matches!(pad, DrumPad::Kick | DrumPad::Snare) {
                let sixteenth_samples = ((60.0 / safe_bpm) * 0.25 * self.sample_rate) as u64;
                let prev = self.last_hit_sample[pad_idx];
                if prev > 0 && hit_sample.saturating_sub(prev) <= (sixteenth_samples * 5) / 4 {
                    self.weak_hand_toggle[pad_idx] = !self.weak_hand_toggle[pad_idx];
                    if self.weak_hand_toggle[pad_idx] {
                        vel_scale *= 1.0 - 0.05 * h;
                    }
                } else {
                    self.weak_hand_toggle[pad_idx] = false;
                }
            }
        }
        self.last_hit_sample[pad_idx] = hit_sample;
        let effective_vel = ((vel_scale * 127.0).round() as i32).clamp(1, 127) as u8;

        let Some((layer_idx, rr_idx)) =
            pad_samples.select_indices(effective_vel, self.last_rr[pad_idx], &mut self.rng)
        else {
            return false;
        };
        self.last_rr[pad_idx] = rr_idx;

        let Some(sample) = pad_samples.get_sample(layer_idx, rr_idx) else {
            return false;
        };
        if sample.is_empty() {
            return false;
        }

        // Per-pad volume (-60 dB = silence floor)
        let vol_db = if pad_cfg.vol_db.is_finite() {
            pad_cfg.vol_db.clamp(-60.0, 6.0)
        } else {
            0.0
        };
        let pad_gain = if vol_db <= -59.9 {
            0.0
        } else {
            10.0_f32.powf(vol_db / 20.0)
        };
        if pad_gain <= 0.0 {
            return false;
        }

        // Musical velocity curve (slightly convex for punchy rock/metal dynamics)
        let vel_norm = (vel_scale.clamp(0.01, 1.15)).powf(1.35);
        let total_gain = pad_gain * vel_norm;

        // Constant-power stereo pan law
        let pan = if pad_cfg.pan.is_finite() {
            pad_cfg.pan.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let angle = (pan + 1.0) * 0.5 * FRAC_PI_2;
        let gain_l = total_gain * angle.cos() * std::f32::consts::SQRT_2 * 0.707_106_77;
        let gain_r = total_gain * angle.sin() * std::f32::consts::SQRT_2 * 0.707_106_77;

        // Pitch shift (per-pad semitones + micro-pitch ±(h * 18 cents)) + SR ratio
        let micro_cents = if h > 0.0 {
            self.rng.next_bipolar() * (18.0 * h)
        } else {
            0.0
        };
        let pitch_st = if pad_cfg.pitch_st.is_finite() {
            pad_cfg.pitch_st.clamp(-12.0, 12.0)
        } else {
            0.0
        };
        let total_semitones = pitch_st as f64 + (micro_cents as f64 / 100.0);
        let pitch_ratio = 2.0_f64.powf(total_semitones / 12.0);
        let sr_ratio = if sample.sample_rate.is_finite() && sample.sample_rate > 0.0 {
            sample.sample_rate / self.sample_rate
        } else {
            1.0
        };
        let raw_inc = pitch_ratio * sr_ratio;
        let phase_inc = if raw_inc.is_finite() {
            raw_inc.clamp(0.125, 8.0)
        } else {
            1.0
        };

        // Non-negative micro-timing offset: 0..+(h * 3.5 ms)
        let micro_delay = if h > 0.0 {
            (self.rng.next_f32() as f64 * (0.0035 * h as f64) * self.sample_rate).round() as u32
        } else {
            0
        };

        let slot = self.allocate_voice_slot();
        self.birth_counter = self.birth_counter.wrapping_add(1);
        self.voices[slot] = DrumVoice {
            active: true,
            pad: pad_idx as u8,
            layer_idx: layer_idx as u16,
            rr_idx: rr_idx as u16,
            choke_group,
            phase: 0.0,
            phase_inc,
            gain_l,
            gain_r,
            delay_samples: (offset_samples as u32).saturating_add(micro_delay),
            fade_gain: 1.0,
            fade_step: 0.0,
            fade_delay_samples: 0,
            birth_seq: self.birth_counter,
        };
        true
    }

    /// Allocates a free voice index, or steals the quietest/oldest non-kick/non-snare voice
    /// and moves it into `steal_tails` with a `3 ms` anti-click linear fade-out.
    fn allocate_voice_slot(&mut self) -> usize {
        if let Some(idx) = self.voices.iter().position(|v| !v.active) {
            return idx;
        }

        // Prefer stealing a voice that is NOT Kick or Snare; pick lowest loudness, breaking ties
        // by oldest `birth_seq`.
        let mut victim_non_core: Option<usize> = None;
        let mut victim_any: usize = 0;

        for (i, v) in self.voices.iter().enumerate() {
            let is_protected = DrumPad::from_index(v.pad as usize)
                .is_some_and(DrumPad::is_protected_from_steal);

            if !is_protected {
                victim_non_core = Some(match victim_non_core {
                    None => i,
                    Some(best) => {
                        if is_better_steal_victim(v, &self.voices[best]) {
                            i
                        } else {
                            best
                        }
                    }
                });
            }

            if is_better_steal_victim(v, &self.voices[victim_any]) {
                victim_any = i;
            }
        }

        let victim_idx = victim_non_core.unwrap_or(victim_any);
        let mut stolen = self.voices[victim_idx];
        stolen.start_fade(STEAL_FADE_SECONDS, self.sample_rate);

        // Place stolen voice in auxiliary anti-click tail pool so its 3 ms fade completes cleanly.
        if let Some(tail_slot) = self.steal_tails.iter().position(|t| !t.active) {
            self.steal_tails[tail_slot] = stolen;
        } else {
            // All tail slots busy; replace the quietest tail.
            let mut quietest = 0usize;
            for (i, t) in self.steal_tails.iter().enumerate() {
                if t.estimated_loudness() < self.steal_tails[quietest].estimated_loudness() {
                    quietest = i;
                }
            }
            self.steal_tails[quietest] = stolen;
        }

        victim_idx
    }

    /// Renders all active voices and steal tails additively into `(left, right)`.
    /// Zero allocations, zero locks.
    #[allow(dead_code)]
    pub fn render_block(&mut self, kit: &DrumKit, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        if n == 0 {
            return;
        }
        let l = &mut left[..n];
        let r = &mut right[..n];

        for v in &mut self.voices {
            if v.active {
                v.render_with_send(kit, l, r, None);
            }
        }
        for t in &mut self.steal_tails {
            if t.active {
                t.render_with_send(kit, l, r, None);
            }
        }
        self.sample_counter = self.sample_counter.wrapping_add(n as u64);
    }

    /// Renders all active voices and steal tails additively into `(left, right)` and
    /// accumulates per-pad weighted reverb send into `(send_l, send_r)`.
    /// Zero allocations, zero locks.
    pub fn render_block_with_send(
        &mut self,
        kit: &DrumKit,
        left: &mut [f32],
        right: &mut [f32],
        send_l: &mut [f32],
        send_r: &mut [f32],
    ) {
        let n = left
            .len()
            .min(right.len())
            .min(send_l.len())
            .min(send_r.len());
        if n == 0 {
            return;
        }
        let l = &mut left[..n];
        let r = &mut right[..n];
        let sl = &mut send_l[..n];
        let sr = &mut send_r[..n];

        for v in &mut self.voices {
            if v.active {
                v.render_with_send(kit, l, r, Some((sl, sr)));
            }
        }
        for t in &mut self.steal_tails {
            if t.active {
                t.render_with_send(kit, l, r, Some((sl, sr)));
            }
        }
        self.sample_counter = self.sample_counter.wrapping_add(n as u64);
    }
}

#[inline]
fn is_better_steal_victim(candidate: &DrumVoice, current: &DrumVoice) -> bool {
    let cl = candidate.estimated_loudness();
    let bl = current.estimated_loudness();
    if (cl - bl).abs() > 0.05 {
        cl < bl
    } else {
        candidate.birth_seq < current.birth_seq
    }
}
