//! Self-test sections: MIDI clips, the piano roll and its velocity lane, and the project key.

use super::harness::*;
use crate::controller::{BottomTab, Controller};
use crate::{AppWindow, Studio};
use dstudio_core::{PPQ, TrackKind};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

type PreviewSeen = ((Option<(u64, u8)>, u8), (Option<(u64, u8)>, u8));

thread_local! {
    /// Right after the audition click: the previewed pitch, its scheduled length (s) and whether
    /// its note-off was set (midi steps).
    static AUDITION_SEEN: Cell<(Option<u8>, Option<f64>, bool)> = const { Cell::new((None, None, false)) };
    /// The piano roll keyboard preview (device and pitch, engine-held notes) right after the
    /// press on G3 and right after the slide to A3 (midi steps).
    static PREVIEW_SEEN: Cell<PreviewSeen> = const { Cell::new(((None, 0), (None, 0))) };
}

/// Window point at the centre of a piano-roll cell (beat is clip-relative).
fn pr_xy(ctl: &Ctl, beat: f64, pitch: i32) -> (f32, f32) {
    let v = ctl.borrow().pr_view();
    (pr_origin().0 + v.x_of(beat), pr_origin().1 + v.y_of(pitch) + crate::clip_editor::pianoroll::ROW_H / 2.0)
}

/// Presses Tab until the footer control `index` (FooterKeys) has the keyboard focus.
fn tab_to(app: &AppWindow, index: i32) {
    for _ in 0..60 {
        if app.global::<Studio>().get_footer_focus() == index {
            return;
        }
        key(app, Key::Tab, false, false);
    }
}

/// Largest per-channel difference between two colours.
fn px_diff(a: [u8; 3], b: [u8; 3]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

fn instrument_clip(c: &Controller) -> Option<&dstudio_core::MidiClip> {
    c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument)?.midi_clips.first()
}

fn notes_of(c: &Controller) -> Vec<dstudio_core::Note> {
    instrument_clip(c).map(|m| m.notes.clone()).unwrap_or_default()
}

/// MIDI clip + piano roll steps (appended to the main script).
pub(super) fn midi_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    let saved: Rc<RefCell<(Vec<dstudio_core::Note>, i64)>> = Rc::new(RefCell::new((Vec::new(), 0)));
    let h = |n: usize| -> Vec<Rc<Cell<usize>>> { (0..n).map(|_| hist.clone()).collect() };
    let hs = h(16);
    let (sv1, sv2) = (saved.clone(), saved.clone());
    // The title of a clip at `beat`.
    let lane_xy = |ctl: &Ctl, beat: f64, track: usize| -> (f32, f32) {
        let c = ctl.borrow();
        (lane_x() + c.view.x_of(beat), track0_y() + track as f32 * PITCH + 9.0 - c.view.scroll_y as f32)
    };
    let record = |hc: Rc<Cell<usize>>| -> Box<dyn Fn(&Controller, &AppWindow) -> Result<(), String>> {
        Box::new(move |c, _| {
            hc.set(c.doc.history_labels().len());
            Ok(())
        })
    };
    // One new undo step since the last record, with this label; re-records.
    let one_step = |hc: Rc<Cell<usize>>, label: &'static str| {
        move |c: &Controller| -> Result<(), String> {
            let n = c.doc.history_labels().len();
            let ok = n == hc.get() + 1 && c.doc.undo_label() == Some(label);
            hc.set(n);
            ok.then_some(()).ok_or(format!("history {} -> {n}, last {:?} (want {label})", hc.get(), c.doc.undo_label()))
        }
    };
    let [h0, h1, h2, h3, h4, h5, h6, h7, h8, h9, h10, h11, h12, h13, h14, h15] = <[Rc<Cell<usize>>; 16]>::try_from(hs).ok().unwrap();
    let h2b = h2.clone();
    let hp = Rc::new(Cell::new(0usize));
    let (hp0, hp1, hp2, hp_cancel) = (hp.clone(), hp.clone(), hp.clone(), hp.clone());
    // Toolbar zoom sliders: (left x, width, y) of the vertical (0) and horizontal (1) track.
    let zoom_track = |ctl: &Ctl, axis: usize| -> (f32, f32, f32) {
        let right = pr_origin().0 + ctl.borrow().pr.size.0 + 0.5;
        let y = bottom_y() + 41.0;
        if axis == 0 { (right - 224.0, 67.5, y) } else { (right - 132.5, 74.0, y) }
    };
    // Reverse, wheel zoom and typing sections: notes and view numbers carried between steps.
    let rvs = Rc::new(Cell::new(0usize));
    let rvk = Rc::new(Cell::new(0usize));
    let (rv1, rv2, rv3) = (rvs.clone(), rvk.clone(), rvs.clone());
    let rv4 = rvk.clone();
    let rvn: Rc<RefCell<Vec<dstudio_core::Note>>> = Rc::new(RefCell::new(Vec::new()));
    let (rvn1, rvn2, rvn3, rvn4, rvn5) = (rvn.clone(), rvn.clone(), rvn.clone(), rvn.clone(), rvn.clone());
    let wz: Rc<RefCell<(f64, f64, f32, f32)>> = Rc::new(RefCell::new((0.0, 0.0, 0.0, 0.0)));
    let (wz1, wz2, wz3, wz4, wz5, wz6, wz7, wz8) =
        (wz.clone(), wz.clone(), wz.clone(), wz.clone(), wz.clone(), wz.clone(), wz.clone(), wz.clone());
    let wzc: Rc<Cell<(f32, f32)>> = Rc::new(Cell::new((0.0, 0.0)));
    let (wz9, wz10) = (wzc.clone(), wzc.clone());
    let (hp3, hp4, hp5) = (hp.clone(), hp.clone(), hp.clone());
    let zoom_mem: Rc<Cell<(f32, i32, f64)>> = Rc::new(Cell::new((0.0, 0, 0.0)));
    let (zm1, zm2, zm3, zm4, zm5, zm6) =
        (zoom_mem.clone(), zoom_mem.clone(), zoom_mem.clone(), zoom_mem.clone(), zoom_mem.clone(), zoom_mem.clone());
    vec![
        DoC(
            "snap: pin 1/16 for the piano-roll sections (their notes snap to the toolbar size)",
            Box::new(|_, ctl| ctl.borrow_mut().snap.grid = Some(crate::timeline::GridSize::Sixteenth)),
        ),
        Do("Enter (playhead to 0)", Box::new(|a| key(a, Key::Return, false, false))),
        DoC(
            "wheel back to the start of the timeline",
            Box::new(|a, _| {
                let w = a.window();
                dispatch(w, WindowEvent::PointerMoved { position: lanes_point() });
                dispatch(w, WindowEvent::PointerScrolled { position: lanes_point(), delta_x: 4000.0, delta_y: 0.0 });
            }),
        ),
        DoC(
            "click the Instrument track header",
            Box::new(|a, ctl| {
                let sy = ctl.borrow().view.scroll_y as f32;
                click(a, tracks_x() + 37.35, track0_y() + PITCH + 10.0 - sy);
            }),
        ),
        Check("record history", record(h0.clone())),
        Do("Cmd+Shift+M (clip.insert_midi)", Box::new(|a| key(a, "M", true, true))),
        Check(
            "1-bar MIDI clip at the playhead, selected and open in the piano roll, one undo step",
            Box::new(move |c, a| {
                let m = instrument_clip(c).ok_or("no MIDI clip")?;
                let s = a.global::<Studio>();
                one_step(h0.clone(), "Insert MIDI Clip")(c)?;
                (m.start == 0
                    && m.length == 4 * PPQ
                    && m.name == "MIDI"
                    && s.get_bottom_tab() == 1
                    && s.get_pr_visible()
                    && c.selected_clip == Some(m.id))
                .then_some(())
                .ok_or(format!("start {} len {} tab {} pr {}", m.start, m.length, s.get_bottom_tab(), s.get_pr_visible()))
            }),
        ),
        Check(
            "the empty clip's sidebar offers Shape (selectable) and opens on Patterns",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let empty = instrument_clip(c).is_some_and(|m| m.notes.is_empty());
                (empty && s.get_composer_shape_ok() && !s.get_composer_shape_tab()).then_some(()).ok_or(format!(
                    "empty {empty} shape ok {} tab {}",
                    s.get_composer_shape_ok(),
                    s.get_composer_shape_tab()
                ))
            }),
        ),
        DoC(
            "click the MIDI clip in the lane",
            Box::new(move |a, ctl| {
                let (x, y) = lane_xy(ctl, 2.0, 1);
                click(a, x, y);
            }),
        ),
        Check(
            "clip selected, piano roll open",
            Box::new(|c, a| {
                let id = instrument_clip(c).map(|m| m.id);
                (c.selected_clip == id && a.global::<Studio>().get_pr_visible() && c.pr_visible())
                    .then_some(())
                    .ok_or(format!("sel {:?} vs {id:?}", c.selected_clip))
            }),
        ),
        // The default view shows about ten rows below C4; put B3 (59) on the top row so the
        // notes drawn below (D3..B3) are all on screen.
        DoC(
            "scroll the piano roll to B3 at the top",
            Box::new(|_, ctl| ctl.borrow_mut().pr.scroll = 68.0 * crate::clip_editor::pianoroll::ROW_H),
        ),
        DoC(
            "click empty grid (focus) and press B (pen)",
            Box::new(|a, ctl| {
                let (x, y) = pr_xy(ctl, 3.5, 50);
                click(a, x, y);
                key(a, "b", false, false);
            }),
        ),
        Check(
            "pen tool on (midi.paint_pen), record history",
            Box::new(move |c, a| {
                h1.set(c.doc.history_labels().len());
                (c.pr.pen && c.pr.focused && a.global::<Studio>().get_pr_pen()).then_some(()).ok_or("pen off".into())
            }),
        ),
        DoC(
            "draw 3 notes with the pen (E3 at 1.1, G3 at 1.2, B3 at 1.3)",
            Box::new(|a, ctl| {
                for (beat, pitch) in [(0.1, 52), (1.1, 55), (2.1, 59)] {
                    let (x, y) = pr_xy(ctl, beat, pitch);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "3 notes: pitches 52/55/59, starts 0/960/1920, length 1/16; 3 undo steps",
            Box::new(move |c, _| {
                let n = notes_of(c);
                let got: Vec<(u8, i64, i64)> = n.iter().map(|n| (n.pitch, n.start, n.length)).collect();
                let steps = c.doc.history_labels().len() - h2.get();
                h2.set(c.doc.history_labels().len());
                (got == vec![(52, 0, 240), (55, 960, 240), (59, 1920, 240)] && steps == 3)
                    .then_some(())
                    .ok_or(format!("{got:?}, {steps} steps"))
            }),
        ),
        Check(
            "drawn notes sound: instrument track meter > 0 in an offline render from the clip start",
            Box::new(|c, _| {
                if c.engine.device_running() {
                    return Ok(()); // offline render is refused while the device owns the audio path
                }
                let p = c.project();
                let t = p.tracks.iter().find(|t| !t.midi_clips.is_empty()).ok_or("no MIDI clip")?;
                let start = p.ticks_to_frames(t.midi_clips[0].start, c.engine.sample_rate());
                let e = &c.engine;
                e.seek(start).map_err(|e| e.to_string())?;
                e.play().map_err(|e| e.to_string())?;
                let mut buf = vec![0f32; 2 * 4_800]; // first 100 ms: inside the first note (E3, 1/16 = 125 ms)
                let r = e.render_offline(&mut buf);
                let mut meters = Vec::new();
                e.peek_meters(&mut meters, 64);
                let _ = e.stop();
                r.map_err(|e| e.to_string())?;
                let m = meters.iter().find(|m| m.track_id == t.id.0).map(|m| m.peak_l.max(m.peak_r)).unwrap_or(0.0);
                (m > 0.01).then_some(()).ok_or(format!("instrument meter {m}"))
            }),
        ),
        DoC(
            "paint A3 with the pen across beat 1, then press M (the painted notes are selected)",
            Box::new(|a, ctl| {
                let ((x0, y), (x1, _)) = (pr_xy(ctl, 0.1, 57), pr_xy(ctl, 0.9, 57));
                drag(a, x0, y, x1, y);
                key(a, "m", false, false);
            }),
        ),
        Check(
            "a note on each 1/16 from one drag; M muted them, so they don't play; two undo steps",
            Box::new(move |c, _| {
                let n = notes_of(c);
                let got: Vec<(i64, i64, bool)> = n.iter().filter(|n| n.pitch == 57).map(|n| (n.start, n.length, n.muted)).collect();
                let playing = c.project().tracks.iter().flat_map(|t| &t.midi_clips).next().map_or(0, |m| m.playing_notes().len());
                let steps = c.doc.history_labels().len() - h2b.get();
                (got == [(0, 240, true), (240, 240, true), (480, 240, true), (720, 240, true)] && playing == 3 && steps == 2)
                    .then_some(())
                    .ok_or(format!("{got:?}, {playing} playing, {steps} steps"))
            }),
        ),
        DoC(
            "undo the painting",
            Box::new(|_, ctl| {
                ctl.borrow_mut().undo();
                ctl.borrow_mut().undo();
            }),
        ),
        DoC(
            "drag the G3 note up 2 semitones",
            Box::new(|a, ctl| {
                let (x, y) = pr_xy(ctl, 1.1, 55);
                drag(a, x, y, x, y - 2.0 * crate::clip_editor::pianoroll::ROW_H);
            }),
        ),
        Check(
            "note moved to A3 (57), start kept, one undo step",
            Box::new(move |c, _| {
                let n = notes_of(c);
                one_step(h3.clone(), "Edit Notes")(c)?;
                n.iter().any(|n| n.pitch == 57 && n.start == 960).then_some(()).ok_or(format!("{n:?}"))
            }),
        ),
        DoC(
            "drag the B3 note's right edge to beat 3",
            Box::new(|a, ctl| {
                let (x0, y) = pr_xy(ctl, 2.25, 59);
                let (x1, _) = pr_xy(ctl, 3.0, 59);
                drag(a, x0 - 1.5, y, x1 - 1.5, y);
            }),
        ),
        Check(
            "B3 note resized to one beat (960 ticks), one undo step",
            Box::new(move |c, _| {
                let n = notes_of(c);
                one_step(h4.clone(), "Edit Notes")(c)?;
                n.iter().any(|n| n.pitch == 59 && n.start == 1920 && n.length == 960).then_some(()).ok_or(format!("{n:?}"))
            }),
        ),
        DoC(
            "snap 1/32, draw an off-grid note at beat 3.375, snap back to 1/16",
            Box::new(|a, ctl| {
                // Notes snap to the toolbar's snap size; the footer Grid is the Quantize grid.
                ctl.borrow_mut().snap.grid = Some(crate::timeline::GridSize::ThirtySecond);
                let (x, y) = pr_xy(ctl, 3.375 + 0.03, 52);
                click(a, x, y);
                ctl.borrow_mut().snap.grid = Some(crate::timeline::GridSize::Sixteenth);
            }),
        ),
        Check(
            "off-grid note drawn at 3240 ticks, footer Grid still 1/16",
            Box::new(move |c, a| {
                let n = notes_of(c);
                h13.set(c.doc.history_labels().len());
                (n.iter().any(|n| n.start == 3240 && n.pitch == 52) && c.pr.grid == 16 && a.global::<Studio>().get_pr_grid_text() == "1/16")
                    .then_some(())
                    .ok_or(format!("grid {} {n:?}", c.pr.grid))
            }),
        ),
        Do("click Quantize (selection = the new note)", Box::new(|a| click(a, pr_origin().0 + 7.0 + 15.0, bottom_y() + 41.0))),
        DoC(
            "Grid menu: pick 1/8T",
            Box::new(|a, _| {
                let (gx, gy) = (pr_origin().0 + 550.5 + 8.0, bottom_end() - 54.5 + 30.0 + 7.0);
                click(a, gx, gy);
                click(a, gx + 22.0, gy - 10.2 - (8.0 * 20.4 + 6.8 + 10.2) + 3.4 + 5.0 * 20.4 + 10.2 + 10.2);
            }),
        ),
        Check(
            "Grid 1/8T (1/12 note), menu closed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.pr.grid == 12 && s.get_pr_grid_text() == "1/8T" && s.get_clip_menu() == -1).then_some(()).ok_or(format!(
                    "grid {} {:?} menu {}",
                    c.pr.grid,
                    s.get_pr_grid_text(),
                    s.get_clip_menu()
                ))
            }),
        ),
        DoC(
            "Grid back to 1/16 (menu pick)",
            Box::new(|a, ctl| {
                ctl.borrow_mut().clip_menu_open(3);
                a.global::<Studio>().invoke_clip_menu_pick(2);
            }),
        ),
        Check(
            "Quantize snapped it to the 1/16 grid (3360), one undo step",
            Box::new(move |c, _| {
                let n = notes_of(c);
                one_step(h5.clone(), "Quantize Notes")(c)?;
                (n.iter().all(|n| n.start % 240 == 0) && n.iter().any(|n| n.start == 3360 && n.pitch == 52))
                    .then_some(())
                    .ok_or(format!("{n:?}"))
            }),
        ),
        Do("click Smart Quantize", Box::new(|a| click(a, pr_origin().0 + 55.0 + 30.0, bottom_y() + 41.0))),
        Check(
            "Smart Quantize ran: one undo step, or no change to notes already on the grid",
            Box::new(|c, _| {
                let label = c.doc.undo_label();
                label
                    .is_some_and(|l| l.starts_with("Smart Quantize") || l.starts_with("Quantize Notes"))
                    .then_some(())
                    .ok_or(format!("last {label:?}"))
            }),
        ),
        DoC(
            "undo Smart Quantize if it changed the notes",
            Box::new(|a, ctl| {
                let stepped = ctl.borrow().doc.undo_label().is_some_and(|l| l.starts_with("Smart Quantize"));
                if stepped {
                    key(a, "z", true, false);
                }
            }),
        ),
        // Press and slide in one step, reading the preview after each event. The button is held
        // only between the two events, so nothing the system sends between timer ticks (Windows
        // under WARP takes over a second per step, and a pointer-exit there ends Slint's grab)
        // can come between them.
        DoC(
            "preview: press the G3 key on the piano roll keyboard, then slide up to A3 with the button held",
            Box::new(move |a, ctl| {
                hp0.set(ctl.borrow().doc.history_labels().len());
                let x = pr_origin().0 + 20.0;
                let (_, y) = pr_xy(ctl, 0.0, 55);
                press(a, x, y);
                let pressed = {
                    let c = ctl.borrow();
                    (c.pr.preview, c.engine.preview().notes)
                };
                let (_, y) = pr_xy(ctl, 0.0, 57);
                dispatch(a.window(), WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
                let slid = {
                    let c = ctl.borrow();
                    (c.pr.preview, c.engine.preview().notes)
                };
                PREVIEW_SEEN.with(|s| s.set((pressed, slid)));
            }),
        ),
        Check(
            "preview: G3 sounds through the track's instrument (one held preview note), no edit",
            Box::new(move |c, _| {
                let dev = track_of(c, TrackKind::Instrument)
                    .and_then(|t| c.project().tracks[t].instrument_plugin.as_ref())
                    .map(|d| d.id.0)
                    .ok_or("no instrument")?;
                let ((preview, held), _) = PREVIEW_SEEN.with(Cell::get);
                (preview == Some((dev, 55)) && held == 1 && c.doc.history_labels().len() == hp1.get()).then_some(()).ok_or(format!(
                    "preview {preview:?} held {held} history {} -> {}",
                    hp1.get(),
                    c.doc.history_labels().len()
                ))
            }),
        ),
        Check(
            "preview: A3 replaced G3 (still one note held)",
            Box::new(|_, _| {
                let (_, (preview, held)) = PREVIEW_SEEN.with(Cell::get);
                (preview.map(|p| p.1) == Some(57) && held == 1).then_some(()).ok_or(format!("preview {preview:?} held {held}"))
            }),
        ),
        DoC(
            "preview: release the key",
            Box::new(|a, ctl| {
                let (_, y) = pr_xy(ctl, 0.0, 57);
                release(a, pr_origin().0 + 20.0, y);
            }),
        ),
        Check(
            "preview: released, no note held, the clip unchanged",
            Box::new(move |c, _| {
                let held = c.engine.preview().notes;
                (c.pr.preview.is_none() && held == 0 && c.doc.history_labels().len() == hp2.get())
                    .then_some(())
                    .ok_or(format!("preview {:?} held {held}", c.pr.preview))
            }),
        ),
        // The window losing the pointer mid-press (another window, a system dialog, the mouse
        // leaving on Windows) makes Slint cancel the press: no release follows. The held key's
        // note must stop as on a release, not keep sounding until the next click.
        DoC(
            "preview: press the G3 key, then the window loses the pointer before the release",
            Box::new(|a, ctl| {
                let (_, y) = pr_xy(ctl, 0.0, 55);
                press(a, pr_origin().0 + 20.0, y);
                dispatch(a.window(), WindowEvent::PointerExited);
            }),
        ),
        Check(
            "preview: the cancelled press ended the key slide and released its note",
            Box::new(|c, _| {
                let ended = c.pr.drag.is_none() && (c.pr.preview.is_none() || c.pr.preview_off_at.is_some());
                ended.then_some(()).ok_or(format!(
                    "drag {} preview {:?} off at {:?}",
                    c.pr.drag.is_some(),
                    c.pr.preview,
                    c.pr.preview_off_at
                ))
            }),
        ),
        DoC(
            "preview: the pointer comes back and lets go; the released note's time is up",
            Box::new(|a, ctl| {
                let (_, y) = pr_xy(ctl, 0.0, 55);
                let p = LogicalPosition::new(pr_origin().0 + 20.0, y);
                dispatch(a.window(), WindowEvent::PointerMoved { position: p });
                dispatch(a.window(), WindowEvent::PointerReleased { position: p, button: PointerEventButton::Left });
                let mut c = ctl.borrow_mut();
                if c.pr.preview_off_at.is_some() {
                    c.pr.preview_off_at = Some(std::time::Instant::now());
                }
                c.pr_preview_tick();
            }),
        ),
        Check(
            "preview: after the cancelled press no note is held, the clip unchanged",
            Box::new(move |c, _| {
                let held = c.engine.preview().notes;
                (c.pr.preview.is_none() && held == 0 && c.doc.history_labels().len() == hp_cancel.get())
                    .then_some(())
                    .ok_or(format!("preview {:?} held {held}", c.pr.preview))
            }),
        ),
        DoC(
            "audition: click the longest note in the clip (no drag); note what sounds right after",
            Box::new(|a, ctl| {
                let n = notes_of(&ctl.borrow()).into_iter().max_by_key(|n| n.length);
                if let Some(n) = n {
                    let beat = (n.start as f64 + n.length as f64 / 2.0) / dstudio_core::PPQ as f64;
                    let (x, y) = pr_xy(ctl, beat, n.pitch as i32);
                    click(a, x, y);
                    // Read at once: a slow machine may reach the next step after a short note ended.
                    let c = ctl.borrow();
                    AUDITION_SEEN.with(|s| {
                        s.set((c.pr.preview.map(|p| p.1), c.pr.preview_len.map(|(_, secs)| secs), c.pr.preview_off_at.is_some()))
                    });
                }
            }),
        ),
        Check(
            "audition: the click sounded the note, for its length (capped), with its note-off scheduled; no edit",
            Box::new(|c, _| {
                let n = notes_of(c).into_iter().max_by_key(|n| n.length).ok_or("no notes")?;
                let want = c.project().ticks_to_seconds(n.length).clamp(0.05, crate::clip_editor::pianoroll::AUDITION_CAP_S);
                let (pitch, secs, off) = AUDITION_SEEN.with(Cell::get);
                let ok = pitch == Some(n.pitch) && secs.is_some_and(|s| (s - want).abs() < 1e-6) && off;
                ok.then_some(()).ok_or(format!("pitch {pitch:?} (want {}) secs {secs:?} (want {want}) off {off}", n.pitch))
            }),
        ),
        DoC(
            "audition: its time is up (no waiting: the note-off is moved to now), then the poll timer's tick",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.pr.preview_off_at.is_some() {
                    c.pr.preview_off_at = Some(std::time::Instant::now());
                }
                c.pr_preview_tick();
            }),
        ),
        Check(
            "audition: the note stopped by itself",
            Box::new(|c, _| {
                let held = c.engine.preview().notes;
                (c.pr.preview.is_none() && held == 0).then_some(()).ok_or(format!("preview {:?} held {held}", c.pr.preview))
            }),
        ),
        DoC(
            "zoom: remember the scroll and the pitch in the middle of the view",
            Box::new(move |_, ctl| {
                let c = ctl.borrow();
                let v = c.pr_view();
                zm1.set((
                    c.pr.scroll,
                    v.pitch_at(crate::clip_editor::pianoroll::GRID_Y + (v.h - crate::clip_editor::pianoroll::GRID_Y) / 2.0),
                    v.start,
                ));
            }),
        ),
        Check(
            "zoom: horizontal slider at fit (0), vertical at the default row height, snap readout 1/16",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let v = c.pr_view();
                let (lo, hi) = crate::clip_editor::pianoroll::row_h_range(&v);
                let want = (crate::clip_editor::pianoroll::ROW_H - lo) / (hi - lo);
                (s.get_pr_hzoom() == 0.0 && approx(s.get_pr_vzoom(), want, 1e-3) && s.get_snap_text() == "1/16")
                    .then_some(())
                    .ok_or(format!("h {} v {} (want {want}) snap {}", s.get_pr_hzoom(), s.get_pr_vzoom(), s.get_snap_text()))
            }),
        ),
        DoC(
            "zoom: drag the horizontal slider from its left end to the middle",
            Box::new(move |a, ctl| {
                let (x, w, y) = zoom_track(ctl, 1);
                drag(a, x + 1.0, y, x + w / 2.0, y);
            }),
        ),
        Check(
            "zoom: horizontal at 0.5 (points per beat halfway between fit and 1 ref px per tick on a log scale), left edge kept",
            Box::new(move |c, a| {
                let v = c.pr_view();
                let len = instrument_clip(c).map_or(0, |m| m.length) as f64 / dstudio_core::PPQ as f64;
                let fit = crate::clip_editor::pianoroll::PrView::fit(c.pr.size, len, 0.0).ppb;
                let want = (fit * dstudio_core::PPQ as f64 * crate::timeline::REF).sqrt();
                let ok = approx(a.global::<Studio>().get_pr_hzoom(), 0.5, 1e-3)
                    && ((v.ppb - want) / want).abs() < 1e-3
                    && (v.start - zm2.get().2).abs() < 1e-6;
                ok.then_some(()).ok_or(format!("hzoom {} ppb {} want {want} start {}", c.pr.hzoom, v.ppb, v.start))
            }),
        ),
        DoC(
            "zoom: trackpad scroll 100 pt to the right",
            Box::new(|a, _| {
                let w = a.window();
                let p = LogicalPosition::new(pr_origin().0 + 400.0, pr_origin().1 + 60.0);
                dispatch(w, WindowEvent::PointerMoved { position: p });
                dispatch(w, WindowEvent::PointerScrolled { position: p, delta_x: -100.0, delta_y: 0.0 });
            }),
        ),
        Check(
            "zoom: the zoomed piano roll panned 100 pt later in the clip",
            Box::new(move |c, _| {
                let v = c.pr_view();
                let d = (v.start - zm3.get().2) * v.ppb;
                ((d - 100.0).abs() < 0.5).then_some(()).ok_or(format!("moved {d} pt"))
            }),
        ),
        DoC(
            "zoom: click the vertical slider near its right end",
            Box::new(move |a, ctl| {
                let (x, w, y) = zoom_track(ctl, 0);
                click(a, x + w - 1.0, y);
            }),
        ),
        Check(
            "zoom: rows near 32 ref px tall, the middle pitch kept",
            Box::new(move |c, _| {
                let v = c.pr_view();
                let mid = v.pitch_at(crate::clip_editor::pianoroll::GRID_Y + (v.h - crate::clip_editor::pianoroll::GRID_Y) / 2.0);
                let ok = v.row_h > 26.0 && v.row_h <= 32.0 * 0.85 + 1e-3 && mid == zm4.get().1;
                ok.then_some(()).ok_or(format!("row {} mid {mid} want {}", v.row_h, zm4.get().1))
            }),
        ),
        DoC(
            "snap: click the piano roll's snap readout",
            Box::new(|a, ctl| {
                let right = pr_origin().0 + ctl.borrow().pr.size.0 + 0.5;
                click(a, right - 36.0, bottom_y() + 41.0);
            }),
        ),
        Check(
            "snap: off, the readout says Off",
            Box::new(|c, a| {
                let t = a.global::<Studio>().get_snap_text();
                (!c.snap.on && t == "Off").then_some(()).ok_or(format!("on {} text {t}", c.snap.on))
            }),
        ),
        DoC(
            "snap: click it again, then the chevron",
            Box::new(|a, ctl| {
                let right = pr_origin().0 + ctl.borrow().pr.size.0 + 0.5;
                click(a, right - 36.0, bottom_y() + 41.0);
                click(a, right - 17.0, bottom_y() + 41.0);
            }),
        ),
        Check(
            "snap: on again, the shared snap menu open under the chevron",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.snap.on && s.get_snap_menu_open()).then_some(()).ok_or(format!("on {} open {}", c.snap.on, s.get_snap_menu_open()))
            }),
        ),
        DoC(
            "snap: pick 1/8 in the menu",
            Box::new(|a, ctl| {
                let (x, y, row) = {
                    let c = ctl.borrow();
                    let (x, y) = c.snap.menu.unwrap_or_default();
                    (x, y, c.snap.rows().0[5].clone())
                };
                click(a, x - crate::snap::MENU_W / 2.0, y + 5.1 + row.y + row.h / 2.0);
            }),
        ),
        Check(
            "snap: 1/8 chosen for the piano roll and the timeline alike, menu closed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.snap.grid == Some(crate::timeline::GridSize::Eighth) && s.get_snap_text() == "1/8" && !s.get_snap_menu_open())
                    .then_some(())
                    .ok_or(format!("grid {:?} text {} open {}", c.snap.grid, s.get_snap_text(), s.get_snap_menu_open()))
            }),
        ),
        DoC(
            "zoom: back to fit, default rows and 1/16 snap",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                (c.pr.hzoom, c.pr.vzoom, c.pr.scroll) = (0.0, None, zm5.get().0);
                c.snap.grid = Some(crate::timeline::GridSize::Sixteenth);
                c.ui_dirty = true;
            }),
        ),
        // ---- Reverse (toolbar and R), wheel / pinch zoom, musical typing ----
        DoC(
            "reverse: pen off, click empty grid, select the A3 and B3 notes, remember the notes",
            Box::new(move |a, ctl| {
                ctl.borrow_mut().pr.pen = false;
                let (x, y) = pr_xy(ctl, 2.9, 50);
                click(a, x, y);
                let mut c = ctl.borrow_mut();
                let notes = notes_of(&c);
                c.pr.selected = notes.iter().filter(|n| n.start == 960 || n.start == 1920).map(|n| n.id).collect();
                rv1.set(c.doc.history_labels().len());
                rv2.set(c.doc.history_labels().len());
                *rvn1.borrow_mut() = notes;
            }),
        ),
        Do("R (Reverse)", Box::new(|a| key(a, "r", false, false))),
        Check(
            "R mirrored only the selected notes about their own extent, selection kept, one undo step, nothing recorded",
            Box::new(move |c, _| {
                let before = rvn2.borrow().clone();
                let sel = |n: &dstudio_core::Note| n.start == 960 || n.start == 1920;
                let lo = before.iter().filter(|n| sel(n)).map(|n| n.start).min().unwrap_or(0);
                let hi = before.iter().filter(|n| sel(n)).map(|n| n.start + n.length).max().unwrap_or(0);
                let want: Vec<dstudio_core::Note> = before
                    .iter()
                    .map(|n| if sel(n) { dstudio_core::Note { start: lo + hi - n.start - n.length, ..*n } } else { *n })
                    .collect();
                let mut got = notes_of(c);
                got.sort_by_key(|n| n.id);
                one_step(rv4.clone(), "Reverse Notes")(c)?;
                (got == want && c.pr.selected.len() == 2 && !c.engine.transport().playing)
                    .then_some(())
                    .ok_or(format!("{got:?} want {want:?}"))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check("undo restored the notes", Box::new(move |c, _| (notes_of(c) == *rvn3.borrow()).then_some(()).ok_or("notes differ".into()))),
        DoC(
            "reverse: deselect, press R again",
            Box::new(|a, ctl| {
                ctl.borrow_mut().pr.selected.clear();
                key(a, "r", false, false);
            }),
        ),
        Check(
            "with nothing selected R mirrored every note about the whole extent",
            Box::new(move |c, _| {
                let before = rvn4.borrow().clone();
                let lo = before.iter().map(|n| n.start).min().unwrap_or(0);
                let hi = before.iter().map(|n| n.start + n.length).max().unwrap_or(0);
                let want: Vec<dstudio_core::Note> =
                    before.iter().map(|n| dstudio_core::Note { start: lo + hi - n.start - n.length, ..*n }).collect();
                let mut got = notes_of(c);
                got.sort_by_key(|n| n.id);
                (got == want && c.doc.undo_label() == Some("Reverse Notes")).then_some(()).ok_or(format!("{got:?} want {want:?}"))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "undone: notes restored, history back to where it started",
            Box::new(move |c, _| {
                (notes_of(c) == *rvn5.borrow() && c.doc.history_labels().len() == rv3.get()).then_some(()).ok_or("not restored".into())
            }),
        ),
        DoC(
            "zoom gestures: back to fit, Alt + Shift + wheel over the middle of the grid",
            Box::new(move |a, ctl| {
                let (x, y) = {
                    let mut c = ctl.borrow_mut();
                    (c.pr.hzoom, c.pr.vzoom) = (0.0, None);
                    let v = c.pr_view();
                    *wz1.borrow_mut() = (v.ppb, v.beat_at(v.gx + (v.w - v.gx) / 2.0), v.row_h, v.scroll);
                    (pr_origin().0 + v.gx + (v.w - v.gx) / 2.0, pr_origin().1 + v.h / 2.0)
                };
                let w = a.window();
                dispatch(w, WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
                dispatch(w, WindowEvent::KeyPressed { text: Key::Alt.into() });
                dispatch(w, WindowEvent::KeyPressed { text: Key::Shift.into() });
                dispatch(w, WindowEvent::PointerScrolled { position: LogicalPosition::new(x, y), delta_x: 0.0, delta_y: -300.0 });
                dispatch(w, WindowEvent::KeyReleased { text: Key::Shift.into() });
                dispatch(w, WindowEvent::KeyReleased { text: Key::Alt.into() });
            }),
        ),
        Check(
            "Alt+Shift+wheel zoomed time by 1 + 300 * 0.001, the beat under the pointer stayed, rows unchanged",
            Box::new(move |c, _| {
                let (ppb, at, row_h, _) = *wz2.borrow();
                let v = c.pr_view();
                let x = v.gx + (v.w - v.gx) / 2.0;
                let ok = ((v.ppb / ppb) - 1.3).abs() < 1e-3
                    && (v.beat_at(x) - at).abs() < 1e-6
                    && c.pr.hzoom > 0.0
                    && approx(v.row_h, row_h, 1e-4);
                ok.then_some(()).ok_or(format!("ppb {} -> {} (x1.3), beat {at} -> {}, hzoom {}", ppb, v.ppb, v.beat_at(x), c.pr.hzoom))
            }),
        ),
        DoC(
            "zoom gestures: Alt + wheel over the middle row",
            Box::new(move |a, ctl| {
                let (x, y) = {
                    let c = ctl.borrow();
                    let v = c.pr_view();
                    let mid = (v.h - crate::clip_editor::pianoroll::GRID_Y) / 2.0;
                    *wz3.borrow_mut() = (v.ppb, ((v.scroll + mid) / v.row_h) as f64, v.row_h, v.scroll);
                    (pr_origin().0 + v.gx + 200.0, pr_origin().1 + crate::clip_editor::pianoroll::GRID_Y + mid)
                };
                let w = a.window();
                dispatch(w, WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
                dispatch(w, WindowEvent::KeyPressed { text: Key::Alt.into() });
                dispatch(w, WindowEvent::PointerScrolled { position: LogicalPosition::new(x, y), delta_x: 0.0, delta_y: -200.0 });
                dispatch(w, WindowEvent::KeyReleased { text: Key::Alt.into() });
            }),
        ),
        Check(
            "Alt+wheel grew the rows by 1 + 200 * 0.001, the pitch row under the pointer stayed, time unchanged",
            Box::new(move |c, _| {
                let (ppb, row_at, row_h, _) = *wz4.borrow();
                let v = c.pr_view();
                let mid = (v.h - crate::clip_editor::pianoroll::GRID_Y) / 2.0;
                let ok = ((v.row_h / row_h) - 1.2).abs() < 1e-3
                    && (((v.scroll + mid) / v.row_h) as f64 - row_at).abs() < 1e-3
                    && ((v.ppb - ppb) / ppb).abs() < 1e-9;
                ok.then_some(()).ok_or(format!(
                    "row_h {row_h} -> {}, row at {row_at} -> {}, ppb {ppb} -> {}",
                    v.row_h,
                    (v.scroll + mid) / v.row_h,
                    v.ppb
                ))
            }),
        ),
        DoC(
            "zoom gestures: Ctrl + wheel (a trackpad pinch) out by far, then in a little",
            Box::new(move |a, ctl| {
                let (x, y) = {
                    let c = ctl.borrow();
                    let v = c.pr_view();
                    *wz5.borrow_mut() = (v.ppb, 0.0, v.row_h, v.scroll);
                    (pr_origin().0 + v.gx + 200.0, pr_origin().1 + v.h / 2.0)
                };
                let w = a.window();
                dispatch(w, WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
                dispatch(w, WindowEvent::KeyPressed { text: Key::Control.into() });
                dispatch(w, WindowEvent::PointerScrolled { position: LogicalPosition::new(x, y), delta_x: 0.0, delta_y: -1000.0 });
                dispatch(w, WindowEvent::KeyReleased { text: Key::Control.into() });
            }),
        ),
        Check(
            "one big pinch out is capped at x0.1 and the zoom stops at the fit",
            Box::new(move |c, _| {
                let (ppb, ..) = *wz6.borrow();
                let v = c.pr_view();
                let fit =
                    crate::clip_editor::pianoroll::PrView::fit(c.pr.size, c.pr_clip().map_or(0, |m| m.length) as f64 / PPQ as f64, 0.0).ppb;
                ((v.ppb - (ppb * 0.1).max(fit)).abs() < 1e-6 && v.ppb >= fit - 1e-9)
                    .then_some(())
                    .ok_or(format!("ppb {ppb} -> {} fit {fit}", v.ppb))
            }),
        ),
        DoC(
            "zoom gestures: pinch in by 20 %, then the zoom commands",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let v = c.pr_view();
                *wz7.borrow_mut() = (v.ppb, v.beat_at(300.0), v.row_h, v.scroll);
                c.pr_zoom_at(1.2, 1.0, 300.0, 100.0);
            }),
        ),
        Check(
            "pinch zoomed time by 1.2 around x = 300",
            Box::new(move |c, _| {
                let (ppb, at, ..) = *wz8.borrow();
                let v = c.pr_view();
                (((v.ppb / ppb) - 1.2).abs() < 1e-3 && (v.beat_at(300.0) - at).abs() < 1e-6)
                    .then_some(())
                    .ok_or(format!("ppb {ppb} -> {}", v.ppb))
            }),
        ),
        DoC(
            "zoom commands: horizontal out 0.1 from slider 0.7, vertical in 0.1 from 0.3, then 3 x out at 0.0",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.pr_zoom(1, 0.7);
                c.pr_zoom(0, 0.3);
                c.pr_zoom_step(false, 1);
                c.pr_zoom_step(true, 0);
                wz9.set(c.pr_zoom_values());
                c.pr_zoom(1, 0.0);
                for _ in 0..3 {
                    c.pr_zoom_step(false, 1);
                }
            }),
        ),
        Check(
            "each command moved its slider by exactly 0.1, and zooming out at the fit stays at 0 (clamped)",
            Box::new(move |c, _| {
                let (vz, hz) = wz10.get();
                let (_, h0) = c.pr_zoom_values();
                ((vz - 0.4).abs() < 1e-3 && (hz - 0.6).abs() < 1e-3 && h0 == 0.0).then_some(()).ok_or(format!("v {vz} h {hz} then {h0}"))
            }),
        ),
        DoC(
            "zoom gestures: back to fit and the default rows",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                (c.pr.hzoom, c.pr.vzoom, c.pr.scroll) = (0.0, None, zm6.get().0);
                c.ui_dirty = true;
            }),
        ),
        DoC(
            "typing: click the grid (focus), press K",
            Box::new(move |a, ctl| {
                let (x, y) = pr_xy(ctl, 2.9, 50);
                click(a, x, y);
                hp3.set(ctl.borrow().doc.history_labels().len());
                key(a, "k", false, false);
            }),
        ),
        Check(
            "K turned musical typing on, the header button shows it",
            Box::new(|c, a| (c.typing.active && a.global::<Studio>().get_typing_on()).then_some(()).ok_or("typing off".into())),
        ),
        Do(
            "hold A and D (no release yet), then an auto-repeat of A",
            Box::new(|a| {
                let w = a.window();
                dispatch(w, WindowEvent::KeyPressed { text: "a".into() });
                dispatch(w, WindowEvent::KeyPressed { text: "d".into() });
                dispatch(w, WindowEvent::KeyPressRepeated { text: "a".into() });
            }),
        ),
        Check(
            "two notes sound (C3 = 48 and E3 = 52, one preview each), both keys lit, the repeat did not sound again, no edit",
            Box::new(move |c, _| {
                let held = c.engine.preview().notes;
                let lit = c.typing.lit();
                (held == 2 && lit == (1u128 << 48 | 1u128 << 52) && c.doc.history_labels().len() == hp4.get())
                    .then_some(())
                    .ok_or(format!("held {held} lit {lit:#x}"))
            }),
        ),
        Check(
            "the piano roll scene draws both keys pressed",
            Box::new(|c, _| {
                let notes = c.pr_notes();
                let lit = c.pr_scene(1.0, &notes).map_or(0, |s| s.lit);
                (lit == (1u128 << 48 | 1u128 << 52)).then_some(()).ok_or(format!("lit {lit:#x}"))
            }),
        ),
        Do(
            "release A, press X (octave up) and A again",
            Box::new(|a| {
                let w = a.window();
                dispatch(w, WindowEvent::KeyReleased { text: "a".into() });
                dispatch(w, WindowEvent::KeyPressed { text: "x".into() });
                dispatch(w, WindowEvent::KeyReleased { text: "x".into() });
                dispatch(w, WindowEvent::KeyPressed { text: "a".into() });
            }),
        ),
        Check(
            "C4 (60) and E3 (52) sound: the release let go of C3, X moved the octave up",
            Box::new(|c, _| {
                let held = c.engine.preview().notes;
                (held == 2 && c.typing.lit() == (1u128 << 60 | 1u128 << 52) && c.typing.octave == 4).then_some(()).ok_or(format!(
                    "held {held} lit {:#x} octave {}",
                    c.typing.lit(),
                    c.typing.octave
                ))
            }),
        ),
        Do(
            "release A and D, press C then V",
            Box::new(|a| {
                let w = a.window();
                for k in ["a", "d"] {
                    dispatch(w, WindowEvent::KeyReleased { text: k.into() });
                }
                dispatch(w, WindowEvent::KeyPressed { text: "c".into() });
                dispatch(w, WindowEvent::KeyReleased { text: "c".into() });
            }),
        ),
        Check(
            "nothing sounds, C played softer by 10/127 (default 0.7)",
            Box::new(|c, _| {
                let held = c.engine.preview().notes;
                (held == 0 && c.typing.lit() == 0 && (c.typing.velocity - (0.7 - 10.0 / 127.0)).abs() < 1e-4)
                    .then_some(())
                    .ok_or(format!("held {held} velocity {}", c.typing.velocity))
            }),
        ),
        Do(
            "V (loud), Z (octave down), then K: a note, not the toggle",
            Box::new(|a| {
                let w = a.window();
                for k in ["v", "z"] {
                    dispatch(w, WindowEvent::KeyPressed { text: k.into() });
                    dispatch(w, WindowEvent::KeyReleased { text: k.into() });
                }
                dispatch(w, WindowEvent::KeyPressed { text: "k".into() });
            }),
        ),
        Check(
            "velocity back to 0.7, octave 3, typing still on and K sounds C4 (60) while held",
            Box::new(|c, _| {
                let ok = c.typing.active
                    && c.typing.octave == 3
                    && (c.typing.velocity - 0.7).abs() < 1e-4
                    && c.typing.lit() == 1u128 << 60
                    && c.engine.preview().notes == 1;
                ok.then_some(()).ok_or(format!(
                    "active {} octave {} velocity {} lit {:#x}",
                    c.typing.active,
                    c.typing.octave,
                    c.typing.velocity,
                    c.typing.lit()
                ))
            }),
        ),
        DoC(
            "typing: release K, click the header button (off), press A",
            Box::new(|a, _| {
                let w = a.window();
                dispatch(w, WindowEvent::KeyReleased { text: "k".into() });
                click(a, win().0 - 63.0 + 12.5, 51.5);
                dispatch(w, WindowEvent::KeyPressed { text: "a".into() });
                dispatch(w, WindowEvent::KeyReleased { text: "a".into() });
            }),
        ),
        Check(
            "typing off: the header button is off and A sounds nothing (it is the Show / hide automation key again)",
            Box::new(move |c, a| {
                let ok = !c.typing.active && !a.global::<Studio>().get_typing_on() && c.engine.preview().notes == 0 && c.typing.lit() == 0;
                (ok && c.auto.shown && c.doc.history_labels().len() == hp5.get()).then_some(()).ok_or(format!(
                    "active {} held {} automation shown {}",
                    c.typing.active,
                    c.engine.preview().notes,
                    c.auto.shown
                ))
            }),
        ),
        DoC(
            "pen back on and automation hidden for the sections after",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.pr.pen = true;
                c.auto_toggle_shown();
            }),
        ),
        DoC(
            "click the E3 note at beat 0, press Up",
            Box::new(|a, ctl| {
                let (x, y) = pr_xy(ctl, 0.1, 52);
                click(a, x, y);
                key(a, Key::UpArrow, false, false);
            }),
        ),
        Check(
            "↑ transposed only the selected note (52 -> 53), one undo step",
            Box::new(move |c, _| {
                let n = notes_of(c);
                one_step(h6.clone(), "Transpose Notes")(c)?;
                let first = n.iter().find(|n| n.start == 0).ok_or("no note at 0")?;
                (first.pitch == 53 && n.iter().filter(|n| n.pitch == 52).count() == 1).then_some(()).ok_or(format!("{n:?}"))
            }),
        ),
        DoC(
            "Shift+Up (octave), then B (pen off) and click empty grid (deselect)",
            Box::new(|a, ctl| {
                key(a, Key::UpArrow, false, true);
                key(a, "b", false, false);
                let (x, y) = pr_xy(ctl, 2.9, 50);
                click(a, x, y);
            }),
        ),
        Check(
            "⇧↑ moved it an octave (65), pen off, nothing selected; record notes",
            Box::new(move |c, _| {
                let n = notes_of(c);
                *sv1.borrow_mut() = (n.clone(), instrument_clip(c).map(|m| m.length).unwrap_or(0));
                h14.set(c.doc.history_labels().len());
                (n.iter().any(|n| n.start == 0 && n.pitch == 65) && !c.pr.pen && c.pr.selected.is_empty())
                    .then_some(())
                    .ok_or(format!("{n:?}"))
            }),
        ),
        DoC(
            "Scale: click the root note in the footer, pick Eb",
            Box::new(|a, _| {
                click(a, pr_origin().0 + 883.5 + 3.0, bottom_end() - 54.5 + 30.0 + 7.0);
                a.global::<Studio>().invoke_clip_menu_pick(5);
            }),
        ),
        Check(
            "the clip keeps Eb (scale type from the project key: Major), one undo step, footer reads Eb Major",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let scale = instrument_clip(c).and_then(|m| m.scale).ok_or("no clip scale")?;
                let key = scale.key.ok_or("no key")?;
                (key.root == 5
                    && key.kind == 0
                    && !scale.highlight
                    && c.doc.undo_label() == Some("Clip Scale")
                    && s.get_pr_scale_root() == "Eb"
                    && s.get_pr_scale_type() == "Major")
                    .then_some(())
                    .ok_or(format!("{scale:?} {:?} {} {}", c.doc.undo_label(), s.get_pr_scale_root(), s.get_pr_scale_type()))
            }),
        ),
        Do("click the footer Scale switch", Box::new(|a| click(a, pr_origin().0 + 914.5 + 10.0, bottom_end() - 54.5 + 13.0 + 7.0))),
        Check(
            "Scale highlight on, the Scale button shows above the keys, rows unchanged",
            Box::new(|c, a| {
                let on = instrument_clip(c).and_then(|m| m.scale).is_some_and(|s| s.highlight && !s.fold);
                (on && a.global::<Studio>().get_pr_scale_on() && !c.pr_view().rows.folded())
                    .then_some(())
                    .ok_or(format!("{:?}", instrument_clip(c).map(|m| m.scale)))
            }),
        ),
        Do("click Scale above the keys", Box::new(|a| click(a, pr_origin().0 + 6.5 + 19.0, bottom_y() + 27.0 + 27.5 + 30.0 + 8.0))),
        Check(
            "scale rows: only Eb Major pitches plus rows holding notes",
            Box::new(|c, _| {
                let m = instrument_clip(c).ok_or("clip gone")?;
                let v = c.pr_view();
                let key = m.scale.and_then(|s| s.key).ok_or("no key")?;
                let shown: Vec<i32> = (0..v.rows.len())
                    .map(|i| {
                        v.pitch_at(crate::clip_editor::pianoroll::GRID_Y + i as f32 * crate::clip_editor::pianoroll::ROW_H - v.scroll + 1.0)
                    })
                    .collect();
                let ok = m.scale.is_some_and(|s| s.fold)
                    && v.rows.folded()
                    && shown.iter().all(|&p| key.contains(p) || m.notes.iter().any(|n| n.pitch as i32 == p))
                    && m.notes.iter().all(|n| shown.contains(&(n.pitch as i32)));
                ok.then_some(()).ok_or(format!("{} rows", v.rows.len()))
            }),
        ),
        Do("click the footer Scale switch again", Box::new(|a| click(a, pr_origin().0 + 914.5 + 10.0, bottom_end() - 54.5 + 13.0 + 7.0))),
        Check(
            "Scale off restores chromatic rows and resets the Scale button",
            Box::new(|c, a| {
                let s = instrument_clip(c).and_then(|m| m.scale).unwrap_or_default();
                (!s.highlight && !s.fold && !c.pr_view().rows.folded() && !a.global::<Studio>().get_pr_scale_on())
                    .then_some(())
                    .ok_or(format!("{s:?}"))
            }),
        ),
        Do(
            "undo the four scale edits",
            Box::new(|a| {
                for _ in 0..4 {
                    key(a, "z", true, false);
                }
            }),
        ),
        Check(
            "undo cleared the clip's scale view",
            Box::new(|c, _| instrument_clip(c).is_some_and(|m| m.scale.is_none()).then_some(()).ok_or("scale still set".into())),
        ),
        Do("keyboard: Tab to the footer Loop switch", Box::new(|a| tab_to(a, 0))),
        Check(
            "Tab reached the Loop switch",
            Box::new(|_, a| {
                (a.global::<Studio>().get_footer_focus() == 0)
                    .then_some(())
                    .ok_or(format!("focus {}", a.global::<Studio>().get_footer_focus()))
            }),
        ),
        Do("Space", Box::new(|a| key(a, " ", false, false))),
        Check(
            "Space toggled Loop off (and played nothing)",
            Box::new(|c, _| {
                let l = instrument_clip(c).and_then(|m| m.clip_loop).ok_or("no loop")?;
                (!l.on && !c.engine.transport().playing && c.doc.undo_label() == Some("Clip Loop"))
                    .then_some(())
                    .ok_or(format!("{l:?} playing {}", c.engine.transport().playing))
            }),
        ),
        Do("Return", Box::new(|a| key(a, Key::Return, false, false))),
        Check(
            "Return toggled Loop back on",
            Box::new(|c, _| instrument_clip(c).and_then(|m| m.clip_loop).is_some_and(|l| l.on).then_some(()).ok_or("loop off".into())),
        ),
        Do("keyboard: Tab on to the Root note", Box::new(|a| tab_to(a, 2))),
        Do("Down", Box::new(|a| key(a, Key::DownArrow, false, false))),
        Check(
            "Down picked the next root (C#), one \"Clip Scale\" step",
            Box::new(|c, a| {
                let k = instrument_clip(c).and_then(|m| m.scale).and_then(|s| s.key).ok_or("no key")?;
                (k.root == 1 && a.global::<Studio>().get_pr_scale_root() == "C#" && c.doc.undo_label() == Some("Clip Scale"))
                    .then_some(())
                    .ok_or(format!("{k:?}"))
            }),
        ),
        Do("End", Box::new(|a| key(a, Key::End, false, false))),
        Check(
            "End picked the last root (B)",
            Box::new(|_, a| {
                (a.global::<Studio>().get_pr_scale_root() == "B").then_some(()).ok_or(a.global::<Studio>().get_pr_scale_root().to_string())
            }),
        ),
        Do(
            "Up, then Tab to the Scale type, End and Home",
            Box::new(|a| {
                key(a, Key::UpArrow, false, false);
                tab_to(a, 3);
                key(a, Key::End, false, false);
                key(a, Key::Home, false, false);
            }),
        ),
        Check(
            "Up picked Bb; End then Home came back to the first scale type (Major)",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let k = instrument_clip(c).and_then(|m| m.scale).and_then(|s| s.key).ok_or("no key")?;
                (s.get_pr_scale_root() == "Bb" && k.kind == 0 && s.get_pr_scale_type() == "Major").then_some(()).ok_or(format!(
                    "{} {}",
                    s.get_pr_scale_root(),
                    s.get_pr_scale_type()
                ))
            }),
        ),
        Do("Return on the Scale type", Box::new(|a| key(a, Key::Return, false, false))),
        Check("Return opened the Scale type menu", Box::new(|c, _| (c.pr.menu == 9).then_some(()).ok_or(format!("menu {}", c.pr.menu)))),
        Do("Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "Escape closed the menu and gave the keys back to the shortcuts",
            Box::new(|c, a| {
                (c.pr.menu == -1 && a.global::<Studio>().get_footer_focus() == -1).then_some(()).ok_or(format!(
                    "menu {} focus {}",
                    c.pr.menu,
                    a.global::<Studio>().get_footer_focus()
                ))
            }),
        ),
        DoC(
            "undo the keyboard edits (two Loop, five Scale)",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                for _ in 0..7 {
                    c.undo();
                }
            }),
        ),
        Check(
            "keyboard edits undone",
            Box::new(|c, _| {
                let m = instrument_clip(c).ok_or("clip gone")?;
                (m.scale.is_none() && m.clip_loop.is_some_and(|l| l.on)).then_some(()).ok_or(format!("{:?} {:?}", m.scale, m.clip_loop))
            }),
        ),
        Check(
            "a new MIDI clip loops over the whole clip; footer Loop on",
            Box::new(|c, a| {
                let m = instrument_clip(c).ok_or("clip gone")?;
                let l = m.clip_loop.ok_or("no loop")?;
                (l.on && l.start == 0 && l.end == m.length && a.global::<Studio>().get_pr_loop_on())
                    .then_some(())
                    .ok_or(format!("{l:?} len {}", m.length))
            }),
        ),
        DoC(
            "drag the loop bar's end one beat left",
            Box::new(|a, ctl| {
                let end = ctl.borrow().pr_loop().map_or(0, |l| l.end) as f64 / PPQ as f64;
                let (x, _) = pr_xy(ctl, end, 60);
                let (x1, _) = pr_xy(ctl, end - 1.0, 60);
                let y = pr_origin().1 + (crate::clip_editor::pianoroll::BAR_Y.0 + crate::clip_editor::pianoroll::BAR_Y.1) / 2.0;
                drag(a, x - 1.0, y, x1 - 1.0, y);
            }),
        ),
        Check(
            "the loop ends a beat earlier, the clip keeps its length, one \"Clip Loop\" step",
            Box::new(|c, _| {
                let m = instrument_clip(c).ok_or("clip gone")?;
                let l = m.clip_loop.ok_or("no loop")?;
                (l.on && l.start == 0 && l.end == m.length - PPQ && c.doc.undo_label() == Some("Clip Loop")).then_some(()).ok_or(format!(
                    "{l:?} len {} {:?}",
                    m.length,
                    c.doc.undo_label()
                ))
            }),
        ),
        Do("click the footer Loop switch (off)", Box::new(|a| click(a, pr_origin().0 + 202.0 + 10.0, bottom_end() - 54.5 + 13.0 + 7.0))),
        Check(
            "Loop off: the clip plays once, to the old loop end; footer Loop off",
            Box::new(|c, a| {
                let m = instrument_clip(c).ok_or("clip gone")?;
                let l = m.clip_loop.ok_or("no loop")?;
                (!l.on && m.length == l.end && !a.global::<Studio>().get_pr_loop_on())
                    .then_some(())
                    .ok_or(format!("{l:?} len {}", m.length))
            }),
        ),
        Do("click the footer Loop switch (on)", Box::new(|a| click(a, pr_origin().0 + 202.0 + 10.0, bottom_end() - 54.5 + 13.0 + 7.0))),
        Check(
            "Loop on again: the kept range and the length the clip had while looping",
            Box::new(|c, _| {
                let m = instrument_clip(c).ok_or("clip gone")?;
                let l = m.clip_loop.ok_or("no loop")?;
                (l.on && l.end == m.length - PPQ).then_some(()).ok_or(format!("{l:?} len {}", m.length))
            }),
        ),
        Do(
            "undo the three loop edits",
            Box::new(|a| {
                for _ in 0..3 {
                    key(a, "z", true, false);
                }
            }),
        ),
        Check(
            "undo restored the whole-clip loop",
            Box::new(|c, _| {
                let m = instrument_clip(c).ok_or("clip gone")?;
                (m.clip_loop == Some(dstudio_core::midi::ClipLoop::whole(m.length)))
                    .then_some(())
                    .ok_or(format!("{:?} len {}", m.clip_loop, m.length))
            }),
        ),
        Do("click Double", Box::new(|a| click(a, pr_origin().0 + 270.5 + 10.0, bottom_y() + 41.0))),
        Check(
            "Double: 2x notes and 2x clip length in ONE undo step",
            Box::new(move |c, _| {
                let (before, len) = sv2.borrow().clone();
                let m = instrument_clip(c).ok_or("clip gone")?;
                one_step(h7.clone(), "Double")(c)?;
                (m.notes.len() == 2 * before.len() && m.length == 2 * len).then_some(()).ok_or(format!(
                    "{} notes, len {}",
                    m.notes.len(),
                    m.length
                ))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "undo restored the notes and the clip length exactly",
            Box::new(move |c, _| {
                let (before, len) = saved.borrow().clone();
                let m = instrument_clip(c).ok_or("clip gone")?;
                h15.set(c.doc.history_labels().len());
                (m.notes == before && m.length == len).then_some(()).ok_or(format!("{} notes len {}", m.notes.len(), m.length))
            }),
        ),
        DoC(
            "select the clip in the lane, Cmd+D",
            Box::new(move |a, ctl| {
                let (x, y) = lane_xy(ctl, 2.0, 1);
                click(a, x, y);
                key(a, "d", true, false);
            }),
        ),
        Check(
            "⌘D duplicated the clip right after itself (same notes), copy selected",
            Box::new(move |c, _| {
                let t = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).ok_or("no inst")?;
                one_step(h8.clone(), "Duplicate Clip")(c)?;
                let ok = t.midi_clips.len() == 2
                    && t.midi_clips[1].start == t.midi_clips[0].end()
                    && t.midi_clips[1].notes == t.midi_clips[0].notes
                    && c.selected_clip == Some(t.midi_clips[1].id);
                ok.then_some(()).ok_or(format!("{} clips", t.midi_clips.len()))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "right-click the clip",
            Box::new(move |a, ctl| {
                let (x, y) = lane_xy(ctl, 2.0, 1);
                let w = a.window();
                let p = LogicalPosition::new(x, y);
                dispatch(w, WindowEvent::PointerMoved { position: p });
                dispatch(w, WindowEvent::PointerPressed { position: p, button: PointerEventButton::Right });
                dispatch(w, WindowEvent::PointerReleased { position: p, button: PointerEventButton::Right });
            }),
        ),
        Check(
            "context menu open with Cut/Copy/Duplicate enabled and Split disabled",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let items = s.get_menu_items();
                let get = |i: usize| slint::Model::row_data(&items, i);
                let ok = s.get_menu_open()
                    && get(0).is_some_and(|m| m.label == "Cut" && m.enabled)
                    && get(2).is_some_and(|m| m.label == "Duplicate" && m.enabled)
                    && get(3).is_some_and(|m| m.label == "Split" && !m.enabled)
                    && instrument_clip(c).map(|m| m.id) == c.selected_clip;
                ok.then_some(()).ok_or(format!("open {} items {}", s.get_menu_open(), slint::Model::row_count(&items)))
            }),
        ),
        Do(
            "Escape closes the menu, Delete",
            Box::new(|a| {
                key(a, Key::Escape, false, false);
                key(a, Key::Delete, false, false);
            }),
        ),
        Check(
            "menu closed, clip deleted (RemoveMidiClip), piano roll closed",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                (!s.get_menu_open() && instrument_clip(c).is_none() && !s.get_pr_visible()).then_some(()).ok_or(format!(
                    "menu {} clip {:?}",
                    s.get_menu_open(),
                    instrument_clip(c).map(|m| m.id)
                ))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "undo restored the clip with its notes",
            Box::new(move |c, _| {
                let _ = (&h9, &h10, &h11, &h12);
                let n = notes_of(c);
                (instrument_clip(c).is_some() && n.len() == 4).then_some(()).ok_or(format!("{} notes", n.len()))
            }),
        ),
        DoC(
            "snap: the beat pin again for the sections after",
            Box::new(|_, ctl| ctl.borrow_mut().snap.grid = Some(crate::timeline::GridSize::Quarter)),
        ),
    ]
}

/// "Change project key?": a new key for a project with a key and MIDI clips asks first.
/// Cancel keeps the key, Don't transpose changes only the key, Transpose MIDI (Enter) moves
/// the notes too, in one undo step. Everything is undone at the end.
pub(super) fn key_change_steps() -> Vec<Step> {
    use Step::*;
    let start: Rc<std::cell::Cell<usize>> = Rc::new(std::cell::Cell::new(0));
    let (s1, s2) = (start.clone(), start.clone());
    fn pitches(c: &Controller) -> Vec<u8> {
        c.project().tracks.iter().flat_map(|t| &t.midi_clips).flat_map(|m| m.notes.iter().map(|n| n.pitch)).collect()
    }
    fn pick_d_minor(ctl: &Rc<RefCell<Controller>>) {
        let mut c = ctl.borrow_mut();
        c.key_menu_toggle();
        c.tf.key_minor = true;
        c.key_pick(2);
    }
    vec![
        DoC(
            "key change: C Major, a MIDI clip with a C, then pick D Minor in the key picker",
            Box::new(move |_, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    s1.set(c.doc.history_labels().len());
                    c.execute(dstudio_core::Command::SetProjectKey {
                        key: Some(dstudio_core::model::ProjectKey { root: 0, minor: false }),
                    });
                    if let Some(track) = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).map(|t| t.id) {
                        let mut clip = dstudio_core::MidiClip::empty(64 * dstudio_core::PPQ, 4 * dstudio_core::PPQ);
                        clip.notes = vec![dstudio_core::midi::Note {
                            id: 1,
                            pitch: 60,
                            start: 0,
                            length: dstudio_core::PPQ,
                            velocity: 100,
                            muted: false,
                        }];
                        c.execute(dstudio_core::Command::AddMidiClip { track, clip });
                    }
                }
                pick_d_minor(ctl);
            }),
        ),
        Check(
            "key change: the prompt asks, naming the clips and both keys; the key is still C",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let n = dstudio_core::key_change::midi_clip_count(c.project());
                let want = format!("Your project has {n} MIDI clip{}", if n == 1 { "" } else { "s" });
                (s.get_key_change_open()
                    && s.get_key_change_text().starts_with(&want)
                    && s.get_key_change_text().ends_with("from C Major to D Minor?")
                    && c.project().transport.key.is_some_and(|k| k.root == 0 && !k.minor))
                .then_some(())
                .ok_or(format!("open {} text {:?}", s.get_key_change_open(), s.get_key_change_text()))
            }),
        ),
        Do("key change: Escape (Cancel)", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "key change: closed, the key stays C Major and the notes stay",
            Box::new(|c, a| {
                (!a.global::<Studio>().get_key_change_open()
                    && c.project().transport.key.is_some_and(|k| k.root == 0 && !k.minor)
                    && pitches(c).contains(&60))
                .then_some(())
                .ok_or(format!("key {:?}", c.project().transport.key))
            }),
        ),
        DoC(
            "key change: pick D Minor again, click Don't transpose",
            Box::new(|a, ctl| {
                pick_d_minor(ctl);
                a.global::<Studio>().invoke_key_change_choose(1);
            }),
        ),
        Check(
            "key change: the key is D Minor, the C is where it was (Key Change)",
            Box::new(|c, _| {
                (c.project().transport.key.is_some_and(|k| k.root == 2 && k.minor)
                    && pitches(c).contains(&60)
                    && !pitches(c).contains(&62)
                    && c.key_change.is_none()
                    && c.doc.undo_label() == Some("Key Change"))
                .then_some(())
                .ok_or(format!("key {:?} undo {:?}", c.project().transport.key, c.doc.undo_label()))
            }),
        ),
        DoC(
            "key change: undo, pick D Minor again, press Enter (Transpose MIDI)",
            Box::new(|a, ctl| {
                ctl.borrow_mut().undo();
                pick_d_minor(ctl);
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "key change: the key is D Minor and the C moved up to D, in one undo step",
            Box::new(|c, a| {
                (c.project().transport.key.is_some_and(|k| k.root == 2 && k.minor)
                    && pitches(c).contains(&62)
                    && !pitches(c).contains(&60)
                    && !a.global::<Studio>().get_key_change_open()
                    && c.doc.undo_label() == Some("Key Change"))
                .then_some(())
                .ok_or(format!("key {:?} pitches {:?} undo {:?}", c.project().transport.key, pitches(c), c.doc.undo_label()))
            }),
        ),
        DoC(
            "key change: undo back to the start",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                for _ in s2.get()..c.doc.history_labels().len() {
                    c.undo();
                }
            }),
        ),
        Check(
            "key change: the project is as it was",
            Box::new(move |c, _| {
                (c.doc.history_labels().len() == start.get()).then_some(()).ok_or(format!("history {}", c.doc.history_labels().len()))
            }),
        ),
    ]
}

/// Piano-roll velocity lane: the toolbar toggle opens it under the grid; dragging a stem moves
/// the note's velocity, a sweep across empty lane paints the stems it passes; each gesture is one
/// undo step.
/// Bug: the piano roll showed only the first of several notes added one after another (a
/// double-click each, as by hand) until the panel was switched away and back. The bottom panel's
/// rounded corners make Slint keep it as a cached picture that it redraws only when one of its
/// properties changes; the note grid is our own texture, so a new note changed nothing it watched.
/// These steps look at the screen itself (a snapshot through Slint's caches), not the document.
pub(super) fn note_redraw_steps() -> Vec<Step> {
    use Step::*;
    let shots: Rc<RefCell<Vec<Shot>>> = Rc::default();
    let (s0, s1, s2, s3, s4) = (shots.clone(), shots.clone(), shots.clone(), shots.clone(), shots);
    let look = |slot: Rc<RefCell<Vec<Shot>>>| -> Box<dyn Fn(&AppWindow, &Ctl)> {
        Box::new(move |a, _| {
            if let Some(shot) = Shot::take(a) {
                slot.borrow_mut().push(shot);
            }
        })
    };
    // Double-click in the middle of beat `beat`'s first 1/16 on pitch `pitch` (pen off).
    let add = |beat: f64, pitch: i32| -> Box<dyn Fn(&AppWindow, &Ctl)> {
        Box::new(move |a, ctl| {
            let (x, y) = pr_xy(ctl, beat + 0.125, pitch);
            double_click(a, x, y);
        })
    };
    // Window points at the centres of the open clip's notes.
    fn note_centres(c: &Controller) -> Vec<(f32, f32)> {
        let v = c.pr_view();
        let notes = c.pr_clip().map(|m| m.notes.clone()).unwrap_or_default();
        notes
            .iter()
            .map(|n| {
                let (x, y, w, h) = v.note_rect(n);
                (pr_origin().0 + x + w / 2.0, pr_origin().1 + y + h / 2.0)
            })
            .collect()
    }
    let colours = |shot: &Shot, pts: &[(f32, f32)]| -> Vec<[u8; 3]> { pts.iter().filter_map(|&(x, y)| shot.at(x, y)).collect() };
    let centres: Rc<RefCell<Vec<(f32, f32)>>> = Rc::default();
    let (c1, c2, c3) = (centres.clone(), centres.clone(), centres);
    vec![
        DoC(
            "note redraw: a new instrument track with an empty MIDI clip open in the piano roll, pen off",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = false;
                let color = crate::controller::next_track_color(c.project());
                let track = dstudio_core::Track::new(dstudio_core::TrackId(0), TrackKind::Instrument, "Notes", color);
                c.execute(dstudio_core::Command::AddTrack { index: None, track });
                if let Some(t) = c.project().tracks.last().map(|t| t.id) {
                    c.select_track(t);
                }
                c.seek_beats(96.0);
                c.insert_and_open_midi_clip();
                c.snap.grid = Some(crate::timeline::GridSize::Sixteenth);
                (c.pr.pen, c.pr.vel_lane) = (false, false);
                // As a click does: the interface takes the new state before the next frame.
                c.update_ui(a);
            }),
        ),
        DoC(
            "note redraw: scroll D4 to the middle of the grid (once the editor has its size)",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let v = c.pr_view();
                c.pr.scroll =
                    (v.y_of(62) + v.scroll - crate::clip_editor::pianoroll::GRID_Y - (v.h - crate::clip_editor::pianoroll::GRID_Y) / 2.0)
                        .max(0.0);
                c.update_ui(a);
            }),
        ),
        Check(
            "note redraw: the empty clip is open",
            Box::new(|c, a| {
                (c.pr_clip().is_some_and(|m| m.notes.is_empty()) && a.global::<Studio>().get_pr_visible())
                    .then_some(())
                    .ok_or("no empty clip open".into())
            }),
        ),
        DoC("note redraw: look at the screen", look(s0)),
        DoC("note redraw: double-click C4 at beat 1", add(0.0, 60)),
        DoC("note redraw: double-click D4 at beat 2", add(1.0, 62)),
        DoC("note redraw: double-click E4 at beat 3", add(2.0, 64)),
        Check(
            "note redraw: the clip holds the 3 notes",
            Box::new(move |c, _| {
                *c1.borrow_mut() = note_centres(c);
                let got: Vec<u8> = c.pr_clip().map(|m| m.notes.iter().map(|n| n.pitch).collect()).unwrap_or_default();
                (got == [60, 62, 64]).then_some(()).ok_or(format!("pitches {got:?}"))
            }),
        ),
        DoC("note redraw: look at the screen again", look(s1)),
        Check(
            "note redraw: all 3 notes show on screen, not only the first",
            Box::new(move |_, _| {
                let (shots, pts) = (s2.borrow(), c2.borrow());
                let [before, after] = [0, 1].map(|i| shots.get(i).map(|s| colours(s, &pts)).unwrap_or_default());
                if pts.len() != 3 || before.len() != 3 || after.len() != 3 {
                    return Err(format!("{} notes, {} snapshots", pts.len(), shots.len()));
                }
                let diffs: Vec<u8> = before.iter().zip(&after).map(|(b, a)| px_diff(*b, *a)).collect();
                diffs
                    .iter()
                    .all(|&d| d > 40)
                    .then_some(())
                    .ok_or(format!("change at C4/D4/E4 {diffs:?} (before {before:?}, after {after:?})"))
            }),
        ),
        Do("note redraw: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        DoC("note redraw: look once more", look(s3)),
        Check(
            "note redraw: undo takes E4 off the screen, C4 and D4 stay",
            Box::new(move |c, _| {
                let shots = s4.borrow();
                let pts = note_centres(c);
                let gone = shots.first().zip(shots.get(1)).zip(shots.get(2));
                let Some(((before, drawn), now)) = gone else { return Err(format!("{} snapshots", shots.len())) };
                // Where E4 was: back to the empty grid. Where C4 and D4 are: still the drawn notes.
                let e4 = c3.borrow().get(2).copied().ok_or("no E4 centre")?;
                let (b, n) = (before.at(e4.0, e4.1).unwrap_or_default(), now.at(e4.0, e4.1).unwrap_or_default());
                let kept: Vec<u8> =
                    pts.iter().map(|&(x, y)| px_diff(drawn.at(x, y).unwrap_or_default(), now.at(x, y).unwrap_or_default())).collect();
                (pts.len() == 2 && px_diff(b, n) <= 12 && kept.iter().all(|&d| d <= 12))
                    .then_some(())
                    .ok_or(format!("E4 spot before {b:?} now {n:?}; C4/D4 change {kept:?}"))
            }),
        ),
    ]
}

pub(super) fn velocity_lane_steps() -> Vec<Step> {
    use crate::clip_editor::lanes::{LANE_H, LANE_HEAD, value_y, vel_y};
    use Step::*;
    use dstudio_core::Controller as Midi;
    let hist = Rc::new(Cell::new(0usize));
    let (h1, h2, h3) = (hist.clone(), hist.clone(), hist.clone());
    let clip: Rc<Cell<Option<dstudio_core::ClipId>>> = Rc::new(Cell::new(None));
    let (c0, c1, c2, c3, c4, c5) = (clip.clone(), clip.clone(), clip.clone(), clip.clone(), clip.clone(), clip.clone());
    let (c6, c7, c8, c9, c10) = (clip.clone(), clip.clone(), clip.clone(), clip.clone(), clip.clone());
    let vels = |c: &Controller, id: Option<dstudio_core::ClipId>| -> Vec<u8> {
        id.and_then(|id| c.project().midi_clip(id)).map(|m| m.notes.iter().map(|n| n.velocity).collect()).unwrap_or_default()
    };
    // Centre of the toolbar's velocity button (ui/pianoroll.slint: 280 from the panel's right edge).
    fn vel_button(ctl: &Ctl) -> (f32, f32) {
        (pr_origin().0 + ctl.borrow().pr.size.0 + 0.5 - 270.0, bottom_y() + 41.0)
    }
    // Window point on note `beat`'s stem at velocity `vel`.
    fn stem(ctl: &Ctl, beat: f64, vel: u8) -> (f32, f32) {
        let v = ctl.borrow().pr_view();
        (pr_origin().0 + v.x_of(beat), pr_origin().1 + vel_y(&v, vel))
    }
    vec![
        DoC(
            "velocity: a new instrument track with a MIDI clip of four quarter notes at velocity 100, open in the piano roll",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = false;
                // A track of its own: the first instrument track has a Drum Rack by now (step patterns).
                let color = crate::controller::next_track_color(c.project());
                let track = dstudio_core::Track::new(dstudio_core::TrackId(0), TrackKind::Instrument, "Keys", color);
                c.execute(dstudio_core::Command::AddTrack { index: None, track });
                let inst = c.project().tracks.last().map(|t| t.id);
                if let Some(t) = inst {
                    c.select_track(t);
                }
                c.seek_beats(64.0);
                let id = c.insert_midi_clip();
                if let Some(id) = id {
                    let notes = (0..4)
                        .map(|i| dstudio_core::Note {
                            id: i as u32 + 1,
                            pitch: 60 + 2 * i as u8,
                            start: i * PPQ,
                            length: PPQ / 2,
                            velocity: 100,
                            muted: false,
                        })
                        .collect();
                    c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
                }
                c.select_clip(id);
                c.bottom_tab = BottomTab::Clip;
                c.pr_sync_clip();
                c.pr.selected.clear();
                c.pr.vel_lane = false;
                c.ui_dirty = true;
                c0.set(id);
            }),
        ),
        Check(
            "velocity: the piano roll shows the clip, lane closed",
            Box::new(move |c, a| {
                let open = c.pr_clip().map(|m| m.id) == c1.get() && c1.get().is_some();
                (open && !c.pr.vel_lane && !a.global::<Studio>().get_pr_vel_lane()).then_some(()).ok_or(format!(
                    "pr clip {:?} lane {}",
                    c.pr_clip().map(|m| m.id),
                    c.pr.vel_lane
                ))
            }),
        ),
        DoC(
            "velocity: click the toolbar's velocity button",
            Box::new(|a, ctl| {
                let (x, y) = vel_button(ctl);
                click(a, x, y);
            }),
        ),
        Check(
            "velocity: the lane is open and the grid gave it its height",
            Box::new(move |c, a| {
                h1.set(c.doc.history_labels().len());
                let v = c.pr_view();
                let ok =
                    c.pr.vel_lane && a.global::<Studio>().get_pr_vel_lane() && v.lane == LANE_H && (v.h + v.lane - c.pr.size.1).abs() < 1.0;
                ok.then_some(()).ok_or(format!("lane {} grid h {} texture h {}", c.pr.vel_lane, v.h, c.pr.size.1))
            }),
        ),
        DoC(
            "velocity: drag note 2's stem up by 20",
            Box::new(|a, ctl| {
                let (x, y) = stem(ctl, 1.0, 100);
                let dy = stem(ctl, 1.0, 100).1 - stem(ctl, 1.0, 120).1;
                drag(a, x, y, x, y - dy);
            }),
        ),
        Check(
            "velocity: note 2 at 120, the rest at 100, note 2 selected, one Note Velocity step",
            Box::new(move |c, _| {
                let got = vels(c, c2.get());
                let n = c.doc.history_labels().len();
                let (was, last) = (h2.get(), c.doc.undo_label());
                h2.set(n);
                let ok = got == [100, 120, 100, 100]
                    && c.pr.selected.len() == 1
                    && c.pr.selected.contains(&2)
                    && n == was + 1
                    && last == Some("Note Velocity");
                ok.then_some(()).ok_or(format!("vels {got:?} sel {:?} history {was} -> {n} last {last:?}", c.pr.selected))
            }),
        ),
        DoC(
            "velocity: clear the selection, sweep the lane at 40 from beat 1.5 past beat 3 with the pencil",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.pr.selected.clear();
                    c.pr.pen = true;
                }
                let (x0, y) = stem(ctl, 1.5, 40);
                let (x1, _) = stem(ctl, 3.0, 40);
                drag(a, x0, y, x1 + 2.0, y);
                ctl.borrow_mut().pr.pen = false;
            }),
        ),
        Check(
            "velocity: notes 3 and 4 at 40, notes 1 and 2 kept, one more step",
            Box::new(move |c, _| {
                let got = vels(c, c3.get());
                let n = c.doc.history_labels().len();
                let ok = got == [100, 120, 40, 40] && n == h3.get() + 1 && c.doc.undo_label() == Some("Note Velocity");
                ok.then_some(()).ok_or(format!("vels {got:?} history {n} (was {})", h3.get()))
            }),
        ),
        DoC(
            "velocity: undo twice",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                c.undo();
            }),
        ),
        Check(
            "velocity: all four back at 100",
            Box::new(move |c, _| {
                let got = vels(c, c4.get());
                (got == [100, 100, 100, 100]).then_some(()).ok_or(format!("vels {got:?}"))
            }),
        ),
        DoC(
            "lanes: with the pointer, a box around the stems of notes 2 and 3 selects them",
            Box::new(|a, ctl| {
                ctl.borrow_mut().pr.selected.clear();
                let ((x0, y0), (x1, y1)) = (stem(ctl, 0.6, 125), stem(ctl, 2.4, 60));
                drag(a, x0, y0, x1, y1);
            }),
        ),
        Check(
            "lanes: the two notes are selected, no velocity changed",
            Box::new(move |c, _| {
                let got = vels(c, c6.get());
                (c.pr.selected == [2, 3].into() && got == [100; 4]).then_some(()).ok_or(format!("sel {:?} vels {got:?}", c.pr.selected))
            }),
        ),
        DoC(
            "lanes: open the list by the lane's name",
            Box::new(|a, ctl| {
                let y = pr_origin().1 + ctl.borrow().pr_view().h + 14.0;
                click(a, pr_origin().0 + 20.0, y);
            }),
        ),
        DoC(
            "lanes: click Pitchbend, above the name",
            Box::new(|a, ctl| {
                assert_eq!(ctl.borrow().pr.menu, 10);
                // Six rows of 20.4 end 1.7 + 3.4 above the header; Pitchbend is the third.
                let y = pr_origin().1 + ctl.borrow().pr_view().h - 5.1 - 3.5 * 20.4;
                click(a, pr_origin().0 + 30.0, y);
            }),
        ),
        Check(
            "lanes: the pitch bend lane shows, with its tool and axis",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let axis: Vec<String> = s.get_pr_lane_axis().iter().map(|l| l.text.to_string()).collect();
                (c.pr.lane == Some(Midi::PitchBend)
                    && s.get_pr_lane_tool()
                    && s.get_pr_lane_name() == "Pitchbend"
                    && axis == ["+1", "0", "-1"])
                .then_some(())
                .ok_or(format!("lane {:?} axis {axis:?}", c.pr.lane))
            }),
        ),
        DoC(
            "lanes: drag the lane's top edge up by 40",
            Box::new(|a, ctl| {
                let (x, y) = (pr_origin().0 + 400.0, pr_origin().1 + ctl.borrow().pr_view().h);
                drag(a, x, y, x, y - 40.0);
            }),
        ),
        DoC(
            "lanes: the pencil, dragged from beat 0 at the bottom to beat 1 at the top",
            Box::new(move |a, ctl| {
                assert!((ctl.borrow().pr_view().lane - LANE_H - 40.0).abs() < 1.5, "lane {}", ctl.borrow().pr_view().lane);
                assert!(ctl.borrow().pr_view().lane > LANE_HEAD);
                ctl.borrow_mut().pr.pen = true;
                let at = |beat: f64, value: u16| {
                    let v = ctl.borrow().pr_view();
                    (pr_origin().0 + v.x_of(beat), pr_origin().1 + value_y(&v, value, 16_383))
                };
                let ((x0, y0), (x1, y1)) = (at(0.0, 0), at(1.0, 16_383));
                drag(a, x0, y0, x1, y1);
                ctl.borrow_mut().pr.pen = false;
            }),
        ),
        Check(
            "lanes: a point on every grid step, rising from the bottom to the top, in one step",
            Box::new(move |c, _| {
                let points = c7.get().and_then(|id| c.project().midi_clip(id)).map(|m| m.controller_points(Midi::PitchBend).to_vec());
                let points = points.unwrap_or_default();
                let g = c.pr_snap_ticks(&c.pr_view());
                let ok = points.len() as i64 == PPQ / g + 1
                    && points.windows(2).all(|w| w[1].at - w[0].at == g && w[1].value > w[0].value)
                    && (points[0].value < 200 && points.last().is_some_and(|p| p.value > 16_200))
                    && c.doc.undo_label() == Some("Edit Controller");
                ok.then_some(()).ok_or(format!("{points:?} last {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "lanes: a box around every point, then Delete",
            Box::new(|a, ctl| {
                let v = ctl.borrow().pr_view();
                let (o, floor) = (pr_origin(), v.h + v.lane - 3.0);
                drag(a, o.0 + v.x_of(1.5), o.1 + v.h + LANE_HEAD + 2.0, o.0 + v.x_of(0.0) - 6.0, o.1 + floor);
                assert!(ctl.borrow_mut().pr_delete_notes());
            }),
        ),
        Check(
            "lanes: the points are gone, the notes are not",
            Box::new(move |c, _| {
                let m = c8.get().and_then(|id| c.project().midi_clip(id)).ok_or("no clip")?;
                (m.controllers.is_empty() && m.notes.len() == 4).then_some(()).ok_or(format!("{:?}", m.controllers))
            }),
        ),
        DoC(
            "swing: note 2 half a beat in; pick 1/8 in the footer's Swing and drag its Amount up to 50 %",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.undo();
                    c.undo();
                    let Some(m) = c9.get().and_then(|id| c.project().midi_clip(id)).cloned() else { return };
                    let notes = m.notes.iter().map(|n| dstudio_core::Note { start: if n.id == 2 { PPQ / 2 } else { n.start }, ..*n });
                    let cmd = dstudio_core::Command::SetMidiNotes { clip: m.id, notes: notes.collect() };
                    c.execute(cmd);
                }
                let y = bottom_end() - 54.5 + 30.0 + 7.0;
                click(a, pr_origin().0 + 387.0 + 8.0, y);
                a.global::<Studio>().invoke_clip_menu_pick(0);
                drag(a, pr_origin().0 + 465.0 + 5.0, y, pr_origin().0 + 465.0 + 5.0, y - 50.0 * 0.85);
            }),
        ),
        Check(
            "swing: the note plays and shows an eighth of a beat late, and is still written on the grid",
            Box::new(move |c, a| {
                let m = c10.get().and_then(|id| c.project().midi_clip(id)).ok_or("no clip")?;
                let (note, plays) = (m.notes[1], m.playing_notes()[1].start);
                let shown = c.pr_view().note_rect(&note).0 - c.pr_view().x_of(0.625);
                let text = a.global::<Studio>().get_pr_swing_text();
                (note.start == PPQ / 2
                    && plays == PPQ / 2 + PPQ / 8
                    && shown.abs() < 0.1
                    && text == "50%"
                    && c.doc.undo_label() == Some("Swing"))
                .then_some(())
                .ok_or(format!("{:?} written {} plays {plays} shown off by {shown} {text}", m.swing, note.start))
            }),
        ),
        DoC(
            "lanes: undo all three, back to the velocities at the usual height",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                c.undo();
                c.undo();
                c.lane_pick(0);
                c.pr.lane_h = LANE_H;
            }),
        ),
        DoC(
            "velocity: click the toolbar button again",
            Box::new(|a, ctl| {
                let (x, y) = vel_button(ctl);
                click(a, x, y);
            }),
        ),
        Check(
            "velocity: the lane is closed and the grid has its height back",
            Box::new(move |c, a| {
                let v = c.pr_view();
                let ok = !c.pr.vel_lane && !a.global::<Studio>().get_pr_vel_lane() && (v.h - c.pr.size.1).abs() < 1.0 && c5.get().is_some();
                ok.then_some(()).ok_or(format!("lane {} grid h {} texture h {}", c.pr.vel_lane, v.h, c.pr.size.1))
            }),
        ),
    ]
}
