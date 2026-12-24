// Envelope Follower: a modulation source that follows how loud something is.
// Audio passes through; modulate() gives the envelope (0..1) and Depth for the
// engine to apply to the device's routes (se_mod_route).
//
//   input     max(|L|, |R|) of the sidechain when a source track is set, else
//             of the audio that reaches the device, times Gain
//   envelope  one pole up with Attack and down with Release, at most 1
//
// Routes are worked out before a block's audio runs, so the envelope reaches
// them one block after the sound: process() keeps one value per grid point and
// modulate() plays them back in the next block.
//
// Readouts: the envelope and Depth. Scope: input peak (twice) and envelope.
#include "builtin.hpp"
#include "dsp.hpp"
#include "scope_columns.hpp"

#include <algorithm>
#include <cmath>

namespace dstudio {
namespace {

enum Param : uint32_t { kAttack, kRelease, kGain, kDepth, kParamCount };
constexpr const char* kParams[kParamCount] = {"attack", "release", "gain", "depth"};
constexpr const char* kReadouts[] = {"envelope", "depth"};
constexpr float kDefaults[kParamCount] = {10.0f, 150.0f, 0.0f, 100.0f};
// Grid points kept for the next block; the longest block has fewer.
constexpr uint32_t kPoints = 1024;

class EnvelopeFollower final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t) override {
        sr_ = sample_rate;
        scope_.prepare(sr_);
        reset();
    }

    void reset() noexcept override {
        env_ = last_ = 0.0f;
        written_ = read_ = 0;
        to_point_ = SE_MOD_GRID_FRAMES;
        scope_.reset();
    }

    uint32_t analysis_capacity() const noexcept override { return ScopeColumns::kCapacity; }
    uint32_t mod_outputs() const noexcept override { return 1; }

    void process(float* l, float* r, uint32_t n, const float* p, const BuiltinContext& ctx, float* ro) noexcept override {
        const float* const kl = ctx.sc_l != nullptr ? ctx.sc_l : l;
        const float* const kr = ctx.sc_l != nullptr ? ctx.sc_r : r;
        const float up = dsp::pole(std::clamp(p[kAttack], 0.1f, 1000.0f), sr_);
        const float down = dsp::pole(std::clamp(p[kRelease], 1.0f, 5000.0f), sr_);
        const float gain = dsp::db_to_gain(std::clamp(p[kGain], -48.0f, 48.0f));
        float env = env_;
        for (uint32_t i = 0; i < n; ++i) {
            const float x = std::min(1.0f, gain * std::max(std::fabs(kl[i]), std::fabs(kr[i])));
            env = x + (x > env ? up : down) * (env - x);
            scope_.add(x, x, env);
            if (--to_point_ == 0) {
                points_[written_++ % kPoints] = env;
                to_point_ = SE_MOD_GRID_FRAMES;
            }
        }
        env_ = env < 1e-6f ? 0.0f : env;
        ro[0] = env_;
        ro[1] = std::clamp(p[kDepth] * 0.01f, 0.0f, 1.0f);
        if (ctx.analysis != nullptr) scope_.publish(*ctx.analysis);
    }

    void modulate(const float* p, uint32_t, const BuiltinContext&, float* out) noexcept override {
        if (written_ - read_ > kPoints) read_ = written_ - kPoints;
        if (read_ != written_) last_ = points_[read_++ % kPoints];
        out[0] = last_;
        out[1] = std::clamp(p[kDepth] * 0.01f, 0.0f, 1.0f);
    }

private:
    double sr_ = 48000.0;
    float env_ = 0.0f, last_ = 0.0f;
    float points_[kPoints] = {};
    uint64_t written_ = 0, read_ = 0;
    uint32_t to_point_ = SE_MOD_GRID_FRAMES;
    ScopeColumns scope_;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<EnvelopeFollower>(); }

} // namespace

extern const BuiltinDescriptor kEnvelopeFollowerDescriptor;
const BuiltinDescriptor kEnvelopeFollowerDescriptor{"envelope-follower", kParams, kReadouts, &create, {}, kDefaults, false, 0, true};

} // namespace dstudio
