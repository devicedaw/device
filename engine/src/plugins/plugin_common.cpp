#include "plugin_instance.hpp"
#include "../devices/builtin.hpp"

#include <algorithm>
#include <iterator>
#include <thread>

#if defined(__APPLE__)
#include <pthread.h>
#elif defined(__linux__)
#include <sys/syscall.h>
#include <unistd.h>
#endif

namespace dstudio {

const char* plugin_format_name(PluginFormat f) noexcept {
    switch (f) {
    case PluginFormat::AudioUnit: return "Audio Unit";
    case PluginFormat::Vst3: return "VST3";
    case PluginFormat::Clap: return "CLAP";
    case PluginFormat::Builtin: return "Built-in";
    }
    return "?";
}

#if !defined(__APPLE__) && !defined(__linux__)
namespace {
// Windows has no "main thread" query: remember the thread that ran the
// static initialisers, i.e. the process's initial thread (this library is
// linked statically into the executable).
const std::thread::id g_initial_thread = std::this_thread::get_id();
} // namespace
#endif

// True on the process's main thread (macOS: the Cocoa main thread; Linux:
// the initial thread; Windows: the thread that ran the static initialisers).
bool on_platform_main_thread() noexcept {
#if defined(__APPLE__)
    return pthread_main_np() != 0;
#elif defined(__linux__)
    // The initial thread's tid equals the process id.
    return static_cast<pid_t>(::syscall(SYS_gettid)) == ::getpid();
#else
    return std::this_thread::get_id() == g_initial_thread;
#endif
}

void PluginInstance::suspend() noexcept {
    suspended_.store(true, std::memory_order_seq_cst);
    while (in_process_.load(std::memory_order_seq_cst)) std::this_thread::yield();
}

bool PluginInstance::push_param(const ParamChange& c) noexcept {
    std::lock_guard lock(param_mutex_);
    return params_.push(c);
}

bool PluginInstance::set_parameter(uint32_t id, double value) noexcept {
    const ParamChange c{id, value};
    on_parameter_set(c);
    return push_param(c);
}

std::shared_ptr<PluginInstance> create_plugin_instance(const PluginSpec& spec, double sample_rate, uint32_t max_block,
                                                       std::string& err) {
    switch (spec.format) {
    case PluginFormat::AudioUnit: return create_au_instance(spec, sample_rate, max_block, err);
    case PluginFormat::Vst3: return create_vst3_instance(spec, sample_rate, max_block, err);
    case PluginFormat::Clap: return create_clap_instance(spec, sample_rate, max_block, err);
    case PluginFormat::Builtin: return create_builtin_instance(spec, sample_rate, max_block, err);
    }
    err = "unknown plugin format";
    return nullptr;
}

// ---------------------------------------------------------------- NoteFeeder

uint32_t ControllerFeeder::build(const ControllerEvent* events, const ControllerRanges* set, uint64_t graph_seq,
                                 uint64_t transport_gen, int64_t position, uint32_t frames, bool playing,
                                 MidiEvent* out, uint32_t cap) noexcept {
    uint32_t n = 0;
    const auto send = [&](uint32_t c, int64_t offset, uint16_t value, bool again = false) {
        if ((value == last_[c] && !(again && value != kRest[c])) || n == cap) return;
        last_[c] = value;
        static constexpr uint8_t kCc[SE_CTL_COUNT] = {1, 0, 64, 0, 11};
        MidiEvent e;
        e.offset = static_cast<uint32_t>(offset);
        if (c == SE_CTL_PITCH_BEND) {
            e.status = 0xE0;
            e.data1 = static_cast<uint8_t>(value & 0x7F);
            e.data2 = static_cast<uint8_t>(value >> 7);
        } else if (c == SE_CTL_AFTERTOUCH) {
            e.status = 0xD0;
            e.data1 = static_cast<uint8_t>(value);
        } else {
            e.status = 0xB0;
            e.data1 = kCc[c];
            e.data2 = static_cast<uint8_t>(value);
        }
        out[n++] = e;
    };
    if (!playing || frames == 0) {
        for (uint32_t c = 0; c < SE_CTL_COUNT; ++c) send(c, 0, kRest[c]);
        synced_ = false;
        moved_ = !std::equal(std::begin(last_), std::end(last_), std::begin(kRest));
        return n;
    }
    // Starts, jumps, loop wraps and new sessions: the value in effect here (sent again even if
    // unchanged: the instrument may have been reset or bypassed in between).
    const bool chase = !synced_ || graph_seq != seen_seq_ || transport_gen != seen_gen_ || position != expected_pos_;
    const int64_t end = position + frames;
    for (uint32_t c = 0; c < SE_CTL_COUNT; ++c) {
        const ControllerEvent* const first = set != nullptr ? events + (c == 0 ? set->begin : set->end[c - 1]) : nullptr;
        const ControllerEvent* const last = set != nullptr ? events + set->end[c] : nullptr;
        const ControllerEvent* it =
            std::lower_bound(first, last, position, [](const ControllerEvent& a, int64_t v) { return a.frame < v; });
        if (chase && (it == last || it->frame > position)) send(c, 0, it != first ? it[-1].value : kRest[c], true);
        for (; it != last && it->frame < end; ++it) send(c, it->frame - position, it->value);
    }
    seen_seq_ = graph_seq;
    seen_gen_ = transport_gen;
    expected_pos_ = end;
    synced_ = true;
    moved_ = !std::equal(std::begin(last_), std::end(last_), std::begin(kRest));
    return n;
}

uint32_t NoteFeeder::build(const NoteEvent* notes, uint32_t note_count, uint64_t graph_seq, uint64_t transport_gen,
                           int64_t position, uint32_t frames, bool playing, MidiEvent* out, uint32_t cap,
                           uint32_t have) noexcept {
    uint32_t n = have;
    const auto push = [&](int64_t offset, uint8_t status, uint8_t d1, uint8_t d2) {
        if (n < cap) out[n++] = MidiEvent{static_cast<uint32_t>(std::max<int64_t>(offset, 0)), status, d1, d2, 0};
    };
    const auto remove_at = [&](uint32_t i) { sounding_[i] = sounding_[--count_]; };

    // 1. Playback jump: everything that sounds stops.
    const bool discontinuity = playing && have_pos_ && position != expected_pos_;
    if (transport_gen != seen_gen_ || discontinuity) {
        seen_gen_ = transport_gen;
        if (count_ > 0) {
            for (uint32_t i = 0; i < count_; ++i) push(0, 0x80, sounding_[i].pitch, 0);
            push(0, 0xB0, 123, 0); // all notes off (for MIDI-driven formats)
        }
        count_ = 0;
        have_pos_ = false;
    }

    // 2. Republish: re-match sounding notes by (start, pitch).
    if (graph_seq != seen_seq_) {
        seen_seq_ = graph_seq;
        for (uint32_t i = 0; i < count_;) {
            Sounding& s = sounding_[i];
            const NoteEvent* it = std::lower_bound(notes, notes + note_count, s.start,
                                                   [](const NoteEvent& a, int64_t v) { return a.start < v; });
            bool found = false;
            for (; it != notes + note_count && it->start == s.start; ++it)
                if (it->pitch == s.pitch) {
                    s.end = it->end;
                    found = true;
                    break;
                }
            if (found) {
                ++i;
            } else {
                push(0, 0x80, s.pitch, 0);
                remove_at(i);
            }
        }
    }

    if (playing && frames > 0) {
        const int64_t end = position + frames;
        // 3. Note-offs due in this segment (or overdue after a re-match).
        for (uint32_t i = 0; i < count_;) {
            if (sounding_[i].end < end) {
                push(sounding_[i].end - position, 0x80, sounding_[i].pitch, 0);
                remove_at(i);
            } else {
                ++i;
            }
        }
        // 4. Note-ons starting in this segment.
        const NoteEvent* it = std::lower_bound(notes, notes + note_count, position,
                                               [](const NoteEvent& a, int64_t v) { return a.start < v; });
        for (; it != notes + note_count && it->start < end; ++it) {
            const int64_t on = it->start - position;
            // A retriggered pitch ends the previous note first (MIDI has one
            // voice per channel/key).
            for (uint32_t i = 0; i < count_; ++i)
                if (sounding_[i].pitch == it->pitch) {
                    push(on, 0x80, it->pitch, 0);
                    remove_at(i);
                    break;
                }
            push(on, 0x90, it->pitch, it->velocity);
            if (it->end < end) {
                push(it->end - position, 0x80, it->pitch, 0);
            } else if (count_ < kMaxSounding) {
                sounding_[count_++] = Sounding{it->start, it->end, it->pitch};
            } else {
                push(on, 0x80, it->pitch, 0); // no room to track it: cut
            }
        }
        expected_pos_ = end;
        have_pos_ = true;
    }

    // Stable insertion sort by offset; at equal offsets note-offs (and
    // CCs) precede note-ons. n is small.
    const auto key = [](const MidiEvent& e) {
        return (static_cast<uint64_t>(e.offset) << 1) | ((e.status & 0xF0) == 0x90 ? 1u : 0u);
    };
    for (uint32_t i = 1; i < n; ++i) {
        const MidiEvent e = out[i];
        uint32_t j = i;
        while (j > 0 && key(out[j - 1]) > key(e)) {
            out[j] = out[j - 1];
            --j;
        }
        out[j] = e;
    }
    return n;
}

} // namespace dstudio
