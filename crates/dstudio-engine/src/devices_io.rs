//! Audio devices: enumeration, configuration and status (docs/adr/0002-recording.md,
//! engine/README.md "Input, monitoring and recording").

use crate::{Engine, EngineError, c_chars_to_string, check, ffi, nul_error};
use std::ffi::CString;

/// An audio device as reported by the platform backend.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioDeviceInfo {
    /// Stable identifier (Core Audio device UID on macOS).
    pub id: String,
    pub name: String,
    pub input_channels: u32,
    pub output_channels: u32,
    pub sample_rates: Vec<f64>,
    pub is_default_input: bool,
    pub is_default_output: bool,
}

/// Requested device setup (Settings › Audio). `None`/0 = system default,
/// except `input`:
///
/// `input`: `None` = **no input** (output only; nothing ever opens the
/// microphone), `Some(id)` = that input device, `Some(DEFAULT_INPUT)` (`""`)
/// = the system default input. An input is opened only when one is named
/// here, so a fresh engine or an output-only change never triggers the macOS
/// microphone prompt. `sample_rate` is the device's nominal rate: with an
/// input it must be 0 or the engine rate (the input path does not resample);
/// output-only, 0 leaves the device alone and another rate is converted by
/// the output unit. The engine rate itself never changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceConfig {
    pub output: Option<String>,
    pub input: Option<String>,
    pub sample_rate: f64,
    pub buffer_size: u32,
}

impl DeviceConfig {
    /// `input: Some(DEFAULT_INPUT.into())` selects the system default input.
    pub const DEFAULT_INPUT: &'static str = "";
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceStatus {
    pub running: bool,
    pub output_name: String,
    pub input_name: Option<String>,
    pub sample_rate: f64,
    pub buffer_size: u32,
    pub input_channels: u32,
    pub output_channels: u32,
    /// Input-side latency in engine frames (device, safety offset, stream
    /// and one buffer). Recorded takes are compensated by
    /// `input_latency_frames + output_latency_frames`.
    pub input_latency_frames: u32,
    pub output_latency_frames: u32,
}

impl Engine {
    pub fn start_device(&self) -> Result<(), EngineError> {
        check(unsafe { ffi::se_device_start(self.raw) })
    }

    pub fn stop_device(&self) -> Result<(), EngineError> {
        check(unsafe { ffi::se_device_stop(self.raw) })
    }

    pub fn device_running(&self) -> bool {
        unsafe { ffi::se_device_is_running(self.raw) != 0 }
    }

    /// Enumerate audio devices (reads properties only; never opens a device).
    pub fn list_devices(&self) -> Result<Vec<AudioDeviceInfo>, EngineError> {
        let mut total = 0usize;
        check(unsafe { ffi::se_device_list(std::ptr::null_mut(), 0, &mut total) })?;
        loop {
            let mut raw = vec![ffi::se_device_info::default(); total];
            let mut n = 0usize;
            check(unsafe { ffi::se_device_list(raw.as_mut_ptr(), raw.len(), &mut n) })?;
            if n > raw.len() {
                total = n; // a device appeared in between: retry
                continue;
            }
            return Ok(raw[..n]
                .iter()
                .map(|d| AudioDeviceInfo {
                    id: c_chars_to_string(&d.uid),
                    name: c_chars_to_string(&d.name),
                    input_channels: d.input_channels,
                    output_channels: d.output_channels,
                    sample_rates: d.sample_rates[..(d.sample_rate_count as usize).min(ffi::SE_DEVICE_MAX_RATES)].to_vec(),
                    is_default_input: d.is_default_input != 0,
                    is_default_output: d.is_default_output != 0,
                })
                .collect());
        }
    }

    /// Apply a device configuration. Everything is validated first without
    /// opening anything (unknown id → `SE_ERR_NOT_FOUND`, unsupported
    /// rate/buffer/combination → `SE_ERR_INVALID_ARG`). If the device is
    /// stopped the setup is used by the next [`Engine::start_device`]; if it
    /// runs it is restarted. If the output opens but the input cannot (e.g.
    /// microphone permission denied), output keeps running, `device_status()
    /// .input_name` is `None`, [`Engine::input_error`] says why, and a
    /// running restart returns `SE_ERR_DEVICE` with that message.
    pub fn configure_device(&self, cfg: &DeviceConfig) -> Result<(), EngineError> {
        let out = cfg.output.as_deref().map(CString::new).transpose().map_err(|_| nul_error())?;
        let input_enabled = cfg.input.is_some();
        let inp = cfg.input.as_deref().filter(|s| !s.is_empty()).map(CString::new).transpose().map_err(|_| nul_error())?;
        let c = ffi::se_device_config {
            output_uid: out.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            input_uid: inp.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            sample_rate: cfg.sample_rate,
            buffer_size: cfg.buffer_size,
            input_enabled: input_enabled as u8,
            _pad: [0; 3],
        };
        // SAFETY: the strings outlive the call; the engine copies them.
        check(unsafe { ffi::se_device_configure(self.raw, &c) })
    }

    /// Current device status.
    pub fn device_status(&self) -> DeviceStatus {
        let mut st = ffi::se_device_status::default();
        if unsafe { ffi::se_device_status_get(self.raw, &mut st) } != ffi::SE_OK {
            return DeviceStatus { running: self.device_running(), sample_rate: self.sample_rate(), ..Default::default() };
        }
        DeviceStatus {
            running: st.running != 0,
            output_name: c_chars_to_string(&st.output_name),
            input_name: (st.input_open != 0).then(|| c_chars_to_string(&st.input_name)),
            sample_rate: st.sample_rate,
            buffer_size: st.buffer_size,
            input_channels: st.input_channels,
            output_channels: st.output_channels,
            input_latency_frames: st.input_latency_frames,
            output_latency_frames: st.output_latency_frames,
        }
    }

    /// Why the configured input is not open (permission denied, device
    /// gone, ...), if it is not.
    pub fn input_error(&self) -> Option<String> {
        let mut st = ffi::se_device_status::default();
        unsafe { ffi::se_device_status_get(self.raw, &mut st) };
        Some(c_chars_to_string(&st.input_error)).filter(|s| !s.is_empty())
    }

    /// Silence all device input (Settings › "Mute audio input"): monitoring,
    /// input meters and recordings get zeros (recordings keep their timing).
    pub fn set_input_muted(&self, muted: bool) {
        unsafe { ffi::se_input_set_muted(self.raw, muted as u8) };
    }
}
