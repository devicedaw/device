//! Publishing a session snapshot: the model's tracks, clips, devices and lanes as C descriptors.

use crate::automation::{lane_desc, lane_points};
use crate::{Engine, EngineError, builtin_state, builtin_state_v2, check, ffi, nul_error, synth_params_to_ffi};
use dstudio_core::Controller;
use dstudio_core::snapshot::SessionSnapshot;
use std::collections::HashMap;
use std::ffi::CString;

pub(crate) fn resolve_catalog_path(
    catalog: &HashMap<(dstudio_core::PluginFormat, String), Option<String>>,
    d: &dstudio_core::Device,
) -> Result<Option<String>, String> {
    match d.plugin.format {
        dstudio_core::PluginFormat::Builtin => Ok(None),
        dstudio_core::PluginFormat::AudioUnit => {
            if catalog.contains_key(&(d.plugin.format, d.plugin.id.clone())) {
                Ok(None)
            } else {
                Err("not found in the scanned plugin catalogue".into())
            }
        }
        dstudio_core::PluginFormat::Vst3 | dstudio_core::PluginFormat::Clap => {
            let Some(entry) = catalog.get(&(d.plugin.format, d.plugin.id.clone())) else {
                return Err("not found in the scanned plugin catalogue".into());
            };
            let Some(path) = entry.as_deref().filter(|p| !p.is_empty()) else {
                return Err("scanned plugin has no library path".into());
            };
            Ok(Some(path.to_owned()))
        }
    }
}

pub(crate) fn store_of(d: &dstudio_core::Device, path: Option<&str>, state: Option<Vec<u8>>) -> Result<DeviceStore, EngineError> {
    let cs = |s: &str| CString::new(s).map_err(|_| nul_error());
    Ok(DeviceStore {
        id: d.id.0,
        name: cs(&d.plugin.name)?,
        plugin_id: cs(&d.plugin.id)?,
        path: path.map(cs).transpose()?,
        state,
        format: match d.plugin.format {
            dstudio_core::PluginFormat::AudioUnit => ffi::SE_PLUGIN_AU,
            dstudio_core::PluginFormat::Vst3 => ffi::SE_PLUGIN_VST3,
            dstudio_core::PluginFormat::Clap => ffi::SE_PLUGIN_CLAP,
            dstudio_core::PluginFormat::Builtin => ffi::SE_PLUGIN_BUILTIN,
        },
        enabled: d.enabled,
    })
}

/// Owned storage behind one `se_device_desc` during a publish.
pub(crate) struct DeviceStore {
    id: u64,
    name: CString,
    plugin_id: CString,
    path: Option<CString>,
    state: Option<Vec<u8>>,
    format: u8,
    enabled: bool,
}

impl DeviceStore {
    pub(crate) fn desc(&self) -> ffi::se_device_desc {
        ffi::se_device_desc {
            device_id: self.id,
            name: self.name.as_ptr(),
            plugin_id: self.plugin_id.as_ptr(),
            path: self.path.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            state: self.state.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            state_len: self.state.as_ref().map_or(0, |s| s.len()),
            format: self.format,
            enabled: self.enabled as u8,
            _pad: [0; 6],
        }
    }
}

impl Engine {
    /// Publish an immutable session snapshot to the audio thread
    /// (`se_session_publish_v15`: curved clip fades (spec 061); controllers in MIDI clips (spec 039); plugin outputs played by audio tracks (spec 033); the tempo map (spec 015); audio clip fades; channel-strip trim, width and mono (spec 005); return tracks, sends and outputs (spec 002); audio clips, warped ones with their map, looped ones with their loop, plus, on instrument tracks,
    /// MIDI notes rendered by the engine's built-in synth with the track's
    /// [`SynthParams`](dstudio_core::instrument::SynthParams) (`synth: None` uses the engine defaults, which equal
    /// `SynthParams::default()`) or by the track's instrument plugin; each
    /// track's record arm, input monitoring and input routing; each
    /// track's insert chain (`devices`); and the automation lanes of every
    /// track and of the master (`TrackSnapshot::automation`,
    /// `SessionSnapshot::master_automation`; see docs/adr/0005-automation.md).
    ///
    /// MAIN THREAD: plugin devices seen for the first time are instantiated
    /// during this call (see docs/adr/0003-plugins.md). Saved device state
    /// (base64) is decoded only for devices that need an instance; an
    /// undecodable state is ignored (the plugin starts with its defaults).
    pub fn publish(&self, s: &SessionSnapshot) -> Result<(), EngineError> {
        let clip_descs: Vec<Vec<ffi::se_clip_desc>> = s
            .tracks
            .iter()
            .map(|t| {
                t.clips
                    .iter()
                    .map(|c| ffi::se_clip_desc {
                        clip_id: c.clip_id,
                        asset_id: c.engine_asset,
                        timeline_start: c.timeline_start,
                        source_offset: c.source_offset,
                        length: c.length,
                        gain: c.gain,
                    })
                    .collect()
            })
            .collect();
        let catalog = self.trusted_plugins.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut new_catalog_errors: Vec<(dstudio_core::DeviceId, String)> = Vec::new();
        // Plugin devices: owned strings / decoded states first, then the
        // C descriptors pointing into them (both outlive the call).
        let dev_store: Vec<Vec<DeviceStore>> = s
            .tracks
            .iter()
            .map(|t| {
                let mut v = Vec::with_capacity(t.devices.len());
                for d in &t.devices {
                    match resolve_catalog_path(&catalog, d) {
                        Ok(path) => {
                            v.push(self.device_store(d, path.as_deref(), &t.devices, t.instrument_plugin.as_ref(), &s.device_assets)?)
                        }
                        Err(why) => new_catalog_errors.push((d.id, why)),
                    }
                }
                Ok(v)
            })
            .collect::<Result<_, EngineError>>()?;
        let mut instrument_blocked = vec![false; s.tracks.len()];
        let inst_store: Vec<Option<DeviceStore>> = s
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if t.instrument {
                    match t.instrument_plugin.as_ref() {
                        Some(d) => match resolve_catalog_path(&catalog, d) {
                            Ok(path) => Ok(Some(self.device_store(d, path.as_deref(), &[], None, &s.device_assets)?)),
                            Err(why) => {
                                // Blocked instrument plugins must render silence, never fall back to the built-in synth.
                                instrument_blocked[i] = true;
                                new_catalog_errors.push((d.id, why));
                                Ok(None)
                            }
                        },
                        None => Ok(None),
                    }
                } else {
                    Ok(None)
                }
            })
            .collect::<Result<_, EngineError>>()?;
        let note_descs: Vec<Vec<ffi::se_note_desc>> = s
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if !t.instrument || instrument_blocked[i] {
                    return Vec::new();
                }
                t.notes
                    .iter()
                    .map(|n| ffi::se_note_desc { start: n.start, end: n.end, pitch: n.pitch, velocity: n.velocity, _pad: [0; 6] })
                    .collect()
            })
            .collect();
        // Parameters only matter on instrument tracks; the engine copies them.
        let synth_descs: Vec<Option<ffi::se_synth_params>> = s
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| if t.instrument && !instrument_blocked[i] { t.synth.as_ref().map(synth_params_to_ffi) } else { None })
            .collect();
        let dev_descs: Vec<Vec<ffi::se_device_desc>> = dev_store.iter().map(|v| v.iter().map(DeviceStore::desc).collect()).collect();
        let inst_descs: Vec<Option<ffi::se_device_desc>> = inst_store.iter().map(|d| d.as_ref().map(DeviceStore::desc)).collect();
        // Automation: points first, then the lane descriptors pointing at them.
        let track_points: Vec<Vec<Vec<ffi::se_auto_point>>> =
            s.tracks.iter().map(|t| t.automation.iter().map(lane_points).collect()).collect();
        let lane_descs: Vec<Vec<ffi::se_auto_lane_desc>> = s
            .tracks
            .iter()
            .zip(&track_points)
            .map(|(t, pts)| t.automation.iter().zip(pts).map(|(l, p)| lane_desc(l, p)).collect())
            .collect();
        let master_points: Vec<Vec<ffi::se_auto_point>> = s.master_automation.iter().map(lane_points).collect();
        let master_descs: Vec<ffi::se_auto_lane_desc> =
            s.master_automation.iter().zip(&master_points).map(|(l, p)| lane_desc(l, p)).collect();
        let tracks: Vec<ffi::se_track_desc_v6> = s
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| ffi::se_track_desc_v6 {
                track_id: t.track_id,
                gain: t.gain,
                pan: t.pan,
                mute: t.mute as u8,
                solo: t.solo as u8,
                instrument: (t.instrument && !instrument_blocked[i]) as u8,
                arm: t.arm as u8,
                monitor: t.monitor as u8,
                input_mode: match t.input {
                    None => ffi::SE_INPUT_NONE,
                    Some(i) if i.stereo => ffi::SE_INPUT_STEREO,
                    Some(_) => ffi::SE_INPUT_MONO,
                },
                input_channel: t.input.map_or(0, |i| i.channel),
                clips: clip_descs[i].as_ptr(),
                clip_count: clip_descs[i].len() as u32,
                note_count: note_descs[i].len() as u32,
                notes: note_descs[i].as_ptr(),
                synth: synth_descs[i].as_ref().map_or(std::ptr::null(), |p| p as *const ffi::se_synth_params),
                devices: dev_descs[i].as_ptr(),
                device_count: dev_descs[i].len() as u32,
                _pad2: 0,
                instrument_plugin: inst_descs[i].as_ref().map_or(std::ptr::null(), |d| d as *const ffi::se_device_desc),
                track_name: std::ptr::null(),
                lanes: lane_descs[i].as_ptr(),
                lane_count: lane_descs[i].len() as u32,
                _pad3: 0,
            })
            .collect();
        // Warped clips: points and slices first, then the descriptors.
        let warped: Vec<(u64, &dstudio_core::snapshot::WarpSnapshot)> =
            s.tracks.iter().flat_map(|t| t.clips.iter().filter_map(|c| c.warp.as_ref().map(|w| (c.clip_id, w)))).collect();
        let warp_points: Vec<Vec<ffi::se_warp_point>> =
            warped.iter().map(|(_, w)| w.points.iter().map(|&(frame, source)| ffi::se_warp_point { frame, source }).collect()).collect();
        let warp_slices: Vec<Vec<ffi::se_warp_slice>> = warped
            .iter()
            .map(|(_, w)| {
                w.slices
                    .iter()
                    .map(|&(source, percussive)| ffi::se_warp_slice { source, percussive: percussive as u8, _pad: [0; 7] })
                    .collect()
            })
            .collect();
        let warp_descs: Vec<ffi::se_clip_warp_desc> = warped
            .iter()
            .zip(warp_points.iter().zip(&warp_slices))
            .map(|((id, w), (pts, sl))| ffi::se_clip_warp_desc {
                clip_id: *id,
                mode: w.mode,
                _pad: [0; 3],
                transpose: w.transpose,
                points: pts.as_ptr(),
                point_count: pts.len() as u32,
                slice_count: sl.len() as u32,
                slices: if sl.is_empty() { std::ptr::null() } else { sl.as_ptr() },
            })
            .collect();
        let loop_descs: Vec<ffi::se_clip_loop_desc> = s
            .tracks
            .iter()
            .flat_map(|t| {
                t.clips.iter().filter_map(|c| {
                    c.clip_loop.map(|(loop_start, loop_end)| ffi::se_clip_loop_desc { clip_id: c.clip_id, loop_start, loop_end })
                })
            })
            .collect();
        // Routing: return tracks, the master's inserts and outputs, then sends (spec 002).
        let routes: Vec<ffi::se_track_route> = s
            .tracks
            .iter()
            .filter(|t| t.is_return || t.is_master || t.output.is_some())
            .map(|t| ffi::se_track_route {
                track_id: t.track_id,
                output_track_id: t.output.unwrap_or(0),
                is_return: if t.is_master { ffi::SE_ROUTE_MASTER } else { t.is_return as u8 },
                _pad: [0; 7],
            })
            .collect();
        let sends: Vec<ffi::se_send_desc> = s
            .tracks
            .iter()
            .flat_map(|t| {
                t.sends.iter().map(move |x| ffi::se_send_desc {
                    track_id: t.track_id,
                    return_track_id: x.target,
                    gain: x.gain,
                    pre_fader: x.pre_fader as u8,
                    _pad: [0; 3],
                })
            })
            .collect();
        let v8 = ffi::se_session_desc_v8 {
            v7: ffi::se_session_desc_v7 {
                v6: ffi::se_session_desc_v6 {
                    tracks: tracks.as_ptr(),
                    track_count: tracks.len() as u32,
                    master_gain: s.master_gain,
                    master_lanes: master_descs.as_ptr(),
                    master_lane_count: master_descs.len() as u32,
                    _pad: 0,
                },
                warps: warp_descs.as_ptr(),
                warp_count: warp_descs.len() as u32,
                _pad: 0,
            },
            loops: loop_descs.as_ptr(),
            loop_count: loop_descs.len() as u32,
            _pad: 0,
        };
        let v9 = ffi::se_session_desc_v9 {
            v8,
            routes: routes.as_ptr(),
            route_count: routes.len() as u32,
            send_count: sends.len() as u32,
            sends: sends.as_ptr(),
        };
        // Channel strip (spec 005): only tracks whose trim, width or mono change the signal.
        let strips: Vec<ffi::se_track_strip> = s
            .tracks
            .iter()
            .filter(|t| t.trim != 1.0 || t.width != 1.0 || t.mono)
            .map(|t| ffi::se_track_strip { track_id: t.track_id, trim: t.trim, width: t.width, mono: t.mono as u8, _pad: [0; 7] })
            .collect();
        let v10 = ffi::se_session_desc_v10 { v9, strips: strips.as_ptr(), strip_count: strips.len() as u32, _pad: 0 };
        // Fades: only clips that have one.
        let fades: Vec<ffi::se_clip_fade_desc> = s
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .filter(|c| c.fades != (0, 0))
            .map(|c| ffi::se_clip_fade_desc { clip_id: c.clip_id, fade_in: c.fades.0, fade_out: c.fades.1 })
            .collect();
        let fade_curves: Vec<ffi::se_clip_fade_curve_desc> = s
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .filter(|c| c.fades != (0, 0) && c.fade_curves != (0.0, 0.0))
            .map(|c| ffi::se_clip_fade_curve_desc { clip_id: c.clip_id, curve_in: c.fade_curves.0, curve_out: c.fade_curves.1 })
            .collect();
        let v11 = ffi::se_session_desc_v11 { v10, fades: fades.as_ptr(), fade_count: fades.len() as u32, _pad: 0 };
        // Tempo map (spec 015): none when the song has one tempo.
        let tempo: Vec<ffi::se_tempo_segment> = s
            .tempo
            .iter()
            .map(|g| ffi::se_tempo_segment {
                start_frame: g.start_frame,
                start_quarter: g.start_quarter,
                start_bpm: g.start_bpm,
                end_bpm: g.end_bpm,
            })
            .collect();
        let v12 = ffi::se_session_desc_v12 {
            v11,
            tempo: tempo.as_ptr(),
            tempo_count: tempo.len() as u32,
            _pad: 0,
            click_quarters: if s.click_quarters.is_finite() && s.click_quarters > 0.0 { s.click_quarters } else { 1.0 },
        };
        // Plugin outputs played by audio tracks (spec 033).
        let pins: Vec<ffi::se_plugin_input_desc> = s
            .tracks
            .iter()
            .filter_map(|t| {
                t.plugin_input.map(|(source, output)| ffi::se_plugin_input_desc {
                    track_id: t.track_id,
                    source_track_id: source,
                    output: output as u32,
                    _pad: 0,
                })
            })
            .collect();
        // Controller points of the MIDI clips (spec 039).
        let controllers: Vec<ffi::se_controller_desc> = s
            .tracks
            .iter()
            .flat_map(|t| {
                t.controllers.iter().map(|q| ffi::se_controller_desc {
                    track_id: t.track_id,
                    frame: q.frame,
                    value: q.value,
                    controller: match q.controller {
                        Controller::ModWheel => ffi::SE_CTL_MOD_WHEEL,
                        Controller::PitchBend => ffi::SE_CTL_PITCH_BEND,
                        Controller::Sustain => ffi::SE_CTL_SUSTAIN,
                        Controller::Aftertouch => ffi::SE_CTL_AFTERTOUCH,
                        Controller::Expression => ffi::SE_CTL_EXPRESSION,
                    },
                    _pad: [0; 5],
                })
            })
            .collect();
        let v13 = ffi::se_session_desc_v13 { v12, plugin_inputs: pins.as_ptr(), plugin_input_count: pins.len() as u32, _pad: 0 };
        let v14 = ffi::se_session_desc_v14 { v13, controllers: controllers.as_ptr(), controller_count: controllers.len() as u32, _pad: 0 };
        let desc = ffi::se_session_desc_v15 { v14, fade_curves: fade_curves.as_ptr(), fade_curve_count: fade_curves.len() as u32, _pad: 0 };
        // SAFETY: all pointers stay valid for the duration of the call; the engine copies.
        check(unsafe { ffi::se_session_publish_v15(self.raw, &desc) })?;
        *self.catalog_errors.lock().unwrap_or_else(|e| e.into_inner()) = new_catalog_errors;
        Ok(())
    }

    fn device_store(
        &self,
        d: &dstudio_core::Device,
        resolved_path: Option<&str>,
        devices: &[dstudio_core::Device],
        instrument: Option<&dstudio_core::Device>,
        assets: &std::collections::HashMap<dstudio_core::AssetId, u64>,
    ) -> Result<DeviceStore, EngineError> {
        // SAFETY: plain query on a valid handle.
        let state = if let Some(def) = dstudio_core::builtin::def_of(d) {
            let sidechain = d.sidechain.map_or(0, |t| t.0);
            let routes = dstudio_core::modulation::routes(devices, instrument, d);
            let samples: Vec<_> = d.samples.iter().filter_map(|s| Some((*assets.get(&s.asset)?, s.slot, s.slices.as_slice()))).collect();
            if def.samples == 0 && routes.is_empty() {
                Some(builtin_state(&def.values(d), sidechain))
            } else {
                Some(builtin_state_v2(&def.values(d), sidechain, &samples, &routes))
            }
        } else if unsafe { ffi::se_plugin_is_live(self.raw, d.id.0) } != 0 {
            None
        } else {
            d.state.as_deref().and_then(dstudio_core::device::b64::decode)
        };
        store_of(d, resolved_path, state)
    }
}
