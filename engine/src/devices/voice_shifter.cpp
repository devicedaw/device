// Voice Shifter: moves a voice's pitch and its formants independently, snaps it to a set of
// notes, or holds it on one. Parameters in the order of dstudio_core::builtin::voice_shifter.
//
// The pitch comes from the shared phase vocoder (pitch_shift.hpp) with its spectral envelope
// moved by Formant; Link adds the pitch shift to that, so the voice turns smaller or larger as a
// whole. Air puts noise under the envelope above 2.5 kHz.
//   Transpose  the shift is Pitch
//   Key        the shift takes the sung note to the nearest one in Notes, then adds Pitch
//   Robot      the voice stays on the C nearest to it, moved by Pitch
// The shared detector (pitch_detect.hpp) reads the mid signal every 5 ms. Its estimate describes
// audio one half detection window old, about what the vocoder's frame is centred on, so the two
// line up without another delay. Unvoiced sound keeps the last correction, which would otherwise
// jump on every consonant.
#include "builtin.hpp"
#include "dsp.hpp"
#include "dsp_delay.hpp"
#include "pitch_detect.hpp"
#include "pitch_shift.hpp"

#include <algorithm>
#include <cmath>
#include <vector>

namespace dstudio {

namespace {

enum Param : uint32_t { kMode, kLink, kPitch, kFormant, kAir, kMix, kNotes, kNotesFollow, kParamCount };
enum Readout : uint32_t { kVoiced, kSung, kShift, kTarget, kReadoutCount };
constexpr const char* kParamIds[kParamCount] = {"mode", "link", "pitch", "formant", "air", "mix", "notes", "notes_follow"};
constexpr const char* kReadoutIds[kReadoutCount] = {"voiced", "pitch", "shift", "target"};

enum Mode : int { kTranspose, kKey, kRobot };

constexpr uint32_t kChunk = 64;
constexpr float kAirHz = 2500.0f;
// Air at 100 %: the noise reaches the voice's partials (the envelope runs below their peaks).
constexpr float kAirGain = 2.5f;
// How much closer another note has to be before the target moves, in semitones.
constexpr float kStick = 0.12f;
// The correction glides to a new note this fast.
constexpr float kGlideMs = 12.0f;

class VoiceShifter final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t max_block) override {
        sr_ = sample_rate > 0.0 ? sample_rate : 48000.0;
        uint32_t n = 2048;
        while (static_cast<double>(n) < sr_ * 2048.0 / 48000.0 - 1.0) n <<= 1;
        for (auto& s : shift_) s.prepare(n);
        for (auto& d : dry_) d.prepare(n + max_block + 8);
        det_.prepare(sr_, 60.0f, 1200.0f, 5.0f);
        air_bin_ = kAirHz * static_cast<float>(n) / static_cast<float>(sr_);
        glide_rate_ = -1.0f / (kGlideMs * 0.001f * static_cast<float>(sr_));
        mix_.set_time(20.0f, sr_);
        reset();
    }

    void reset() noexcept override {
        for (auto& s : shift_) s.reset();
        for (auto& d : dry_) d.reset();
        det_.reset();
        correction_ = wanted_ = 0.0f;
        target_ = kNoNote;
        primed_ = false;
    }

    uint32_t latency() const noexcept override { return shift_[0].latency(); }

    void process(float* l, float* r, uint32_t n, const float* p, const BuiltinContext&, float* ro) noexcept override {
        const int mode = std::clamp(static_cast<int>(std::lround(p[kMode])), 0, 2);
        const float pitch = std::clamp(p[kPitch], -24.0f, 24.0f);
        const bool link = p[kLink] >= 0.5f;
        const float formant = std::clamp(p[kFormant], -12.0f, 12.0f);
        const float air = std::clamp(p[kAir], 0.0f, 100.0f) * 0.01f;
        const float mix = std::clamp(p[kMix], 0.0f, 100.0f) * 0.01f;
        const auto notes = static_cast<uint32_t>(std::clamp(std::lround(p[kNotes]), 0l, 4095l));
        if (mode != mode_) {
            mode_ = mode;
            target_ = kNoNote;
        }
        if (!primed_) {
            mix_.snap(mix);
            primed_ = true;
        }
        // Nothing to do to the voice: the delayed input as it is.
        const bool untouched = mode == kTranspose && pitch == 0.0f && formant == 0.0f && air == 0.0f;
        const uint32_t lat = latency();
        float mono[kChunk], wet_l[kChunk], wet_r[kChunk];
        for (uint32_t off = 0; off < n; off += kChunk) {
            const uint32_t m = std::min(kChunk, n - off);
            float* const xl = l + off;
            float* const xr = r + off;
            for (uint32_t i = 0; i < m; ++i) mono[i] = 0.5f * (xl[i] + xr[i]);
            if (det_.push(mono, m) > 0) aim(mode, notes);
            correction_ = mode == kTranspose ? 0.0f : wanted_ + std::exp(glide_rate_ * static_cast<float>(m)) * (correction_ - wanted_);
            const float st = pitch + correction_;
            const float moved = formant + (link ? st : 0.0f);
            for (int c = 0; c < 2; ++c) {
                shift_[c].set_ratio(std::exp2(st / 12.0f));
                // With the formants moving as far as the pitch the plain shift does the same.
                shift_[c].set_formant(moved != st);
                shift_[c].set_formant_ratio(std::exp2(moved / 12.0f));
                shift_[c].set_air(kAirGain * air * air, air_bin_);
                shift_[c].process(c == 0 ? xl : xr, c == 0 ? wet_l : wet_r, m);
            }
            for (uint32_t i = 0; i < m; ++i) {
                dry_[0].push(xl[i]);
                dry_[1].push(xr[i]);
                const float dl = dry_[0].at(lat), dr = dry_[1].at(lat);
                const float g = mix_.next(mix);
                xl[i] = dl + (untouched ? 0.0f : g * (wet_l[i] - dl));
                xr[i] = dr + (untouched ? 0.0f : g * (wet_r[i] - dr));
            }
        }
        const dsp::PitchEstimate& e = det_.estimate();
        ro[kVoiced] = e.voiced ? 1.0f : 0.0f;
        ro[kSung] = e.voiced ? midi(e.hz) : 0.0f;
        ro[kShift] = pitch + correction_;
        ro[kTarget] = e.voiced && mode != kTranspose && target_ != kNoNote ? static_cast<float>(target_) + pitch : 0.0f;
    }

private:
    static constexpr int kNoNote = -1;

    static float midi(float hz) noexcept { return 69.0f + 12.0f * std::log2(hz / 440.0f); }

    // The nearest note to x whose pitch class is in `notes`; x's own note when there is none.
    static int nearest(float x, uint32_t notes) noexcept {
        const int base = static_cast<int>(std::lround(x));
        int best = base;
        float dist = 1e9f;
        for (int s = std::max(0, base - 6); s <= base + 6; ++s) {
            const float d = std::fabs(x - static_cast<float>(s));
            if (((notes >> (s % 12)) & 1u) != 0 && d < dist) {
                dist = d;
                best = s;
            }
        }
        return best;
    }

    // Takes the newest estimate: how finely the formants are followed, the note to sing and the
    // correction that gets there.
    void aim(int mode, uint32_t notes) noexcept {
        const dsp::PitchEstimate& e = det_.estimate();
        if (!e.voiced) return;
        for (auto& s : shift_) s.set_voice_period(static_cast<float>(sr_) / e.hz);
        if (mode == kTranspose) return;
        const float sung = midi(e.hz);
        const uint32_t allowed = mode == kRobot ? 1u : notes;
        const int cand = nearest(sung, allowed);
        const bool usable = target_ != kNoNote && (((allowed >> (target_ % 12)) & 1u) != 0 || allowed == 0);
        // The robot changes octave only once the voice has clearly left the old one.
        const float stick = mode == kRobot ? 2.0f : kStick;
        if (!usable || std::fabs(sung - static_cast<float>(target_)) - std::fabs(sung - static_cast<float>(cand)) > stick) target_ = cand;
        wanted_ = static_cast<float>(target_) - sung;
    }

    double sr_ = 48000.0;
    dsp::PitchShifter shift_[2];
    dsp::DelayLine dry_[2];
    dsp::PitchDetector det_;
    dsp::Smoother mix_;
    float air_bin_ = 107.0f, glide_rate_ = 0.0f;
    float correction_ = 0.0f, wanted_ = 0.0f;
    int target_ = kNoNote, mode_ = kTranspose;
    bool primed_ = false;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<VoiceShifter>(); }

constexpr float kDefaults[kParamCount] = {0.f, 0.f, 0.f, 0.f, 0.f, 100.f, 4095.f, 1.f};

} // namespace

extern const BuiltinDescriptor kVoiceShifterDescriptor;
const BuiltinDescriptor kVoiceShifterDescriptor{"voice-shifter", kParamIds, kReadoutIds, &create, {}, kDefaults, false, 0, false, true};

} // namespace dstudio
