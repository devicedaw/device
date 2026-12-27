//! Self-test section: the Tempo and Chords rows and the chord editor (src/song_rows.rs).

use super::harness::*;
use crate::controller::Controller;
use crate::downloads::{DOWNLOADS_PAGE, Download};
use crate::song_rows::{CHORDS_H, TEMPO_H};
use crate::{AppWindow, SongUi, Studio};
use dstudio_core::PPQ;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, SharedString};
use std::cell::Cell;
use std::rc::Rc;

/// The rows' button, a tempo point added and dragged, a chord added by typing its symbol, moved,
/// split and deleted, chords read from a MIDI clip and an audio clip; every step undone at the end.
pub(super) fn song_row_steps() -> Vec<Step> {
    use Step::*;
    let undos = Rc::new(Cell::new(0usize));
    let (u1, u2, u3, u4) = (undos.clone(), undos.clone(), undos.clone(), undos);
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
    fn from_clip_menu(a: &AppWindow, ctl: &Ctl, row: &str) {
        {
            let mut c = ctl.borrow_mut();
            let Some(id) = c.project().tracks.iter().flat_map(|t| &t.clips).find(|k| k.name == "audio-chords").map(|k| k.id) else {
                return;
            };
            c.open_clip_menu(id, 500.0, 150.0, win());
            c.update_ui(a);
        }
        if let Some((x, y)) = menu_row_xy(a, row) {
            click(a, x, y);
        }
    }
    fn write_from_menu(a: &AppWindow, ctl: &Ctl, to: &str) {
        from_clip_menu(a, ctl, "Write chords");
        click_submenu(a, to);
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
        DoC(
            "audio chords: a clip of a second each of C, F and Am with a bass, on a new track",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                u3.set(c.doc.history_labels().len());
                let song: [&[f32]; 3] = [&[36.0, 60.0, 64.0, 67.0], &[41.0, 60.0, 65.0, 69.0], &[45.0, 60.0, 64.0, 69.0]];
                let tone = |pitch: f32, t: f32| {
                    let hz = 440.0 * ((pitch - 69.0) / 12.0).exp2();
                    (1..=8).map(|h| (std::f32::consts::TAU * hz * h as f32 * t).sin() / h as f32).sum::<f32>()
                };
                let s: Vec<f32> =
                    (0..3 * 48_000).map(|i| 0.08 * song[i / 48_000].iter().map(|&p| tone(p, i as f32 / 48_000.0)).sum::<f32>()).collect();
                let path = super::run_dir().join("audio-chords.wav");
                crate::wavgen::write_wav_pcm(&path, 48_000, 1, 24, &s).unwrap();
                c.import_files(vec![path], crate::controller::ImportTarget::NewTrack, Some(0));
            }),
        ),
        DoC("audio chords: the clip's menu, Write chords, To Chord Track", Box::new(|a, ctl| write_from_menu(a, ctl, "To Chord Track"))),
        Check("audio chords: read to the chord track", Box::new(|c, _| expect(c, &[(0.0, 2.0, "C"), (2.0, 2.0, "F"), (4.0, 2.0, "Am")]))),
        DoC("audio chords: the same, To new MIDI track", Box::new(|a, ctl| write_from_menu(a, ctl, "To new MIDI track"))),
        Check(
            "audio chords: a new selected track under the clip's plays them as notes",
            Box::new(|c, _| {
                let p = c.project();
                let t = p.tracks.iter().position(|t| t.clips.iter().any(|k| k.name == "audio-chords")).ok_or("clip gone")?;
                let new = p.tracks.get(t + 1).ok_or("no track")?;
                let notes: Vec<_> =
                    new.midi_clips.iter().flat_map(|k| &k.notes).map(|n| (n.start / PPQ, n.length / PPQ, n.pitch % 12)).collect();
                let want = [(0, 0), (0, 4), (0, 7), (2, 5), (2, 9), (2, 0), (4, 9), (4, 0), (4, 4)].map(|(at, class)| (at, 2, class));
                (notes == want && c.selected_track == Some(new.id) && c.doc.undo_label() == Some("Write Chords"))
                    .then_some(())
                    .ok_or(format!("{} {notes:?} undo {:?}", new.name, c.doc.undo_label()))
            }),
        ),
        DoC("transcribe: the clip's menu, Transcribe to new track", Box::new(|a, ctl| from_clip_menu(a, ctl, "Transcribe to new track"))),
        Check(
            "transcribe: a new track under the clip's plays the notes; what sounds through two chords is one note",
            Box::new(|c, _| {
                let p = c.project();
                let t = p.tracks.iter().position(|t| t.clips.iter().any(|k| k.name == "audio-chords")).ok_or("clip gone")?;
                let new = p.tracks.get(t + 1).ok_or("no track")?;
                let beats = |t: i64| (t + PPQ / 2) / PPQ;
                let notes: Vec<_> =
                    new.midi_clips.iter().flat_map(|k| &k.notes).map(|n| (beats(n.start), beats(n.length), n.pitch)).collect();
                let want = [(0, 2, 36), (0, 6, 60), (0, 2, 64), (0, 2, 67), (2, 2, 41), (2, 2, 65), (2, 4, 69), (4, 2, 45), (4, 2, 64)];
                (notes == want && c.selected_track == Some(new.id) && c.doc.undo_label() == Some("Transcribe to New Track"))
                    .then_some(())
                    .ok_or(format!("{} {notes:?} undo {:?}", new.name, c.doc.undo_label()))
            }),
        ),
        DoC(
            "stems: with no stem splitter downloaded, the clip's menu, Split into stems",
            Box::new(|a, ctl| {
                ctl.borrow_mut().downloads.look_at(Download::Stems, std::env::temp_dir().join("dstudio-selftest-no-stem-model.gguf"));
                from_clip_menu(a, ctl, "Split into stems");
            }),
        ),
        Check(
            "stems: Settings › Downloads offers it",
            Box::new(|c, a| {
                let row = a.global::<Studio>().get_downloads().row_data(Download::Stems as usize).unwrap_or_default();
                let offered = (row.name.as_str(), row.state, row.button.as_str(), row.line.as_str());
                (c.settings.open
                    && c.settings.page == DOWNLOADS_PAGE
                    && offered == ("Stem splitter", 0, "Download", "Not downloaded · 84 MB"))
                    .then_some(())
                    .ok_or(format!("open {} page {} {offered:?}", c.settings.open, c.settings.page))
            }),
        ),
        DoC("stems: close Settings", Box::new(|_, ctl| ctl.borrow_mut().close_settings())),
        DoC(
            "audio chords: undo every step and hide the rows",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    while c.doc.history_labels().len() > u4.get() {
                        c.undo();
                    }
                }
                a.global::<SongUi>().invoke_toggle();
            }),
        ),
        Check(
            "audio chords: nothing left",
            Box::new(|c, a| {
                (c.project().chords.is_empty() && !a.global::<SongUi>().get_shown()).then_some(()).ok_or(format!("chords {:?}", chords(c)))
            }),
        ),
    ]
}
