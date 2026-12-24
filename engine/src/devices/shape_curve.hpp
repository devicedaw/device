// Drawn shapes and the band split of the tempo-synced shapers (Shaper, Ducker).
#pragma once

#include <algorithm>
#include <cmath>

namespace dstudio::dsp {

// A drawn shape: points (x, y) with an exponential bend per segment, evaluated the way the panel
// draws them (dstudio_core::builtin::shaper::segment).
struct ShapeCurve {
    static constexpr int kMaxPoints = 16;
    int n = 2;
    float x[kMaxPoints]{};
    float y[kMaxPoints]{};
    float k[kMaxPoints]{};   // signed bend exponent of the segment starting at the point
    float inv[kMaxPoints]{}; // 1 / (1 - e^-k), or 0 for a straight segment
    float span_inv[kMaxPoints]{};

    // points: how many are in use; q: x (0..1), y and bend (-100..100) of each. y is mapped to
    // 0..1 as (y + y_offset) * y_scale.
    void load(float points, const float* q, float y_offset = 0.0f, float y_scale = 0.01f) noexcept {
        n = std::clamp(static_cast<int>(std::lround(points)), 2, kMaxPoints);
        float prev = 0.0f;
        for (int i = 0; i < n; ++i, q += 3) {
            float xi = i == 0 ? 0.0f : i == n - 1 ? 1.0f : std::clamp(q[0], prev, 1.0f);
            if (!(xi >= prev)) xi = prev;
            prev = xi;
            x[i] = xi;
            y[i] = std::clamp((q[1] + y_offset) * y_scale, 0.0f, 1.0f);
            k[i] = std::clamp(q[2] * 0.01f, -1.0f, 1.0f) * 12.0f;
        }
        for (int i = 0; i + 1 < n; ++i) {
            if (y[i + 1] < y[i]) k[i] = -k[i];
            inv[i] = std::fabs(k[i]) < 1e-4f ? 0.0f : 1.0f / (1.0f - std::exp(-k[i]));
            const float span = x[i + 1] - x[i];
            span_inv[i] = span > 1e-6f ? 1.0f / span : 0.0f;
        }
    }

    float eval(float px) const noexcept {
        if (!(px > 0.0f)) return y[0];
        if (px >= 1.0f) return y[n - 1];
        int i = 0;
        while (i + 2 < n && px > x[i + 1]) ++i;
        if (span_inv[i] == 0.0f) return y[i + 1];
        const float t = std::clamp((px - x[i]) * span_inv[i], 0.0f, 1.0f);
        const float f = inv[i] == 0.0f ? t : (1.0f - std::exp(-k[i] * t)) * inv[i];
        return y[i] + (y[i + 1] - y[i]) * f;
    }
};

// Topology-preserving state-variable filter (one channel) with all three responses at once.
struct Svf3 {
    float s1 = 0.0f, s2 = 0.0f;
    // Low-, band- and high-pass outputs for g = tan(pi fc / fs), k = 1 / Q.
    void run(float x, float g, float k, float& lp, float& bp, float& hp) noexcept {
        const float a1 = 1.0f / (1.0f + g * (g + k));
        const float v3 = x - s2;
        const float v1 = a1 * (s1 + g * v3);
        const float v2 = s2 + g * v1;
        s1 = 2.0f * v1 - s1;
        s2 = 2.0f * v2 - s2;
        lp = v2;
        bp = v1;
        hp = x - k * v1 - v2;
    }
    void clear() noexcept { s1 = s2 = 0.0f; }
    void flush() noexcept {
        if (std::fabs(s1) < 1e-20f) s1 = 0.0f;
        if (std::fabs(s2) < 1e-20f) s2 = 0.0f;
    }
};

// Linkwitz-Riley 4th-order split (two Butterworth SVF stages per side).
struct Crossover {
    Svf3 lp[2], hp[2];
    void split(float x, float g, float& lo, float& hi) noexcept {
        constexpr float k = 1.41421356f;
        float a, b, c;
        lp[0].run(x, g, k, a, b, c);
        lp[1].run(a, g, k, lo, b, c);
        float d, e, f;
        hp[0].run(x, g, k, d, e, f);
        hp[1].run(f, g, k, d, e, hi);
    }
    void clear() noexcept {
        for (Svf3& s : lp) s.clear();
        for (Svf3& s : hp) s.clear();
    }
    void flush() noexcept {
        for (Svf3& s : lp) s.flush();
        for (Svf3& s : hp) s.flush();
    }
};

} // namespace dstudio::dsp
