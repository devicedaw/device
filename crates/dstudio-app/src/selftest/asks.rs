//! Self-test section: questions about an edit (src/ask.rs) and Settings › Files & projects.

use super::harness::*;
use crate::controller::Controller;
use crate::settings_search::FILES_PAGE;
use crate::{AppWindow, Studio};
use dstudio_core::automation::{AutoPoint, AutomationLane, AutomationTarget};
use dstudio_core::{ClipId, Command, MidiClip, PPQ, TrackId, TrackKind};
use slint::ComponentHandle;
use slint::platform::Key;
use std::cell::Cell;
use std::rc::Rc;

/// A MIDI clip over a volume lane: dragging it asks, Include takes the lane along in the same undo
/// step, deleting asks and Escape keeps the lane. Then Settings › Files & projects: Use one track,
/// and two files dropped on the window land one after the other.
pub(super) fn ask_steps() -> Vec<Step> {
    use Step::*;
    let (undos, clip) = (Rc::new(Cell::new(0usize)), Rc::new(Cell::new(None::<(TrackId, ClipId)>)));
    fn undo_to(c: &mut Controller, n: usize) {
        while c.doc.history_labels().len() > n && c.doc.can_undo() {
            c.undo();
        }
    }
    /// The volume lane's points of `track` as (beat, value), without the one-tick steps beside them.
    fn lane(c: &Controller, track: TrackId) -> Vec<(i64, f32)> {
        let lanes = &c.project().track(track).unwrap().automation;
        let points = lanes.iter().find(|l| l.target == AutomationTarget::Volume).map(|l| &l.points[..]).unwrap_or_default();
        points.iter().filter(|p| p.time % PPQ == 0).map(|p| (p.time / PPQ, p.value)).collect()
    }
    /// The clip title at `beat`.
    fn clip_xy(c: &Controller, track: TrackId, beat: f64) -> (f32, f32) {
        let i = c.project().track_index(track).unwrap();
        (lane_x() + c.view.x_of(beat), lane_y0() + c.view.track_top(i) + 9.0)
    }
    /// The question's blue button.
    fn yes(a: &AppWindow) -> (f32, f32) {
        let s = a.global::<Studio>();
        let x = (lane_x() + s.get_ask_x() - 170.0).max(5.0);
        (x + 340.0 - 13.6 - 20.0, lane_y0() + s.get_ask_y() + 8.5 + 100.0)
    }
    let shown = |a: &AppWindow, title: &str, bold: &str| {
        let s = a.global::<Studio>();
        let got = (s.get_ask_open(), s.get_ask_title().to_string(), s.get_ask_bold().to_string());
        (got.0 && got.1 == title && got.2 == bold).then_some(()).ok_or(format!("{got:?}"))
    };
    let (u1, k1) = (undos.clone(), clip.clone());
    let (k2, k3, k4, k5, k6) = (clip.clone(), clip.clone(), clip.clone(), clip.clone(), clip);
    let (u2, u3, u4) = (undos.clone(), undos.clone(), undos);
    vec![
        DoC(
            "ask: a MIDI clip at bar 1 over a volume lane",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.mixer_open {
                    c.toggle_mixer();
                }
                u1.set(c.doc.history_labels().len());
                c.view.start_beats = 0.0;
                c.view.px_per_beat = 30.0;
                c.snap.on = true;
                let Some(track) = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).map(|t| t.id) else { return };
                let id = ClipId(c.project().next_id);
                let new = MidiClip { id, ..MidiClip::empty(0, 4 * PPQ) };
                let point = |beat: i64, value| AutoPoint { time: beat * PPQ, value, curve: 0.0 };
                let points = vec![point(0, -12.0), point(4, 0.0)];
                let target = AutomationTarget::Volume;
                c.execute(Command::AddMidiClip { track, clip: new });
                c.execute(Command::SetAutomationLane {
                    track: Some(track),
                    target: target.clone(),
                    lane: Some(AutomationLane { target, enabled: true, points }),
                });
                k1.set(Some((track, id)));
            }),
        ),
        DoC(
            "ask: drag the clip two bars on",
            Box::new(move |a, ctl| {
                let Some((track, _)) = k2.get() else { return };
                let ((x0, y), (x1, _)) = (clip_xy(&ctl.borrow(), track, 1.0), clip_xy(&ctl.borrow(), track, 9.0));
                drag(a, x0, y, x1, y);
            }),
        ),
        Check(
            "ask: the clip moved, its lane didn't, and the question names volume",
            Box::new(move |c, a| {
                let Some((track, id)) = k3.get() else { return Err("no instrument track".into()) };
                shown(a, "Include automation?", "volume")?;
                let start = c.project().midi_clip(id).map(|m| m.start / PPQ);
                (start == Some(8) && lane(c, track) == [(0, -12.0), (4, 0.0)])
                    .then_some(())
                    .ok_or(format!("clip at {start:?}, lane {:?}", lane(c, track)))
            }),
        ),
        Do(
            "ask: click Include",
            Box::new(move |a| {
                let (x, y) = yes(a);
                click(a, x, y);
            }),
        ),
        Check(
            "ask: the lane went along, and the question is gone",
            Box::new(move |c, a| {
                let l = k4.get().map(|(t, _)| lane(c, t)).unwrap_or_default();
                (!a.global::<Studio>().get_ask_open() && l.contains(&(8, -12.0)) && l.contains(&(12, 0.0)) && !l.contains(&(4, 0.0)))
                    .then_some(())
                    .ok_or(format!("{l:?}"))
            }),
        ),
        DoC(
            "ask: undo once, then delete the clip",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                let Some((_, id)) = k5.get() else { return };
                c.select_clip(Some(id));
                c.delete_selection();
            }),
        ),
        Check("ask: deleting asks too", Box::new(move |_, a| shown(a, "Delete automation too?", "volume"))),
        Do("ask: Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "ask: one undo had brought clip and lane back; Escape kept the lane",
            Box::new(move |c, a| {
                let l = k6.get().map(|(t, _)| lane(c, t)).unwrap_or_default();
                (!a.global::<Studio>().get_ask_open() && l == [(0, -12.0), (4, 0.0)]).then_some(()).ok_or(format!("{l:?}"))
            }),
        ),
        DoC(
            "files: undo it all; open Settings › Files & projects from the sidebar",
            Box::new(move |a, ctl| {
                undo_to(&mut ctl.borrow_mut(), u2.get());
                ctl.borrow_mut().open_settings();
                ctl.borrow_mut().update_ui(a);
                let (x, y) = settings_row(FILES_PAGE);
                click(a, x, y);
            }),
        ),
        // The pill of When importing multiple files (its row's centre is 159.8), then its list's
        // third row: 22 under the pill's top, rows 22 high.
        Do("files: open When importing multiple files", Box::new(|a| click(a, set_x() + set_w() - 74.5, set_y() + 159.8))),
        Do("files: pick Use one track", Box::new(|a| click(a, set_x() + set_w() - 74.5, set_y() + 150.45 + 22.0 + 4.0 + 55.0))),
        DoC(
            "files: close Settings, drop two files on the window",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.close_settings();
                let dir = std::env::temp_dir().join(format!("dstudio-ask-{}", std::process::id()));
                let _ = std::fs::create_dir_all(&dir);
                for name in ["one.wav", "two.wav"] {
                    let _ = crate::wavgen::write_wav(&dir.join(name), 48_000, 1, &vec![0.1; 24_000]);
                    c.dropped.push(dir.join(name));
                }
                c.poll_jobs(); // takes both files at once, as the poll timer does
            }),
        ),
        Check(
            "files: one after the other on one track, in one undo step",
            Box::new(move |c, _| {
                use crate::prefs::ImportMany;
                let clips: Vec<(TrackId, String, i64)> =
                    c.project().tracks.iter().flat_map(|t| t.clips.iter().map(|k| (t.id, k.name.clone(), k.start))).collect();
                let two: Vec<_> = clips.iter().filter(|k| k.1 == "one" || k.1 == "two").collect();
                let ok = matches!(two[..], [a, b] if a.0 == b.0 && a.1 == "one" && b.2 - a.2 == PPQ);
                (ok && c.settings.prefs.general.import_many == ImportMany::OneTrack && c.doc.history_labels().len() == u3.get() + 1)
                    .then_some(())
                    .ok_or(format!("{clips:?} {:?}", c.settings.prefs.general.import_many))
            }),
        ),
        DoC(
            "files: undo, back to the defaults",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                undo_to(&mut c, u4.get());
                c.settings.prefs.general = crate::prefs::GeneralPrefs::self_test();
                let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("dstudio-ask-{}", std::process::id())));
            }),
        ),
    ]
}
