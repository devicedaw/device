// Carve (engine/src/devices/carve.cpp): cuts where the other track is loud and nowhere else, its
// depth, limits and Listen, and leaves the sound alone without another track.
#include "device_harness.hpp"
#include "sampler_defaults.hpp"

using namespace devtest;
using namespace testutil;

namespace {

constexpr double kRate = 48000.0;
constexpr std::size_t kLatency = 2048;

DeviceRig rig(bool keyed) {
    DeviceRig r("carve", builtin_defaults("carve"), kRate, 256);
    r.set("sidechain", keyed ? 1.f : 0.f);
    return r;
}

Signal two_tones() {
    Signal s = tone(96000, 200.0, kRate, 0.25);
    const Signal hi = tone(96000, 5000.0, kRate, 0.25);
    for (std::size_t i = 0; i < s.size(); ++i) s[i] += hi[i];
    return s;
}

// Gain (dB) of the 200 Hz and the 5 kHz tone once the cut has settled.
std::pair<double, double> gains(DeviceRig& r, const Signal& key) {
    const Signal x = two_tones();
    const Signal out = r.run(x, x, &key).first;
    auto level = [](const Signal& s, double hz) { return tone_level(s, hz, kRate, 48000); };
    return {db(level(out, 200.0) / level(x, 200.0)), db(level(out, 5000.0) / level(x, 5000.0))};
}

} // namespace

TEST_CASE(carve_without_another_track_is_the_delayed_input) {
    auto r = rig(false);
    CHECK_EQ(r.instance().latency(), static_cast<uint32_t>(kLatency));
    const Signal x = noise(24000, 0.1f, 5);
    const Signal y = r.run_mono(x);
    double err = 0.0;
    for (std::size_t i = kLatency; i + kLatency < x.size(); ++i) err = std::max(err, static_cast<double>(std::fabs(y[i + kLatency] - x[i])));
    CHECK(err < 1e-5);
}

TEST_CASE(carve_cuts_where_the_other_track_is_loud_by_amount_times_range) {
    const Signal key = tone(96000, 200.0, kRate, 0.5);
    auto r = rig(true);
    const auto [low, high] = gains(r, key);
    CHECK_NEAR(low, -6.0, 0.5); // 50 % of 12 dB
    CHECK_NEAR(high, 0.0, 0.2);
    CHECK(r.readouts()[2 * 48 + 16] < -5.0f); // the cut at 200 Hz, for the panel
    auto deep = rig(true);
    deep.set("amount", 100.f);
    deep.set("range", 24.f);
    CHECK_NEAR(gains(deep, key).first, -24.0, 1.0);
    // Outside the limits nothing is cut.
    auto limited = rig(true);
    limited.set("low_limit", 400.f);
    CHECK_NEAR(gains(limited, key).first, 0.0, 0.2);
    // Nor for a track that is as good as silent.
    auto silent = rig(true);
    CHECK_NEAR(gains(silent, tone(96000, 200.0, kRate, 1e-4)).first, 0.0, 0.2);
}

TEST_CASE(carve_listen_plays_what_is_taken_out) {
    auto r = rig(true);
    r.set("listen", 1.f);
    const auto [low, high] = gains(r, tone(96000, 200.0, kRate, 0.5));
    CHECK_NEAR(low, -6.0, 0.6); // 1 - 0.5
    CHECK(high < -30.0);
}
