// C ABI wrapper around the MIT-licensed Kiwooky/NHE-Taj-Mahal C++ stereo DSP
// (https://github.com/Kiwooky/NHE-Taj-Mahal, Copyright (c) 2026 New Horizon Electronics).
// Pure C++17 with zero DPF/LV2 dependencies; RT-safe `process` and `clear` (zero allocations).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <new>
#include <vector>

namespace {

constexpr double kMaxSampleRate = 384000.0;
constexpr double kRefRate = 29761.0;  // Dattorro reference rate
constexpr float kInLen[4] = {142.0f, 107.0f, 379.0f, 277.0f};

inline float flush_denormal(float x) noexcept {
    return (std::fabs(x) < 1.0e-18f) ? 0.0f : x;
}

inline uint32_t nextPow2(uint32_t v) noexcept {
    uint32_t p = 1;
    while (p < v) p <<= 1;
    return p;
}

inline float onePoleCoef(float hz, float sr) noexcept {
    return 1.0f - std::exp(-2.0f * 3.14159265f * hz / sr);
}

// 16-bit rounding, like a fixed-point DSP writing to its delay memory.
inline float trunc16(float x) noexcept {
    const float s = std::clamp(x, -16.0f, 16.0f) * 32768.0f;
    return static_cast<float>(static_cast<int32_t>(s + (s >= 0.0f ? 0.5f : -0.5f))) *
           (1.0f / 32768.0f);
}

// Cheap sine for slow modulation LFOs, phase in [0, 1).
inline float fastSin(float ph) noexcept {
    const float x = ph * 2.0f - 1.0f;
    return -4.0f * x * (1.0f - std::fabs(x));
}

// Soft clipper, rational tanh approximation (accurate for |x| < 3).
inline float softClip(float x) noexcept {
    if (x > 3.0f) return 1.0f;
    if (x < -3.0f) return -1.0f;
    const float x2 = x * x;
    return x * (27.0f + x2) / (27.0f + 9.0f * x2);
}

struct DelayLine {
    std::vector<float> buf;
    uint32_t mask = 0;
    uint32_t pos = 0;

    void init(uint32_t maxLen) {
        const uint32_t size = nextPow2(maxLen + 8);
        buf.assign(size, 0.0f);
        mask = size - 1;
        pos = 0;
    }

    void clear() noexcept {
        std::fill(buf.begin(), buf.end(), 0.0f);
        pos = 0;
    }

    inline float tap(uint32_t d) const noexcept {
        return buf[(pos - d) & mask];
    }

    inline float tapFrac(float d) const noexcept {
        const float clamped = std::max(d, 0.0f);
        const uint32_t i = static_cast<uint32_t>(clamped);
        const float f = clamped - static_cast<float>(i);
        const float a = buf[(pos - i) & mask];
        const float b = buf[(pos - i - 1) & mask];
        return a + (b - a) * f;
    }

    inline void write(float x) noexcept {
        buf[pos & mask] = flush_denormal(x);
        ++pos;
    }
};

struct Allpass {
    DelayLine dl;

    inline float process(float x, float len, float g) noexcept {
        const float d = dl.tapFrac(len);
        const float w = flush_denormal(x + g * d);
        dl.write(w);
        return flush_denormal(d - g * w);
    }

    inline float processInt(float x, uint32_t len, float g) noexcept {
        const float d = dl.tap(len);
        const float w = flush_denormal(x + g * d);
        dl.write(w);
        return flush_denormal(d - g * w);
    }
};

}  // namespace

extern "C" {

struct AidadxTajMahalParams {
    float decay_s;          // physical RT60 in seconds (0.2 .. 70.0)
    float diffusion;        // 0.0 .. 1.0 (maps to Taj Mahal 0..9 diffusion)
    float chorus_speed_hz;  // 0.05 .. 10.0 Hz
    float chorus_depth;     // 0.0 .. 1.0
    float chorus_feedback;  // 0.0 .. 0.95
    float damp_hz;          // tank damping LPF cutoff Hz (1000 .. 20000)
    float bw_hz;            // input bandwidth LPF cutoff Hz (2000 .. 20000)
    float freeze_mix;       // 0.0 .. 1.0
    uint8_t vintage;        // 0 = clean float, 1 = 16-bit trunc + 1% THD soft-clip
};

struct AidadxTajMahalReverb {
    float sr = 48000.0f;
    float k = 48000.0f / static_cast<float>(kRefRate);

    DelayLine chorus_l;
    DelayLine chorus_r;
    Allpass in_l[4];
    Allpass in_r[4];
    Allpass ap_a1, ap_b1, ap_a2, ap_b2;
    DelayLine dl_a1, dl_b1, dl_a2, dl_b2;

    float bw_l = 0.0f, bw_r = 0.0f;
    float damp_a = 0.0f, damp_b = 0.0f;
    float bw_coef = 0.5f, damp_coef = 0.5f;
    float last_bw_hz = -1.0f, last_damp_hz = -1.0f;
    float lfo_phase = 0.0f;
    float mod_phase_a = 0.0f;
    float mod_phase_b = 0.25f;

    AidadxTajMahalParams cur{};

    explicit AidadxTajMahalReverb(float sample_rate) {
        sr = std::clamp(sample_rate, 8000.0f, static_cast<float>(kMaxSampleRate));
        k = sr / static_cast<float>(kRefRate);
        const uint32_t mod = static_cast<uint32_t>(32.0 * static_cast<double>(k)) + 8;

        chorus_l.init(static_cast<uint32_t>(0.030 * static_cast<double>(sr)));
        chorus_r.init(static_cast<uint32_t>(0.030 * static_cast<double>(sr)));

        for (int i = 0; i < 4; ++i) {
            in_l[i].dl.init(static_cast<uint32_t>(static_cast<double>(kInLen[i]) * k));
            in_r[i].dl.init(static_cast<uint32_t>(static_cast<double>(kInLen[i]) * k));
        }
        ap_a1.dl.init(static_cast<uint32_t>(672.0 * k) + mod);
        ap_b1.dl.init(static_cast<uint32_t>(908.0 * k) + mod);
        dl_a1.init(static_cast<uint32_t>(4453.0 * k));
        dl_b1.init(static_cast<uint32_t>(4217.0 * k));
        ap_a2.dl.init(static_cast<uint32_t>(1800.0 * k));
        ap_b2.dl.init(static_cast<uint32_t>(2656.0 * k));
        dl_a2.init(static_cast<uint32_t>(3720.0 * k));
        dl_b2.init(static_cast<uint32_t>(3163.0 * k));

        cur.decay_s = 2.2f;
        cur.diffusion = 0.85f;
        cur.chorus_speed_hz = 1.6f;
        cur.chorus_depth = 0.31f;
        cur.chorus_feedback = 0.20f;
        cur.damp_hz = 5000.0f;
        cur.bw_hz = 9000.0f;
        cur.freeze_mix = 0.0f;
        cur.vintage = 1;
        update_filter_coefs();
    }

    void update_filter_coefs() noexcept {
        const float nyq = 0.45f * sr;
        const float bw_hz = std::clamp(cur.bw_hz, 500.0f, nyq);
        const float damp_hz = std::clamp(cur.damp_hz, 500.0f, nyq);
        if (std::abs(bw_hz - last_bw_hz) > 0.5f) {
            last_bw_hz = bw_hz;
            bw_coef = onePoleCoef(bw_hz, sr);
        }
        if (std::abs(damp_hz - last_damp_hz) > 0.5f) {
            last_damp_hz = damp_hz;
            damp_coef = onePoleCoef(damp_hz, sr);
        }
    }

    void clear() noexcept {
        chorus_l.clear();
        chorus_r.clear();
        for (int i = 0; i < 4; ++i) {
            in_l[i].dl.clear();
            in_r[i].dl.clear();
        }
        ap_a1.dl.clear();
        ap_b1.dl.clear();
        ap_a2.dl.clear();
        ap_b2.dl.clear();
        dl_a1.clear();
        dl_b1.clear();
        dl_a2.clear();
        dl_b2.clear();
        bw_l = bw_r = damp_a = damp_b = 0.0f;
        lfo_phase = 0.0f;
        mod_phase_a = 0.0f;
        mod_phase_b = 0.25f;
    }
};

AidadxTajMahalReverb* aidadx_tajmahal_create(float sample_rate) noexcept {
    const float sr = (std::isfinite(sample_rate) && sample_rate > 0.0f)
                         ? std::clamp(sample_rate, 8000.0f, static_cast<float>(kMaxSampleRate))
                         : 48000.0f;
    return new (std::nothrow) AidadxTajMahalReverb(sr);
}

void aidadx_tajmahal_destroy(AidadxTajMahalReverb* rev) noexcept {
    delete rev;
}

void aidadx_tajmahal_clear(AidadxTajMahalReverb* rev) noexcept {
    if (rev) rev->clear();
}

void aidadx_tajmahal_set_params(
    AidadxTajMahalReverb* rev,
    const AidadxTajMahalParams* in_p
) noexcept {
    if (!rev || !in_p) return;
    rev->cur.decay_s = std::clamp(in_p->decay_s, 0.2f, 70.0f);
    rev->cur.diffusion = std::clamp(in_p->diffusion, 0.0f, 1.0f);
    rev->cur.chorus_speed_hz = std::clamp(in_p->chorus_speed_hz, 0.05f, 10.0f);
    rev->cur.chorus_depth = std::clamp(in_p->chorus_depth, 0.0f, 1.0f);
    rev->cur.chorus_feedback = std::clamp(in_p->chorus_feedback, 0.0f, 0.95f);
    rev->cur.damp_hz = in_p->damp_hz;
    rev->cur.bw_hz = in_p->bw_hz;
    rev->cur.freeze_mix = std::clamp(in_p->freeze_mix, 0.0f, 1.0f);
    rev->cur.vintage = in_p->vintage ? 1 : 0;
    rev->update_filter_coefs();
}

void aidadx_tajmahal_process(
    AidadxTajMahalReverb* rev,
    const float* in_l,
    const float* in_r,
    float* out_l,
    float* out_r,
    size_t n_samples
) noexcept {
    if (!rev || !in_l || !in_r || !out_l || !out_r || n_samples == 0) return;

    const float sr = rev->sr;
    const float k = rev->k;
    const AidadxTajMahalParams& p = rev->cur;

    // Exact physical RT60 feedback gain for Dattorro figure-eight loop (21589 ref samples).
    const float loop_t = 21589.0f / static_cast<float>(kRefRate);
    float base_g = std::pow(10.0f, -3.0f * loop_t / (4.0f * p.decay_s));
    if (base_g > 0.99985f) base_g = 0.99985f;
    const float g = base_g + p.freeze_mix * (1.0f - base_g);
    const bool freeze_active = p.freeze_mix > 0.5f;

    const float diff = p.diffusion;
    const float gin1 = 0.75f * diff;
    const float gin2 = 0.625f * diff;
    const float gdd1 = 0.35f + 0.35f * diff;
    const float gdd2 = 0.5f;

    const float lfo_inc = p.chorus_speed_hz / sr;
    const float ch_base = 0.008f * sr;
    const float ch_dep = 0.004f * sr * p.chorus_depth;
    const float ch_fb = p.chorus_feedback;
    const bool vintage = p.vintage != 0;

    const float mod_exc = freeze_active ? 0.0f : (16.0f * k);
    const float mod_in_a = 0.5f / sr;
    const float mod_in_b = 0.7f / sr;

    const uint32_t len_in[4] = {
        std::max<uint32_t>(1u, static_cast<uint32_t>(kInLen[0] * k)),
        std::max<uint32_t>(1u, static_cast<uint32_t>(kInLen[1] * k)),
        std::max<uint32_t>(1u, static_cast<uint32_t>(kInLen[2] * k)),
        std::max<uint32_t>(1u, static_cast<uint32_t>(kInLen[3] * k)),
    };
    const float len_a1 = 672.0f * k;
    const float len_b1 = 908.0f * k;
    const uint32_t d_a1 = std::max<uint32_t>(1u, static_cast<uint32_t>(4453.0f * k));
    const uint32_t d_b1 = std::max<uint32_t>(1u, static_cast<uint32_t>(4217.0f * k));
    const uint32_t len_a2 = std::max<uint32_t>(1u, static_cast<uint32_t>(1800.0f * k));
    const uint32_t len_b2 = std::max<uint32_t>(1u, static_cast<uint32_t>(2656.0f * k));
    const uint32_t d_a2 = std::max<uint32_t>(1u, static_cast<uint32_t>(3720.0f * k));
    const uint32_t d_b2 = std::max<uint32_t>(1u, static_cast<uint32_t>(3163.0f * k));

    const float bw_coef = rev->bw_coef;
    const float damp_coef = freeze_active ? 1.0f : rev->damp_coef;

    const uint32_t t_b1_266  = static_cast<uint32_t>(266.0f * k) + 1;
    const uint32_t t_b1_2974 = static_cast<uint32_t>(2974.0f * k) + 1;
    const uint32_t t_b2_1913 = static_cast<uint32_t>(1913.0f * k) + 1;
    const uint32_t t_db2_1996 = static_cast<uint32_t>(1996.0f * k) + 1;
    const uint32_t t_a1_1990 = static_cast<uint32_t>(1990.0f * k) + 1;
    const uint32_t t_a2_187  = static_cast<uint32_t>(187.0f * k) + 1;
    const uint32_t t_da2_1066 = static_cast<uint32_t>(1066.0f * k) + 1;

    const uint32_t t_a1_353  = static_cast<uint32_t>(353.0f * k) + 1;
    const uint32_t t_a1_3627 = static_cast<uint32_t>(3627.0f * k) + 1;
    const uint32_t t_a2_1228 = static_cast<uint32_t>(1228.0f * k) + 1;
    const uint32_t t_da2_2673 = static_cast<uint32_t>(2673.0f * k) + 1;
    const uint32_t t_b1_2111 = static_cast<uint32_t>(2111.0f * k) + 1;
    const uint32_t t_b2_335  = static_cast<uint32_t>(335.0f * k) + 1;
    const uint32_t t_db2_121 = static_cast<uint32_t>(121.0f * k) + 1;

    for (size_t i = 0; i < n_samples; ++i) {
        const float xr_l = in_l[i];
        const float xr_r = in_r[i];

        // Stereo chorus: triangle LFO, taps 180 deg apart.
        rev->lfo_phase += lfo_inc;
        if (rev->lfo_phase >= 1.0f) rev->lfo_phase -= 1.0f;
        const float tri_l = 4.0f * std::fabs(rev->lfo_phase - 0.5f) - 1.0f;
        const float tri_r = -tri_l;

        const float c_l = rev->chorus_l.tapFrac(ch_base + ch_dep * tri_l);
        const float c_r = rev->chorus_r.tapFrac(ch_base + ch_dep * tri_r);
        const float c_rf = rev->chorus_r.tapFrac(ch_base + ch_dep * tri_l);
        rev->chorus_l.write(xr_l + ch_fb * c_l);
        rev->chorus_r.write(xr_r + ch_fb * c_rf);
        const float ch_l = 0.5f * (xr_l + c_l);
        const float ch_r = 0.5f * (xr_r + c_r);

        // Input bandwidth + 4-stage stereo diffusers.
        rev->bw_l = flush_denormal(rev->bw_l + bw_coef * (ch_l - rev->bw_l));
        rev->bw_r = flush_denormal(rev->bw_r + bw_coef * (ch_r - rev->bw_r));
        float p_l = rev->bw_l;
        float p_r = rev->bw_r;
        p_l = rev->in_l[0].processInt(p_l, len_in[0], gin1);
        p_l = rev->in_l[1].processInt(p_l, len_in[1], gin1);
        p_l = rev->in_l[2].processInt(p_l, len_in[2], gin2);
        p_l = rev->in_l[3].processInt(p_l, len_in[3], gin2);
        p_r = rev->in_r[0].processInt(p_r, len_in[0], gin1);
        p_r = rev->in_r[1].processInt(p_r, len_in[1], gin1);
        p_r = rev->in_r[2].processInt(p_r, len_in[2], gin2);
        p_r = rev->in_r[3].processInt(p_r, len_in[3], gin2);

        // Figure-eight Dattorro tank.
        rev->mod_phase_a += mod_in_a;
        if (rev->mod_phase_a >= 1.0f) rev->mod_phase_a -= 1.0f;
        rev->mod_phase_b += mod_in_b;
        if (rev->mod_phase_b >= 1.0f) rev->mod_phase_b -= 1.0f;
        const float m_a = mod_exc * (1.0f + fastSin(rev->mod_phase_a));
        const float m_b = mod_exc * (1.0f + fastSin(rev->mod_phase_b));

        const float fb_to_a = rev->dl_b2.tap(d_b2) * g;
        const float fb_to_b = rev->dl_a2.tap(d_a2) * g;

        // Half A
        float a = rev->ap_a1.process(p_l + fb_to_a, len_a1 + m_a, -gdd1);
        rev->dl_a1.write((vintage && !freeze_active) ? trunc16(a) : a);
        a = rev->dl_a1.tap(d_a1);
        rev->damp_a = flush_denormal(rev->damp_a + damp_coef * (a - rev->damp_a));
        a = rev->ap_a2.processInt(rev->damp_a * g, len_a2, gdd2);
        rev->dl_a2.write((vintage && !freeze_active) ? trunc16(a) : a);

        // Half B
        float b = rev->ap_b1.process(p_r + fb_to_b, len_b1 + m_b, -gdd1);
        rev->dl_b1.write((vintage && !freeze_active) ? trunc16(b) : b);
        b = rev->dl_b1.tap(d_b1);
        rev->damp_b = flush_denormal(rev->damp_b + damp_coef * (b - rev->damp_b));
        b = rev->ap_b2.processInt(rev->damp_b * g, len_b2, gdd2);
        rev->dl_b2.write((vintage && !freeze_active) ? trunc16(b) : b);

        // Output taps (Dattorro 1997)
        float wl = rev->dl_b1.tap(t_b1_266) + rev->dl_b1.tap(t_b1_2974)
                 - rev->ap_b2.dl.tap(t_b2_1913) + rev->dl_b2.tap(t_db2_1996)
                 - rev->dl_a1.tap(t_a1_1990) - rev->ap_a2.dl.tap(t_a2_187)
                 - rev->dl_a2.tap(t_da2_1066);
        float wr = rev->dl_a1.tap(t_a1_353) + rev->dl_a1.tap(t_a1_3627)
                 - rev->ap_a2.dl.tap(t_a2_1228) + rev->dl_a2.tap(t_da2_2673)
                 - rev->dl_b1.tap(t_b1_2111) - rev->ap_b2.dl.tap(t_b2_335)
                 - rev->dl_b2.tap(t_db2_121);
        wl *= 0.65f;
        wr *= 0.65f;

        if (vintage) {
            wl = softClip(0.35f * wl) / 0.35f;
            wr = softClip(0.35f * wr) / 0.35f;
        }

        out_l[i] = flush_denormal(wl);
        out_r[i] = flush_denormal(wr);
    }
}

}  // extern "C"
