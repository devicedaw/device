// Ducker (engine/src/devices/ducker.cpp): the curve against the song position, Shift, the audio
// trigger with and without Loop, the key band, the band split and block splitting, through the
// shared harness.
#include "device_harness.hpp"
#include "shaper_layout.hpp"

#include <numbers>

using namespace devtest;
using namespace testutil;

namespace {

constexpr double kRate = 48000.0;
constexpr std::size_t kBeat = 24000; // 120 BPM

DeviceRig rig() {
    DeviceRig r("ducker", builtin_defaults("ducker"), kRate, 256);
    r.set_transport(true, 120.0, 0);
    r.set("smooth", 0.f);
    r.set("key_band", 0.f);
    // A straight ramp from silence to full over the cycle.
    r.set("points", 2.f);
    r.set("p1_bend", 0.f);
    r.set("p2_x", 1.f);
    r.set("p2_y", 100.f);
    return r;
}

Signal dc(std::size_t n) { return Signal(n, 1.0f); }

// Full-scale 1 kHz burst of 20 ms at `at`.
Signal burst(std::size_t n, std::size_t at, double hz = 1000.0) {
    Signal s(n, 0.0f);
    for (std::size_t i = 0; i < 960; ++i) s[at + i] = static_cast<float>(std::sin(2.0 * std::numbers::pi * hz * static_cast<double>(i) / kRate));
    return s;
}

} // namespace

TEST_CASE(ducker_follows_the_song_position_at_every_length) {
    for (const auto& [length, frames] : {std::pair{0.f, kBeat / 2}, {1.f, kBeat}, {2.f, 2 * kBeat}, {3.f, 4 * kBeat}}) {
        auto r = rig();
        r.set("length", length);
        const Signal out = r.run_mono(dc(2 * frames));
        CHECK_NEAR(out[frames / 4], 0.25, 1e-3);
        CHECK_NEAR(out[frames - 1], 1.0, 1e-3);
        CHECK_NEAR(out[frames + frames / 2], 0.5, 1e-3); // the second cycle
    }
    // Shift moves the curve later, Mix scales the dip.
    auto r = rig();
    r.set("shift", 25.f);
    r.set("mix", 50.f);
    const Signal out = r.run_mono(dc(kBeat));
    CHECK_NEAR(out[kBeat / 2], 1.0 - 0.5 * 0.75, 1e-3);
}

TEST_CASE(ducker_audio_trigger_runs_one_cycle_per_hit_or_loops) {
    const std::size_t n = 3 * kBeat, hit = 5000;
    const Signal key = burst(n, hit);
    for (const bool loop : {false, true}) {
        auto r = rig();
        r.set("trigger", 1.f);
        r.set("sidechain", 1.f);
        r.set("loop", loop ? 1.f : 0.f);
        const auto [out, right] = r.run(dc(n), dc(n), &key);
        CHECK_NEAR(out[hit - 10], 1.0, 1e-6); // nothing ducks before the hit
        CHECK(out[hit + 20] < 0.01);
        CHECK_NEAR(out[hit + kBeat / 2], 0.5, 2e-3);
        CHECK_NEAR(out[hit + kBeat + kBeat / 2], loop ? 0.5 : 1.0, 2e-3);
    }
    // Key Band: a 1 kHz hit is no kick, so Lows ignores it.
    auto r = rig();
    r.set("trigger", 1.f);
    r.set("sidechain", 1.f);
    r.set("key_band", 1.f);
    CHECK_NEAR(r.run(dc(n), dc(n), &key).first[hit + 100], 1.0, 1e-6);
    const Signal kick = burst(n, hit, 60.0);
    r.reset();
    CHECK(r.run(dc(n), dc(n), &kick).first[hit + 2000] < 0.2);
}

TEST_CASE(ducker_splits_the_band_and_smooths_its_jumps) {
    // Silence for the whole cycle: only what lies above Split is left; Listen plays the low part.
    const auto tone = [](double hz) { return sine(2 * kBeat, hz, kRate, 0.5); };
    auto r = rig();
    r.set("p2_y", 0.f);
    r.set("band", 1.f);
    r.set("split", 500.f);
    CHECK(rms(r.run_mono(tone(50.0)), kBeat, 2 * kBeat) < 0.002);
    r.reset();
    CHECK_NEAR(rms(r.run_mono(tone(5000.0)), kBeat, 2 * kBeat), 0.5 / std::sqrt(2.0), 0.005);
    r.set("mix", 0.f);
    r.set("listen", 1.f);
    r.reset();
    CHECK_NEAR(rms(r.run_mono(tone(50.0)), kBeat, 2 * kBeat), 0.5 / std::sqrt(2.0), 0.005);
    r.reset();
    CHECK(rms(r.run_mono(tone(5000.0)), kBeat, 2 * kBeat) < 0.002);

    // The jump from full to silent at the cycle's start: at once, or over a few milliseconds.
    for (const bool smooth : {false, true}) {
        auto s = rig();
        s.set("smooth", smooth ? 1.f : 0.f);
        const Signal out = s.run_mono(dc(2 * kBeat));
        CHECK_NEAR(out[kBeat + 1], smooth ? 0.99 : 0.0, 0.02);
        CHECK(out[kBeat + 1000] < 0.05);
    }
}

TEST_CASE(ducker_output_does_not_depend_on_the_block_size) {
    Signal in(2 * kBeat);
    for (std::size_t i = 0; i < in.size(); ++i) in[i] = static_cast<float>(0.5 * std::sin(0.05 * static_cast<double>(i)));
    const auto play = [&](uint32_t block) {
        DeviceRig r("ducker", builtin_defaults("ducker"), kRate, block);
        r.set_transport(true, 120.0, 1234);
        return r.run_mono(in);
    };
    const Signal a = play(256), b = play(64);
    float worst = 0.0f;
    for (std::size_t i = 0; i < in.size(); ++i) worst = std::max(worst, std::fabs(a[i] - b[i]));
    CHECK(worst < 2e-4f);
}
