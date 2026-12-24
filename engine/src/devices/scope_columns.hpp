// Scrolling scope of a device: three values per column (two peaks and a signed
// value, each the largest magnitude in the column), 750 columns a second, which
// is 64 samples at 48 kHz. Each analysis frame is the column count so far (two
// floats: count >> 20 and count & 0xFFFFF) and then the newest 256 columns,
// oldest first, 3 floats each; the panel (devices_ui/gain_scope.rs) merges
// frames by that count.
#pragma once

#include "builtin.hpp"

#include <algorithm>
#include <cmath>
#include <cstdint>

namespace dstudio {

class ScopeColumns {
public:
    static constexpr uint32_t kWindow = 256; // columns per frame (341 ms)
    static constexpr uint32_t kCapacity = 2 + 3 * kWindow;

    void prepare(double sample_rate) noexcept { length_ = sample_rate / 750.0; }

    void reset() noexcept {
        peak_a_ = peak_b_ = value_ = 0.0f;
        fraction_ = 0.0;
        begin_column();
    }

    // One sample.
    void add(float peak_a, float peak_b, float value) noexcept {
        peak_a_ = std::max(peak_a_, peak_a);
        peak_b_ = std::max(peak_b_, peak_b);
        if (std::fabs(value) > std::fabs(value_)) value_ = value;
        if (--left_ == 0) end_column();
    }

    // Hands the panel the newest columns, if there are any since last time.
    void publish(AnalysisChannel& a) noexcept {
        if (total_ == published_) return;
        const uint64_t n = std::min<uint64_t>(total_, kWindow);
        float* f = a.begin();
        f[0] = static_cast<float>(total_ >> 20);
        f[1] = static_cast<float>(total_ & 0xFFFFFu);
        for (uint64_t k = 0; k < n; ++k) {
            const float* c = columns_ + 3 * ((total_ - n + k) % kWindow);
            std::copy(c, c + 3, f + 2 + 3 * k);
        }
        a.publish(static_cast<uint32_t>(2 + 3 * n));
        published_ = total_;
    }

private:
    void begin_column() noexcept {
        const double len = length_ + fraction_;
        left_ = std::max<uint32_t>(1, static_cast<uint32_t>(len));
        fraction_ = len - left_;
    }

    void end_column() noexcept {
        float* c = columns_ + 3 * (total_ % kWindow);
        c[0] = peak_a_, c[1] = peak_b_, c[2] = std::fabs(value_) < 1e-6f ? 0.0f : value_;
        ++total_;
        peak_a_ = peak_b_ = value_ = 0.0f;
        begin_column();
    }

    double length_ = 64.0, fraction_ = 0.0;
    uint32_t left_ = 64;
    float peak_a_ = 0.0f, peak_b_ = 0.0f, value_ = 0.0f;
    float columns_[3 * kWindow] = {};
    uint64_t total_ = 0, published_ = 0;
};

} // namespace dstudio
