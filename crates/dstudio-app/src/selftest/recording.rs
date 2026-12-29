//! Self-test sections: audio and MIDI recording, loop takes, count-in, monitoring and the recording offset.

use super::harness::*;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::midi_record::RecordMode;
use dstudio_core::{PPQ, TrackKind};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::cell::Cell;
use std::rc::Rc;

/// Window centre of a track header's R button (track index `i`, current scroll).
fn header_r(ctl: &Ctl, i: usize) -> (f32, f32) {
    let sy = ctl.borrow().view.scroll_y as f32;
    (tracks_x() + 60.5, track0_y() + i as f32 * PITCH + 47.0 - sy)
}

fn right_click(a: &AppWindow, x: f32, y: f32) {
    let w = a.window();
    let p = LogicalPosition::new(x, y);
    dispatch(w, WindowEvent::PointerMoved { position: p });
    dispatch(w, WindowEvent::PointerPressed { position: p, button: PointerEventButton::Right });
    dispatch(w, WindowEvent::PointerReleased { position: p, button: PointerEventButton::Right });
}

/// Inspector (bottom panel 306 pt at y 509 with the Devices tab): R, I and the In field.
fn insp_r() -> (f32, f32) {
    (bottom_x() + 86.0 + 10.0, bottom_y() + 275.0 + 9.0)
}
fn insp_i() -> (f32, f32) {
    (bottom_x() + 108.0 + 10.0, bottom_y() + 275.0 + 9.0)
}

/// "In" popup (window x 16, y 568): centre of row 0.
fn in_row0() -> (f32, f32) {
    (60.0, bottom_y() + 59.0 + crate::recording::IN_PAD + crate::recording::IN_ROW / 2.0)
}
fn record_btn() -> (f32, f32) {
    (geo().transport_x + 414.0 + 14.0, 38.0 + 14.0)
}

/// Injected test input: 1 s of a 440 Hz sine at -6 dBFS, mono.
const INJ_FREQ: f32 = 440.0;
const INJ_AMP: f32 = 0.5;

/// Arm / monitor / input / record transport / settings (appended last). Never opens a
/// real input device: the In popup lists only the configured input device (none in the
/// self-test), and recording uses `Engine::render_offline_with_input` (offline run only).
pub(super) fn recording_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    let rec_n = Rc::new(Cell::new(0usize)); // audio track 1 clip count before recording
    let h = || hist.clone();
    // One new undo step with this label since the last record; re-records.
    fn one(hc: &Rc<Cell<usize>>, c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let was = hc.get();
        hc.set(n);
        (n == was + 1 && c.doc.undo_label() == Some(label))
            .then_some(())
            .ok_or(format!("history {was} -> {n}, last {:?} (want {label})", c.doc.undo_label()))
    }
    let (h1, h2, h3, h4, h5, h6, h7, h8, h9, h10, h11) = (h(), h(), h(), h(), h(), h(), h(), h(), h(), h(), h());
    let (h12, h13, h14) = (h(), h(), h());
    let (rn1, rn2, rn3) = (rec_n.clone(), rec_n.clone(), rec_n.clone());
    let pre_hist = Rc::new(Cell::new(0usize)); // history length before the recording pass
    let (ph1, ph2) = (pre_hist.clone(), pre_hist.clone());
    fn status(a: &AppWindow) -> String {
        a.global::<Studio>().get_status_text().to_string()
    }
    fn offline(c: &Controller) -> bool {
        !c.engine.device_running()
    }
    let mut v = vec![
        Do(
            "Enter; Escape (close menus)",
            Box::new(|a| {
                key(a, Key::Return, false, false);
                key(a, Key::Escape, false, false);
            }),
        ),
        DoC(
            "rec: select audio track 1 (header), Devices tab",
            Box::new(|a, ctl| {
                let sy = ctl.borrow().view.scroll_y as f32;
                click(a, tracks_x() + 37.35, track0_y() + 10.0 - sy);
                if ctl.borrow().bottom_tab == crate::controller::BottomTab::Clip {
                    click(a, bottom_x() + 286.0 + 15.0, bottom_y() + 14.0);
                }
            }),
        ),
        Check(
            "rec: nothing armed with an input; record history",
            Box::new(move |c, a| {
                h1.set(c.doc.history_labels().len());
                let t = c.project().tracks.first().ok_or("no tracks")?;
                (c.armed_with_input().is_empty()
                    && c.selected_track == Some(t.id)
                    && t.kind == TrackKind::Audio
                    && a.global::<Studio>().get_bottom_tab() == 0)
                    .then_some(())
                    .ok_or(format!("armed {:?} sel {:?}", c.armed_with_input(), c.selected_track))
            }),
        ),
        Do("rec: click the header record button with nothing armed", Box::new(|a| click(a, record_btn().0, record_btn().1))),
        Check(
            "rec: the selected track is armed but has no input: refused with a clear status and a highlight, project unchanged",
            Box::new(move |c, a| {
                let st = status(a);
                // Without an input device the settings come first.
                let highlighted =
                    c.assistant.highlights.iter().any(|h| ["header.settings", "inspector.input"].contains(&h.target.as_str()));
                (!c.rec.recording
                    && !a.global::<Studio>().get_recording()
                    && c.auto_armed() == Some(c.project().tracks[0].id)
                    && st.starts_with("Nothing to record")
                    && highlighted
                    && c.doc.history_labels().len() == h2.get())
                .then_some(())
                .ok_or(format!("recording {} status {st:?} highlighted {highlighted}", c.rec.recording))
            }),
        ),
        DoC(
            "rec: click R on track 1's header",
            Box::new(|a, ctl| {
                let (x, y) = header_r(ctl, 0);
                click(a, x, y);
            }),
        ),
        Check(
            "rec: track 1 armed (SetTrackArm), one undo step, arm highlight cleared, header + inspector R on",
            Box::new(move |c, a| {
                one(&h3, c, "Arm Track")?;
                let s = a.global::<Studio>();
                let row = slint::Model::row_data(&s.get_tracks(), 0).ok_or("no row")?;
                let cleared = c.assistant.highlights.iter().all(|h| !h.target.ends_with(":arm"));
                (c.project().tracks[0].arm && row.arm && s.get_sel_arm() && cleared)
                    .then_some(())
                    .ok_or(format!("armed={} cleared={cleared}", c.project().tracks[0].arm))
            }),
        ),
        DoC(
            "rec: click R on track 1's header again",
            Box::new(|a, ctl| {
                let (x, y) = header_r(ctl, 0);
                click(a, x, y);
            }),
        ),
        Check(
            "rec: track 1 disarmed, one undo step",
            Box::new(move |c, _| {
                one(&h4, c, "Disarm Track")?;
                (!c.project().tracks[0].arm).then_some(()).ok_or("still armed".into())
            }),
        ),
        Do("rec: Shift+R (track.arm)", Box::new(|a| key(a, "R", false, true))),
        Check(
            "rec: ⇧R armed the selected track, one undo step",
            Box::new(move |c, _| {
                one(&h5, c, "Arm Track")?;
                c.project().tracks[0].arm.then_some(()).ok_or("not armed".into())
            }),
        ),
        Do("rec: click the inspector R", Box::new(|a| click(a, insp_r().0, insp_r().1))),
        Check(
            "rec: inspector R disarmed, one undo step",
            Box::new(move |c, a| {
                one(&h6, c, "Disarm Track")?;
                (!c.project().tracks[0].arm && !a.global::<Studio>().get_sel_arm()).then_some(()).ok_or("still armed".into())
            }),
        ),
        Do("rec: click the inspector I", Box::new(|a| click(a, insp_i().0, insp_i().1))),
        Check(
            "rec: I turned input monitoring on (SetTrackMonitor), one undo step, I drawn on",
            Box::new(move |c, a| {
                one(&h7, c, "Input Monitoring Change")?;
                (c.project().tracks[0].monitor && a.global::<Studio>().get_sel_monitor()).then_some(()).ok_or("monitor off".into())
            }),
        ),
        Do("rec: I (track.monitor)", Box::new(|a| key(a, "i", false, false))),
        Check(
            "rec: the I key turned monitoring off, one undo step",
            Box::new(move |c, _| {
                one(&h8, c, "Input Monitoring Change")?;
                (!c.project().tracks[0].monitor).then_some(()).ok_or("monitor on".into())
            }),
        ),
        DoC(
            "rec: click R on the Instrument track's header",
            Box::new(|a, ctl| {
                let i = ctl.borrow().project().tracks.iter().position(|t| t.kind == TrackKind::Instrument).unwrap_or(1);
                let (x, y) = header_r(ctl, i);
                click(a, x, y);
            }),
        ),
        Check(
            "rec: instrument R armed it (SetTrackArm, one undo step), it is a MIDI recording track",
            Box::new({
                let h9 = h9.clone();
                move |c, _| {
                    one(&h9, c, "Arm Track")?;
                    let inst = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).ok_or("no instrument track")?;
                    (inst.arm && c.armed_midi() == vec![inst.id]).then_some(()).ok_or("instrument track not armed".into())
                }
            }),
        ),
        DoC(
            "rec: click the Instrument track's R again",
            Box::new(|a, ctl| {
                let i = ctl.borrow().project().tracks.iter().position(|t| t.kind == TrackKind::Instrument).unwrap_or(1);
                let (x, y) = header_r(ctl, i);
                click(a, x, y);
            }),
        ),
        Check(
            "rec: second R disarmed it, one undo step",
            Box::new(move |c, _| {
                one(&h9, c, "Disarm Track")?;
                let armed = c.project().tracks.iter().any(|t| t.kind == TrackKind::Instrument && t.arm);
                (!armed).then_some(()).ok_or("still armed".into())
            }),
        ),
        DoC(
            "rec: re-select track 1, click the inspector In field",
            Box::new(|a, ctl| {
                let sy = ctl.borrow().view.scroll_y as f32;
                click(a, tracks_x() + 37.35, track0_y() + 10.0 - sy);
                click(a, insp_in().0, insp_in().1);
            }),
        ),
        Check(
            "rec: In popup open, \"None\" first and checked, device inputs listed (or the no-device hint)",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let items = s.get_input_menu_items();
                let rows: Vec<_> = (0..slint::Model::row_count(&items)).filter_map(|i| slint::Model::row_data(&items, i)).collect();
                let first = rows.first().ok_or("empty popup")?;
                let want = match c.current_input_device() {
                    Ok(Some(d)) => crate::recording::input_choices(Some(&d)).len(),
                    _ => 1,
                };
                let entries = rows.iter().filter(|r| !r.hint).count();
                let hint_ok = entries > 1 || rows.iter().any(|r| r.hint);
                (s.get_input_menu_open() && first.label == "None" && first.checked && !first.hint && entries == want && hint_ok)
                    .then_some(())
                    .ok_or(format!(
                        "open {} rows {:?}",
                        s.get_input_menu_open(),
                        rows.iter().map(|r| r.label.to_string()).collect::<Vec<_>>()
                    ))
            }),
        ),
        Do("rec: click \"None\" in the popup", Box::new(|a| click(a, in_row0().0, in_row0().1))),
        Check(
            "rec: popup closed; choosing the current entry made no undo step",
            Box::new(move |c, a| {
                (!a.global::<Studio>().get_input_menu_open()
                    && c.doc.history_labels().len() == h10.get()
                    && c.project().tracks[0].input.is_none())
                .then_some(())
                .ok_or("popup open or project changed".into())
            }),
        ),
        DoC(
            "rec: pick a device input in the popup, or (COMMAND PATH: no device inputs are listed in the self-test) SetTrackInput Input 1 (Mono)",
            Box::new(|a, ctl| {
                click(a, insp_in().0, insp_in().1);
                let real = ctl.borrow().rec.input_menu.as_ref().is_some_and(|m| m.len() > 1);
                if real {
                    click(a, in_row0().0, in_row0().1 + crate::recording::IN_ROW);
                } else {
                    key(a, Key::Escape, false, false);
                    let mut c = ctl.borrow_mut();
                    let t = c.project().tracks[0].id;
                    c.set_track_input(t, Some(dstudio_core::InputSource { channel: 0, stereo: false }));
                }
            }),
        ),
        Check(
            "rec: track 1 input = Input 1 (Mono) (SetTrackInput), one undo step, In field shows it",
            Box::new(move |c, a| {
                one(&h11, c, "Input Change")?;
                let s = a.global::<Studio>();
                (c.project().tracks[0].input == Some(dstudio_core::InputSource { channel: 0, stereo: false })
                    && s.get_sel_input_text() == "Input 1 (Mono)"
                    && !s.get_input_menu_open())
                .then_some(())
                .ok_or(format!("input {:?} text {}", c.project().tracks[0].input, s.get_sel_input_text()))
            }),
        ),
        // ---------------- settings ----------------
        Do("settings: Cmd+, (app.settings)", Box::new(|a| key(a, ",", true, false))),
        Check(
            "settings: open on Audio with output/input/mute/sample-rate/buffer controls; 8 sidebar pages",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let pages: Vec<String> = (0..slint::Model::row_count(&s.get_settings_pages()))
                    .filter_map(|i| slint::Model::row_data(&s.get_settings_pages(), i))
                    .map(|p| p.to_string())
                    .collect();
                let ok = c.settings.open
                    && s.get_settings_open()
                    && s.get_settings_page() == 1
                    && pages == crate::settings::PAGES
                    && !s.get_set_output_text().is_empty()
                    && s.get_set_input_text() == "None"
                    && s.get_set_rate_text().ends_with("kHz")
                    && !s.get_set_buffer_text().is_empty()
                    && !s.get_set_input_muted();
                ok.then_some(()).ok_or(format!(
                    "open {} page {} out {:?} in {:?} rate {:?}",
                    s.get_settings_open(),
                    s.get_settings_page(),
                    s.get_set_output_text(),
                    s.get_set_input_text(),
                    s.get_set_rate_text()
                ))
            }),
        ),
        Do("settings: click the Buffer size dropdown", Box::new(|a| click(a, set_x() + SIDEBAR_W + 250.0, set_y() + 351.9 + 14.0))),
        Check(
            "settings: buffer list 64..2048 with ms readouts",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let items = s.get_settings_menu_items();
                let labels: Vec<String> = (0..slint::Model::row_count(&items))
                    .filter_map(|i| slint::Model::row_data(&items, i))
                    .map(|r| r.label.to_string())
                    .collect();
                (s.get_settings_menu_open()
                    && labels.len() == 6
                    && labels[0].starts_with("64 samples (")
                    && labels[5].starts_with("2048 samples (")
                    && labels.iter().all(|l| l.ends_with(" ms)")))
                .then_some(())
                .ok_or(format!("{labels:?}"))
            }),
        ),
        Do(
            "settings: Escape (closes the list), press R (blocked while Settings is open), click General",
            Box::new(|a| {
                key(a, Key::Escape, false, false);
                key(a, "r", false, false);
                let (x, y) = settings_row(0);
                click(a, x, y);
            }),
        ),
        Check(
            "settings: list closed, R did nothing, General is a placeholder page",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                (s.get_settings_open()
                    && !s.get_settings_menu_open()
                    && s.get_settings_page() == 0
                    && !c.rec.recording
                    && c.doc.history_labels().len() == h12.get())
                .then_some(())
                .ok_or(format!("open {} menu {} page {}", s.get_settings_open(), s.get_settings_menu_open(), s.get_settings_page()))
            }),
        ),
        Do(
            "settings: click Audio, then Escape",
            Box::new(|a| {
                let (x, y) = settings_row(1);
                click(a, x, y);
                key(a, Key::Escape, false, false);
            }),
        ),
        Check(
            "settings: Escape closed the window",
            Box::new(|c, a| (!c.settings.open && !a.global::<Studio>().get_settings_open()).then_some(()).ok_or("still open".into())),
        ),
        Do("settings: Cmd+, again (Audio page)", Box::new(|a| key(a, ",", true, false))),
        Check(
            "pdc: compensation on by default, latency readout shows the engine report",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let txt = s.get_set_latency_text().to_string();
                let max = c.engine.latency_report().tracks.iter().map(|(_, l)| *l).max().unwrap_or(0);
                let ok_txt = if max == 0 { txt == "Plugin latency: none" } else { txt.contains(&format!("({max} samples)")) };
                (c.engine.delay_compensation_enabled() && s.get_set_pdc_on() && ok_txt).then_some(()).ok_or(format!(
                    "enabled {} ui {} text {txt:?} max {max}",
                    c.engine.delay_compensation_enabled(),
                    s.get_set_pdc_on()
                ))
            }),
        ),
        Do(
            "pdc: click the Plugin delay compensation switch",
            Box::new(|a| click(a, set_x() + set_w() - 41.0 + 10.25, set_y() + 420.0 + 5.0)),
        ),
        Check(
            "pdc: switched off in the engine, the UI and the (in-memory) preferences",
            Box::new(|c, a| {
                (!c.engine.delay_compensation_enabled() && !a.global::<Studio>().get_set_pdc_on() && c.settings.prefs.audio.pdc_off)
                    .then_some(())
                    .ok_or(format!(
                        "engine {} ui {} pref_off {}",
                        c.engine.delay_compensation_enabled(),
                        a.global::<Studio>().get_set_pdc_on(),
                        c.settings.prefs.audio.pdc_off
                    ))
            }),
        ),
        Do(
            "pdc: click the switch again, then Escape",
            Box::new(|a| {
                click(a, set_x() + set_w() - 41.0 + 10.25, set_y() + 420.0 + 5.0);
                key(a, Key::Escape, false, false);
            }),
        ),
        Check(
            "pdc: back on; Settings closed",
            Box::new(|c, a| {
                (c.engine.delay_compensation_enabled() && !c.settings.prefs.audio.pdc_off && !a.global::<Studio>().get_settings_open())
                    .then_some(())
                    .ok_or("pdc not restored or settings still open".into())
            }),
        ),
        DoC(
            "pdc (offline): add the engine's test latency plugin (4800 frames) to track 1, play 1 s offline",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.engine.device_running() {
                    return; // offline render is refused while the device owns the audio path
                }
                let track = c.project().tracks[0].id;
                let plugin = dstudio_core::PluginRef {
                    format: dstudio_core::PluginFormat::Clap,
                    id: "studio.dstudio.test.latency".into(),
                    path: Some(dstudio_engine::test_plugin_dir().join("DStudioTestLatency.clap").to_string_lossy().into_owned()),
                    name: "DStudio Test Latency".into(),
                    vendor: "DStudio".into(),
                    version: "1.0.0".into(),
                    kind: dstudio_core::PluginKind::Effect,
                };
                c.trust_test_plugin(plugin.clone());
                let mut dev = dstudio_core::Device::new(plugin);
                dev.state = Some(dstudio_core::device::b64::encode(&4800u32.to_le_bytes()));
                c.execute(dstudio_core::Command::AddDevice { track, index: None, device: dev });
                let e = &c.engine;
                let _ = e.seek(0);
                let _ = e.play();
                let mut buf = vec![0f32; 2 * 48_000];
                let _ = e.render_offline(&mut buf);
            }),
        ),
        Check(
            "pdc (offline): L = 4800; audible position and Time readout are 100 ms behind the transport",
            Box::new(|c, a| {
                if c.engine.device_running() {
                    return Ok(());
                }
                let l = c.engine.latency_report().total_frames;
                let pos = c.engine.transport().position;
                let aud = c.engine.audible_position();
                let t = a.global::<Studio>().get_time_text().to_string();
                (l == 4800 && pos == 48_000 && aud == 48_000 - 4800 && t == "00:00.900")
                    .then_some(())
                    .ok_or(format!("L {l} pos {pos} audible {aud} time {t:?} load errors {:?}", c.engine.plugin_load_errors()))
            }),
        ),
        DoC(
            "pdc (offline): Enter (stop), Cmd+Z (remove the plugin)",
            Box::new(|a, ctl| {
                if ctl.borrow().engine.device_running() {
                    return; // nothing was added in device mode; an undo here would revert an unrelated edit
                }
                key(a, Key::Return, false, false);
                key(a, "z", true, false);
            }),
        ),
        Check(
            "pdc (offline): plugin removed by undo, no latency left",
            Box::new(|c, _| {
                if c.engine.device_running() {
                    return Ok(());
                }
                let ok = c.project().tracks[0].devices.iter().all(|d| d.plugin.id != "studio.dstudio.test.latency");
                (ok && c.engine.latency_report().total_frames == 0).then_some(()).ok_or(format!(
                    "devices {:?} L {}",
                    c.project().tracks[0].devices.len(),
                    c.engine.latency_report().total_frames
                ))
            }),
        ),
        // ---------------- recording with injected input (offline only) ----------------
        DoC(
            "rec: Shift+R (arm track 1), click the ruler at bar 2",
            Box::new(|a, ctl| {
                key(a, "R", false, true);
                let x = lane_x() + ctl.borrow().view.x_of(4.0);
                click(a, x, lane_y0() + 6.5);
            }),
        ),
        Check(
            "rec: track 1 armed with Input 1, playhead at beat 4; record history",
            Box::new(move |c, _| {
                rn1.set(c.project().tracks[0].clips.len());
                h13.set(c.doc.history_labels().len());
                ph1.set(c.doc.history_labels().len());
                let at = c.playhead_ticks();
                (c.armed_with_input() == vec![c.project().tracks[0].id] && (at - 4 * PPQ).abs() <= 1)
                    .then_some(())
                    .ok_or(format!("armed {:?} playhead {at}", c.armed_with_input()))
            }),
        ),
        Do("rec: press R (transport.record)", Box::new(|a| key(a, "r", false, false))),
        Check(
            "rec: recording started (engine.start_recording), record button red [needs the engine recording API]",
            Box::new(move |c, a| {
                if !offline(c) {
                    return Ok(()); // --self-test-audio: injected recording runs offline only
                }
                let st = c.engine.recording_state();
                (c.rec.recording && a.global::<Studio>().get_recording() && st.active).then_some(()).ok_or(format!(
                    "not recording: {:?} (engine active {})",
                    status(a),
                    st.active
                ))
            }),
        ),
        Check(
            "rec: rendered 1 s of injected 440 Hz input (render_offline_with_input) [needs the engine recording API]",
            Box::new(|c, _| {
                if !offline(c) || !c.rec.recording {
                    return if offline(c) { Err("not recording".into()) } else { Ok(()) };
                }
                let n = 48_000usize;
                let input: Vec<f32> = (0..n).map(|i| INJ_AMP * (std::f32::consts::TAU * INJ_FREQ * i as f32 / 48_000.0).sin()).collect();
                let mut out = vec![0f32; 2 * n];
                c.engine.render_offline_with_input(&input, 1, &mut out).map_err(|e| e.to_string())
            }),
        ),
        DoC("rec: rebuild the live timeline clips", Box::new(|_, ctl| ctl.borrow_mut().rebuild_vis())),
        Check(
            "rec: live clip on track 1 from recording_state(), ~1 s long, live peaks drawn [needs the engine recording API]",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let v = c.rec.live_vis.first().ok_or("no live clip")?;
                let secs = v.len_beats * 60.0 / c.project().transport.bpm;
                let peak = v.live.as_ref().map(|(p, _)| p.iter().fold(0f32, |m, x| m.max(x[1]))).unwrap_or(0.0);
                (c.rec.live_vis.len() == 1 && v.track_index == 0 && (secs - 1.0).abs() < 0.05 && (peak - INJ_AMP).abs() < 0.05)
                    .then_some(())
                    .ok_or(format!("{} live clips, {secs:.3} s, peak {peak}", c.rec.live_vis.len()))
            }),
        ),
        Do("rec: press R (stop; the take loads on a worker)", Box::new(|a| key(a, "r", false, false))),
        Check(
            "rec: one \"Record\" undo step added a clip at beat 4 on track 1 [needs the engine recording API]",
            Box::new(move |c, _| {
                if !offline(c) {
                    return Ok(());
                }
                one(&h14, c, "Record")?;
                let t = &c.project().tracks[0];
                let clip = t.clips.iter().max_by_key(|cl| cl.id.0).ok_or("no clip")?;
                // Offline the engine reports no device latency, so the take starts at the playhead (±1 ms).
                (t.clips.len() == rn2.get() + 1 && (clip.start - 4 * PPQ).abs() <= 2).then_some(()).ok_or(format!(
                    "{} clips (was {}), newest at {} ticks",
                    t.clips.len(),
                    rn2.get(),
                    clip.start
                ))
            }),
        ),
        Check(
            "rec: the take decodes to the injected signal (440 Hz, -6 dBFS, 1 s) [needs the engine recording API]",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let dir = std::fs::canonicalize(c.recording_dir()).unwrap_or_else(|_| c.recording_dir());
                let p = c.project();
                let (clip, asset) = p.tracks[0]
                    .clips
                    .iter()
                    .filter_map(|cl| p.asset(cl.asset).map(|a| (cl, a)))
                    .find(|(_, a)| std::path::Path::new(&a.absolute_path).starts_with(&dir))
                    .ok_or(format!("no recorded take on track 1 (nothing under {})", dir.display()))?;
                let (rate, ch, s) = crate::wavgen::read_wav(std::path::Path::new(&asset.absolute_path))?;
                let mono: Vec<f32> = s.chunks(ch as usize).map(|f| f[0]).skip(clip.source_offset as usize).collect();
                let secs = mono.len() as f32 / rate as f32;
                let rms = (mono.iter().map(|x| x * x).sum::<f32>() / mono.len().max(1) as f32).sqrt();
                let crossings = mono.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 / secs.max(1e-6);
                let peak = c
                    .engine
                    .peaks(c.asset_map.get(&asset.id).copied().ok_or("asset not loaded")?, 0, 4800, 10)
                    .map_err(|e| e.to_string())?
                    .iter()
                    .fold(0f32, |m, p| m.max(p[1]));
                ((secs - 1.0).abs() < 0.02
                    && (rms - INJ_AMP / 2f32.sqrt()).abs() < 0.02
                    && (crossings - INJ_FREQ).abs() < 3.0
                    && (peak - INJ_AMP).abs() < 0.02)
                    .then_some(())
                    .ok_or(format!("{secs:.3} s, rms {rms:.4}, {crossings:.1} Hz, engine peak {peak:.3}"))
            }),
        ),
        Do(
            "rec: Cmd+Z, Enter",
            Box::new(|a| {
                key(a, "z", true, false);
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "rec: ⌘Z removed the recorded clip and its asset [needs the engine recording API]",
            Box::new(move |c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let t = &c.project().tracks[0];
                (t.clips.len() == rn3.get() && c.doc.history_labels().len() == ph2.get() && c.doc.undo_label() != Some("Record"))
                    .then_some(())
                    .ok_or(format!("{} clips, undo {:?}", t.clips.len(), c.doc.undo_label()))
            }),
        ),
    ];
    v.extend(midi_recording_steps());
    v.extend(count_in_steps());
    v.extend(loop_take_steps());
    v
}

/// Takes from a looped recording: record track 1 three and a half times round a 2 s loop with a
/// louder signal each pass, then check the clip covers the loop, plays the last whole pass and
/// lists every pass under Takes, and that picking Take 1 plays the first pass. Offline only.
fn loop_take_steps() -> Vec<Step> {
    use Step::*;
    const LOOP: i64 = 96_000; // beats 4..8 at 120 bpm, 48 kHz
    const AMPS: [f32; 4] = [0.2, 0.4, 0.6, 0.8];
    fn offline(c: &Controller) -> bool {
        !c.engine.device_running()
    }
    fn take_clip(c: &Controller) -> Option<&dstudio_core::Clip> {
        c.project().tracks[0].clips.iter().find(|cl| !cl.takes.is_empty())
    }
    /// RMS of what clip `cl` plays from its file.
    fn played_rms(c: &Controller, cl: &dstudio_core::Clip) -> Result<f32, String> {
        let a = c.project().asset(cl.asset).ok_or("no asset")?;
        let (_, ch, s) = crate::wavgen::read_wav(std::path::Path::new(&a.absolute_path))?;
        let mono: Vec<f32> = s.chunks(ch as usize).map(|f| f[0]).skip(cl.source_offset as usize).take(cl.source_length as usize).collect();
        Ok((mono.iter().map(|x| x * x).sum::<f32>() / mono.len().max(1) as f32).sqrt())
    }
    fn menu_row(a: &AppWindow, label: &str) -> Option<(f32, f32)> {
        let s = a.global::<Studio>();
        let items = s.get_menu_items();
        (0..slint::Model::row_count(&items))
            .filter_map(|i| slint::Model::row_data(&items, i))
            .find(|m| m.label == label && m.enabled)
            .map(|m| (s.get_menu_x() + 40.0, s.get_menu_y() + m.y + crate::clip_editor::clipedit::MENU_ROW / 2.0))
    }
    fn sub_rows(a: &AppWindow) -> Vec<(String, String)> {
        let items = a.global::<Studio>().get_sub_items();
        (0..slint::Model::row_count(&items))
            .filter_map(|i| slint::Model::row_data(&items, i))
            .map(|m| (m.label.to_string(), m.shortcut.to_string()))
            .collect()
    }
    fn sub_row(a: &AppWindow, label: &str) -> Option<(f32, f32)> {
        let s = a.global::<Studio>();
        let items = s.get_sub_items();
        (0..slint::Model::row_count(&items)).filter_map(|i| slint::Model::row_data(&items, i)).find(|m| m.label == label).map(|m| {
            (
                s.get_menu_x() + crate::clip_editor::clipedit::MENU_W - 4.0 + 40.0,
                s.get_menu_y() + s.get_sub_y() + m.y + crate::clip_editor::clipedit::MENU_ROW / 2.0,
            )
        })
    }
    /// The body of the lane of `take` at `beat`, in the window.
    fn take_xy(ctl: &Ctl, take: usize, beat: f64) -> Option<(f32, f32)> {
        let c = ctl.borrow();
        let (_, y, _, h) = c.takes.vis.iter().find(|t| t.take == take)?.rect(&c.view);
        Some((lane_x() + c.view.x_of(beat), lane_y0() + y + h / 2.0))
    }
    /// Scrolls until the lane of `take` is on screen (a short window hides it).
    fn show_take(ctl: &Ctl, take: usize) {
        let mut c = ctl.borrow_mut();
        let Some((_, y, _, h)) = c.takes.vis.iter().find(|t| t.take == take).map(|t| t.rect(&c.view)) else { return };
        let by = (y + h - c.view.pinned_top()).max(0.0) + (y - c.view.tracks_top()).min(0.0);
        c.view.scroll_y += f64::from(by);
        c.ui_dirty = true;
    }
    /// What a clip plays: (frames from its start, take) at each change.
    fn played(cl: &dstudio_core::Clip) -> Vec<(u64, usize)> {
        cl.take_parts().iter().map(|&(from, _, take)| (from - cl.source_offset, take)).collect()
    }
    let hist = Rc::new(Cell::new(0usize));
    let (h1, h2) = (hist.clone(), hist.clone());
    vec![
        DoC(
            "takes: loop beats 4 to 8, track 1 armed on Input 1, playhead at beat 4",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) {
                    return;
                }
                h1.set(c.doc.history_labels().len());
                let t = c.project().tracks[0].id;
                c.execute(dstudio_core::Command::SetLoop { enabled: true, start: 4 * PPQ, end: 8 * PPQ });
                c.set_track_input(t, Some(dstudio_core::InputSource { channel: 0, stereo: false }));
                if !c.project().tracks[0].arm {
                    c.execute(dstudio_core::Command::SetTrackArm { track: t, arm: true });
                }
                c.seek_beats(4.0);
            }),
        ),
        Do("takes: press R", Box::new(|a| key(a, "r", false, false))),
        DoC(
            "takes: play 3.5 times round the loop, each pass louder",
            Box::new(|_, ctl| {
                {
                    let c = ctl.borrow();
                    if !offline(&c) || !c.rec.recording {
                        return;
                    }
                    let n = (LOOP * 7 / 2) as usize;
                    let input: Vec<f32> =
                        (0..n).map(|i| AMPS[i / LOOP as usize] * (std::f32::consts::TAU * INJ_FREQ * i as f32 / 48_000.0).sin()).collect();
                    // In blocks, with a pause after each, so the recorder's disk writer keeps
                    // up with the 2 s ring on slow machines (rendering is faster than real time).
                    const BLOCK: usize = 24_000;
                    let mut out = vec![0f32; 2 * BLOCK];
                    for chunk in input.chunks(BLOCK) {
                        let _ = c.engine.render_offline_with_input(chunk, 1, &mut out[..2 * chunk.len()]);
                        std::thread::sleep(std::time::Duration::from_millis(30));
                    }
                }
                let mut c = ctl.borrow_mut();
                c.midi_tick();
                c.ui_dirty = true;
            }),
        ),
        Check(
            "takes: the third pass is drawn over the loop and the fourth over half of it, from its start",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let shown: Vec<_> = c.rec.live_vis.iter().map(|v| (v.start_beats, v.len_beats.round())).collect();
                let named = c.rec.live_vis.iter().filter(|v| v.name == "Take 3").count();
                (named == 1 && shown == [(4.0, 4.0), (4.0, 2.0)]).then_some(()).ok_or(format!("{shown:?}, {named} named"))
            }),
        ),
        Do("takes: press R (stop)", Box::new(|a| key(a, "r", false, false))),
        Check(
            "takes: one Record step; the clip covers the loop, plays the third pass and has three takes",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let cl = take_clip(c).ok_or(format!("no clip with takes; undo {:?}", c.doc.undo_label()))?;
                let len = c.project().clip_length_ticks(cl);
                let rms = played_rms(c, cl)?;
                // The last message, not what the status line shows now: it shows this one for 3 s,
                // and a frame can take longer than that on a slow machine.
                let status = c.feedback.recent.back().cloned().unwrap_or_default();
                (c.doc.undo_label() == Some("Record")
                    && (cl.start - 4 * PPQ).abs() <= 2
                    && (len - 4 * PPQ).abs() <= 2
                    && cl.takes.len() == 3
                    && cl.current_take() == Some(2)
                    && (rms - AMPS[2] / 2f32.sqrt()).abs() < 0.02
                    && status.contains("3 loop takes"))
                .then_some(())
                .ok_or(format!(
                    "start {} len {len} takes {:?} current {:?} rms {rms:.3} status {status:?}",
                    cl.start,
                    cl.takes,
                    cl.current_take()
                ))
            }),
        ),
        DoC(
            "takes: open the clip's menu",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(id) = take_clip(&c).map(|cl| cl.id) else { return };
                let win = c.devices.win;
                c.open_clip_menu(id, 500.0, 300.0, win);
            }),
        ),
        Do(
            "takes: click Takes",
            Box::new(|a| {
                if let Some((x, y)) = menu_row(a, "Takes") {
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "takes: the submenu lists Take 1 to Take 3 with Take 3 ticked",
            Box::new(|c, a| {
                if !offline(c) {
                    return Ok(());
                }
                let rows = sub_rows(a);
                let want = [("Take 1", ""), ("Take 2", ""), ("Take 3", "✓")];
                (a.global::<Studio>().get_sub_open() && rows.iter().map(|(l, k)| (l.as_str(), k.as_str())).eq(want.iter().copied()))
                    .then_some(())
                    .ok_or(format!("sub open {} rows {rows:?}", a.global::<Studio>().get_sub_open()))
            }),
        ),
        Do(
            "takes: pick Take 1",
            Box::new(|a| {
                if let Some((x, y)) = sub_row(a, "Take 1") {
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "takes: the clip plays the first pass, one Choose Take step, the name shows Take 1",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let cl = take_clip(c).ok_or("no clip with takes")?;
                let rms = played_rms(c, cl)?;
                let i = c.clip_ids.iter().position(|&k| k == cl.id).ok_or("clip not drawn")?;
                let name = &c.clip_vis[i].name;
                (cl.current_take() == Some(0)
                    && c.doc.undo_label() == Some("Choose Take")
                    && (rms - AMPS[0] / 2f32.sqrt()).abs() < 0.02
                    && name.ends_with("Take 1")
                    && !c.menu.open)
                    .then_some(())
                    .ok_or(format!("current {:?} undo {:?} rms {rms:.3} name {name:?}", cl.current_take(), c.doc.undo_label()))
            }),
        ),
        Check(
            "takes: the folder opened by itself, a lane per take in the track's row, the newest on top and Take 1 lit",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let lanes: Vec<(usize, bool)> = c.takes.vis.iter().map(|t| (t.take, !t.used.is_empty())).collect();
                (lanes == [(2, false), (1, false), (0, true)] && c.view.pitch(0) > c.view.own_pitch(0) + 200.0)
                    .then_some(())
                    .ok_or(format!("lanes {lanes:?} track {} high", c.view.pitch(0)))
            }),
        ),
        DoC(
            "takes: click the triangle in the clip's title",
            Box::new(|a, ctl| {
                let at = {
                    let c = ctl.borrow();
                    let i = take_clip(&c).and_then(|cl| c.clip_ids.iter().position(|&k| k == cl.id));
                    i.map(|i| c.clip_vis[i].rect(&c.view))
                };
                if let Some((x, y, ..)) = at {
                    click(a, lane_x() + x + 8.0, lane_y0() + y + 8.0);
                }
            }),
        ),
        Check(
            "takes: the folder is closed",
            Box::new(|c, _| {
                (!offline(c) || (c.takes.vis.is_empty() && c.view.pitch(0) == c.view.own_pitch(0)))
                    .then_some(())
                    .ok_or(format!("{} lanes", c.takes.vis.len()))
            }),
        ),
        DoC(
            "takes: open it again",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some(id) = take_clip(&c).map(|cl| cl.id) {
                    c.toggle_take_lanes(id);
                }
            }),
        ),
        DoC("takes: scroll Take 3 into view", Box::new(|_, ctl| show_take(ctl, 2))),
        DoC(
            "takes: drag over Take 3 from beat 6 to 7",
            Box::new(|a, ctl| {
                if let (Some((x0, y)), Some((x1, _))) = (take_xy(ctl, 2, 6.0), take_xy(ctl, 2, 7.0)) {
                    drag(a, x0, y, x1, y);
                }
            }),
        ),
        Check(
            "takes: the clip plays take 3 there, from its own copy, one Comp Takes step",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let cl = take_clip(c).ok_or("no clip with takes")?;
                let copied = cl.copy_key().is_some_and(|k| c.asset_copies.contains_key(&k));
                (played(cl) == [(0, 0), (48_000, 2), (72_000, 0)] && copied && c.doc.undo_label() == Some("Comp Takes"))
                    .then_some(())
                    .ok_or(format!("{:?} copied {copied} undo {:?}", played(cl), c.doc.undo_label()))
            }),
        ),
        DoC("takes: scroll Take 2 into view", Box::new(|_, ctl| show_take(ctl, 1))),
        DoC(
            "takes: click Take 2 before the first boundary",
            Box::new(|a, ctl| {
                if let Some((x, y)) = take_xy(ctl, 1, 4.6) {
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "takes: take 2 plays up to the boundary",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let got = played(take_clip(c).ok_or("no clip with takes")?);
                (got == [(0, 1), (48_000, 2), (72_000, 0)]).then_some(()).ok_or(format!("{got:?}"))
            }),
        ),
        DoC("takes: scroll Take 3 into view again", Box::new(|_, ctl| show_take(ctl, 2))),
        DoC(
            "takes: right-click Take 3, Delete Take 3",
            Box::new(|a, ctl| {
                if let Some((x, y)) = take_xy(ctl, 2, 5.0) {
                    right_click(a, x, y);
                }
            }),
        ),
        Do(
            "takes: pick Delete Take 3",
            Box::new(|a| {
                if let Some((x, y)) = menu_row(a, "Delete Take 3") {
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "takes: two takes are left, and the clip's own plays where the third did",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let cl = take_clip(c).ok_or("no clip with takes")?;
                (cl.takes.len() == 2 && played(cl) == [(0, 1), (48_000, 0)] && c.takes.vis.len() == 2).then_some(()).ok_or(format!(
                    "{:?} of {:?}, {} lanes",
                    played(cl),
                    cl.takes,
                    c.takes.vis.len()
                ))
            }),
        ),
        DoC(
            "takes: click the name of Take 2",
            Box::new(|a, ctl| {
                if let Some((x, y)) = take_xy(ctl, 1, 5.0) {
                    click(a, x, y - crate::takes::TAKE_PITCH / 2.0 + 8.0);
                }
            }),
        ),
        Check(
            "takes: take 2 plays all through",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let cl = take_clip(c).ok_or("no clip with takes")?;
                (played(cl) == [(0, 1)] && cl.comp.is_empty()).then_some(()).ok_or(format!("{:?}", played(cl)))
            }),
        ),
        DoC(
            "takes: undo back to before the recording, loop off, disarm",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) {
                    return;
                }
                while c.doc.history_labels().len() > h2.get() && c.doc.undo_label().is_some() {
                    c.undo();
                }
                let _ = c.engine.stop();
            }),
        ),
        Check(
            "takes: the clip, the loop and the arm are undone",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                (take_clip(c).is_none() && !c.project().transport.loop_enabled && !c.project().tracks[0].arm).then_some(()).ok_or(format!(
                    "takes clip {} loop {} arm {}",
                    take_clip(c).is_some(),
                    c.project().transport.loop_enabled,
                    c.project().tracks[0].arm
                ))
            }),
        ),
    ]
}

/// MIDI recording (spec 003): arm the Instrument track, play injected notes during a
/// pass, stop: one "Record" step adds a MIDI clip with those notes; undo removes it.
/// Offline only (injected MIDI is rendered with `render_offline`).
fn midi_recording_steps() -> Vec<Step> {
    use Step::*;
    let before = Rc::new(Cell::new(usize::MAX)); // instrument track clip count, history length
    let hist = Rc::new(Cell::new(0usize));
    let (b1, b2, b3, h1, h2) = (before.clone(), before.clone(), before.clone(), hist.clone(), hist.clone());
    fn offline(c: &Controller) -> bool {
        !c.engine.device_running()
    }
    fn inst(c: &Controller) -> Option<&dstudio_core::Track> {
        c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument)
    }
    fn render(c: &Controller, frames: usize) -> Result<(), String> {
        let mut out = vec![0f32; 2 * frames];
        c.engine.render_offline(&mut out).map_err(|e| e.to_string())
    }
    let peak = Rc::new(Cell::new(-1f32));
    let (pk1, pk2) = (peak.clone(), peak.clone());
    vec![
        DoC(
            "midi play: with no track armed, select the Instrument track and play a key",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) {
                    return;
                }
                let audio = c.project().tracks[0].id;
                if c.project().tracks[0].arm {
                    c.toggle_arm(audio);
                }
                let Some((t, quiet)) = inst(&c).map(|t| (t.id, !t.arm && !t.monitor)) else { return };
                if !quiet {
                    return;
                }
                c.select_track(t);
                c.midi_tick();
                let _ = c.engine.midi_inject(0x90, 60, 110);
                let mut out = vec![0f32; 2 * 8192];
                let ok = c.engine.render_offline(&mut out).is_ok();
                let _ = c.engine.midi_inject(0x80, 60, 0);
                let _ = render(&c, 512);
                if ok {
                    pk1.set(out.iter().fold(0f32, |m, v| m.max(v.abs())));
                }
            }),
        ),
        Check(
            "midi play: the selected track is armed, so it plays the keyboard",
            Box::new(move |c, _| {
                if !offline(c) || pk2.get() < 0.0 {
                    return Ok(());
                }
                // A played note peaks far above -60 dBFS.
                (pk2.get() > 1e-3).then_some(()).ok_or(format!("peak {}", pk2.get()))
            }),
        ),
        DoC(
            "midi rec: arm the Instrument track, playhead at beat 4",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some(t) = inst(&c).map(|t| t.id) {
                    c.toggle_arm(t);
                    c.select_track(t);
                }
                c.seek_beats(4.0);
                c.midi_tick();
            }),
        ),
        Check(
            "midi rec: only the Instrument track is armed, record button ready",
            Box::new(move |c, a| {
                let t = inst(c).ok_or("no instrument track")?;
                b1.set(t.midi_clips.len());
                h1.set(c.doc.history_labels().len());
                (c.armed_with_input().is_empty() && c.armed_midi() == vec![t.id] && a.global::<Studio>().get_record_ready())
                    .then_some(())
                    .ok_or(format!("armed audio {:?}, midi {:?}", c.armed_with_input(), c.armed_midi()))
            }),
        ),
        Do("midi rec: press R (transport.record)", Box::new(|a| key(a, "r", false, false))),
        Check(
            "midi rec: recording a MIDI-only pass (transport playing, no audio takes)",
            Box::new(|c, a| {
                if !offline(c) {
                    return Ok(());
                }
                (c.rec.recording
                    && !c.rec.audio
                    && c.midi_in.pass.is_some()
                    && c.engine.transport().playing
                    && a.global::<Studio>().get_recording())
                .then_some(())
                .ok_or(format!("recording {} audio {} status {:?}", c.rec.recording, c.rec.audio, a.global::<Studio>().get_status_text()))
            }),
        ),
        DoC(
            "midi rec: play C4 for a beat, then E4 held until stop (injected MIDI, 1 s rendered)",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) || !c.rec.recording {
                    return;
                }
                let _ = c.engine.midi_inject(0x90, 60, 100);
                let _ = render(&c, 24_000);
                let _ = c.engine.midi_inject(0x80, 60, 0);
                let _ = c.engine.midi_inject(0x90, 64, 90);
                let _ = render(&c, 24_000);
                c.midi_tick();
                c.rebuild_vis();
            }),
        ),
        Check(
            "midi rec: a red \"Recording\" clip with both notes grows on the Instrument track",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let ti = c.project().tracks.iter().position(|t| t.kind == TrackKind::Instrument).ok_or("no instrument track")?;
                let v = c.rec.live_vis.iter().find(|v| v.track_index == ti).ok_or("no live MIDI clip")?;
                let notes = v.midi.as_ref().map(|m| m.len()).unwrap_or(0);
                (v.name == "Recording" && notes == 2 && (v.start_beats - 4.0).abs() < 1e-6 && (v.len_beats - 2.0).abs() < 0.01)
                    .then_some(())
                    .ok_or(format!("{notes} notes, start {} len {}", v.start_beats, v.len_beats))
            }),
        ),
        DoC(
            "midi rec: try to disarm the Instrument track (R) while recording",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) || !c.rec.recording {
                    return;
                }
                if let Some(t) = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).map(|t| t.id) {
                    c.toggle_arm(t);
                }
            }),
        ),
        Check(
            "midi rec: R leaves the Instrument track armed during the pass",
            Box::new(|c, _| {
                if !offline(c) || !c.rec.recording {
                    return Ok(());
                }
                let t = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).ok_or("no instrument track")?;
                t.arm.then_some(()).ok_or("disarmed during the pass".into())
            }),
        ),
        DoC(
            "midi rec: try to undo the Instrument track's arm while recording",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if offline(&c) && c.rec.recording {
                    c.undo();
                }
            }),
        ),
        Check(
            "midi rec: undo waits, the Instrument track stays armed until the pass stops",
            Box::new(|c, _| {
                if !offline(c) || !c.rec.recording {
                    return Ok(());
                }
                let t = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).ok_or("no instrument track")?;
                (t.arm && c.doc.undo_label().is_some()).then_some(()).ok_or(format!("arm {} undo {:?}", t.arm, c.doc.undo_label()))
            }),
        ),
        Do("midi rec: press R (stop)", Box::new(|a| key(a, "r", false, false))),
        Check(
            "midi rec: one \"Record\" undo step added a 1-bar MIDI clip at bar 2 with C4 and E4",
            Box::new(move |c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let t = inst(c).ok_or("no instrument track")?;
                let n = c.doc.history_labels().len();
                if n != h2.get() + 1 || c.doc.undo_label() != Some("Record") {
                    return Err(format!("history {} -> {n}, last {:?}", h2.get(), c.doc.undo_label()));
                }
                let clip = t.midi_clips.iter().max_by_key(|cl| cl.id.0).ok_or("no clip")?;
                let got: Vec<_> = clip.notes.iter().map(|n| (n.pitch, n.start, n.length, n.velocity)).collect();
                (t.midi_clips.len() == b2.get() + 1
                    && clip.start == 4 * PPQ
                    && clip.length == 4 * PPQ
                    && clip.name.starts_with("MIDI Recording ")
                    && got == vec![(60, 0, PPQ, 100), (64, PPQ, PPQ, 90)])
                .then_some(())
                .ok_or(format!(
                    "{} clips (was {}), newest at {} len {} notes {got:?}",
                    t.midi_clips.len(),
                    b2.get(),
                    clip.start,
                    clip.length
                ))
            }),
        ),
        Do("midi rec: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "midi rec: ⌘Z removed the recorded MIDI clip",
            Box::new(move |c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let t = inst(c).ok_or("no instrument track")?;
                (t.midi_clips.len() == b3.get() && c.doc.undo_label() != Some("Record")).then_some(()).ok_or(format!(
                    "{} clips, undo {:?}",
                    t.midi_clips.len(),
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "midi rec: stop the transport, disarm the Instrument track",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let _ = c.engine.stop();
                if let Some(t) = inst(&c).filter(|t| t.arm).map(|t| t.id) {
                    c.toggle_arm(t);
                }
            }),
        ),
    ]
}

/// Count-in (src/count_in.rs): the record button's options, one bar of click before a MIDI pass,
/// and the notes played during the count-in left out of the take.
fn count_in_steps() -> Vec<Step> {
    use Step::*;
    fn offline(c: &Controller) -> bool {
        !c.engine.device_running()
    }
    fn inst(c: &Controller) -> Option<&dstudio_core::Track> {
        c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument)
    }
    fn render(c: &Controller, frames: usize) {
        let mut out = vec![0f32; 2 * frames];
        let _ = c.engine.render_offline(&mut out);
    }
    // Record options: they open 14 left of the record button's centre, at y 77.
    fn option(x: f32, y: f32) -> (f32, f32) {
        (record_btn().0 - 14.0 + x, 77.0 + y)
    }
    let clips = Rc::new(Cell::new(0usize));
    let (k1, k2) = (clips.clone(), clips.clone());
    let steps = Rc::new(Cell::new(0usize));
    let (k3, k4) = (steps.clone(), steps.clone());
    fn midi_folder(c: &Controller) -> Option<&dstudio_core::MidiClip> {
        inst(c)?.midi_clips.iter().find(|m| m.take_choice().is_some())
    }
    fn pitches(notes: &[dstudio_core::Note]) -> Vec<u8> {
        notes.iter().map(|n| n.pitch).collect()
    }
    vec![
        Do("count-in: right-click the record button", Box::new(|a| right_click(a, record_btn().0, record_btn().1))),
        Check(
            "count-in: the record options show no count-in and Overdub",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let got = (c.rec.options, s.get_record_options_open(), s.get_count_in_bars(), s.get_midi_record_replace());
                (got == (true, true, 0, false)).then_some(()).ok_or(format!("{got:?}"))
            }),
        ),
        Do(
            "count-in: choose 1 bar, then click outside",
            Box::new(|a| {
                let (x, y) = option(85.0, 38.0);
                click(a, x, y);
                click(a, x + 200.0, y + 200.0);
            }),
        ),
        DoC(
            "count-in: arm the Instrument track, metronome off, playhead at beat 8",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.metronome_on {
                    c.toggle_metronome();
                }
                if let Some((t, armed, n)) = inst(&c).map(|t| (t.id, t.arm, t.midi_clips.len())) {
                    if !armed {
                        c.toggle_arm(t);
                    }
                    c.select_track(t);
                    k1.set(n);
                }
                let _ = c.engine.stop();
                c.seek_beats(8.0);
                c.midi_tick();
            }),
        ),
        Check(
            "count-in: set to 1 bar and saved in the preferences, options closed",
            Box::new(|c, _| {
                (c.count_in_bars() == 1 && c.settings.prefs.count_in_bars == 1 && !c.rec.options).then_some(()).ok_or(format!(
                    "bars {} open {}",
                    c.count_in_bars(),
                    c.rec.options
                ))
            }),
        ),
        Do("count-in: press R", Box::new(|a| key(a, "r", false, false))),
        Check(
            "count-in: counting in from beat 4 (a bar early), clicking with the metronome off",
            Box::new(|c, a| {
                if !offline(c) {
                    return Ok(());
                }
                let beat = 24_000; // 120 bpm at 48 kHz
                let pos = c.engine.transport().position;
                (c.counting_in()
                    && c.rec.recording
                    && c.rec.count_in == Some(8 * beat)
                    && (pos - 4 * beat).abs() < 2 * 4096
                    && !c.metronome_on
                    && a.global::<Studio>().get_counting_in())
                .then_some(())
                .ok_or(format!("counting {} punch {:?} pos {pos}", c.counting_in(), c.rec.count_in))
            }),
        ),
        DoC(
            "count-in: play D4 during the count-in, then render past the punch-in point and play G4",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) || !c.rec.recording {
                    return;
                }
                let _ = c.engine.midi_inject(0x90, 62, 100);
                render(&c, 24_000);
                let _ = c.engine.midi_inject(0x80, 62, 0);
                c.midi_tick();
                render(&c, 3 * 24_000);
                c.midi_tick();
                let _ = c.engine.midi_inject(0x90, 67, 90);
                render(&c, 24_000);
                let _ = c.engine.midi_inject(0x80, 67, 0);
                render(&c, 1_000);
                c.midi_tick();
            }),
        ),
        Check(
            "count-in: past the punch-in point the click stops and the pass records",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                (!c.counting_in() && c.rec.recording).then_some(()).ok_or(format!("counting {}", c.counting_in()))
            }),
        ),
        Do("count-in: press R (stop)", Box::new(|a| key(a, "r", false, false))),
        Check(
            "count-in: the take starts at bar 3 and holds G4 only (D4 was in the count-in)",
            Box::new(move |c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let t = inst(c).ok_or("no instrument track")?;
                let clip = t.midi_clips.iter().max_by_key(|cl| cl.id.0).ok_or("no clip")?;
                let got: Vec<_> = clip.notes.iter().map(|n| (n.pitch, n.start)).collect();
                (t.midi_clips.len() == k2.get() + 1 && clip.start == 8 * PPQ && got.len() == 1 && got[0].0 == 67)
                    .then_some(())
                    .ok_or(format!("{} clips (was {}), newest at {} notes {got:?}", t.midi_clips.len(), k2.get(), clip.start))
            }),
        ),
        DoC(
            "count-in: undo the take, count-in off, stop, disarm",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.doc.undo_label() == Some("Record") {
                    c.undo();
                }
                c.set_count_in_bars(0);
                let _ = c.engine.stop();
                if let Some(t) = inst(&c).filter(|t| t.arm).map(|t| t.id) {
                    c.toggle_arm(t);
                }
            }),
        ),
        DoC(
            "midi takes: loop beats 8 to 12, replacing, the Instrument track armed",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) {
                    return;
                }
                k3.set(c.doc.history_labels().len());
                c.settings.prefs.midi_record = RecordMode::Replace;
                c.execute(dstudio_core::Command::SetLoop { enabled: true, start: 8 * PPQ, end: 12 * PPQ });
                if let Some(t) = inst(&c).filter(|t| !t.arm).map(|t| t.id) {
                    c.toggle_arm(t);
                }
                c.seek_beats(8.0);
            }),
        ),
        Do("midi takes: press R", Box::new(|a| key(a, "r", false, false))),
        DoC(
            "midi takes: 2.5 times round, a note in each: beat 2, beat 3, beat 1",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) || !c.rec.recording {
                    return;
                }
                for beat in 0..10 {
                    let pitch = [(1, 60u8), (6, 62), (8, 64)].iter().find(|n| n.0 == beat).map(|n| n.1);
                    if let Some(p) = pitch {
                        let _ = c.engine.midi_inject(0x90, p, 100);
                    }
                    render(&c, 23_000);
                    if let Some(p) = pitch {
                        let _ = c.engine.midi_inject(0x80, p, 0);
                    }
                    render(&c, 1_000);
                    c.midi_tick();
                }
                c.ui_dirty = true;
            }),
        ),
        Do("midi takes: press R (stop)", Box::new(|a| key(a, "r", false, false))),
        Check(
            "midi takes: a take for each round in open lanes, counted in the title; the last whole round plays",
            Box::new(|c, a| {
                if !offline(c) {
                    return Ok(());
                }
                let clip = midi_folder(c).ok_or("no clip with takes")?;
                let takes = clip.takes.as_ref().map_or(Vec::new(), |t| t.all.iter().map(|n| pitches(n)).collect());
                let counted = a.global::<Studio>().get_clip_labels().iter().any(|l| l.takes == 3);
                let mut dl = crate::gpu::DrawList::default();
                crate::timeline::build(&mut dl, &c.scene(1.0));
                let drawn = c.takes.vis.iter().any(|t| {
                    let ((x, y, w, h), note) = (t.rect(&c.view), t.look.midi.as_ref().and_then(|n| n.first()));
                    let at = |r: &[f32; 4], n: &[f32; 4]| (r[0] - x - n[0] * w).abs() < 1.0 && r[1] > y && r[1] < y + h && r[3] <= 3.0;
                    note.is_some_and(|n| dl.base.iter().any(|r| at(&r.rect, n)))
                });
                (takes == [vec![60], vec![62], vec![64]]
                    && pitches(&clip.notes) == [62]
                    && (clip.start, clip.length) == (8 * PPQ, 4 * PPQ)
                    && c.takes.vis.len() == 3
                    && counted
                    && drawn)
                    .then_some(())
                    .ok_or(format!(
                        "takes {takes:?} plays {:?} lanes {} counted {counted} drawn {drawn}",
                        pitches(&clip.notes),
                        c.takes.vis.len()
                    ))
            }),
        ),
        DoC(
            "midi takes: drag over Take 1 from beat 8 to 10",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some((_, y, _, h)) = c.takes.vis.iter().find(|t| t.take == 0).map(|t| t.rect(&c.view)) else { return };
                // Straight to the lanes: the lowest lane is below a short window.
                c.view.scroll_y += f64::from((y + h - c.view.pinned_top()).max(0.0));
                let y = c.takes.vis.iter().find(|t| t.take == 0).map_or(0.0, |t| t.rect(&c.view).1) + h / 2.0;
                let (x0, x1) = (c.view.x_of(8.0), c.view.x_of(10.0));
                for (kind, x) in [(0, x0), (1, (x0 + x1) / 2.0), (1, x1), (2, x1)] {
                    c.takes_pointer(kind, x, y);
                }
            }),
        ),
        Check(
            "midi takes: take 1 plays there, in one Comp Takes step",
            Box::new(|c, _| {
                if !offline(c) {
                    return Ok(());
                }
                let clip = midi_folder(c).ok_or("no clip with takes")?;
                (pitches(&clip.notes) == [60, 62] && c.doc.undo_label() == Some("Comp Takes")).then_some(()).ok_or(format!(
                    "{:?} undo {:?}",
                    pitches(&clip.notes),
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "midi takes: undo it all, overdubbing again, stop",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if !offline(&c) {
                    return;
                }
                while c.doc.history_labels().len() > k4.get() && c.doc.undo_label().is_some() {
                    c.undo();
                }
                c.view.scroll_y = 0.0;
                c.settings.prefs.midi_record = RecordMode::default();
                let _ = c.engine.stop();
            }),
        ),
    ]
}

/// Settings › Audio › Recording offset (spec 020): disabled with no input device; −/+ and typing
/// set the selected input device's offset, which reaches the engine in frames; each input
/// device keeps its own. The self-test names an input device in the (unsaved) preferences only:
/// nothing is configured on the engine, so no input is ever opened.
pub(super) fn recording_offset_steps() -> Vec<Step> {
    use Step::*;
    // Row controls, page coordinates from ui/settings.slint (the page starts at the sidebar's edge).
    fn minus() -> (f32, f32) {
        (set_x() + set_w() - 20.5 - 104.0 + 11.0, set_y() + 459.0 + 11.0)
    }
    fn plus() -> (f32, f32) {
        (set_x() + set_w() - 20.5 - 11.0, set_y() + 459.0 + 11.0)
    }
    fn field() -> (f32, f32) {
        (set_x() + set_w() - 20.5 - 52.0, set_y() + 459.0 + 11.0)
    }
    fn frames(c: &Controller, ms: f64) -> i32 {
        (ms * c.engine.sample_rate() / 1000.0).round() as i32
    }
    fn state(c: &Controller, a: &AppWindow, ms: f64, text: &str) -> Result<(), String> {
        let s = a.global::<Studio>();
        let shown = s.get_set_rec_offset_text().to_string();
        (c.settings.prefs.audio.recording_offset_ms() == ms && shown == text && c.engine.recording_offset() == frames(c, ms))
            .then_some(())
            .ok_or(format!(
                "prefs {} ms, shown {shown:?}, engine {} frames (want {ms} ms = {} frames, {text:?})",
                c.settings.prefs.audio.recording_offset_ms(),
                c.engine.recording_offset(),
                frames(c, ms)
            ))
    }
    vec![
        DoC(
            "rec offset: open Settings › Audio with no input device",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.audio.input = None;
                c.open_settings();
            }),
        ),
        Check(
            "rec offset: the row shows 0.0 ms, disabled, and asks for an input device; the engine has no offset",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (!s.get_set_rec_offset_enabled()
                    && s.get_set_rec_offset_hint().starts_with("Choose an input device")
                    && s.get_set_rec_offset_text() == "0.0 ms"
                    && c.engine.recording_offset() == 0)
                    .then_some(())
                    .ok_or(format!("enabled {} hint {:?}", s.get_set_rec_offset_enabled(), s.get_set_rec_offset_hint()))
            }),
        ),
        DoC(
            "rec offset: pick an input device (preferences only)",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let au = &mut c.settings.prefs.audio;
                (au.input, au.input_name) = (Some("selftest:interface-a".into()), Some("Interface A".into()));
                c.ui_dirty = true;
            }),
        ),
        Check(
            "rec offset: the row is enabled for the input device",
            Box::new(|_, a| a.global::<Studio>().get_set_rec_offset_enabled().then_some(()).ok_or("still disabled".into())),
        ),
        Do(
            "rec offset: click + twice",
            Box::new(|a| {
                let (x, y) = plus();
                click(a, x, y);
                click(a, x, y);
            }),
        ),
        Check("rec offset: +1.0 ms, in the engine as frames", Box::new(|c, a| state(c, a, 1.0, "+1.0 ms"))),
        Do(
            "rec offset: click − four times",
            Box::new(|a| {
                let (x, y) = minus();
                for _ in 0..4 {
                    click(a, x, y);
                }
            }),
        ),
        Check("rec offset: −1.0 ms (takes later), in the engine", Box::new(|c, a| state(c, a, -1.0, "\u{2212}1.0 ms"))),
        Do(
            "rec offset: click the value, select all, type 4.26, Enter",
            Box::new(|a| {
                let (x, y) = field();
                click(a, x, y);
                key(a, "a", true, false);
                type_text(a, "4.26");
                key(a, Key::Return, false, false);
            }),
        ),
        Check("rec offset: +4.3 ms (kept to 0.1 ms), in the engine", Box::new(|c, a| state(c, a, 4.3, "+4.3 ms"))),
        Do(
            "rec offset: type 500 (beyond the range)",
            Box::new(|a| {
                let (x, y) = field();
                click(a, x, y);
                key(a, "a", true, false);
                type_text(a, "500");
                key(a, Key::Return, false, false);
            }),
        ),
        Check("rec offset: clamped to +100.0 ms", Box::new(|c, a| state(c, a, 100.0, "+100.0 ms"))),
        Do(
            "rec offset: type 4.5",
            Box::new(|a| {
                let (x, y) = field();
                click(a, x, y);
                key(a, "a", true, false);
                type_text(a, "4.5");
                key(a, Key::Return, false, false);
            }),
        ),
        Check("rec offset: +4.5 ms", Box::new(|c, a| state(c, a, 4.5, "+4.5 ms"))),
        DoC(
            "rec offset: switch to another input device (preferences only)",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.audio.input = Some("selftest:interface-b".into());
                c.apply_recording_offset();
                c.ui_dirty = true;
            }),
        ),
        Check("rec offset: the other device starts at 0.0 ms", Box::new(|c, a| state(c, a, 0.0, "0.0 ms"))),
        DoC(
            "rec offset: back to the first device",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.audio.input = Some("selftest:interface-a".into());
                c.apply_recording_offset();
                c.ui_dirty = true;
            }),
        ),
        Check("rec offset: the first device kept +4.5 ms", Box::new(|c, a| state(c, a, 4.5, "+4.5 ms"))),
        Do(
            "rec offset: type 0, Escape",
            Box::new(|a| {
                let (x, y) = field();
                click(a, x, y);
                key(a, "a", true, false);
                type_text(a, "0");
                key(a, Key::Return, false, false);
                key(a, Key::Escape, false, false);
            }),
        ),
        DoC(
            "rec offset: forget the input device",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                (c.settings.prefs.audio.input, c.settings.prefs.audio.input_name) = (None, None);
                c.apply_recording_offset();
            }),
        ),
        Check(
            "rec offset: back to 0 in the engine, nothing stored, Settings closed",
            Box::new(|c, a| {
                (c.engine.recording_offset() == 0
                    && c.settings.prefs.audio.recording_offsets.is_empty()
                    && !a.global::<Studio>().get_settings_open())
                .then_some(())
                .ok_or(format!(
                    "engine {} stored {:?} open {}",
                    c.engine.recording_offset(),
                    c.settings.prefs.audio.recording_offsets,
                    a.global::<Studio>().get_settings_open()
                ))
            }),
        ),
    ]
}

/// I on an audio track's header (roadmap G30): every recordable track has input monitoring.
pub(super) fn header_monitor_steps() -> Vec<Step> {
    use Step::*;
    vec![
        DoC(
            "monitor: lanes at the top, track 1 an audio track",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.view.scroll_y = 0.0;
                if c.mixer_open {
                    c.toggle_mixer();
                }
                c.ui_dirty = true;
            }),
        ),
        DoC(
            "monitor: click I on track 1's header (an audio track)",
            Box::new(|a, ctl| {
                let (x, y) = header_r(ctl, 0);
                click(a, x + 13.6, y);
            }),
        ),
        Check(
            "monitor: the audio track's header has I: input monitoring on, one undo step",
            Box::new(|c, _| {
                let t = &c.project().tracks[0];
                (t.kind == dstudio_core::TrackKind::Audio && t.monitor && c.doc.undo_label() == Some("Input Monitoring Change"))
                    .then_some(())
                    .ok_or(format!("{:?} monitor {} undo {:?}", t.kind, t.monitor, c.doc.undo_label()))
            }),
        ),
        DoC(
            "monitor: click I again",
            Box::new(|a, ctl| {
                let (x, y) = header_r(ctl, 0);
                click(a, x + 13.6, y);
            }),
        ),
        Check(
            "monitor: input monitoring off again",
            Box::new(|c, _| (!c.project().tracks[0].monitor).then_some(()).ok_or("still monitoring".into())),
        ),
    ]
}
