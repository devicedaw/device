// De-Noiser: a linked-stereo spectral gate. Parameters in the order of
// dstudio_core::builtin::denoiser (checked by a Rust test).
//
// Frames (dsp::StereoStft) of 1024 points at 48 kHz: the length follows the
// sample rate so the resolution in Hz stays put. Per frame:
//   level     per-bin power, the louder of L / R, in dB where a full-scale
//             sine reads 0 dB (the scale of the panel's spectrum and
//             threshold axis)
//   Smoothing a forward-backward one-pole across bins averages each bin's
//             power with its neighbours before the decision (0 % = none):
//             noise bins decide together, which tames musical noise, and the
//             skirts of a tone open with it
//   decision  the smoothed level, lightly smoothed over time as well, below
//             Threshold gets Reduction dB of cut; the cut fades in over the
//             6 dB below the threshold (smoothstep), no hard edge
//   timing    per-bin attack (gain rising: the band opens) and release
//             (gain falling: the band closes)
//   mix       the mask is pulled toward unity: 1 - mix * (1 - g), so the dry
//             path is the same STFT and stays phase aligned
//   Listen    the mask is turned round (1 - g): only what is taken out is heard
// Latency: N samples (1024 at 48 kHz), reported for delay compensation.
// Readouts: applied reduction (dB, <= 0, power weighted over the spectrum),
// then the input spectrum bands.
#include "builtin.hpp"
#include "dsp.hpp"
#include "spectral.hpp"

#include <algorithm>
#include <cmath>
#include <vector>

namespace dstudio {

namespace {

enum Param : uint32_t { kThreshold, kReduction, kSmoothing, kAttack, kRelease, kMix, kListen, kParamCount };
constexpr const char* kParamIds[kParamCount] = {"threshold", "reduction", "frequency_smoothing", "attack", "release", "mix", "listen"};
constexpr float kDefaults[kParamCount] = {-40.0f, -20.0f, 50.0f, 5.0f, 50.0f, 100.0f, 0.0f};

constexpr uint32_t kReadoutCount = 1 + dsp::kSpectrumBands;
struct ReadoutIds {
    const char* ids[kReadoutCount];
    constexpr ReadoutIds() : ids{} {
        ids[0] = "reduction_db";
        for (uint32_t i = 0; i < dsp::kSpectrumBands; ++i) ids[1 + i] = dsp::kSpectrumIds[i];
    }
};
constexpr ReadoutIds kReadouts{};
struct IdleReadouts {
    float v[kReadoutCount];
    constexpr IdleReadouts() : v{} {
        for (uint32_t i = 1; i < kReadoutCount; ++i) v[i] = -120.0f;
    }
};
constexpr IdleReadouts kIdle{};

constexpr float kKneeDb = 6.0f;
constexpr float kLevelSmooth = 0.5f; // per-frame weight of the newest power

class DeNoiser final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t) override {
        sr_ = sample_rate;
        const uint32_t scale = dsp::pow2_at_least(static_cast<uint32_t>(std::max(1.0, std::round(sample_rate / 48000.0))));
        stft_.prepare(1024 * scale);
        bins_ = stft_.bins();
        level_.assign(bins_, 0.0f);
        target_.assign(bins_, 0.0f);
        gain_db_.assign(bins_, 0.0f);
        spectrum_.prepare(sr_);
        reset();
    }

    void reset() noexcept override {
        stft_.reset();
        std::fill(level_.begin(), level_.end(), 0.0f);
        std::fill(gain_db_.begin(), gain_db_.end(), 0.0f);
        reduction_db_ = 0.0f;
        mix_ = -1.0f;
        spectrum_.reset();
    }

    uint32_t latency() const noexcept override { return stft_.latency(); }

    void process(float* l, float* r, uint32_t n, const float* p, const BuiltinContext&, float* ro) noexcept override {
        threshold_ = std::clamp(p[kThreshold], -140.0f, 24.0f);
        reduction_ = std::clamp(p[kReduction], -120.0f, 0.0f);
        smoothing_ = std::clamp(p[kSmoothing], 0.0f, 100.0f) * 0.01f;
        const float frame_ms = 1000.0f * static_cast<float>(stft_.hop() / sr_);
        att_ = std::exp(-frame_ms / std::clamp(p[kAttack], 0.01f, 5000.0f));
        rel_ = std::exp(-frame_ms / std::clamp(p[kRelease], 0.1f, 50000.0f));
        mix_target_ = std::clamp(p[kMix], 0.0f, 100.0f) * 0.01f;
        listen_ = p[kListen] >= 0.5f;
        if (mix_ < 0.0f) mix_ = mix_target_;
        spectrum_.push(l, r, n);

        stft_.process(l, r, n, nullptr, nullptr, [this]() noexcept { frame(); });
        ro[0] = reduction_db_;
        spectrum_.write(ro + 1);
    }

private:
    void frame() noexcept {
        const float* r0 = stft_.re(0);
        const float* i0 = stft_.im(0);
        const float* r1 = stft_.re(1);
        const float* i1 = stft_.im(1);
        const float norm = stft_.level_norm();
        float* level = level_.data();
        float* target = target_.data();
        for (uint32_t k = 0; k < bins_; ++k)
            target[k] = std::max(r0[k] * r0[k] + i0[k] * i0[k], r1[k] * r1[k] + i1[k] * i1[k]) * norm;
        if (smoothing_ > 0.0f) {
            const float a = 0.92f * smoothing_;
            for (uint32_t k = 1; k < bins_; ++k) target[k] += a * (target[k - 1] - target[k]);
            for (uint32_t k = bins_ - 1; k-- > 0;) target[k] += a * (target[k + 1] - target[k]);
        }
        for (uint32_t k = 0; k < bins_; ++k) {
            level[k] += kLevelSmooth * (target[k] - level[k]);
            const float ldb = 10.0f * std::log10(level[k] + 1e-20f);
            float s = std::clamp((threshold_ - ldb) * (1.0f / kKneeDb), 0.0f, 1.0f);
            s = s * s * (3.0f - 2.0f * s);
            target[k] = reduction_ * s;
        }
        mix_ += 0.5f * (mix_target_ - mix_);
        if (std::fabs(mix_ - mix_target_) < 1e-4f) mix_ = mix_target_;
        double wsum = 0.0, psum = 0.0;
        float* gdb = gain_db_.data();
        for (uint32_t k = 0; k < bins_; ++k) {
            const float t = target[k];
            gdb[k] = t + (t > gdb[k] ? att_ : rel_) * (gdb[k] - t);
            const float g = 1.0f - mix_ * (1.0f - dsp::db_to_gain(gdb[k]));
            const float pw = r0[k] * r0[k] + i0[k] * i0[k] + r1[k] * r1[k] + i1[k] * i1[k];
            psum += static_cast<double>(pw);
            wsum += static_cast<double>(pw * g * g);
            target[k] = listen_ ? 1.0f - g : g;
        }
        reduction_db_ = psum > 1e-12 ? std::min(0.0f, static_cast<float>(10.0 * std::log10(wsum / psum + 1e-30))) : 0.0f;
        for (int c = 0; c < 2; ++c) {
            float* re = stft_.re(c);
            float* im = stft_.im(c);
            for (uint32_t k = 0; k < bins_; ++k) {
                re[k] *= target[k];
                im[k] *= target[k];
            }
        }
        for (uint32_t k = 0; k < bins_; ++k)
            if (level[k] < 1e-30f) level[k] = 0.0f;
    }

    double sr_ = 48000.0;
    uint32_t bins_ = 513;
    float threshold_ = -40.0f, reduction_ = -20.0f, smoothing_ = 0.5f, att_ = 0.0f, rel_ = 0.0f;
    float mix_ = -1.0f, mix_target_ = 1.0f, reduction_db_ = 0.0f;
    bool listen_ = false;
    dsp::StereoStft<> stft_;
    std::vector<float> level_, target_, gain_db_;
    dsp::SpectrumTap spectrum_;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<DeNoiser>(); }

} // namespace

extern const BuiltinDescriptor kDeNoiserDescriptor;
const BuiltinDescriptor kDeNoiserDescriptor{"denoiser", kParamIds, kReadouts.ids, &create, kIdle.v, kDefaults};

} // namespace dstudio
