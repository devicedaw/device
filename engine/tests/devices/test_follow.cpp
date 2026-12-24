// Follow: what its keys play under a chord, its two layouts, and chords that
// change while keys are down.
#include "device_harness.hpp"
#include "sampler_defaults.hpp"

using namespace testutil;
using namespace devtest;

namespace {

constexpr float kCMajor = 144.0f * 2741.0f; // the C major scale, root C
constexpr float kTriad = 145.0f, kMinorTriad = 137.0f;

struct Note {
    std::size_t frame;
    int pitch;
    bool on;
    bool operator==(const Note&) const = default;
};
using Notes = std::vector<Note>;
using Keys = std::vector<int>;

struct Player {
    DeviceRig rig{"follow", builtin_defaults("follow")};
    int64_t position = 0;

    // Notes that come out over one block, `chords` = the chord parameter's events.
    Notes play(const std::vector<NoteAt>& notes, const std::vector<dstudio::ParamEvent>& chords = {}) {
        Notes out;
        std::vector<dstudio::MidiEvent> ev(dstudio::PluginInstance::kMaxEvents);
        uint32_t count = 0;
        for (const NoteAt& n : notes) ev[count++] = dstudio::MidiEvent{static_cast<uint32_t>(n.frame), n.status, n.data1, n.data2, 0};
        Signal l(rig.block(), 0.0f), r(rig.block(), 0.0f);
        dstudio::RtTransport tr;
        tr.sample_rate = rig.rate();
        tr.playing = true;
        tr.position = position;
        count = rig.instance().run_notes(ev.data(), count, dstudio::PluginInstance::kMaxEvents, l.data(), r.data(), rig.block(), tr,
                                         chords.data(), static_cast<uint32_t>(chords.size()));
        position += rig.block();
        for (uint32_t i = 0; i < count; ++i) out.push_back({ev[i].offset, ev[i].data1, (ev[i].status & 0xF0) == 0x90});
        return out;
    }
    // The notes one key starts.
    Keys key(int k) {
        Keys on;
        for (const Note& n : play({note_on(0, static_cast<uint8_t>(k))}))
            if (n.on) on.push_back(n.pitch);
        play({note_off(0, static_cast<uint8_t>(k))});
        return on;
    }
};

} // namespace

TEST_CASE(follow_builds_chords_on_the_scale_of_the_chord) {
    Player p;
    CHECK(p.key(60) == (Keys{60, 64, 67}));
    CHECK(p.key(61) == (Keys{62, 65, 69})); // a black key plays the next white one
    CHECK(p.key(62) == (Keys{62, 65, 69}));
    CHECK(p.key(71) == (Keys{71, 74, 77}));
    // A minor: the C key plays the chord, half an octave from it at most.
    p.rig.set("chord", 9.0f + 12.0f * 9.0f + kCMajor);
    p.rig.set("tones", kMinorTriad);
    CHECK(p.key(60) == (Keys{57, 60, 64}));
    CHECK(p.key(62) == (Keys{59, 62, 65}));
    // With C in the bass.
    p.rig.set("chord", 9.0f + kCMajor);
    CHECK(p.key(60) == (Keys{48, 57, 60, 64}));
}

TEST_CASE(follow_switch_keys_pick_what_the_others_play) {
    Player p;
    p.rig.set("chord", 7.0f + 12.0f * 7.0f + kCMajor); // G
    CHECK(p.play({note_on(0, 38), note_off(1, 38)}).empty()); // D1: melody
    CHECK(p.key(60) == (Keys{60}));
    CHECK(p.key(61) == (Keys{62}));
    CHECK(p.key(40).empty()); // E1: bass
    CHECK(p.key(60) == (Keys{55}));
    CHECK(p.key(64) == (Keys{59}));
    CHECK(p.key(45).empty()); // A1: an octave up
    CHECK(p.key(60) == (Keys{67}));
    p.rig.set("layout", 1.0f); // Zones from C0: bass C1, chords C2, melody from C3
    CHECK(p.key(36).size() == 1 && p.key(48).size() == 3 && p.key(60).size() == 1);
}

TEST_CASE(follow_moves_held_notes_with_the_chord) {
    Player p;
    CHECK(p.play({note_on(0, 60)}) == (Notes{{0, 60, true}, {0, 64, true}, {0, 67, true}}));
    // To A minor on frame 100: C and E stay, G ends and A starts.
    const auto id = [&](const char* name) { return param_index(p.rig.desc(), name); };
    const std::vector<dstudio::ParamEvent> minor = {{100, id("chord"), 9.0 + 108.0 + kCMajor}, {100, id("tones"), kMinorTriad}};
    CHECK(p.play({}, minor) == (Notes{{100, 67, false}, {100, 57, true}}));
    // Back on the frame the key is let go: nothing starts again.
    const std::vector<dstudio::ParamEvent> major = {{0, id("chord"), 9.0 + 108.0 + kCMajor},
                                                      {0, id("tones"), kMinorTriad},
                                                      {100, id("chord"), kCMajor},
                                                      {100, id("tones"), kTriad}};
    for (const Note& n : p.play({note_off(100, 60)}, major)) CHECK(!n.on);
}

TEST_CASE(follow_hold_keeps_notes_until_the_next_key) {
    Player p;
    p.rig.set("hold", 1.0f);
    p.rig.set("play", 1.0f);
    CHECK(p.play({note_on(0, 60), note_off(10, 60)}) == (Notes{{0, 60, true}}));
    CHECK(p.play({note_on(5, 64)}) == (Notes{{5, 60, false}, {5, 64, true}}));
    p.play({note_off(0, 64)});
    p.rig.set("hold", 0.0f);
    CHECK(p.play({}) == (Notes{{0, 64, false}}));
}

TEST_CASE(follow_arpeggiates_chords_only) {
    Player p;
    p.rig.set("arp", 1.0f);
    p.rig.set("pattern", 0.0f);
    Keys on;
    for (std::size_t pos = 0; pos < 4 * 6000 - p.rig.block(); pos += p.rig.block())
        for (const Note& n : p.play(pos == 0 ? std::vector<NoteAt>{note_on(0, 60)} : std::vector<NoteAt>{}))
            if (n.on) on.push_back(n.pitch);
    CHECK(on == (Keys{60, 64, 67, 60}));
    // Everything ends after the key.
    int open = 1;
    p.play({note_off(0, 60)});
    for (int i = 0; i < 40; ++i)
        for (const Note& n : p.play({})) open += n.on ? 1 : -1;
    CHECK(open <= 1);
    p.rig.set("play", 1.0f);
    CHECK(p.key(60) == (Keys{60}));
}
