// Phase-vocoder pitch shifter (mono), shared by the Pitch Shifter, the Voice
// Shifter and the Reverb's Shimmer mode.
//
// Analysis / resynthesis with a Hann window at 4x overlap. Spectral peaks
// are moved to their new frequency together with their region of influence
// (Laroche & Dolson "shifting regions" with identity phase locking), which
// keeps partials coherent and avoids the phasiness of bin-by-bin vocoders.
// With formant preservation on, the spectral envelope (cepstrum, low
// quefrencies) of the input is kept in place: every moved bin is rescaled by
// envelope(new) / envelope(old). The envelope can itself be moved
// (set_formant_ratio), and Air adds noise under it, for breath.
//
// Latency: fft_size samples (a hop completes one frame after it is analysed). prepare() allocates; reset() and
// process() are RT safe.
#pragma once

#include "spectral.hpp"

#include <cstdint>
#include <vector>

namespace dstudio::dsp {

class PitchShifter {
public:
    // fft_size: power of two (1024..8192).
    void prepare(uint32_t fft_size);
    void reset() noexcept;
    // Pitch ratio (2 = one octave up), clamped to 0.25..4.
    void set_ratio(float ratio) noexcept;
    void set_formant(bool on) noexcept { formant_ = on; }
    // Where the kept envelope goes: 1 leaves the formants in place, 2 moves them up an octave.
    void set_formant_ratio(float ratio) noexcept;
    // For a voice of a known pitch: follows its envelope as finely as `period` (samples) allows
    // without following the harmonics themselves. 0 = the smoothing that suits any input.
    void set_voice_period(float period) noexcept;
    // Noise shaped by the envelope, fading in over an octave from `start_bin`; 0 = none.
    void set_air(float gain, float start_bin) noexcept {
        air_ = gain;
        air_start_ = start_bin;
    }
    // Mono, in-place allowed (in == out).
    void process(const float* in, float* out, uint32_t n) noexcept;
    uint32_t latency() const noexcept { return n_; }
    uint32_t fft_size() const noexcept { return n_; }

private:
    void frame() noexcept;
    void envelope(const float* mag, float* env) noexcept;
    void add_air(const float* env) noexcept;

    RealFft fft_;
    uint32_t n_ = 0, hop_ = 0, bins_ = 0, pos_ = 0;
    float ratio_ = 1.0f, formant_ratio_ = 1.0f, air_ = 0.0f, air_start_ = 1.0f;
    uint32_t seed_ = 1, keep_ = 12;
    bool formant_ = false;
    std::vector<float> window_, in_fifo_, out_fifo_, accum_, frame_;
    std::vector<float> re_, im_, mag_, phase_, last_phase_, omega_, out_phase_acc_;
    std::vector<float> out_re_, out_im_, out_mag_, out_ph_, env_in_, env_out_, cep_, cep_re_, cep_im_;
    std::vector<int32_t> peaks_;
};

} // namespace dstudio::dsp
