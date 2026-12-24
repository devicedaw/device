// Controllers in MIDI clips (se_session_publish_v14, spec 039): the messages
// an instrument gets while playing, looping and stopping, and how a built-in
// instrument sounds with them.
#include "devices/device_harness.hpp"
#include "devices/synth_v2_params.hpp"
#include "plugins/plugin_instance.hpp"
#include "test_harness.hpp"
#include "test_util.hpp"

#include <algorithm>
#include <cmath>
#include <string>
#include <vector>

using namespace testutil;

namespace {
std::vector<float> left_channel(const std::vector<float>& inter) {
    std::vector<float> l(inter.size() / 2);
    for (std::size_t i = 0; i < l.size(); ++i) l[i] = inter[2 * i];
    return l;
}
} // namespace

namespace {

constexpr double kRate = 48000.0;

struct Message {
    uint32_t offset;
    int status, data1, data2;
    bool operator==(const Message&) const = default;
};

// A feeder over a mod wheel (events at 0 and 1000) and a pitch bend (at 1500).
struct Feed {
    const dstudio::ControllerEvent events[3] = {{0, 20}, {1000, 90}, {1500, 16383}};
    dstudio::ControllerRanges set{0, {2, 3, 3, 3, 3}};
    dstudio::ControllerFeeder feeder;

    std::vector<Message> run(int64_t position, uint32_t frames, bool playing = true, uint64_t gen = 1) {
        dstudio::MidiEvent out[16];
        const uint32_t n = feeder.build(events, &set, 1, gen, position, frames, playing, out, 16);
        std::vector<Message> got;
        for (uint32_t i = 0; i < n; ++i) got.push_back({out[i].offset, out[i].status, out[i].data1, out[i].data2});
        return got;
    }
};

using Messages = std::vector<Message>;

} // namespace

TEST_CASE(controllers_follow_playback_and_return_to_rest) {
    Feed f;
    CHECK((f.run(0, 512) == Messages{{0, 0xB0, 1, 20}}));
    CHECK(f.run(512, 256).empty());
    CHECK((f.run(768, 1024) == Messages{{232, 0xB0, 1, 90}, {732, 0xE0, 127, 127}}));
    // A loop back to frame 600: the values in effect there.
    CHECK((f.run(600, 256, true, 2) == Messages{{0, 0xB0, 1, 20}, {0, 0xE0, 0, 64}}));
    CHECK(f.feeder.moved());
    // Stopping: back to rest, once.
    CHECK((f.run(856, 256, false, 3) == Messages{{0, 0xB0, 1, 0}}));
    CHECK(f.run(856, 256, false, 3).empty());
    CHECK(!f.feeder.moved());
    // Starting after the last event.
    CHECK((f.run(4000, 256, true, 4) == Messages{{0, 0xB0, 1, 90}, {0, 0xE0, 127, 127}}));
}

TEST_CASE(clip_controllers_bend_and_fade_a_built_in_instrument) {
    std::vector<float> values(std::begin(dstudio::synth_v2::kDefaults), std::end(dstudio::synth_v2::kDefaults));
    std::vector<uint8_t> state = devtest::state_blob(values);
    se_device_desc inst{};
    inst.device_id = 10;
    inst.plugin_id = "synth-v2";
    inst.format = SE_PLUGIN_BUILTIN;
    inst.enabled = 1;
    inst.state = state.data();
    inst.state_len = state.size();
    const se_note_desc note{0, 96000, 57, 100, {}};
    se_track_desc_v6 track{};
    track.track_id = 1;
    track.gain = 1.0f;
    track.instrument = 1;
    track.notes = &note;
    track.note_count = 1;
    track.instrument_plugin = &inst;
    std::vector<se_controller_desc> controllers;
    const auto publish = [&](se_engine* e) {
        se_session_desc_v14 s{};
        se_session_desc_v6& v6 = s.v13.v12.v11.v10.v9.v8.v7.v6;
        v6.tracks = &track;
        v6.track_count = 1;
        v6.master_gain = 1.0f;
        s.controllers = controllers.data();
        s.controller_count = static_cast<uint32_t>(controllers.size());
        return se_session_publish_v14(e, &s);
    };
    // Every pass on an engine of its own, so the oscillators start alike.
    const auto play = [&] {
        EngineHandle e{kRate, 256};
        REQUIRE(publish(e) == SE_OK);
        REQUIRE(se_transport_play(e) == SE_OK);
        return left_channel(render(e, 72000, 256));
    };
    const auto level = [](const std::vector<float>& s, std::size_t from, std::size_t to) {
        double sum = 0.0;
        for (std::size_t i = from; i < to; ++i) sum += static_cast<double>(s[i]) * static_cast<double>(s[i]);
        return std::sqrt(sum / static_cast<double>(to - from));
    };
    const auto plain = play();
    // Bend all the way down at half a second, given out of order.
    controllers = {{1, 24000, 0, SE_CTL_PITCH_BEND, {}}, {1, 0, 8192, SE_CTL_PITCH_BEND, {}}};
    const auto bent = play();
    CHECK(std::equal(plain.begin(), plain.begin() + 24000, bent.begin())); // exactly until the bend
    CHECK(!std::equal(plain.begin() + 24000, plain.begin() + 26000, bent.begin() + 24000));
    // Expression to zero fades it out.
    controllers = {{1, 24000, 0, SE_CTL_EXPRESSION, {}}};
    const auto faded = play();
    CHECK(level(plain, 40000, 72000) > 0.01);
    CHECK(level(faded, 40000, 72000) < 1e-4);
    // Bad entries are refused.
    EngineHandle e{kRate, 256};
    controllers = {{1, 0, 128, SE_CTL_MOD_WHEEL, {}}};
    CHECK(publish(e) == SE_ERR_INVALID_ARG);
    controllers = {{1, 0, 0, SE_CTL_COUNT, {}}};
    CHECK(publish(e) == SE_ERR_INVALID_ARG);
    controllers = {{7, 0, 0, SE_CTL_MOD_WHEEL, {}}};
    CHECK(publish(e) == SE_ERR_INVALID_ARG);
}
