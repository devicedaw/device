//! Safe wrapper around the C++ audio engine.
//!
//! The [`Engine`] handle is `Send + Sync`: every C entry point is documented
//! as callable from any non-real-time thread. The real-time audio callback
//! lives entirely inside the C++ library.

mod automation;
mod builtin;
mod devices_io;
pub mod ffi;
mod midi;
pub mod offline;
mod plugins;
mod recording;
mod session;
mod synth_params;

pub use automation::{PluginParamChange, PluginParamInfo, engine_eval_lane, synth_param_index};
pub use builtin::{BuiltinProcessor, builtin_registry, builtin_state, builtin_state_v2};
pub use devices_io::{AudioDeviceInfo, DeviceConfig, DeviceStatus};
pub use midi::{CapturedNote, MidiInputInfo, MidiStats};
pub use plugins::{
    LatencyReport, PDC_MAX_DELAY_FRAMES, PLUGIN_SCANNER_NAME, PluginInfo, ScanReport, plugin_scanner_path, scan_plugins, scan_plugins_in,
    test_plugin_dir,
};
pub use recording::{LiveTake, RecordedTake, RecordingState, RecordingStats};
pub use synth_params::synth_params_to_ffi;

use dstudio_core::{CompPart, CopyKey};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq)]
#[error("{kind}: {message}")]
pub struct EngineError {
    pub code: i32,
    pub kind: &'static str,
    pub message: String,
}

fn kind_name(code: i32) -> &'static str {
    match code {
        ffi::SE_ERR_INVALID_ARG => "invalid argument",
        ffi::SE_ERR_IO => "i/o error",
        ffi::SE_ERR_UNSUPPORTED_FORMAT => "unsupported format",
        ffi::SE_ERR_DEVICE => "audio device error",
        ffi::SE_ERR_NOT_FOUND => "not found",
        ffi::SE_ERR_STATE => "invalid state",
        ffi::SE_ERR_OUT_OF_MEMORY => "out of memory",
        _ => "engine error",
    }
}

fn check(code: i32) -> Result<(), EngineError> {
    if code == ffi::SE_OK {
        return Ok(());
    }
    // SAFETY: se_last_error returns a thread-local NUL-terminated string or NULL.
    let message = unsafe {
        let p = ffi::se_last_error();
        if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
    };
    Err(EngineError { code, kind: kind_name(code), message })
}

fn cpath(p: &Path) -> Result<CString, EngineError> {
    CString::new(p.to_string_lossy().as_bytes()).map_err(|_| EngineError {
        code: ffi::SE_ERR_INVALID_ARG,
        kind: "invalid argument",
        message: "path contains NUL".into(),
    })
}

/// A transient found by [`Engine::detect_onsets`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Onset {
    pub frame: i64,
    /// 0..1 relative to the strongest onset of the asset.
    pub strength: f32,
    /// The audio up to the next onset decays like a hit.
    pub percussive: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub sample_rate: f64,
    pub max_block_size: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { sample_rate: 48_000.0, max_block_size: 2048 }
    }
}

pub type AssetInfo = ffi::se_asset_info;

/// Length of the crossfade at each boundary of a comp, in seconds.
const COMP_FADE_S: f64 = 0.01;

pub type Stats = ffi::se_stats;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TransportState {
    pub position: i64,
    pub playing: bool,
}

/// The browser audition voice, from [`Engine::preview`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PreviewState {
    /// Asset of the sounding voice; `None` when nothing plays.
    pub asset_id: Option<u64>,
    pub position: i64,
    pub frames: i64,
    pub peak_l: f32,
    pub peak_r: f32,
    /// Preview notes held (`preview_note`).
    pub notes: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Meter {
    pub track_id: u64,
    pub peak_l: f32,
    pub peak_r: f32,
}

/// Largest `frames_per_beat` / `frames_per_quarter` the engine accepts.
pub const MAX_FRAMES_PER_BEAT: f64 = ffi::SE_MAX_FRAMES_PER_BEAT;

/// Largest `|frame|` [`Engine::seek`] accepts.
pub const MAX_TIMELINE_FRAME: i64 = ffi::SE_MAX_TIMELINE_FRAME;

/// Metronome settings for [`Engine::set_metronome`]. Beat `k` clicks at
/// timeline frame `round(k * frames_per_beat)`; every `beats_per_bar`-th
/// beat (from beat 0 at frame 0) is a downbeat. `gain` is linear and applied
/// after master gain. Not included in [`Engine::export_wav`] or the meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetronomeConfig {
    pub enabled: bool,
    pub gain: f32,
    pub frames_per_beat: f64,
    pub beats_per_bar: u32,
}

pub struct Engine {
    raw: *mut ffi::se_engine,
    /// Held from a plugin state save until its bytes are copied out: the
    /// engine-owned buffer `se_plugin_saved_state` points into is replaced by
    /// the next save, and `Engine` is `Sync`.
    saved_state: std::sync::Mutex<()>,
    /// Scanned external plugins (`(format, id) -> path`), empty until
    /// [`Engine::set_plugin_catalog`] populates it. External plugins absent
    /// from this map are never passed to C++.
    trusted_plugins: std::sync::Mutex<HashMap<(dstudio_core::PluginFormat, String), Option<String>>>,
    /// Devices omitted from the latest publish because they were absent from
    /// [`Engine::trusted_plugins`].
    catalog_errors: std::sync::Mutex<Vec<(dstudio_core::DeviceId, String)>>,
}

// SAFETY: the C ABI is documented thread-safe for non-RT callers; the handle
// is only destroyed in Drop, which requires exclusive ownership.
unsafe impl Send for Engine {}

unsafe impl Sync for Engine {}

impl Engine {
    pub fn new(cfg: Config) -> Result<Self, EngineError> {
        let c = ffi::se_config {
            abi_version: ffi::SE_ABI_VERSION,
            sample_rate: cfg.sample_rate,
            max_block_size: cfg.max_block_size,
            output_channels: 2,
        };
        // SAFETY: valid pointer to a properly initialised config.
        let raw = unsafe { ffi::se_engine_create(&c) };
        if raw.is_null() {
            check(ffi::SE_ERR_STATE)?;
        }
        Ok(Engine {
            raw,
            saved_state: std::sync::Mutex::new(()),
            trusted_plugins: std::sync::Mutex::new(HashMap::new()),
            catalog_errors: std::sync::Mutex::new(Vec::new()),
        })
    }

    pub fn abi_version() -> u32 {
        unsafe { ffi::se_abi_version() }
    }

    pub fn sample_rate(&self) -> f64 {
        unsafe { ffi::se_engine_sample_rate(self.raw) }
    }

    /// Blocking decode + resample. Call from a worker thread.
    pub fn load_file(&self, path: &Path) -> Result<AssetInfo, EngineError> {
        let p = cpath(path)?;
        let mut info = AssetInfo::default();
        check(unsafe { ffi::se_asset_load_file(self.raw, p.as_ptr(), &mut info) })?;
        Ok(info)
    }

    pub fn release_asset(&self, id: u64) -> Result<(), EngineError> {
        check(unsafe { ffi::se_asset_release(self.raw, id) })
    }

    /// A new asset with `id`'s audio back to front (reversed clips). Copies
    /// the audio: a few ms per minute, off the audio thread.
    pub fn reverse_asset(&self, id: u64) -> Result<AssetInfo, EngineError> {
        let mut info = AssetInfo::default();
        check(unsafe { ffi::se_asset_reverse(self.raw, id, &mut info) })?;
        Ok(info)
    }

    /// A new asset with `id`'s audio and the parts of a comp in place, with a crossfade of
    /// [`COMP_FADE_S`] at each change of take. `ratio` is this engine's rate over the file's, whose
    /// frames the comp counts in. Copies the audio, off the audio thread.
    pub fn comp_asset(&self, id: u64, comp: &[CompPart], ratio: f64) -> Result<AssetInfo, EngineError> {
        let frames = self.asset_info(id)?.frames;
        let mut at = 0;
        let parts: Vec<ffi::se_comp_part> = comp
            .iter()
            .filter_map(|p| {
                // Rounding must not make neighbours overlap or run past the resampled audio.
                let start = ((p.start as f64 * ratio).round() as u64).max(at);
                let end = ((p.end as f64 * ratio).round() as u64).min(frames);
                at = at.max(end);
                (end > start).then_some(ffi::se_comp_part { start, end, shift: (p.shift as f64 * ratio).round() as i64 })
            })
            .collect();
        let fade = (COMP_FADE_S * self.sample_rate()).round() as u32;
        let mut info = AssetInfo::default();
        check(unsafe { ffi::se_asset_comp(self.raw, id, parts.as_ptr(), parts.len(), fade, &mut info) })?;
        Ok(info)
    }

    /// The copy of asset `id` that a clip with `key` plays (`Clip::copy_key`).
    pub fn copy_asset(&self, id: u64, key: &CopyKey, ratio: f64) -> Result<AssetInfo, EngineError> {
        if key.comp.is_empty() {
            return self.reverse_asset(id);
        }
        let comp = self.comp_asset(id, &key.comp, ratio)?;
        if !key.reverse {
            return Ok(comp);
        }
        let reversed = self.reverse_asset(comp.asset_id);
        self.release_asset(comp.asset_id)?;
        reversed
    }

    pub fn asset_info(&self, id: u64) -> Result<AssetInfo, EngineError> {
        let mut info = AssetInfo::default();
        check(unsafe { ffi::se_asset_get_info(self.raw, id, &mut info) })?;
        Ok(info)
    }

    /// Min/max pairs (mono mix) for waveform display.
    pub fn peaks(&self, id: u64, start_frame: u64, frames_per_peak: u32, max_pairs: usize) -> Result<Vec<[f32; 2]>, EngineError> {
        let mut buf = vec![0f32; max_pairs * 2];
        let mut n = 0usize;
        check(unsafe { ffi::se_asset_compute_peaks(self.raw, id, start_frame, frames_per_peak, buf.as_mut_ptr(), max_pairs, &mut n) })?;
        buf.truncate(n * 2);
        Ok(buf.chunks_exact(2).map(|c| [c[0], c[1]]).collect())
    }

    /// Min/max pairs of one channel (0 left, 1 right) for per-channel lanes.
    pub fn channel_peaks(
        &self,
        id: u64,
        channel: u32,
        start_frame: u64,
        frames_per_peak: u32,
        max_pairs: usize,
    ) -> Result<Vec<[f32; 2]>, EngineError> {
        let mut buf = vec![0f32; max_pairs * 2];
        let mut n = 0usize;
        check(unsafe {
            ffi::se_asset_compute_channel_peaks(self.raw, id, channel, start_frame, frames_per_peak, buf.as_mut_ptr(), max_pairs, &mut n)
        })?;
        buf.truncate(n * 2);
        Ok(buf.chunks_exact(2).map(|c| [c[0], c[1]]).collect())
    }

    /// Transients of a loaded asset (engine-rate frames, sorted), for warp
    /// markers and Auto warping. CPU-bound: tens of ms per minute of audio.
    pub fn detect_onsets(&self, id: u64) -> Result<Vec<Onset>, EngineError> {
        let mut n = 0usize;
        check(unsafe { ffi::se_asset_detect_onsets(self.raw, id, std::ptr::null_mut(), 0, &mut n) })?;
        let mut buf = vec![ffi::se_onset::default(); n];
        check(unsafe { ffi::se_asset_detect_onsets(self.raw, id, buf.as_mut_ptr(), buf.len(), &mut n) })?;
        buf.truncate(n);
        Ok(buf.into_iter().map(|o| Onset { frame: o.frame, strength: o.strength, percussive: o.percussive != 0 }).collect())
    }

    /// Background warp renders still queued or running; [`Engine::plugin_idle`]
    /// attaches the finished ones.
    pub fn warp_renders_pending(&self) -> usize {
        let mut n = 0usize;
        // SAFETY: valid handle and out pointer.
        unsafe { ffi::se_warp_renders_pending(self.raw, &mut n) };
        n
    }

    pub fn play(&self) -> Result<(), EngineError> {
        check(unsafe { ffi::se_transport_play(self.raw) })
    }

    pub fn pause(&self) -> Result<(), EngineError> {
        check(unsafe { ffi::se_transport_pause(self.raw) })
    }

    pub fn stop(&self) -> Result<(), EngineError> {
        check(unsafe { ffi::se_transport_stop(self.raw) })
    }

    /// `|frame|` must be at most [`MAX_TIMELINE_FRAME`].
    pub fn seek(&self, frame: i64) -> Result<(), EngineError> {
        check(unsafe { ffi::se_transport_seek(self.raw, frame) })
    }

    pub fn transport(&self) -> TransportState {
        let mut t = ffi::se_transport_info::default();
        unsafe { ffi::se_transport_get(self.raw, &mut t) };
        TransportState { position: t.position, playing: t.playing != 0 }
    }

    pub fn meters(&self, out: &mut Vec<Meter>, capacity: usize) {
        let mut raw = vec![ffi::se_meter::default(); capacity];
        let mut n = 0usize;
        if unsafe { ffi::se_meters_read(self.raw, raw.as_mut_ptr(), capacity, &mut n) } == ffi::SE_OK {
            out.clear();
            out.extend(raw[..n].iter().map(|m| Meter { track_id: m.track_id, peak_l: m.peak_l, peak_r: m.peak_r }));
        }
    }

    /// Non-destructive meter read: per meter (master first, then tracks in
    /// session order) the peak over the last ~50 ms of rendered audio.
    /// Unlike [`Engine::meters`] this resets nothing, so it can be polled at
    /// any rate.
    pub fn peek_meters(&self, out: &mut Vec<Meter>, capacity: usize) {
        let mut raw = vec![ffi::se_meter::default(); capacity];
        let mut n = 0usize;
        if unsafe { ffi::se_meters_peek(self.raw, raw.as_mut_ptr(), capacity, &mut n) } == ffi::SE_OK {
            out.clear();
            out.extend(raw[..n].iter().map(|m| Meter { track_id: m.track_id, peak_l: m.peak_l, peak_r: m.peak_r }));
        }
    }

    /// Loop playback over `[start, end)` frames. Enabling requires
    /// `start < end`; when disabling, `start`/`end` are ignored.
    pub fn set_loop(&self, enabled: bool, start: i64, end: i64) -> Result<(), EngineError> {
        check(unsafe { ffi::se_transport_set_loop(self.raw, enabled as u8, start, end) })
    }

    /// Song tempo for tempo-synced devices and plugins, in frames per quarter
    /// note (`60 * rate / bpm`), independent of the metronome's click grid
    /// (one time-signature denominator note). 120 BPM until set. Must be
    /// finite and in `1..=MAX_FRAMES_PER_BEAT`.
    pub fn set_tempo(&self, frames_per_quarter: f64) -> Result<(), EngineError> {
        // SAFETY: valid handle.
        check(unsafe { ffi::se_transport_set_tempo(self.raw, frames_per_quarter) })
    }

    /// The click grid only; the tempo devices see is [`Engine::set_tempo`].
    pub fn set_metronome(&self, cfg: MetronomeConfig) -> Result<(), EngineError> {
        let d = ffi::se_metronome_desc {
            enabled: cfg.enabled as u8,
            _pad: [0; 3],
            gain: cfg.gain,
            frames_per_beat: cfg.frames_per_beat,
            beats_per_bar: cfg.beats_per_bar,
            _pad2: 0,
        };
        // SAFETY: valid pointer for the duration of the call; the engine copies.
        check(unsafe { ffi::se_metronome_set(self.raw, &d) })
    }

    pub fn stats(&self) -> Stats {
        let mut s = Stats::default();
        unsafe { ffi::se_stats_get(self.raw, &mut s) };
        s
    }

    pub fn reset_stats(&self) {
        unsafe { ffi::se_stats_reset(self.raw) }
    }

    /// Render interleaved stereo offline (device must be stopped).
    pub fn render_offline(&self, out: &mut [f32]) -> Result<(), EngineError> {
        let frames = (out.len() / 2) as u32;
        check(unsafe { ffi::se_render_offline(self.raw, out.as_mut_ptr(), frames) })
    }

    /// Turns the chain output meter of a live device (any format) on or off.
    pub fn device_set_output_metering(&self, device_id: u64, on: bool) -> Result<(), EngineError> {
        check(unsafe { ffi::se_device_set_output_metering(self.raw, device_id, u8::from(on)) })
    }

    /// Output peaks (linear, left / right) of `ids` since the previous call, into `out`
    /// (resized to `ids.len()`). Zero for unknown devices and while metering is off.
    pub fn device_output_peaks(&self, ids: &[u64], out: &mut Vec<[f32; 2]>) {
        out.clear();
        out.resize(ids.len(), [0.0; 2]);
        if ids.is_empty() {
            return;
        }
        // SAFETY: `out` holds 2 * ids.len() contiguous floats.
        let rc = unsafe { ffi::se_device_output_peaks(self.raw, ids.as_ptr(), ids.len(), out.as_mut_ptr().cast::<f32>()) };
        if rc != 0 {
            out.iter_mut().for_each(|p| *p = [0.0; 2]);
        }
    }

    pub fn export_wav(&self, path: &Path, start: i64, end: i64) -> Result<(), EngineError> {
        let p = cpath(path)?;
        check(unsafe { ffi::se_export_wav(self.raw, p.as_ptr(), start, end) })
    }

    /// Audition an asset from `start_frame` (0 = its start), independent of the transport. It
    /// mixes into master after the track sum (so the master meters show it),
    /// never reaches exports, replaces any running preview with a short
    /// crossfade and stops at the asset's end. `gain` 0..2, `rate`
    /// 0.25..4 (1 = original speed and pitch); `solo` silences the
    /// arrangement while the preview sounds.
    pub fn preview_play(&self, asset_id: u64, start_frame: i64, gain: f32, rate: f32, solo: bool) -> Result<(), EngineError> {
        check(unsafe { ffi::se_preview_play(self.raw, asset_id, start_frame, gain, rate, solo as u8) })
    }

    /// Fade the preview out.
    pub fn preview_stop(&self) -> Result<(), EngineError> {
        check(unsafe { ffi::se_preview_stop(self.raw) })
    }

    pub fn preview_set(&self, gain: f32, rate: f32, solo: bool) -> Result<(), EngineError> {
        check(unsafe { ffi::se_preview_set(self.raw, gain, rate, solo as u8) })
    }

    /// Current preview voice; the peaks reset on each call.
    pub fn preview(&self) -> PreviewState {
        let mut p = ffi::se_preview_info::default();
        unsafe { ffi::se_preview_get(self.raw, &mut p) };
        PreviewState {
            asset_id: (p.playing != 0).then_some(p.asset_id),
            position: p.position,
            frames: p.frames,
            peak_l: p.peak_l,
            peak_r: p.peak_r,
            notes: p.notes,
        }
    }

    /// Preview a note through a track's instrument device (velocity 0 = off);
    /// `preview_stop` releases every held one.
    pub fn preview_note(&self, device_id: u64, pitch: u8, velocity: u8) -> Result<(), EngineError> {
        check(unsafe { ffi::se_preview_note(self.raw, device_id, pitch, velocity) })
    }
}

fn c_chars_to_string(chars: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = chars.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn nul_error() -> EngineError {
    EngineError { code: ffi::SE_ERR_INVALID_ARG, kind: "invalid argument", message: "string contains NUL".into() }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: we own the handle exclusively here.
        unsafe { ffi::se_engine_destroy(self.raw) }
    }
}
