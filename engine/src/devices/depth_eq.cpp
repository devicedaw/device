// Depth EQ: eight bands that can also move a range back or forward. Depth says how much of a band
// goes to the front (what both sides share, the mid) and to the back (what they don't, the side).
// Parameters in the order of dstudio_core::builtin::depth_eq.
//
// At Depth 0 a band is an ordinary EQ band. Towards 100 %
//   a boost stays on the mid and leaves the side: the range steps forward
//   a cut (and a notch or pass filter) stays on the side and leaves the mid: the space around it
//   is cleared
// The two channels run as mid and side through their own cascade of the shared sections
// (eq_sections.hpp), so the settings glide exactly as in the Channel EQ.
#include "builtin.hpp"
#include "dsp.hpp"
#include "eq_sections.hpp"

#include <algorithm>
#include <cmath>

namespace dstudio {

namespace {

constexpr int kBands = 8;
constexpr uint32_t kControl = 16; // samples per coefficient update while gliding

enum BandParam : uint32_t { kFreq, kGain, kQ, kOn, kType, kDepth, kBandParams };
enum Param : uint32_t { kOutput = kBands * kBandParams, kHpSlope, kLpSlope, kListen, kParamCount };

constexpr const char* kParamIds[kParamCount] = {
    "band1_freq", "band1_gain", "band1_q", "band1_on", "band1_type", "band1_depth",
    "band2_freq", "band2_gain", "band2_q", "band2_on", "band2_type", "band2_depth",
    "band3_freq", "band3_gain", "band3_q", "band3_on", "band3_type", "band3_depth",
    "band4_freq", "band4_gain", "band4_q", "band4_on", "band4_type", "band4_depth",
    "band5_freq", "band5_gain", "band5_q", "band5_on", "band5_type", "band5_depth",
    "band6_freq", "band6_gain", "band6_q", "band6_on", "band6_type", "band6_depth",
    "band7_freq", "band7_gain", "band7_q", "band7_on", "band7_type", "band7_depth",
    "band8_freq", "band8_gain", "band8_q", "band8_on", "band8_type", "band8_depth",
    "output", "hp_slope", "lp_slope", "listen"};

// Type choice index -> shape (Bell, Low Shelf, High Shelf, Notch, High Pass, Low Pass).
constexpr eq::Shape kShapes[6] = {eq::Shape::Bell, eq::Shape::LowShelf, eq::Shape::HighShelf,
                                  eq::Shape::Notch, eq::Shape::HighPass, eq::Shape::LowPass};

inline int choice(float v, int count) noexcept { return std::clamp(static_cast<int>(std::lround(v)), 0, count - 1); }

class DepthEq final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t) override {
        fs_ = sample_rate;
        glide_ = static_cast<float>(std::exp(-static_cast<double>(kControl) / (0.02 * fs_)));
        output_.prepare(fs_);
        reset();
    }

    void reset() noexcept override {
        for (int b = 0; b < kBands; ++b) {
            mid_[b].reset();
            side_[b].reset();
        }
        listen_st_.clear();
        output_.reset();
    }

    void process(float* l, float* r, uint32_t n, const float* p, const BuiltinContext&, float*) noexcept override {
        const float hp_slope = 12.0f * static_cast<float>(choice(p[kHpSlope], 4) + 1);
        const float lp_slope = 12.0f * static_cast<float>(choice(p[kLpSlope], 4) + 1);
        bool moving = false;
        for (int b = 0; b < kBands; ++b) {
            const float* v = p + static_cast<uint32_t>(b) * kBandParams;
            eq::Band t;
            t.shape = kShapes[choice(v[kType], 6)];
            t.freq = std::clamp(v[kFreq], 10.0f, 24000.0f);
            t.gain_db = std::clamp(v[kGain], -48.0f, 30.0f);
            t.q = std::clamp(v[kQ], 0.05f, 40.0f);
            t.slope_db = t.shape == eq::Shape::HighPass ? hp_slope : t.shape == eq::Shape::LowPass ? lp_slope : 12.0f;
            const float near = 1.0f - std::clamp(v[kDepth], 0.0f, 100.0f) * 0.01f;
            for (const bool side : {false, true}) {
                eq::BandRunner& br = side ? side_[b] : mid_[b];
                br.target = t;
                br.amount = 1.0f;
                if (!eq::has_gain(t.shape)) br.amount = side ? 1.0f : near * near;
                else if (t.gain_db > 0.0f) br.target.gain_db *= side ? near : 1.0f;
                else br.target.gain_db *= side ? 1.0f : near * near;
                br.on = v[kOn] >= 0.5f;
                moving |= br.moving();
            }
        }
        const int listen = choice(p[kListen], kBands + 1) - 1;
        if (listen >= 0) {
            const eq::BandRunner& br = side_[listen];
            const eq::Band& b = br.primed ? br.cur : br.target;
            listen_c_ = eq::band_pass(b.freq, std::clamp(b.q, 0.5f, 8.0f), fs_);
            listen_c_.finish();
        }

        for (uint32_t pos = 0; pos < n;) {
            const uint32_t len = moving ? std::min(kControl, n - pos) : n - pos;
            moving = false;
            float* const bl = l + pos;
            float* const br = r + pos;
            eq::Cascade mid, side;
            for (int b = 0; b < kBands; ++b) {
                for (eq::BandRunner* band : {&mid_[b], &side_[b]}) {
                    moving |= band->glide(glide_);
                    if (band->dirty) band->redesign(fs_);
                }
                mid_[b].add_to(mid);
                side_[b].add_to(side);
            }
            if (listen >= 0) {
                eq::run(listen_c_, listen_st_, bl, br, len);
            } else if (mid.n + side.n > 0) {
                for (uint32_t i = 0; i < len; ++i) {
                    const float m = 0.5f * (bl[i] + br[i]), s = 0.5f * (bl[i] - br[i]);
                    bl[i] = m;
                    br[i] = s;
                }
                eq::run_split(mid, side, bl, br, len);
                for (uint32_t i = 0; i < len; ++i) {
                    const float m = bl[i], s = br[i];
                    bl[i] = m + s;
                    br[i] = m - s;
                }
            }
            pos += len;
        }
        output_.apply(l, r, n, p[kOutput]);
        for (int b = 0; b < kBands; ++b) {
            mid_[b].sanitize_state();
            side_[b].sanitize_state();
        }
        eq::sanitize(listen_st_);
    }

private:
    double fs_ = 48000.0;
    float glide_ = 0.0f;
    eq::BandRunner mid_[kBands], side_[kBands];
    eq::Coef listen_c_{};
    eq::State listen_st_{};
    dsp::OutputGain output_;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<DepthEq>(); }

constexpr float kDefaults[kParamCount] = {
    20.f, 0.f, 0.71f, 0.f, 4.f, 0.f,
    75.f, 0.f, 1.f, 1.f, 1.f, 0.f,
    100.f, 0.f, 0.6f, 1.f, 0.f, 0.f,
    250.f, 0.f, 0.3f, 1.f, 0.f, 0.f,
    1040.f, 0.f, 0.41f, 1.f, 0.f, 0.f,
    2500.f, 0.f, 0.2f, 1.f, 0.f, 0.f,
    7500.f, 0.f, 1.f, 1.f, 2.f, 0.f,
    20000.f, 0.f, 0.71f, 0.f, 5.f, 0.f,
    0.f, 0.f, 0.f, 0.f};

} // namespace

extern const BuiltinDescriptor kDepthEqDescriptor;
const BuiltinDescriptor kDepthEqDescriptor{"depth-eq", kParamIds, {}, &create, {}, kDefaults};

} // namespace dstudio
