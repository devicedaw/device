// Scaffolding shared by the engine benchmarks: the rendering format, the
// stereo float WAV fixtures, and the timed loop of the clip benchmarks.
#pragma once

#include "platform/os.hpp"
#include "dstudio_engine.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <numbers>
#include <string>
#include <vector>

namespace bench {

inline constexpr double kRate = 48000.0;
inline constexpr uint32_t kBlock = 256;

inline bool write_float_wav(const std::string& path, const std::vector<float>& l, const std::vector<float>& r) {
    std::FILE* f = dstudio::os::fopen_utf8(path.c_str(), "wb");
    if (!f) return false;
    const auto frames = static_cast<uint32_t>(l.size());
    const uint32_t data = frames * 8;
    auto u32 = [&](uint32_t v) { std::fwrite(&v, 4, 1, f); }; // little-endian host assumed (macOS/arm64, x86)
    auto u16 = [&](uint16_t v) { std::fwrite(&v, 2, 1, f); };
    std::fwrite("RIFF", 1, 4, f);
    u32(36 + data);
    std::fwrite("WAVEfmt ", 1, 8, f);
    u32(16);
    u16(3);
    u16(2);
    u32(48000);
    u32(48000 * 8);
    u16(8);
    u16(32);
    std::fwrite("data", 1, 4, f);
    u32(data);
    for (uint32_t i = 0; i < frames; ++i) {
        std::fwrite(&l[i], 4, 1, f);
        std::fwrite(&r[i], 4, 1, f);
    }
    return std::fclose(f) == 0;
}

// A stereo engine at kRate / kBlock; exits when it cannot be created.
inline se_engine* create_engine() {
    se_config cfg{SE_ABI_VERSION, kRate, kBlock, 2};
    se_engine* e = se_engine_create(&cfg);
    if (!e) {
        std::fprintf(stderr, "create failed: %s\n", se_last_error());
        std::exit(1);
    }
    return e;
}

// ---- clip benchmarks (bench_clip_fade.cpp, bench_clip_loop.cpp)

// 20 s of two sines, the one asset every clip plays.
inline bool write_clip_source(const std::string& path) {
    const std::size_t frames = static_cast<std::size_t>(kRate * 20);
    std::vector<float> l(frames), r(frames);
    for (std::size_t i = 0; i < frames; ++i) {
        const double t = static_cast<double>(i) / kRate;
        l[i] = static_cast<float>(0.3 * std::sin(2 * std::numbers::pi * 110.0 * t));
        r[i] = static_cast<float>(0.3 * std::sin(2 * std::numbers::pi * 165.0 * t));
    }
    return write_float_wav(path, l, r);
}

// us per block.
struct BlockTimes {
    double avg = 0.0, p99 = 0.0, max = 0.0;
};

// Plays the published session from its start for `blocks` blocks, after 50
// warm-up blocks, and destroys the engine.
inline BlockTimes time_blocks(se_engine* e, uint32_t blocks) {
    se_transport_play(e);
    std::vector<float> buf(kBlock * 2);
    for (int i = 0; i < 50; ++i) se_render_offline(e, buf.data(), kBlock); // warm-up
    se_transport_seek(e, 0);
    std::vector<double> times(blocks);
    const auto t_all = std::chrono::steady_clock::now();
    for (uint32_t b = 0; b < blocks; ++b) {
        const auto t0 = std::chrono::steady_clock::now();
        se_render_offline(e, buf.data(), kBlock);
        times[b] = std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count();
    }
    const double wall_us = std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t_all).count();
    se_engine_destroy(e);
    std::sort(times.begin(), times.end());
    return {wall_us / blocks, times[static_cast<std::size_t>(0.99 * (blocks - 1))], times.back()};
}

} // namespace bench
