//! Self-test sections: the step sequencer and the pattern library.

use super::harness::*;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::library::{self, PartType};
use dstudio_core::steer::Control;
use dstudio_core::{PPQ, TrackKind};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

/// Window point at the centre of step-sequencer cell (row, step): editor at window (260, 452).
fn seq_xy(a: &AppWindow, row: u16, step: u16) -> (f32, f32) {
    let s = a.global::<Studio>();
    let (pitch, w, scroll) = (s.get_seq_col_pitch(), s.get_seq_cell_w(), s.get_seq_scroll_y());
    (
        pr_origin().0 + crate::clip_editor::stepseq::COL_X0 + step as f32 * pitch + w / 2.0,
        bottom_y() + 27.0 + crate::clip_editor::stepseq::ROW_Y0 + row as f32 * crate::clip_editor::stepseq::ROW_PITCH + 9.75 - scroll,
    )
}

fn seq_clip(c: &Controller) -> Option<dstudio_core::MidiClip> {
    c.pr_clip().filter(|m| m.pattern.is_some()).cloned()
}

fn seq_cells(c: &Controller) -> Vec<(u8, u16)> {
    seq_clip(c).and_then(|m| m.pattern).map(|p| p.cells.iter().map(|x| (x.key, x.step)).collect()).unwrap_or_default()
}

/// Step sequencer: a Drum Rack track makes pattern clips; cells, lanes, M / S, footer menus,
/// Double, the Piano roll tab and conversion, each one undo step. Restores the track's
/// instrument and removes its clip at the end.
pub(super) fn step_sequencer_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    let prev: Rc<RefCell<Option<dstudio_core::Device>>> = Rc::new(RefCell::new(None));
    fn one(hc: &Rc<Cell<usize>>, c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let was = hc.get();
        hc.set(n);
        (n == was + 1 && c.doc.undo_label() == Some(label))
            .then_some(())
            .ok_or(format!("history {was} -> {n}, last {:?} (want {label})", c.doc.undo_label()))
    }
    let h = |_: u8| hist.clone();
    let (h0, h1, h2, h3, h4, h5, h6, h7, h8, h9) = (h(0), h(1), h(2), h(3), h(4), h(5), h(6), h(7), h(8), h(9));
    let (p0, p1) = (prev.clone(), prev);
    vec![
        Do("seq: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "seq: instrument track gets a Drum Rack; Cmd+Shift+M at bar 60 makes a pattern clip; select it",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(t) = track_of(&c, TrackKind::Instrument).map(|i| c.project().tracks[i].id) else { return };
                c.select_track(t);
                *p0.borrow_mut() = c.project().track(t).and_then(|t| t.instrument_plugin.clone());
                c.execute(dstudio_core::Command::SetInstrumentPlugin {
                    track: t,
                    device: Some(dstudio_core::builtin::drum_rack::DRUM_RACK.instantiate()),
                });
                c.seek_beats(236.0);
                h0.set(c.doc.history_labels().len());
                if let Some(id) = c.insert_midi_clip() {
                    c.select_clip(Some(id));
                }
                c.update_ui(a);
            }),
        ),
        Check(
            "seq: one-bar 'Pattern' clip of 16 1/16 steps on pads; Sequencer tab shown with 16 pad rows",
            Box::new(move |c, a| {
                one(&h1, c, "Insert MIDI Clip")?;
                let m = seq_clip(c).ok_or("no pattern clip open")?;
                let p = m.pattern.clone().unwrap_or_default();
                let s = a.global::<Studio>();
                let names: Vec<String> = slint::Model::iter(&s.get_seq_rows()).map(|r| r.name.to_string()).collect();
                let ok = m.name == "Pattern"
                    && m.length == 4 * PPQ
                    && p.steps == 16
                    && p.rows == dstudio_core::steps::StepRows::Pads
                    && s.get_seq_visible()
                    && s.get_seq_tabs()
                    && names.first().map(String::as_str) == Some("Pad 1")
                    && s.get_seq_row_count() == 16;
                ok.then_some(()).ok_or(format!(
                    "{} len {} steps {} rows {names:?} visible {}",
                    m.name,
                    m.length,
                    p.steps,
                    s.get_seq_visible()
                ))
            }),
        ),
        Do(
            "seq: click Pad 1 steps 1 and 5",
            Box::new(|a| {
                for s in [0, 4] {
                    let (x, y) = seq_xy(a, 0, s);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "seq: two cells, two notes (C1 at 0 and 1 beat), two undo steps 'Edit Step Sequencer'",
            Box::new(move |c, _| {
                let n = c.doc.history_labels().len();
                let ok = seq_cells(c) == vec![(36, 0), (36, 4)] && n == h2.get() + 2 && c.doc.undo_label() == Some("Edit Step Sequencer");
                let notes: Vec<(u8, i64)> = seq_clip(c).map(|m| m.notes.iter().map(|n| (n.pitch, n.start)).collect()).unwrap_or_default();
                h2.set(n);
                (ok && notes == vec![(36, 0), (36, PPQ)]).then_some(()).ok_or(format!("cells {:?} notes {notes:?}", seq_cells(c)))
            }),
        ),
        Do(
            "seq: drag across Pad 2 steps 1..4 (paint)",
            Box::new(|a| {
                let (x0, y) = seq_xy(a, 1, 0);
                let (x1, _) = seq_xy(a, 1, 3);
                drag(a, x0, y, x1, y);
            }),
        ),
        Check(
            "seq: Pad 2 painted on steps 1..4 in one undo step",
            Box::new(move |c, _| {
                one(&h3, c, "Edit Step Sequencer")?;
                let pad2: Vec<u16> = seq_cells(c).into_iter().filter(|x| x.0 == 37).map(|x| x.1).collect();
                (pad2 == vec![0, 1, 2, 3]).then_some(()).ok_or(format!("pad 2 {pad2:?}"))
            }),
        ),
        Do(
            "seq: Velocity tab, drag Pad 1 step 1 down 60 pt",
            Box::new(|a| {
                click(a, pr_origin().0 + 220.0, bottom_y() + 27.0 + 13.5);
                let (x, y) = seq_xy(a, 0, 0);
                drag(a, x, y, x, y + 60.0);
            }),
        ),
        Check(
            "seq: Velocity lane shown; Pad 1 step 1 softer (one undo step), its note follows",
            Box::new(move |c, a| {
                one(&h4, c, "Edit Step Sequencer")?;
                let p = seq_clip(c).and_then(|m| m.pattern).ok_or("no pattern")?;
                let v = p.cell(36, 0).map(|x| x.velocity).unwrap_or(0);
                let nv = seq_clip(c).and_then(|m| m.notes.iter().find(|n| n.start == 0 && n.pitch == 36).map(|n| n.velocity)).unwrap_or(0);
                (a.global::<Studio>().get_seq_lane() == 1 && (1..60).contains(&v) && nv == v)
                    .then_some(())
                    .ok_or(format!("lane {} velocity {v} note {nv}", a.global::<Studio>().get_seq_lane()))
            }),
        ),
        Do(
            "seq: Tie tab, drag Pad 1 step 5 two steps right",
            Box::new(|a| {
                click(a, pr_origin().0 + 404.0, bottom_y() + 27.0 + 13.5);
                let (x, y) = seq_xy(a, 0, 4);
                let (x2, _) = seq_xy(a, 0, 6);
                drag(a, x, y, x2, y);
            }),
        ),
        Check(
            "seq: Pad 1 step 5 ties two steps (note three steps long, less the gate gap)",
            Box::new(move |c, _| {
                one(&h5, c, "Edit Step Sequencer")?;
                let p = seq_clip(c).and_then(|m| m.pattern).ok_or("no pattern")?;
                let len = seq_clip(c).and_then(|m| m.notes.iter().find(|n| n.start == PPQ && n.pitch == 36).map(|n| n.length)).unwrap_or(0);
                (p.cell(36, 4).map(|x| x.tie) == Some(2) && len > 2 * PPQ / 4 && len <= 3 * PPQ / 4)
                    .then_some(())
                    .ok_or(format!("tie {:?} length {len}", p.cell(36, 4).map(|x| x.tie)))
            }),
        ),
        Do(
            "seq: click Pad 2's M",
            Box::new(|a| {
                let s = a.global::<Studio>();
                click(
                    a,
                    pr_origin().0 + 101.0,
                    bottom_y() + 27.0 + crate::clip_editor::stepseq::ROW_Y0 + crate::clip_editor::stepseq::ROW_PITCH + 9.75
                        - s.get_seq_scroll_y(),
                );
            }),
        ),
        Check(
            "seq: Pad 2 muted (one undo step): its notes stay, playback leaves them out",
            Box::new(move |c, a| {
                one(&h6, c, "Edit Step Sequencer")?;
                let m = seq_clip(c).ok_or("no pattern")?;
                let muted = slint::Model::row_data(&a.global::<Studio>().get_seq_rows(), 1).is_some_and(|r| r.muted && !r.audible);
                let ok = muted && m.notes.iter().any(|n| n.pitch == 37) && m.playing_notes().iter().all(|n| n.pitch != 37);
                ok.then_some(()).ok_or(format!("muted {muted}"))
            }),
        ),
        DoC(
            "seq: footer Length 32, Rate 1/8; Double",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.clip_menu_open(6);
                    c.clip_menu_pick(4);
                    c.clip_menu_open(7);
                    c.clip_menu_pick(3);
                    c.update_ui(a);
                }
                click(a, pr_origin().0 + 20.0, bottom_y() + 27.0 + 13.5);
            }),
        ),
        Check(
            "seq: 64 steps of 1/8 (three undo steps); the footer reads 64 / 1/8; Double is now disabled",
            Box::new(move |c, a| {
                let n = c.doc.history_labels().len();
                let was = h7.get();
                h7.set(n);
                let p = seq_clip(c).and_then(|m| m.pattern).ok_or("no pattern")?;
                let s = a.global::<Studio>();
                let ok = n == was + 3
                    && p.steps == 64
                    && p.rate == dstudio_core::steps::StepRate::Eighth
                    && s.get_seq_length_text() == "64"
                    && s.get_seq_rate_text() == "1/8"
                    && !s.get_seq_can_double();
                ok.then_some(()).ok_or(format!("history +{} steps {} rate {:?}", n - was, p.steps, p.rate))
            }),
        ),
        Do("seq: Piano roll tab", Box::new(|a| click(a, bottom_x() + 420.0, bottom_y() + 13.5))),
        Check(
            "seq: piano roll shown for the pattern clip",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (!s.get_seq_visible() && s.get_seq_tabs() && s.get_pr_visible() && !c.seq_visible())
                    .then_some(())
                    .ok_or("sequencer still shown".into())
            }),
        ),
        DoC(
            "seq: convert the clip to plain MIDI",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some(id) = c.pr_clip().map(|m| m.id) {
                    c.convert_clip(id);
                }
            }),
        ),
        Check(
            "seq: plain MIDI clip with the pattern's notes (one undo step); no sequencer tabs",
            Box::new(move |c, a| {
                one(&h8, c, "Convert to MIDI Clip")?;
                let m = c.pr_clip().ok_or("clip closed")?;
                (m.pattern.is_none() && !m.notes.is_empty() && !a.global::<Studio>().get_seq_tabs())
                    .then_some(())
                    .ok_or("still a pattern".into())
            }),
        ),
        DoC(
            "seq: stretch the plain clip to 20 beats (notes in the first bar only), convert to a pattern",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(m) = c.pr_clip().cloned() else { return };
                c.execute(dstudio_core::Command::ResizeMidiClip { clip: m.id, start: m.start, length: 20 * PPQ });
                c.convert_clip(m.id);
                c.ui_dirty = true;
                c.update_ui(a);
            }),
        ),
        Check(
            "seq: the 80-step clip converts with its own step count (no 64-step cap) and pages: 3 pages of 32, page 1 shown, pager on",
            Box::new(|c, a| {
                let m = c.pr_clip().ok_or("clip closed")?;
                let p = m.pattern.as_ref().ok_or("conversion refused")?;
                let s = a.global::<Studio>();
                let ok = m.length == 20 * PPQ
                    && p.steps == 80
                    && !p.cells.is_empty()
                    && s.get_seq_pages() == 3
                    && s.get_seq_page() == 0
                    && s.get_seq_follow()
                    && s.get_seq_play_col() == -1;
                ok.then_some(()).ok_or(format!("steps {} pages {} page {}", p.steps, s.get_seq_pages(), s.get_seq_page()))
            }),
        ),
        DoC(
            "seq: play from beat 17 of the clip (step 69)",
            Box::new(|a, ctl| {
                {
                    let c = ctl.borrow();
                    let start = c.pr_clip().map_or(0, |m| m.start);
                    let f = c.project().ticks_to_frames(start + 17 * PPQ, c.rate);
                    let _ = c.engine.seek(f);
                    let _ = c.engine.play();
                }
                ctl.borrow_mut().update_ui(a);
                ctl.borrow_mut().update_ui(a);
            }),
        ),
        Check(
            "seq: Follow playhead turned to page 3; the ring is on its 5th column",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let step = c.seq_play_step();
                // With a device running the playhead keeps moving between the two steps, so it may
                // already be further on: anywhere on page 3, with the ring on the step it shows.
                let last = if c.engine.device_running() { 95 } else { 68 };
                let ok = step.is_some_and(|k| (68..=last).contains(&k) && s.get_seq_play_col() == k as i32 - 64) && s.get_seq_page() == 2;
                ok.then_some(()).ok_or(format!("step {step:?} page {} col {}", s.get_seq_page(), s.get_seq_play_col()))
            }),
        ),
        DoC(
            "seq: stop; click page tab 1, then Follow playhead",
            Box::new(|a, ctl| {
                let _ = ctl.borrow().engine.stop();
                ctl.borrow_mut().update_ui(a);
                let w = ctl.borrow().pr.size.0;
                click(a, pr_origin().0 + w - 23.4 - 2.0 * 36.6, bottom_y() + 27.0 + 13.5);
                click(a, pr_origin().0 + w - 23.4 - 2.0 * 36.6 - 36.8, bottom_y() + 27.0 + 13.5);
            }),
        ),
        Check(
            "seq: page 1 shown, no ring while stopped, Follow playhead off",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let ok = s.get_seq_page() == 0 && s.get_seq_play_col() == -1 && !s.get_seq_follow() && c.pr.seq.follow_off;
                ok.then_some(()).ok_or(format!("page {} col {} follow {}", s.get_seq_page(), s.get_seq_play_col(), s.get_seq_follow()))
            }),
        ),
        DoC(
            "seq: undo the conversion and the resize",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let _ = c.doc.undo();
                let _ = c.doc.undo();
                c.ui_dirty = true;
                c.update_ui(a);
            }),
        ),
        DoC(
            "seq: Cmd+Z, then remove the clip and restore the instrument",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                let _ = c.doc.undo();
                c.ui_dirty = true;
                c.update_ui(a);
                h9.set(seq_clip(&c).is_some() as usize);
                if let Some(id) = c.pr_clip().map(|m| m.id) {
                    c.execute(dstudio_core::Command::RemoveMidiClip { clip: id });
                }
                if let Some(t) = track_of(&c, TrackKind::Instrument).map(|i| c.project().tracks[i].id) {
                    let d = p1.borrow_mut().take();
                    c.execute(dstudio_core::Command::SetInstrumentPlugin { track: t, device: d });
                }
                c.select_clip(None);
                c.pr.focused = false;
                c.set_bottom_tab(crate::controller::BottomTab::Devices);
                c.seek_beats(0.0);
            }),
        ),
        Check(
            "seq: undo brought the pattern back; clip removed, instrument restored",
            Box::new(move |c, _| {
                let rack = track_of(c, TrackKind::Instrument)
                    .and_then(|i| c.project().tracks[i].instrument_plugin.as_ref())
                    .is_some_and(dstudio_core::builtin::drum_rack::is_drum_rack);
                let left = track_of(c, TrackKind::Instrument)
                    .map_or(0, |i| c.project().tracks[i].midi_clips.iter().filter(|m| m.start >= 236 * PPQ).count());
                (hist.get() == 1 && !rack && left == 0)
                    .then_some(())
                    .ok_or(format!("undo restored {} rack {rack} clips left {left}", hist.get()))
            }),
        ),
    ]
}

/// Clip sidebar pattern list (DStudio's local library): Create, load a row, Original,
/// Type and Genre, each one undo step. Removes its clip at the end.
pub(super) fn pattern_library_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    fn one(hc: &Rc<Cell<usize>>, c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let was = hc.get();
        hc.set(n);
        (n == was + 1 && c.doc.undo_label() == Some(label))
            .then_some(())
            .ok_or(format!("history {was} -> {n}, last {:?} (want {label})", c.doc.undo_label()))
    }
    fn comp(c: &Controller) -> Option<library::Composer> {
        c.pr_clip().and_then(|m| m.composer.clone())
    }
    let h = |_: u8| hist.clone();
    let (h0, h1, h2, h3, h4, h5) = (h(0), h(1), h(2), h(3), h(4), h(5));
    let (h6, h7, h14) = (h(6), h(7), h(14));
    let (h8, h9, h10, h11, hsync) = (h(8), h(9), h(10), h(11), h(12));
    let (h12, h13) = (h(13), h(14));
    /// The round button at the foot of the sidebar.
    fn create_button(a: &AppWindow) {
        click(a, bottom_x() + 232.0, bottom_end() - 22.5);
    }
    fn shape_rows(a: &AppWindow) -> Vec<crate::ShapeRow> {
        let m = a.global::<Studio>().get_composer_shape_rows();
        (0..slint::Model::row_count(&m)).filter_map(|i| slint::Model::row_data(&m, i)).collect()
    }
    fn shaped(c: &Controller) -> Option<(Vec<dstudio_core::Note>, Vec<dstudio_core::Note>)> {
        let m = c.pr_clip()?;
        Some((m.composer.as_ref()?.base.clone(), m.notes.clone()))
    }
    let with_key: Rc<RefCell<Option<std::sync::Arc<crate::assistant::provider::Provider>>>> = Rc::default();
    let key_back = with_key.clone();
    vec![
        Do("patterns: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "patterns: Cmd+Shift+M on the instrument track at bar 61; select the clip",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(t) = track_of(&c, TrackKind::Instrument).map(|i| c.project().tracks[i].id) else { return };
                c.select_track(t);
                c.seek_beats(240.0);
                if let Some(id) = c.insert_midi_clip() {
                    c.select_clip(Some(id));
                }
                h0.set(c.doc.history_labels().len());
                c.update_ui(a);
            }),
        ),
        Check(
            "patterns: empty list, the button creates chords",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (slint::Model::row_count(&s.get_composer_rows()) == 0 && s.get_composer_create_text() == "Create chords")
                    .then_some(())
                    .ok_or(format!("{:?}", s.get_composer_create_text()))
            }),
        ),
        Do("patterns: click Create chords", Box::new(create_button)),
        Check(
            "patterns: six chord patterns, the first plays in the clip (one undo step 'Create Patterns')",
            Box::new(move |c, a| {
                one(&h1, c, "Create Patterns")?;
                let k = comp(c).ok_or("no composer")?;
                let s = a.global::<Studio>();
                let notes = c.pr_clip().map_or(0, |m| m.notes.len());
                let ok = k.playing == Some(0)
                    && slint::Model::row_count(&s.get_composer_rows()) == 6
                    && notes > 0
                    && s.get_composer_create_text() == "Create new chords"
                    && s.get_composer_original();
                ok.then_some(()).ok_or(format!("playing {:?} notes {notes}", k.playing))
            }),
        ),
        Do(
            "patterns: open Controls, drag Density to its end",
            Box::new(|a| {
                click(a, bottom_x() + 210.0, bottom_end() - 47.5);
                let rows = slint::Model::row_count(&a.global::<Studio>().get_composer_controls()).div_ceil(2) as f32;
                let y = bottom_end() - 59.5 - 28.0 - rows * 22.2 + 15.0;
                drag(a, bottom_x() + 97.0, y, bottom_x() + 140.0, y);
            }),
        ),
        Check(
            "patterns: eight sliders, Density at 100 (one undo step 'Pattern Controls Change'), the list as it was",
            Box::new(move |c, a| {
                one(&h12, c, "Pattern Controls Change")?;
                let k = comp(c).ok_or("no composer")?;
                let s = a.global::<Studio>();
                let ok = k.controls.get(Control::Density) == 100
                    && k.made.iter().all(|m| m.controls.is_neutral())
                    && slint::Model::row_count(&s.get_composer_controls()) == 8;
                ok.then_some(()).ok_or(format!("{:?} made {:?}", k.controls, k.made))
            }),
        ),
        DoC(
            "patterns: without an API key",
            Box::new(move |_, ctl| {
                let none = std::sync::Arc::new(crate::assistant::provider::Provider::Unavailable);
                *with_key.borrow_mut() = Some(std::mem::replace(&mut ctl.borrow_mut().provider, none));
            }),
        ),
        Do(
            "patterns: describe them, Return, close Controls",
            Box::new(|a| {
                click(a, bottom_x() + 60.0, bottom_end() - 22.5);
                for ch in "less busy, staccato lo-fi stabs".chars() {
                    key(a, ch.to_string(), false, false);
                }
                key(a, Key::Return, false, false);
                click(a, bottom_x() + 210.0, bottom_end() - 47.5);
            }),
        ),
        Check(
            "patterns: a set with the description's genre, style and feel over the Controls (one undo step)",
            Box::new(move |c, a| {
                one(&h13, c, "Create Patterns")?;
                let m = comp(c).and_then(|k| k.made.first().copied()).ok_or("no set")?;
                let style = m.style.map(|i| library::styles_named(PartType::Chords)[i as usize]);
                let s = a.global::<Studio>();
                let ok = (m.controls.get(Control::Density), m.controls.get(Control::Length)) == (40, -80)
                    && library::GENRES[m.genre as usize] == "Lo-fi"
                    && style == Some("Off-beat stabs")
                    && !s.get_composer_controls_open()
                    && slint::Model::row_data(&s.get_composer_rows(), 0).is_some_and(|r| r.name == "Off-beat stabs");
                ok.then_some(()).ok_or(format!("{m:?} {style:?} text {:?}", s.get_composer_text()))
            }),
        ),
        DoC(
            "patterns: clear the description, the test provider back",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.composer_describe("");
                if let Some(p) = key_back.borrow_mut().take() {
                    c.provider = p;
                }
            }),
        ),
        Do("patterns: click the third row", Box::new(|a| click(a, bottom_x() + 60.0, bottom_y() + 104.0 + 25.0 + 2.0 * 35.0 + 16.0))),
        Check(
            "patterns: row 3 plays (one undo step 'Load Pattern')",
            Box::new(move |c, _| {
                one(&h2, c, "Load Pattern")?;
                (comp(c).and_then(|k| k.playing) == Some(2)).then_some(()).ok_or("row 3 not playing".into())
            }),
        ),
        Do("patterns: press ↑", Box::new(|a| key(a, Key::UpArrow, false, false))),
        Check(
            "patterns: ↑ after a click in the list plays the row above (one undo step)",
            Box::new(move |c, _| {
                one(&h14, c, "Load Pattern")?;
                (comp(c).and_then(|k| k.playing) == Some(1)).then_some(()).ok_or("row 2 not playing".into())
            }),
        ),
        Do(
            "patterns: click Original on the clip chip",
            Box::new(|a| click(a, bottom_x() + 10.5 + 234.0 - 8.0 - 20.0, bottom_y() + 38.0 + 15.25)),
        ),
        Check(
            "patterns: the clip's own (empty) notes are back (one undo step 'Load Original')",
            Box::new(move |c, a| {
                one(&h3, c, "Load Original")?;
                let ok = comp(c).is_some_and(|k| k.playing.is_none())
                    && c.pr_clip().is_some_and(|m| m.notes.is_empty())
                    && !a.global::<Studio>().get_composer_original();
                ok.then_some(()).ok_or("original not restored".into())
            }),
        ),
        DoC(
            "patterns: Type menu › Bass",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.clip_menu_open(4);
                c.clip_menu_pick(2);
                c.update_ui(a);
            }),
        ),
        Check(
            "patterns: Bass set made and playing (one undo step 'Pattern Type Change')",
            Box::new(move |c, a| {
                one(&h4, c, "Pattern Type Change")?;
                let k = comp(c).ok_or("no composer")?;
                let ok = k.part == PartType::Bass && k.playing == Some(0) && a.global::<Studio>().get_composer_part_text() == "Bass";
                ok.then_some(()).ok_or(format!("{:?} playing {:?}", k.part, k.playing))
            }),
        ),
        DoC(
            "patterns: Genre menu › Drill",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.clip_menu_open(5);
                c.clip_menu_pick(3);
                c.update_ui(a);
            }),
        ),
        Check(
            "patterns: Genre reads Drill (one undo step 'Pattern Genre Change')",
            Box::new(move |c, a| {
                one(&h5, c, "Pattern Genre Change")?;
                (a.global::<Studio>().get_composer_genre_text() == "Drill").then_some(()).ok_or("genre not set".into())
            }),
        ),
        DoC(
            "patterns: open the Genre menu",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.clip_menu_open(5);
                c.update_ui(a);
            }),
        ),
        Check(
            "patterns: Genre menu lists Any and the 21 genres, Drill lit",
            Box::new(|c, a| {
                let items = slint::Model::row_count(&a.global::<Studio>().get_clip_menu_items());
                let ok = items == 22 && c.composer_menu_active(true) == 3;
                ok.then_some(()).ok_or(format!("{items} items"))
            }),
        ),
        Do(
            "patterns: Escape; click the Shape tab",
            Box::new(|a| {
                key(a, Key::Escape, false, false);
                click(a, bottom_x() + 10.5 + 119.5 + 55.0, bottom_y() + 38.0 + 45.5);
            }),
        ),
        Check(
            "patterns: Shape shows 14 rows, Voices disabled on a bassline",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let rows = s.get_composer_shape_rows();
                let voices = slint::Model::row_data(&rows, 1).ok_or("no rows")?;
                let ok = s.get_composer_shape_tab()
                    && slint::Model::row_count(&rows) == 14
                    && !voices.enabled
                    && voices.tip == "This pattern has no extra voices to add";
                ok.then_some(()).ok_or(format!("tab {} rows {}", s.get_composer_shape_tab(), slint::Model::row_count(&rows)))
            }),
        ),
        Do("patterns: Octave +", Box::new(|a| click(a, bottom_x() + 10.5 + 53.0 + 52.0, bottom_y() + 102.4 + 11.0))),
        Check(
            "patterns: the bassline plays an octave up over its kept base (one undo step 'Shape Change')",
            Box::new(move |c, a| {
                one(&h6, c, "Shape Change")?;
                let (base, notes) = shaped(c).ok_or("no clip")?;
                let ok = !base.is_empty()
                    && base.len() == notes.len()
                    && base.iter().zip(&notes).all(|(b, n)| n.pitch == b.pitch + 12 && n.start == b.start);
                let octave = slint::Model::row_data(&a.global::<Studio>().get_composer_shape_rows(), 0).map(|r| r.value.to_string());
                (ok && octave.as_deref() == Some("+1")).then_some(()).ok_or(format!(
                    "{} base, {} notes, octave {octave:?}",
                    base.len(),
                    notes.len()
                ))
            }),
        ),
        Do(
            "patterns: click Density at a quarter",
            Box::new(|a| click(a, bottom_x() + 10.5 + 53.0 + 0.25 * 59.5, bottom_y() + 102.4 + 22.1 + 11.0)),
        ),
        Check(
            "patterns: Density thins the notes (one undo step 'Shape Change')",
            Box::new(move |c, _| {
                one(&h7, c, "Shape Change")?;
                let (base, notes) = shaped(c).ok_or("no clip")?;
                let d = comp(c).map(|k| k.shape_of(k.shape_source()).density).unwrap_or(1.0);
                ((0.2..0.3).contains(&d) && !notes.is_empty() && notes.len() < base.len()).then_some(()).ok_or(format!(
                    "density {d}, {} of {}",
                    notes.len(),
                    base.len()
                ))
            }),
        ),
        DoC(
            "patterns: undo twice",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                c.undo();
                c.update_ui(a);
            }),
        ),
        Check(
            "patterns: the bassline plays as made again",
            Box::new(|c, _| {
                let k = comp(c).ok_or("no composer")?;
                let made = k.set_for(Some(PartType::Bass)).ok_or("no set")?;
                let p = c.project();
                let first = library::patterns_of(made, p.transport.key, c.pr_clip().map_or(0, |m| m.length), p.ticks_per_bar()).remove(0);
                let ok = k.shapes.is_empty() && k.base.is_empty() && c.pr_clip().is_some_and(|m| m.notes == first.notes);
                ok.then_some(()).ok_or("shape not undone".into())
            }),
        ),
        Do("patterns: click the Patterns tab", Box::new(|a| click(a, bottom_x() + 10.5 + 5.0 + 55.0, bottom_y() + 38.0 + 45.5))),
        Check(
            "patterns: the list shows again",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (!s.get_composer_shape_tab() && slint::Model::row_count(&s.get_composer_rows()) == 6)
                    .then_some(())
                    .ok_or("still on Shape".into())
            }),
        ),
        DoC(
            "patterns: Type › Chords, Shape tab, Shape on",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                hsync.set(c.doc.history_labels().len());
                c.clip_menu_open(4);
                c.clip_menu_pick(0);
                c.composer_tab(true);
                c.shape_draw_toggle();
                c.update_ui(a);
            }),
        ),
        Check(
            "patterns: chords show the chord rows enabled and Shape draws curves",
            Box::new(move |c, a| {
                one(&h8, c, "Pattern Type Change")?;
                let rows = shape_rows(a);
                let air = rows.iter().find(|r| r.label == "Air").ok_or("no Air row")?;
                let ok = a.global::<Studio>().get_shape_drawing()
                    && c.shape_drawing()
                    && air.enabled
                    && rows.len() == 14
                    && !a.global::<Studio>().get_shape_has_curves();
                ok.then_some(()).ok_or(format!("{} rows, Air enabled {}", rows.len(), air.enabled))
            }),
        ),
        DoC(
            "patterns: ramp a Velocity curve up across the bar",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.shape_stroke(dstudio_core::shape::ShapeKey::Velocity, 2, &[(0.0, 0.2), (2.0, 0.6), (4.0, 1.0)]);
                c.update_ui(a);
            }),
        ),
        Check(
            "patterns: the curve plays (quiet first beat, full last), one undo step 'Shape Change'",
            Box::new(move |c, a| {
                one(&h9, c, "Shape Change")?;
                let k = comp(c).ok_or("no composer")?;
                let curved = k.shape_of(k.shape_source()).curve(dstudio_core::shape::ShapeKey::Velocity).is_some();
                let (base, notes) = shaped(c).ok_or("no clip")?;
                let vel = |v: &[dstudio_core::Note], b: i64| {
                    v.iter().filter(|n| n.start / PPQ == b).map(|n| n.velocity as u32).max().unwrap_or(0)
                };
                let ok = curved
                    && vel(&notes, 0) < vel(&base, 0)
                    && vel(&notes, 3) >= vel(&notes, 0)
                    && a.global::<Studio>().get_shape_has_curves();
                let row = shape_rows(a).into_iter().find(|r| r.label == "Velocity").ok_or("no row")?;
                (ok && row.selected && row.curved).then_some(()).ok_or(format!(
                    "curved {curved}, first {} -> {}",
                    vel(&base, 0),
                    vel(&notes, 0)
                ))
            }),
        ),
        DoC(
            "patterns: Reset",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.shape_reset();
                c.update_ui(a);
            }),
        ),
        Check(
            "patterns: Reset clears the curves (one undo step 'Shape Change')",
            Box::new(move |c, a| {
                one(&h10, c, "Shape Change")?;
                let k = comp(c).ok_or("no composer")?;
                (k.shapes.is_empty() && k.base.is_empty() && !a.global::<Studio>().get_shape_has_curves())
                    .then_some(())
                    .ok_or("curves left".into())
            }),
        ),
        Do(
            "patterns: scroll the Shape rack to its last row; Arp ›",
            Box::new(|a| {
                // The 14th control: right column, seventh row.
                let x = bottom_x() + 10.5 + 114.5 + 56.0 + 52.0;
                dispatch(
                    a.window(),
                    WindowEvent::PointerScrolled { position: LogicalPosition::new(x, bottom_y() + 200.0), delta_x: 0.0, delta_y: -1000.0 },
                );
                click(a, x, bottom_y() + 102.4 + 6.5 * 22.1);
            }),
        ),
        Check(
            "patterns: Arp 1/8 plays and the Pattern and Octaves rows join (one undo step 'Shape Change')",
            Box::new(move |c, a| {
                one(&h11, c, "Shape Change")?;
                let rows = shape_rows(a);
                let arp = rows.iter().find(|r| r.label == "Arp").map(|r| r.value.to_string());
                let pattern = rows.iter().find(|r| r.label == "Pattern").map(|r| r.value.to_string());
                let ok = rows.len() == 16 && arp.as_deref() == Some("1/8") && pattern.as_deref() == Some("Up & down");
                ok.then_some(()).ok_or(format!("{} rows, arp {arp:?}, pattern {pattern:?}", rows.len()))
            }),
        ),
        DoC(
            "patterns: remove the clip",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.composer_shape_tab = None;
                c.shape_ui = Default::default();
                if let Some(id) = c.pr_clip().map(|m| m.id) {
                    c.execute(dstudio_core::Command::RemoveMidiClip { clip: id });
                }
                c.select_clip(None);
                c.set_bottom_tab(crate::controller::BottomTab::Devices);
                c.seek_beats(0.0);
            }),
        ),
        Check(
            "patterns: clip removed",
            Box::new(|c, _| {
                let left = track_of(c, TrackKind::Instrument)
                    .map_or(0, |i| c.project().tracks[i].midi_clips.iter().filter(|m| m.start >= 240 * PPQ).count());
                (left == 0).then_some(()).ok_or(format!("{left} clips left"))
            }),
        ),
    ]
}
