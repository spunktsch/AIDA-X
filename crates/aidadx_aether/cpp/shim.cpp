// C ABI shim around the vendored MIT-licensed Dougal-s/Aether C++ DSP engine.
// Zero LV2 dependencies; real-time safe `process` and `clear` (zero allocations).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>

#include "delay.hpp"
#include "delayline.hpp"
#include "diffuser.hpp"
#include "filters.hpp"
#include "utils/random.hpp"

namespace {

inline float flush_denormal(float x) noexcept {
    return (std::abs(x) < 1.0e-18f || !std::isfinite(x)) ? 0.0f : x;
}

inline float db_to_gain(float db) noexcept {
    return std::pow(10.0f, db * 0.05f);
}

inline bool changed(float a, float b, float eps = 1.0e-6f) noexcept {
    return std::abs(a - b) > eps;
}

}  // namespace

extern "C" {

struct AidadxAetherParams {
    // Levels
    float early_level;
    float late_level;

    // Early multitap + diffuser
    uint32_t early_taps;            // 1..50
    float early_tap_length_ms;      // 1..490 ms
    float early_tap_mix;            // 0..1
    float early_tap_decay;          // 0..1
    uint32_t early_diff_stages;     // 0..8
    float early_diff_delay_ms;      // 10..95 ms
    float early_diff_mod_depth_ms;  // 0..2.5 ms
    float early_diff_mod_rate_hz;   // 0..5 Hz
    float early_diff_feedback;      // 0..0.95
    float early_diff_drive_db;      // -12 (off) .. +12 dB

    // Late parallel modulated delay-line tank
    uint32_t late_order;            // 0 = pre, 1 = post
    uint32_t late_delay_lines;      // 1..12
    float late_delay_ms;            // 5..950 ms
    float late_delay_mod_depth_ms;  // 0..35 ms
    float late_delay_mod_rate_hz;   // 0..5 Hz
    float late_delay_feedback;      // 0..0.99985
    uint32_t late_diff_stages;      // 0..8
    float late_diff_delay_ms;       // 10..95 ms
    float late_diff_mod_depth_ms;   // 0..2.5 ms
    float late_diff_mod_rate_hz;    // 0..5 Hz
    float late_diff_feedback;       // 0..0.95
    float late_diff_drive_db;       // -12 (off) .. +12 dB
    uint8_t interpolate;            // 0 or 1

    // Late per-line damping filters
    uint8_t late_ls_enable;
    float late_ls_cutoff_hz;
    float late_ls_gain_db;
    uint8_t late_hs_enable;
    float late_hs_cutoff_hz;
    float late_hs_gain_db;
    uint8_t late_hc_enable;
    float late_hc_cutoff_hz;

    // Deterministic stereo decorrelation seeds
    float seed_crossmix;  // 0..100
    uint32_t tap_seed;
    uint32_t early_diff_seed;
    uint32_t delay_seed;
    uint32_t late_diff_seed;
};

struct AidadxAetherReverb {
    float sample_rate;
    Random::Xorshift64s rng;

    MultitapDelay early_multitap_l;
    MultitapDelay early_multitap_r;
    AllpassDiffuser<float> early_diff_l;
    AllpassDiffuser<float> early_diff_r;
    LateRev late_l;
    LateRev late_r;

    AidadxAetherParams cur;
    bool initialized;

    explicit AidadxAetherReverb(float sr)
        : sample_rate(sr),
          rng(0xA374E201u),
          early_multitap_l(sr),
          early_multitap_r(sr),
          early_diff_l(sr, rng),
          early_diff_r(sr, rng),
          late_l(sr, rng),
          late_r(sr, rng),
          cur{},
          initialized(false) {}
};

AidadxAetherReverb* aidadx_aether_create(float sample_rate) noexcept {
    const float sr = std::isfinite(sample_rate) && sample_rate > 0.0f
                         ? std::clamp(sample_rate, 8000.0f, 384000.0f)
                         : 48000.0f;
    return new (std::nothrow) AidadxAetherReverb(sr);
}

void aidadx_aether_destroy(AidadxAetherReverb* rev) noexcept {
    delete rev;
}

void aidadx_aether_clear(AidadxAetherReverb* rev) noexcept {
    if (!rev) return;
    rev->early_multitap_l.clear();
    rev->early_multitap_r.clear();
    rev->early_diff_l.clear();
    rev->early_diff_r.clear();
    rev->late_l.clear();
    rev->late_r.clear();
}

void aidadx_aether_set_params(
    AidadxAetherReverb* rev,
    const AidadxAetherParams* in_p
) noexcept {
    if (!rev || !in_p) return;

    AidadxAetherParams p = *in_p;
    const float sr = rev->sample_rate;
    const float nyq = 0.45f * sr;

    // Sanitize bounds so Aether ringbuffer indices are always strictly in-range.
    p.early_level = std::clamp(p.early_level, 0.0f, 2.0f);
    p.late_level = std::clamp(p.late_level, 0.0f, 2.0f);
    p.early_taps = std::clamp(p.early_taps, 1u, MultitapDelay::max_taps);
    p.early_tap_length_ms = std::clamp(p.early_tap_length_ms, 1.0f, 490.0f);
    p.early_tap_mix = std::clamp(p.early_tap_mix, 0.0f, 1.0f);
    p.early_tap_decay = std::clamp(p.early_tap_decay, 0.0f, 1.0f);
    p.early_diff_stages = std::clamp(p.early_diff_stages, 0u, AllpassDiffuser<float>::max_stages);
    p.early_diff_delay_ms = std::clamp(p.early_diff_delay_ms, 10.0f, 95.0f);
    p.early_diff_mod_depth_ms = std::clamp(p.early_diff_mod_depth_ms, 0.0f, 2.4f);
    p.early_diff_mod_rate_hz = std::clamp(p.early_diff_mod_rate_hz, 0.0f, 5.0f);
    p.early_diff_feedback = std::clamp(p.early_diff_feedback, 0.0f, 0.95f);
    p.early_diff_drive_db = std::clamp(p.early_diff_drive_db, -12.0f, 12.0f);

    p.late_order = p.late_order > 0 ? 1u : 0u;
    p.late_delay_lines = std::clamp(p.late_delay_lines, 1u, LateRev::max_lines);
    p.late_delay_ms = std::clamp(p.late_delay_ms, 5.0f, 950.0f);
    p.late_delay_mod_depth_ms = std::clamp(p.late_delay_mod_depth_ms, 0.0f, 35.0f);
    p.late_delay_mod_rate_hz = std::clamp(p.late_delay_mod_rate_hz, 0.0f, 5.0f);
    p.late_delay_feedback = std::clamp(p.late_delay_feedback, 0.0f, 1.0f);
    p.late_diff_stages = std::clamp(p.late_diff_stages, 0u, AllpassDiffuser<double>::max_stages);
    p.late_diff_delay_ms = std::clamp(p.late_diff_delay_ms, 10.0f, 95.0f);
    p.late_diff_mod_depth_ms = std::clamp(p.late_diff_mod_depth_ms, 0.0f, 2.4f);
    p.late_diff_mod_rate_hz = std::clamp(p.late_diff_mod_rate_hz, 0.0f, 5.0f);
    p.late_diff_feedback = std::clamp(p.late_diff_feedback, 0.0f, 0.95f);
    p.late_diff_drive_db = std::clamp(p.late_diff_drive_db, -12.0f, 12.0f);

    p.late_ls_cutoff_hz = std::clamp(p.late_ls_cutoff_hz, 20.0f, nyq);
    p.late_ls_gain_db = std::clamp(p.late_ls_gain_db, -24.0f, 6.0f);
    p.late_hs_cutoff_hz = std::clamp(p.late_hs_cutoff_hz, 200.0f, nyq);
    p.late_hs_gain_db = std::clamp(p.late_hs_gain_db, -24.0f, 0.0f);
    p.late_hc_cutoff_hz = std::clamp(p.late_hc_cutoff_hz, 500.0f, nyq);

    p.seed_crossmix = std::clamp(p.seed_crossmix, 0.0f, 100.0f);

    const bool first = !rev->initialized;
    const AidadxAetherParams& prev = rev->cur;

    // Early multitap
    if (first || changed(p.early_tap_decay, prev.early_tap_decay)) {
        rev->early_multitap_l.set_decay(p.early_tap_decay);
        rev->early_multitap_r.set_decay(p.early_tap_decay);
    }
    if (first || changed(p.seed_crossmix, prev.seed_crossmix)) {
        const float cm = p.seed_crossmix * 0.005f;
        rev->early_multitap_l.set_seed_crossmix(1.0f - cm);
        rev->early_multitap_r.set_seed_crossmix(cm);
        rev->early_diff_l.set_seed_crossmix(1.0f - cm);
        rev->early_diff_r.set_seed_crossmix(cm);
        rev->late_l.set_seed_crossmix(1.0f - cm);
        rev->late_r.set_seed_crossmix(cm);
    }
    if (first || p.tap_seed != prev.tap_seed) {
        rev->early_multitap_l.set_seed(p.tap_seed);
        rev->early_multitap_r.set_seed(p.tap_seed);
    }

    // Early diffuser
    if (first || changed(p.early_diff_drive_db, prev.early_diff_drive_db)) {
        const float drive = (p.early_diff_drive_db <= -11.99f) ? 0.0f : db_to_gain(p.early_diff_drive_db);
        rev->early_diff_l.set_drive(drive);
        rev->early_diff_r.set_drive(drive);
    }
    if (first || changed(p.early_diff_delay_ms, prev.early_diff_delay_ms)) {
        const float d = sr * p.early_diff_delay_ms * 0.001f;
        rev->early_diff_l.set_delay(d);
        rev->early_diff_r.set_delay(d);
    }
    if (first || changed(p.early_diff_mod_depth_ms, prev.early_diff_mod_depth_ms)) {
        const float md = sr * p.early_diff_mod_depth_ms * 0.001f;
        rev->early_diff_l.set_mod_depth(md);
        rev->early_diff_r.set_mod_depth(md);
    }
    if (first || changed(p.early_diff_mod_rate_hz, prev.early_diff_mod_rate_hz)) {
        const float mr = p.early_diff_mod_rate_hz / sr;
        rev->early_diff_l.set_mod_rate(mr);
        rev->early_diff_r.set_mod_rate(mr);
    }
    if (first || p.early_diff_seed != prev.early_diff_seed) {
        rev->early_diff_l.set_seed(p.early_diff_seed);
        rev->early_diff_r.set_seed(p.early_diff_seed);
    }

    // Late tank
    if (first || p.late_delay_lines != prev.late_delay_lines) {
        rev->late_l.set_delay_lines(p.late_delay_lines);
        rev->late_r.set_delay_lines(p.late_delay_lines);
    }
    const bool late_delay_changed = first || changed(p.late_delay_ms, prev.late_delay_ms);
    if (late_delay_changed) {
        const float d = sr * p.late_delay_ms * 0.001f;
        rev->late_l.set_delay(d);
        rev->late_r.set_delay(d);
    }
    if (first || changed(p.late_delay_mod_depth_ms, prev.late_delay_mod_depth_ms)) {
        const float md = sr * p.late_delay_mod_depth_ms * 0.001f;
        rev->late_l.set_delay_mod_depth(md);
        rev->late_r.set_delay_mod_depth(md);
    }
    if (first || changed(p.late_delay_mod_rate_hz, prev.late_delay_mod_rate_hz)) {
        const float mr = p.late_delay_mod_rate_hz / sr;
        rev->late_l.set_delay_mod_rate(mr);
        rev->late_r.set_delay_mod_rate(mr);
    }
    if (first || p.delay_seed != prev.delay_seed) {
        rev->late_l.set_delay_seed(p.delay_seed);
        rev->late_r.set_delay_seed(p.delay_seed);
    }
    if (first || late_delay_changed || p.delay_seed != prev.delay_seed ||
        changed(p.seed_crossmix, prev.seed_crossmix) ||
        changed(p.late_delay_feedback, prev.late_delay_feedback)) {
        rev->late_l.set_delay_feedback(p.late_delay_feedback);
        rev->late_r.set_delay_feedback(p.late_delay_feedback);
    }

    // Late diffuser
    if (first || changed(p.late_diff_drive_db, prev.late_diff_drive_db)) {
        const float drive = (p.late_diff_drive_db <= -11.99f) ? 0.0f : db_to_gain(p.late_diff_drive_db);
        rev->late_l.set_diffusion_drive(drive);
        rev->late_r.set_diffusion_drive(drive);
    }
    if (first || changed(p.late_diff_delay_ms, prev.late_diff_delay_ms)) {
        const float d = sr * p.late_diff_delay_ms * 0.001f;
        rev->late_l.set_diffusion_delay(d);
        rev->late_r.set_diffusion_delay(d);
    }
    if (first || changed(p.late_diff_mod_depth_ms, prev.late_diff_mod_depth_ms)) {
        const float md = sr * p.late_diff_mod_depth_ms * 0.001f;
        rev->late_l.set_diffusion_mod_depth(md);
        rev->late_r.set_diffusion_mod_depth(md);
    }
    if (first || changed(p.late_diff_mod_rate_hz, prev.late_diff_mod_rate_hz)) {
        const float mr = p.late_diff_mod_rate_hz / sr;
        rev->late_l.set_diffusion_mod_rate(mr);
        rev->late_r.set_diffusion_mod_rate(mr);
    }
    if (first || p.late_diff_seed != prev.late_diff_seed) {
        rev->late_l.set_diffusion_seed(p.late_diff_seed);
        rev->late_r.set_diffusion_seed(p.late_diff_seed);
    }

    // Late damping filters
    if (first || changed(p.late_ls_cutoff_hz, prev.late_ls_cutoff_hz, 0.05f)) {
        rev->late_l.set_low_shelf_cutoff(p.late_ls_cutoff_hz);
        rev->late_r.set_low_shelf_cutoff(p.late_ls_cutoff_hz);
    }
    if (first || changed(p.late_ls_gain_db, prev.late_ls_gain_db, 1.0e-4f)) {
        const float g = db_to_gain(p.late_ls_gain_db);
        rev->late_l.set_low_shelf_gain(g);
        rev->late_r.set_low_shelf_gain(g);
    }
    if (first || changed(p.late_hs_cutoff_hz, prev.late_hs_cutoff_hz, 0.05f)) {
        rev->late_l.set_high_shelf_cutoff(p.late_hs_cutoff_hz);
        rev->late_r.set_high_shelf_cutoff(p.late_hs_cutoff_hz);
    }
    if (first || changed(p.late_hs_gain_db, prev.late_hs_gain_db, 1.0e-4f)) {
        const float g = db_to_gain(p.late_hs_gain_db);
        rev->late_l.set_high_shelf_gain(g);
        rev->late_r.set_high_shelf_gain(g);
    }
    if (first || changed(p.late_hc_cutoff_hz, prev.late_hc_cutoff_hz, 0.05f)) {
        rev->late_l.set_high_cut_cutoff(p.late_hc_cutoff_hz);
        rev->late_r.set_high_cut_cutoff(p.late_hc_cutoff_hz);
    }

    rev->cur = p;
    rev->initialized = true;
}

void aidadx_aether_process(
    AidadxAetherReverb* rev,
    const float* in_l,
    const float* in_r,
    float* out_l,
    float* out_r,
    float* early_out_l,
    float* early_out_r,
    size_t n_samples
) noexcept {
    if (!rev || !in_l || !in_r || !out_l || !out_r || n_samples == 0) return;

    const AidadxAetherParams& p = rev->cur;
    const float sr = rev->sample_rate;
    const float tap_len = std::max(1.0f, p.early_tap_length_ms * 0.001f * sr);
    const float tap_mix = p.early_tap_mix;

    AllpassDiffuser<float>::PushInfo early_diff_info{};
    early_diff_info.stages = p.early_diff_stages;
    early_diff_info.feedback = p.early_diff_feedback;
    early_diff_info.interpolate = true;

    Delayline::PushInfo late_info{};
    late_info.order = p.late_order == 0 ? Delayline::Order::pre : Delayline::Order::post;
    late_info.diffuser_info.stages = p.late_diff_stages;
    late_info.diffuser_info.feedback = p.late_diff_feedback;
    late_info.diffuser_info.interpolate = p.interpolate != 0;
    late_info.damping_info.ls_enable = p.late_ls_enable != 0;
    late_info.damping_info.hs_enable = p.late_hs_enable != 0;
    late_info.damping_info.hc_enable = p.late_hc_enable != 0;

    for (size_t i = 0; i < n_samples; ++i) {
        float el = in_l[i];
        float er = in_r[i];

        if (tap_mix > 0.0001f) {
            const float mt_l = rev->early_multitap_l.push(el, p.early_taps, tap_len);
            const float mt_r = rev->early_multitap_r.push(er, p.early_taps, tap_len);
            el += tap_mix * (mt_l - el);
            er += tap_mix * (mt_r - er);
        }

        if (early_diff_info.stages > 0) {
            el = rev->early_diff_l.push(el, early_diff_info);
            er = rev->early_diff_r.push(er, early_diff_info);
        }

        el = flush_denormal(el);
        er = flush_denormal(er);
        if (early_out_l) early_out_l[i] = el;
        if (early_out_r) early_out_r[i] = er;

        const float ll = flush_denormal(rev->late_l.push(el, late_info));
        const float lr = flush_denormal(rev->late_r.push(er, late_info));

        out_l[i] = flush_denormal(p.early_level * el + p.late_level * ll);
        out_r[i] = flush_denormal(p.early_level * er + p.late_level * lr);
    }
}

}  // extern "C"
