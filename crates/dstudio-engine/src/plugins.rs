//! Plugin hosting (docs/adr/0003-plugins.md, engine/README.md "Plugins"): scanning, live
//! instances, editors and delay compensation.

use crate::session::{resolve_catalog_path, store_of};
use crate::{Engine, EngineError, c_chars_to_string, check, ffi, kind_name};
use std::path::{Path, PathBuf};

/// One scanned plugin.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginInfo {
    pub plugin: dstudio_core::PluginRef,
    pub has_editor: bool,
    pub audio_inputs: u32,
    pub audio_outputs: u32,
}

/// Result of a scan. `failed` lists plugins that crashed, timed out or
/// failed validation in the out-of-process scanner (they are blocklisted
/// until a forced rescan), as `(AU id or bundle path, reason)`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanReport {
    pub plugins: Vec<PluginInfo>,
    pub failed: Vec<(String, String)>,
    pub from_cache: bool,
}

#[derive(serde::Deserialize)]
struct RawPlugin {
    format: dstudio_core::PluginFormat,
    id: String,
    path: String,
    name: String,
    vendor: String,
    version: String,
    kind: dstudio_core::PluginKind,
    has_editor: bool,
    audio_inputs: u32,
    audio_outputs: u32,
}

#[derive(serde::Deserialize)]
struct RawFailed {
    target: String,
    reason: String,
}

#[derive(serde::Deserialize)]
struct RawReport {
    plugins: Vec<RawPlugin>,
    failed: Vec<RawFailed>,
    from_cache: bool,
}

/// File name of the out-of-process scanner executable.
pub const PLUGIN_SCANNER_NAME: &str = if cfg!(windows) { "dstudio_plugin_scanner.exe" } else { "dstudio_plugin_scanner" };

/// Path of the out-of-process scanner: `$DSTUDIO_PLUGIN_SCANNER` if set, else
/// the scanner next to the running executable (where the release packages
/// put it: the install folder, or `Contents/MacOS` in the app bundle), else
/// the executable built next to the engine library by build.rs (a build run
/// from its target directory).
pub fn plugin_scanner_path() -> PathBuf {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    resolve_plugin_scanner(
        std::env::var_os("DSTUDIO_PLUGIN_SCANNER").map(PathBuf::from),
        exe_dir.as_deref(),
        Path::new(env!("DSTUDIO_PLUGIN_SCANNER_BUILT")),
    )
}

fn resolve_plugin_scanner(env: Option<PathBuf>, exe_dir: Option<&Path>, built: &Path) -> PathBuf {
    if let Some(p) = env.filter(|p| !p.as_os_str().is_empty()) {
        return p;
    }
    if let Some(sibling) = exe_dir.map(|d| d.join(PLUGIN_SCANNER_NAME)).filter(|p| p.is_file()) {
        return sibling;
    }
    built.to_path_buf()
}

/// Directory holding the test plugin bundles built with the engine
/// (DStudioTestGain.clap/.vst3, DStudioTestSine.clap, DStudioTestCrash.clap).
/// For tests and diagnostics.
pub fn test_plugin_dir() -> PathBuf {
    PathBuf::from(env!("DSTUDIO_TEST_PLUGIN_DIR"))
}

/// Scan AU/VST3/CLAP plugins in the standard locations (plus `$CLAP_PATH`
/// on Windows and Linux, and `$DSTUDIO_PLUGIN_PATH`) using the out-of-process
/// scanner, caching results in `cache_path` (JSON). With `rescan == false`
/// unchanged bundles (and blocklisted ones) come from the cache. Blocking:
/// call from a worker thread. `progress` receives a short status per plugin.
pub fn scan_plugins(cache_path: &Path, rescan: bool, progress: &mut dyn FnMut(&str)) -> Result<ScanReport, EngineError> {
    scan_plugins_in(cache_path, rescan, &[], progress)
}

/// [`scan_plugins`] that also searches `extra_dirs` (the user's custom plugin
/// folders, every format), ahead of `$DSTUDIO_PLUGIN_PATH`. A folder that does
/// not exist is skipped.
pub fn scan_plugins_in(
    cache_path: &Path,
    rescan: bool,
    extra_dirs: &[PathBuf],
    progress: &mut dyn FnMut(&str),
) -> Result<ScanReport, EngineError> {
    use std::io::{BufRead, Read};
    let exe = plugin_scanner_path();
    if !exe.is_file() {
        return Err(EngineError {
            code: ffi::SE_ERR_NOT_FOUND,
            kind: "not found",
            message: format!("plugin scanner not found at {} (set DSTUDIO_PLUGIN_SCANNER)", exe.display()),
        });
    }
    let io_err = |e: std::io::Error| EngineError { code: ffi::SE_ERR_IO, kind: "i/o error", message: format!("plugin scanner: {e}") };
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg("--scan").arg("--cache").arg(cache_path);
    if rescan {
        cmd.arg("--rescan");
    }
    // The scanner reads its extra folders from $DSTUDIO_PLUGIN_PATH: the custom ones go first. A
    // folder whose path holds the list separator cannot be passed (the app refuses to add one).
    let extra: Vec<&PathBuf> = extra_dirs.iter().filter(|d| std::env::join_paths([d]).is_ok()).collect();
    if !extra.is_empty() {
        let inherited = std::env::var_os("DSTUDIO_PLUGIN_PATH");
        let all = extra.into_iter().cloned().chain(inherited.iter().flat_map(std::env::split_paths));
        if let Ok(joined) = std::env::join_paths(all) {
            cmd.env("DSTUDIO_PLUGIN_PATH", joined);
        }
    }
    #[cfg(windows)]
    {
        // The scanner is a console program: no console window from a GUI app.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(io_err)?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        stdout.read_to_string(&mut s).map(|_| s)
    });
    let mut errors = String::new();
    for line in std::io::BufReader::new(child.stderr.take().expect("piped stderr")).lines() {
        let line = line.map_err(io_err)?;
        match line.strip_prefix("progress: ") {
            Some(p) => progress(p),
            None => {
                errors.push_str(&line);
                errors.push('\n');
            }
        }
    }
    let status = child.wait().map_err(io_err)?;
    let out = reader.join().map_err(|_| io_err(std::io::Error::other("reader thread panicked")))?.map_err(io_err)?;
    if !status.success() {
        return Err(EngineError {
            code: ffi::SE_ERR_IO,
            kind: "i/o error",
            message: format!("plugin scanner failed ({status}): {}", errors.trim()),
        });
    }
    let raw: RawReport = serde_json::from_str(&out).map_err(|e| EngineError {
        code: ffi::SE_ERR_IO,
        kind: "i/o error",
        message: format!("plugin scanner output: {e}"),
    })?;
    Ok(ScanReport {
        plugins: raw
            .plugins
            .into_iter()
            .map(|p| PluginInfo {
                plugin: dstudio_core::PluginRef {
                    format: p.format,
                    id: p.id,
                    path: (!p.path.is_empty()).then_some(p.path),
                    name: p.name,
                    vendor: p.vendor,
                    version: p.version,
                    kind: p.kind,
                },
                has_editor: p.has_editor,
                audio_inputs: p.audio_inputs,
                audio_outputs: p.audio_outputs,
            })
            .collect(),
        failed: raw.failed.into_iter().map(|f| (f.target, f.reason)).collect(),
        from_cache: raw.from_cache,
    })
}

/// Largest delay plugin delay compensation applies, in frames (2^17,
/// ~2.7 s at 48 kHz). Larger latencies are clamped and reported.
pub const PDC_MAX_DELAY_FRAMES: u32 = ffi::SE_PDC_MAX_DELAY_FRAMES;

/// Plugin delay compensation state of the published session
/// ([`Engine::latency_report`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LatencyReport {
    /// Applied compensation L in frames: the whole mix (and the metronome)
    /// is this much late relative to the transport. 0 when disabled.
    pub total_frames: u32,
    /// `(track_id, lat_i)` in session order: the summed reported latency of
    /// the track's devices (bypassed ones included) and instrument plugin.
    /// Reported even when compensation is disabled.
    pub tracks: Vec<(u64, u32)>,
    /// Some latency exceeded [`PDC_MAX_DELAY_FRAMES`] and was clamped (those
    /// tracks are not fully aligned). Only set while enabled.
    pub clamped: bool,
}

impl Engine {
    /// Replaces the engine's trusted plugin catalogue (the result of scanning
    /// plugins out of process). External plugins (VST3, CLAP, Audio Unit) are
    /// resolved solely against this catalogue; stored project `plugin.path`
    /// values are ignored, and plugins absent from the catalogue are never
    /// loaded.
    pub fn set_plugin_catalog(&self, plugins: &[PluginInfo]) {
        let mut map = self.trusted_plugins.lock().unwrap_or_else(|e| e.into_inner());
        map.clear();
        for p in plugins {
            if p.plugin.format != dstudio_core::PluginFormat::Builtin {
                map.insert((p.plugin.format, p.plugin.id.clone()), p.plugin.path.clone());
            }
        }
    }

    /// Set a hosted plugin's parameter (normalized) from a plugin card. A
    /// modulated parameter keeps it as its base.
    pub fn plugin_set_param(&self, device_id: u64, param_id: u32, normalized: f32) -> Result<(), EngineError> {
        check(unsafe { ffi::se_plugin_set_param(self.raw, device_id, param_id, normalized) })
    }

    /// Base value of a modulated plugin parameter; `None` when it is not modulated.
    pub fn mod_base(&self, device_id: u64, param_id: u32) -> Option<f32> {
        let mut v = 0f32;
        (unsafe { ffi::se_mod_base(self.raw, device_id, param_id, &mut v) } == ffi::SE_OK).then_some(v)
    }

    /// Current state blobs (base64) of all live plugin instances, for
    /// `Document::sync_device_states` before saving. MAIN THREAD (VST3 and
    /// CLAP save state on the main thread; safe while audio runs).
    /// Instances whose save fails are left out.
    pub fn plugin_states(&self) -> Vec<(dstudio_core::DeviceId, String)> {
        let _saved = self.saved_state.lock().unwrap_or_else(|e| e.into_inner());
        let mut n = 0usize;
        // SAFETY: valid handle and out pointer.
        if unsafe { ffi::se_plugin_save_states(self.raw, &mut n) } != ffi::SE_OK {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let (mut id, mut data, mut len) = (0u64, std::ptr::null::<u8>(), 0usize);
            // SAFETY: out pointers are valid; the data stays valid until the next save call, which
            // `saved_state` holds off until we have copied it.
            if unsafe { ffi::se_plugin_saved_state(self.raw, i, &mut id, &mut data, &mut len) } == ffi::SE_OK {
                let bytes = if len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(data, len) } };
                out.push((dstudio_core::DeviceId(id), dstudio_core::device::b64::encode(bytes)));
            }
        }
        out
    }

    /// The current state of one live plugin instance (the bytes a save would
    /// store, before base64), or `None` when the device has no live instance.
    /// An instance that fails to save is an error. MAIN THREAD, like
    /// [`Engine::plugin_states`], but one instance per call.
    pub fn plugin_state_of(&self, device: dstudio_core::DeviceId) -> Result<Option<Vec<u8>>, EngineError> {
        let _saved = self.saved_state.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: valid handle.
        match unsafe { ffi::se_plugin_save_state(self.raw, device.0) } {
            ffi::SE_ERR_NOT_FOUND => return Ok(None),
            rc => check(rc)?,
        }
        let (mut id, mut data, mut len) = (0u64, std::ptr::null::<u8>(), 0usize);
        // SAFETY: out pointers are valid; the data stays valid until the next save call, which
        // `saved_state` holds off until we have copied it.
        check(unsafe { ffi::se_plugin_saved_state(self.raw, 0, &mut id, &mut data, &mut len) })?;
        Ok(Some(if len == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(data, len) }.to_vec() }))
    }

    /// Instantiates a plugin device now with `state` (its saved state, or the
    /// live instance's current one), so that a later [`Engine::publish`] of a
    /// session with this device from another thread reuses the instance
    /// instead of creating it. `instrument`: the device is a track's
    /// instrument plugin. MAIN THREAD. A plugin that fails to load is an
    /// error with the plugin's reason. See [`Engine::set_plugin_detached`].
    pub fn prepare_plugin(&self, device: &dstudio_core::Device, instrument: bool, state: Option<Vec<u8>>) -> Result<(), EngineError> {
        let resolved = {
            let catalog = self.trusted_plugins.lock().unwrap_or_else(|e| e.into_inner());
            resolve_catalog_path(&catalog, device).map_err(|message| EngineError {
                code: ffi::SE_ERR_NOT_FOUND,
                kind: kind_name(ffi::SE_ERR_NOT_FOUND),
                message,
            })?
        };
        let store = store_of(device, resolved.as_deref(), state)?;
        let desc = store.desc();
        // SAFETY: valid handle; `desc` points into `store`, which outlives the call; the engine copies.
        check(unsafe { ffi::se_plugin_prepare(self.raw, &desc, instrument as u8) })
    }

    /// Detaches publish and housekeeping from the main thread (engine/README.md,
    /// "Plugins in offline renders"): after this the engine never instantiates,
    /// restarts or destroys plugin instances on whichever thread publishes or
    /// renders it; a device that was not prepared fails to load. The instances
    /// are torn down when the engine is dropped, which then has to happen on
    /// the main thread.
    pub fn set_plugin_detached(&self, detached: bool) {
        // SAFETY: valid handle.
        unsafe { ffi::se_plugin_set_detached(self.raw, detached as u8) };
    }

    /// Devices whose plugin could not be instantiated (missing, failed to
    /// load, wrong format) with a reason. They are passed through silently.
    pub fn plugin_load_errors(&self) -> Vec<(dstudio_core::DeviceId, String)> {
        let mut errors = loop {
            let mut total = 0usize;
            // SAFETY: capacity 0 only queries the count.
            if unsafe { ffi::se_plugin_load_errors(self.raw, std::ptr::null_mut(), 0, &mut total) } != ffi::SE_OK {
                break Vec::new();
            }
            let mut raw = vec![ffi::se_plugin_message::default(); total];
            let mut n = 0usize;
            // SAFETY: `raw` has `total` elements.
            if unsafe { ffi::se_plugin_load_errors(self.raw, raw.as_mut_ptr(), raw.len(), &mut n) } != ffi::SE_OK {
                break Vec::new();
            }
            if n > raw.len() {
                continue; // changed in between
            }
            break raw[..n].iter().map(|m| (dstudio_core::DeviceId(m.device_id), c_chars_to_string(&m.message))).collect();
        };
        errors.extend(self.catalog_errors.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned());
        errors
    }

    /// Open the plugin's native editor in its own window (or bring it to
    /// the front). MAIN THREAD ONLY (`SE_ERR_STATE` otherwise).
    pub fn open_plugin_editor(&self, device: dstudio_core::DeviceId) -> Result<(), EngineError> {
        // SAFETY: valid handle.
        check(unsafe { ffi::se_plugin_editor_open(self.raw, device.0) })
    }

    /// Close the editor window if open. MAIN THREAD ONLY.
    pub fn close_plugin_editor(&self, device: dstudio_core::DeviceId) {
        // SAFETY: valid handle.
        unsafe { ffi::se_plugin_editor_close(self.raw, device.0) };
    }

    /// Whether the device's editor window is open (false after the user
    /// closed it with the window's close button).
    pub fn plugin_editor_is_open(&self, device: dstudio_core::DeviceId) -> bool {
        // SAFETY: valid handle.
        unsafe { ffi::se_plugin_editor_is_open(self.raw, device.0) != 0 }
    }

    /// Reported processing latency of a device, in frames (0 if unknown).
    pub fn plugin_latency(&self, device: dstudio_core::DeviceId) -> u32 {
        let mut frames = 0u32;
        // SAFETY: valid handle and out pointer.
        unsafe { ffi::se_plugin_latency(self.raw, device.0, &mut frames) };
        frames
    }

    /// Main-thread housekeeping (optional; also done by `publish` and the
    /// other plugin calls): destroys retired instances the audio thread can
    /// no longer reach and runs pending CLAP main-thread callbacks. On Linux
    /// it also runs the plugins' fd and timer callbacks (their windows' event
    /// loop), so call it at the rate a plugin window should repaint.
    pub fn plugin_idle(&self) {
        // SAFETY: valid handle.
        unsafe { ffi::se_plugin_idle(self.raw) };
    }

    /// Global switch for plugin delay compensation (on by default). Off, the
    /// engine renders exactly as without compensation. Any thread; re-plans
    /// the published session immediately (from the latencies cached on the
    /// main thread).
    pub fn set_delay_compensation(&self, enabled: bool) {
        // SAFETY: valid handle.
        unsafe { ffi::se_pdc_set_enabled(self.raw, enabled as u8) };
    }

    pub fn delay_compensation_enabled(&self) -> bool {
        // SAFETY: valid handle.
        unsafe { ffi::se_pdc_is_enabled(self.raw) != 0 }
    }

    /// Latencies and the applied compensation of the most recently published
    /// session. Latency changes reported by plugins are picked up by
    /// [`Engine::plugin_idle`] (call it regularly on the main thread) and by
    /// `publish`.
    pub fn latency_report(&self) -> LatencyReport {
        loop {
            let mut r = ffi::se_pdc_report::default();
            let mut total = 0usize;
            // SAFETY: capacity 0 only queries the count.
            if unsafe { ffi::se_pdc_report_get(self.raw, &mut r, std::ptr::null_mut(), 0, &mut total) } != ffi::SE_OK {
                return LatencyReport::default();
            }
            let mut tracks = vec![ffi::se_pdc_track::default(); total];
            let mut n = 0usize;
            // SAFETY: `tracks` has `total` elements.
            if unsafe { ffi::se_pdc_report_get(self.raw, &mut r, tracks.as_mut_ptr(), tracks.len(), &mut n) } != ffi::SE_OK {
                return LatencyReport::default();
            }
            if n > tracks.len() {
                continue; // republished in between
            }
            tracks.truncate(n);
            return LatencyReport {
                total_frames: r.total_frames,
                tracks: tracks.iter().map(|t| (t.track_id, t.latency_frames)).collect(),
                clamped: r.clamped != 0,
            };
        }
    }

    /// The timeline frame being heard: while playing, the transport position
    /// minus the applied compensation L minus the output device latency
    /// (`DeviceStatus::output_latency_frames`; 0 offline or with the device
    /// stopped). While paused/stopped, the transport position. Block
    /// granularity, like [`Engine::transport`].
    pub fn audible_position(&self) -> i64 {
        let mut f = 0i64;
        // SAFETY: valid handle and out pointer.
        unsafe { ffi::se_transport_audible_position(self.raw, &mut f) };
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_scanner_resolution_order() {
        let dir = tempfile::tempdir().unwrap();
        let built = Path::new("/build/out/dstudio_plugin_scanner");
        // No scanner next to the executable: the build-time path.
        assert_eq!(resolve_plugin_scanner(None, Some(dir.path()), built), built);
        assert_eq!(resolve_plugin_scanner(None, None, built), built);
        // A packaged scanner next to the executable wins over the build path.
        let sibling = dir.path().join(PLUGIN_SCANNER_NAME);
        std::fs::write(&sibling, b"").unwrap();
        assert_eq!(resolve_plugin_scanner(None, Some(dir.path()), built), sibling);
        // $DSTUDIO_PLUGIN_SCANNER wins over both; an empty value is ignored.
        let custom = PathBuf::from("/custom/scanner");
        assert_eq!(resolve_plugin_scanner(Some(custom.clone()), Some(dir.path()), built), custom);
        assert_eq!(resolve_plugin_scanner(Some(PathBuf::new()), Some(dir.path()), built), sibling);
    }
}
