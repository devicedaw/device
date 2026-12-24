// Carve: makes room for another track. Where that track is loud in the spectrum this one is turned
// down, and only there and only while it is. Parameters in the order of
// dstudio_core::builtin::carve (checked by a Rust test).
//
// Frames (dsp::StereoStft) of 2048 points at 48 kHz over this signal and the other track. Per frame:
//   other     the other track's power per bin, the louder of L / R, weighted by +3 dB an octave (the
//             ear's and music's own slope: a hi-hat counts beside a bass) and averaged over the
//             neighbouring bins, one octave wide at Focus 0 % and a twelfth at 100 %
//   need      how loud that is against the other track's loudest region: nothing for what lies
//             kSpanDb or more under it, everything from there up to the top quarter of that span.
//             A track that is close to silent asks for nothing
//   cut       need * Amount * Range, inside Low Limit .. High Limit (a sixth of an octave of slope)
//   timing    per bin, Speed: falling into the cut and rising out of it
//   Listen    only what is taken out is heard (1 - g)
// Latency: 2048 samples at 48 kHz, reported for delay compensation. The other track goes through the
// same frames, so a cut lands with the sound that asked for it.
// Readouts, for the panel: the input's spectrum, the other track's, and the cut (dB, <= 0) at the
// centre of each spectrum band.
#include "builtin.hpp"
#include "dsp.hpp"
#include "spectral.hpp"

#include <algorithm>
#include <cmath>
#include <string_view>
#include <vector>

namespace dstudio {

namespace {

enum Param : uint32_t { kAmount, kRange, kFocus, kLow, kHigh, kSpeed, kListen, kOutput, kSidechain, kParamCount };
constexpr const char* kParamIds[kParamCount] = {"amount", "range", "focus", "low_limit", "high_limit",
                                                "speed", "listen", "output", "sidechain"};
constexpr float kDefaults[kParamCount] = {50.0f, 12.0f, 50.0f, 20.0f, 20000.0f, 1.0f, 0.0f, 0.0f, 0.0f};

constexpr uint32_t kBands = dsp::kSpectrumBands;
constexpr uint32_t kReadoutCount = 3 * kBands;
// "spec_NN" (this sound), "other_NN", "cut_NN".
struct ReadoutIds {
    char text[2 * kBands][9];
    const char* ids[kReadoutCount];
    constexpr ReadoutIds() : text{}, ids{} {
        constexpr std::string_view kNames[2] = {"other_", "cut_"};
        for (uint32_t i = 0; i < kBands; ++i) ids[i] = dsp::kSpectrumIds[i];
        for (uint32_t s = 0; s < 2; ++s)
            for (uint32_t i = 0; i < kBands; ++i) {
                char* t = text[s * kBands + i];
                std::size_t len = 0;
                for (const char c : kNames[s]) t[len++] = c;
                t[len++] = static_cast<char>('0' + i / 10);
                t[len++] = static_cast<char>('0' + i % 10);
                ids[(s + 1) * kBands + i] = t;
            }
    }
    ReadoutIds(const ReadoutIds&) = delete;
    ReadoutIds& operator=(const ReadoutIds&) = delete;
};
constexpr ReadoutIds kReadouts{};
struct IdleReadouts {
    float v[kReadoutCount];
    constexpr IdleReadouts() : v{} {
        for (uint32_t i = 0; i < 2 * kBands; ++i) v[i] = -120.0f;
    }
};
constexpr IdleReadouts kIdle{};

constexpr float kSpanDb = 30.0f;       // below the loudest region by this: not in the way
constexpr float kSilenceDb = -66.0f;   // the loudest region this quiet: nothing to make room for
constexpr float kSilenceFadeDb = 12.0f;
constexpr float kPeakFall = 0.35f;     // seconds the loudest region is remembered for
constexpr float kAttackMs[3] = {8.0f, 25.0f, 90.0f};
constexpr float kReleaseMs[3] = {60.0f, 180.0f, 600.0f};

inline float smooth01(float x) noexcept {
    x = std::clamp(x, 0.0f, 1.0f);
    return x * x * (3.0f - 2.0f * x);
}

class Carve final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t) override {
        sr_ = sample_rate;
        const uint32_t scale = dsp::pow2_at_least(static_cast<uint32_t>(std::max(1.0, std::round(sample_rate / 48000.0))));
        stft_.prepare(2048 * scale);
        bins_ = stft_.bins();
        bin_hz_ = static_cast<float>(sample_rate / (2.0 * (bins_ - 1)));
        weight_.resize(bins_);
        for (uint32_t k = 0; k < bins_; ++k) weight_[k] = std::max(1.0f, static_cast<float>(k)) * bin_hz_ * 1e-3f;
        for (auto* v : {&spread_, &power_, &depth_, &cut_db_}) v->assign(bins_, 0.0f);
        for (uint32_t b = 0; b < kBands; ++b)
            band_bin_[b] = std::min(bins_ - 1, static_cast<uint32_t>(std::lround(dsp::spectrum_band_hz(b) / bin_hz_)));
        own_.prepare(sr_);
        other_.prepare(sr_);
        output_.prepare(sr_);
        reset();
    }

    void reset() noexcept override {
        stft_.reset();
        std::fill(cut_db_.begin(), cut_db_.end(), 0.0f);
        peak_db_ = -200.0f;
        focus_ = low_ = high_ = -1.0f;
        listen_mix_ = -1.0f;
        idle_ = true;
        own_.reset();
        other_.reset();
        output_.reset();
    }

    uint32_t latency() const noexcept override { return stft_.latency(); }

    void process(float* l, float* r, uint32_t n, const float* p, const BuiltinContext& ctx, float* ro) noexcept override {
        const float frame_s = static_cast<float>(stft_.hop() / sr_);
        const auto speed = static_cast<std::size_t>(std::clamp(p[kSpeed], 0.0f, 2.0f) + 0.5f);
        attack_ = std::exp(-1000.0f * frame_s / kAttackMs[speed]);
        release_ = std::exp(-1000.0f * frame_s / kReleaseMs[speed]);
        peak_fall_ = std::exp(-frame_s / kPeakFall);
        depth_db_ = -std::clamp(p[kAmount], 0.0f, 100.0f) * 0.01f * std::clamp(p[kRange], 0.0f, 48.0f);
        listen_ = p[kListen] >= 0.5f ? 1.0f : 0.0f;
        if (listen_mix_ < 0.0f) listen_mix_ = listen_;
        set_focus(std::clamp(p[kFocus], 0.0f, 100.0f) * 0.01f);
        set_limits(p[kLow], p[kHigh]);
        const bool keyed = p[kSidechain] >= 0.5f && ctx.sc_l != nullptr;
        const float* key_l = keyed ? ctx.sc_l : nullptr;
        const float* key_r = keyed ? ctx.sc_r : nullptr;
        own_.push(l, r, n);
        if (keyed) other_.push(key_l, key_r, n);
        else if (!idle_) other_.reset();
        keyed_ = keyed;
        stft_.process(l, r, n, key_l, key_r, [this]() noexcept { frame(); });
        output_.apply(l, r, n, p[kOutput]);
        own_.write(ro);
        other_.write(ro + kBands);
        for (uint32_t b = 0; b < kBands; ++b) ro[2 * kBands + b] = cut_db_[band_bin_[b]];
    }

private:
    // How far each bin's power spreads to its neighbours (one-pole coefficient, both ways).
    void set_focus(float focus) noexcept {
        if (focus == focus_) return;
        focus_ = focus;
        const float ratio = std::exp2(0.5f * std::exp2(-3.585f * focus)) - 1.0f; // 1 .. 1/12 octave
        for (uint32_t k = 0; k < bins_; ++k) spread_[k] = std::exp(-1.0f / std::max(0.2f, ratio * static_cast<float>(k)));
    }

    // Which bins may be cut (0 .. 1).
    void set_limits(float low, float high) noexcept {
        if (low == low_ && high == high_) return;
        low_ = low;
        high_ = high;
        constexpr float kSlope = 6.0f; // over a sixth of an octave
        for (uint32_t k = 0; k < bins_; ++k) {
            const float oct = std::log2(std::max(1.0f, static_cast<float>(k)) * bin_hz_);
            const float up = 1.0f + kSlope * (oct - std::log2(std::max(1.0f, low)));
            const float down = 1.0f + kSlope * (std::log2(std::max(1.0f, high)) - oct);
            depth_[k] = low <= 20.0f && down >= 1.0f ? 1.0f : smooth01(std::min(up, down));
        }
    }

    void frame() noexcept {
        listen_mix_ += 0.5f * (listen_ - listen_mix_);
        if (std::fabs(listen_ - listen_mix_) < 1e-3f) listen_mix_ = listen_;
        float* target = power_.data();
        // Nothing to make room for and every bin back at rest: the frame passes as it is.
        if (!keyed_ && idle_ && listen_mix_ == 0.0f) return;
        if (keyed_) need(target);
        else std::fill(target, target + bins_, 0.0f);
        float deepest = 0.0f;
        float* cut = cut_db_.data();
        for (uint32_t k = 0; k < bins_; ++k) {
            const float t = target[k];
            cut[k] = t + (t < cut[k] ? attack_ : release_) * (cut[k] - t);
            deepest = std::min(deepest, cut[k]);
        }
        idle_ = !keyed_ && deepest > -0.01f;
        if (idle_) std::fill(cut, cut + bins_, 0.0f);
        for (uint32_t k = 0; k < bins_; ++k) {
            const float g = dsp::db_to_gain(cut[k]);
            target[k] = g + listen_mix_ * (1.0f - 2.0f * g);
        }
        for (int c = 0; c < 2; ++c) {
            float* re = stft_.re(c);
            float* im = stft_.im(c);
            for (uint32_t k = 0; k < bins_; ++k) {
                re[k] *= target[k];
                im[k] *= target[k];
            }
        }
    }

    // The cut (dB) the other track asks for in each bin.
    void need(float* out) noexcept {
        const float* r0 = stft_.re(2);
        const float* i0 = stft_.im(2);
        const float* r1 = stft_.re(3);
        const float* i1 = stft_.im(3);
        const float norm = stft_.level_norm();
        for (uint32_t k = 0; k < bins_; ++k)
            out[k] = std::max(r0[k] * r0[k] + i0[k] * i0[k], r1[k] * r1[k] + i1[k] * i1[k]) * norm * weight_[k];
        for (uint32_t k = 1; k < bins_; ++k) out[k] += spread_[k] * (out[k - 1] - out[k]);
        for (uint32_t k = bins_ - 1; k-- > 0;) out[k] += spread_[k] * (out[k + 1] - out[k]);
        float loudest = 0.0f;
        for (uint32_t k = 0; k < bins_; ++k) loudest = std::max(loudest, out[k]);
        const float now = 10.0f * std::log10(loudest + 1e-20f);
        peak_db_ = std::max(now, now + peak_fall_ * (peak_db_ - now));
        const float depth = depth_db_ * smooth01((peak_db_ - kSilenceDb) / kSilenceFadeDb);
        const float floor = peak_db_ - kSpanDb;
        for (uint32_t k = 0; k < bins_; ++k) {
            const float db = 10.0f * std::log10(out[k] + 1e-20f);
            out[k] = depth * depth_[k] * smooth01((db - floor) * (4.0f / (3.0f * kSpanDb)));
        }
    }

    double sr_ = 48000.0;
    uint32_t bins_ = 1025;
    float bin_hz_ = 23.4f;
    float attack_ = 0.0f, release_ = 0.0f, peak_fall_ = 0.0f, depth_db_ = -6.0f;
    float focus_ = -1.0f, low_ = -1.0f, high_ = -1.0f, peak_db_ = -200.0f;
    float listen_ = 0.0f, listen_mix_ = -1.0f;
    bool keyed_ = false, idle_ = true;
    dsp::StereoStft<true> stft_;
    std::vector<float> weight_, spread_, power_, depth_, cut_db_;
    uint32_t band_bin_[kBands] = {};
    dsp::SpectrumTap own_, other_;
    dsp::OutputGain output_;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<Carve>(); }

} // namespace

extern const BuiltinDescriptor kCarveDescriptor;
const BuiltinDescriptor kCarveDescriptor{"carve", kParamIds, kReadouts.ids, &create, kIdle.v, kDefaults};

} // namespace dstudio
