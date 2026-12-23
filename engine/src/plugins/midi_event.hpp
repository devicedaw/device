#pragma once

#include <cstdint>

namespace dstudio {

// A short MIDI channel message at a sample offset inside the block.
struct MidiEvent {
    uint32_t offset = 0;
    uint8_t status = 0;
    uint8_t data1 = 0;
    uint8_t data2 = 0;
    uint8_t _pad = 0;
};

} // namespace dstudio
