//! The built-in synth's parameters as the engine's flat C struct.

use crate::ffi;
use dstudio_core::instrument::{FilterMode, SynthParams, Waveform};

fn wave_to_ffi(w: Waveform) -> u8 {
    match w {
        Waveform::Saw => ffi::SE_WAVE_SAW,
        Waveform::Square => ffi::SE_WAVE_SQUARE,
        Waveform::Triangle => ffi::SE_WAVE_TRIANGLE,
        Waveform::Sine => ffi::SE_WAVE_SINE,
    }
}

/// Maps the model's [`SynthParams`] onto the engine's flat C struct (the
/// preset name is display-only and not sent). Values are passed through
/// unchanged; the engine validates the documented ranges on publish.
pub fn synth_params_to_ffi(p: &SynthParams) -> ffi::se_synth_params {
    let [o1, o2] = &p.osc;
    ffi::se_synth_params {
        osc1_wave: wave_to_ffi(o1.wave),
        osc1_octave: o1.octave,
        osc1_semitones: o1.semitones,
        osc2_wave: wave_to_ffi(o2.wave),
        osc2_octave: o2.octave,
        osc2_semitones: o2.semitones,
        filter_mode: match p.filter.mode {
            FilterMode::LowPass => ffi::SE_FILTER_LOWPASS,
            FilterMode::HighPass => ffi::SE_FILTER_HIGHPASS,
            FilterMode::BandPass => ffi::SE_FILTER_BANDPASS,
        },
        lfo_wave: wave_to_ffi(p.lfo.wave),
        polyphony: p.voice.polyphony,
        unison: p.voice.unison,
        _pad: [0; 6],
        osc1_shape: o1.shape,
        osc1_fine_cents: o1.fine_cents,
        osc1_level: o1.level,
        osc2_shape: o2.shape,
        osc2_fine_cents: o2.fine_cents,
        osc2_level: o2.level,
        cross_fm: p.cross_fm,
        sub_level: p.sub_level,
        noise_level: p.noise_level,
        filter_cutoff_hz: p.filter.cutoff_hz,
        filter_resonance: p.filter.resonance,
        filter_key_track: p.filter.key_track,
        filter_env_amount: p.filter.env_amount,
        amp_attack: p.amp_env.attack,
        amp_decay: p.amp_env.decay,
        amp_sustain: p.amp_env.sustain,
        amp_release: p.amp_env.release,
        filter_attack: p.filter_env.attack,
        filter_decay: p.filter_env.decay,
        filter_sustain: p.filter_env.sustain,
        filter_release: p.filter_env.release,
        lfo_rate_hz: p.lfo.rate_hz,
        lfo_to_pitch_cents: p.lfo.to_pitch_cents,
        lfo_to_cutoff_oct: p.lfo.to_cutoff_oct,
        lfo_to_amp: p.lfo.to_amp,
        glide: p.voice.glide,
        unison_detune_cents: p.voice.unison_detune_cents,
        output: p.output,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Engine};
    use dstudio_core::instrument::{Adsr, Filter, Lfo, Osc, Voice, factory_presets};
    use dstudio_core::snapshot::SessionSnapshot;

    #[test]
    fn default_synth_params_map_to_engine_defaults() {
        let mut engine_default = ffi::se_synth_params::default();
        // SAFETY: valid out pointer.
        unsafe { ffi::se_synth_params_default(&mut engine_default) };
        assert_eq!(synth_params_to_ffi(&SynthParams::default()), engine_default);
    }

    #[test]
    fn synth_params_mapping_covers_every_field() {
        // Distinct, non-default values everywhere so a swapped field shows.
        let p = SynthParams {
            osc: [
                Osc { wave: Waveform::Triangle, shape: 0.11, octave: -2, semitones: 7, fine_cents: -12.5, level: 0.21 },
                Osc { wave: Waveform::Sine, shape: 0.12, octave: 3, semitones: -11, fine_cents: 33.0, level: 0.22 },
            ],
            cross_fm: 0.31,
            sub_level: 0.32,
            noise_level: 0.33,
            filter: Filter { mode: FilterMode::BandPass, cutoff_hz: 1234.0, resonance: 0.41, key_track: 0.42, env_amount: -0.43 },
            amp_env: Adsr { attack: 0.051, decay: 0.052, sustain: 0.53, release: 0.054 },
            filter_env: Adsr { attack: 0.061, decay: 0.062, sustain: 0.63, release: 0.064 },
            lfo: Lfo { wave: Waveform::Square, rate_hz: 7.1, to_pitch_cents: 72.0, to_cutoff_oct: 0.73, to_amp: 0.74 },
            voice: Voice { polyphony: 3, glide: 0.81, unison: 4, unison_detune_cents: 8.2 },
            output: 1.9,
            preset: "Mapping".into(),
        };
        assert!(p.validate().is_ok());
        let c = synth_params_to_ffi(&p);
        assert_eq!((c.osc1_wave, c.osc1_octave, c.osc1_semitones), (ffi::SE_WAVE_TRIANGLE, -2, 7));
        assert_eq!((c.osc2_wave, c.osc2_octave, c.osc2_semitones), (ffi::SE_WAVE_SINE, 3, -11));
        assert_eq!((c.osc1_shape, c.osc1_fine_cents, c.osc1_level), (0.11, -12.5, 0.21));
        assert_eq!((c.osc2_shape, c.osc2_fine_cents, c.osc2_level), (0.12, 33.0, 0.22));
        assert_eq!((c.cross_fm, c.sub_level, c.noise_level), (0.31, 0.32, 0.33));
        assert_eq!(c.filter_mode, ffi::SE_FILTER_BANDPASS);
        assert_eq!((c.filter_cutoff_hz, c.filter_resonance, c.filter_key_track, c.filter_env_amount), (1234.0, 0.41, 0.42, -0.43));
        assert_eq!((c.amp_attack, c.amp_decay, c.amp_sustain, c.amp_release), (0.051, 0.052, 0.53, 0.054));
        assert_eq!((c.filter_attack, c.filter_decay, c.filter_sustain, c.filter_release), (0.061, 0.062, 0.63, 0.064));
        assert_eq!(c.lfo_wave, ffi::SE_WAVE_SQUARE);
        assert_eq!((c.lfo_rate_hz, c.lfo_to_pitch_cents, c.lfo_to_cutoff_oct, c.lfo_to_amp), (7.1, 72.0, 0.73, 0.74));
        assert_eq!((c.polyphony, c.glide, c.unison, c.unison_detune_cents), (3, 0.81, 4, 8.2));
        assert_eq!(c.output, 1.9);
        assert_eq!(c._pad, [0; 6]);
        for (w, code) in [(Waveform::Saw, 0), (Waveform::Square, 1), (Waveform::Triangle, 2), (Waveform::Sine, 3)] {
            assert_eq!(wave_to_ffi(w), code);
        }
    }

    #[test]
    fn every_factory_preset_is_accepted_by_the_engine() {
        let e = Engine::new(Config::default()).unwrap();
        for p in factory_presets() {
            let snap = SessionSnapshot {
                tracks: vec![dstudio_core::snapshot::TrackSnapshot {
                    track_id: 1,
                    is_return: false,
                    is_master: false,
                    output: None,
                    sends: Vec::new(),
                    gain: 1.0,
                    pan: 0.0,
                    trim: 1.0,
                    width: 1.0,
                    mono: false,
                    mute: false,
                    solo: false,
                    clips: vec![],
                    instrument: true,
                    notes: vec![],
                    controllers: vec![],
                    arm: false,
                    monitor: false,
                    input: None,
                    plugin_input: None,
                    synth: Some(p.clone()),
                    devices: vec![],
                    instrument_plugin: None,
                    automation: vec![],
                }],
                master_gain: 1.0,
                master_automation: vec![],
                device_assets: Default::default(),
                tempo: vec![],
                click_quarters: 1.0,
            };
            e.publish(&snap).unwrap_or_else(|err| panic!("{}: {err}", p.preset));
        }
        // Out-of-range values are rejected by the engine.
        let mut bad = SynthParams::default();
        bad.voice.unison = 9;
        let snap = SessionSnapshot {
            tracks: vec![dstudio_core::snapshot::TrackSnapshot {
                track_id: 1,
                is_return: false,
                is_master: false,
                output: None,
                sends: Vec::new(),
                gain: 1.0,
                pan: 0.0,
                trim: 1.0,
                width: 1.0,
                mono: false,
                mute: false,
                solo: false,
                clips: vec![],
                instrument: true,
                notes: vec![],
                controllers: vec![],
                arm: false,
                monitor: false,
                input: None,
                plugin_input: None,
                synth: Some(bad),
                devices: vec![],
                instrument_plugin: None,
                automation: vec![],
            }],
            master_gain: 1.0,
            master_automation: vec![],
            device_assets: Default::default(),
            tempo: vec![],
            click_quarters: 1.0,
        };
        assert_eq!(e.publish(&snap).unwrap_err().code, ffi::SE_ERR_INVALID_ARG);
    }
}
