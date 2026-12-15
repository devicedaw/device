//! Audio recording and voice capture (docs/adr/0002-recording.md, engine/README.md
//! "Input, monitoring and recording").

use crate::{Engine, EngineError, c_chars_to_string, check, cpath, ffi};
use std::path::{Path, PathBuf};

/// A finished recording on one track.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedTake {
    pub track_id: u64,
    /// 32-bit float WAV at the engine sample rate.
    pub path: PathBuf,
    /// Timeline frame of the first sample (latency compensated).
    pub start_frame: i64,
    pub frames: u64,
    pub channels: u32,
    pub sample_rate: f64,
}

/// A take still being recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveTake {
    pub track_id: u64,
    pub start_frame: i64,
    pub frames: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordingState {
    pub active: bool,
    pub takes: Vec<LiveTake>,
}

/// Recording health counters ([`Engine::recording_stats`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordingStats {
    /// Audio blocks dropped because a track's ring was full (writer too slow).
    pub overruns: u64,
    pub dropped_frames: u64,
    /// Takes that could not be written completely (left out of the result).
    pub write_errors: u64,
    pub takes: u64,
}

impl Engine {
    /// Voice input (spec 024): capture input `channel` (with `stereo`, the average of
    /// `channel` and the next one) for speech recognition; `None` stops. Starting empties
    /// the capture.
    /// Returns false only if the first turn-on could not allocate the ring (the tap stays off).
    pub fn set_voice_capture(&self, source: Option<(u16, bool)>) -> bool {
        let (ch, stereo) = source.map_or((-1, false), |(c, s)| (c as i32, s));
        unsafe { ffi::se_voice_capture_set(self.raw, ch, stereo as u8) == ffi::SE_OK }
    }

    /// Appends the voice samples captured since the last read (mono, engine rate) to `out`
    /// and returns the loudest absolute sample among them.
    pub fn read_voice_capture(&self, out: &mut Vec<f32>) -> f32 {
        let mut buf = [0.0f32; 4096];
        let mut peak = 0.0f32;
        loop {
            let (mut n, mut p) = (0usize, 0.0f32);
            if unsafe { ffi::se_voice_capture_read(self.raw, buf.as_mut_ptr(), buf.len(), &mut n, &mut p) } != ffi::SE_OK {
                break;
            }
            peak = peak.max(p);
            out.extend_from_slice(&buf[..n]);
            if n < buf.len() {
                break;
            }
        }
        peak
    }

    /// Manual recording offset (Settings › Audio › Recording offset, spec 020), in engine
    /// frames: positive places takes earlier, negative later, on top of the reported device
    /// latency and delay compensation. Applies to audio takes only (not MIDI capture).
    /// `SE_ERR_INVALID_ARG` beyond one second either way.
    pub fn set_recording_offset(&self, frames: i32) -> Result<(), EngineError> {
        // SAFETY: valid handle.
        check(unsafe { ffi::se_record_set_offset(self.raw, frames) })
    }

    /// The offset set with [`Engine::set_recording_offset`] (0 by default).
    pub fn recording_offset(&self) -> i32 {
        let mut f = 0i32;
        // SAFETY: valid handle and out pointer.
        unsafe { ffi::se_record_get_offset(self.raw, &mut f) };
        f
    }

    /// Start capturing every armed track that has an input (as published),
    /// from the current transport position at the next audio block; starts
    /// the transport if stopped. Takes are written to `dir` (created if
    /// missing) by a non-real-time writer thread. Errors with
    /// `SE_ERR_STATE` when already recording, when no armed track has an
    /// input, or when the device runs without an open input.
    pub fn start_recording(&self, dir: &Path) -> Result<(), EngineError> {
        let p = cpath(dir)?;
        check(unsafe { ffi::se_record_start(self.raw, p.as_ptr()) })
    }

    /// Stop capturing (the transport keeps its state) and return the
    /// finalized takes. A seek/stop during recording ends a take and starts
    /// a new one at the new position; looping records linearly (one take).
    pub fn stop_recording(&self) -> Result<Vec<RecordedTake>, EngineError> {
        let mut n = 0usize;
        check(unsafe { ffi::se_record_stop(self.raw, &mut n) })?;
        let mut takes = Vec::with_capacity(n);
        for i in 0..n {
            let mut t = ffi::se_recorded_take::default();
            check(unsafe { ffi::se_record_get_take(self.raw, i, &mut t) })?;
            takes.push(RecordedTake {
                track_id: t.track_id,
                path: PathBuf::from(c_chars_to_string(&t.path)),
                start_frame: t.start_frame,
                frames: t.frames,
                channels: t.channels,
                sample_rate: t.sample_rate,
            });
        }
        Ok(takes)
    }

    /// Live recording state for drawing growing clips (cheap; any thread).
    pub fn recording_state(&self) -> RecordingState {
        let mut active = 0u8;
        let mut n = 0usize;
        if unsafe { ffi::se_record_state(self.raw, &mut active, std::ptr::null_mut(), 0, &mut n) } != ffi::SE_OK {
            return RecordingState::default();
        }
        let mut raw = vec![ffi::se_live_take::default(); n + 8]; // slack for takes started in between
        let mut m = 0usize;
        unsafe { ffi::se_record_state(self.raw, &mut active, raw.as_mut_ptr(), raw.len(), &mut m) };
        raw.truncate(m.min(raw.len()));
        RecordingState {
            active: active != 0,
            takes: raw.iter().map(|t| LiveTake { track_id: t.track_id, start_frame: t.start_frame, frames: t.frames }).collect(),
        }
    }

    /// Min/max peaks of a take in progress (mono mix), for the live
    /// waveform: the newest take of `track_id`, from its first frame, at
    /// 64-frame resolution (`frames_per_peak` is rounded to multiples of 64).
    pub fn recording_peaks(&self, track_id: u64, frames_per_peak: u32, max_pairs: usize) -> Vec<[f32; 2]> {
        let mut buf = vec![0f32; max_pairs * 2];
        let mut n = 0usize;
        if unsafe { ffi::se_record_peaks(self.raw, track_id, frames_per_peak.max(1), buf.as_mut_ptr(), max_pairs, &mut n) } != ffi::SE_OK {
            return Vec::new();
        }
        buf.truncate(n * 2);
        buf.chunks_exact(2).map(|c| [c[0], c[1]]).collect()
    }

    /// Overrun / error counters of the current recording (or of the last one
    /// after [`Engine::stop_recording`]).
    pub fn recording_stats(&self) -> RecordingStats {
        let mut s = ffi::se_record_stats::default();
        unsafe { ffi::se_record_stats_get(self.raw, &mut s) };
        RecordingStats { overruns: s.overruns, dropped_frames: s.dropped_frames, write_errors: s.write_errors, takes: s.takes }
    }

    /// Offline render with injected device input (tests): `input` is
    /// interleaved with `input_channels` channels and the same frame count as `out`/2.
    pub fn render_offline_with_input(&self, input: &[f32], input_channels: u32, out: &mut [f32]) -> Result<(), EngineError> {
        let frames = out.len() / 2;
        if input_channels == 0 || input.len() != frames * input_channels as usize {
            return Err(EngineError {
                code: ffi::SE_ERR_INVALID_ARG,
                kind: "invalid argument",
                message: "input length must be frames * input_channels".into(),
            });
        }
        check(unsafe { ffi::se_render_offline_with_input(self.raw, input.as_ptr(), input_channels, out.as_mut_ptr(), frames as u32) })
    }
}
