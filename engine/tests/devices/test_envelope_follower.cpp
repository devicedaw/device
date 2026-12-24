// Envelope Follower: the envelope's level and times, and moving a parameter
// with the device's own audio or another track's.
#include "device_harness.hpp"

using namespace testutil;
using namespace devtest;

namespace {

// Attack 10 ms, Release 150 ms, Gain 0 dB, Depth 100 %.
const std::vector<float> kDefaults = {10.f, 150.f, 0.f, 100.f};
const std::vector<float> kComp = {0.f, 1.f, 10.f, 100.f, 6.f, 0.f, 100.f, 0.f, 0.f, 0.f, 0.f}; // no compression

// Its amount onto the compressor's makeup gain (-12..24 dB): `max` of the range at full level.
se_mod_route makeup_route(uint64_t target, float max) {
    se_mod_route r{};
    r.target_device_id = target;
    r.param_id = 5;
    r.kind = SE_MOD_BUILTIN;
    r.max = max;
    r.p_min = -12.f;
    r.p_max = 24.f;
    r.p_skew = 1.f;
    return r;
}

double peak_l(const std::vector<float>& out, std::size_t from, std::size_t to) {
    double m = 0.0;
    for (std::size_t i = 2 * from; i < 2 * to; i += 2) m = std::max(m, static_cast<double>(std::fabs(out[i])));
    return m;
}

} // namespace

TEST_CASE(envelope_follower_rises_with_attack_and_falls_with_release) {
    DeviceRig rig("envelope-follower", kDefaults);
    const auto feed = [&](float level, std::size_t frames) {
        const Signal s(frames, level);
        CHECK(rig.run_mono(s) == s); // the audio passes through
        return rig.readouts().at(0);
    };
    CHECK_NEAR(feed(0.5f, 480), 0.5 * (1.0 - std::exp(-1.0)), 0.01);
    CHECK_NEAR(feed(0.5f, 4800), 0.5, 0.01);
    CHECK_NEAR(feed(0.0f, 7200), 0.5 * std::exp(-1.0), 0.01);
    rig.set("gain", 24.f); // louder than full scale reads as full scale
    CHECK_NEAR(feed(0.5f, 9600), 1.0, 0.01);
}

TEST_CASE(envelope_follower_moves_a_parameter_with_its_own_or_another_tracks_level) {
    EngineHandle e(48000, 256);
    const std::vector<float> quiet(48000, 0.1f);
    std::vector<float> burst(48000, 0.0f);
    std::fill(burst.begin() + 24000, burst.end(), 0.5f);
    const uint64_t a = load_asset(e, {quiet, quiet}), b = load_asset(e, {std::vector<float>(48000, 0.0f), burst});
    uint64_t id = 10;
    const auto run = [&](uint64_t source) {
        DeviceSession s;
        s.add_track(2, b, 48000); // heard on the right only
        auto& t = s.add_track(1, a, 48000);
        id += 2;
        DeviceSession::add_device_state(t, id, "envelope-follower",
                                        route_blob(kDefaults, {makeup_route(id + 1, 1.f / 3.f)}, source));
        DeviceSession::add_device(t, id + 1, "compressor", kComp);
        REQUIRE(s.publish(e) == SE_OK);
        REQUIRE(se_transport_seek(e, 0) == SE_OK);
        REQUIRE(se_transport_play(e) == SE_OK);
        return render(e, 48000, 256);
    };
    // Its own steady 0.1: a third of the 36 dB, times 0.1.
    const auto own = run(0);
    CHECK_NEAR(db(peak_l(own, 12000, 22000) / peak_l(own, 0, 64)), 1.2, 0.2);
    // The other track: nothing while it is silent, then half of 12 dB, less the centre pan's 0.707.
    const auto keyed = run(2);
    CHECK_NEAR(db(peak_l(keyed, 40000, 47000) / peak_l(keyed, 12000, 22000)), 4.24, 0.3);
}
