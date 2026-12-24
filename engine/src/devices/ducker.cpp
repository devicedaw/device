// Ducker: one drawn volume curve per beat (or per hit of a key signal). Parameters in the order of
// dstudio_core::builtin::ducker (checked by a Rust test): 14 globals, then 16 x (x, y, bend).
//
// Cycle position: Trigger = Sync follows the song position (free-running from where the transport
// stopped while it is stopped); Trigger = Audio starts a cycle when the peak level of the key (the
// input, or the sidechain when one is picked, through the Key Band filter) rises through Threshold.
// The curve then runs once and holds its end value, or keeps repeating with Loop on. Shift moves
// the curve later (or earlier) by a share of the cycle.
//
// Gain = 1 + Mix * (curve - 1), on the whole signal or, with Band = Lows, only on what lies below
// Split (a Linkwitz-Riley crossover, whose two halves add up to a flat response). Smooth rounds
// the curve's jumps over a few milliseconds so they never click.
#include "builtin.hpp"

#include "dsp.hpp"
#include "shape_curve.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <iterator>

namespace dstudio {
namespace {

enum Param : uint32_t {
    kTrigger, kLength, kMix, kShift, kBand, kSplit, kListen, kKeyBand, kThreshold, kLoop, kSmooth, kOutput, kSidechain, kPoints,
    kGlobals,
};
enum Readout : uint32_t { kKeyDb, kPhase, kReadoutCount };

constexpr uint32_t kParamCount = kGlobals + 3 * dsp::ShapeCurve::kMaxPoints; // 62
constexpr const char* kParamIds[] = {
    "trigger", "length", "mix", "shift", "band", "split", "listen", "key_band", "threshold", "loop", "smooth", "output",
    "sidechain", "points", "p1_x", "p1_y", "p1_bend", "p2_x", "p2_y", "p2_bend", "p3_x", "p3_y", "p3_bend", "p4_x", "p4_y",
    "p4_bend", "p5_x", "p5_y", "p5_bend", "p6_x", "p6_y", "p6_bend", "p7_x", "p7_y", "p7_bend", "p8_x", "p8_y", "p8_bend",
    "p9_x", "p9_y", "p9_bend", "p10_x", "p10_y", "p10_bend", "p11_x", "p11_y", "p11_bend", "p12_x", "p12_y", "p12_bend",
    "p13_x", "p13_y", "p13_bend", "p14_x", "p14_y", "p14_bend", "p15_x", "p15_y", "p15_bend", "p16_x", "p16_y", "p16_bend",
};
static_assert(sizeof kParamIds / sizeof kParamIds[0] == kParamCount);
constexpr const char* kReadoutIds[kReadoutCount] = {"key_db", "phase"};

constexpr double kLengthQuarters[] = {0.5, 1.0, 2.0, 4.0}; // 1/8, 1/4, 1/2, 1/1
constexpr uint32_t kChunk = 16;            // the curve is evaluated at chunk ends and ramped between
constexpr float kSmoothMs = 3.0f;
constexpr float kRearm = 0.7079f;          // 3 dB below Threshold
constexpr double kHoldoffSeconds = 0.03;
constexpr float kKeyLowsHz = 150.0f, kKeyHighsHz = 2000.0f;

class Ducker final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t) override {
        sr_ = sample_rate;
        out_.set_time(20.0f, sr_);
        mix_.set_time(20.0f, sr_);
        smooth_a_ = dsp::pole(kSmoothMs, sr_);
        det_release_ = dsp::pole(30.0f, sr_);
        holdoff_ = static_cast<uint32_t>(kHoldoffSeconds * sr_);
        key_lows_g_ = coef(kKeyLowsHz);
        key_highs_g_ = coef(kKeyHighsHz);
    }

    void reset() noexcept override {
        for (auto& x : xo_) x.clear();
        for (auto& f : key_) f.clear();
        audio_phase_ = 0.0;
        running_ = false;
        free_beats_ = 0.0;
        gain_ = 1.0f;
        det_ = 0.0f;
        armed_ = true;
        since_trigger_ = holdoff_;
        primed_ = false;
    }

    void process(float* l, float* r, uint32_t n, const float* p, const BuiltinContext& ctx, float* ro) noexcept override {
        curve_.load(p[kPoints], p + kGlobals);
        const bool audio = p[kTrigger] >= 0.5f;
        const bool loop = p[kLoop] >= 0.5f;
        const double quarters = kLengthQuarters[std::clamp(static_cast<int>(std::lround(p[kLength])), 0, 3)];
        const double shift = std::clamp(static_cast<double>(p[kShift]), -50.0, 50.0) * 0.01;
        const bool lows = p[kBand] >= 0.5f;
        const bool listen = lows && p[kListen] >= 0.5f;
        const float split = coef(std::clamp(p[kSplit], 20.0f, 20000.0f));
        const int key_band = std::clamp(static_cast<int>(std::lround(p[kKeyBand])), 0, 2);
        const float threshold = dsp::db_to_gain(std::clamp(p[kThreshold], -96.0f, 0.0f));
        const float smooth = p[kSmooth] >= 0.5f ? smooth_a_ : 0.0f;
        const float mix = std::clamp(p[kMix], 0.0f, 100.0f) * 0.01f;
        const float out = dsp::db_to_gain(std::clamp(p[kOutput], -48.0f, 24.0f));
        const bool use_sc = p[kSidechain] >= 0.5f && ctx.sc_l != nullptr;

        const RtTransport* tr = ctx.transport;
        const double tempo = tr != nullptr ? std::clamp(tr->tempo_bpm, 1.0, 999.0) : 120.0;
        const bool playing = tr != nullptr && tr->playing;
        const double beats_per_sample = tempo / 60.0 / sr_;
        const double now = playing ? tr->beats() + static_cast<double>(ctx.offset) * beats_per_sample : free_beats_;
        free_beats_ = now + static_cast<double>(n) * beats_per_sample;
        const double phase_per_sample = beats_per_sample / quarters;

        if (!primed_) {
            mix_.snap(mix);
            out_.snap(out);
            running_ = !audio;
            gain_ = shape(now / quarters, shift, true);
            primed_ = true;
        }

        float key_peak = 0.0f;
        double phase = 0.0;
        for (uint32_t c0 = 0; c0 < n; c0 += kChunk) {
            const uint32_t m = std::min(kChunk, n - c0);
            float* cl = l + c0;
            float* cr = r + c0;
            // The key runs in Sync too: its meter shows what Audio would react to.
            const float* kl = use_sc ? ctx.sc_l + c0 : cl;
            const float* kr = use_sc ? ctx.sc_r + c0 : cr;
            uint32_t start = m; // the frame a new cycle starts at
            for (uint32_t i = 0; i < m; ++i) {
                const float x = std::max(std::fabs(key_sample(0, kl[i], key_band)), std::fabs(key_sample(1, kr[i], key_band)));
                key_peak = std::max(key_peak, x);
                det_ = x > det_ ? x : x + det_release_ * (det_ - x);
                if (since_trigger_ < holdoff_) ++since_trigger_;
                if (armed_ && det_ >= threshold && since_trigger_ >= holdoff_) {
                    armed_ = false;
                    since_trigger_ = 0;
                    if (audio) start = i;
                } else if (!armed_ && det_ < threshold * kRearm) {
                    armed_ = true;
                }
            }
            float g[kChunk];
            if (audio) {
                fill(g, 0, start, audio_phase_, phase_per_sample, shift, loop, smooth);
                audio_phase_ += static_cast<double>(start) * phase_per_sample;
                if (start < m) {
                    running_ = true;
                    fill(g, start, m, 0.0, phase_per_sample, shift, loop, smooth);
                    audio_phase_ = static_cast<double>(m - start) * phase_per_sample;
                }
                if (loop) {
                    audio_phase_ = dsp::wrap01(audio_phase_);
                } else if (audio_phase_ >= 1.0 + std::max(shift, 0.0)) {
                    running_ = false;
                    audio_phase_ = 0.0;
                }
                phase = audio_phase_;
            } else {
                running_ = true;
                phase = (now + static_cast<double>(c0) * beats_per_sample) / quarters;
                fill(g, 0, m, phase, phase_per_sample, shift, true, smooth);
            }

            for (uint32_t i = 0; i < m; ++i) {
                const float gain = 1.0f + mix_.next(mix) * (g[i] - 1.0f);
                float yl = cl[i] * gain, yr = cr[i] * gain;
                if (lows) {
                    float ll, hl, lr, hr;
                    xo_[0].split(cl[i], split, ll, hl);
                    xo_[1].split(cr[i], split, lr, hr);
                    yl = ll * gain + (listen ? 0.0f : hl);
                    yr = lr * gain + (listen ? 0.0f : hr);
                }
                const float o = out_.next(out);
                cl[i] = yl * o;
                cr[i] = yr * o;
            }
        }
        for (auto& x : xo_) x.flush();
        for (auto& f : key_) f.flush();
        if (det_ < 1e-20f) det_ = 0.0f;

        ro[kKeyDb] = dsp::gain_to_db(key_peak);
        ro[kPhase] = static_cast<float>(audio ? std::min(phase, 1.0) : dsp::wrap01(phase));
    }

private:
    float coef(float hz) const noexcept { return static_cast<float>(std::tan(static_cast<double>(dsp::kPi) * std::min(static_cast<double>(hz), 0.45 * sr_) / sr_)); }

    // Curve value at a cycle position. One cycle on its own holds the end value before it starts
    // (Shift later), after it ends and while none runs.
    float shape(double phase, double shift, bool wraps) const noexcept {
        const double at = phase - shift;
        if (!running_ || (!wraps && at < 0.0)) return curve_.y[curve_.n - 1];
        return curve_.eval(static_cast<float>(wraps ? dsp::wrap01(at) : at));
    }

    // The smoothed curve for frames begin..end of a chunk, `phase` being the cycle position at
    // begin. Ramped between the two ends; where the curve jumps (a cycle's wrap, a vertical step)
    // every frame is evaluated, so that the jump lands on its frame.
    void fill(float* g, uint32_t begin, uint32_t end, double phase, double step, double shift, bool wraps, float smooth) noexcept {
        if (begin >= end) return;
        const auto frames = static_cast<double>(end - begin);
        const float v0 = shape(phase, shift, wraps), v1 = shape(phase + frames * step, shift, wraps);
        const bool wrapped = std::floor(phase - shift) != std::floor(phase + frames * step - shift);
        const bool exact = running_ && (wrapped || std::fabs(v1 - v0) > 0.05f);
        const float dv = (v1 - v0) / static_cast<float>(end - begin);
        for (uint32_t i = begin; i < end; ++i) {
            const uint32_t k = i - begin;
            const float target = exact ? shape(phase + static_cast<double>(k) * step, shift, wraps) : v0 + dv * static_cast<float>(k);
            g[i] = gain_ = target + smooth * (gain_ - target);
        }
    }

    float key_sample(int ch, float x, int band) noexcept {
        if (band == 0) return x;
        float lo, hi;
        key_[ch].split(x, band == 1 ? key_lows_g_ : key_highs_g_, lo, hi);
        return band == 1 ? lo : hi;
    }

    double sr_ = 48000.0;
    dsp::ShapeCurve curve_;
    dsp::Crossover xo_[2], key_[2];
    dsp::Smoother mix_, out_;
    double audio_phase_ = 0.0, free_beats_ = 0.0;
    float gain_ = 1.0f, smooth_a_ = 0.0f;
    float key_lows_g_ = 0.0f, key_highs_g_ = 0.0f;
    float det_ = 0.0f, det_release_ = 0.0f;
    uint32_t since_trigger_ = 0, holdoff_ = 0;
    bool armed_ = true, running_ = false, primed_ = false;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<Ducker>(); }

constexpr float kIdleReadouts[kReadoutCount] = {-120.0f, 0.0f};

} // namespace

// The definition's defaults (dstudio_core::builtin::ducker), in parameter order; unused points
// are parked at x = 1, full volume.
constexpr std::array<float, kParamCount> kDefaults = [] {
    std::array<float, kParamCount> v{0.f, 1.f, 100.f, 0.f, 0.f, 120.f, 0.f, 1.f, -24.f, 0.f, 1.f, 0.f, 0.f, 4.f};
    for (std::size_t i = kGlobals; i < v.size(); i += 3) {
        v[i] = 1.f;
        v[i + 1] = 100.f;
    }
    constexpr float curve[] = {0.f, 0.f, -35.f, 0.18f, 50.f, 45.f, 0.5f, 100.f, 0.f};
    for (std::size_t i = 0; i < std::size(curve); ++i) v[kGlobals + i] = curve[i];
    return v;
}();

extern const BuiltinDescriptor kDuckerDescriptor;
const BuiltinDescriptor kDuckerDescriptor{"ducker", kParamIds, kReadoutIds, &create, kIdleReadouts, kDefaults};

} // namespace dstudio
