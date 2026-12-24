// Keeps an instrument free of stuck notes while note effects (an arpeggiator)
// stand in front of it.
//
// The effects decide which notes sound, so the track's own note-offs no longer
// match what the instrument plays. Whenever the chain of running effects changes
// (one is switched, added, moved or removed) the gate releases everything that
// sounds and presses the keys the track still holds again, so a held chord goes
// on through the new chain. RT-safe; mutated only by the RT owner.
#pragma once

#include "midi_event.hpp"

#include <algorithm>
#include <cstdint>
#include <cstring>

namespace dstudio {

class NoteGate {
public:
    // Something still has to be tracked or released.
    bool engaged() const noexcept { return chain_ != 0; }

    // The block's events before the effects. `chain` names the running effects
    // (0 = none). Returns the new count; `changed` = the effects start afresh.
    uint32_t before(uint64_t chain, MidiEvent* ev, uint32_t n, uint32_t cap, bool& changed) noexcept {
        changed = chain != chain_;
        release_ = changed;
        if (changed) {
            uint32_t k = 0;
            for (uint8_t v : held_) k += v > 0 ? 1u : 0u;
            k = std::min(k, cap);
            n = std::min(n, cap - k);
            std::memmove(ev + k, ev, sizeof(MidiEvent) * n);
            uint32_t at = 0;
            for (uint32_t p = 0; p < 128 && at < k; ++p)
                if (held_[p] > 0) ev[at++] = MidiEvent{0, 0x90, static_cast<uint8_t>(p), held_[p], 0};
            n += k;
            chain_ = chain;
        }
        track(ev, n, held_);
        if (chain == 0) std::memset(held_, 0, sizeof held_);
        return n;
    }

    // The block's events after the effects, on their way to the instrument.
    uint32_t after(MidiEvent* ev, uint32_t n, uint32_t cap) noexcept {
        if (release_) {
            uint32_t k = 0;
            for (uint8_t v : sounding_) k += v > 0 ? 1u : 0u;
            k = std::min(k, cap);
            n = std::min(n, cap - k);
            std::memmove(ev + k, ev, sizeof(MidiEvent) * n);
            uint32_t at = 0;
            for (uint32_t p = 0; p < 128 && at < k; ++p)
                if (sounding_[p] > 0) ev[at++] = MidiEvent{0, 0x80, static_cast<uint8_t>(p), 64, 0};
            n += k;
            release_ = false;
        }
        track(ev, n, sounding_);
        if (chain_ == 0) std::memset(sounding_, 0, sizeof sounding_);
        return n;
    }

private:
    static void track(const MidiEvent* ev, uint32_t n, uint8_t (&notes)[128]) noexcept {
        for (uint32_t i = 0; i < n; ++i) {
            const uint8_t kind = ev[i].status & 0xF0;
            if (kind == 0x90 && ev[i].data2 > 0) notes[ev[i].data1 & 0x7F] = ev[i].data2;
            else if (kind == 0x80 || kind == 0x90) notes[ev[i].data1 & 0x7F] = 0;
            else if (kind == 0xB0 && (ev[i].data1 == 120 || ev[i].data1 == 123)) std::memset(notes, 0, sizeof notes);
        }
    }

    uint64_t chain_ = 0;
    bool release_ = false;
    uint8_t held_[128] = {};     // velocities of the keys the track holds
    uint8_t sounding_[128] = {}; // and of what the instrument was sent
};

} // namespace dstudio
