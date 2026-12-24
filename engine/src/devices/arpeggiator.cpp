// Arpeggiator: a note effect. It takes the keys held on the track and plays
// them one after the other, in a pattern of up to 32 steps, into the
// instrument behind it. Audio passes through.
//
// Timing: steps are `rate` apart on the song's quarter-note grid. With
// Retrigger a new chord starts the pattern at its own first note; without it
// the steps stay on the grid from bar 1, whenever the keys go down. While the
// transport stands still the same clock runs on at the tempo. A step's frame
// is rounded up, so a chord that starts on a step is always in before it.
//
// Lanes: velocity (percent of the key's), octave, gate, chance and swing per
// step; the Gate, Chance and Swing dials scale their lanes. A tied step holds
// its note through the next one. Swing delays every second step only.
//
// Notes: Held plays the keys over 1 to 4 octaves; Snap moves them onto the
// scale; Climb walks up the scale from the lowest key, as many notes as Held
// would play. Notes outside Low..High come in by octaves.
//
// Randomness (Random pattern, Chance) is a hash of the song position, so a
// bounce plays what was heard.
#include "builtin.hpp"
#include "dsp.hpp"

#include <algorithm>
#include <array>
#include <cmath>

namespace dstudio {
namespace {

constexpr uint32_t kSteps = 32;

enum Param : uint32_t {
    kPattern, kRate, kOctaves, kRepeats, kLatch, kRetrigger, kStepCount, kGate, kSwing, kChance,
    kMode, kKeySync, kRoot, kScale, kNotes, kLow, kHigh,
    kVelocityLane, kOctaveLane = kVelocityLane + kSteps, kGateLane = kOctaveLane + kSteps, kChanceLane = kGateLane + kSteps,
    kSwingLane = kChanceLane + kSteps, kTieLane = kSwingLane + kSteps, kParamCount = kTieLane + kSteps
};

#define LANE(p)                                                                                                     \
    p "1", p "2", p "3", p "4", p "5", p "6", p "7", p "8", p "9", p "10", p "11", p "12", p "13", p "14", p "15",   \
        p "16", p "17", p "18", p "19", p "20", p "21", p "22", p "23", p "24", p "25", p "26", p "27", p "28",      \
        p "29", p "30", p "31", p "32"
constexpr const char* kParams[kParamCount] = {
    "pattern", "rate", "octaves", "repeats", "latch", "retrigger", "steps", "gate", "swing", "chance", "mode", "keySync",
    "root", "scale", "notes", "low", "high", LANE("v"), LANE("o"), LANE("g"), LANE("c"), LANE("s"), LANE("t")};
#undef LANE

// Readouts: the step that plays (-1 = none), then the 128 keys the pattern
// runs over as bits, 22 to a float.
constexpr uint32_t kBitsPer = 22;
constexpr const char* kReadouts[] = {"step", "keys0", "keys1", "keys2", "keys3", "keys4", "keys5"};
constexpr float kIdle[] = {-1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};

constexpr std::array<float, kParamCount> make_defaults() {
    std::array<float, kParamCount> d{};
    d[kPattern] = 2.0f;
    d[kRate] = 14.0f; // 1/16
    d[kOctaves] = 2.0f;
    d[kRepeats] = 1.0f;
    d[kRetrigger] = 1.0f;
    d[kStepCount] = 16.0f;
    d[kGate] = 85.0f;
    d[kChance] = 100.0f;
    d[kKeySync] = 1.0f;
    d[kNotes] = 2741.0f; // C major
    d[kLow] = 36.0f;
    d[kHigh] = 96.0f;
    for (uint32_t i = 0; i < kSteps; ++i) d[kVelocityLane + i] = d[kGateLane + i] = d[kChanceLane + i] = d[kSwingLane + i] = 100.0f;
    return d;
}
constexpr auto kDefaults = make_defaults();

enum Pattern : int {
    kUp, kDown, kUpDown, kDownUp, kUpDownRepeat, kDownUpRepeat, kConverge, kDiverge, kRandom, kThumb, kPinky, kChord,
    kAsPlayed, kPatternCount
};
enum Mode : int { kHeld, kSnap, kClimb };

// SplitMix64: a well mixed 0..1 value for every n.
float hash01(uint64_t n) noexcept {
    uint64_t x = n + 0x9E3779B97F4A7C15u;
    x = (x ^ (x >> 30)) * 0xBF58476D1CE4E5B9u;
    x = (x ^ (x >> 27)) * 0x94D049BB133111EBu;
    return static_cast<float>((x ^ (x >> 31)) >> 40) / 16777216.0f;
}

int whole(float v, int lo, int hi) noexcept { return std::clamp(static_cast<int>(std::lround(v)), lo, hi); }

// Which of `n` notes, low to high, is the pattern's `turn`-th.
uint32_t pattern_note(int pattern, uint64_t turn, uint32_t n, uint64_t seed) noexcept {
    if (n <= 1) return 0;
    const uint32_t last = n - 1;
    const auto wrap = [&](uint32_t period) { return static_cast<uint32_t>(turn % period); };
    switch (pattern) {
    case kDown: return last - wrap(n);
    case kUpDown:
    case kDownUp: {
        const uint32_t k = wrap(2 * last);
        const uint32_t up = k <= last ? k : 2 * last - k;
        return pattern == kUpDown ? up : last - up;
    }
    case kUpDownRepeat:
    case kDownUpRepeat: {
        const uint32_t k = wrap(2 * n);
        const uint32_t up = k <= last ? k : 2 * n - 1 - k;
        return pattern == kUpDownRepeat ? up : last - up;
    }
    case kConverge:
    case kDiverge: {
        const uint32_t k = pattern == kConverge ? wrap(n) : last - wrap(n);
        return k % 2 == 0 ? k / 2 : last - k / 2;
    }
    case kRandom: return std::min(last, static_cast<uint32_t>(hash01(seed) * static_cast<float>(n)));
    case kThumb: {
        const uint32_t k = wrap(2 * last);
        return k % 2 == 0 ? 0 : 1 + k / 2;
    }
    case kPinky: {
        const uint32_t k = wrap(2 * last);
        return k % 2 == 0 ? k / 2 : last;
    }
    default: return wrap(n); // Up, As played
    }
}

class Arpeggiator final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t) override { rate_ = sample_rate > 0.0 ? sample_rate : 48000.0; }

    void reset() noexcept override {
        key_count_ = sounding_count_ = pool_count_ = 0;
        active_ = false;
        step_ = -1;
    }

    void process(float*, float*, uint32_t frames, const float* p, const BuiltinContext& ctx,
                 float* readouts) noexcept override {
        const RtTransport* const t = ctx.transport;
        const bool playing = t != nullptr && t->playing;
        const double tempo = t != nullptr && t->tempo_bpm > 0.0 ? t->tempo_bpm : 120.0;
        const double per_frame = tempo / 60.0 / rate_; // quarter notes
        const double now = playing ? t->beats() + ctx.offset * per_frame : clock_;
        const double q = static_cast<double>(dsp::table_at(dsp::kDivisionQuarters, p[kRate]));
        const bool retrigger = p[kRetrigger] >= 0.5f;
        const bool latch = p[kLatch] >= 0.5f;

        if (active_ && (playing != was_playing_ || std::fabs(now - clock_) > 1e-3)) {
            // The song moved under the pattern: go on from the same step.
            next_ += now - clock_;
            if (!retrigger && playing) to_grid(now, q);
        }
        if (!latch || (was_playing_ && !playing)) drop_released();
        if (q != q_) {
            next_ = std::max(now, next_ - q_ + q);
            if (active_ && !retrigger && playing) to_grid(now, q);
            q_ = q;
        }
        if (active_ && key_count_ == 0) stop();
        was_playing_ = playing;

        const MidiEvent* e = ctx.events;
        const MidiEvent* const end = e + ctx.event_count;
        for (uint32_t pos = 0;;) {
            // The earliest of: a sounding note's end, an event of the track, the next step.
            uint32_t off = 0;
            for (uint32_t i = 1; i < sounding_count_; ++i)
                if (sounding_[i].left < sounding_[off].left) off = i;
            const uint32_t t_off = sounding_count_ > 0 ? at(sounding_[off].left, frames) : frames;
            const uint32_t t_event = e != end ? std::min(e->offset, frames - 1) : frames;
            const uint32_t t_step = active_ ? at((next_ + delay(p) * q - now) / per_frame, frames) : frames;
            const uint32_t first = std::min({t_off, t_event, t_step});
            if (first >= frames) break;
            pos = std::max(pos, first);
            if (t_off == first) {
                release(ctx, off, pos);
            } else if (t_event == first) {
                key(*e++, pos, now + pos * per_frame, q, retrigger, latch, playing, ctx);
            } else {
                step(p, pos, q, per_frame, playing, ctx);
            }
        }
        for (uint32_t i = 0; i < sounding_count_; ++i) sounding_[i].left -= frames;
        clock_ = now + frames * per_frame;

        readouts[0] = static_cast<float>(step_);
        for (uint32_t i = 0; i < 6; ++i) readouts[1 + i] = 0.0f;
        for (uint32_t i = 0; i < pool_count_; ++i)
            readouts[1 + pool_[i].pitch / kBitsPer] += static_cast<float>(1u << (pool_[i].pitch % kBitsPer));
    }

private:
    struct Key {
        uint8_t pitch = 0;
        uint8_t velocity = 0;
        bool down = false; // false: let go, kept by Latch
    };
    struct Sounding {
        double left = 0.0; // frames until it ends, from the start of this call
        uint8_t pitch = 0;
    };
    static constexpr uint32_t kMaxKeys = 32, kMaxPool = 4 * kMaxKeys, kMaxSounding = 128;

    // The frame of a time that is `x` frames from now, never in the past; `frames` = later.
    static uint32_t at(double x, uint32_t frames) noexcept {
        if (!(x > 0.0)) return 0;
        const double f = std::ceil(x - 1e-6);
        return f >= frames ? frames : static_cast<uint32_t>(f);
    }

    static uint32_t steps(const float* p) noexcept { return static_cast<uint32_t>(whole(p[kStepCount], 1, kSteps)); }
    static bool tied(const float* p, uint32_t i) noexcept { return i + 1 < steps(p) && p[kTieLane + i] >= 0.5f; }
    uint32_t index(const float* p) const noexcept { return static_cast<uint32_t>(cell_ % steps(p)); }

    // How late a step starts, in steps.
    static double swing(const float* p, uint32_t i) noexcept {
        return i % 2 == 0 ? 0.0 : std::clamp(static_cast<double>(p[kSwing] * p[kSwingLane + i]) / 1e4, 0.0, 0.75);
    }
    double delay(const float* p) const noexcept { return swing(p, index(p)); }

    // The next step on the grid from bar 1 (a key a little late still gets the step it was meant for).
    void to_grid(double now, double q) noexcept {
        const double k = std::max(0.0, std::ceil(now / q - 0.1));
        cell_ = static_cast<uint64_t>(k);
        next_ = k * q;
    }

    void stop() noexcept {
        active_ = false;
        step_ = -1;
        pool_count_ = 0;
    }

    void remove_key(uint32_t i) noexcept {
        for (; i + 1 < key_count_; ++i) keys_[i] = keys_[i + 1];
        --key_count_;
    }
    void drop_released() noexcept {
        for (uint32_t i = key_count_; i-- > 0;)
            if (!keys_[i].down) remove_key(i);
    }

    void release(const BuiltinContext& ctx, uint32_t i, uint32_t offset) noexcept {
        ctx.notes_out->emit(offset, 0x80, sounding_[i].pitch, 64);
        sounding_[i] = sounding_[--sounding_count_];
    }

    void key(const MidiEvent& ev, uint32_t offset, double beat, double q, bool retrigger, bool latch, bool playing,
             const BuiltinContext& ctx) noexcept {
        const uint8_t kind = ev.status & 0xF0;
        const bool on = kind == 0x90 && ev.data2 > 0;
        if (!on && kind != 0x80 && kind != 0x90) {
            if (kind == 0xB0 && (ev.data1 == 120 || ev.data1 == 123)) {
                key_count_ = 0;
                while (sounding_count_ > 0) release(ctx, sounding_count_ - 1, offset);
                stop();
            }
            ctx.notes_out->emit(offset, ev.status, ev.data1, ev.data2);
            return;
        }
        uint32_t i = 0;
        while (i < key_count_ && keys_[i].pitch != ev.data1) ++i;
        if (!on) {
            // A key that went down before the effect was there ends as it is.
            if (i == key_count_) ctx.notes_out->emit(offset, ev.status, ev.data1, ev.data2);
            else if (latch) keys_[i].down = false;
            else remove_key(i);
            if (key_count_ == 0) stop();
            return;
        }
        const bool fresh = std::none_of(keys_, keys_ + key_count_, [](const Key& k) { return k.down; });
        if (fresh) key_count_ = 0; // a latched chord ends where the next one starts
        else if (i < key_count_) remove_key(i);
        if (key_count_ < kMaxKeys) keys_[key_count_++] = Key{ev.data1, ev.data2, true};
        if (active_ && !(fresh && retrigger)) return;
        if (!retrigger && playing) {
            to_grid(beat, q);
        } else {
            cell_ = 0;
            next_ = beat;
        }
        next_ = std::max(next_, beat - 0.1 * q);
        active_ = true;
    }

    // The notes the pattern runs over, inside Low..High without doubles; sorted unless `played`.
    void build_pool(const float* p, bool played, uint32_t octaves) noexcept {
        const int lo = whole(p[kLow], 0, 127), hi = std::max(lo, whole(p[kHigh], 0, 127));
        const int mode = whole(p[kMode], kHeld, kClimb);
        const auto notes = static_cast<uint32_t>(whole(p[kNotes], 0, 4095));
        const auto in_scale = [&](int pitch) { return notes == 0 || (notes >> (pitch % 12) & 1u) != 0; };
        pool_count_ = 0;
        const auto add = [&](int pitch, uint8_t velocity) {
            while (pitch < lo) pitch += 12;
            while (pitch > hi) pitch -= 12;
            if (pitch < lo) return;
            for (uint32_t i = 0; i < pool_count_; ++i)
                if (pool_[i].pitch == pitch) return;
            if (pool_count_ < kMaxPool) pool_[pool_count_++] = Key{static_cast<uint8_t>(pitch), velocity, true};
        };
        for (uint32_t o = 0; o < octaves; ++o)
            for (uint32_t i = 0; i < key_count_; ++i) {
                int pitch = keys_[i].pitch + 12 * static_cast<int>(o);
                if (mode == kSnap) // the nearest note of the scale, the lower one of two
                    for (int d = 0; d < 12; ++d) {
                        if (pitch >= d && in_scale(pitch - d)) { pitch -= d; break; }
                        if (in_scale(pitch + d)) { pitch += d; break; }
                    }
                add(pitch, keys_[i].velocity);
            }
        if (!played || mode == kClimb)
            std::sort(pool_, pool_ + pool_count_, [](const Key& a, const Key& b) { return a.pitch < b.pitch; });
        if (mode != kClimb || pool_count_ == 0) return;
        const uint32_t n = pool_count_;
        const uint8_t velocity = pool_[0].velocity;
        int pitch = pool_[0].pitch;
        pool_count_ = 0;
        for (; pool_count_ < n && pitch <= hi; ++pitch)
            if (in_scale(pitch)) pool_[pool_count_++] = Key{static_cast<uint8_t>(pitch), velocity, true};
    }

    void step(const float* p, uint32_t offset, double q, double per_frame, bool playing, const BuiltinContext& ctx) noexcept {
        const uint32_t count = steps(p), i = index(p);
        const uint64_t cell = cell_++;
        const auto seed = playing ? static_cast<uint64_t>(std::llround(next_ * 960.0)) : ++free_seed_;
        next_ += q;
        step_ = static_cast<int32_t>(i);
        if (i > 0 && tied(p, i - 1) && cell > 0) return; // the note before goes on

        const int pattern = whole(p[kPattern], 0, kPatternCount - 1);
        const auto octaves = static_cast<uint32_t>(whole(p[kOctaves], 1, 4));
        // Steps that start a note, counted from the pattern's first.
        uint64_t turn = 0, per_cycle = 0;
        for (uint32_t k = 0; k < count; ++k) {
            const bool starts = k == 0 || !tied(p, k - 1);
            turn += starts && k < i ? 1u : 0u;
            per_cycle += starts ? 1u : 0u;
        }
        turn = (turn + cell / count * per_cycle) / static_cast<uint64_t>(whole(p[kRepeats], 1, 8));

        build_pool(p, pattern == kAsPlayed, pattern == kChord ? 1u : octaves);
        const float chance = p[kChance] * p[kChanceLane + i] / 1e4f;
        if (pool_count_ == 0 || (chance < 1.0f && hash01(seed * 2 + 1) >= chance)) return;

        uint32_t last = i;
        while (tied(p, last)) ++last;
        const double gate = std::clamp(static_cast<double>(p[kGate] * p[kGateLane + last]) / 1e4, 0.0, 1.0);
        const double length = (static_cast<double>(last - i) + swing(p, last) - swing(p, i) + gate) * q / per_frame;
        const double ends = offset + std::max(length, 0.003 * rate_);
        const int lift = 12 * whole(p[kOctaveLane + i], -2, 2);
        const float level = std::clamp(p[kVelocityLane + i] / 100.0f, 0.0f, 1.0f);
        if (pattern == kChord) {
            const int up = 12 * static_cast<int>(turn % octaves);
            for (uint32_t k = 0; k < pool_count_; ++k) play(p, ctx, offset, pool_[k], lift + up, level, ends);
        } else {
            play(p, ctx, offset, pool_[pattern_note(pattern, turn, pool_count_, seed * 2)], lift, level, ends);
        }
    }

    void play(const float* p, const BuiltinContext& ctx, uint32_t offset, const Key& k, int lift, float level,
              double ends) noexcept {
        const int lo = whole(p[kLow], 0, 127), hi = std::max(lo, whole(p[kHigh], 0, 127));
        int pitch = k.pitch + lift;
        while (pitch > hi) pitch -= 12;
        while (pitch < lo) pitch += 12;
        if (pitch > hi) return;
        const int velocity = std::max(1, whole(static_cast<float>(k.velocity) * level, 0, 127));
        for (uint32_t i = 0; i < sounding_count_; ++i)
            if (sounding_[i].pitch == pitch) { // the key goes down again
                release(ctx, i, offset);
                break;
            }
        if (level <= 0.0f || sounding_count_ == kMaxSounding) return;
        ctx.notes_out->emit(offset, 0x90, static_cast<uint8_t>(pitch), static_cast<uint8_t>(velocity));
        sounding_[sounding_count_++] = Sounding{ends, static_cast<uint8_t>(pitch)};
    }

    double rate_ = 48000.0;
    double clock_ = 0.0; // quarter notes at the start of the next call
    double next_ = 0.0;  // where the next step starts, before its swing
    double q_ = 0.25;    // step length the pattern runs at
    uint64_t cell_ = 0;  // the next step, counted from the pattern's (or the song's) start
    uint64_t free_seed_ = 0;
    int32_t step_ = -1;
    bool active_ = false;
    bool was_playing_ = false;
    Key keys_[kMaxKeys];
    uint32_t key_count_ = 0;
    Key pool_[kMaxPool];
    uint32_t pool_count_ = 0;
    Sounding sounding_[kMaxSounding];
    uint32_t sounding_count_ = 0;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<Arpeggiator>(); }

} // namespace

extern const BuiltinDescriptor kArpeggiatorDescriptor;
const BuiltinDescriptor kArpeggiatorDescriptor{"arpeggiator", kParams, kReadouts, &create, kIdle, kDefaults,
                                               false, 0, false, true, true};

} // namespace dstudio
