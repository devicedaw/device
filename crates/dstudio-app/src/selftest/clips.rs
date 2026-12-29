//! Self-test sections: the clip menu, clip selection and fades.

use super::harness::*;
use super::run_dir;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::{PPQ, TrackKind};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use std::cell::Cell;
use std::rc::Rc;

/// Several clips selected at once (src/selection.rs): Shift-click, moving, duplicating and
/// deleting them together, and the selection box.
pub(super) fn clip_fade_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{ClipFades, ClipId, Command, PPQ, TrackId};
    fn dir() -> std::path::PathBuf {
        run_dir().join("clip-fades")
    }
    /// The clip's fade handle centre (`out`: the fade-out one) in window coordinates, after
    /// scrolling the clip's row into view.
    fn handle(a: &AppWindow, ctl: &Ctl, id: ClipId, out: bool) -> (f32, f32) {
        let mut c = ctl.borrow_mut();
        let i = c.clip_ids.iter().position(|&k| k == id).unwrap_or(0);
        let (_, y, _, h) = c.clip_vis[i].rect(&c.view);
        let over = y + h + 10.0 - c.lanes_size.1;
        if over > 0.0 {
            c.view.scroll_y += f64::from(over);
            c.update_ui(a);
            c.rebuild_vis();
        }
        let i = c.clip_ids.iter().position(|&k| k == id).unwrap_or(0);
        let (hx, hy) = c.clip_vis[i].fade_handle_centres(&c.view)[out as usize];
        (lane_x() + hx, lane_y0() + hy)
    }
    fn fades(c: &Controller, id: u64) -> ClipFades {
        c.project().clip(ClipId(id)).map(|k| k.fades).unwrap_or_default()
    }
    let ids = Rc::new(Cell::new((0u64, 0u64)));
    let (i1, i2, i3, i4, i5, i6, i7, i8, i9, i10) =
        (ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone());
    let (i11, i12, i13, i14) = (ids.clone(), ids.clone(), ids.clone(), ids.clone());
    vec![
        DoC(
            "fades: import a 2 s sine at beat 4 on a new track and select it (its fade handles show)",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.mixer_open {
                    c.toggle_mixer();
                }
                let d = dir();
                let _ = std::fs::remove_dir_all(&d);
                std::fs::create_dir_all(&d).unwrap();
                let s: Vec<f32> = (0..96_000).map(|i| 0.3 * (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin()).collect();
                crate::wavgen::write_wav_pcm(&d.join("f.wav"), 48_000, 1, 24, &s).unwrap();
                c.view.start_beats = 0.0;
                c.import_files(vec![d.join("f.wav")], crate::controller::ImportTarget::NewTrack, Some(4 * PPQ));
                let t = c.selected_track.unwrap();
                let k = c.project().track(t).and_then(|t| t.clips.first()).map(|k| k.id).unwrap_or(ClipId(0));
                i1.set((t.0, k.0));
                c.ui_dirty = true;
            }),
        ),
        DoC(
            "fades: click the clip to select it",
            Box::new(move |a, ctl| {
                let id = ClipId(i9.get().1);
                let (x, y) = handle(a, ctl, id, false);
                let (ox, _) = handle(a, ctl, id, true);
                // Mid-clip, below the handles.
                click(a, (x + ox) / 2.0, y + 14.0);
            }),
        ),
        Check(
            "fades: the clip has no fades and shows both handles at its corners",
            Box::new(move |c, _| {
                let (_, k) = i2.get();
                let i = c.clip_ids.iter().position(|&x| x == ClipId(k)).ok_or("clip not drawn")?;
                let v = &c.clip_vis[i];
                (fades(c, k) == ClipFades::default() && v.fade_handles && v.fades == (0.0, 0.0)).then_some(()).ok_or(format!(
                    "{:?} handles {} {:?}",
                    fades(c, k),
                    v.fade_handles,
                    v.fades
                ))
            }),
        ),
        DoC(
            "fades: drag the fade-in handle one beat to the right",
            Box::new(move |a, ctl| {
                let id = ClipId(i3.get().1);
                let (x, y) = handle(a, ctl, id, false);
                let beat = ctl.borrow().view.px_per_beat as f32;
                drag(a, x, y, x + beat, y);
            }),
        ),
        Check(
            "fades: the clip fades in over about a beat, as one undo step",
            Box::new(move |c, _| {
                let f = fades(c, i4.get().1);
                ((f.fade_in - PPQ).abs() < PPQ / 8 && f.fade_out == 0 && c.doc.undo_label() == Some("Clip Fade Change"))
                    .then_some(())
                    .ok_or(format!("{f:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "fades: drag the fade-out handle two beats to the left",
            Box::new(move |a, ctl| {
                let id = ClipId(i5.get().1);
                let (x, y) = handle(a, ctl, id, true);
                let beat = ctl.borrow().view.px_per_beat as f32;
                drag(a, x, y, x - 2.0 * beat, y);
            }),
        ),
        Check(
            "fades: the clip fades out over about two beats and the engine gets both fades",
            Box::new(move |c, _| {
                let (_, k) = i6.get();
                let f = fades(c, k);
                let assets: std::collections::HashMap<_, _> = c.project().assets.iter().map(|a| (a.id, 1u64)).collect();
                let (snap, _) = dstudio_core::snapshot::build(c.project(), 48_000.0, &assets);
                let sf = snap.tracks.iter().flat_map(|t| &t.clips).find(|x| x.clip_id == k).map(|x| x.fades);
                // 120 bpm: a beat is 24 000 frames.
                let near = |a: i64, b: i64| (a - b).abs() < 3_000;
                ((f.fade_out - 2 * PPQ).abs() < PPQ / 8 && sf.is_some_and(|(i, o)| near(i, 24_000) && near(o, 48_000)))
                    .then_some(())
                    .ok_or(format!("{f:?} engine {sf:?}"))
            }),
        ),
        Do("fades: undo", Box::new(|a| key(a, "z", true, false))),
        Check(
            "fades: undo takes back the fade-out and keeps the fade-in",
            Box::new(move |c, _| {
                let f = fades(c, i7.get().1);
                (f.fade_out == 0 && f.fade_in > 0).then_some(()).ok_or(format!("{f:?}"))
            }),
        ),
        DoC(
            "fades: drag the diamond on the fade-in's curve up",
            Box::new(move |a, ctl| {
                let id = ClipId(i11.get().1);
                {
                    // Wide enough for a beat's fade to show its diamond.
                    let mut c = ctl.borrow_mut();
                    c.view.px_per_beat = 48.0;
                    c.update_ui(a);
                    c.rebuild_vis();
                }
                handle(a, ctl, id, false); // scrolls the clip's row into view
                let c = ctl.borrow();
                let vis = &c.clip_vis[c.clip_ids.iter().position(|&k| k == id).unwrap_or(0)];
                let ((top, bottom), Some((x, y))) = (vis.fade_ys(&c.view), vis.fade_diamonds(&c.view)[0]) else { return };
                drop(c);
                drag(a, lane_x() + x, lane_y0() + y, lane_x() + x, lane_y0() + y - (bottom - top) / 4.0);
            }),
        ),
        Check(
            "fades: the fade-in is three quarters up halfway, the same length",
            Box::new(move |c, _| {
                let f = fades(c, i12.get().1);
                let middle = dstudio_core::automation::shape(0.5, f.in_curve);
                ((middle - 0.75).abs() < 0.03 && (f.fade_in - PPQ).abs() < PPQ / 8).then_some(()).ok_or(format!("{f:?} middle {middle}"))
            }),
        ),
        DoC(
            "fades: double-click the fade-in handle",
            Box::new(move |a, ctl| {
                let (x, y) = handle(a, ctl, ClipId(i13.get().1), false);
                double_click(a, x, y);
                ctl.borrow_mut().view.px_per_beat = crate::timeline::DEFAULT_PX_PER_BEAT;
            }),
        ),
        Check(
            "fades: the fade is gone",
            Box::new(move |c, _| {
                let f = fades(c, i14.get().1);
                (f == ClipFades::default()).then_some(()).ok_or(format!("{f:?}"))
            }),
        ),
        DoC(
            "silence: import a sine with a second of silence in it on the test track",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let s: Vec<f32> = (0..96_000)
                    .map(|i| {
                        if (24_000..72_000).contains(&i) { 0.0 } else { 0.3 * (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin() }
                    })
                    .collect();
                let path = dir().join("gap.wav");
                crate::wavgen::write_wav_pcm(&path, 48_000, 1, 24, &s).unwrap();
                c.import_files(vec![path], crate::controller::ImportTarget::Track(TrackId(i10.get().0)), Some(16 * PPQ));
            }),
        ),
        DoC(
            "silence: Remove silence",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let gap = c.project().tracks.iter().flat_map(|t| &t.clips).find(|k| k.name == "gap").map(|k| k.id);
                c.select_clip(gap);
                c.remove_silence();
            }),
        ),
        Check(
            "silence: two half-second clips where the sine plays, both selected, one undo step",
            Box::new(|c, _| {
                let p = c.project();
                let parts: Vec<_> = p.tracks.iter().flat_map(|t| &t.clips).filter(|k| k.name == "gap").collect();
                let secs: Vec<_> = parts.iter().map(|k| (k.start, k.source_length as f64 / 48_000.0)).collect();
                // The first keeps 50 ms after it, the second 10 ms before: 3 beats in, less that.
                let ok = matches!(secs[..], [(a, la), (b, lb)] if a == 16 * PPQ && (b - 19 * PPQ + PPQ / 50).abs() < PPQ / 100
                    && (la - 0.55).abs() < 0.002 && (lb - 0.51).abs() < 0.002);
                (ok && c.selected_clips().len() == 2 && c.doc.undo_label() == Some("Remove Silence"))
                    .then_some(())
                    .ok_or(format!("{secs:?}"))
            }),
        ),
        DoC(
            "fades: remove the test track",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.select_clip(None);
                c.execute(Command::RemoveTrack { track: TrackId(i8.get().0) });
                c.view.scroll_y = 0.0;
                c.ui_dirty = true;
            }),
        ),
    ]
}

pub(super) fn clip_selection_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{ClipId, Command, MidiClip, Track, TrackId};
    fn clips(c: &Controller) -> Vec<(u64, i64)> {
        c.project().tracks.first().map(|t| t.midi_clips.iter().map(|k| (k.id.0, k.start)).collect()).unwrap_or_default()
    }
    // The middle of a clip's title, what moves it.
    fn clip_xy(c: &Controller, id: u64) -> (f32, f32) {
        let i = c.clip_ids.iter().position(|&k| k == ClipId(id)).unwrap_or(0);
        let (x, y, w, _) = c.clip_vis[i].rect(&c.view);
        (lane_x() + x + w / 2.0, lane_y0() + y + 8.0)
    }
    // A point on track 0's lane at `beat`, low in the row (clear of the clip name).
    fn lane_at(c: &Controller, beat: f64) -> (f32, f32) {
        (lane_x() + c.view.x_of(beat), lane_y0() + c.view.track_top(0) + c.view.pitch(0) * 0.8)
    }
    fn selected(c: &Controller) -> Vec<u64> {
        let mut v: Vec<u64> = c.selected_clips().iter().map(|k| k.0).collect();
        v.sort();
        v
    }
    let ids = Rc::new(Cell::new((0u64, 0u64)));
    let (i1, i2, i3, i4, i5, i6, i7) = (ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone());
    const B: i64 = dstudio_core::PPQ;
    vec![
        DoC(
            "selection: an instrument track on top with MIDI clips at beats 0-4 and 8-12",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.mixer_open {
                    c.toggle_mixer();
                }
                let n = c.project().next_id;
                let (t, a, k) = (n, n + 1, n + 2);
                c.execute(Command::Batch {
                    label: "selection test".into(),
                    commands: vec![
                        Command::AddTrack {
                            index: Some(0),
                            track: Track::new(TrackId(t), dstudio_core::TrackKind::Instrument, "Select", dstudio_core::ColorIndex::FIRST),
                        },
                        Command::AddMidiClip { track: TrackId(t), clip: MidiClip { id: ClipId(a), ..MidiClip::empty(0, 4 * B) } },
                        Command::AddMidiClip { track: TrackId(t), clip: MidiClip { id: ClipId(k), ..MidiClip::empty(8 * B, 4 * B) } },
                    ],
                });
                i1.set((a, k));
                c.view.scroll_y = 0.0;
                c.view.start_beats = 0.0;
                c.select_clip(None);
                c.ui_dirty = true;
            }),
        ),
        DoC(
            "selection: click the first clip, Shift-click the second",
            Box::new(move |a, ctl| {
                let (x0, y0) = clip_xy(&ctl.borrow(), i2.get().0);
                click(a, x0, y0);
                let (x1, y1) = clip_xy(&ctl.borrow(), i2.get().1);
                with_shift(a, || click(a, x1, y1));
            }),
        ),
        Check(
            "selection: both clips selected, the second focused",
            Box::new(move |c, _| {
                let (a, k) = i3.get();
                (selected(c) == [a, k] && c.selected_clip == Some(ClipId(k))).then_some(()).ok_or(format!(
                    "{:?} focus {:?}",
                    selected(c),
                    c.selected_clip
                ))
            }),
        ),
        DoC(
            "selection: drag the first clip four beats right",
            Box::new(move |a, ctl| {
                let ((x, y), dx) = {
                    let c = ctl.borrow();
                    (clip_xy(&c, i4.get().0), 4.0 * c.view.px_per_beat as f32)
                };
                drag(a, x, y, x + dx, y);
            }),
        ),
        Check(
            "selection: both moved four beats in one undo step, still selected",
            Box::new(move |c, _| {
                let (a, k) = i5.get();
                let ok = clips(c) == [(a, 4 * B), (k, 12 * B)] && c.doc.undo_label() == Some("Move 2 Clips") && selected(c) == [a, k];
                ok.then_some(()).ok_or(format!("{:?} undo {:?} sel {:?}", clips(c), c.doc.undo_label(), selected(c)))
            }),
        ),
        Do("selection: Cmd+D", Box::new(|a| key(a, "d", true, false))),
        Check(
            "selection: copies of both after the span (beats 16 and 24), the copies selected",
            Box::new(|c, _| {
                let starts: Vec<i64> = clips(c).iter().map(|k| k.1).collect();
                let sel = c.selected_clips();
                let ok = starts == [4 * B, 12 * B, 16 * B, 24 * B]
                    && c.doc.undo_label() == Some("Duplicate 2 Clips")
                    && sel.len() == 2
                    && sel.iter().all(|s| c.project().midi_clip(*s).is_some_and(|m| m.start >= 16 * B));
                ok.then_some(()).ok_or(format!("{starts:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do("selection: Delete", Box::new(|a| key(a, Key::Delete, false, false))),
        Check(
            "selection: both copies deleted in one undo step",
            Box::new(move |c, _| {
                let (a, k) = i6.get();
                (clips(c) == [(a, 4 * B), (k, 12 * B)] && c.doc.undo_label() == Some("Delete 2 Clips") && c.selected_clips().is_empty())
                    .then_some(())
                    .ok_or(format!("{:?} undo {:?}", clips(c), c.doc.undo_label()))
            }),
        ),
        DoC(
            "selection: drag a box over both clips from empty lane space",
            Box::new(|a, ctl| {
                let ((x0, y0), (x1, _)) = {
                    let c = ctl.borrow();
                    (lane_at(&c, 20.0), lane_at(&c, 2.0))
                };
                drag(a, x0, y0, x1, y0 - 20.0);
            }),
        ),
        Check(
            "selection: the box selected both clips and is gone after release",
            Box::new(move |c, a| {
                let (x, k) = i7.get();
                (selected(c) == [x, k] && !a.global::<Studio>().get_marquee_on()).then_some(()).ok_or(format!("{:?}", selected(c)))
            }),
        ),
        DoC(
            "selection: Shift-click the first clip to take it out",
            Box::new(move |a, ctl| {
                let (x, y) = clip_xy(&ctl.borrow(), ids.get().0);
                with_shift(a, || click(a, x, y));
            }),
        ),
        Check(
            "selection: only the second clip left",
            Box::new(|c, _| (c.selected_clips().len() == 1).then_some(()).ok_or(format!("{:?}", selected(c)))),
        ),
        DoC(
            "selection: remove the test track",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.select_clip(None);
                let t = c.project().tracks[0].id;
                c.execute(Command::RemoveTrack { track: t });
            }),
        ),
    ]
}

pub(super) fn clip_menu_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{Asset, AssetId, Clip, ClipId, Command, MidiClip, Track, TrackId};
    fn right_click(a: &AppWindow, x: f32, y: f32) {
        let w = a.window();
        let p = LogicalPosition::new(x, y);
        dispatch(w, WindowEvent::PointerMoved { position: p });
        dispatch(w, WindowEvent::PointerPressed { position: p, button: PointerEventButton::Right });
        dispatch(w, WindowEvent::PointerReleased { position: p, button: PointerEventButton::Right });
    }
    fn menu_entry(a: &AppWindow, label: &str) -> Option<(f32, f32, bool)> {
        let s = a.global::<Studio>();
        let items = s.get_menu_items();
        (0..slint::Model::row_count(&items))
            .filter_map(|i| slint::Model::row_data(&items, i))
            .find(|m| m.label == label)
            .map(|m| (s.get_menu_x() + 40.0, s.get_menu_y() + m.y + crate::clip_editor::clipedit::MENU_ROW / 2.0, m.enabled))
    }
    fn click_entry(a: &AppWindow, label: &str) {
        if let Some((x, y, _)) = menu_entry(a, label) {
            click(a, x, y);
        }
    }
    /// The middle of the clip's title.
    fn clip_xy(c: &Controller, id: ClipId) -> (f32, f32) {
        let i = c.clip_ids.iter().position(|&k| k == id).unwrap_or(0);
        let (x, y, w, _) = c.clip_vis[i].rect(&c.view);
        (lane_x() + x + w / 2.0, lane_y0() + y + crate::timeline::CLIP_HEADER / 2.0)
    }
    fn audio_clips(c: &Controller) -> Vec<(u64, i64, u64, bool)> {
        let t = c.project().track(c.selected_track.unwrap_or(TrackId(0))).map(|t| t.clips.clone()).unwrap_or_default();
        t.iter().map(|k| (k.id.0, k.start, k.source_length, k.disabled)).collect()
    }
    let ids = Rc::new(Cell::new((0u64, 0u64, 0u64)));
    let (i1, i2, i3) = (ids.clone(), ids.clone(), ids.clone());
    let (i4, i5) = (ids.clone(), ids.clone());
    vec![
        DoC(
            "clip menu: add its own audio and instrument tracks, an audio clip (beats 4-12) and a MIDI clip (beats 4-8)",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let p = c.project();
                let (a_id, i_id, asset) = (p.next_id, p.next_id + 1, p.next_id + 2);
                c.execute(Command::Batch {
                    label: "clip menu test".into(),
                    commands: vec![
                        Command::AddTrack {
                            index: Some(0),
                            track: Track::new(TrackId(a_id), TrackKind::Audio, "Clip menu", dstudio_core::ColorIndex::FIRST),
                        },
                        Command::AddTrack {
                            index: Some(1),
                            track: Track::new(TrackId(i_id), TrackKind::Instrument, "Clip menu MIDI", dstudio_core::ColorIndex::FIRST),
                        },
                        Command::AddAsset {
                            asset: Asset {
                                id: AssetId(asset),
                                relative_path: None,
                                absolute_path: "/nonexistent/clip-menu-test.wav".into(),
                                sample_rate: 48_000.0,
                                channels: 1,
                                frames: 48_000 * 4,
                            },
                        },
                        Command::AddClip {
                            track: TrackId(a_id),
                            clip: Clip {
                                id: ClipId(asset + 1),
                                asset: AssetId(asset),
                                name: "menu".into(),
                                start: 4 * PPQ,
                                source_offset: 0,
                                source_length: 48_000 * 4,
                                gain: 1.0,
                                warp: Default::default(),
                                disabled: false,
                                clip_loop: None,
                                fades: Default::default(),
                                takes: Vec::new(),
                                comp: Vec::new(),
                            },
                        },
                        Command::AddMidiClip {
                            track: TrackId(i_id),
                            clip: MidiClip { id: ClipId(asset + 2), start: 4 * PPQ, ..MidiClip::empty(4 * PPQ, 4 * PPQ) },
                        },
                    ],
                });
                i1.set((a_id, asset + 1, asset + 2));
                c.select_track(TrackId(a_id));
                c.select_clip(None);
                c.seek_beats(8.0);
            }),
        ),
        DoC(
            "right-click the audio clip",
            Box::new(move |a, ctl| {
                let (x, y) = clip_xy(&ctl.borrow(), ClipId(i2.get().1));
                right_click(a, x, y);
            }),
        ),
        Check(
            "menu: inside the window; Split, Disable and Show in Finder are enabled, Consolidate is not",
            Box::new(|_, a| {
                let on = |l: &str| menu_entry(a, l).is_some_and(|e| e.2);
                let s = a.global::<Studio>();
                let ok = s.get_menu_open()
                    && s.get_menu_y() + s.get_menu_h() <= win().1
                    && on("Split")
                    && on("Disable")
                    && on(crate::clip_editor::clipedit::SHOW_IN_FILES)
                    && menu_entry(a, "Consolidate").is_some_and(|e| !e.2);
                ok.then_some(()).ok_or("clip menu entries".into())
            }),
        ),
        Do("choose Split", Box::new(|a| click_entry(a, "Split"))),
        Check(
            "audio clip cut at beat 8 into two 2 s halves; one undo step; right half selected",
            Box::new(move |c, _| {
                let v = audio_clips(c);
                let ok = v.len() == 2
                    && v[0].1 == 4 * PPQ
                    && v[0].2 == 96_000
                    && v[1].1 == 8 * PPQ
                    && v[1].2 == 96_000
                    && c.doc.undo_label() == Some("Split Clip")
                    && c.selected_clip == Some(ClipId(v[1].0));
                ok.then_some(()).ok_or(format!("{v:?} {:?}", c.doc.undo_label()))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "undo joined the clip again",
            Box::new(|c, _| {
                let v = audio_clips(c);
                (v.len() == 1 && v[0].2 == 48_000 * 4).then_some(()).ok_or(format!("{v:?}"))
            }),
        ),
        DoC(
            "select the clip, Cmd+E",
            Box::new(move |a, ctl| {
                ctl.borrow_mut().select_clip(Some(ClipId(i3.get().1)));
                key(a, "e", true, false);
            }),
        ),
        Check(
            "Cmd+E split it at the playhead",
            Box::new(|c, _| {
                let v = audio_clips(c);
                (v.len() == 2 && v[1].1 == 8 * PPQ).then_some(()).ok_or(format!("{v:?}"))
            }),
        ),
        Do("press 0", Box::new(|a| key(a, "0", false, false))),
        Check(
            "the right half is disabled and drawn grey",
            Box::new(|c, _| {
                let v = audio_clips(c);
                let i = c.clip_ids.iter().position(|k| Some(k.0) == v.get(1).map(|x| x.0)).ok_or("no vis")?;
                (v[1].3 && !v[0].3 && c.clip_vis[i].muted && c.doc.undo_label() == Some("Disable Clip"))
                    .then_some(())
                    .ok_or(format!("{v:?}"))
            }),
        ),
        DoC(
            "right-click the disabled half",
            Box::new(|a, ctl| {
                let id = ctl.borrow().selected_clip.unwrap_or(ClipId(0));
                let (x, y) = clip_xy(&ctl.borrow(), id);
                right_click(a, x, y);
            }),
        ),
        Check(
            "menu offers Enable instead of Disable",
            Box::new(|_, a| {
                (menu_entry(a, "Enable").is_some() && menu_entry(a, "Disable").is_none()).then_some(()).ok_or("menu labels".into())
            }),
        ),
        Do("choose Enable", Box::new(|a| click_entry(a, "Enable"))),
        Check(
            "both halves enabled again",
            Box::new(|c, _| {
                let v = audio_clips(c);
                (v.len() == 2 && !v[0].3 && !v[1].3).then_some(()).ok_or(format!("{v:?}"))
            }),
        ),
        DoC(
            "move the playhead to beat 6 (beat 8 is outside the MIDI clip); a running device applies it at its next block",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.project().tracks[1].id;
                c.select_track(t);
                c.seek_beats(6.0);
            }),
        ),
        DoC(
            "right-click the MIDI clip and choose Split",
            Box::new(move |a, ctl| {
                let mid = ClipId(i4.get().2);
                let (x, y) = clip_xy(&ctl.borrow(), mid);
                right_click(a, x, y);
                click_entry(a, "Split");
            }),
        ),
        Check(
            "MIDI clip split at beat 6 into 2 + 2 beats",
            Box::new(|c, _| {
                let m = &c.project().tracks[1].midi_clips;
                (m.len() == 2 && m[0].length == 2 * PPQ && m[1].start == 6 * PPQ && m[1].length == 2 * PPQ)
                    .then_some(())
                    .ok_or(format!("{} clips", m.len()))
            }),
        ),
        DoC("⌥-drag below the last track: the bottom panel out of the way", Box::new(|_, ctl| ctl.borrow_mut().toggle_bottom_collapse())),
        DoC(
            "⌥-drag: press the clip and let go below the tracks",
            Box::new(|a, ctl| {
                let (x, y, below) = {
                    let c = ctl.borrow();
                    let (x, y) = clip_xy(&c, c.project().tracks[1].midi_clips[0].id);
                    (x, y, c.lanes_end_y() + 10.0)
                };
                dispatch(a.window(), WindowEvent::KeyPressed { text: slint::platform::Key::Alt.into() });
                drag(a, x, y, x, below);
                dispatch(a.window(), WindowEvent::KeyReleased { text: slint::platform::Key::Alt.into() });
            }),
        ),
        Check(
            "a new last track has the clip's copy and the name of its track; the clip itself stays",
            Box::new(|c, _| {
                let p = c.project();
                let (from, new) = (&p.tracks[1], p.tracks.iter().rfind(|t| !t.is_return()).ok_or("no tracks")?);
                (new.id != from.id
                    && new.name == from.name
                    && new.midi_clips.len() == 1
                    && new.midi_clips[0].start == from.midi_clips[0].start
                    && from.midi_clips.len() == 2
                    && c.selected_clip == Some(new.midi_clips[0].id)
                    && c.doc.undo_label() == Some("Duplicate Clip to New Track"))
                .then_some(())
                .ok_or(format!("{} with {} clips, {:?}", new.name, new.midi_clips.len(), c.doc.undo_label()))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "click the instrument track's icon",
            Box::new(|a, ctl| {
                let (x, y, _, h) = {
                    let c = ctl.borrow();
                    c.track_rect(c.project().tracks[1].id).unwrap_or_default()
                };
                click(a, x + 34.0, y + h / 2.0 - 9.0);
            }),
        ),
        Check(
            "the bottom panel opens on its instrument",
            Box::new(|c, _| {
                (c.device_panel_shown() && !c.bottom_collapsed() && c.selected_track == Some(c.project().tracks[1].id))
                    .then_some(())
                    .ok_or(format!("shown {}, track {:?}", c.device_panel_shown(), c.selected_track))
            }),
        ),
        DoC(
            "⌥-drag below the last track: the clip editor's panel back",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.set_bottom_tab(crate::controller::BottomTab::Clip);
                if c.bottom_collapsed() {
                    c.toggle_bottom_collapse();
                }
            }),
        ),
        DoC(
            "clip menu: remove the test tracks and clips",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let (a_id, _, mid) = i5.get();
                let inst = c.project().tracks[1].id;
                c.execute(Command::Batch {
                    label: "clip menu cleanup".into(),
                    commands: vec![
                        Command::RemoveTrack { track: TrackId(a_id) },
                        Command::RemoveTrack { track: inst },
                        Command::RemoveAsset { asset: AssetId(mid - 2) },
                    ],
                });
                c.select_clip(None);
                c.seek_beats(0.0);
            }),
        ),
        Check(
            "clip menu: project back to its earlier tracks and assets",
            Box::new(|c, _| {
                let p = c.project();
                (!p.tracks.iter().any(|t| t.name.starts_with("Clip menu"))
                    && !p.assets.iter().any(|a| a.absolute_path.contains("clip-menu-test")))
                .then_some(())
                .ok_or("leftovers".into())
            }),
        ),
    ]
}
