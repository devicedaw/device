// Bit Crusher: sample-and-hold downsampling and amplitude quantisation, with
// TPDF dither, clock jitter and a dry/wet mix. Parameters in the order of
// dstudio_core::builtin::bitcrusher (checked by a Rust test).
//
//   hold      a new input sample is taken every h = Downsample frames
//             (fractional h: a phase counter; Jitter varies each hold length
//             by up to +-jitter * h / 2, at least one frame); both channels
//             share the clock
//   quantise  levels = 2^(bits - 1) per side: round((x + dither) * levels) / levels,
//             dither = triangular noise of +-1 step scaled by Dither
//   smooth    instead of jumping, the output glides from each held value to the
//             next in a straight line over the hold (no effect at h = 1)
//   out       (dry * (1 - mix) + crushed * mix) * output
// No anti-aliasing on purpose (the aliasing is the sound), no latency. The
// model matches the panel's picture (dstudio_core crush_picture).
#include "builtin.hpp"
#include "dsp.hpp"

#include <algorithm>
#include <cmath>

namespace dstudio {

namespace {

enum Param : uint32_t { kBits, kDownsample, kMix, kDither, kJitter, kSmooth, kOutputGain, kParamCount };

constexpr const char* kParamIds[kParamCount] = {"bitdepth", "downsample", "mix", "dither", "jitter", "smooth", "output_gain"};

class BitCrusher final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t) override {
        sr_ = sample_rate;
        bits_.set_time(10.0f, sr_);
        mix_.set_time(20.0f, sr_);
        dither_.set_time(20.0f, sr_);
        smooth_.set_time(5.0f, sr_);
        output_.prepare(sr_);
    }

    void reset() noexcept override {
        held_[0] = held_[1] = from_[0] = from_[1] = 0.0f;
        output_.reset();
        count_ = 1e9f; // take a sample on the first frame
        hold_ = 1.0f;
        seed_ = 1;
        primed_ = false;
    }

    void process(float* l, float* r, uint32_t n, const float* p, const BuiltinContext&, float*) noexcept override {
        const float bits = std::clamp(p[kBits], 1.0f, 32.0f);
        const float h = std::clamp(p[kDownsample], 1.0f, 100.0f);
        const float mix = std::clamp(p[kMix], 0.0f, 100.0f) * 0.01f;
        const float dither = std::clamp(p[kDither], 0.0f, 100.0f) * 0.01f;
        const float jitter = std::clamp(p[kJitter], 0.0f, 100.0f) * 0.01f;
        const float smooth = p[kSmooth] >= 0.5f ? 1.0f : 0.0f;
        if (!primed_) {
            bits_.snap(bits);
            mix_.snap(mix);
            dither_.snap(dither);
            smooth_.snap(smooth);
            primed_ = true;
        }
        // Both rest most of the time, so a sample pays for them only while they move.
        const bool bits_move = !bits_.settled(bits);
        const bool gliding = smooth > 0.0f || !smooth_.settled(smooth);
        if (!bits_move) bits_.snap(bits);
        if (!gliding) smooth_.snap(smooth);
        float levels = dsp::fast_exp2(bits_.y - 1.0f), inv = 1.0f / levels;
        float count = count_, hold = hold_;
        for (uint32_t i = 0; i < n; ++i) {
            if (bits_move) {
                levels = dsp::fast_exp2(bits_.next(bits) - 1.0f);
                inv = 1.0f / levels;
            }
            const float dth = dither_.next(dither) * inv;
            const float mx = mix_.next(mix);
            count += 1.0f;
            if (count >= hold) {
                count = count - hold < 1.0f ? count - hold : 0.0f; // keep the fraction (the first frame starts at 0)
                hold = std::max(1.0f, h + rand() * jitter * h * 0.5f);
                const float dl = 0.5f * (rand() + rand()) * dth;
                const float dr = 0.5f * (rand() + rand()) * dth;
                from_[0] = held_[0];
                from_[1] = held_[1];
                held_[0] = std::floor((l[i] + dl) * levels + 0.5f) * inv;
                held_[1] = std::floor((r[i] + dr) * levels + 0.5f) * inv;
            }
            float wet_l = held_[0], wet_r = held_[1];
            if (gliding) {
                // How far back towards the value before this hold.
                const float back = smooth_.next(smooth) * std::max(0.0f, 1.0f - (count + 1.0f) / hold);
                wet_l += back * (from_[0] - wet_l);
                wet_r += back * (from_[1] - wet_r);
            }
            l[i] += mx * (wet_l - l[i]);
            r[i] += mx * (wet_r - r[i]);
        }
        count_ = count;
        hold_ = hold;
        output_.apply(l, r, n, p[kOutputGain]);
    }

private:
    // -1..1, linear congruential.
    float rand() noexcept {
        seed_ = seed_ * 1664525u + 1013904223u;
        return static_cast<float>(seed_ >> 8) * (1.0f / 8388608.0f) - 1.0f;
    }

    double sr_ = 48000.0;
    dsp::Smoother bits_, mix_, dither_, smooth_;
    dsp::OutputGain output_;
    float held_[2] = {0.0f, 0.0f}, from_[2] = {0.0f, 0.0f};
    float count_ = 1e9f, hold_ = 1.0f;
    uint32_t seed_ = 1;
    bool primed_ = false;
};

std::unique_ptr<BuiltinProcessor> create_bitcrusher() { return std::make_unique<BitCrusher>(); }

} // namespace

extern const BuiltinDescriptor kBitCrusherDescriptor;
constexpr float kDefaults[] = {16.f, 1.f, 100.f, 0.f, 0.f, 0.f, 0.f};
const BuiltinDescriptor kBitCrusherDescriptor{"bitcrusher", kParamIds, {}, &create_bitcrusher, {}, kDefaults};

} // namespace dstudio
