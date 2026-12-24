//! Self-test section: the Tempo and Chords rows and the chord editor (src/song_rows.rs).

use super::harness::*;
use crate::SongUi;
use crate::controller::Controller;
use crate::song_rows::{CHORDS_H, TEMPO_H};
use dstudio_core::PPQ;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, SharedString};
use std::cell::Cell;
use std::rc::Rc;

/// The rows' button, a tempo point added and dragged, a chord added by typing its symbol, moved,
/// split and deleted, chords read from a MIDI clip; every step undone at the end.
pub(super) fn song_row_steps() -> Vec<Step> {
    use Step::*;
    let undos = Rc::new(Cell::new(0usize));
    let (u1, u2) = (undos.clone(), undos);
    fn x(c: &Controller, beat: f64) -> f32 {
        lane_x() + c.view.x_of(beat)
    }
    fn tempo_y() -> f32 {
        lane_y0() + crate::timeline::RULER_H + TEMPO_H / 2.0
    }
    fn chords_y() -> f32 {
        lane_y0() + crate::timeline::RULER_H + TEMPO_H + CHORDS_H / 2.0
    }
    fn chords(c: &Controller) -> Vec<(f64, f64, String)> {
        let b = |t: i64| t as f64 / PPQ as f64;
        c.project().chords.iter().map(|c| (b(c.start), b(c.length), c.chord.symbol())).collect()
    }
    fn expect(c: &Controller, want: &[(f64, f64, &str)]) -> Result<(), String> {
        let got = chords(c);
        let same = got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g.0, g.1, g.2.as_str()) == *w);
        same.then_some(()).ok_or(format!("chords {got:?}, undo {:?}", c.doc.undo_label()))
    }
    vec![
        DoC(
            "rows: mixer closed, timeline at bar 1; show the rows with their button",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    if c.mixer_open {
                        c.toggle_mixer();
                    }
                    u1.set(c.doc.history_labels().len());
                    c.view.start_beats = 0.0;
                    c.view.px_per_beat = 30.0;
                    c.snap.on = true;
                    c.ui_dirty = true;
                }
                click(a, tracks_x() + 168.0, lane_y0() + 19.0);
            }),
        ),
        Check(
            "rows: both rows show and the first track starts under them",
            Box::new(|c, a| {
                let g = a.global::<SongUi>();
                let top = track0_y() - lane_y0();
                (c.song_rows.shown && g.get_shown() && approx(top, crate::timeline::RULER_H + TEMPO_H + CHORDS_H, 0.6))
                    .then_some(())
                    .ok_or(format!("shown {} tracks at {top}", c.song_rows.shown))
            }),
        ),
        DoC(
            "rows: double-click the tempo line at bar 3",
            Box::new(|a, ctl| {
                let x = x(&ctl.borrow(), 8.0);
                double_click(a, x, tempo_y());
            }),
        ),
        DoC(
            "rows: drag the new point up",
            Box::new(|a, ctl| {
                let x = x(&ctl.borrow(), 8.0);
                drag(a, x, tempo_y(), x, tempo_y() - 7.0);
            }),
        ),
        Check(
            "rows: 120 at bar 1 ramps to a faster tempo at bar 3",
            Box::new(|c, _| {
                let t = &c.project().transport.tempo;
                (t.len() == 2 && t[0].bpm == 120.0 && t[0].ramp && t[1].time == 8 * PPQ && t[1].bpm > 122.0)
                    .then_some(())
                    .ok_or(format!("tempo {t:?}"))
            }),
        ),
        DoC("rows: Delete removes the point", Box::new(|a, _| key(a, SharedString::from(Key::Delete), false, false))),
        Check(
            "rows: one tempo again",
            Box::new(|c, _| {
                let tr = &c.project().transport;
                (tr.tempo.is_empty() && tr.bpm == 120.0).then_some(()).ok_or(format!("tempo {:?} {}", tr.tempo, tr.bpm))
            }),
        ),
        DoC(
            "rows: double-click the Chords row at bar 2",
            Box::new(|a, ctl| {
                let x = x(&ctl.borrow(), 4.0);
                double_click(a, x, chords_y());
            }),
        ),
        Check(
            "rows: the chord editor is open on a new C",
            Box::new(|c, a| {
                let g = a.global::<SongUi>();
                (g.get_ed_open() && g.get_ed_adding() && g.get_ed_text() == "C" && c.project().chords.is_empty())
                    .then_some(())
                    .ok_or(format!("open {} text {}", g.get_ed_open(), g.get_ed_text()))
            }),
        ),
        DoC(
            "rows: type a symbol over it and press Enter",
            Box::new(|a, _| {
                type_text(a, "Gbm7b5/B");
                key(a, SharedString::from(Key::Return), false, false);
            }),
        ),
        Check("rows: G♭m7♭5/B is in the row for two beats", Box::new(|c, _| expect(c, &[(4.0, 2.0, "G♭m7♭5/B")]))),
        DoC(
            "rows: drag it one bar right, then its right edge two beats",
            Box::new(|a, ctl| {
                let at = |beat: f64| x(&ctl.borrow(), beat);
                let (from, to) = (at(5.0), at(9.0));
                drag(a, from, chords_y(), to, chords_y());
                let (from, to) = (at(10.0) - 2.0, at(12.0) - 2.0);
                drag(a, from, chords_y(), to, chords_y());
            }),
        ),
        Check("rows: it starts at bar 3 and lasts four beats", Box::new(|c, _| expect(c, &[(8.0, 4.0, "G♭m7♭5/B")]))),
        DoC("rows: ⌘E splits it in the middle", Box::new(|a, _| key(a, "e", true, false))),
        Check("rows: two chords of two beats", Box::new(|c, _| expect(c, &[(8.0, 2.0, "G♭m7♭5/B"), (10.0, 2.0, "G♭m7♭5/B")]))),
        DoC(
            "rows: a MIDI clip playing C, A minor; Write chords from the row's menu",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    let p = c.project();
                    let (id, inst) = (p.next_id, p.tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id));
                    let Some(track) = inst else { return };
                    let note = |i: u32, pitch, beat: i64| dstudio_core::Note {
                        id: i,
                        pitch,
                        start: beat * PPQ,
                        length: 4 * PPQ,
                        velocity: 100,
                        muted: false,
                    };
                    let notes = vec![note(1, 60, 0), note(2, 64, 0), note(3, 67, 0), note(4, 57, 4), note(5, 60, 4), note(6, 64, 4)];
                    c.execute(dstudio_core::Command::AddMidiClip {
                        track,
                        clip: dstudio_core::MidiClip {
                            id: dstudio_core::ClipId(id),
                            notes,
                            ..dstudio_core::MidiClip::empty(200 * PPQ, 8 * PPQ)
                        },
                    });
                    c.view.start_beats = 198.0;
                    c.ui_dirty = true;
                    c.update_ui(a);
                }
                let p = LogicalPosition::new(x(&ctl.borrow(), 201.0), chords_y());
                dispatch(a.window(), WindowEvent::PointerMoved { position: p });
                dispatch(a.window(), WindowEvent::PointerPressed { position: p, button: PointerEventButton::Right });
                dispatch(a.window(), WindowEvent::PointerReleased { position: p, button: PointerEventButton::Right });
                match menu_row_xy(a, "Write chords") {
                    Some((x, y)) => click(a, x, y),
                    None => eprintln!("self-test: no Write chords in {:?}", menu_labels(a)),
                }
            }),
        ),
        Check(
            "rows: the clip's chords follow the ones that were there",
            Box::new(|c, _| expect(c, &[(8.0, 2.0, "G♭m7♭5/B"), (10.0, 2.0, "G♭m7♭5/B"), (200.0, 4.0, "C"), (204.0, 4.0, "Am")])),
        ),
        DoC(
            "rows: undo every step and hide the rows",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    while c.doc.history_labels().len() > u2.get() {
                        c.undo();
                    }
                    c.view.start_beats = 0.0;
                    c.ui_dirty = true;
                }
                a.global::<SongUi>().invoke_toggle();
            }),
        ),
        Check(
            "rows: no chords, no tempo changes, rows hidden",
            Box::new(|c, a| {
                let p = c.project();
                (p.chords.is_empty() && p.transport.tempo.is_empty() && !a.global::<SongUi>().get_shown())
                    .then_some(())
                    .ok_or(format!("chords {:?}", chords(c)))
            }),
        ),
    ]
}
