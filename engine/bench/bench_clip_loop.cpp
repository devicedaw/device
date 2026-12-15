// Clip loop benchmark: 32 audio tracks x 4 clips through se_render_offline
// (the device-callback process path) at 48 kHz / 256 frames, the clips
// playing once against the same clips looping (se_session_publish_v8):
// half-second loops (a wrap every ~94 blocks per clip) and 300-frame loops
// (one or two wraps in every block), 1:1 and Re-pitch warped (identity map).
// Prints measurements only; no pass/fail thresholds.
//
// usage: dstudio_clip_loop_bench [blocks=4000]
#include "bench_util.hpp"

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <string>
#include <vector>

using bench::BlockTimes;
using bench::create_engine;
using bench::kBlock;
using bench::kRate;
using bench::time_blocks;
using bench::write_clip_source;

namespace {

constexpr uint32_t kTracks = 32;
constexpr uint32_t kClips = 4;

// loop_len 0: the clips play once; warped: Re-pitch along an identity map.
BlockTimes run(const std::string& file, uint32_t blocks, int64_t loop_len, bool warped) {
    se_engine* e = create_engine();
    se_asset_info info{};
    if (se_asset_load_file(e, file.c_str(), &info) != SE_OK) {
        std::fprintf(stderr, "load failed: %s\n", se_last_error());
        std::exit(1);
    }
    // Back-to-back clips covering the whole rendered range, as in dstudio_engine_bench.
    const int64_t total = static_cast<int64_t>(blocks) * kBlock;
    const int64_t clip_len = total / kClips + 1024;
    std::vector<std::vector<se_clip_desc>> clips(kTracks);
    std::vector<se_track_desc_v6> tds(kTracks);
    std::vector<se_warp_point> points;
    std::vector<se_clip_warp_desc> warps;
    std::vector<se_clip_loop_desc> loops;
    points.reserve(2 * kTracks * kClips);
    for (uint32_t t = 0; t < kTracks; ++t) {
        for (uint32_t c = 0; c < kClips; ++c) {
            se_clip_desc cd{};
            cd.clip_id = t * kClips + c + 1;
            cd.asset_id = info.asset_id;
            cd.timeline_start = static_cast<int64_t>(c) * (total / kClips);
            cd.source_offset = (t * 131) % 1000;
            cd.length = clip_len;
            cd.gain = 0.5f;
            clips[t].push_back(cd);
            if (warped) {
                const auto at = static_cast<double>(cd.source_offset);
                points.push_back({cd.timeline_start, at});
                points.push_back({cd.timeline_start + clip_len, at + static_cast<double>(clip_len)});
                se_clip_warp_desc w{};
                w.clip_id = cd.clip_id;
                w.mode = SE_WARP_REPITCH;
                w.points = &points[points.size() - 2];
                w.point_count = 2;
                warps.push_back(w);
            }
            const int64_t start = 1000 + (t * 37) % 500;
            if (loop_len > 0) loops.push_back({cd.clip_id, start, start + loop_len + t % 7});
        }
        se_track_desc_v6& td = tds[t];
        td = se_track_desc_v6{};
        td.track_id = t + 1;
        td.gain = 0.25f;
        td.pan = std::sin(static_cast<float>(t));
        td.clips = clips[t].data();
        td.clip_count = kClips;
    }
    se_session_desc_v8 d{};
    d.v7.v6.tracks = tds.data();
    d.v7.v6.track_count = kTracks;
    d.v7.v6.master_gain = 0.5f;
    d.v7.warps = warps.empty() ? nullptr : warps.data();
    d.v7.warp_count = static_cast<uint32_t>(warps.size());
    d.loops = loops.empty() ? nullptr : loops.data();
    d.loop_count = static_cast<uint32_t>(loops.size());
    if (se_session_publish_v8(e, &d) != SE_OK) {
        std::fprintf(stderr, "publish failed: %s\n", se_last_error());
        std::exit(1);
    }
    return time_blocks(e, blocks);
}

} // namespace

int main(int argc, char** argv) {
    const uint32_t blocks = argc > 1 ? static_cast<uint32_t>(std::atoi(argv[1])) : 4000;
    // One 20 s stereo asset; clips play past its end only when they loop.
    const std::string path = dstudio::os::path_to_utf8(std::filesystem::temp_directory_path() / "dstudio_clip_loop_bench.wav");
    if (!write_clip_source(path)) {
        std::fprintf(stderr, "cannot write %s\n", path.c_str());
        return 1;
    }
    std::printf("dstudio_clip_loop_bench: %u tracks x %u clips, %u blocks x %u frames @ %.0f Hz (deadline %.1f us/block)\n",
                kTracks, kClips, blocks, kBlock, kRate, kBlock / kRate * 1e6);
    std::printf("%30s %14s %14s %14s\n", "clips", "avg us/block", "p99 us/block", "max us/block");
    const struct {
        const char* name;
        int64_t loop;
        bool warped;
    } cases[] = {{"1:1, play once", 0, false},           {"1:1, 0.5 s loops", 24000, false},
                 {"1:1, 300-frame loops", 300, false},    {"Re-pitch, play once", 0, true},
                 {"Re-pitch, 0.5 s loops", 24000, true}, {"Re-pitch, 300-frame loops", 300, true}};
    for (const auto& c : cases) {
        const BlockTimes res = run(path, blocks, c.loop, c.warped);
        std::printf("%30s %14.2f %14.2f %14.2f\n", c.name, res.avg, res.p99, res.max);
    }
    std::filesystem::remove(path);
    return 0;
}
