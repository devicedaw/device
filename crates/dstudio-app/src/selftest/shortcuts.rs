//! Self-test sections: keyboard shortcuts and mouse gestures.

use super::harness::*;
use super::run_dir;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::{PPQ, TrackId, TrackKind};
use slint::ComponentHandle;
use slint::platform::{Key, WindowEvent};
use std::cell::Cell;
use std::rc::Rc;

/// Expanded automation rows: expanding a track without other lanes opens Pan, + adds the next
/// parameter below a row, × closes a row (its automation stays), and a row's right-click menu
/// deletes its automation or closes it. The added track and the UI state are put back at the end.
pub(super) fn shortcut_page_steps() -> Vec<Step> {
    use Step::*;
    fn row_of(c: &Controller, action: &str) -> i32 {
        c.settings.keys.shown.borrow().iter().position(|a| *a == Some(action)).map_or(-1, |i| i as i32)
    }
    fn rows(a: &AppWindow) -> Vec<crate::ShortcutRow> {
        let m = a.global::<Studio>().get_shortcut_rows();
        (0..slint::Model::row_count(&m)).filter_map(|i| slint::Model::row_data(&m, i)).collect()
    }
    fn chords(c: &Controller, action: &str) -> Vec<String> {
        c.settings.keys.map.chords_for(action).iter().map(|ch| ch.spec()).collect()
    }
    vec![
        DoC(
            "shortcuts: open Settings › Shortcuts",
            Box::new(|a, ctl| {
                ctl.borrow_mut().open_settings();
                a.global::<Studio>().invoke_settings_page_select(crate::shortcuts::SHORTCUTS_PAGE as i32);
            }),
        ),
        Check(
            "shortcuts: the page lists Transport first, Play / pause on Space (Always), nothing to reset",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let r = rows(a);
                let play = r.iter().find(|r| r.label == "Play / pause");
                let keys = play.and_then(|p| slint::Model::row_data(&p.chords, 0)).map(|k| {
                    (0..slint::Model::row_count(&k.parts)).filter_map(|i| slint::Model::row_data(&k.parts, i)).collect::<Vec<_>>()
                });
                (s.get_settings_page() == 4
                    && r.first().is_some_and(|h| h.header && h.label == "Transport")
                    && play.is_some_and(|p| p.context == "Always")
                    && keys == Some(vec!["Space".into()])
                    && !s.get_shortcut_reset_enabled()
                    && r.iter().filter(|r| r.header).count() == crate::shortcuts::SECTIONS.len() + 1)
                    .then_some(())
                    .ok_or(format!("page {} first {:?} play keys {keys:?}", s.get_settings_page(), r.first().map(|h| h.label.clone())))
            }),
        ),
        DoC(
            "shortcuts: click Tap tempo's keys",
            Box::new(|a, ctl| {
                let row = row_of(&ctl.borrow(), "transport.tap_tempo");
                a.global::<Studio>().invoke_shortcut_record(row);
            }),
        ),
        Check(
            "shortcuts: Tap tempo is waiting for keys",
            Box::new(|c, a| {
                (a.global::<Studio>().get_shortcut_recording()
                    && rows(a).iter().any(|r| r.label == "Tap tempo" && r.recording)
                    && c.settings.keys.recording == Some("transport.tap_tempo"))
                .then_some(())
                .ok_or(format!("recording {:?}", c.settings.keys.recording))
            }),
        ),
        Do("shortcuts: press ⇧⌘Y", Box::new(|a| key(a, "y", true, true))),
        Check(
            "shortcuts: Tap tempo is ⇧⌘Y, saved as a change, Reset to defaults lit",
            Box::new(|c, a| {
                let want = vec!["primary+shift+y".to_string()];
                (chords(c, "transport.tap_tempo") == want
                    && c.settings.prefs.shortcuts.get("transport.tap_tempo") == Some(&want)
                    && c.settings.keys.recording.is_none()
                    && a.global::<Studio>().get_shortcut_reset_enabled()
                    && c.settings.open)
                    .then_some(())
                    .ok_or(format!("tap {:?} saved {:?}", chords(c, "transport.tap_tempo"), c.settings.prefs.shortcuts))
            }),
        ),
        DoC(
            "shortcuts: record Loop on / off, press Space (Play / pause has it in the same context)",
            Box::new(|a, ctl| {
                let row = row_of(&ctl.borrow(), "transport.loop_toggle");
                a.global::<Studio>().invoke_shortcut_record(row);
                key(a, " ", false, false);
            }),
        ),
        Check(
            "shortcuts: Space is Loop on / off now; Play / pause is Unmapped",
            Box::new(|c, a| {
                let play_unmapped = rows(a).iter().any(|r| r.label == "Play / pause" && slint::Model::row_count(&r.chords) == 0);
                (chords(c, "transport.loop_toggle") == ["space"] && chords(c, "transport.play_pause").is_empty() && play_unmapped)
                    .then_some(())
                    .ok_or(format!("loop {:?} play {:?}", chords(c, "transport.loop_toggle"), chords(c, "transport.play_pause")))
            }),
        ),
        DoC(
            "shortcuts: record Cut selected clips, then Escape",
            Box::new(|a, ctl| {
                let row = row_of(&ctl.borrow(), "clip.cut");
                a.global::<Studio>().invoke_shortcut_record(row);
                key(a, Key::Escape, false, false);
            }),
        ),
        Check(
            "shortcuts: Escape cancelled the recording only (Cut keeps ⌘X, Settings stays open)",
            Box::new(|c, _| {
                (chords(c, "clip.cut") == ["primary+x"] && c.settings.keys.recording.is_none() && c.settings.open)
                    .then_some(())
                    .ok_or(format!("cut {:?} open {}", chords(c, "clip.cut"), c.settings.open))
            }),
        ),
        DoC(
            "shortcuts: × on Undo last action",
            Box::new(|a, ctl| {
                let row = row_of(&ctl.borrow(), "edit.undo");
                a.global::<Studio>().invoke_shortcut_clear(row);
            }),
        ),
        Check(
            "shortcuts: Undo is unmapped and ⌘Z does nothing",
            Box::new(|c, _| {
                let z = dstudio_core::keymap::Chord::parse("primary+z").unwrap();
                (chords(c, "edit.undo").is_empty() && c.settings.keys.map.resolve(&z, &dstudio_core::keymap::Context::default()).is_none())
                    .then_some(())
                    .ok_or(format!("undo {:?}", chords(c, "edit.undo")))
            }),
        ),
        Do("shortcuts: search \"loop\"", Box::new(|a| a.global::<Studio>().invoke_shortcuts_search("loop".into()))),
        Check(
            "shortcuts: only Transport › Loop selection, Loop on / off and the clip loop gesture are left",
            Box::new(|_, a| {
                let labels: Vec<String> = rows(a).iter().map(|r| r.label.to_string()).collect();
                (labels == ["Transport", "Loop selection", "Loop on / off", "Mouse & modifiers", "Loop / extend clip"])
                    .then_some(())
                    .ok_or(format!("{labels:?}"))
            }),
        ),
        Do("shortcuts: search \"zzz\"", Box::new(|a| a.global::<Studio>().invoke_shortcuts_search("zzz".into()))),
        Check(
            "shortcuts: nothing matches",
            Box::new(|_, a| (rows(a).is_empty() && a.global::<Studio>().get_shortcut_empty()).then_some(()).ok_or("rows left".into())),
        ),
        Do(
            "shortcuts: clear the search, Reset to defaults",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_shortcuts_search("".into());
                s.invoke_shortcuts_reset();
            }),
        ),
        Check(
            "shortcuts: every default is back and nothing is saved",
            Box::new(|c, a| {
                (c.settings.keys.map == crate::app_keymap()
                    && c.settings.prefs.shortcuts.is_empty()
                    && !a.global::<Studio>().get_shortcut_reset_enabled()
                    && !rows(a).is_empty())
                .then_some(())
                .ok_or(format!("saved {:?}", c.settings.prefs.shortcuts))
            }),
        ),
        Do("shortcuts: open the Preset menu", Box::new(|a| a.global::<Studio>().invoke_settings_dropdown(4))),
        Check(
            "shortcuts: the menu lists the nine presets, Device checked",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let items = s.get_settings_menu_items();
                let labels: Vec<String> = (0..slint::Model::row_count(&items))
                    .filter_map(|i| slint::Model::row_data(&items, i))
                    .map(|it| format!("{}{}", it.label, if it.checked { " ✓" } else { "" }))
                    .collect();
                (s.get_settings_menu_open() && labels.len() == 9 && labels[0] == "Device ✓" && labels[2] == "Logic Pro")
                    .then_some(())
                    .ok_or(format!("{labels:?}"))
            }),
        ),
        Do("shortcuts: pick Logic Pro", Box::new(|a| a.global::<Studio>().invoke_settings_menu_pick(2))),
        Check(
            "shortcuts: Logic Pro's keys are in use (Loop on / off on C), saved, nothing to reset",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let r = rows(a);
                let lp = r.iter().find(|r| r.label == "Loop on / off");
                let keys = lp.and_then(|p| slint::Model::row_data(&p.chords, 0)).map(|k| {
                    (0..slint::Model::row_count(&k.parts)).filter_map(|i| slint::Model::row_data(&k.parts, i)).collect::<Vec<_>>()
                });
                (c.settings.prefs.shortcut_preset == "Logic Pro"
                    && s.get_shortcut_preset() == "Logic Pro"
                    && !s.get_settings_menu_open()
                    && keys == Some(vec!["C".into()])
                    && !s.get_shortcut_reset_enabled())
                .then_some(())
                .ok_or(format!("preset {:?} keys {keys:?}", c.settings.prefs.shortcut_preset))
            }),
        ),
        Do(
            "shortcuts: back to the Device preset",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_settings_dropdown(4);
                s.invoke_settings_menu_pick(0);
            }),
        ),
        Check(
            "shortcuts: the default keys are back",
            Box::new(|c, a| {
                (c.settings.keys.map == crate::app_keymap()
                    && c.settings.prefs.shortcut_preset.is_empty()
                    && a.global::<Studio>().get_shortcut_preset() == "Device")
                    .then_some(())
                    .ok_or(format!("preset {:?}", c.settings.prefs.shortcut_preset))
            }),
        ),
        DoC("shortcuts: close Settings", Box::new(|_, ctl| ctl.borrow_mut().close_settings())),
    ]
}

/// Mouse & modifiers: ⌥-drag copies a clip, ⇧-drag on its right edge time-stretches it, the
/// top-right corner loops it, ⌥ + scroll changes the track heights, and a double-click deletes
/// a piano roll note. Driven through the controller's pointer entry points.
pub(super) fn gesture_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{ClipId, Command, MidiClip, Track, TrackId};
    const B: i64 = dstudio_core::PPQ;
    /// Lane point on the clip: (x, y) at the fraction `fx` of its width, `fy` of its height.
    fn at(c: &mut Controller, id: ClipId, fx: f32, fy: f32) -> (f32, f32) {
        c.rebuild_vis();
        let i = c.clip_ids.iter().position(|&k| k == id).unwrap_or(0);
        let (x, y, w, h) = c.clip_vis[i].rect(&c.view);
        (x + w * fx, y + h * fy)
    }
    fn last_label(c: &Controller) -> String {
        c.doc.history_labels().last().cloned().unwrap_or_default()
    }
    let ids = Rc::new(Cell::new((TrackId(0), ClipId(0))));
    let (_, i2, i3, i4, i5, i6, i7, i8) =
        (ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids.clone());
    let heights = Rc::new(Cell::new(0f32));
    let (h1, h2) = (heights.clone(), heights.clone());
    let span = Rc::new(Cell::new((0i64, 0i64)));
    let (p1, p2, p3, p4) = (span.clone(), span.clone(), span.clone(), span.clone());
    let i0 = ids.clone();
    vec![
        DoC(
            "gestures: a 2 s sine on a new audio track",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.mixer_open {
                    c.toggle_mixer();
                }
                let d = run_dir().join("gestures");
                let _ = std::fs::remove_dir_all(&d);
                std::fs::create_dir_all(&d).unwrap();
                let s: Vec<f32> = (0..96_000).map(|i| 0.3 * (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin()).collect();
                crate::wavgen::write_wav_pcm(&d.join("g.wav"), 48_000, 1, 24, &s).unwrap();
                c.view.start_beats = 0.0;
                c.view.scroll_y = 0.0;
                c.import_files(vec![d.join("g.wav")], crate::controller::ImportTarget::NewTrack, Some(4 * B));
            }),
        ),
        DoC(
            "gestures: ⌥-drag the clip four beats to the right",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                // The import finishes in the background, so find its clip (the newest one) now.
                let found = c.project().tracks.iter().flat_map(|t| t.clips.iter().map(move |k| (t.id, k.id))).max_by_key(|&(_, k)| k.0);
                if let Some((t, k)) = found {
                    i0.set((t, k));
                    let s0 = c.project().clip(k).map_or(0, |k| k.start);
                    let l0 = c.project().clip(k).map_or(0, |clip| c.project().clip_length_ticks(clip));
                    p1.set((s0, l0));
                    let top = c.project().track_index(t).map_or(0.0, |i| c.view.track_top(i) as f64);
                    c.view.scroll_y = (top - 40.0).max(0.0);
                }
                let (_, k) = i2.get();
                let (x, y) = at(&mut c, k, 0.5, 0.7);
                let dx = 4.0 * c.view.px_per_beat as f32;
                c.snap.bypass = false;
                c.pointer_mods(0, x, y, false, true);
                c.pointer_mods(1, x + dx, y, false, false);
                c.pointer_mods(2, x + dx, y, false, false);
            }),
        ),
        Check(
            "gestures: the original stays put and a copy starts four beats later, one undo step \"Duplicate Clip\"",
            Box::new(move |c, _| {
                let (t, k) = i3.get();
                let (s0, _) = p2.get();
                let starts: Vec<i64> = c.project().track(t).map(|t| t.clips.iter().map(|k| k.start).collect()).unwrap_or_default();
                let orig = c.project().clip(k).map(|k| k.start);
                (starts.len() == 2 && orig == Some(s0) && starts.contains(&(s0 + 4 * B)) && last_label(c) == "Duplicate Clip")
                    .then_some(())
                    .ok_or(format!("starts {starts:?} orig {orig:?} last {:?}", last_label(c)))
            }),
        ),
        DoC(
            "gestures: undo, then ⇧-drag the clip's right edge two beats in",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                let (_, k) = i4.get();
                let (x, y) = at(&mut c, k, 1.0, 0.7);
                let dx = 2.0 * c.view.px_per_beat as f32;
                c.pointer_mods(0, x - 2.0, y, true, false);
                c.pointer_mods(1, x - 2.0 - dx, y, false, false);
                c.pointer_mods(2, x - 2.0 - dx, y, false, false);
            }),
        ),
        Check(
            "gestures: warp on, the clip two beats shorter and faster to match, one undo step \"Stretch Clip\"",
            Box::new(move |c, _| {
                let (_, k) = i5.get();
                let (_, l0) = p3.get();
                let want = l0 as f64 / (l0 - 2 * B) as f64;
                let clip = c.project().clip(k).ok_or("no clip")?;
                let len = c.project().clip_length_ticks(clip);
                (clip.warp.enabled
                    && (clip.warp.speed - want).abs() < 0.05
                    && (len - (l0 - 2 * B)).abs() < B / 8
                    && last_label(c) == "Stretch Clip")
                    .then_some(())
                    .ok_or(format!("warp {} speed {} len {len} last {:?}", clip.warp.enabled, clip.warp.speed, last_label(c)))
            }),
        ),
        DoC(
            "gestures: undo, then drag the clip's top-right corner four beats out",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                let (_, k) = i6.get();
                let (x, y) = at(&mut c, k, 1.0, 0.0);
                let dx = 4.0 * c.view.px_per_beat as f32;
                c.pointer_mods(0, x - 2.0, y + 2.0, false, false);
                c.pointer_mods(1, x - 2.0 + dx, y + 2.0, false, false);
                c.pointer_mods(2, x - 2.0 + dx, y + 2.0, false, false);
            }),
        ),
        Check(
            "gestures: the clip loops its whole content over four more beats, one undo step \"Clip Loop\"",
            Box::new(move |c, _| {
                let (_, k) = i7.get();
                let (_, l0) = p4.get();
                let l = c.project().clip(k).and_then(|k| k.clip_loop);
                l.is_some_and(|l| {
                    l.on && (l.end - l.start - l0).abs() < B / 8 && (l.length - (l0 + 4 * B)).abs() < B / 8 && last_label(c) == "Clip Loop"
                })
                .then_some(())
                .ok_or(format!("loop {l:?} last {:?}", last_label(c)))
            }),
        ),
        DoC(
            "gestures: ⌥ + scroll over the lanes",
            Box::new(move |a, ctl| {
                let t = i8.get().0;
                h1.set(ctl.borrow().project().track(t).map_or(0.0, |t| t.height));
                a.global::<Studio>().invoke_lane_scroll(0.0, 40.0, 100.0, 2);
            }),
        ),
        Check(
            "gestures: every row is taller by the same factor",
            Box::new(move |c, _| {
                let t = ids.get().0;
                let h = c.project().track(t).map_or(0.0, |t| t.height);
                let want = (h2.get() * 0.4f32.exp()).min(dstudio_core::Track::HEIGHT_RANGE.1);
                ((h - want).abs() < 0.01).then_some(()).ok_or(format!("height {h} want {want}"))
            }),
        ),
        Do("gestures: ⌥ + scroll back", Box::new(|a| a.global::<Studio>().invoke_lane_scroll(0.0, -40.0, 100.0, 2))),
        DoC(
            "gestures: a MIDI clip with two notes open in the piano roll; double-click the first note",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let n = c.project().next_id;
                let (t, k) = (TrackId(n), ClipId(n + 1));
                let note = |id, start| dstudio_core::midi::Note { id, pitch: 60, start, length: B, velocity: 100, muted: false };
                c.execute(Command::Batch {
                    label: "gesture test".into(),
                    commands: vec![
                        Command::AddTrack {
                            index: None,
                            track: Track::new(t, dstudio_core::TrackKind::Instrument, "Notes", dstudio_core::ColorIndex::FIRST),
                        },
                        Command::AddMidiClip {
                            track: t,
                            clip: MidiClip { id: k, notes: vec![note(1, 0), note(2, 2 * B)], ..MidiClip::empty(0, 4 * B) },
                        },
                    ],
                });
                c.select_track(t);
                c.select_clip(Some(k));
                c.set_bottom_tab(crate::controller::BottomTab::Clip);
                c.pr.selected.clear();
                let v = c.pr_view();
                let (x, y) = (v.x_of(0.5), v.y_of(60) + crate::clip_editor::pianoroll::ROW_H / 2.0);
                c.pr.last_down = None;
                for kind in [0, 2, 0, 2] {
                    c.pr_pointer(kind, x, y, false, false, false);
                }
            }),
        ),
        Check(
            "gestures: the first note is gone, the second kept, one undo step \"Delete Note\"",
            Box::new(|c, _| {
                let notes: Vec<u32> = c.pr_clip().map(|m| m.notes.iter().map(|n| n.id).collect()).unwrap_or_default();
                (notes == vec![2] && last_label(c) == "Delete Note")
                    .then_some(())
                    .ok_or(format!("notes {notes:?} last {:?}", last_label(c)))
            }),
        ),
        DoC(
            "gestures: turn the MIDI clip's loop off, then drag its top-right corner four beats out",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(k) = c.pr.clip else { return };
                let off = dstudio_core::midi::ClipLoop { on: false, ..dstudio_core::midi::ClipLoop::whole(4 * B) };
                c.execute(Command::SetMidiLoop { clip: k, clip_loop: Some(off), length: 4 * B });
                if let Some((ti, _)) = c.project().find_midi_clip(k) {
                    c.view.scroll_y = (c.view.track_offset(ti) as f64 - 20.0).max(0.0);
                }
                let (x, y) = at(&mut c, k, 1.0, 0.0);
                let dx = 4.0 * c.view.px_per_beat as f32;
                c.snap.bypass = false;
                c.pointer_mods(0, x - 2.0, y + 2.0, false, false);
                c.pointer_mods(1, x - 2.0 + dx, y + 2.0, false, false);
                c.pointer_mods(2, x - 2.0 + dx, y + 2.0, false, false);
            }),
        ),
        Check(
            "gestures: the MIDI clip loops its four beats over eight, one undo step \"Clip Loop\"",
            Box::new(|c, _| {
                let m = c.pr.clip.and_then(|k| c.project().midi_clip(k)).ok_or("no clip")?;
                let l = m.clip_loop;
                (m.length == 8 * B && l.is_some_and(|l| l.on && l.start == 0 && l.end == 4 * B) && last_label(c) == "Clip Loop")
                    .then_some(())
                    .ok_or(format!("length {} loop {l:?} last {:?}", m.length, last_label(c)))
            }),
        ),
    ]
}

/// The rest of the shortcut list: move clips to the track below, 0 / M on a clip, glue notes,
/// the mixer's strip keys, ⇧Tab between the clip editor and the devices, interface zoom.
pub(super) fn more_key_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::keymap::Chord;
    let state: Rc<Cell<Option<(dstudio_core::ClipId, TrackId, TrackId)>>> = Rc::new(Cell::new(None));
    let (s0, s1, s2, s3, s4, s5) = (state.clone(), state.clone(), state.clone(), state.clone(), state.clone(), state.clone());
    let (s6, s7) = (state.clone(), state.clone());
    let zoom = Rc::new(Cell::new(0u32));
    let (z0, z1) = (zoom.clone(), zoom.clone());
    fn last_label(c: &Controller) -> String {
        c.doc.history_labels().last().cloned().unwrap_or_default()
    }
    fn bind(ctl: &Ctl, action: &str, chord: &str) {
        let chords = Chord::parse(chord).into_iter().collect();
        ctl.borrow_mut().settings.keys.map.set_chords(action, chords);
    }
    vec![
        DoC(
            "keys: two instrument tracks, a MIDI clip with two C4s on the first; move-to-track-below on ⌘⌥J",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = false;
                let a = c.add_instrument_track();
                let b = c.add_instrument_track();
                let (Some(a), Some(b)) = (a, b) else { return };
                let mut m = dstudio_core::MidiClip::empty(104 * dstudio_core::PPQ, 4 * dstudio_core::PPQ);
                let n = |id, start| dstudio_core::midi::Note {
                    id,
                    pitch: 60,
                    start,
                    length: dstudio_core::PPQ / 2,
                    velocity: 100,
                    muted: false,
                };
                m.notes = vec![n(1, 0), n(2, dstudio_core::PPQ)];
                c.execute(dstudio_core::Command::AddMidiClip { track: a, clip: m });
                let Some(id) = c.project().track(a).and_then(|t| t.midi_clips.first()).map(|m| m.id) else { return };
                c.select_track(a);
                c.select_clip(Some(id));
                c.pr.focused = false;
                s0.set(Some((id, a, b)));
                drop(c);
                bind(ctl, "clip.move_to_track_below", "primary+alt+j");
            }),
        ),
        Do("keys: ⌘⌥J", Box::new(|a| key_alt(a, "j", true))),
        Check(
            "keys: the clip moved to the track below at the same start, one undo step \"Move Clip\", still selected",
            Box::new(move |c, _| {
                let (id, _, b) = s1.get().ok_or("no setup")?;
                let on_b =
                    c.project().track(b).is_some_and(|t| t.midi_clips.iter().any(|m| m.id == id && m.start == 104 * dstudio_core::PPQ));
                (on_b && last_label(c) == "Move Clip" && c.selected_clip == Some(id) && c.selected_track == Some(b))
                    .then_some(())
                    .ok_or(format!("on b {on_b} last {:?} selected {:?}", last_label(c), c.selected_clip))
            }),
        ),
        DoC(
            "keys: M on the selected clip",
            Box::new(|a, ctl| {
                bind(ctl, "clip.move_to_track_below", "");
                key(a, "m", false, false);
            }),
        ),
        Check(
            "keys: M disabled the clip, not the track (\"Disable Clip\")",
            Box::new(move |c, _| {
                let (id, _, b) = s2.get().ok_or("no setup")?;
                let off = c.project().midi_clip(id).is_some_and(|m| m.disabled);
                let muted = c.project().track(b).is_some_and(|t| t.mute);
                (off && !muted && last_label(c) == "Disable Clip")
                    .then_some(())
                    .ok_or(format!("off {off} muted {muted} last {:?}", last_label(c)))
            }),
        ),
        Do("keys: 0", Box::new(|a| key(a, "0", false, false))),
        Check(
            "keys: 0 enabled it again",
            Box::new(move |c, _| {
                let (id, _, _) = s3.get().ok_or("no setup")?;
                c.project().midi_clip(id).is_some_and(|m| !m.disabled).then_some(()).ok_or(format!("last {:?}", last_label(c)))
            }),
        ),
        DoC(
            "keys: ⇧→, then ⌘←",
            Box::new(|a, _| {
                key(a, Key::RightArrow, false, true);
                key(a, Key::LeftArrow, true, false);
            }),
        ),
        Check(
            "keys: the clip moved a bar on and a hair back, two undo steps",
            Box::new(move |c, _| {
                let (id, _, _) = s7.get().ok_or("no setup")?;
                let want = 104 * dstudio_core::PPQ + c.project().ticks_per_bar() - dstudio_core::PPQ / 40;
                let start = c.project().midi_clip(id).map(|m| m.start);
                let labels = c.doc.history_labels();
                (start == Some(want) && labels.ends_with(&["Move Clip".into(), "Move Clip".into()]))
                    .then_some(())
                    .ok_or(format!("start {start:?} want {want} last {:?}", last_label(c)))
            }),
        ),
        DoC(
            "keys: piano roll focused, both notes selected, glue on ⌘⌥J",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.pr.focused = true;
                    c.pr_select_all();
                }
                bind(ctl, "midi.glue", "primary+alt+j");
                key_alt(a, "j", true);
            }),
        ),
        Check(
            "keys: one C4 from the first start to the second's end, one undo step \"Glue Notes\"",
            Box::new(move |c, _| {
                let (id, _, _) = s4.get().ok_or("no setup")?;
                let notes = c.project().midi_clip(id).map(|m| m.notes.clone()).unwrap_or_default();
                let ppq = dstudio_core::PPQ;
                (notes.len() == 1 && notes[0].start == 0 && notes[0].length == ppq + ppq / 2 && last_label(c) == "Glue Notes")
                    .then_some(())
                    .ok_or(format!("notes {notes:?} last {:?}", last_label(c)))
            }),
        ),
        DoC(
            "keys: piano roll unfocused, the clip selected: ⇧Tab",
            Box::new(|a, ctl| {
                bind(ctl, "midi.glue", "");
                ctl.borrow_mut().pr.focused = false;
                ctl.borrow_mut().set_bottom_tab(crate::controller::BottomTab::Clip);
                key(a, Key::Backtab, false, true);
            }),
        ),
        Check(
            "keys: ⇧Tab switched the bottom panel to the devices",
            Box::new(|c, _| (c.bottom_tab == crate::controller::BottomTab::Devices).then_some(()).ok_or(format!("tab {:?}", c.bottom_tab))),
        ),
        Do("keys: ⇧Tab again", Box::new(|a| key(a, Key::Backtab, false, true))),
        Check(
            "keys: back on the clip editor",
            Box::new(|c, _| (c.bottom_tab == crate::controller::BottomTab::Clip).then_some(()).ok_or(format!("tab {:?}", c.bottom_tab))),
        ),
        DoC(
            "keys: the mixer open, the first instrument track selected: →",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.select_clip(None);
                    c.mixer_open = true;
                    if let Some((_, t, _)) = state.get() {
                        c.select_track(t);
                    }
                }
                key(a, Key::RightArrow, false, false);
            }),
        ),
        Check(
            "keys: → selected the next strip",
            Box::new(move |c, _| {
                let (_, _, b) = s6.get().ok_or("no setup")?;
                (c.selected_track == Some(b)).then_some(()).ok_or(format!("selected {:?} want {b:?}", c.selected_track))
            }),
        ),
        DoC(
            "keys: ↑, then close the mixer",
            Box::new(|a, ctl| {
                key(a, Key::UpArrow, false, false);
                ctl.borrow_mut().mixer_open = false;
            }),
        ),
        Check(
            "keys: ↑ went back to the first instrument track's strip",
            Box::new(move |c, _| {
                let (_, t, _) = s5.get().ok_or("no setup")?;
                (c.selected_track == Some(t)).then_some(()).ok_or(format!("selected {:?} want {t:?}", c.selected_track))
            }),
        ),
        Do("keys: ⌘=", Box::new(|a| key(a, "=", true, false))),
        DoC(
            "keys: note the zoom, then ⌘-",
            Box::new(move |a, ctl| {
                z0.set(ctl.borrow().settings.prefs.interface_zoom);
                key(a, "-", true, false);
            }),
        ),
        Check(
            "keys: ⌘= zoomed the interface in a step and ⌘- back out",
            Box::new(move |c, _| {
                let (zin, z) = (z1.get(), c.settings.prefs.interface_zoom);
                (zin > crate::zoom::MIN_PERCENT && z + crate::zoom::STEP_PERCENT == zin).then_some(()).ok_or(format!("in {zin} out {z}"))
            }),
        ),
    ]
}

pub(super) fn default_key_steps() -> Vec<Step> {
    use Step::*;
    let clip: Rc<Cell<Option<dstudio_core::ClipId>>> = Rc::new(Cell::new(None));
    let (c0, c1, c2, c3, c4) = (clip.clone(), clip.clone(), clip.clone(), clip.clone(), clip.clone());
    let tracks = Rc::new(Cell::new(0usize));
    let (t0, t1, t2) = (tracks.clone(), tracks.clone(), tracks.clone());
    fn notes(c: &Controller, id: Option<dstudio_core::ClipId>) -> Vec<dstudio_core::midi::Note> {
        id.and_then(|id| c.project().midi_clip(id)).map(|m| m.notes.clone()).unwrap_or_default()
    }
    fn last_label(c: &Controller) -> String {
        c.doc.history_labels().last().cloned().unwrap_or_default()
    }
    vec![
        DoC(
            "keys: a MIDI clip with a C4 on the Instrument track, selected on the timeline",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = false;
                let Some(track) = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).map(|t| t.id) else { return };
                let mut m = dstudio_core::MidiClip::empty(96 * dstudio_core::PPQ, 4 * dstudio_core::PPQ);
                m.notes =
                    vec![dstudio_core::midi::Note { id: 1, pitch: 60, start: 0, length: dstudio_core::PPQ, velocity: 100, muted: false }];
                c.execute(dstudio_core::Command::AddMidiClip { track, clip: m });
                let Some(id) =
                    c.project().track(track).and_then(|t| t.midi_clips.iter().find(|m| m.start == 96 * dstudio_core::PPQ)).map(|m| m.id)
                else {
                    return;
                };
                c.select_track(track);
                c.select_clip(Some(id));
                c.pr.focused = false;
                c0.set(Some(id));
            }),
        ),
        Do("keys: ⇧↑ (transpose clip up one semitone)", Box::new(|a| key(a, Key::UpArrow, false, true))),
        Check(
            "keys: the clip's C4 is a C♯4, one undo step \"Transpose Clip\"",
            Box::new(move |c, _| {
                let n = notes(c, c1.get());
                (n.first().is_some_and(|n| n.pitch == 61) && last_label(c) == "Transpose Clip")
                    .then_some(())
                    .ok_or(format!("notes {n:?} last {:?}", last_label(c)))
            }),
        ),
        Do("keys: ⌘⇧↓ (transpose clip down one octave)", Box::new(|a| key(a, Key::DownArrow, true, true))),
        Check(
            "keys: down an octave to C♯3",
            Box::new(move |c, _| {
                let n = notes(c, c2.get());
                n.first().is_some_and(|n| n.pitch == 49).then_some(()).ok_or(format!("notes {n:?}"))
            }),
        ),
        DoC(
            "keys: focus the piano roll, select the note, ⌘↑ then ⇧→",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.pr.focused = true;
                    c.pr_select_all();
                }
                key(a, Key::UpArrow, true, false);
                key(a, Key::RightArrow, false, true);
            }),
        ),
        Check(
            "keys: velocity 101 and the note a bar later; the clip itself was not transposed",
            Box::new(move |c, _| {
                let n = notes(c, c3.get());
                let bar = c.project().ticks_per_bar();
                n.first().is_some_and(|n| n.velocity == 101 && n.start == bar && n.pitch == 49).then_some(()).ok_or(format!("notes {n:?}"))
            }),
        ),
        DoC(
            "keys: back on the timeline, select the first track, press ↓",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.pr.focused = false;
                    c.select_clip(None);
                    let first = c.project().tracks[0].id;
                    c.select_track(first);
                    if let Some(id) = c4.get() {
                        c.execute(dstudio_core::Command::RemoveMidiClip { clip: id });
                    }
                }
                key(a, Key::DownArrow, false, false);
            }),
        ),
        Check(
            "keys: ↓ selected the second track",
            Box::new(|c, _| {
                let want = c.project().tracks.get(1).map(|t| t.id);
                (c.selected_track == want).then_some(()).ok_or(format!("selected {:?} want {want:?}", c.selected_track))
            }),
        ),
        Do("keys: ↑", Box::new(|a| key(a, Key::UpArrow, false, false))),
        Check(
            "keys: ↑ went back to the first track",
            Box::new(|c, _| {
                (c.selected_track == Some(c.project().tracks[0].id)).then_some(()).ok_or(format!("selected {:?}", c.selected_track))
            }),
        ),
        DoC(
            "keys: ⌘⇧D on the first track's header",
            Box::new(move |a, ctl| {
                t0.set(ctl.borrow().project().tracks.len());
                key(a, "d", true, true);
            }),
        ),
        Check(
            "keys: a copy of the track with its clips, one undo step",
            Box::new(move |c, _| {
                (c.project().tracks.len() == t1.get() + 1).then_some(()).ok_or(format!("{} tracks", c.project().tracks.len()))
            }),
        ),
        DoC(
            "keys: undo the copy, group the first track, U",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.undo();
                    let first = c.project().tracks[0].id;
                    c.group_tracks(&[first]);
                    if let Some(g) = c.project().tracks.iter().find(|t| t.is_group()).map(|t| t.id) {
                        c.select_track(g);
                    }
                }
                key(a, "u", false, false);
            }),
        ),
        Check(
            "keys: U folded the group's row to one line, its track still shows",
            Box::new(move |c, _| {
                let rows: Vec<_> = c.project().tracks.iter().take(2).map(|t| (t.is_group(), t.slim, c.hidden_by_fold(t))).collect();
                (rows == [(true, true, false), (false, false, false)]
                    && c.view.own_pitch(0) == crate::timeline::MIN_TRACK_PITCH
                    && c.project().tracks.len() == t2.get() + 1)
                    .then_some(())
                    .ok_or(format!("(group, slim, hidden) {rows:?}, row {}", c.view.own_pitch(0)))
            }),
        ),
        Do(
            "keys: U, then ⌘⇧G",
            Box::new(|a| {
                key(a, "u", false, false);
                key(a, "g", true, true);
            }),
        ),
        Check(
            "keys: open again, and ⌘⇧G ungrouped it",
            Box::new(|c, _| {
                let left: Vec<_> = c.project().tracks.iter().filter(|t| t.slim || t.is_group()).map(|t| t.id).collect();
                left.is_empty().then_some(()).ok_or(format!("still slim or a group: {left:?}"))
            }),
        ),
        DoC(
            "keys: A",
            Box::new(|a, ctl| {
                ctl.borrow_mut().auto.shown = false;
                key(a, "a", false, false);
            }),
        ),
        Check("keys: A showed automation", Box::new(|c, _| c.auto.shown.then_some(()).ok_or("automation hidden".into()))),
        Do("keys: A again", Box::new(|a| key(a, "a", false, false))),
        Check("keys: A hid it", Box::new(|c, _| (!c.auto.shown).then_some(()).ok_or("automation shown".into()))),
    ]
}

/// Timeline shortcuts: ⇧⌘T adds an instrument track, ⌘R reverses the selected clip (MIDI notes
/// mirrored, audio played backwards), ⌘L loops the selected clip or section, ⌘D duplicates the
/// selected section. Real key presses through the keymap.
pub(super) fn shortcut_steps() -> Vec<Step> {
    use Step::*;
    let tracks = Rc::new(Cell::new(0usize));
    let (t0, t1) = (tracks.clone(), tracks.clone());
    let clip: Rc<Cell<Option<dstudio_core::ClipId>>> = Rc::new(Cell::new(None));
    let (c0, c1, c2) = (clip.clone(), clip.clone(), clip.clone());
    let audio: Rc<Cell<Option<(dstudio_core::ClipId, bool)>>> = Rc::new(Cell::new(None));
    let (a0, a1, a2) = (audio.clone(), audio.clone(), audio.clone());
    let sections = Rc::new(Cell::new(0usize));
    let (s0, s1) = (sections.clone(), sections.clone());
    let unfocus = |c: &mut Controller| {
        c.pr.focused = false;
        c.mixer_open = false;
    };
    vec![
        DoC(
            "shortcuts: count the tracks, focus the timeline",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                unfocus(&mut c);
                c.select_clip(None);
                c.selected_section = None;
                t0.set(c.project().tracks.len());
            }),
        ),
        Do("shortcuts: Cmd+Shift+T", Box::new(|a| key(a, "T", true, true))),
        Check(
            "shortcuts: a new Instrument track, selected, one undo step",
            Box::new(move |c, _| {
                let p = c.project();
                let t = p.tracks.iter().rev().find(|t| t.kind == TrackKind::Instrument).ok_or("no instrument track")?;
                let ok = p.tracks.len() == t1.get() + 1
                    && t.name == "Instrument"
                    && c.selected_track == Some(t.id)
                    && c.doc.undo_label() == Some("Add Instrument Track");
                ok.then_some(()).ok_or(format!(
                    "tracks {} -> {} name {} selected {:?} last {:?}",
                    t1.get(),
                    p.tracks.len(),
                    t.name,
                    c.selected_track,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "shortcuts: a one-bar MIDI clip on it at beat 96 with notes at 0 and 1 beat, selected",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.seek_beats(96.0);
                let id = c.insert_midi_clip();
                if let Some(id) = id {
                    let n =
                        |i: u32, start: i64| dstudio_core::Note { id: i, pitch: 60, start, length: PPQ / 2, velocity: 100, muted: false };
                    c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes: vec![n(1, 0), n(2, PPQ)] });
                }
                c.select_clip(id);
                unfocus(&mut c);
                c0.set(id);
            }),
        ),
        Do("shortcuts: Cmd+R", Box::new(|a| key(a, "r", true, false))),
        Check(
            "shortcuts: the notes are mirrored in the bar, one Reverse Clip step",
            Box::new(move |c, _| {
                let m = c1.get().and_then(|id| c.project().midi_clip(id)).ok_or("no clip")?;
                // Notes are kept in start order: the mirrored second note comes first.
                let got: Vec<(u32, i64)> = m.notes.iter().map(|n| (n.id, n.start)).collect();
                let want = vec![(2, 3 * PPQ - PPQ / 2), (1, 4 * PPQ - PPQ / 2)];
                (got == want && c.doc.undo_label() == Some("Reverse Clip"))
                    .then_some(())
                    .ok_or(format!("notes {got:?} want {want:?} last {:?}", c.doc.undo_label()))
            }),
        ),
        Do("shortcuts: Cmd+L", Box::new(|a| key(a, "l", true, false))),
        Check(
            "shortcuts: the loop is the clip's bar, on",
            Box::new(move |c, _| {
                let m = c2.get().and_then(|id| c.project().midi_clip(id)).ok_or("no clip")?;
                let tr = &c.project().transport;
                (tr.loop_enabled && tr.loop_start == m.start && tr.loop_end == m.end()).then_some(()).ok_or(format!(
                    "loop {} {}..{} clip {}..{}",
                    tr.loop_enabled,
                    tr.loop_start,
                    tr.loop_end,
                    m.start,
                    m.end()
                ))
            }),
        ),
        DoC(
            "shortcuts: select an audio clip",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let found = c.project().tracks.iter().flat_map(|t| t.clips.iter()).next().map(|cl| (cl.id, cl.warp.reverse));
                if let Some((id, _)) = found {
                    if let Some(t) = c.clip_track(id) {
                        c.select_track(t);
                    }
                    c.select_clip(Some(id));
                }
                unfocus(&mut c);
                a0.set(found);
            }),
        ),
        Do("shortcuts: Cmd+R on it", Box::new(|a| key(a, "r", true, false))),
        Check(
            "shortcuts: the audio clip plays backwards",
            Box::new(move |c, _| {
                let Some((id, was)) = a1.get() else { return Ok(()) };
                let now = c.project().clip(id).map(|cl| cl.warp.reverse);
                (now == Some(!was) && c.doc.undo_label() == Some("Reverse Clip"))
                    .then_some(())
                    .ok_or(format!("reverse {now:?} (was {was}) last {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "shortcuts: undo the audio reverse",
            Box::new(move |_, ctl| {
                if a2.get().is_some() {
                    ctl.borrow_mut().undo();
                }
            }),
        ),
        DoC(
            "shortcuts: add a section and select it",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.select_clip(None);
                c.insert_section(None);
                unfocus(&mut c);
                s0.set(c.project().sections.len());
            }),
        ),
        Do(
            "shortcuts: Cmd+D, then Cmd+L",
            Box::new(|a| {
                key(a, "d", true, false);
                key(a, "l", true, false);
            }),
        ),
        Check(
            "shortcuts: the section was duplicated and the loop is the copy",
            Box::new(move |c, _| {
                let p = c.project();
                let i = c.selected_section.and_then(|s| p.section_index(s)).ok_or("no section selected")?;
                let (start, end) = (p.section_start(i), p.section_start(i) + p.sections[i].length);
                let tr = &p.transport;
                let ok = p.sections.len() == s1.get() + 1 && tr.loop_enabled && (tr.loop_start, tr.loop_end) == (start, end);
                ok.then_some(()).ok_or(format!(
                    "sections {} -> {} loop {}..{} section {start}..{end}",
                    s1.get(),
                    p.sections.len(),
                    tr.loop_start,
                    tr.loop_end
                ))
            }),
        ),
    ]
}

/// Menu shortcuts with the modifier held across several keys: Ctrl (⌘) down, Z, Z undoes twice,
/// ⇧Z still redoes, and Ctrl let go before the menu's replay does not stay down.
pub(super) fn held_modifier_steps() -> Vec<Step> {
    use Step::*;
    fn down(a: &AppWindow, k: Key) {
        dispatch(a.window(), WindowEvent::KeyPressed { text: k.into() });
    }
    fn up(a: &AppWindow, k: Key) {
        dispatch(a.window(), WindowEvent::KeyReleased { text: k.into() });
    }
    // The key as a native menu takes it: the window sees only the modifiers.
    fn menu_z(a: &AppWindow, shift: bool) {
        a.global::<Studio>().invoke_menu_key("z".into(), true, shift);
    }
    // (undo steps before the two new tracks, horizontal zoom)
    let state = Rc::new(Cell::new((0usize, 0f64)));
    let set = state.clone();
    // The view before the test: (start, zoom), put back at the end.
    let view = Rc::new(Cell::new((0f64, 0f64)));
    let v0 = view.clone();
    let expect = move |name: &'static str, steps: usize, zoomed: bool| {
        let state = state.clone();
        Check(
            name,
            Box::new(move |c, _| {
                let (n, z) = state.get();
                let (steps_now, z_now) = (c.doc.history_labels().len() as i64 - n as i64, c.view.px_per_beat);
                (steps_now == steps as i64 && (z_now != z) == zoomed)
                    .then_some(())
                    .ok_or(format!("{steps_now} of the 2 edits left (want {steps}), zoom {z} -> {z_now}"))
            }),
        )
    };
    vec![
        DoC(
            "held Ctrl: two new tracks",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.pr.focused = false;
                v0.set((c.view.start_beats, c.view.px_per_beat));
                c.view.px_per_beat = 33.0;
                set.set((c.doc.history_labels().len(), c.view.px_per_beat));
                c.add_audio_track();
                c.add_audio_track();
            }),
        ),
        Do(
            "held Ctrl: Ctrl down, Z in the menu",
            Box::new(|a| {
                down(a, Key::Control);
                menu_z(a, false);
            }),
        ),
        Do("held Ctrl: Z again", Box::new(|a| type_text(a, "z"))),
        expect("held Ctrl: Ctrl down, Z, Z undoes twice and does not zoom", 0, false),
        Do(
            "held Ctrl: ⇧Z",
            Box::new(|a| {
                down(a, Key::Shift);
                menu_z(a, true);
                up(a, Key::Shift);
            }),
        ),
        Do("held Ctrl: ⇧ let go, Z", Box::new(|a| type_text(a, "z"))),
        expect("held Ctrl: ⇧Z redoes, then Z undoes again", 0, false),
        Do(
            "held Ctrl: ⇧Z, everything let go before the replay",
            Box::new(|a| {
                down(a, Key::Shift);
                menu_z(a, true);
                up(a, Key::Shift);
                up(a, Key::Control);
            }),
        ),
        expect("held Ctrl: it still redoes", 1, false),
        Do("held Ctrl: plain Z", Box::new(|a| type_text(a, "z"))),
        expect("held Ctrl: plain Z zooms to fit, so no modifier is stuck down", 1, true),
        DoC(
            "held Ctrl: the last edit undone, the view as it was",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                (c.view.start_beats, c.view.px_per_beat) = view.get();
            }),
        ),
    ]
}
