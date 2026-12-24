// Voice Shifter (engine/src/devices/voice_shifter.cpp): transparency at rest, pitch and formants
// apart and linked, the Key and Robot targets, Air and the readouts, through the shared harness.
#include "device_harness.hpp"
#include "sampler_defaults.hpp"

#include <numbers>

using namespace devtest;
using namespace testutil;

namespace {

constexpr double kRate = 48000.0;
constexpr std::size_t kFrames = 48000, kFrom = 24000;

double midi_hz(double m) { return 440.0 * std::exp2((m - 69.0) / 12.0); }
double cents(double hz, double ref) { return 1200.0 * std::log2(hz / ref); }

// A voice of harmonics under one resonance at 1 kHz; `vibrato` in semitones at 5 Hz.
Signal voice(double midi, double vibrato = 0.0) {
    Signal s(kFrames, 0.0f);
    double phase = 0.0;
    for (std::size_t i = 0; i < kFrames; ++i) {
        const double f0 = midi_hz(midi + vibrato * std::sin(2.0 * std::numbers::pi * 5.0 * static_cast<double>(i) / kRate));
        phase += f0 / kRate;
        for (int k = 1; k <= 24; ++k) {
            const double d = (k * f0 - 1000.0) / 200.0;
            s[i] += static_cast<float>(0.2 / (1.0 + d * d) * std::sin(2.0 * std::numbers::pi * k * phase));
        }
        s[i] += static_cast<float>(0.2 * std::sin(2.0 * std::numbers::pi * phase)); // a clear fundamental
    }
    return s;
}

struct Out {
    Signal y;
    std::vector<float> ro;
};
Out run(const Signal& x, std::initializer_list<std::pair<const char*, float>> set) {
    DeviceRig r("voice-shifter", builtin_defaults("voice-shifter"), kRate, 256);
    for (const auto& [id, v] : set) r.set(id, v);
    Out o{r.run_mono(x), {}};
    const auto ro = r.readouts();
    o.ro.assign(ro.begin(), ro.end());
    return o;
}

// The level around `hz`: the strongest harmonic of `f0` near it.
double near_level(const Signal& s, double f0, double hz) { return db(tone_level(s, std::round(hz / f0) * f0, kRate, kFrom)); }

} // namespace

TEST_CASE(voice_shifter_at_rest_is_the_delayed_input) {
    DeviceRig r("voice-shifter", builtin_defaults("voice-shifter"), kRate, 256);
    const uint32_t lat = r.instance().latency();
    CHECK_EQ(lat, 2048u);
    const Signal x = noise(9600, 0.5f, 11);
    const Signal y = r.run_mono(x);
    std::size_t bad = 0;
    for (std::size_t i = lat; i < x.size(); ++i) bad += y[i] != x[i - lat];
    CHECK_EQ(bad, std::size_t{0});
}

TEST_CASE(voice_shifter_moves_pitch_and_formants_apart) {
    const double f0 = midi_hz(48.0);
    const Signal x = voice(48.0);
    // Pitch alone keeps the resonance at 1 kHz; with Link it moves along to 1.5 kHz.
    const Signal up = run(x, {{"pitch", 7.f}}).y;
    const double up0 = midi_hz(55.0);
    CHECK_NEAR(cents(zero_cross_hz(run(tone(kFrames, f0, kRate, 0.4), {{"pitch", 7.f}}).y, kRate, kFrom, kFrames), up0), 0.0, 5.0);
    CHECK(near_level(up, up0, 1000.0) > near_level(up, up0, 1500.0) + 6.0);
    const Signal linked = run(x, {{"pitch", 7.f}, {"link", 1.f}}).y;
    CHECK(near_level(linked, up0, 1500.0) > near_level(linked, up0, 1000.0) + 6.0);
    // Formant alone moves the resonance and leaves the notes where they were.
    const Signal small = run(x, {{"formant", 7.f}}).y;
    CHECK(near_level(small, f0, 1500.0) > near_level(small, f0, 1000.0) + 6.0);
}

TEST_CASE(voice_shifter_key_and_robot_pick_the_note) {
    // Key with C and G only: E4 +20 cents goes to G4, then Pitch adds an octave.
    const Out key = run(tone(kFrames, midi_hz(64.2), kRate, 0.4), {{"mode", 1.f}, {"notes", 1.f + 128.f}, {"pitch", 12.f}});
    CHECK_NEAR(cents(zero_cross_hz(key.y, kRate, kFrom, kFrames), midi_hz(79.0)), 0.0, 8.0);
    CHECK_EQ(key.ro[0], 1.0f);
    CHECK_NEAR(key.ro[1], 64.2, 0.05);
    CHECK_NEAR(key.ro[2], 14.8, 0.1);
    CHECK_NEAR(key.ro[3], 79.0, 1e-3);
    // Robot: a voice with vibrato around D4 comes out on C4 and stays there.
    const Out robot = run(voice(62.0, 0.5), {{"mode", 2.f}});
    CHECK_NEAR(robot.ro[3], 60.0, 1e-3);
    double low = 1e9, high = 0.0;
    for (std::size_t at = kFrom; at + 4800 <= kFrames; at += 2400) {
        double best = 0.0, best_hz = 0.0;
        for (double c = -100.0; c <= 100.0; c += 5.0) {
            const double hz = midi_hz(60.0 + c * 0.01), level = tone_level(robot.y, hz, kRate, at, at + 4800);
            if (level > best) best = level, best_hz = hz;
        }
        low = std::min(low, best_hz);
        high = std::max(high, best_hz);
    }
    CHECK(cents(high, low) < 40.0);
}

TEST_CASE(voice_shifter_air_adds_breath_above_the_voice) {
    const Signal x = voice(48.0);
    const auto hiss = [](const Signal& s) { // what lies between the harmonics around 5 kHz
        double sum = 0.0;
        for (int k = 38; k < 42; ++k) sum += tone_level(s, midi_hz(48.0) * (k + 0.5), kRate, kFrom);
        return sum;
    };
    const Signal dry = run(x, {}).y, airy = run(x, {{"air", 100.f}}).y;
    CHECK(hiss(airy) > 4.0 * hiss(dry));
    CHECK(all_finite(airy));
    CHECK_NEAR(near_level(airy, midi_hz(48.0), 1000.0), near_level(dry, midi_hz(48.0), 1000.0), 1.0);
}
