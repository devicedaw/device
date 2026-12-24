// Depth EQ (engine/src/devices/depth_eq.cpp): bands at Depth 0 against the Channel EQ, and where
// boosts, cuts and pass filters go as Depth rises, through the shared harness.
#include "device_harness.hpp"
#include "sampler_defaults.hpp"

using namespace devtest;
using namespace testutil;

namespace {

constexpr double kRate = 48000.0;
constexpr std::size_t kFrames = 24000, kFrom = 12000;

using Settings = std::initializer_list<std::pair<const char*, float>>;

DeviceRig rig(const char* id, Settings set) {
    DeviceRig r(id, builtin_defaults(id), kRate, 256);
    for (const auto& [name, v] : set) r.set(name, v);
    return r;
}

struct Levels {
    double mid, side;
};
// How many dB a 1 kHz tone gains in the mid and in the side.
Levels levels(Settings set) {
    const Signal x = tone(kFrames, 1000.0, kRate, 0.25);
    Signal neg = x;
    for (float& v : neg) v = -v;
    const double in = rms(x, kFrom);
    auto a = rig("depth-eq", set), b = rig("depth-eq", set);
    return {db(rms(a.run(x, x).first, kFrom) / in), db(rms(b.run(x, neg).first, kFrom) / in)};
}

} // namespace

TEST_CASE(depth_eq_without_depth_is_the_channel_eq) {
    auto a = rig("depth-eq", {{"band1_on", 1.f}, {"band1_freq", 120.f}, {"hp_slope", 1.f}, {"band4_gain", 6.f}, {"band7_gain", -9.f}});
    auto b = rig("channeleq", {{"band0_enabled", 1.f}, {"band0_freq", 120.f}, {"hp_slope", 1.f}, {"band3_gain2", 6.f}, {"band6_gain2", -9.f}});
    const Signal l = noise(kFrames, 0.3f, 1), r = noise(kFrames, 0.3f, 2);
    const auto x = a.run(l, r), y = b.run(l, r);
    double err = 0.0;
    for (std::size_t i = 0; i < kFrames; ++i) err = std::max({err, std::fabs(double(x.first[i]) - y.first[i]), std::fabs(double(x.second[i]) - y.second[i])});
    CHECK(err < 1e-4);
}

TEST_CASE(depth_eq_sends_boosts_forward_and_cuts_back) {
    const Levels boost = levels({{"band5_freq", 1000.f}, {"band5_gain", 12.f}, {"band5_depth", 100.f}});
    CHECK_NEAR(boost.mid, 12.0, 0.1);
    CHECK_NEAR(boost.side, 0.0, 0.1);
    const Levels cut = levels({{"band5_freq", 1000.f}, {"band5_gain", -12.f}, {"band5_depth", 100.f}});
    CHECK_NEAR(cut.mid, 0.0, 0.1);
    CHECK_NEAR(cut.side, -12.0, 0.1);
    // Half way, a cut has left three quarters of the mid.
    const Levels half = levels({{"band5_freq", 1000.f}, {"band5_gain", -12.f}, {"band5_depth", 50.f}});
    CHECK_NEAR(half.mid, -3.0, 0.1);
    CHECK_NEAR(half.side, -12.0, 0.1);
    // A pass filter clears the side only.
    const Levels pass = levels({{"band1_on", 1.f}, {"band1_freq", 4000.f}, {"band1_depth", 100.f}});
    CHECK_NEAR(pass.mid, 0.0, 0.1);
    CHECK(pass.side < -20.0);
}

TEST_CASE(depth_eq_glides_without_clicks) {
    auto r = rig("depth-eq", {{"band5_freq", 1000.f}, {"band5_gain", 12.f}});
    const Signal x = tone(kFrames, 200.0, kRate, 0.25);
    Signal y = r.run(x, x).first;
    r.set("band5_gain", -12.f);
    r.set("band5_depth", 100.f);
    const Signal z = r.run(x, x).first;
    double jump = 0.0;
    for (std::size_t i = 1; i < kFrames; ++i) jump = std::max(jump, std::fabs(double(z[i]) - z[i - 1]));
    CHECK(jump < 0.02);
}
