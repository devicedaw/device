//! Contract for automation (docs/adr/0005-automation.md). Lanes travel in the
//! session snapshot (`TrackSnapshot::automation`, `SessionSnapshot::master_automation`).
//! Lanes are evaluated by the engine exactly like `AutomationLane::value_at`.

use crate::{Engine, EngineError, c_chars_to_string, check, ffi};
use dstudio_core::automation::{AutomationTarget, SynthParam};
use dstudio_core::snapshot::LaneSnapshot;

pub(crate) fn lane_points(l: &LaneSnapshot) -> Vec<ffi::se_auto_point> {
    l.points.iter().map(|&(frame, value, curve)| ffi::se_auto_point { frame, value, curve }).collect()
}

/// C descriptor of a lane; `points` must outlive its use.
pub(crate) fn lane_desc(l: &LaneSnapshot, points: &[ffi::se_auto_point]) -> ffi::se_auto_lane_desc {
    let (target, synth_param, device_id, param_id) = match &l.target {
        AutomationTarget::Volume => (ffi::SE_AUTO_VOLUME, 0, 0, 0),
        AutomationTarget::Pan => (ffi::SE_AUTO_PAN, 0, 0, 0),
        AutomationTarget::Synth { param } => (ffi::SE_AUTO_SYNTH, synth_param_index(*param), 0, 0),
        AutomationTarget::Plugin { device, param, .. } => (ffi::SE_AUTO_PLUGIN, 0, device.0, *param),
        AutomationTarget::Builtin { device, device_type, param } => {
            let index = dstudio_core::builtin::find(device_type).and_then(|d| d.index_of(param)).map_or(u32::MAX, |i| i as u32);
            (ffi::SE_AUTO_BUILTIN, 0, device.0, index)
        }
        AutomationTarget::Mute => (ffi::SE_AUTO_MUTE, 0, 0, 0),
        AutomationTarget::DeviceOn { device, .. } => (ffi::SE_AUTO_DEVICE_ON, 0, device.0, 0),
        AutomationTarget::Trim => (ffi::SE_AUTO_TRIM, 0, 0, 0),
        AutomationTarget::Width => (ffi::SE_AUTO_WIDTH, 0, 0, 0),
        AutomationTarget::Mono => (ffi::SE_AUTO_MONO, 0, 0, 0),
        // Never in a snapshot (SetAutomationLane refuses it); an unknown target fails the publish.
        AutomationTarget::Tempo => (u8::MAX, 0, 0, 0),
    };
    ffi::se_auto_lane_desc {
        target,
        logarithmic: l.target.logarithmic() as u8,
        synth_param,
        param_id,
        device_id,
        points: points.as_ptr(),
        point_count: points.len() as u32,
        flags: if l.target.stepped() { ffi::SE_AUTO_FLAG_STEPPED } else { 0 },
    }
}

/// `SE_SYNTH_P_*` index: the position in [`SynthParam::ALL`].
pub fn synth_param_index(p: SynthParam) -> u16 {
    SynthParam::ALL.iter().position(|&q| q == p).expect("SynthParam::ALL lists every parameter") as u16
}

/// Evaluates a lane with the engine's own code (`se_automation_eval`) at
/// the given timeline frames, for tests of the evaluation contract. Errors
/// like a publish would (unsorted points, bad curve, out-of-range synth value, no points).
pub fn engine_eval_lane(lane: &LaneSnapshot, frames: &[i64]) -> Result<Vec<f32>, EngineError> {
    let pts = lane_points(lane);
    let d = lane_desc(lane, &pts);
    let mut out = vec![0f32; frames.len()];
    // SAFETY: the descriptor's points, `frames` and `out` are valid for the call.
    check(unsafe { ffi::se_automation_eval(&d, frames.as_ptr(), frames.len(), out.as_mut_ptr()) })?;
    Ok(out)
}

/// A plugin parameter that can be automated.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginParamInfo {
    /// Format parameter id (VST3 ParamID, CLAP clap_id, AU AudioUnitParameterID).
    pub id: u32,
    pub name: String,
    /// Group/module name for menus (may be empty).
    pub group: String,
    /// Default as a normalized 0..1 value.
    pub default_normalized: f32,
    /// Number of discrete steps (0 = continuous).
    pub steps: u32,
    pub automatable: bool,
}

/// A parameter change made inside a plugin's own editor (for "write"
/// automation), normalized 0..1, with gesture boundaries where the format
/// reports them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PluginParamChange {
    pub device: dstudio_core::DeviceId,
    pub param: u32,
    pub normalized: f32,
    /// Engine transport frame when the change was observed.
    pub frame: i64,
    pub gesture_begin: bool,
    pub gesture_end: bool,
}

impl Engine {
    /// Parameters of a live plugin instance (empty if not loaded), in the
    /// plugin's order, hidden ones left out. MAIN THREAD (the publishing
    /// thread; VST3/CLAP parameter queries are main-thread APIs).
    pub fn plugin_params(&self, device: dstudio_core::DeviceId) -> Vec<PluginParamInfo> {
        loop {
            let mut total = 0usize;
            // SAFETY: capacity 0 only queries the count.
            if unsafe { ffi::se_plugin_params(self.raw, device.0, std::ptr::null_mut(), 0, &mut total) } != ffi::SE_OK {
                return Vec::new();
            }
            let mut raw = vec![ffi::se_plugin_param_info::default(); total];
            let mut n = 0usize;
            // SAFETY: `raw` has `total` elements.
            if unsafe { ffi::se_plugin_params(self.raw, device.0, raw.as_mut_ptr(), raw.len(), &mut n) } != ffi::SE_OK {
                return Vec::new();
            }
            if n > raw.len() {
                continue; // changed in between
            }
            return raw[..n]
                .iter()
                .map(|p| PluginParamInfo {
                    id: p.id,
                    name: c_chars_to_string(&p.name),
                    group: c_chars_to_string(&p.group),
                    default_normalized: p.default_normalized,
                    steps: p.steps,
                    automatable: p.automatable != 0,
                })
                .collect();
        }
    }

    /// Names of the extra outputs of a live instrument plugin (spec 032): entry `i` is output
    /// `i + 1`. Empty for a plugin with one output, an insert, a built-in device or a device that
    /// is not loaded. MAIN THREAD.
    pub fn plugin_outputs(&self, device: dstudio_core::DeviceId) -> Vec<String> {
        loop {
            let mut total = 0usize;
            // SAFETY: capacity 0 only queries the count.
            if unsafe { ffi::se_plugin_outputs(self.raw, device.0, std::ptr::null_mut(), 0, &mut total) } != ffi::SE_OK {
                return Vec::new();
            }
            let mut raw = vec![ffi::se_plugin_output_info::default(); total];
            let mut n = 0usize;
            // SAFETY: `raw` has `total` elements.
            if unsafe { ffi::se_plugin_outputs(self.raw, device.0, raw.as_mut_ptr(), raw.len(), &mut n) } != ffi::SE_OK {
                return Vec::new();
            }
            if n > raw.len() {
                continue; // changed in between
            }
            return raw[..n].iter().map(|o| c_chars_to_string(&o.name)).collect();
        }
    }

    /// Current normalized value of a plugin parameter. MAIN THREAD.
    pub fn plugin_param_value(&self, device: dstudio_core::DeviceId, param: u32) -> Option<f32> {
        let mut v = 0f32;
        // SAFETY: valid handle and out pointer.
        (unsafe { ffi::se_plugin_param_value(self.raw, device.0, param, &mut v) } == ffi::SE_OK).then_some(v)
    }

    /// Display text for a normalized value ("-6.0 dB", "1.2 kHz"). MAIN THREAD.
    pub fn plugin_param_text(&self, device: dstudio_core::DeviceId, param: u32, normalized: f32) -> Option<String> {
        let mut buf = [0 as std::ffi::c_char; 256];
        // SAFETY: `buf` is valid for its length; the engine NUL-terminates.
        (unsafe { ffi::se_plugin_param_text(self.raw, device.0, param, normalized, buf.as_mut_ptr(), buf.len()) } == ffi::SE_OK)
            .then(|| c_chars_to_string(&buf))
    }

    /// Drain parameter changes made in plugin editors since the last call
    /// (main thread; call from the UI poll). A gesture arrives as a record
    /// with `gesture_begin` (value at that moment), value changes, and a
    /// record with `gesture_end`; formats without gestures send values only.
    /// `frame` is the transport position when the change was observed.
    pub fn take_plugin_param_changes(&self) -> Vec<PluginParamChange> {
        let mut out = Vec::new();
        let mut buf = [ffi::se_plugin_param_change::default(); 256];
        loop {
            let mut n = 0usize;
            // SAFETY: `buf` is valid for its length.
            if unsafe { ffi::se_plugin_take_param_changes(self.raw, buf.as_mut_ptr(), buf.len(), &mut n) } != ffi::SE_OK {
                return out;
            }
            out.extend(buf[..n].iter().map(|c| PluginParamChange {
                device: dstudio_core::DeviceId(c.device_id),
                param: c.param_id,
                normalized: c.normalized,
                frame: c.frame,
                gesture_begin: c.gesture_begin != 0,
                gesture_end: c.gesture_end != 0,
            }));
            if n < buf.len() {
                return out;
            }
        }
    }
}
