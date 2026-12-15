//! Built-in devices: their engine state, the processor registry and the live controls of their panels.

use crate::{Engine, EngineError, check, ffi};
use std::ffi::CStr;

/// The engine state of a built-in device: an `se_builtin_state` header, then
/// the plain values in definition order.
pub fn builtin_state(values: &[f32], sidechain_track: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + 4 * values.len());
    out.extend_from_slice(&ffi::SE_BUILTIN_STATE_MAGIC.to_le_bytes());
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    out.extend_from_slice(&sidechain_track.to_le_bytes());
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// The v2 engine state of a built-in device that plays audio files: the
/// `se_builtin_state_v2` header, the values, then one `se_builtin_sample`
/// per (engine asset, slot, slices), every sample's slices in that order,
/// then the routes of a modulation source.
pub fn builtin_state_v2(
    values: &[f32],
    sidechain_track: u64,
    samples: &[(u64, u32, &[dstudio_core::Slice])],
    routes: &[dstudio_core::modulation::ModRoute],
) -> Vec<u8> {
    // Slices the engine would reject (and with them the whole session):
    // dropped, keeping the rest ascending.
    let valid: Vec<Vec<dstudio_core::Slice>> = samples
        .iter()
        .map(|(_, _, sl)| {
            let mut kept: Vec<dstudio_core::Slice> = Vec::new();
            for s in sl.iter() {
                let ok = [s.start, s.gain, s.pan, s.pitch].iter().all(|f| f.is_finite())
                    && (0.0..1.0).contains(&s.start)
                    && kept.last().is_none_or(|p| s.start > p.start);
                if ok && kept.len() < ffi::SE_BUILTIN_MAX_SLICES {
                    kept.push(*s);
                }
            }
            kept
        })
        .collect();
    let slices: usize = valid.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(32 + 4 * values.len() + 16 * (samples.len() + slices) + 40 * routes.len());
    out.extend_from_slice(&ffi::SE_BUILTIN_STATE_MAGIC2.to_le_bytes());
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    out.extend_from_slice(&sidechain_track.to_le_bytes());
    out.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    out.extend_from_slice(&(slices as u32).to_le_bytes());
    out.extend_from_slice(&(routes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for ((asset, slot, _), sl) in samples.iter().zip(&valid) {
        out.extend_from_slice(&asset.to_le_bytes());
        out.extend_from_slice(&slot.to_le_bytes());
        out.extend_from_slice(&(sl.len() as u32).to_le_bytes());
    }
    for sl in &valid {
        for s in sl {
            for f in [s.start, s.gain, s.pan, s.pitch] {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
    for r in routes {
        out.extend_from_slice(&r.target.0.to_le_bytes());
        out.extend_from_slice(&r.param.to_le_bytes());
        out.extend_from_slice(&[if r.plugin { ffi::SE_MOD_PLUGIN } else { ffi::SE_MOD_BUILTIN }, r.slot, r.absolute as u8, r.p_log as u8]);
        for f in [r.min, r.max, r.p_min, r.p_max, r.p_skew, r.p_step] {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

/// One processor in the engine's built-in registry.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltinProcessor {
    pub id: String,
    pub params: Vec<String>,
    pub readouts: Vec<String>,
    pub defaults: Vec<f32>,
    /// Sample slots the processor plays (0 for effects without files).
    pub sample_slots: u32,
    /// Plays notes (an instrument) rather than processing audio.
    pub instrument: bool,
}

/// Every built-in processor the engine was compiled with.
pub fn builtin_registry() -> Vec<BuiltinProcessor> {
    let strings = |p: *const *const std::ffi::c_char, n: u32| -> Vec<String> {
        // SAFETY: the registry is static data with `n` valid C strings at `p`.
        (0..n as usize).map(|i| unsafe { CStr::from_ptr(*p.add(i)) }.to_string_lossy().into_owned()).collect()
    };
    let mut n = 0usize;
    // SAFETY: returns a pointer to `n` static descriptors.
    let p = unsafe { ffi::se_builtin_registry(&mut n) };
    if p.is_null() {
        return Vec::new();
    }
    // SAFETY: see above.
    unsafe { std::slice::from_raw_parts(p, n) }
        .iter()
        .map(|d| BuiltinProcessor {
            // SAFETY: static C string.
            id: unsafe { CStr::from_ptr(d.id) }.to_string_lossy().into_owned(),
            params: strings(d.param_ids, d.param_count),
            readouts: strings(d.readout_ids, d.readout_count),
            // SAFETY: static array of `param_count` floats.
            defaults: unsafe { std::slice::from_raw_parts(d.param_defaults, d.param_count as usize) }.to_vec(),
            sample_slots: d.sample_slots,
            instrument: d.instrument != 0,
        })
        .collect()
}

impl Engine {
    /// Set one parameter of a live built-in device right away (plain value;
    /// used while dragging, before the edit is committed and republished).
    pub fn builtin_set_param(&self, device_id: u64, index: u32, value: f32) -> Result<(), EngineError> {
        check(unsafe { ffi::se_builtin_set_param(self.raw, device_id, index, value) })
    }

    /// Latest readouts of a live built-in device (registry order), e.g. the
    /// compressor's input, output and gain reduction in dB.
    pub fn builtin_readouts(&self, device_id: u64, out: &mut Vec<f32>) -> Result<(), EngineError> {
        let mut buf = [0f32; 64];
        let mut n = 0usize;
        check(unsafe { ffi::se_builtin_readouts(self.raw, device_id, buf.as_mut_ptr(), buf.len(), &mut n) })?;
        out.clear();
        out.extend_from_slice(&buf[..n.min(buf.len())]);
        Ok(())
    }

    /// Turns In / Out peak metering of a live built-in device on or off (its expanded window's meters).
    pub fn builtin_set_metering(&self, device_id: u64, on: bool) -> Result<(), EngineError> {
        check(unsafe { ffi::se_builtin_set_metering(self.raw, device_id, u8::from(on)) })
    }

    /// In / Out peaks of a live built-in device since the previous call (linear):
    /// input left, input right, output left, output right. All zero while metering is off.
    pub fn builtin_levels(&self, device_id: u64, out: &mut [f32; 4]) -> Result<(), EngineError> {
        check(unsafe { ffi::se_builtin_levels(self.raw, device_id, out.as_mut_ptr()) })
    }

    /// Stereo correlation of a live built-in device's input and output since the previous
    /// call (-1..1; 2 where that side was silent or metering is off).
    pub fn builtin_correlation(&self, device_id: u64, out: &mut [f32; 2]) -> Result<(), EngineError> {
        check(unsafe { ffi::se_builtin_correlation(self.raw, device_id, out.as_mut_ptr()) })
    }

    /// Number of bins in an analyser frame ([`Engine::builtin_spectrum`]).
    pub const SPECTRUM_BINS: usize = 128;

    /// The expanded window's analyser of a live built-in device: 0 off, 1 its
    /// input (Pre), 2 its output (Post).
    pub fn builtin_set_spectrum(&self, device_id: u64, mode: u8) -> Result<(), EngineError> {
        check(unsafe { ffi::se_builtin_set_spectrum(self.raw, device_id, mode) })
    }

    /// Newest analyser frame: [`Engine::SPECTRUM_BINS`] levels in dBFS, log spaced
    /// from 20 Hz to 20 kHz (floor -90). Returns the frame number (0 = none yet,
    /// unchanged = nothing new); `out` is left empty before the first frame.
    pub fn builtin_spectrum(&self, device_id: u64, out: &mut Vec<f32>) -> Result<u64, EngineError> {
        out.resize(Self::SPECTRUM_BINS, 0.0);
        let (mut n, mut seq) = (0usize, 0u64);
        let r = check(unsafe { ffi::se_builtin_spectrum(self.raw, device_id, out.as_mut_ptr(), out.len(), &mut n, &mut seq) });
        out.truncate(if r.is_ok() { n.min(Self::SPECTRUM_BINS) } else { 0 });
        r.map(|()| seq)
    }

    /// Newest analysis frame of a live built-in device (bulk visualiser data,
    /// e.g. the Spectrum's band levels; layout per device). Returns the
    /// frame's publish number: 0 = nothing published yet, unchanged = the
    /// same frame as last time.
    pub fn builtin_analysis(&self, device_id: u64, out: &mut Vec<f32>) -> Result<u64, EngineError> {
        const MAX: usize = 4096;
        out.resize(MAX, 0.0);
        let (mut n, mut seq) = (0usize, 0u64);
        let r = check(unsafe { ffi::se_builtin_analysis(self.raw, device_id, out.as_mut_ptr(), MAX, &mut n, &mut seq) });
        out.truncate(if r.is_ok() { n.min(MAX) } else { 0 });
        r.map(|()| seq)
    }

    /// Play a note on a live built-in instrument right away (pad audition,
    /// previews); velocity 0 releases it.
    pub fn builtin_note(&self, device_id: u64, pitch: u8, velocity: u8) -> Result<(), EngineError> {
        check(unsafe { ffi::se_builtin_note(self.raw, device_id, pitch, velocity) })
    }
}
