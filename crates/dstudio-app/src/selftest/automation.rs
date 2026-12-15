//! Self-test sections: automation lanes and tempo automation.

use super::harness::*;
use super::run_dir;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::{PPQ, TrackKind, db_to_gain};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::cell::Cell;
use std::rc::Rc;

/// Left edge of the automation parameter picker and of its submenu (ui/app.slint AutoPicker).
fn picker_x(a: &AppWindow) -> (f32, f32) {
    let px = a.global::<Studio>().get_picker_x();
    let max = win().0 - 5.0 - 188.0;
    (px.min(max).max(5.0), (px + 190.0).min(max))
}

// ------------------------------------------------------------------ automation

/// Lanes surface origin in the window (timeline x 262 + lane-x 191, y 78 + 27.5).
fn lanes_origin() -> (f32, f32) {
    (lane_x(), lane_y0())
}

fn auto_row(c: &Controller, track: usize, target: &dstudio_core::AutomationTarget) -> Option<crate::automation::Row> {
    let key = Some(c.project().tracks.get(track)?.id);
    c.auto_rows().into_iter().find(|r| r.key == key && r.target == *target)
}

/// Window point on an automation row at `beat` and lane value `v`.
fn auto_xy(c: &Controller, track: usize, target: &dstudio_core::AutomationTarget, beat: f64, v: f32) -> (f32, f32) {
    let Some(r) = auto_row(c, track, target) else { return (0.0, 0.0) };
    (lanes_origin().0 + c.view.x_of(beat), lanes_origin().1 + r.y_of(crate::automation::norm_of(target, v)))
}

/// Track header automation pill (track index `i`): window centre of the label and of the power icon.
fn pill_xy(c: &Controller, i: usize) -> ((f32, f32), (f32, f32)) {
    let y = track0_y() + c.view.track_offset(i) - c.view.scroll_y as f32 + 49.0 + 8.25;
    ((tracks_x() + 42.0 + 70.0, y), (tracks_x() + 42.0 + 8.5, y))
}

/// Advance the transport by `secs`: offline render (no device), else wall-clock time.
fn advance(ctl: &Ctl, secs: f32) {
    let c = ctl.borrow();
    if c.engine.device_running() {
        drop(c);
        std::thread::sleep(std::time::Duration::from_secs_f32(secs));
    } else {
        let mut buf = vec![0f32; 2 * (48_000.0 * secs) as usize];
        let _ = c.engine.render_offline(&mut buf);
    }
}

thread_local! {
    /// Undo-history length recorded by the automation checks.
    static AUTO_HIST: Cell<usize> = const { Cell::new(0) };
}

fn ah_get() -> usize {
    AUTO_HIST.with(|h| h.get())
}
fn ah_set(n: usize) {
    AUTO_HIST.with(|h| h.set(n))
}

pub(super) fn automation_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::AutomationTarget as AT;
    fn one(c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let ok = n == ah_get() + 1 && c.doc.undo_label() == Some(label);
        let was = ah_get();
        ah_set(n);
        ok.then_some(()).ok_or(format!("history {was} -> {n}, last {:?} (want one {label:?})", c.doc.undo_label()))
    }
    let wav = run_dir().join("auto.wav");
    let wav2 = wav.clone();
    vec![
        DoC(
            "automation: fresh project, steady 440 Hz clip on Audio track 1 at 0",
            Box::new(move |a, ctl| {
                key(a, Key::Escape, false, false);
                let n = 3 * 48_000;
                let sine: Vec<f32> = (0..n).map(|i| 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin()).collect();
                let _ = crate::wavgen::write_wav(&wav, 48_000, 1, &sine);
                let mut c = ctl.borrow_mut();
                let _ = c.engine.stop();
                c.mixer_open = false;
                c.assistant_open = false;
                c.set_bottom_tab(crate::controller::BottomTab::Devices);
                c.open_add_track_menu(0.0, 0.0); // a new project must close it
                let mut p = dstudio_core::Project::default();
                if c.engine.device_running() {
                    p.master_gain = db_to_gain(-40.0); // the write pass plays through the device
                }
                c.replace_project(p);
                c.view.start_beats = 0.0;
                c.view.scroll_y = 0.0;
                let t = c.project().tracks[0].id;
                c.select_track(t);
                c.import_files(vec![wav.clone()], crate::controller::ImportTarget::Selected, Some(0));
            }),
        ),
        Check(
            "automation: clip imported, lanes hidden, timeline at full width, the add-track menu closed with the old project",
            Box::new(|c, a| {
                let ok = c.routing.menu.is_none()
                    && !c.menu.open
                    && c.project().tracks[0].clips.len() == 1
                    && !c.auto.shown
                    && !a.global::<Studio>().get_auto_shown()
                    && (a.get_lanes_width() - (win().0 - geo().timeline_x - 5.0 - 191.0)).abs() < 1.0;
                ok.then_some(()).ok_or(format!("clips {} shown {}", c.project().tracks[0].clips.len(), c.auto.shown))
            }),
        ),
        Do(
            "automation: click “Show automation lanes” in the timeline header",
            Box::new(|a| click(a, geo().timeline_x + geo().timeline_w - 296.9, geo().timeline_y + 14.0)),
        ),
        Check(
            "automation: lanes shown; each header has the Track Volume pill and the disclosure; master row 64.5 pt; value labels (tracks +0.0, master at its static level)",
            Box::new(move |c, a| {
                ah_set(c.doc.history_labels().len());
                let s = a.global::<Studio>();
                let rows = s.get_tracks();
                let r0 = slint::Model::row_data(&rows, 0).ok_or("no rows")?;
                let labels: Vec<String> = slint::Model::iter(&s.get_auto_labels()).map(|l| l.text.to_string()).collect();
                let ok = c.auto.shown
                    && s.get_auto_shown()
                    && r0.auto_cat == "Track"
                    && r0.auto_param == "Volume"
                    && r0.auto_count == 1
                    && (s.get_master_h() - (crate::timeline::MASTER_H_AUTO - 0.5)).abs() < 1e-3
                    && labels.len() == 3
                    && labels[..2] == ["+0.0", "+0.0"]
                    && labels[2] == crate::automation::volume_label(dstudio_core::gain_to_db(c.project().master_gain));
                ok.then_some(()).ok_or(format!(
                    "shown {} pill {:?} {:?} count {} master {} labels {labels:?}",
                    s.get_auto_shown(),
                    r0.auto_cat,
                    r0.auto_param,
                    r0.auto_count,
                    s.get_master_h()
                ))
            }),
        ),
        DoC(
            "automation: open the track 1 parameter picker, click “Track ›”, then “Pan”",
            Box::new(|a, ctl| {
                let (pill, _) = pill_xy(&ctl.borrow(), 0);
                click(a, pill.0, pill.1);
                let top = pill.1 + 8.25 + 1.5;
                let (px, sub_x) = picker_x(a);
                click(a, px + 50.0, top + 30.5 + 10.5);
                click(a, sub_x + 50.0, top + 30.5 - 4.0 + 4.0 + 21.0 + 10.25);
            }),
        ),
        Check(
            "automation: picker closed, track 1 shows Track › Pan (UI state only, no undo step)",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let r0 = slint::Model::row_data(&s.get_tracks(), 0).ok_or("no rows")?;
                let ok = c.auto_target(Some(c.project().tracks[0].id)) == AT::Pan
                    && !s.get_picker_open()
                    && r0.auto_param == "Pan"
                    && lane_points(c, 0, &AT::Pan).is_empty();
                ok.then_some(()).ok_or(format!(
                    "target {:?} picker {} pill {:?}",
                    c.auto_target(Some(c.project().tracks[0].id)),
                    s.get_picker_open(),
                    r0.auto_param
                ))
            }),
        ),
        Check(
            "automation: record history",
            Box::new(move |c, _| {
                ah_set(c.doc.history_labels().len());
                Ok(())
            }),
        ),
        DoC(
            "automation: click the Pan line at beat 4",
            Box::new(|a, ctl| {
                let (x, y) = auto_xy(&ctl.borrow(), 0, &AT::Pan, 4.0, 0.0);
                click(a, x, y);
            }),
        ),
        Check(
            "automation: first point (beat 4, C) creates the lane, one undo step",
            Box::new({
                move |c, _| {
                    one(c, "Edit Pan Automation")?;
                    let p = lane_points(c, 0, &AT::Pan);
                    (p == vec![(4 * PPQ, 0.0, 0.0)]).then_some(()).ok_or(format!("{p:?}"))
                }
            }),
        ),
        DoC(
            "automation: click the Pan line at beat 8",
            Box::new(|a, ctl| {
                let (x, y) = auto_xy(&ctl.borrow(), 0, &AT::Pan, 8.0, 0.0);
                click(a, x, y);
            }),
        ),
        Check(
            "automation: second point at beat 8, one undo step",
            Box::new({
                move |c, _| {
                    one(c, "Edit Pan Automation")?;
                    let p = lane_points(c, 0, &AT::Pan);
                    (p == vec![(4 * PPQ, 0.0, 0.0), (8 * PPQ, 0.0, 0.0)]).then_some(()).ok_or(format!("{p:?}"))
                }
            }),
        ),
        DoC(
            "automation: drag the beat-8 point to beat 10 and up 20 pt",
            Box::new(|a, ctl| {
                let (x, y) = auto_xy(&ctl.borrow(), 0, &AT::Pan, 8.0, 0.0);
                let x1 = lanes_origin().0 + ctl.borrow().view.x_of(10.0);
                drag(a, x, y, x1 + 3.0, y - 20.0);
            }),
        ),
        Check(
            "automation: point moved to beat 10 (snapped) with a value right of centre, one undo step",
            Box::new({
                move |c, _| {
                    one(c, "Edit Pan Automation")?;
                    let p = lane_points(c, 0, &AT::Pan);
                    (p.len() == 2 && p[1].0 == 10 * PPQ && p[1].1 > 0.4 && p[1].1 < 0.8).then_some(()).ok_or(format!("{p:?}"))
                }
            }),
        ),
        DoC(
            "automation: Shift-drag the segment (beat 7) up 20 pt",
            Box::new(|a, ctl| {
                let (x, y) = {
                    let c = ctl.borrow();
                    let lane = c.model_lane(Some(c.project().tracks[0].id), &AT::Pan).cloned().unwrap();
                    auto_xy(&c, 0, &AT::Pan, 7.0, lane.value_at(7 * PPQ).unwrap())
                };
                with_shift(a, || drag(a, x, y, x, y - 20.0));
            }),
        ),
        Check(
            "automation: segment curve changed (point 1 curve < 0: faster rise), one undo step",
            Box::new({
                move |c, _| {
                    one(c, "Edit Pan Automation")?;
                    let p = lane_points(c, 0, &AT::Pan);
                    (p.len() == 2 && p[0].2 < -0.2 && p[0].0 == 4 * PPQ).then_some(()).ok_or(format!("{p:?}"))
                }
            }),
        ),
        DoC(
            "automation: click the beat-4 point (select) and press Delete",
            Box::new(|a, ctl| {
                let (x, y) = auto_xy(&ctl.borrow(), 0, &AT::Pan, 4.0, 0.0);
                click(a, x, y);
                key(a, "\u{7f}", false, false);
            }),
        ),
        Check(
            "automation: point deleted (one step), track and clip untouched",
            Box::new({
                move |c, _| {
                    one(c, "Edit Pan Automation")?;
                    let p = lane_points(c, 0, &AT::Pan);
                    (p.len() == 1 && p[0].0 == 10 * PPQ && c.project().tracks.len() == 2 && c.project().tracks[0].clips.len() == 1)
                        .then_some(())
                        .ok_or(format!("{p:?}, {} tracks", c.project().tracks.len()))
                }
            }),
        ),
        Do("automation: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "automation: undo restored the deleted point",
            Box::new(move |c, _| {
                ah_set(c.doc.history_labels().len());
                let p = lane_points(c, 0, &AT::Pan);
                (p.len() == 2 && p[0].0 == 4 * PPQ && p[0].2 < -0.2).then_some(()).ok_or(format!("{p:?}"))
            }),
        ),
        DoC(
            "automation: click the pill's power icon",
            Box::new(|a, ctl| {
                let (_, power) = pill_xy(&ctl.borrow(), 0);
                click(a, power.0, power.1);
            }),
        ),
        Check(
            "automation: lane disabled (enabled = false), points kept, pill state 2, one undo step",
            Box::new(move |c, a| {
                let t = c.project().tracks[0].id;
                let l = c.model_lane(Some(t), &AT::Pan).ok_or("no lane")?;
                let st = slint::Model::row_data(&a.global::<Studio>().get_tracks(), 0).map(|r| r.auto_state).unwrap_or(-1);
                let snap = c.current_snapshot();
                let in_snap = snap.tracks.iter().find(|s| s.track_id == t.0).map(|s| s.automation.len()).unwrap_or(9);
                one(c, "Edit Pan Automation")?;
                (!l.enabled && l.points.len() == 2 && st == 2 && in_snap == 0).then_some(()).ok_or(format!(
                    "enabled {} points {} state {st} snapshot lanes {in_snap}",
                    l.enabled,
                    l.points.len()
                ))
            }),
        ),
        DoC(
            "automation: pick Track › Volume for track 1 via the picker",
            Box::new(|a, ctl| {
                let (pill, _) = pill_xy(&ctl.borrow(), 0);
                click(a, pill.0, pill.1);
                let top = pill.1 + 8.25 + 1.5;
                let (px, sub_x) = picker_x(a);
                click(a, px + 50.0, top + 30.5 + 10.5);
                click(a, sub_x + 50.0, top + 30.5 - 4.0 + 4.0 + 10.25);
            }),
        ),
        Check(
            "automation: track 1 shows Volume",
            Box::new(move |c, _| {
                ah_set(c.doc.history_labels().len());
                (c.auto_target(Some(c.project().tracks[0].id)) == AT::Volume).then_some(()).ok_or("not Volume".into())
            }),
        ),
        DoC(
            "automation: Volume points at beats 4 and 12 (0 dB), then drag the second to the bottom (−∞)",
            Box::new(|a, ctl| {
                let p4 = auto_xy(&ctl.borrow(), 0, &AT::Volume, 4.0, 0.0);
                click(a, p4.0, p4.1);
                let p12 = auto_xy(&ctl.borrow(), 0, &AT::Volume, 12.0, 0.0);
                click(a, p12.0, p12.1);
                let bottom = auto_xy(&ctl.borrow(), 0, &AT::Volume, 12.0, -60.0);
                drag(a, p12.0, p12.1, p12.0, bottom.1 + 6.0);
            }),
        ),
        Check(
            "automation: Volume value_at: 0 dB before beat 4, −30 dB at beat 8 (linear), −60 dB after beat 12; 3 steps",
            Box::new(move |c, _| {
                let t = c.project().tracks[0].id;
                let l = c.model_lane(Some(t), &AT::Volume).ok_or("no lane")?;
                let (a0, a8, a16) = (l.value_at(0).unwrap_or(9.0), l.value_at(8 * PPQ).unwrap_or(9.0), l.value_at(16 * PPQ).unwrap_or(9.0));
                let steps = c.doc.history_labels().len() - ah_get();
                ah_set(c.doc.history_labels().len());
                (a0 == 0.0 && (a8 + 30.0).abs() < 0.1 && a16 == -60.0 && steps == 3 && l.points.len() == 2)
                    .then_some(())
                    .ok_or(format!("{a0} {a8} {a16}, {steps} steps, {:?}", l.points))
            }),
        ),
        Check(
            "automation: header slider and inspector fader follow the automated value at the playhead (display only, gold)",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let r0 = slint::Model::row_data(&s.get_tracks(), 0).ok_or("no rows")?;
                let at = c.project().frames_to_ticks(c.audible_frames(), c.rate);
                let want = c.model_lane(Some(c.project().tracks[0].id), &AT::Volume).and_then(|l| l.value_at(at)).ok_or("no value")?;
                let g = if want <= -60.0 { 0.0 } else { db_to_gain(want) };
                let pos = crate::controller::slider_from_gain(g);
                (r0.vol_auto
                    && s.get_sel_vol_auto()
                    && (r0.volume_pos - pos).abs() < 1e-3
                    && (c.project().tracks[0].gain - 1.0).abs() < 1e-6)
                    .then_some(())
                    .ok_or(format!("auto {} pos {} want {pos}", r0.vol_auto, r0.volume_pos))
            }),
        ),
        DoC(
            "automation: move the volume slider while not armed (automation is active)",
            Box::new(move |a, ctl| {
                ah_set(ctl.borrow().doc.history_labels().len());
                let y = track0_y() + 44.0 - 13.0 + 4.0;
                drag(a, tracks_x() + 115.6 + 10.0, y, tracks_x() + 115.6 + 30.0, y);
            }),
        ),
        Check(
            "automation: no edit, status hint “Volume is automated: arm automation to write, or disable the lane”",
            Box::new(move |c, a| {
                let st = a.global::<Studio>().get_status_text().to_string();
                let n = c.doc.history_labels().len();
                (n == ah_get()
                    && (c.project().tracks[0].gain - 1.0).abs() < 1e-6
                    && st.contains("Volume is automated: arm automation to write, or disable the lane"))
                .then_some(())
                .ok_or(format!("gain {} status {st:?}", c.project().tracks[0].gain))
            }),
        ),
        DoC(
            "automation: double-click the beat-4 Volume point",
            Box::new(move |a, ctl| {
                ah_set(ctl.borrow().doc.history_labels().len());
                let p = auto_xy(&ctl.borrow(), 0, &AT::Volume, 4.0, 0.0);
                click(a, p.0, p.1);
                click(a, p.0, p.1);
            }),
        ),
        Check(
            "automation: double-click removed the point (one step); Cmd+Z next restores it",
            Box::new(move |c, _| {
                let p = lane_points(c, 0, &AT::Volume);
                let n = c.doc.history_labels().len();
                (p.len() == 1 && n == ah_get() + 1 && c.doc.undo_label() == Some("Edit Volume Automation"))
                    .then_some(())
                    .ok_or(format!("{p:?}"))
            }),
        ),
        Do("automation: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "automation: point back",
            Box::new(|c, _| {
                let p = lane_points(c, 0, &AT::Volume);
                (p.len() == 2).then_some(()).ok_or(format!("{p:?}"))
            }),
        ),
        DoC(
            "automation: Volume lane −60 → 0 dB over 1 s on track 1 (one SetAutomationLane)",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.project().tracks[0].id;
                let one_s = c.project().seconds_to_ticks(1.0);
                let lane = dstudio_core::AutomationLane {
                    target: AT::Volume,
                    enabled: true,
                    points: vec![
                        dstudio_core::AutoPoint { time: 0, value: -60.0, curve: 0.0 },
                        dstudio_core::AutoPoint { time: one_s, value: 0.0, curve: 0.0 },
                    ],
                };
                c.auto_commit(Some(t), lane);
            }),
        ),
        Check(
            "automation: offline render of track 1 rises from silence to the clip level over 1 s [needs engine automation playback]",
            Box::new(|c, _| {
                if c.engine.device_running() {
                    return Err("SKIP: offline render needs --no-audio".into());
                }
                let e = &c.engine;
                let t1 = c.project().tracks[0].id;
                let mut snap = c.current_snapshot();
                for t in &mut snap.tracks {
                    t.mute = t.track_id != t1.0;
                }
                e.publish(&snap).map_err(|e| e.to_string())?;
                e.seek(0).map_err(|e| e.to_string())?;
                e.play().map_err(|e| e.to_string())?;
                let mut buf = vec![0f32; 2 * 48_000];
                let r = e.render_offline(&mut buf);
                let _ = e.stop();
                let _ = e.seek(0);
                e.publish(&c.current_snapshot()).map_err(|e| e.to_string())?;
                r.map_err(|e| e.to_string())?;
                let rms = |a: usize, b: usize| {
                    ((buf[2 * a..2 * b].iter().map(|x| (*x as f64).powi(2)).sum::<f64>()) / (2 * (b - a)) as f64).sqrt() as f32
                };
                let (early, mid, late) = (rms(0, 4_800), rms(21_600, 26_400), rms(43_200, 48_000));
                (late > 0.05 && early < late * 0.05 && mid > early && late > mid)
                .then_some(())
                .ok_or(format!("rms 0–0.1 s {early:.4}, 0.45–0.55 s {mid:.4}, 0.9–1.0 s {late:.4}: the level does not follow the lane; the engine does not apply automation yet (depends on the engine agent's automation playback)"))
            }),
        ),
        Do("automation: click Automation Arm in the transport", Box::new(|a| click(a, transport_x() + 496.0 + 10.5, 41.0 + 11.0))),
        Check(
            "automation: armed (transport button on)",
            Box::new(move |c, a| {
                ah_set(c.doc.history_labels().len());
                (c.auto.armed && a.global::<Studio>().get_auto_armed()).then_some(()).ok_or("not armed".into())
            }),
        ),
        DoC(
            "automation: play from 2 s; while playing, drag the track 1 volume slider (press, 4 moves 0.15 s apart, release)",
            Box::new(|a, ctl| {
                {
                    let c = ctl.borrow();
                    let f = c.project().ticks_to_frames(c.project().seconds_to_ticks(2.0), c.rate);
                    let _ = c.engine.seek(f);
                    let _ = c.engine.play();
                }
                advance(ctl, 0.1);
                let y = track0_y() + 44.0 - 13.0 + 4.0;
                let x0 = tracks_x() + 115.6 + 3.5;
                press(a, x0 + 50.0, y);
                for k in 1..=4 {
                    advance(ctl, 0.15);
                    dispatch(a.window(), WindowEvent::PointerMoved { position: LogicalPosition::new(x0 + 50.0 - 9.0 * k as f32, y) });
                }
                advance(ctl, 0.1);
                release(a, x0 + 14.0, y);
                let _ = ctl.borrow().engine.stop();
            }),
        ),
        Check(
            "automation: ONE “Write Automation” step; the Volume lane got the written points in the touched range, the curve outside kept",
            Box::new(move |c, _| {
                one(c, "Write Automation")?;
                let p = lane_points(c, 0, &AT::Volume);
                let tps = c.project().seconds_to_ticks(1.0);
                let inside: Vec<_> = p.iter().filter(|q| q.0 >= 2 * tps && q.0 <= 3 * tps).collect();
                let falling = inside.windows(2).any(|w| w[1].1 < w[0].1);
                (p.first().map(|q| (q.0, q.1)) == Some((0, -60.0))
                    && inside.len() >= 2
                    && falling
                    && c.auto.writes.is_empty()
                    && c.auto.pending.is_none())
                .then_some(())
                .ok_or(format!("points {p:?}"))
            }),
        ),
        Do(
            "automation: click Automation Arm again (off), hide lanes",
            Box::new(|a| {
                click(a, transport_x() + 496.0 + 10.5, 41.0 + 11.0);
                click(a, geo().timeline_x + geo().timeline_w - 296.9, geo().timeline_y + 14.0);
            }),
        ),
        Check(
            "automation: disarmed, lanes hidden, master row back to 30 pt",
            Box::new(move |c, a| {
                let _ = &wav2;
                let s = a.global::<Studio>();
                (!c.auto.armed && !c.auto.shown && (s.get_master_h() - (crate::timeline::MASTER_H - 0.5)).abs() < 1e-3)
                    .then_some(())
                    .ok_or(format!("armed {} shown {} master {}", c.auto.armed, c.auto.shown, s.get_master_h()))
            }),
        ),
    ]
}

/// Tempo changes (spec 015): the master row's picker chooses Song › Tempo; clicking the line at
/// bar 3 and dragging up adds a faster point (the song keeps 120 before it), one more point at
/// bar 5, a point's menu makes it ramp; the transport field shows the tempo at the playhead at two
/// positions; the ruler shows a mark per point and clicking one shows the lane; undo takes every
/// step back to one tempo.
pub(super) fn tempo_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{AutomationTarget, TempoPoint};
    const B: i64 = dstudio_core::PPQ;
    let start: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let s1 = start.clone();
    fn master_row(c: &Controller) -> Option<crate::automation::Row> {
        c.auto_rows().into_iter().find(|r| r.master)
    }
    // Window point on the master row's tempo line (or a point's value) at `beat`.
    fn on_line(c: &Controller, beat: f64, bpm: Option<f64>) -> (f32, f32) {
        let r = master_row(c).expect("master row");
        let v = bpm.map_or_else(
            || {
                c.lane(None, &AutomationTarget::Tempo)
                    .and_then(|l| l.value_at((beat * B as f64) as i64))
                    .unwrap_or(c.project().transport.bpm as f32)
            },
            |b| b as f32,
        );
        (lane_x() + c.view.x_of(beat), lane_y0() + r.y_of(crate::automation::norm_of(&AutomationTarget::Tempo, v)))
    }
    fn tempo(c: &Controller) -> Vec<TempoPoint> {
        c.project().transport.tempo.clone()
    }
    fn right_click(a: &AppWindow, x: f32, y: f32) {
        let w = a.window();
        let p = LogicalPosition::new(x, y);
        dispatch(w, WindowEvent::PointerMoved { position: p });
        dispatch(w, WindowEvent::PointerPressed { position: p, button: PointerEventButton::Right });
        dispatch(w, WindowEvent::PointerReleased { position: p, button: PointerEventButton::Right });
    }
    vec![
        DoC(
            "tempo: 120 BPM, no changes, lanes shown, mixer closed, timeline at bar 1",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.mixer_open {
                    c.toggle_mixer();
                }
                c.execute(dstudio_core::Command::SetTempo { bpm: 120.0, at: None });
                s1.set(c.doc.history_labels().len());
                if !c.auto.shown {
                    c.auto_toggle_shown();
                }
                c.view.start_beats = 0.0;
                c.view.px_per_beat = 30.0;
                c.snap.on = true;
                c.seek_beats(0.0);
                c.ui_dirty = true;
            }),
        ),
        DoC(
            "tempo: the master pill's picker: Song › Tempo",
            Box::new(|a, _| {
                let s = a.global::<Studio>();
                s.invoke_auto_open_picker(-1, 200.0, 500.0);
                s.invoke_picker_pick(0);
                s.invoke_picker_sub_pick(0);
            }),
        ),
        Check(
            "tempo: the master row shows Song › Tempo at 120.00 BPM",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let labels = s.get_auto_labels();
                let text = (0..labels.row_count()).filter_map(|i| labels.row_data(i)).map(|l| l.text.to_string()).collect::<Vec<_>>();
                (c.auto_target(None) == AutomationTarget::Tempo
                    && s.get_master_auto_cat() == "Song"
                    && s.get_master_auto_param() == "Tempo"
                    && text.iter().any(|t| t == "120.00 BPM"))
                .then_some(())
                .ok_or(format!(
                    "target {:?} pill {} {} labels {text:?}",
                    c.auto_target(None),
                    s.get_master_auto_cat(),
                    s.get_master_auto_param()
                ))
            }),
        ),
        DoC(
            "tempo: click the line at bar 3 and drag the new point up",
            Box::new(|a, ctl| {
                let (x, y) = on_line(&ctl.borrow(), 8.0, None);
                drag(a, x, y, x, y - 18.0);
            }),
        ),
        Check(
            "tempo: a faster whole-BPM point at bar 3, 120 kept from bar 1, one Edit Tempo Automation step",
            Box::new(|c, _| {
                let t = tempo(c);
                (t.len() == 2
                    && t[0] == TempoPoint { time: 0, bpm: 120.0, ramp: false }
                    && t[1].time == 8 * B
                    && t[1].bpm > 125.0
                    && t[1].bpm.fract() == 0.0
                    && c.project().transport.bpm == 120.0
                    && c.doc.undo_label() == Some("Edit Tempo Automation"))
                .then_some(())
                .ok_or(format!("tempo {t:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "tempo: click the line at bar 5 and drag that point down",
            Box::new(|a, ctl| {
                let (x, y) = on_line(&ctl.borrow(), 16.0, None);
                drag(a, x, y, x, y + 25.0);
            }),
        ),
        DoC(
            "tempo: right-click the bar 3 point, Ramp to Next Point",
            Box::new(|a, ctl| {
                let (x, y) = {
                    let c = ctl.borrow();
                    on_line(&c, 8.0, Some(tempo(&c)[1].bpm))
                };
                right_click(a, x, y);
                let s = a.global::<Studio>();
                let items = s.get_menu_items();
                if let Some(i) =
                    (0..items.row_count()).find(|&i| items.row_data(i).is_some_and(|m| m.label == "Ramp to Next Point" && m.enabled))
                {
                    s.invoke_menu_activate(i as i32);
                }
            }),
        ),
        Check(
            "tempo: three points, the bar 3 point ramps down to the slower bar 5 point",
            Box::new(|c, _| {
                let t = tempo(c);
                (t.len() == 3
                    && t[1].ramp
                    && !t[2].ramp
                    && t[2].time == 16 * B
                    && t[2].bpm < t[1].bpm
                    && c.doc.undo_label() == Some("Edit Tempo Automation"))
                .then_some(())
                .ok_or(format!("tempo {t:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC("tempo: playhead to beat 4", Box::new(|_, ctl| ctl.borrow_mut().seek_beats(4.0))),
        Check(
            "tempo: the transport field shows 120 before the change",
            Box::new(|_, a| {
                let t = a.global::<Studio>().get_bpm_text();
                (t == "120").then_some(()).ok_or(format!("text {t}"))
            }),
        ),
        DoC("tempo: playhead to beat 12, halfway down the ramp", Box::new(|_, ctl| ctl.borrow_mut().seek_beats(12.0))),
        Check(
            "tempo: the transport field shows the tempo halfway down the ramp",
            Box::new(|c, a| {
                let t = tempo(c);
                let want = crate::transport_fields::fmt_bpm((t[1].bpm + t[2].bpm) / 2.0);
                let text = a.global::<Studio>().get_bpm_text();
                (text == want.as_str()).then_some(()).ok_or(format!("text {text} want {want}"))
            }),
        ),
        DoC("tempo: type 100 in the field at beat 12", Box::new(|a, _| a.global::<Studio>().invoke_tempo_text("100".into()))),
        Check(
            "tempo: the point in effect (bar 3) is 100, a Tempo Change step",
            Box::new(|c, _| {
                let t = tempo(c);
                (t[1].bpm == 100.0 && t[0].bpm == 120.0 && c.doc.undo_label() == Some("Tempo Change"))
                    .then_some(())
                    .ok_or(format!("tempo {t:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        Check(
            "tempo: the ruler marks every point, the ramp with an arrow",
            Box::new(|c, a| {
                let marks = a.global::<Studio>().get_tempo_marks();
                let text = (0..marks.row_count()).filter_map(|i| marks.row_data(i)).map(|m| m.text.to_string()).collect::<Vec<_>>();
                let t = tempo(c);
                let want = vec![
                    crate::tempo_lane::mark_text(120.0, None),
                    crate::tempo_lane::mark_text(t[1].bpm, Some(t[2].bpm)),
                    crate::tempo_lane::mark_text(t[2].bpm, None),
                ];
                (text == want).then_some(()).ok_or(format!("marks {text:?} want {want:?}"))
            }),
        ),
        DoC(
            "tempo: hide the lanes, click the bar 3 mark on the ruler",
            Box::new(|a, ctl| {
                let m = {
                    let mut c = ctl.borrow_mut();
                    c.auto_toggle_shown();
                    c.auto.targets.insert(None, AutomationTarget::Volume);
                    c.tempo_marks()[1].clone()
                };
                click(a, lane_x() + m.text_x + 4.0, lane_y0() + 5.0);
            }),
        ),
        Check(
            "tempo: the lanes show with Song › Tempo",
            Box::new(|c, _| {
                (c.auto.shown && c.auto_target(None) == AutomationTarget::Tempo).then_some(()).ok_or(format!(
                    "shown {} target {:?}",
                    c.auto.shown,
                    c.auto_target(None)
                ))
            }),
        ),
        DoC(
            "tempo: undo every step",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                while c.doc.history_labels().len() > start.get() {
                    c.undo();
                }
            }),
        ),
        Check(
            "tempo: one tempo again, 120 BPM, no marks",
            Box::new(|c, a| {
                let marks = a.global::<Studio>().get_tempo_marks().row_count();
                (tempo(c).is_empty() && c.project().transport.bpm == 120.0 && marks == 0).then_some(()).ok_or(format!(
                    "tempo {:?} bpm {} marks {marks}",
                    tempo(c),
                    c.project().transport.bpm
                ))
            }),
        ),
        DoC(
            "tempo: master row back to Volume, lanes hidden, playhead at 0",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.auto.targets.insert(None, AutomationTarget::Volume);
                if c.auto.shown {
                    c.auto_toggle_shown();
                }
                c.seek_beats(0.0);
                c.ui_dirty = true;
            }),
        ),
    ]
}

pub(super) fn automation_lane_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{AutoPoint, AutomationLane, AutomationTarget};
    let start: Rc<std::cell::Cell<usize>> = Rc::new(std::cell::Cell::new(0));
    let (s1, s2) = (start.clone(), start.clone());
    let was_shown: Rc<std::cell::Cell<bool>> = Rc::new(std::cell::Cell::new(false));
    let (w1, w2, w3) = (was_shown.clone(), was_shown.clone(), was_shown);
    fn last(c: &Controller) -> dstudio_core::TrackId {
        let n = c.project().ordinary_track_count();
        c.project().tracks[n - 1].id
    }
    fn rows(c: &Controller) -> Vec<AutomationTarget> {
        c.extra_targets(last(c))
    }
    vec![
        DoC(
            "automation rows: show lanes, add an audio track at the end and expand its lanes",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                s1.set(c.doc.history_labels().len());
                w1.set(c.auto.shown);
                if !c.auto.shown {
                    c.auto_toggle_shown();
                }
                let t = dstudio_core::Track::new(dstudio_core::TrackId(0), TrackKind::Audio, "Lanes", dstudio_core::ColorIndex(2));
                let index = Some(c.project().ordinary_track_count());
                c.execute(dstudio_core::Command::AddTrack { index, track: t });
                let id = last(&c);
                c.auto_toggle_expanded(id);
            }),
        ),
        Check(
            "automation rows: one row, Pan, and the header lists it",
            Box::new(|c, a| {
                let id = last(c);
                let extras = a.global::<Studio>().get_auto_extras();
                let shown = (0..extras.row_count()).filter_map(|i| extras.row_data(i)).filter(|e| e.track_id == id.0 as i32).count();
                (rows(c) == vec![AutomationTarget::Pan] && c.auto.expanded.contains(&id) && shown == 1)
                    .then_some(())
                    .ok_or(format!("rows {:?} shown {shown}", rows(c)))
            }),
        ),
        DoC(
            "automation rows: + below Pan",
            Box::new(|a, ctl| {
                let id = last(&ctl.borrow());
                a.global::<Studio>().invoke_auto_add_extra(id.0 as i32, 0);
            }),
        ),
        Check(
            "automation rows: Mute below Pan, no edit step",
            Box::new(move |c, _| {
                (rows(c) == vec![AutomationTarget::Pan, AutomationTarget::Mute] && c.doc.undo_label() == Some("Add Audio Track"))
                    .then_some(())
                    .ok_or(format!("rows {:?} undo {:?}", rows(c), c.doc.undo_label()))
            }),
        ),
        DoC(
            "automation rows: × on Pan",
            Box::new(|a, ctl| {
                let id = last(&ctl.borrow());
                a.global::<Studio>().invoke_auto_close_extra(id.0 as i32, 0);
            }),
        ),
        Check(
            "automation rows: only Mute is left",
            Box::new(|c, _| (rows(c) == vec![AutomationTarget::Mute]).then_some(()).ok_or(format!("rows {:?}", rows(c)))),
        ),
        DoC(
            "automation rows: give Mute two points, right-click its pill",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let id = last(&c);
                let pt = |beat: i64, value: f32| AutoPoint { time: beat * dstudio_core::PPQ, value, curve: 0.0 };
                c.auto_commit(
                    Some(id),
                    AutomationLane { target: AutomationTarget::Mute, enabled: true, points: vec![pt(0, 0.0), pt(4, 1.0)] },
                );
                c.open_auto_lane_menu(id, 0, 300.0, 300.0);
            }),
        ),
        Check(
            "automation rows: the menu reads Delete Mute automation, Close lane",
            Box::new(|c, a| {
                let m = a.global::<Studio>().get_menu_items();
                let labels: Vec<String> = (0..m.row_count()).filter_map(|i| m.row_data(i)).map(|r| r.label.to_string()).collect();
                (c.menu.open && labels == ["Delete Mute automation", "Close lane"]).then_some(()).ok_or(format!("labels {labels:?}"))
            }),
        ),
        DoC("automation rows: pick Delete Mute automation", Box::new(|_, ctl| ctl.borrow_mut().menu_activate(0))),
        Check(
            "automation rows: Mute's points are gone (one step), its row stays",
            Box::new(|c, _| {
                let id = last(c);
                (c.model_lane(Some(id), &AutomationTarget::Mute).is_none()
                    && rows(c) == vec![AutomationTarget::Mute]
                    && c.doc.undo_label() == Some("Delete Mute Automation"))
                .then_some(())
                .ok_or(format!("rows {:?} undo {:?}", rows(c), c.doc.undo_label()))
            }),
        ),
        DoC(
            "automation rows: right-click Mute again, pick Close lane",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let id = last(&c);
                c.open_auto_lane_menu(id, 0, 300.0, 300.0);
                let n = c.menu.items.len();
                c.menu_activate(n - 1);
            }),
        ),
        Check(
            "automation rows: the last row closed, so the track's lanes fold",
            Box::new(|c, _| {
                let id = last(c);
                (!c.auto.expanded.contains(&id) && rows(c).is_empty() && !c.menu.open).then_some(()).ok_or(format!(
                    "expanded {} rows {:?}",
                    c.auto.expanded.contains(&id),
                    rows(c)
                ))
            }),
        ),
        DoC(
            "automation rows: undo back to the start, hide lanes",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                for _ in s2.get()..c.doc.history_labels().len() {
                    c.undo();
                }
                if c.auto.shown != w2.get() {
                    c.auto_toggle_shown();
                }
            }),
        ),
        Check(
            "automation rows: the project is as it was",
            Box::new(move |c, _| {
                (c.doc.history_labels().len() == start.get() && c.auto.shown == w3.get())
                    .then_some(())
                    .ok_or(format!("history {}", c.doc.history_labels().len()))
            }),
        ),
    ]
}
