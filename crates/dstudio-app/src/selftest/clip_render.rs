//! Self-test sections: consolidating, bouncing and exporting clips.

use super::harness::*;
use super::run_dir;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::{PPQ, TrackKind};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

/// Whether an asset's stored path lies in `dir`. Assets keep canonical paths, and on Windows
/// the canonical form (`\\?\C:\Users\runneradmin\...`) differs from the temp folder's
/// (`C:\Users\RUNNER~1\...`), so compare against both spellings of the folder.
fn in_dir(asset_path: &str, dir: &std::path::Path) -> bool {
    let canon = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    asset_path.contains(&*dir.to_string_lossy()) || asset_path.contains(&*canon.to_string_lossy())
}

/// Clip menu Consolidate (⌘J), Bounce › Bounce to new track and Export audio (src/clip_render.rs):
/// real clips imported from generated WAVs, the menu clicked, the rendered files read back.
/// Adds its own tracks and clips and removes them (and its scratch folder) at the end.
pub(super) fn clip_render_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{AssetId, ClipId, Command, MidiClip, Note, Track, TrackId};
    fn dir() -> std::path::PathBuf {
        run_dir().join("clip-render")
    }
    fn right_click(a: &AppWindow, x: f32, y: f32) {
        let w = a.window();
        let p = LogicalPosition::new(x, y);
        dispatch(w, WindowEvent::PointerMoved { position: p });
        dispatch(w, WindowEvent::PointerPressed { position: p, button: PointerEventButton::Right });
        dispatch(w, WindowEvent::PointerReleased { position: p, button: PointerEventButton::Right });
    }
    fn entry(items: &slint::ModelRc<crate::MenuItem>, label: &str) -> Option<crate::MenuItem> {
        (0..items.row_count()).filter_map(|i| items.row_data(i)).find(|m| m.label == label)
    }
    fn click_entry(a: &AppWindow, label: &str) {
        let s = a.global::<Studio>();
        if let Some(m) = entry(&s.get_menu_items(), label) {
            click(a, s.get_menu_x() + 40.0, s.get_menu_y() + m.y + crate::clip_editor::clipedit::MENU_ROW / 2.0);
        }
    }
    fn click_sub(a: &AppWindow, label: &str) {
        let s = a.global::<Studio>();
        if let Some(m) = entry(&s.get_sub_items(), label) {
            click(
                a,
                s.get_menu_x() + 209.0 - 4.0 + 40.0,
                s.get_menu_y() + s.get_sub_y() + m.y + crate::clip_editor::clipedit::MENU_ROW / 2.0,
            );
        }
    }
    fn clip_xy(c: &Controller, id: ClipId) -> (f32, f32) {
        let i = c.clip_ids.iter().position(|&k| k == id).unwrap_or(0);
        let (x, y, w, h) = c.clip_vis[i].rect(&c.view);
        (lane_x() + x + w / 2.0, lane_y0() + y + h * 0.7)
    }
    /// The clip's point after scrolling the lanes until it is above their bottom edge.
    fn clip_in_view(a: &AppWindow, ctl: &Ctl, id: ClipId) -> (f32, f32) {
        let (x, y) = clip_xy(&ctl.borrow(), id);
        let over = y + 45.0 - (lane_y0() + ctl.borrow().lanes_size.1);
        if over <= 0.0 {
            return (x, y);
        }
        let mut c = ctl.borrow_mut();
        c.view.scroll_y += f64::from(over);
        c.update_ui(a);
        clip_xy(&c, id)
    }
    fn sine(secs: f32, hz: f32, amp: f32) -> Vec<f32> {
        (0..(48_000.0 * secs) as usize).map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin()).collect()
    }
    fn peak(s: &[f32], from: usize, to: usize) -> f32 {
        s[from * 2..(to * 2).min(s.len())].iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }
    fn files(sub: &str) -> Vec<std::path::PathBuf> {
        let mut v: Vec<_> =
            std::fs::read_dir(dir().join("renders").join(sub)).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        v.sort();
        v
    }
    #[derive(Default)]
    struct St {
        audio_track: u64,
        first: u64,
        second: u64,
        midi_track: u64,
        midi_clip: u64,
        tracks_before: usize,
        assets_before: usize,
        undo_before_export: Option<String>,
        joined_before: usize,
        assets_now: usize,
        undo_now: Option<String>,
        sampler_tracks: usize,
        sampler_clip: u64,
    }
    let st = Rc::new(RefCell::new(St::default()));
    let k: Vec<Rc<RefCell<St>>> = (0..40).map(|_| st.clone()).collect();
    let mut k = k.into_iter();
    let mut next = move || k.next().unwrap();
    let (s1, s2, s3, s4, s5, s6, s7, s8, s9, s10) = (next(), next(), next(), next(), next(), next(), next(), next(), next(), next());
    let (s11, s12, s13, s14, s15, s16, s17, s18) = (next(), next(), next(), next(), next(), next(), next(), next());
    let (s19, s20, s21, s22, s23, s24, s25, s26) = (next(), next(), next(), next(), next(), next(), next(), next());
    let (s27, s28, s29, s30, s31, s32, s33) = (next(), next(), next(), next(), next(), next(), next());
    vec![
        DoC(
            "clip render: scratch folder, two 2 s sine WAVs; import the first at beat 4 on a new track",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let d = dir();
                let _ = std::fs::remove_dir_all(&d);
                std::fs::create_dir_all(&d).unwrap();
                c.clip_render.dir_override = Some(d.join("renders"));
                {
                    let mut s = s1.borrow_mut();
                    s.tracks_before = c.project().tracks.len();
                    s.assets_before = c.project().assets.len();
                }
                crate::wavgen::write_wav_pcm(&d.join("a.wav"), 48_000, 1, 24, &sine(2.0, 440.0, 0.3)).unwrap();
                crate::wavgen::write_wav_pcm(&d.join("b.wav"), 48_000, 1, 24, &sine(2.0, 440.0, 0.3)).unwrap();
                c.import_files(vec![d.join("a.wav")], crate::controller::ImportTarget::NewTrack, Some(4 * PPQ));
            }),
        ),
        DoC(
            "clip render: import the second at beat 6 on the same track (overlaps the first by 1 s)",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.selected_track.unwrap();
                s2.borrow_mut().audio_track = t.0;
                c.import_files(vec![dir().join("b.wav")], crate::controller::ImportTarget::Track(t), Some(6 * PPQ));
            }),
        ),
        DoC(
            "clip render: add an instrument track with a 2 s MIDI clip of two notes at beat 4",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let mut s = s3.borrow_mut();
                let id = c.project().next_id;
                let mut clip = MidiClip::empty(4 * PPQ, 4 * PPQ);
                clip.id = ClipId(id + 1);
                clip.name = "bounce me".into();
                clip.notes = vec![
                    Note { id: 1, pitch: 60, start: 0, length: 2 * PPQ, velocity: 110, muted: false },
                    Note { id: 2, pitch: 67, start: 2 * PPQ, length: PPQ, velocity: 110, muted: false },
                ];
                let track = Track::new(TrackId(id), TrackKind::Instrument, "Render synth", dstudio_core::ColorIndex::FIRST);
                let fader = dstudio_core::automation::AutomationLane {
                    target: dstudio_core::automation::AutomationTarget::Volume,
                    enabled: true,
                    points: vec![dstudio_core::automation::AutoPoint { time: 4 * PPQ, value: -6.0, curve: 0.0 }],
                };
                c.execute(Command::Batch {
                    label: "clip render test".into(),
                    commands: vec![
                        Command::AddTrack { index: None, track },
                        Command::AddMidiClip { track: TrackId(id), clip },
                        Command::SetAutomationLane { track: Some(TrackId(id)), target: fader.target.clone(), lane: Some(fader) },
                    ],
                });
                s.midi_track = id;
                s.midi_clip = id + 1;
                let ids: Vec<u64> =
                    c.project().track(TrackId(s.audio_track)).map(|t| t.clips.iter().map(|k| k.id.0).collect()).unwrap_or_default();
                s.first = ids.first().copied().unwrap_or(0);
                s.second = ids.get(1).copied().unwrap_or(0);
                c.select_track(TrackId(s.audio_track));
                c.select_clip(None);
            }),
        ),
        Check(
            "clip render: two overlapping audio clips and one MIDI clip imported",
            Box::new(move |c, _| {
                let s = s4.borrow();
                let t = c.project().track(TrackId(s.audio_track)).ok_or("no audio track")?;
                (t.clips.len() == 2 && s.first != 0 && s.second != 0 && c.project().midi_clip(ClipId(s.midi_clip)).is_some())
                    .then_some(())
                    .ok_or(format!("{} clips", t.clips.len()))
            }),
        ),
        DoC(
            "clip render: right-click the first audio clip",
            Box::new(move |a, ctl| {
                let (x, y) = clip_in_view(a, ctl, ClipId(s5.borrow().first));
                right_click(a, x, y);
            }),
        ),
        Check(
            "clip render: Consolidate, Bounce, Export and Ask are enabled; Bounce has a submenu",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let items = s.get_menu_items();
                let on = |l: &str| entry(&items, l).is_some_and(|m| m.enabled);
                let ok = on("Consolidate")
                    && on("Bounce")
                    && on(crate::clip_editor::clipedit::EXPORT_TO_FILES)
                    && on("Ask")
                    && entry(&items, "Bounce").is_some_and(|m| m.submenu);
                ok.then_some(()).ok_or("menu entries".into())
            }),
        ),
        Do("clip render: choose Consolidate", Box::new(|a| click_entry(a, "Consolidate"))),
        Check(
            "clip render: Consolidate joined both clips into one 3 s clip at beat 4, named '<first> merged', one undo step",
            Box::new(move |c, _| {
                let s = s6.borrow();
                let t = c.project().track(TrackId(s.audio_track)).ok_or("no track")?;
                let k = t.clips.first().ok_or("no clip")?;
                let ok = t.clips.len() == 1
                    && k.start == 4 * PPQ
                    && k.source_length.abs_diff(144_000) <= 1
                    && k.name.ends_with(" merged")
                    && !k.warp.enabled
                    && c.doc.undo_label() == Some("Consolidate Clips")
                    && c.selected_clip == Some(k.id);
                ok.then_some(()).ok_or(format!(
                    "{} clips; {:?}; undo {:?}",
                    t.clips.len(),
                    t.clips.first().map(|k| (k.start, k.source_length, k.name.clone())),
                    c.doc.undo_label()
                ))
            }),
        ),
        Check(
            "clip render: the rendered file is in the render folder; the overlap is the sum of both clips (unity level), the rest one clip",
            Box::new(|c, _| {
                let f = files("joined");
                let path = f.first().ok_or("no file in joined/")?;
                let (rate, ch, s) = crate::wavgen::read_wav(path)?;
                let (a, b, tail) = (peak(&s, 0, 40_000), peak(&s, 52_000, 92_000), peak(&s, 104_000, 143_000));
                eprintln!("clip-render: consolidate render {:.1} ms (3 s of audio)", c.clip_render.last_ms);
                let ok = rate == 48_000
                    && ch == 2
                    && s.len() / 2 == 144_000
                    && (a - 0.3).abs() < 0.02
                    && (b - 0.6).abs() < 0.03
                    && (tail - 0.3).abs() < 0.02;
                ok.then_some(()).ok_or(format!("rate {rate} ch {ch} frames {} peaks {a} {b} {tail}", s.len() / 2))
            }),
        ),
        Do("clip render: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "clip render: one undo restored both clips and removed the merged asset",
            Box::new(move |c, _| {
                let s = s7.borrow();
                let t = c.project().track(TrackId(s.audio_track)).ok_or("no track")?;
                let ids: Vec<u64> = t.clips.iter().map(|k| k.id.0).collect();
                (ids == vec![s.first, s.second] && c.project().assets.len() == s.assets_before + 2)
                    .then_some(())
                    .ok_or(format!("{ids:?} assets {}", c.project().assets.len()))
            }),
        ),
        DoC(
            "clip render: select the first clip and press Cmd+J",
            Box::new(move |a, ctl| {
                ctl.borrow_mut().select_clip(Some(ClipId(s8.borrow().first)));
                key(a, "j", true, false);
            }),
        ),
        Check(
            "clip render: Cmd+J consolidated them again",
            Box::new(move |c, _| {
                let t = c.project().track(TrackId(s9.borrow().audio_track)).ok_or("no track")?;
                (t.clips.len() == 1 && c.doc.undo_label() == Some("Consolidate Clips"))
                    .then_some(())
                    .ok_or(format!("{} clips", t.clips.len()))
            }),
        ),
        Do("clip render: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "clip render: select the instrument track (the lanes scroll to it)",
            Box::new(move |_, ctl| {
                ctl.borrow_mut().select_track(TrackId(s17.borrow().midi_track));
            }),
        ),
        DoC(
            "clip render: right-click the MIDI clip",
            Box::new(move |a, ctl| {
                let id = ClipId(s10.borrow().midi_clip);
                let (x, y) = clip_in_view(a, ctl, id);
                right_click(a, x, y);
            }),
        ),
        Do("clip render: open Bounce", Box::new(|a| click_entry(a, "Bounce"))),
        Check(
            "clip render: the Bounce submenu lists Bounce to new track (enabled, ⌘ B) and Bounce track in place (enabled)",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let sub = s.get_sub_items();
                let _ = c;
                let ok = s.get_sub_open()
                    && sub.row_count() == 2
                    && entry(&sub, "Bounce to new track").is_some_and(|m| m.enabled && m.shortcut == "⌘ B")
                    && entry(&sub, "Bounce track in place").is_some_and(|m| m.enabled);
                ok.then_some(()).ok_or(format!("open {} rows {}", s.get_sub_open(), sub.row_count()))
            }),
        ),
        Do("clip render: choose Bounce to new track", Box::new(|a| click_sub(a, "Bounce to new track"))),
        Check(
            "clip render: a new audio track 'Render synth (Bounce)' below holds a clip at beat 4 (2-4 s); the MIDI clip is disabled; one undo step",
            Box::new(move |c, _| {
                let s = s11.borrow();
                let p = c.project();
                let i = p.track_index(TrackId(s.midi_track)).ok_or("no instrument track")?;
                let t = p.tracks.get(i + 1).ok_or("no track below")?;
                let k = t.clips.first().ok_or("no clip")?;
                let ok = t.kind == TrackKind::Audio
                    && t.name == "Render synth (Bounce)"
                    && k.start == 4 * PPQ
                    && (96_000..=192_001).contains(&k.source_length)
                    && t.automation.iter().any(|l| l.target == dstudio_core::automation::AutomationTarget::Volume)
                    && p.midi_clip(ClipId(s.midi_clip)).is_some_and(|m| m.disabled)
                    && c.doc.undo_label() == Some("Bounce to New Track")
                    && c.selected_track == Some(t.id);
                ok.then_some(()).ok_or(format!(
                    "{} {:?} {:?}",
                    t.name,
                    t.clips.first().map(|k| (k.start, k.source_length)),
                    c.doc.undo_label()
                ))
            }),
        ),
        Check(
            "clip render: the bounced file has sound (the synth was rendered)",
            Box::new(|c, _| {
                let f = files("bounce");
                let path = f.first().ok_or("no file in bounce/")?;
                let (rate, ch, s) = crate::wavgen::read_wav(path)?;
                let p = peak(&s, 0, s.len() / 2);
                eprintln!("clip-render: bounce render {:.1} ms (2 s clip + tail)", c.clip_render.last_ms);
                (rate == 48_000 && ch == 2 && p > 0.02 && s.len() / 2 >= 96_000)
                    .then_some(())
                    .ok_or(format!("rate {rate} ch {ch} frames {} peak {p}", s.len() / 2))
            }),
        ),
        Do("clip render: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "clip render: undo removed the bounce track and enabled the MIDI clip again",
            Box::new(move |c, _| {
                let s = s12.borrow();
                let p = c.project();
                (p.tracks.len() == s.tracks_before + 2 && p.midi_clip(ClipId(s.midi_clip)).is_some_and(|m| !m.disabled))
                    .then_some(())
                    .ok_or(format!("{} tracks", p.tracks.len()))
            }),
        ),
        DoC(
            "clip render: select the instrument track again",
            Box::new(move |_, ctl| {
                ctl.borrow_mut().select_track(TrackId(s18.borrow().midi_track));
            }),
        ),
        DoC(
            "clip render: right-click the MIDI clip, with Export pointed at a temp file",
            Box::new(move |a, ctl| {
                let id = ClipId(s13.borrow().midi_clip);
                s13.borrow_mut().undo_before_export = ctl.borrow().doc.undo_label().map(str::to_string);
                ctl.borrow_mut().clip_render.export_path = Some(dir().join("export").join("clip.wav"));
                std::fs::create_dir_all(dir().join("export")).unwrap();
                let (x, y) = clip_in_view(a, ctl, id);
                right_click(a, x, y);
            }),
        ),
        Do("clip render: choose Export audio to Finder", Box::new(|a| click_entry(a, crate::clip_editor::clipedit::EXPORT_TO_FILES))),
        Check(
            "clip render: the exported WAV is stereo 48 kHz with sound, 2-4 s long, and the project is untouched",
            Box::new(move |c, _| {
                let (rate, ch, s) = crate::wavgen::read_wav(&dir().join("export").join("clip.wav"))?;
                let p = peak(&s, 0, s.len() / 2);
                eprintln!("clip-render: export render {:.1} ms", c.clip_render.last_ms);
                let same = c.doc.undo_label().map(str::to_string) == s14.borrow().undo_before_export;
                // A stem goes through the master fader: the --self-test-audio run keeps it at -40 dB.
                let floor = 0.02 * c.project().master.gain.min(1.0);
                (rate == 48_000 && ch == 2 && p > floor && (96_000..=192_000).contains(&(s.len() / 2)) && same && !c.clip_render.busy())
                    .then_some(())
                    .ok_or(format!("rate {rate} ch {ch} frames {} peak {p} (floor {floor}) same {same}", s.len() / 2))
            }),
        ),
        DoC(
            "export midi: right-click the MIDI clip, with Export MIDI pointed at a temp file",
            Box::new(move |a, ctl| {
                let id = ClipId(s27.borrow().midi_clip);
                ctl.borrow_mut().midi_export_path = Some(dir().join("export").join("clip.mid"));
                let (x, y) = clip_in_view(a, ctl, id);
                right_click(a, x, y);
            }),
        ),
        Check(
            "export midi: the menu lists Export MIDI between Show in Finder and Export audio",
            Box::new(|c, _| {
                let labels: Vec<&str> = c.menu.items.iter().map(|(a, _)| a.label()).collect();
                let at = |l: &str| labels.iter().position(|x| *x == l);
                let ok = c.menu.open
                    && matches!((at(crate::clip_editor::clipedit::SHOW_IN_FILES), at("Export MIDI"), at(crate::clip_editor::clipedit::EXPORT_TO_FILES)), (Some(a), Some(b), Some(e)) if a + 1 == b && b + 1 == e)
                    && c.menu.items.iter().any(|&(a, en)| a == crate::controller::MenuAction::ExportMidi && en);
                ok.then_some(()).ok_or(format!("{labels:?}"))
            }),
        ),
        Do("export midi: choose Export MIDI", Box::new(|a| click_entry(a, "Export MIDI"))),
        Check(
            "export midi: the file is a format 0 Standard MIDI File with the clip's notes",
            Box::new(move |c, _| {
                let f = std::fs::read(dir().join("export").join("clip.mid")).map_err(|e| e.to_string())?;
                let notes = c.project().midi_clip(ClipId(s28.borrow().midi_clip)).map_or(0, |m| m.playing_notes().len());
                let ons = f.windows(1).filter(|w| w[0] == 0x90).count();
                (f.starts_with(b"MThd") && f[8..10] == [0, 0] && &f[14..18] == b"MTrk" && ons >= notes && !c.menu.open)
                    .then_some(())
                    .ok_or(format!("{} bytes, {ons} note-ons for {notes} notes", f.len()))
            }),
        ),
        DoC(
            "send to sampler: right-click the first audio clip",
            Box::new(move |a, ctl| {
                let mut s = s29.borrow_mut();
                s.sampler_tracks = ctl.borrow().project().tracks.len();
                let id = ClipId(s.first);
                drop(s);
                let (x, y) = clip_in_view(a, ctl, id);
                right_click(a, x, y);
            }),
        ),
        Check(
            "send to sampler: Resample, Remove silence and Send to Sampler follow Rename on an audio clip; no Export MIDI",
            Box::new(move |c, _| {
                s33.borrow_mut().sampler_clip = c.menu.clip.map_or(0, |k| k.0);
                let labels: Vec<&str> = c.menu.items.iter().map(|(a, _)| a.label()).collect();
                let at = |l: &str| labels.iter().position(|x| *x == l);
                let first = at("Rename…").unwrap_or(labels.len());
                let ok = c.menu.open
                    && labels[first..].starts_with(&["Rename…", "Resample", "Remove silence", "Send to Sampler"])
                    && at("Export MIDI").is_none();
                ok.then_some(()).ok_or(format!("{labels:?}"))
            }),
        ),
        Do("send to sampler: choose Send to Sampler", Box::new(|a| click_entry(a, "Send to Sampler"))),
        Check(
            "send to sampler: a new instrument track below, selected, whose Sampler holds the clip's file",
            Box::new(move |c, _| {
                let s = s30.borrow();
                let p = c.project();
                // The clip under the pointer (the menu's clip).
                let (ti, ci) = p.find_clip(ClipId(s.sampler_clip)).ok_or("clip gone")?;
                let clip = &p.tracks[ti].clips[ci];
                let t = p.tracks.get(ti + 1).ok_or("no track below")?;
                let d = t.instrument_plugin.as_ref().ok_or("no instrument")?;
                let ok = p.tracks.len() == s.sampler_tracks + 1
                    && t.kind == TrackKind::Instrument
                    && d.plugin.id == "sampler-steam"
                    && d.samples.first().is_some_and(|x| x.asset == clip.asset)
                    && c.selected_track == Some(t.id)
                    && c.doc.undo_label() == Some("Send to Sampler");
                ok.then_some(()).ok_or(format!(
                    "{} tracks (was {}), plugin {}, sample {:?} clip asset {:?}, selected {:?} new {:?}, undo {:?}",
                    p.tracks.len(),
                    s.sampler_tracks,
                    d.plugin.id,
                    d.samples.first().map(|x| x.asset),
                    clip.asset,
                    c.selected_track,
                    t.id,
                    c.doc.undo_label()
                ))
            }),
        ),
        Do("send to sampler: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "send to sampler: undo removes the track in one step",
            Box::new(move |c, _| {
                let n = c.project().tracks.len();
                let sampler =
                    c.project().tracks.iter().any(|t| t.instrument_plugin.as_ref().is_some_and(|d| d.plugin.id == "sampler-steam"));
                (n == s31.borrow().sampler_tracks && !sampler && s32.borrow().first != 0).then_some(()).ok_or(format!("{n} tracks"))
            }),
        ),
        DoC(
            "clip render: select the audio track; Consolidate its first clip and Cancel at once",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let mut s = s19.borrow_mut();
                c.select_track(TrackId(s.audio_track));
                s.joined_before = files("joined").len();
                s.assets_now = c.project().assets.len();
                s.undo_now = c.doc.undo_label().map(str::to_string);
                c.consolidate_clip(ClipId(s.first));
                c.cancel_clip_render();
            }),
        ),
        Check(
            "clip render: Cancel left nothing behind: both clips, no file, no asset, no undo step",
            Box::new(move |c, _| {
                let s = s20.borrow();
                let ids: Vec<u64> =
                    c.project().track(TrackId(s.audio_track)).map(|t| t.clips.iter().map(|k| k.id.0).collect()).unwrap_or_default();
                let ok = ids == vec![s.first, s.second]
                    && files("joined").len() == s.joined_before
                    && c.project().assets.len() == s.assets_now
                    && c.doc.undo_label().map(str::to_string) == s.undo_now
                    && !c.clip_render.busy()
                    && c.status_message() == Some("Render cancelled");
                ok.then_some(()).ok_or(format!(
                    "{ids:?}; {} files (was {}); {} assets (was {}); undo {:?}; busy {}; {:?}",
                    files("joined").len(),
                    s.joined_before,
                    c.project().assets.len(),
                    s.assets_now,
                    c.doc.undo_label(),
                    c.clip_render.busy(),
                    c.status_message()
                ))
            }),
        ),
        DoC(
            "clip render: Consolidate, then change the second clip while it renders",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let s = s21.borrow();
                c.consolidate_clip(ClipId(s.first));
                let busy = c.clip_render.busy();
                c.execute(Command::SetClipGain { clip: ClipId(s.second), gain: 0.5 });
                eprintln!("clip-render: render in flight while the edit ran: {busy}");
            }),
        ),
        Check(
            "clip render: the render was discarded (a source clip changed): two clips, no file, the gain edit on top of the undo stack",
            Box::new(move |c, _| {
                let s = s22.borrow();
                let ids: Vec<u64> =
                    c.project().track(TrackId(s.audio_track)).map(|t| t.clips.iter().map(|k| k.id.0).collect()).unwrap_or_default();
                let ok = ids == vec![s.first, s.second]
                    && files("joined").len() == s.joined_before
                    && c.project().assets.len() == s.assets_now
                    && c.doc.undo_label() != Some("Consolidate Clips")
                    && !c.clip_render.busy()
                    && c.status_message().is_some_and(|m| m.contains("changed while it rendered"));
                ok.then_some(()).ok_or(format!(
                    "{ids:?}; {} files; {} assets; undo {:?}; {:?}",
                    files("joined").len(),
                    c.project().assets.len(),
                    c.doc.undo_label(),
                    c.status_message()
                ))
            }),
        ),
        Do("clip render: Cmd+Z (the gain edit)", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "clip render: Consolidate, then change another track while it renders",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let s = s23.borrow();
                c.consolidate_clip(ClipId(s.first));
                c.execute(Command::SetTrackGain { track: TrackId(s.midi_track), gain: 0.9 });
            }),
        ),
        Check(
            "clip render: that render still landed as one step on top of the other edit, the interface was free meanwhile",
            Box::new(move |c, _| {
                let s = s24.borrow();
                let t = c.project().track(TrackId(s.audio_track)).ok_or("no track")?;
                let ok = t.clips.len() == 1
                    && c.doc.undo_label() == Some("Consolidate Clips")
                    && files("joined").len() == s.joined_before + 1
                    && (c.project().track(TrackId(s.midi_track)).map(|m| m.gain) == Some(0.9));
                ok.then_some(()).ok_or(format!("{} clips; undo {:?}; {} files", t.clips.len(), c.doc.undo_label(), files("joined").len()))
            }),
        ),
        Do("clip render: Cmd+Z (the consolidation)", Box::new(|a| key(a, "z", true, false))),
        Do("clip render: Cmd+Z (the gain)", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "clip render: delete the second WAV, then Consolidate",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let mut s = s25.borrow_mut();
                s.joined_before = files("joined").len();
                s.assets_now = c.project().assets.len();
                s.undo_now = c.doc.undo_label().map(str::to_string);
                std::fs::remove_file(dir().join("b.wav")).unwrap();
                c.consolidate_clip(ClipId(s.first));
            }),
        ),
        Check(
            "clip render: the render failed with a message; both clips, no file, no asset, no undo step",
            Box::new(move |c, _| {
                let s = s26.borrow();
                let ids: Vec<u64> =
                    c.project().track(TrackId(s.audio_track)).map(|t| t.clips.iter().map(|k| k.id.0).collect()).unwrap_or_default();
                let ok = ids == vec![s.first, s.second]
                    && files("joined").len() == s.joined_before
                    && c.project().assets.len() == s.assets_now
                    && c.doc.undo_label().map(str::to_string) == s.undo_now
                    && !c.clip_render.busy()
                    && c.status_message().is_some_and(|m| m.starts_with("Render failed") && m.contains("b.wav"));
                ok.then_some(()).ok_or(format!(
                    "{ids:?}; {} files (was {}); undo {:?}; {:?}",
                    files("joined").len(),
                    s.joined_before,
                    c.doc.undo_label(),
                    c.status_message()
                ))
            }),
        ),
        DoC(
            "clip render: remove the test tracks and assets and the scratch folder",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let s = s15.borrow();
                let mut commands: Vec<Command> =
                    [s.audio_track, s.midi_track].iter().map(|&t| Command::RemoveTrack { track: TrackId(t) }).collect();
                commands.extend(
                    c.project()
                        .assets
                        .iter()
                        .filter(|a| in_dir(&a.absolute_path, &dir()))
                        .map(|a| Command::RemoveAsset { asset: AssetId(a.id.0) }),
                );
                c.execute(Command::Batch { label: "clip render cleanup".into(), commands });
                c.select_clip(None);
                c.clip_render.dir_override = Some(run_dir().join("renders"));
                let _ = std::fs::remove_dir_all(dir());
            }),
        ),
        Check(
            "clip render: project back to its earlier tracks and assets",
            Box::new(move |c, _| {
                let s = s16.borrow();
                let p = c.project();
                (p.tracks.len() == s.tracks_before && p.assets.len() == s.assets_before).then_some(()).ok_or(format!(
                    "{} tracks {} assets",
                    p.tracks.len(),
                    p.assets.len()
                ))
            }),
        ),
    ]
}

/// Bounce Track in Place (roadmap G4): an instrument track with a MIDI clip at beat 4 becomes an
/// audio track holding the render from beat 4, its name and fader kept and its instrument off,
/// in one undo step; ⌘Z brings the instrument track and its MIDI clip back.
pub(super) fn bounce_in_place_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{AssetId, ClipId, Command, MidiClip, Note, Track, TrackId, TrackKind};
    const B: i64 = dstudio_core::PPQ;
    fn dir() -> std::path::PathBuf {
        run_dir().join("bounce-in-place")
    }
    let id = Rc::new(Cell::new(0u64));
    let (i1, i2, i3, i4) = (id.clone(), id.clone(), id.clone(), id.clone());
    vec![
        DoC(
            "bounce in place: an instrument track at fader 0.8 with a MIDI clip of two notes at beat 4",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.clip_render.dir_override = Some(dir());
                let n = c.project().next_id;
                let mut clip = MidiClip::empty(4 * B, 4 * B);
                clip.id = ClipId(n + 1);
                clip.notes = vec![
                    Note { id: 1, pitch: 60, start: 0, length: 2 * B, velocity: 110, muted: false },
                    Note { id: 2, pitch: 67, start: 2 * B, length: B, velocity: 110, muted: false },
                ];
                let mut track = Track::new(TrackId(n), TrackKind::Instrument, "In place", dstudio_core::ColorIndex::FIRST);
                track.gain = 0.8;
                c.execute(Command::Batch {
                    label: "bounce in place test".into(),
                    commands: vec![Command::AddTrack { index: None, track }, Command::AddMidiClip { track: TrackId(n), clip }],
                });
                i1.set(n);
                c.bounce_track_in_place(TrackId(n));
            }),
        ),
        Check(
            "bounce in place: an audio track with one clip from beat 4, same name and fader, instrument off, one undo step",
            Box::new(move |c, _| {
                eprintln!("bounce-in-place: render {:.1} ms (1 bar and its tail)", c.clip_render.last_ms);
                let t = c.project().track(TrackId(i2.get())).ok_or("no track")?;
                let k = t.clips.first().ok_or(format!("no clip; status {:?}", c.status_message()))?;
                let ok = t.kind == TrackKind::Audio
                    && t.clips.len() == 1
                    && t.midi_clips.is_empty()
                    && k.start == 4 * B
                    && t.name == "In place"
                    && t.gain == 0.8
                    && t.instrument_plugin.as_ref().is_none_or(|d| !d.enabled)
                    && c.doc.undo_label() == Some("Bounce Track in Place");
                ok.then_some(()).ok_or(format!("{:?} {} clips; undo {:?}", t.kind, t.clips.len(), c.doc.undo_label()))
            }),
        ),
        Do("bounce in place: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "bounce in place: the instrument track and its MIDI clip are back",
            Box::new(move |c, _| {
                let t = c.project().track(TrackId(i3.get())).ok_or("no track")?;
                (t.kind == TrackKind::Instrument
                    && t.clips.is_empty()
                    && t.midi_clips.len() == 1
                    && t.instrument_plugin.as_ref().is_none_or(|d| d.enabled))
                .then_some(())
                .ok_or(format!("{:?} {} audio {} MIDI clips", t.kind, t.clips.len(), t.midi_clips.len()))
            }),
        ),
        DoC(
            "bounce in place: remove the test track, its render and the scratch folder",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let mut commands = vec![Command::RemoveTrack { track: TrackId(i4.get()) }];
                commands.extend(
                    c.project()
                        .assets
                        .iter()
                        .filter(|a| in_dir(&a.absolute_path, &dir()))
                        .map(|a| Command::RemoveAsset { asset: AssetId(a.id.0) }),
                );
                c.execute(Command::Batch { label: "bounce in place cleanup".into(), commands });
                c.clip_render.dir_override = Some(run_dir().join("renders"));
                let _ = std::fs::remove_dir_all(dir());
            }),
        ),
    ]
}

/// Clip menu Bounce through a third-party plugin (src/clip_render.rs, CHR-38): the CLAP test gain
/// on a track is edited after the project's state was saved, the clip is bounced, and the file has
/// the live instance's gain (the plugin was prepared on this thread from its current state and
/// rendered on the worker). Measures the longest gap between two turns of the event loop during
/// the render. A plugin that cannot be loaded fails the render before any file is written, and a
/// render cancelled while it prepares leaves nothing. Adds its own track and removes it at the end.
pub(super) fn clip_render_plugin_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::{AssetId, ClipId, Command, Device, PluginFormat, PluginKind, PluginRef, TrackId};
    use std::time::{Duration, Instant};
    fn dir() -> std::path::PathBuf {
        run_dir().join("clip-render-plugin")
    }
    fn files() -> Vec<std::path::PathBuf> {
        let mut v: Vec<_> =
            std::fs::read_dir(dir().join("renders").join("bounce")).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        v.sort();
        v
    }
    fn plugin(path: &str, name: &str) -> PluginRef {
        PluginRef {
            format: PluginFormat::Clap,
            id: "studio.dstudio.test.gain".into(),
            path: Some(path.into()),
            name: name.into(),
            vendor: "DStudio".into(),
            version: "1.0.0".into(),
            kind: PluginKind::Effect,
        }
    }
    #[derive(Default)]
    struct St {
        track: u64,
        clip: u64,
        tracks_before: usize,
        assets_before: usize,
        tracks_now: usize,
        assets_now: usize,
        undo_now: Option<String>,
        files_now: usize,
        gaps: Rc<RefCell<(Option<Instant>, f64)>>,
        timer: Option<slint::Timer>,
    }
    let st = Rc::new(RefCell::new(St::default()));
    let k: Vec<Rc<RefCell<St>>> = (0..12).map(|_| st.clone()).collect();
    let mut k = k.into_iter();
    let mut next = move || k.next().unwrap();
    let (s1, s2, s3, s4, s5, s6, s7, s8) = (next(), next(), next(), next(), next(), next(), next(), next());
    let (s9, s10, s11) = (next(), next(), next());
    vec![
        DoC(
            "clip render plugin: scratch folder, a 2 s sine imported at beat 4 on a new track",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let d = dir();
                let _ = std::fs::remove_dir_all(&d);
                std::fs::create_dir_all(&d).unwrap();
                c.clip_render.dir_override = Some(d.join("renders"));
                {
                    let mut s = s1.borrow_mut();
                    s.tracks_before = c.project().tracks.len();
                    s.assets_before = c.project().assets.len();
                }
                let sine: Vec<f32> = (0..96_000).map(|i| 0.4 * (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin()).collect();
                crate::wavgen::write_wav_pcm(&d.join("p.wav"), 48_000, 1, 24, &sine).unwrap();
                c.import_files(vec![d.join("p.wav")], crate::controller::ImportTarget::NewTrack, Some(4 * PPQ));
            }),
        ),
        DoC(
            "clip render plugin: add the CLAP test gain (saved state 0.25), then set it to 0.5 in the live instance",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let mut s = s2.borrow_mut();
                let t = c.selected_track.unwrap();
                s.track = t.0;
                s.clip = c.project().track(t).and_then(|t| t.clips.first()).map_or(0, |k| k.id.0);
                let mut gain = Device::new(plugin(
                    &dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap").to_string_lossy(),
                    "DStudio Test Gain",
                ));
                c.trust_test_plugin(gain.plugin.clone());
                gain.state = Some(dstudio_core::device::b64::encode(&0.25f32.to_le_bytes()));
                c.execute(Command::AddDevice { track: t, index: None, device: gain });
                let id = c.project().track(t).and_then(|t| t.devices.first()).map_or(0, |d| d.id.0);
                // The edit reaches the plugin's state when the engine processes a block: one offline
                // block on the live engine (no device runs in the self-test), transport put back.
                let was = c.engine.transport();
                let ok = c.engine.plugin_set_param(id, 0, 0.5).is_ok()
                    && c.engine.seek(0).is_ok()
                    && c.engine.play().is_ok()
                    && c.engine.render_offline(&mut [0.0; 1024]).is_ok();
                let _ = c.engine.pause();
                let _ = c.engine.seek(was.position);
                eprintln!("clip-render plugin: live gain edited: {ok}");
            }),
        ),
        Check(
            "clip render plugin: the track holds the clip and the plugin, no load error",
            Box::new(move |c, _| {
                let s = s3.borrow();
                let t = c.project().track(TrackId(s.track)).ok_or("no track")?;
                (s.clip != 0 && t.devices.len() == 1 && c.engine.plugin_load_errors().is_empty()).then_some(()).ok_or(format!(
                    "{} devices; {:?}",
                    t.devices.len(),
                    c.engine.plugin_load_errors()
                ))
            }),
        ),
        DoC(
            "clip render plugin: Bounce to new track, with a 4 ms timer measuring the event loop meanwhile",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let mut s = s4.borrow_mut();
                *s.gaps.borrow_mut() = (Some(Instant::now()), 0.0);
                let gaps = s.gaps.clone();
                let timer = slint::Timer::default();
                timer.start(slint::TimerMode::Repeated, Duration::from_millis(4), move || {
                    let mut g = gaps.borrow_mut();
                    let now = Instant::now();
                    if let Some(last) = g.0 {
                        g.1 = g.1.max((now - last).as_secs_f64() * 1e3);
                    }
                    g.0 = Some(now);
                });
                s.timer = Some(timer);
                c.clip_render.ui_stall_ms = 0.0; // a running maximum: measure this bounce only
                c.bounce_clip(ClipId(s.clip));
                eprintln!("clip-render plugin: render in flight: {}", c.clip_render.busy());
            }),
        ),
        Check(
            "clip render plugin: a new track '(Bounce)' holds the render, one undo step, the event loop was never held long",
            Box::new(move |c, _| {
                let mut s = s5.borrow_mut();
                s.timer = None;
                let gap = s.gaps.borrow().1;
                let p = c.project();
                let i = p.track_index(TrackId(s.track)).ok_or("no track")?;
                let t = p.tracks.get(i + 1).ok_or("no track below")?;
                let ok = t.name.ends_with("(Bounce)")
                    && t.clips.len() == 1
                    && c.doc.undo_label() == Some("Bounce to New Track")
                    && !c.clip_render.busy();
                eprintln!(
                    "clip-render plugin: render {:.1} ms; longest UI-thread piece {:.1} ms; longest gap between event-loop turns {gap:.1} ms (4 ms timer)",
                    c.clip_render.last_ms, c.clip_render.ui_stall_ms
                );
                // The render's own pieces on the UI thread must stay short. The gap between
                // event-loop turns also counts drawing frames, which on a software renderer
                // (SLINT_WGPU_CPU: CI's lavapipe / WARP) alone can take 400-900 ms, so there the gap
                // limit is 3 s: still catches a UI that stops responding, not a slow frame.
                let software = std::env::var_os("SLINT_WGPU_CPU").is_some();
                let gap_limit = if software { 3000.0 } else { 400.0 };
                let stall = c.clip_render.ui_stall_ms;
                (ok && stall < 50.0 && gap < gap_limit).then_some(()).ok_or(format!(
                    "{} {:?} {:?}; UI piece {stall:.1} ms; gap {gap:.1} ms; status {:?}",
                    t.name,
                    t.clips.len(),
                    c.doc.undo_label(),
                    c.status_message()
                ))
            }),
        ),
        Check(
            "clip render plugin: the file has the live gain 0.5 (peak 0.2), not the saved 0.25 (0.1) nor the dry level (0.4)",
            Box::new(|_, _| {
                let f = files();
                let path = f.first().ok_or("no file in bounce/")?;
                let (rate, ch, s) = crate::wavgen::read_wav(path)?;
                let frames = s.len() / 2;
                let p = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                eprintln!("clip-render plugin: bounced peak {p:.4} ({frames} frames)");
                (rate == 48_000 && ch == 2 && (96_000..=98_000).contains(&frames) && (p - 0.2).abs() < 0.01)
                    .then_some(())
                    .ok_or(format!("rate {rate} ch {ch} frames {frames} peak {p}"))
            }),
        ),
        Do("clip render plugin: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "clip render plugin: add a plugin that cannot be loaded after the first, then Bounce",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let mut s = s6.borrow_mut();
                let mut missing_ref = plugin("/nonexistent/Missing Verb.clap", "Missing Verb");
                missing_ref.id = "studio.dstudio.test.missing".into();
                let missing = Device::new(missing_ref);
                c.execute(Command::AddDevice { track: TrackId(s.track), index: None, device: missing });
                s.files_now = files().len();
                s.assets_now = c.project().assets.len();
                s.tracks_now = c.project().tracks.len();
                s.undo_now = c.doc.undo_label().map(str::to_string);
                c.bounce_clip(ClipId(s.clip));
            }),
        ),
        Check(
            "clip render plugin: the render failed by plugin name; no file, no asset, no track, no undo step",
            Box::new(move |c, _| {
                let s = s7.borrow();
                let msg = c.status_message().unwrap_or_default().to_string();
                let ok = msg.starts_with("Render failed: Missing Verb could not be loaded")
                    && files().len() == s.files_now
                    && c.project().assets.len() == s.assets_now
                    && c.project().tracks.len() == s.tracks_now
                    && c.doc.undo_label().map(str::to_string) == s.undo_now
                    && !c.clip_render.busy()
                    && c.pending_jobs == 0;
                ok.then_some(()).ok_or(format!(
                    "{msg:?}; {} files; {} assets; undo {:?}; busy {}",
                    files().len(),
                    c.project().assets.len(),
                    c.doc.undo_label(),
                    c.clip_render.busy()
                ))
            }),
        ),
        DoC(
            "clip render plugin: Bounce and Cancel at once, while the plugins prepare",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let s = s8.borrow();
                c.bounce_clip(ClipId(s.clip));
                let busy = c.clip_render.busy();
                let cancelled = c.cancel_clip_render();
                eprintln!("clip-render plugin: busy {busy}, cancel took effect {cancelled}");
            }),
        ),
        Check(
            "clip render plugin: Cancel left nothing behind and the interface is free",
            Box::new(move |c, _| {
                let s = s9.borrow();
                let ok = c.status_message() == Some("Render cancelled")
                    && files().len() == s.files_now
                    && c.project().assets.len() == s.assets_now
                    && c.project().tracks.len() == s.tracks_now
                    && c.doc.undo_label().map(str::to_string) == s.undo_now
                    && !c.clip_render.busy()
                    && c.pending_jobs == 0;
                ok.then_some(()).ok_or(format!("{:?}; busy {}; pending {}", c.status_message(), c.clip_render.busy(), c.pending_jobs))
            }),
        ),
        DoC(
            "clip render plugin: remove the test track, its asset and the scratch folder",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let s = s10.borrow();
                let mut commands = vec![Command::RemoveTrack { track: TrackId(s.track) }];
                commands.extend(
                    c.project()
                        .assets
                        .iter()
                        .filter(|a| in_dir(&a.absolute_path, &dir()))
                        .map(|a| Command::RemoveAsset { asset: AssetId(a.id.0) }),
                );
                c.execute(Command::Batch { label: "clip render plugin cleanup".into(), commands });
                c.select_clip(None);
                c.clip_render.dir_override = None;
                let _ = std::fs::remove_dir_all(dir());
            }),
        ),
        Check(
            "clip render plugin: project back to its earlier tracks and assets",
            Box::new(move |c, _| {
                let s = s11.borrow();
                let p = c.project();
                (p.tracks.len() == s.tracks_before && p.assets.len() == s.assets_before).then_some(()).ok_or(format!(
                    "{} tracks {} assets",
                    p.tracks.len(),
                    p.assets.len()
                ))
            }),
        ),
    ]
}
