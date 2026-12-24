// The laws of Weave's styles: what Amount and Length (0..1) mean in each, and where its taps and
// notes lie. dstudio_core::builtin::weave shows the same values.
#pragma once

#include <algorithm>
#include <cmath>

namespace dstudio::weave {

enum class Style : int { kStack, kShuffle, kBend, kMist, kDrone, kCascade, kStutter, kSwap, kLadder, kEchoes, kSkip, kPrism };
constexpr int kStyles = 12;
enum class Octaves : int { kUnison, kUp, kDown, kUpDown };

// Time choices in quarter notes: 1/1, 1/2., 1/2, 1/4., 1/4, 1/8., 1/8, 1/16., 1/16, 1/32.
constexpr int kTimes = 10;
constexpr float kTimeBeats[kTimes] = {4.0f, 3.0f, 2.0f, 1.5f, 1.0f, 0.75f, 0.5f, 0.375f, 0.25f, 0.125f};
// Space Mode -> the Reverb's mode: Room, Hall, Plate, Haze.
constexpr float kSpaceModes[4] = {0.0f, 1.0f, 2.0f, 5.0f};

inline int whole(float v) noexcept { return static_cast<int>(std::floor(v + 0.5f)); }

inline int loop_steps(float t) noexcept { return whole(1.0f + 15.0f * std::pow(t, 1.585f)); }
inline int shuffle_steps(float t) noexcept { return whole(1.0f + 15.0f * t); }
inline int stack_loops(float t) noexcept { return static_cast<int>(1.0f + 3.0f * t + 1e-4f); }
inline float bend_semitones(float t) noexcept { return 12.0f * std::pow(t, 1.78f); }
inline float mist_rate(float t) noexcept { return 3.0f + 47.0f * t * t; }
inline float mist_seconds(float t) noexcept { return 0.03f + 6.0f * t * t; }
inline float drone_spread(float t) noexcept { return std::max(0.01f, 0.5f * t); }
inline float drone_seconds(float t) noexcept { return 0.4f + 14.0f * t * t; } // for ever at 1
inline int cascade_copies(float t) noexcept { return whole(2.0f + 10.0f * t); }
inline float cascade_gain(float t) noexcept { return 0.55f + 0.405f * t; }

// A slice of a step, and whether it halves in the second half of the run.
struct StutterSize {
    float step;
    bool speeds_up;
};
inline StutterSize stutter_size(float t) noexcept {
    constexpr StutterSize kSizes[5] = {{0.5f, false}, {1.0f / 3.0f, false}, {0.25f, false}, {0.125f, false}, {0.25f, true}};
    return kSizes[std::min(4, static_cast<int>(5.0f * t))];
}
inline int stutter_times(float t) noexcept { return whole(2.0f + 14.0f * t); }
inline int swap_kinds(float t) noexcept { return static_cast<int>(1.0f + 3.0f * t + 1e-4f); }
inline float swap_chance(float t) noexcept { return 0.08f + 0.62f * t; }

// Fourths, fifths and octaves: they sit with any key.
constexpr float kLadder[8] = {0.0f, 5.0f, 7.0f, 12.0f, 17.0f, 19.0f, 24.0f, 12.0f};
inline int ladder_notes(float t) noexcept { return whole(2.0f + 6.0f * t); }
inline float ladder_length(float t) noexcept { return 0.3f + 1.3f * t; }

inline int tap_count(Style s, float t) noexcept { return whole(s == Style::kSkip ? 2.0f + 6.0f * t : 1.0f + 7.0f * t); }
inline float tap_feedback(Style s, float t) noexcept {
    return t * (s == Style::kEchoes ? 0.85f : s == Style::kSkip ? 0.7f : 0.6f);
}
// Steps back of tap k. Skip leaves the grid's even spacing.
inline float tap_step(Style s, int k) noexcept {
    constexpr float kSkip[8] = {0.75f, 1.5f, 2.5f, 3.25f, 4.5f, 5.25f, 6.25f, 7.5f};
    return s == Style::kSkip ? kSkip[k] : static_cast<float>(k + 1);
}
inline float tap_gain(int k) noexcept { return std::pow(0.8f, static_cast<float>(k)); }
// Prism's taps climb and fall in turn; one direction alone when Octaves names it.
inline float prism_semitones(Octaves o, int k) noexcept {
    if (o == Octaves::kUp) return 12.0f;
    if (o == Octaves::kDown) return -12.0f;
    return k % 2 == 0 ? 12.0f : -12.0f;
}

// Length of a tick in steps: the style decides anew at each.
inline float ticks(Style s, float amount) noexcept {
    if (s != Style::kStutter) return 1.0f;
    const StutterSize size = stutter_size(amount);
    return size.speeds_up ? 0.5f * size.step : size.step;
}

} // namespace dstudio::weave
