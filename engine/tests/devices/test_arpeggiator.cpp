// Arpeggiator: timing on the song's grid, patterns, lanes, and what the
// instrument behind it receives when the effect chain changes.
#include "device_harness.hpp"
#include "sampler_defaults.hpp"

using namespace testutil;
using namespace devtest;

namespace {

struct Played {
    std::size_t frame;
    uint8_t pitch, velocity; // velocity 0 = note-off
    bool operator==(const Played&) const = default;
};

// At 48 kHz and 120 BPM a quarter note is 24000 frames, the default 1/16 step 6000.
constexpr std::size_t kStep = 6000;

std::vector<float> defaults() { return builtin_defaults("arpeggiator"); }

// Notes that come out of `rig` over n frames from timeline frame `start`.
std::vector<Played> arp(DeviceRig& rig, std::size_t n, const std::vector<NoteAt>& notes, bool playing = true, int64_t start = 0) {
    std::vector<Played> out;
    std::vector<dstudio::MidiEvent> ev(dstudio::PluginInstance::kMaxEvents);
    Signal l(rig.block(), 0.0f), r(rig.block(), 0.0f);
    dstudio::RtTransport tr;
    tr.sample_rate = rig.rate();
    tr.playing = playing;
    std::size_t ni = 0;
    for (std::size_t pos = 0; pos < n; pos += rig.block()) {
        uint32_t count = 0;
        for (; ni < notes.size() && notes[ni].frame < pos + rig.block(); ++ni)
            ev[count++] = dstudio::MidiEvent{static_cast<uint32_t>(notes[ni].frame - pos), notes[ni].status, notes[ni].data1, notes[ni].data2, 0};
        tr.position = start + (playing ? static_cast<int64_t>(pos) : 0);
        count = rig.instance().run_notes(ev.data(), count, dstudio::PluginInstance::kMaxEvents, l.data(), r.data(),
                                         rig.block(), tr, nullptr, 0);
        uint32_t last = 0;
        for (uint32_t i = 0; i < count; ++i) {
            CHECK(ev[i].offset >= last && ev[i].offset < rig.block());
            last = ev[i].offset;
            const uint8_t kind = ev[i].status & 0xF0;
            if (pos + ev[i].offset < n && (kind == 0x90 || kind == 0x80)) out.push_back({pos + ev[i].offset, ev[i].data1, kind == 0x90 ? ev[i].data2 : uint8_t{0}});
        }
    }
    return out;
}

std::vector<int> pitches(const std::vector<Played>& p) {
    std::vector<int> out;
    for (const Played& e : p)
        if (e.velocity > 0) out.push_back(e.pitch);
    return out;
}

// C E G held from the start; `pattern` plays 7 steps over one octave.
std::vector<int> pattern(float pattern) {
    DeviceRig rig("arpeggiator", defaults());
    rig.set("pattern", pattern);
    rig.set("octaves", 1.0f);
    // Pressed out of order, so As played differs from Up.
    return pitches(arp(rig, 7 * kStep, {note_on(0, 64), note_on(0, 60), note_on(0, 67)}));
}

} // namespace

TEST_CASE(arpeggiator_patterns_order_the_held_notes) {
    using V = std::vector<int>;
    CHECK(pattern(0) == (V{60, 64, 67, 60, 64, 67, 60}));  // Up
    CHECK(pattern(1) == (V{67, 64, 60, 67, 64, 60, 67}));  // Down
    CHECK(pattern(2) == (V{60, 64, 67, 64, 60, 64, 67}));  // Up & down
    CHECK(pattern(3) == (V{67, 64, 60, 64, 67, 64, 60}));  // Down & up
    CHECK(pattern(4) == (V{60, 64, 67, 67, 64, 60, 60}));  // Up & down repeat
    CHECK(pattern(5) == (V{67, 64, 60, 60, 64, 67, 67}));  // Down & up repeat
    CHECK(pattern(6) == (V{60, 67, 64, 60, 67, 64, 60}));  // Converge
    CHECK(pattern(7) == (V{64, 67, 60, 64, 67, 60, 64}));  // Diverge
    CHECK(pattern(9) == (V{60, 64, 60, 67, 60, 64, 60}));  // Thumb
    CHECK(pattern(10) == (V{60, 67, 64, 67, 60, 67, 64})); // Pinky
    CHECK(pattern(12) == (V{64, 60, 67, 64, 60, 67, 64})); // As played
    CHECK(pattern(11).size() == 21);                       // Chord: all three at once
    CHECK(pattern(8) == pattern(8));                       // Random plays the same way again
}

TEST_CASE(arpeggiator_steps_sit_on_the_grid) {
    DeviceRig rig("arpeggiator", defaults());
    rig.set("pattern", 0.0f);
    rig.set("octaves", 1.0f);
    // A chord from frame 1000 to 20000: Retrigger counts from its first note.
    const std::vector<NoteAt> chord = {note_on(1000, 60, 100), note_on(1000, 64, 100), note_off(20000, 60), note_off(20000, 64)};
    std::vector<Played> p = arp(rig, 30000, chord);
    CHECK(p.size() == 8);
    for (std::size_t i = 0; i < 4 && p.size() == 8; ++i) {
        CHECK(p[2 * i] == (Played{1000 + i * kStep, i % 2 == 0 ? uint8_t{60} : uint8_t{64}, 100}));
        CHECK(p[2 * i + 1].velocity == 0 && p[2 * i + 1].frame == 1000 + i * kStep + 5100); // Gate 85%
    }
    // Without it the steps stay on the song's sixteenths.
    DeviceRig grid("arpeggiator", defaults());
    grid.set("retrigger", 0.0f);
    p = arp(grid, 30000, chord);
    CHECK(!p.empty() && p.front().frame == kStep);
    // A chord that follows another without a gap takes over on its first frame.
    DeviceRig next("arpeggiator", defaults());
    next.set("pattern", 0.0f);
    p = arp(next, 5 * kStep, {note_on(0, 60), note_off(4 * kStep, 60), note_on(4 * kStep, 65)});
    CHECK(pitches(p) == (std::vector<int>{60, 72, 60, 72, 65}));
    CHECK(p.size() > 8 && p[8].frame == 4 * kStep);
    // Standing still, it runs on at the tempo.
    DeviceRig live("arpeggiator", defaults());
    p = arp(live, 4 * kStep, {note_on(100, 60)}, false);
    CHECK(pitches(p).size() == 4 && p[0].frame == 100 && p[2].frame == 100 + kStep);
}

TEST_CASE(arpeggiator_lanes_shape_each_step) {
    DeviceRig rig("arpeggiator", defaults());
    rig.set("pattern", 0.0f);
    rig.set("octaves", 1.0f);
    rig.set("steps", 6.0f);
    rig.set("v2", 50.0f);
    rig.set("o3", 1.0f);
    rig.set("t4", 1.0f); // 4 holds through 5
    rig.set("swing", 50.0f);
    rig.set("c1", 0.0f);
    const std::vector<Played> p = arp(rig, 6 * kStep, {note_on(0, 60, 100)});
    CHECK(p == (std::vector<Played>{
        // Step 1 never plays (chance 0). Step 2: half the velocity, half a step late.
        {kStep + 3000, 60, 50},
        {2 * kStep, 72, 100}, // step 3: an octave up
        {2 * kStep + 2100, 60, 0},
        {2 * kStep + 5100, 72, 0},
        {3 * kStep + 3000, 60, 100}, // step 4 ends with step 5
        {4 * kStep + 5100, 60, 0},
        {5 * kStep + 3000, 60, 100},
    }));
}

TEST_CASE(arpeggiator_keeps_to_the_scale_and_the_range) {
    DeviceRig rig("arpeggiator", defaults());
    rig.set("pattern", 0.0f);
    rig.set("octaves", 1.0f);
    const std::vector<NoteAt> cis = {note_on(0, 61), note_on(0, 64), note_on(0, 67)};
    rig.set("mode", 1.0f); // Snap: C sharp plays C
    CHECK(pitches(arp(rig, 3 * kStep, cis)) == (std::vector<int>{60, 64, 67}));
    DeviceRig climb("arpeggiator", defaults());
    climb.set("pattern", 0.0f);
    climb.set("mode", 2.0f); // Climb: up C major from the lowest key
    CHECK(pitches(arp(climb, 7 * kStep, {note_on(0, 60), note_on(0, 64), note_on(0, 67)})) == (std::vector<int>{60, 62, 64, 65, 67, 69, 60}));
    DeviceRig range("arpeggiator", defaults());
    range.set("pattern", 0.0f);
    range.set("low", 60.0f);
    range.set("high", 71.0f);
    CHECK(pitches(arp(range, 3 * kStep, {note_on(0, 40), note_on(0, 84)})) == (std::vector<int>{60, 64, 60}));
}

TEST_CASE(arpeggiator_latch_and_all_notes_off) {
    DeviceRig rig("arpeggiator", defaults());
    rig.set("latch", 1.0f);
    rig.set("octaves", 1.0f);
    std::vector<Played> p = arp(rig, 8 * kStep, {note_on(0, 60), note_off(100, 60), note_on(4 * kStep, 65), note_off(4 * kStep + 100, 65)});
    CHECK(pitches(p) == (std::vector<int>{60, 60, 60, 60, 65, 65, 65, 65}));
    // Every note that starts also ends once the notes are switched off.
    DeviceRig off("arpeggiator", defaults());
    p = arp(off, 3 * kStep, {note_on(0, 60), NoteAt{kStep + 50, 0xB0, 123, 0}});
    CHECK(p.size() == 4 && p.back().frame == kStep + 50 && p.back().velocity == 0);
    // Stopping the song lets a latched chord go.
    CHECK(arp(rig, 2 * kStep, {}, false).size() <= 1);
}

TEST_CASE(note_gate_carries_a_held_chord_through_a_change) {
    dstudio::NoteGate gate;
    dstudio::MidiEvent ev[8];
    bool changed = false;
    ev[0] = {5, 0x90, 60, 90, 0};
    uint32_t n = gate.before(7, ev, 1, 8, changed);
    CHECK(changed && n == 1);
    ev[0] = {5, 0x90, 72, 90, 0}; // the effect plays another key
    CHECK(gate.after(ev, 1, 8) == 1);
    // The effect goes: its note ends and the key the track holds sounds itself.
    n = gate.before(0, ev, 0, 8, changed);
    CHECK(changed && n == 1 && ev[0].status == 0x90 && ev[0].data1 == 60);
    n = gate.after(ev, n, 8);
    CHECK(n == 2 && ev[0].status == 0x80 && ev[0].data1 == 72 && ev[1].data1 == 60);
    CHECK(!gate.engaged());
}

TEST_CASE(arpeggiator_plays_the_tracks_instrument) {
    EngineHandle e(48000, 256);
    const uint64_t asset = load_asset(e, {tone(48000, 440.0, 48000.0, 0.5)});
    std::vector<TestSample> table(1);
    std::vector<float> tight = sampler_defaults(); // a looped tone that ends with its key
    const auto set = [&](const char* id, float v) { tight[param_index(*dstudio::find_builtin("sampler-steam"), id)] = v; };
    set("mode", 0.0f);
    set("loop", 1.0f);
    set("ampRelease", 5.0f);
    const auto sampler = state_blob_v2(tight, table, asset);
    std::vector<float> values = defaults();
    values[param_index(*dstudio::find_builtin("arpeggiator"), "gate")] = 30.0f;
    const auto arp = state_blob(values);
    se_device_desc inst{}, fx{};
    inst.device_id = 77;
    inst.plugin_id = "sampler-steam";
    fx.device_id = 78;
    fx.plugin_id = "arpeggiator";
    inst.format = fx.format = SE_PLUGIN_BUILTIN;
    inst.enabled = fx.enabled = 1;
    inst.state = sampler.data();
    inst.state_len = sampler.size();
    fx.state = arp.data();
    fx.state_len = arp.size();
    // Two bars of one held key.
    const se_note_desc note{0, 192000, 60, 100, {}};
    se_track_desc_v6 t{};
    t.track_id = 1;
    t.gain = 1.0f;
    t.instrument = 1;
    t.instrument_plugin = &inst;
    t.notes = &note;
    t.note_count = 1;
    t.devices = &fx;
    t.device_count = 1;
    se_session_desc_v6 s{};
    s.tracks = &t;
    s.track_count = 1;
    s.master_gain = 1.0f;
    const auto level = [&](std::size_t frames) {
        double p = 0.0;
        for (float x : render(e, static_cast<uint32_t>(frames), 250)) p = std::max(p, static_cast<double>(std::fabs(x)));
        return p;
    };
    REQUIRE(se_session_publish_v6(e, &s) == SE_OK);
    se_transport_play(e);
    // Each sixteenth sounds for 30% and is silent before the next.
    for (int k = 0; k < 4; ++k) {
        CHECK(level(1500) > 0.05);
        level(3500);
        CHECK(level(1000) < 0.01);
    }
    // Switched off while the key is held: the key itself sounds, without gaps.
    fx.enabled = 0;
    REQUIRE(se_session_publish_v6(e, &s) == SE_OK);
    level(5000);
    CHECK(level(1000) > 0.05);
    // Taken out while it plays: nothing hangs after the key's end.
    fx.enabled = 1;
    REQUIRE(se_session_publish_v6(e, &s) == SE_OK);
    level(1000);
    t.device_count = 0;
    REQUIRE(se_session_publish_v6(e, &s) == SE_OK);
    level(5000);
    CHECK(level(1000) > 0.05);
    level(192000 - 37000 + 24000);
    CHECK(level(5000) < 1e-3);
}
