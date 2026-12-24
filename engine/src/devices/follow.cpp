// Follow: a note effect. It plays chords, a melody or a bass line that fit the
// song's chord, whatever keys are played, into the instrument behind it. Audio
// passes through.
//
// Keyswitch layout: the first octave from `keyStart` picks what the keys above
// play (C chord, D melody, E bass) and holds F hold, G octave down, A octave
// up. Zones layout: the first octave from `zoneStart` has only F, G and A; the
// next one plays the bass, the one after it chords, the rest the melody.
//
// The chord arrives in two parameters that the session fills with lanes, so it
// changes on the exact frame: `chord` = root + 12 * bass + 144 * scale (the
// pitch classes that fit, bit 0 = C), `tones` = the chord's notes above its
// root as bits. (`source` only matters to the session.) Notes that are down when it changes move with it.
//
// Chord and bass keys count steps of the scale from the chord's root: every C
// plays the chord itself, D what is built on the next note of the scale.
// Melody keys stay where they are and move up to the next note of the scale.
#include "builtin.hpp"

#include <algorithm>
#include <array>
#include <bit>
#include <cmath>
#include <vector>

namespace dstudio {

extern const BuiltinDescriptor kArpeggiatorDescriptor;

namespace {

enum Param : uint32_t {
    kLayout, kKeyStart, kZoneStart, kPlay, kOctave, kHold, kArp, kPattern, kRate, kOctaves, kRetrigger, kLow, kHigh,
    kChord, kTones, kSource, kTouch, kParamCount
};
constexpr const char* kParams[kParamCount] = {"layout", "keyStart", "zoneStart", "play",      "octave", "hold", "arp",  "pattern",
                                              "rate",   "octaves",  "retrigger", "low", "high", "chord", "tones", "source", "touch"};
constexpr float kDefaults[kParamCount] = {0, 2, 1, 0, 0, 0, 0, 2, 14, 1, 1, 36, 96, 144.0f * 2741.0f, 145.0f, 0, 0};

// Readouts: what the keys play, the octave shift, Hold, then the 128 keys that
// are down as bits, 22 to a float, and the `touch` they belong to.
constexpr uint32_t kBitsPer = 22;
constexpr const char* kReadouts[] = {"play", "octave", "hold", "keys0", "keys1", "keys2", "keys3", "keys4", "keys5", "touch"};

// The Arpeggiator's parameters this effect sets (its other ones stay at their defaults).
struct ArpParam {
    uint32_t arp;
    Param own;
};
constexpr ArpParam kArpParams[] = {{0, kPattern}, {1, kRate}, {2, kOctaves}, {5, kRetrigger}, {15, kLow}, {16, kHigh}};

enum Play : uint8_t { kPlayChord, kPlayMelody, kPlayBass, kSwitch };

int whole(float v, int lo, int hi) noexcept { return std::clamp(static_cast<int>(std::lround(v)), lo, hi); }

// Steps of the major scale up to each key of an octave; a black key counts as the white one above it.
constexpr int kStepOfKey[12] = {0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6};

struct Chord {
    int root = 0, bass = 0;
    uint32_t scale = 0, tones = 0;

    static Chord from(const float* p) noexcept {
        const auto packed = static_cast<uint32_t>(std::max(0L, std::lround(p[kChord])));
        Chord c;
        c.root = static_cast<int>(packed % 12);
        c.bass = static_cast<int>(packed / 12 % 12);
        c.scale = packed / 144 & 0xFFF;
        if (c.scale == 0) c.scale = 0xFFF;
        c.tones = static_cast<uint32_t>(std::max(0L, std::lround(p[kTones]))) & 0xFFFFFF;
        return c;
    }
    bool operator==(const Chord&) const = default;

    // The root in the octave of `key`, at most half an octave from its C.
    int base(int key) const noexcept { return key / 12 * 12 + (root > 6 ? root - 12 : root); }

    // Semitones from the root up to its `step`-th scale note.
    int above(int step) const noexcept {
        const int count = std::popcount(scale);
        int left = step % count, up = 0;
        // The root itself may be outside of the scale: step 0 is the first note at or above it.
        for (;; ++up)
            if ((scale >> ((root + up) % 12) & 1u) != 0 && left-- == 0) return up + step / count * 12;
    }

    // Calls `add` with every note `key` plays.
    template <class F>
    void each(Play play, int key, F&& add) const noexcept {
        const int step = kStepOfKey[key % 12];
        if (play == kPlayMelody) {
            while ((scale >> (key % 12) & 1u) == 0) ++key;
            add(key);
        } else if (play == kPlayBass) {
            add(step == 0 ? base(key) + (bass - root + 12) % 12 - (bass != root ? 12 : 0) : base(key) + above(step));
        } else if (step == 0) {
            if (bass != root) add(base(key) + (bass - root + 12) % 12 - 12);
            for (int i = 0; i < 24; ++i)
                if ((tones >> i & 1u) != 0) add(base(key) + i);
        } else {
            for (int i = 0; i < 3; ++i) add(base(key) + above(step + 2 * i));
        }
    }
};

class Follow final : public BuiltinProcessor {
public:
    void prepare(double sample_rate, uint32_t max_block) override {
        arp_ = kArpeggiatorDescriptor.create();
        arp_->prepare(sample_rate, max_block);
        arp_params_.assign(kArpeggiatorDescriptor.defaults.begin(), kArpeggiatorDescriptor.defaults.end());
        arp_readouts_.resize(kArpeggiatorDescriptor.readouts.size());
    }

    void reset() noexcept override {
        key_count_ = 0;
        direct_.on.fill(0);
        chords_.on.fill(0);
        arp_->reset();
    }

    void process(float*, float*, uint32_t frames, const float* p, const BuiltinContext& ctx,
                 float* readouts) noexcept override {
        const bool playing = ctx.transport != nullptr && ctx.transport->playing;
        // The panel's settings hold until a switch key changes them; playback starts from them.
        // `touch` changes when the panel sets them again to what they were.
        const bool set = (playing && !was_playing_) || p[kTouch] != seen_touch_;
        seen_touch_ = p[kTouch];
        const auto follow = [&](Param i, int lo, int hi, int& now, float& seen) {
            if (set || p[i] != seen) now = whole(p[i], lo, hi);
            seen = p[i];
        };
        follow(kPlay, kPlayChord, kPlayBass, play_, seen_play_);
        follow(kOctave, -3, 3, octave_, seen_octave_);
        follow(kHold, 0, 1, hold_, seen_hold_);
        if (hold_ == 0 || (was_playing_ && !playing)) drop_released();
        was_playing_ = playing;
        arp_on_ = p[kArp] >= 0.5f;
        chord_ = Chord::from(p);
        zones_ = p[kLayout] >= 0.5f;
        first_ = 12 * (1 + whole(p[zones_ ? kZoneStart : kKeyStart], 0, 5));

        direct_.count = chords_.count = 0;
        // Keys that end on this very frame are let go before the chord moves the others.
        bool moved = false;
        for (uint32_t i = 0; i < ctx.event_count; ++i) {
            const MidiEvent& e = ctx.events[i];
            const uint32_t offset = std::min(e.offset, frames - 1);
            const uint8_t kind = e.status & 0xF0;
            const bool off = kind == 0x80 || (kind == 0x90 && e.data2 == 0);
            if (!moved && !(off && offset == 0)) {
                sound(0);
                moved = true;
            }
            if (off) key_up(e, offset);
            else if (kind == 0x90) key_down(e, offset);
            else other(e, offset);
            if (off && !moved) continue;
            sound(offset);
        }
        if (!moved) sound(0);

        for (const ArpParam& a : kArpParams) arp_params_[a.arp] = p[a.own];
        NoteSink sink;
        sink.events = arp_out_.data();
        sink.cap = static_cast<uint32_t>(arp_out_.size());
        BuiltinContext inner = ctx;
        inner.events = chords_.events.data();
        inner.event_count = chords_.count;
        inner.notes_out = &sink;
        arp_->process(nullptr, nullptr, frames, arp_params_.data(), inner, arp_readouts_.data());

        // Both parts together, in the order they happen.
        for (uint32_t a = 0, b = 0; a < direct_.count || b < sink.count;) {
            const bool first = b == sink.count || (a < direct_.count && direct_.events[a].offset <= arp_out_[b].offset);
            const MidiEvent& e = first ? direct_.events[a++] : arp_out_[b++];
            ctx.notes_out->emit(e.offset, e.status, e.data1, e.data2);
        }

        readouts[0] = static_cast<float>(play_);
        readouts[1] = static_cast<float>(octave_);
        readouts[2] = static_cast<float>(hold_);
        for (uint32_t i = 0; i < 6; ++i) readouts[3 + i] = 0.0f;
        readouts[9] = p[kTouch];
        for (uint32_t i = 0; i < key_count_; ++i)
            if (keys_[i].down) readouts[3 + keys_[i].pitch / kBitsPer] += static_cast<float>(1u << (keys_[i].pitch % kBitsPer));
    }

private:
    static constexpr uint32_t kMaxKeys = 32, kMaxOut = 1024;
    struct Key {
        uint8_t pitch = 0;
        uint8_t velocity = 0;
        Play play = kPlayChord;
        bool down = false; // false: let go, kept by Hold
    };
    // The notes that are on, and the events that got them there: to the
    // instrument (`direct_`) or to the arpeggiator (`chords_`).
    struct Part {
        std::array<uint8_t, 128> on{};   // velocity, 0 = off
        std::array<uint8_t, 128> want{};
        std::array<MidiEvent, kMaxOut> events;
        uint32_t count = 0;
        void emit(uint32_t offset, uint8_t status, int pitch, uint8_t velocity) noexcept {
            const uint32_t room = status == 0x90 ? NoteSink::kKeptForOffs : 0;
            if (count + room < kMaxOut) events[count++] = MidiEvent{offset, status, static_cast<uint8_t>(pitch), velocity, 0};
        }
        void change(uint32_t offset) noexcept {
            for (int n = 0; n < 128; ++n)
                if (on[at(n)] != 0 && want[at(n)] == 0) {
                    emit(offset, 0x80, n, 64);
                    on[at(n)] = 0;
                }
            for (int n = 0; n < 128; ++n)
                if (on[at(n)] == 0 && want[at(n)] != 0) {
                    emit(offset, 0x90, n, want[at(n)]);
                    on[at(n)] = want[at(n)];
                }
        }
    };
    static std::size_t at(int n) noexcept { return static_cast<std::size_t>(n); }

    // What a key of the keyboard is for.
    Play part_of(int pitch) const noexcept {
        const int up = pitch - first_;
        if (up >= 0 && up < 12) return kSwitch;
        if (!zones_) return static_cast<Play>(play_);
        return up < 24 ? kPlayBass : up < 36 ? kPlayChord : kPlayMelody;
    }

    void remove_key(uint32_t i) noexcept {
        for (; i + 1 < key_count_; ++i) keys_[i] = keys_[i + 1];
        --key_count_;
    }
    void drop_released() noexcept {
        for (uint32_t i = key_count_; i-- > 0;)
            if (!keys_[i].down) remove_key(i);
    }
    uint32_t find(uint8_t pitch) const noexcept {
        uint32_t i = 0;
        while (i < key_count_ && keys_[i].pitch != pitch) ++i;
        return i;
    }

    void key_up(const MidiEvent& e, uint32_t offset) noexcept {
        const uint32_t i = find(e.data1);
        if (i < key_count_) {
            if (hold_ != 0) keys_[i].down = false;
            else remove_key(i);
        } else if (part_of(e.data1) != kSwitch) {
            // A key that went down before the effect was there ends as it is.
            direct_.emit(offset, 0x80, e.data1, e.data2);
        }
    }

    void key_down(const MidiEvent& e, uint32_t offset) noexcept {
        const Play play = part_of(e.data1);
        if (play == kSwitch) {
            switch (e.data1 % 12) {
            case 0: if (!zones_) play_ = kPlayChord; break;
            case 2: if (!zones_) play_ = kPlayMelody; break;
            case 4: if (!zones_) play_ = kPlayBass; break;
            case 5:
                hold_ = 1 - hold_;
                if (hold_ == 0) drop_released();
                break;
            case 7: octave_ = std::max(octave_ - 1, -3); break;
            case 9: octave_ = std::min(octave_ + 1, 3); break;
            default: break;
            }
            return;
        }
        // Held notes end where the next ones start.
        if (std::none_of(keys_.begin(), keys_.begin() + key_count_, [](const Key& k) { return k.down; })) key_count_ = 0;
        if (const uint32_t i = find(e.data1); i < key_count_) remove_key(i);
        if (key_count_ == kMaxKeys) return;
        keys_[key_count_++] = Key{e.data1, e.data2, play, true};
        // A note that already sounds is struck again.
        Part& part = part_for(play);
        each_note(play, e.data1, [&](int n) {
            if (part.on[at(n)] == 0) return;
            part.emit(offset, 0x80, n, 64);
            part.on[at(n)] = 0;
        });
    }

    void other(const MidiEvent& e, uint32_t offset) noexcept {
        if ((e.status & 0xF0) == 0xB0 && (e.data1 == 120 || e.data1 == 123)) {
            key_count_ = 0;
            sound(offset);
        }
        direct_.emit(offset, e.status, e.data1, e.data2);
    }

    Part& part_for(Play play) noexcept { return play == kPlayChord && arp_on_ ? chords_ : direct_; }

    template <class F>
    void each_note(Play play, int key, F&& add) const noexcept {
        chord_.each(play, key, [&](int n) {
            n += 12 * octave_;
            if (n >= 0 && n < 128) add(n);
        });
    }

    // Ends and starts notes so that what sounds is what the keys, the chord and the settings ask for.
    void sound(uint32_t offset) noexcept {
        direct_.want.fill(0);
        chords_.want.fill(0);
        for (uint32_t i = 0; i < key_count_; ++i) {
            Part& part = part_for(keys_[i].play);
            each_note(keys_[i].play, keys_[i].pitch, [&](int n) { part.want[at(n)] = std::max<uint8_t>(keys_[i].velocity, 1); });
        }
        direct_.change(offset);
        chords_.change(offset);
    }

    std::unique_ptr<BuiltinProcessor> arp_;
    std::vector<float> arp_params_, arp_readouts_;
    std::array<MidiEvent, kMaxOut> arp_out_;
    Part direct_, chords_;
    std::array<Key, kMaxKeys> keys_;
    uint32_t key_count_ = 0;
    Chord chord_;
    int play_ = kPlayChord, octave_ = 0, hold_ = 0, first_ = 36;
    float seen_play_ = -1.0f, seen_octave_ = -100.0f, seen_hold_ = -1.0f, seen_touch_ = 0.0f;
    bool zones_ = false, arp_on_ = false, was_playing_ = false;
};

std::unique_ptr<BuiltinProcessor> create() { return std::make_unique<Follow>(); }

} // namespace

extern const BuiltinDescriptor kFollowDescriptor;
const BuiltinDescriptor kFollowDescriptor{"follow", kParams, kReadouts, &create, {}, kDefaults,
                                          false, 0, false, true, true};

} // namespace dstudio
