// Weave (engine/src/devices/weave.cpp): what each style plays against the song's grid, Hold, the
// octaves, feedback that stays bounded, and block splitting.
#include "device_harness.hpp"
#include "devices/weave_styles.hpp"
#include "sampler_defaults.hpp"

using namespace devtest;
using namespace testutil;
using dstudio::weave::Style;

namespace {

constexpr double kRate = 48000.0;
constexpr std::size_t kStep = 12000; // 1/8 at 120 BPM

DeviceRig rig(Style style) {
    DeviceRig r("weave", builtin_defaults("weave"), kRate, 256);
    r.set_transport(true, 120.0, 0);
    r.set("style", static_cast<float>(style));
    r.set("mix", 100.f);
    r.set("space", 0.f);
    r.set("width", 0.f);
    r.set("smooth", 0.f);
    return r;
}

// Where (in samples) `s` rises above `level` after having been silent for 20 ms.
std::vector<std::size_t> onsets(const Signal& s, float level) {
    std::vector<std::size_t> out;
    std::size_t last = 0;
    bool seen = false;
    for (std::size_t i = 0; i < s.size(); ++i) {
        if (std::fabs(s[i]) < level) continue;
        if (!seen || i - last > 960) out.push_back(i);
        last = i;
        seen = true;
    }
    return out;
}

Signal click(std::size_t n, std::size_t at) {
    Signal s(n, 0.0f);
    for (std::size_t i = 0; i < 48; ++i) s[at + i] = 0.5f;
    return s;
}

} // namespace

TEST_CASE(weave_echoes_repeat_on_the_grid_and_fall) {
    auto r = rig(Style::kEchoes);
    r.set("amount", 30.f); // three taps
    r.set("length", 0.f);
    const Signal out = r.run_mono(click(6 * kStep, 3000));
    const auto at = onsets(out, 0.05f);
    CHECK_EQ(at.size(), 3u);
    for (std::size_t k = 0; k < at.size(); ++k) CHECK_NEAR(static_cast<double>(at[k]), 3000.0 + static_cast<double>((k + 1) * kStep), 2.0);
    CHECK(peak(out, at[0], at[0] + 100) > peak(out, at[1], at[1] + 100));
    CHECK(peak(out, at[1], at[1] + 100) > peak(out, at[2], at[2] + 100));
}

TEST_CASE(weave_a_straight_run_is_the_recording) {
    // Shuffle at 0 % plays every step from one loop ago: the input, one loop later.
    auto r = rig(Style::kShuffle);
    r.set("amount", 0.f);
    r.set("length", 0.f);
    r.set("smooth", 70.f);
    const Signal x = noise(6 * kStep, 0.3f, 7);
    const Signal y = r.run_mono(x);
    double err = 0.0;
    for (std::size_t i = 2 * kStep; i < x.size(); ++i) err = std::max(err, static_cast<double>(std::fabs(y[i] - x[i - kStep])));
    CHECK(err < 1e-3);
}

TEST_CASE(weave_octaves_move_the_pitch) {
    for (const auto& [octaves, hz] : {std::pair{0.f, 440.0}, {1.f, 880.0}, {2.f, 220.0}}) {
        auto r = rig(Style::kStack);
        r.set("amount", 0.f);
        r.set("length", 0.f);
        r.set("octaves", octaves);
        const Signal out = r.run_mono(tone(8 * kStep, 440.0, kRate, 0.3));
        CHECK_NEAR(zero_cross_hz(out, kRate, 4 * kStep + 2000, 5 * kStep - 200), hz, 0.02 * hz);
    }
}

TEST_CASE(weave_stutter_repeats_one_slice) {
    auto r = rig(Style::kStutter);
    r.set("length", 0.f); // twice a quarter step
    const Signal x = noise(4 * kStep, 0.3f, 3);
    const Signal y = r.run_mono(x);
    const std::size_t slice = kStep / 4, start = 4 * slice; // a run starts here
    for (std::size_t i = 200; i + 200 < slice; i += 97) {
        CHECK_NEAR(y[start + i], x[start - slice + i], 1e-3);
        CHECK_NEAR(y[start + slice + i], x[start - slice + i], 1e-3);
    }
}

TEST_CASE(weave_hold_keeps_playing_what_was_recorded) {
    auto r = rig(Style::kStack);
    r.set("amount", 0.f);
    r.set("length", 0.f);
    const Signal x = tone(4 * kStep, 330.0, kRate, 0.3);
    r.run_mono(x);
    r.set("hold", 1.f);
    CHECK(rms(r.run_mono(Signal(8 * kStep, 0.0f)), 4 * kStep) > 0.15);
    r.set("hold", 0.f);
    CHECK(rms(r.run_mono(Signal(8 * kStep, 0.0f)), 4 * kStep) < 1e-3);
}

TEST_CASE(weave_every_style_stays_bounded_and_ignores_block_sizes) {
    for (int s = 0; s < dstudio::weave::kStyles; ++s) {
        Signal first;
        for (const uint32_t block : {256u, 100u}) {
            DeviceRig r("weave", builtin_defaults("weave"), kRate, block);
            r.set_transport(true, 120.0, 0);
            r.set("style", static_cast<float>(s));
            r.set("length", 30.f);
            r.set("octaves", 3.f);
            r.set("mix", 100.f);
            const Signal y = r.run_mono(concat(noise(24000, 0.5f, 2), Signal(72000, 0.0f)));
            CHECK(all_finite(y));
            CHECK(peak(y) < 6.0);
            CHECK(rms(y) > 1e-3);
            if (first.empty()) first = y;
            else CHECK_NEAR(db(rms(y) / rms(first)), 0.0, 3.0);
        }
    }
}
