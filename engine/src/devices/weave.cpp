// Weave: replays what has just been played, rearranged in one of twelve styles. Parameters in the
// order of dstudio_core::builtin::weave (checked by a Rust test).
//
//   input (+ feedback) -> 20 s stereo capture ring (stops while held)
//   clock      steps of the chosen Time, on the song's grid (free running while it is stopped)
//   style      decides at each step, or part of one, which stretches of the ring play next. Every
//              stretch is a voice: a start, a length, a speed (pitch), a side and edges as long as
//              Smooth asks for. A voice fades out while its successor fades in, so a run of them
//              played in order and at the original speed is the recording itself
//   wobble     a slow pitch LFO over every voice
//   wet        colour (clean, crushed, filtered, warm) -> tilt (Tone) -> reverb (Space, the Reverb
//              device's own processor) -> mixed with the dry sound -> Output
//
// Amount and Length mean something else in every style; weave_styles.hpp holds the laws they follow, and
// dstudio_core::builtin::weave the same ones for the panel (compared by a test).
// Readouts: the input's peak (dB), then per voice shown: how far back it reads (s), its pitch (st)
// and its level (0..1).
#include "builtin.hpp"
#include "dsp.hpp"
#include "dsp_delay.hpp"
#include "weave_styles.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <vector>

namespace dstudio {

extern const BuiltinDescriptor kReverbDescriptor;

namespace {

using namespace weave;

enum Param : uint32_t {
    kStyle, kAmount, kLength, kTime, kSmooth, kOctaves, kReverse, kHold, kColor, kWobble, kWobbleRate, kWidth, kTone,
    kSpace, kSpaceMode, kMix, kMixLock, kOutput, kParamCount
};
constexpr const char* kParamIds[kParamCount] = {"style", "amount", "length", "time", "smooth", "octaves", "reverse", "hold", "color",
                                                "wobble", "wobble_rate", "width", "tone", "space", "space_mode", "mix", "mix_lock", "output"};
constexpr float kDefaults[kParamCount] = {0.f, 50.f, 50.f, 6.f, 70.f, 0.f, 0.f, 0.f, 0.f, 0.f, 1.f, 60.f, 0.f, 20.f, 1.f, 50.f, 0.f, 0.f};

constexpr uint32_t kShown = 12;
struct ReadoutIds {
    char text[3 * kShown][5];
    const char* ids[1 + 3 * kShown];
    constexpr ReadoutIds() : text{}, ids{"in_db"} {
        constexpr char kPart[3] = {'t', 'p', 'l'};
        for (uint32_t v = 0; v < kShown; ++v)
            for (uint32_t k = 0; k < 3; ++k) {
                char* t = text[3 * v + k];
                t[0] = 'v';
                t[1] = static_cast<char>('0' + v / 10);
                t[2] = static_cast<char>('0' + v % 10);
                t[3] = kPart[k];
                ids[1 + 3 * v + k] = t;
            }
    }
    ReadoutIds(const ReadoutIds&) = delete;
    ReadoutIds& operator=(const ReadoutIds&) = delete;
};
constexpr ReadoutIds kReadouts{};
constexpr float kIdle[1 + 3 * kShown] = {-120.0f};

constexpr float kBufferSeconds = 20.0f;
constexpr std::size_t kVoices = 64;
constexpr uint32_t kRun = 64; // samples rendered at a time; no voice reads closer to the newest sample
constexpr float kFastestFade = 0.002f;

struct Voice {
    double pos = 0.0;     // where in the ring it reads (absolute, wrapped on reading)
    double inc = 1.0;     // speed, negative = backwards
    double sweep = 1.0;   // the speed's change per sample
    uint32_t wait = 0;    // samples until it starts
    uint32_t age = 0, length = 0;
    float fade = 1.0f;    // 1 / samples of each edge
    float gain_l = 0.0f, gain_r = 0.0f;
    float feed = 0.0f;    // share that goes back into the ring
    float semitones = 0.0f;
    float level = 0.0f;   // edge gain at the end of the last run, for the panel
    bool active = false;
};

class Weave final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t max_block) override {
        sr_ = sample_rate;
        size_ = 1;
        while (static_cast<double>(size_) < static_cast<double>(kBufferSeconds) * sr_) size_ <<= 1;
        mask_ = size_ - 1;
        for (auto& b : ring_) b.assign(size_, 0.0f);
        reverb_ = kReverbDescriptor.create();
        reverb_->prepare(sample_rate, max_block);
        std::copy(kReverbDescriptor.defaults.begin(), kReverbDescriptor.defaults.end(), space_params_.begin());
        reverb_readouts_.assign(kReverbDescriptor.readouts.size(), 0.0f);
        for (auto* v : {&wet_l_, &wet_r_, &room_l_, &room_r_}) v->assign(max_block, 0.0f);
        output_.prepare(sr_);
        restart(); // the buffers above are new, so still silent
    }

    void reset() noexcept override {
        for (auto& b : ring_) std::fill(b.begin(), b.end(), 0.0f);
        reverb_->reset();
        restart();
    }

    void process(float* l, float* r, uint32_t n, const float* p, const BuiltinContext& ctx, float* ro) noexcept override {
        const auto choice = [&](Param i, int hi) { return std::clamp(static_cast<int>(std::lround(p[i])), 0, hi); };
        const auto unit = [&](Param i) { return std::clamp(p[i], 0.0f, 100.0f) * 0.01f; };
        const auto style = static_cast<Style>(choice(kStyle, kStyles - 1));
        if (style != style_) {
            // What still plays belongs to the old style: let it fade.
            for (Voice& v : voices_) release(v);
            style_ = style;
            tick_ = -1;
            onset_ = 0.0;
        }
        amount_ = unit(kAmount);
        length_ = unit(kLength);
        smooth_ = unit(kSmooth);
        width_ = unit(kWidth);
        octaves_ = static_cast<Octaves>(choice(kOctaves, 3));
        reverse_ = p[kReverse] >= 0.5f;
        held_now_ = p[kHold] >= 0.5f;
        const RtTransport* tr = ctx.transport;
        const double bpm = std::clamp(tr != nullptr ? tr->tempo_bpm : 120.0, 20.0, 999.0);
        const double beats_per_sample = bpm / (60.0 * sr_);
        const double step_beats = static_cast<double>(kTimeBeats[choice(kTime, kTimes - 1)]);
        step_ = step_beats / beats_per_sample;
        const double tick_beats = step_beats * static_cast<double>(ticks(style, amount_));
        if (tr != nullptr && tr->playing) beats_ = tr->beats() + static_cast<double>(ctx.offset) * beats_per_sample;
        wobble_depth_ = unit(kWobble) * 0.6f / 12.0f;
        const float wobble_inc = std::clamp(p[kWobbleRate], 0.01f, 20.0f) / static_cast<float>(sr_);

        const float peak = dsp::stereo_peak(l, r, n);
        for (uint32_t at = 0; at < n;) {
            const auto now = static_cast<int64_t>(std::floor(beats_ / tick_beats + 1e-7));
            if (now != tick_) {
                tick_ = now;
                on_tick(now);
            }
            uint32_t run = std::min(kRun, n - at);
            const double left = (static_cast<double>(now + 1) * tick_beats - beats_) / beats_per_sample;
            run = std::min(run, static_cast<uint32_t>(std::max(1.0, std::ceil(left - 1e-6))));
            if (style_ == Style::kMist) {
                if (onset_ <= 0.0) mist_grain();
                run = std::min(run, static_cast<uint32_t>(std::max(1.0, std::ceil(onset_))));
                onset_ -= run;
            }
            render(l + at, r + at, wet_l_.data() + at, wet_r_.data() + at, run);
            wobble_phase_ = dsp::wrap01(wobble_phase_ + wobble_inc * static_cast<float>(run));
            beats_ += beats_per_sample * run;
            at += run;
        }

        color(choice(kColor, 3), n);
        tone(std::clamp(p[kTone], -100.0f, 100.0f) * 0.01f, n);
        space(unit(kSpace), choice(kSpaceMode, 3), n, ctx);
        const float mix = unit(kMix);
        if (mix_ < 0.0f) mix_ = mix;
        for (uint32_t i = 0; i < n; ++i) {
            mix_ += (mix - mix_) * 0.001f;
            l[i] += mix_ * (wet_l_[i] - l[i]);
            r[i] += mix_ * (wet_r_[i] - r[i]);
        }
        output_.apply(l, r, n, p[kOutput]);
        write_readouts(peak, ro);
    }

private:
    /// Everything but the audio buffers back to the start.
    void restart() noexcept {
        voices_ = {};
        next_ = 0;
        write_ = 0;
        beats_ = 0.0;
        tick_ = -1;
        onset_ = 0.0;
        wobble_phase_ = 0.0f;
        rng_.seed(0x51a7u);
        side_ = 1.0f;
        tone_key_ = 1000.0f;
        color_ = -1;
        for (int c = 0; c < 2; ++c) {
            low_[c].reset();
            high_[c].reset();
            color_a_[c].reset();
            color_b_[c].reset();
            held_[c] = 0.0f;
        }
        crush_phase_ = 0.0f;
        room_rests_ = true;
        mix_ = space_ = -1.0f;
        output_.reset();
    }

    // ---- voices ----

    // A stretch to play: from `back` samples ago, `length` samples long, `semitones` away.
    struct Stretch {
        double back = 0.0;
        double length = 0.0;
        float semitones = 0.0f;
        float gain = 1.0f;
        float feed = 0.0f;
        double wait = 0.0;
        float bend = 0.0f;       // semitones added by its end
        bool backwards = false;  // turned round once more than Reverse asks for
        double from = -1.0;      // measured from this write position instead of the newest
        bool grain = false;      // its own edges inside `length` instead of an overlap after it
    };

    void play(const Stretch& s) noexcept {
        std::size_t slot = kVoices;
        for (std::size_t i = 0; i < kVoices; ++i) {
            const std::size_t k = (next_ + i) % kVoices;
            if (!voices_[k].active) {
                slot = k;
                break;
            }
        }
        if (slot == kVoices) return; // every voice is busy: the sound is as dense as it gets
        next_ = (slot + 1) % kVoices;
        const double least = static_cast<double>(kFastestFade) * sr_;
        const double body = std::max(s.length, 2.0 * least);
        double fade = std::max(least, 0.5 * static_cast<double>(smooth_) * body);
        const double total = s.grain ? body : body + fade;
        const double ratio = std::exp2(static_cast<double>(s.semitones) / 12.0);
        const double fastest = ratio * std::max(1.0, std::exp2(static_cast<double>(s.bend) / 12.0)) * 1.04; // with the wobble
        const bool backwards = s.backwards != reverse_;
        // Where it starts, so that it neither overtakes the newest sample nor leaves the ring.
        const double room = static_cast<double>(size_) - 4.0 * kRun;
        const double travel = std::min(total * fastest, 0.5 * room);
        const double moving = held_now_ ? 0.0 : s.wait + total;
        double back = s.back;
        double start;
        if (backwards) {
            back = std::clamp(back - body * ratio, static_cast<double>(kRun) + 4.0, room - travel - moving);
            start = -back;
        } else {
            back = std::clamp(back, std::max(0.0, travel - moving) + kRun + 4.0, std::max(room - moving, travel + kRun + 4.0));
            start = -back;
        }
        Voice& v = voices_[slot];
        v = Voice{};
        v.pos = (s.from >= 0.0 ? s.from : static_cast<double>(write_)) + start + static_cast<double>(size_);
        v.inc = backwards ? -ratio : ratio;
        v.length = static_cast<uint32_t>(total);
        v.sweep = s.bend != 0.0f ? std::exp2(static_cast<double>(s.bend) / 12.0 / total) : 1.0;
        v.wait = static_cast<uint32_t>(s.wait);
        v.fade = static_cast<float>(1.0 / std::min(fade, 0.5 * total));
        v.semitones = s.semitones;
        // One voice left, the next right, as far apart as Width allows.
        side_ = -side_;
        const float pan = side_ * width_ * (0.6f + 0.4f * rng_.next());
        const float angle = (pan + 1.0f) * 0.25f * dsp::kPi;
        v.gain_l = s.gain * std::cos(angle) * 1.41421356f;
        v.gain_r = s.gain * std::sin(angle) * 1.41421356f;
        v.feed = s.feed;
        v.active = true;
    }

    // The same stretch in every octave that Octaves asks for.
    void play_octaves(Stretch s) noexcept {
        const float base = s.semitones;
        const bool both = octaves_ == Octaves::kUpDown;
        if (both) s.gain *= 0.7071f;
        for (const float o : {12.0f, -12.0f}) {
            if (octaves_ == Octaves::kUnison) return play(s);
            if (!both && (o > 0.0f) != (octaves_ == Octaves::kUp)) continue;
            s.semitones = base + o;
            play(s);
        }
    }

    void release(Voice& v) noexcept {
        if (!v.active) return;
        const auto fade = static_cast<uint32_t>(0.02 * sr_);
        if (v.wait > 0) v.active = false;
        else if (v.length - v.age > fade) v.length = v.age + fade;
    }

    // ---- styles ----

    double steps(double n) const noexcept { return n * step_; }
    float chance() noexcept { return 0.5f * (rng_.next() + 1.0f); }
    int pick(int n) noexcept { return std::min(n - 1, static_cast<int>(chance() * static_cast<float>(n))); }
    // The length of a loop in steps, no longer than half of the ring.
    int loop_steps() const noexcept {
        const int most = std::max(1, static_cast<int>(0.45 * static_cast<double>(size_) / step_));
        return std::min(style_ == Style::kShuffle ? shuffle_steps(length_) : weave::loop_steps(length_), most);
    }

    void on_tick(int64_t tick) noexcept {
        const auto every = [tick](int64_t n) { return ((tick % n) + n) % n; };
        switch (style_) {
        case Style::kStack: {
            const int layers = stack_loops(amount_), len = loop_steps();
            for (int k = 0; k < layers; ++k)
                if (every(len) == k * len / layers)
                    play_octaves({.back = steps(len + (k > 0 ? 1 : 0)), .length = steps(len), .gain = 1.0f / std::sqrt(static_cast<float>(layers))});
            break;
        }
        case Style::kShuffle: {
            const int len = loop_steps();
            const int from = chance() < amount_ ? 1 + pick(len) : len;
            play_octaves({.back = steps(from), .length = step_});
            break;
        }
        case Style::kBend: {
            const int len = loop_steps();
            if (every(len) != 0) break;
            const bool up = octaves_ == Octaves::kUp || (octaves_ == Octaves::kUpDown && every(2 * len) >= len);
            play({.back = steps(len), .length = steps(len), .bend = bend_semitones(amount_) * (up ? 1.0f : -1.0f)});
            break;
        }
        case Style::kMist: break; // see mist_grain
        case Style::kDrone: {
            // Four steps of sound turn round and round; each time they come back a little quieter.
            const double hang = static_cast<double>(drone_seconds(length_)) * sr_;
            const double keep = length_ >= 1.0f ? 1.0 : std::pow(10.0, -3.0 * steps(4) / hang);
            const double spread = static_cast<double>(drone_spread(amount_)) * steps(4);
            const double back = steps(4) + static_cast<double>(rng_.next()) * spread;
            play_octaves({.back = std::max(steps(2), back), .length = steps(2), .gain = 0.75f, .feed = static_cast<float>(keep), .grain = true});
            break;
        }
        case Style::kCascade: {
            if (every(2) != 0) break;
            const int copies = cascade_copies(amount_);
            const float fall = cascade_gain(length_);
            float gain = 1.0f / std::sqrt(1.0f + 0.25f * static_cast<float>(copies));
            for (int k = 0; k < copies; ++k, gain *= fall)
                play_octaves({.back = steps(2 + 0.5 * k), .length = steps(2), .gain = gain, .wait = steps(0.5 * k)});
            break;
        }
        case Style::kStutter: {
            const StutterSize size = stutter_size(amount_);
            const int times = stutter_times(length_);
            // A run that speeds up plays its first half in slices twice as long.
            const int64_t slices = static_cast<int64_t>(times) * (size.speeds_up ? 2 : 1);
            const int64_t slice = every(slices);
            if (slice == 0) anchor_ = static_cast<double>(write_);
            const bool slow = size.speeds_up && slice < slices / 2;
            if (slow && slice % 2 != 0) break;
            const double len = steps(static_cast<double>(size.step)) * (size.speeds_up && !slow ? 0.5 : 1.0);
            const double since = static_cast<double>((write_ - static_cast<uint32_t>(anchor_)) & mask_);
            play_octaves({.back = len + since, .length = len});
            break;
        }
        case Style::kSwap: {
            if (chance() >= swap_chance(length_)) {
                play_octaves({.back = step_, .length = step_});
                break;
            }
            switch (pick(swap_kinds(amount_))) {
            case 0: play_octaves({.back = step_, .length = step_, .backwards = true}); break;
            case 1: play_octaves({.back = step_, .length = step_, .semitones = -12.0f}); break;
            case 2: play_octaves({.back = steps(2), .length = step_, .semitones = 12.0f}); break;
            default: play_octaves({.back = steps(3), .length = step_}); break;
            }
            break;
        }
        case Style::kLadder: {
            const int rungs = ladder_notes(amount_);
            const int rung = static_cast<int>(every(rungs));
            const float length = ladder_length(length_);
            const auto play_rung = [&](float direction, float gain) {
                play({.back = steps(2), .length = steps(static_cast<double>(length)), .semitones = direction * kLadder[rung], .gain = gain, .grain = true});
            };
            if (octaves_ == Octaves::kUpDown) {
                play_rung(1.0f, 0.7071f);
                play_rung(-1.0f, 0.7071f);
            } else {
                play_rung(octaves_ == Octaves::kDown ? -1.0f : 1.0f, 1.0f);
            }
            break;
        }
        case Style::kEchoes:
        case Style::kSkip:
        case Style::kPrism: {
            const int count = tap_count(style_, amount_);
            const float feed = tap_feedback(style_, length_);
            float power = 0.0f;
            for (int k = 0; k < count; ++k) power += tap_gain(k) * tap_gain(k);
            for (int k = 0; k < count; ++k) {
                const Stretch tap{.back = steps(static_cast<double>(tap_step(style_, k))),
                                  .length = step_,
                                  .semitones = style_ == Style::kPrism ? prism_semitones(octaves_, k) : 0.0f,
                                  .gain = tap_gain(k) / std::sqrt(power),
                                  .feed = k + 1 == count ? feed * std::sqrt(power) / tap_gain(k) : 0.0f};
                if (style_ == Style::kPrism) play(tap);
                else play_octaves(tap);
            }
            break;
        }
        }
    }

    void mist_grain() noexcept {
        const float rate = mist_rate(amount_), size = mist_seconds(length_);
        onset_ += sr_ / static_cast<double>(rate) * static_cast<double>(0.5f + chance());
        const float overlap = std::min(rate * size, static_cast<float>(kVoices) / 2.0f);
        const double length = static_cast<double>(size) * sr_;
        Stretch s{.back = length + static_cast<double>(chance()) * steps(2),
                  .length = length,
                  .gain = 1.0f / std::sqrt(std::max(1.0f, 0.5f * overlap)),
                  .grain = true};
        if (octaves_ == Octaves::kUpDown) {
            s.semitones = chance() < 0.5f ? 12.0f : -12.0f;
            play(s);
        } else {
            play_octaves(s);
        }
    }

    // ---- rendering ----

    // Runs the voices over `n` (<= kRun) samples, then records the input and what feeds back.
    void render(const float* l, const float* r, float* out_l, float* out_r, uint32_t n) noexcept {
        std::fill(out_l, out_l + n, 0.0f);
        std::fill(out_r, out_r + n, 0.0f);
        float back_l[kRun] = {}, back_r[kRun] = {};
        const double wobble = std::exp2(static_cast<double>(wobble_depth_ * dsp::sin2pi(wobble_phase_)));
        for (Voice& v : voices_) {
            if (!v.active) continue;
            uint32_t from = 0;
            if (v.wait > 0) {
                from = std::min(v.wait, n);
                v.wait -= from;
                if (from == n) continue;
            }
            const uint32_t to = std::min(n, from + (v.length - v.age));
            const float* a = ring_[0].data();
            const float* b = ring_[1].data();
            for (uint32_t i = from; i < to; ++i) {
                const auto whole = static_cast<int64_t>(v.pos);
                const auto t = static_cast<float>(v.pos - static_cast<double>(whole));
                const auto k = static_cast<uint32_t>(whole);
                const uint32_t k0 = (k - 1) & mask_, k1 = k & mask_, k2 = (k + 1) & mask_, k3 = (k + 2) & mask_;
                const float edge = std::min(1.0f, static_cast<float>(std::min(v.age, v.length - 1 - v.age)) * v.fade);
                const float g = edge * edge * (3.0f - 2.0f * edge);
                const float sl = g * v.gain_l * dsp::hermite(a[k0], a[k1], a[k2], a[k3], t);
                const float sr = g * v.gain_r * dsp::hermite(b[k0], b[k1], b[k2], b[k3], t);
                out_l[i] += sl;
                out_r[i] += sr;
                back_l[i] += v.feed * sl;
                back_r[i] += v.feed * sr;
                v.pos += v.inc * wobble;
                v.inc *= v.sweep;
                v.level = g;
                ++v.age;
            }
            if (v.age >= v.length) v.active = false;
            if (v.pos < static_cast<double>(size_)) v.pos += static_cast<double>(size_);
        }
        if (held_now_) return;
        for (uint32_t i = 0; i < n; ++i) {
            ring_[0][write_] = dsp::flush(l[i] + dsp::soft_clip(back_l[i]));
            ring_[1][write_] = dsp::flush(r[i] + dsp::soft_clip(back_r[i]));
            write_ = (write_ + 1) & mask_;
        }
    }

    // ---- the wet sound ----

    void color(int kind, uint32_t n) noexcept {
        if (kind != color_) {
            color_ = kind;
            const auto rate = sr_;
            for (int c = 0; c < 2; ++c) {
                if (kind == 2) {
                    color_a_[c].set(dsp::Biquad::kHighpass, 320.0f, 0.8f, 0.0f, rate);
                    color_b_[c].set(dsp::Biquad::kLowpass, 2600.0f, 1.4f, 0.0f, rate);
                } else {
                    color_b_[c].set(dsp::Biquad::kLowpass, kind == 1 ? 9000.0f : 6500.0f, 0.7f, 0.0f, rate);
                }
            }
        }
        float* wet[2] = {wet_l_.data(), wet_r_.data()};
        if (kind == 1) {
            // Ten bits at a quarter of 48 kHz.
            const float inc = 12000.0f / static_cast<float>(sr_);
            for (uint32_t i = 0; i < n; ++i) {
                crush_phase_ += inc;
                const bool take = crush_phase_ >= 1.0f;
                if (take) crush_phase_ -= 1.0f;
                for (int c = 0; c < 2; ++c) {
                    if (take) held_[c] = std::round(wet[c][i] * 512.0f) / 512.0f;
                    wet[c][i] = color_b_[c].process(held_[c]);
                }
            }
        } else if (kind != 0) {
            for (int c = 0; c < 2; ++c)
                for (uint32_t i = 0; i < n; ++i) {
                    const float x = wet[c][i];
                    wet[c][i] = kind == 2 ? color_b_[c].process(color_a_[c].process(x)) : color_b_[c].process(dsp::soft_clip(1.8f * x) / 1.5f);
                }
        }
        for (int c = 0; c < 2; ++c) {
            color_a_[c].flush_state();
            color_b_[c].flush_state();
        }
    }

    void tone(float tilt, uint32_t n) noexcept {
        if (tilt != tone_key_) {
            tone_key_ = tilt;
            for (int c = 0; c < 2; ++c) {
                low_[c].set(dsp::Biquad::kLowShelf, 650.0f, 0.6f, -9.0f * tilt, sr_);
                high_[c].set(dsp::Biquad::kHighShelf, 2200.0f, 0.6f, 9.0f * tilt, sr_);
            }
        }
        if (tilt == 0.0f) return;
        float* wet[2] = {wet_l_.data(), wet_r_.data()};
        for (int c = 0; c < 2; ++c) {
            for (uint32_t i = 0; i < n; ++i) wet[c][i] = high_[c].process(low_[c].process(wet[c][i]));
            low_[c].flush_state();
            high_[c].flush_state();
        }
    }

    void space(float amount, int mode, uint32_t n, const BuiltinContext& ctx) noexcept {
        if (space_ < 0.0f) space_ = amount;
        if (amount == 0.0f && space_ < 1e-4f) {
            space_ = 0.0f;
            if (!room_rests_) {
                reverb_->reset();
                room_rests_ = true;
            }
            return;
        }
        room_rests_ = false;
        // The Reverb's own parameters, by its ids: all wet, a tail that grows with Space.
        const auto set = [&](std::string_view id, float v) {
            for (std::size_t i = 0; i < kReverbDescriptor.params.size(); ++i)
                if (id == kReverbDescriptor.params[i]) space_params_[i] = v;
        };
        set("mode2", kSpaceModes[mode]);
        set("mix", 100.0f);
        set("dry", 0.0f);
        set("decay", 1.2f + 4.0f * amount);
        std::copy(wet_l_.begin(), wet_l_.begin() + n, room_l_.begin());
        std::copy(wet_r_.begin(), wet_r_.begin() + n, room_r_.begin());
        reverb_->process(room_l_.data(), room_r_.data(), n, space_params_.data(), ctx, reverb_readouts_.data());
        for (uint32_t i = 0; i < n; ++i) {
            space_ += (amount - space_) * 0.001f;
            wet_l_[i] += space_ * room_l_[i];
            wet_r_[i] += space_ * room_r_[i];
        }
    }

    void write_readouts(float peak, float* ro) const noexcept {
        ro[0] = dsp::gain_to_db(peak);
        std::fill(ro + 1, ro + 1 + 3 * kShown, 0.0f);
        uint32_t k = 0;
        // The newest first.
        for (std::size_t i = 0; i < kVoices && k < kShown; ++i) {
            const Voice& v = voices_[(next_ + kVoices - 1 - i) % kVoices];
            if (!v.active || v.wait > 0) continue;
            const uint32_t back = (write_ - static_cast<uint32_t>(static_cast<int64_t>(v.pos))) & mask_;
            ro[1 + 3 * k] = static_cast<float>(back / sr_);
            ro[2 + 3 * k] = v.semitones + (v.sweep != 1.0 ? 12.0f * static_cast<float>(std::log2(std::fabs(v.inc))) - v.semitones : 0.0f);
            ro[3 + 3 * k] = v.level * std::min(1.0f, std::max(v.gain_l, v.gain_r));
            ++k;
        }
    }

    double sr_ = 48000.0;
    std::vector<float> ring_[2];
    uint32_t size_ = 1, mask_ = 0, write_ = 0;
    std::array<Voice, kVoices> voices_{};
    std::size_t next_ = 0;
    Style style_ = Style::kStack;
    Octaves octaves_ = Octaves::kUnison;
    double beats_ = 0.0, step_ = 12000.0, onset_ = 0.0, anchor_ = 0.0;
    int64_t tick_ = -1;
    float amount_ = 0.5f, length_ = 0.5f, smooth_ = 0.7f, width_ = 0.6f, side_ = 1.0f;
    float wobble_phase_ = 0.0f, wobble_depth_ = 0.0f;
    bool reverse_ = false, held_now_ = false;
    dsp::Rng rng_;
    dsp::Biquad low_[2], high_[2], color_a_[2], color_b_[2];
    float tone_key_ = 1000.0f, held_[2] = {}, crush_phase_ = 0.0f, mix_ = -1.0f, space_ = -1.0f;
    int color_ = -1;
    std::unique_ptr<BuiltinProcessor> reverb_;
    std::array<float, 32> space_params_{};
    std::vector<float> reverb_readouts_, wet_l_, wet_r_, room_l_, room_r_;
    bool room_rests_ = true;
    dsp::OutputGain output_;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<Weave>(); }

} // namespace

extern const BuiltinDescriptor kWeaveDescriptor;
const BuiltinDescriptor kWeaveDescriptor{"weave", kParamIds, kReadouts.ids, &create, kIdle, kDefaults};

} // namespace dstudio
