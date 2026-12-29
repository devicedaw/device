//! The shared setup every run starts with: the window checks and the project the sections work on.

use super::harness::*;
use super::{STEP_PERIOD, run_dir};
use crate::Studio;
use crate::assistant::panel::EntryKind;
use crate::controller::{BottomTab, Controller};
use crate::downloads::{DOWNLOADS_PAGE, Download};
use dstudio_core::assistant::Mode;
use dstudio_core::{ClipId, PPQ, TrackKind, db_to_gain};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};
use std::cell::Cell;
use std::rc::Rc;

thread_local! {
    /// Undo depth before the Project export section added its returns.
    static EXPORT_UNDO_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Audio loop start before the footer Position drag (audio loop section).
    static AUDIO_LOOP_START: Cell<i64> = const { Cell::new(0) };
    /// Track count and the open clip before the audio clip editor's Resample.
    static RESAMPLE_BEFORE: Cell<(usize, u64)> = const { Cell::new((0, 0)) };
    /// Undo history length before the audio loop bar drags.
    static AUDIO_LOOP_HISTORY: Cell<usize> = const { Cell::new(0) };
    /// How many columns of the clip editor's waveform the screen shows.
    static WAVE_COLUMNS: Cell<usize> = const { Cell::new(0) };
}

fn clip_start_beats(c: &Controller, track: usize) -> Option<f64> {
    c.project().tracks.get(track)?.clips.first().map(|cl| cl.start as f64 / PPQ as f64)
}

/// The audio clip editor's warp marker row (`warpedit::MARKER_ROW`), in its middle.
const MARKER_Y: f32 = 48.0;

pub(super) fn steps() -> Vec<Step> {
    use Step::*;
    // Values recorded by one check and compared by a later one.
    let rec_tracks = Rc::new(Cell::new(0usize));
    let rec_gain = Rc::new(Cell::new(0f32));
    let rec_rev = Rc::new(Cell::new(0u64));
    let rec_vol_steps = Rc::new(Cell::new(0usize));
    let rec_mute = Rc::new(Cell::new(false));
    let (press_beat, press_beat2) = {
        let b = Rc::new(Cell::new(0f64));
        (b.clone(), b)
    };
    let (hover_ok, hover_ok2) = {
        let b = Rc::new(Cell::new(false));
        (b.clone(), b)
    };
    let (ghost_ok, ghost_ok2) = {
        let b = Rc::new(Cell::new(false));
        (b.clone(), b)
    };
    let (gap_beat, gap_beat2) = {
        let b = Rc::new(Cell::new(0.0f64));
        (b.clone(), b)
    };
    let (rt1, rt2, rt3, rt4, rt5) = (rec_tracks.clone(), rec_tracks.clone(), rec_tracks.clone(), rec_tracks.clone(), rec_tracks.clone());
    let (rg1, rg2) = (rec_gain.clone(), rec_gain.clone());
    let (rr1, rr2) = (rec_rev.clone(), rec_rev.clone());
    let (rv1, rv2) = (rec_vol_steps.clone(), rec_vol_steps.clone());
    let (rm1, rm2) = (rec_mute.clone(), rec_mute.clone());
    // Assistant panel geometry with the mixer closed (see ui/assistant.slint).
    // Card: 8 px inset, 143 px tall with the AI notice (CSS px x 0.85).
    fn card_x() -> f32 {
        geo().chat_x + 6.8
    }
    fn card_y() -> f32 {
        let g = geo();
        g.chat_y + g.chat_h - 6.8 - 121.55
    }
    fn input_y() -> f32 {
        card_y() + 28.05 + 27.2 + 22.0
    }
    fn mixer_y() -> f32 {
        bottom_y()
    }
    // Mixer strip fader travel (ui/channel_strip.slint): the 200 pt canvas sits 234 pt above the
    // strip bottom; its handle travels 168 pt starting 18 pt down (100%-zoom points * 0.85).
    const MIXER_TRAVEL_TOP: f32 = 390.0 - (234.0 - 18.0) * 0.85;
    const MIXER_TRAVEL: f32 = 168.0 * 0.85;
    let bx = |b: f64| lane_x() + (b * crate::timeline::DEFAULT_PX_PER_BEAT) as f32;
    vec![
        Check(
            "demo imported two clips on two audio tracks",
            Box::new(|c, _| {
                let p = c.project();
                let n: usize = p.tracks.iter().map(|t| t.clips.len()).sum();
                (n == 2 && p.tracks.len() == 3 && p.assets.len() == 2).then_some(()).ok_or(format!("tracks {} clips {n}", p.tracks.len()))
            }),
        ),
        Check(
            "second clip placed at the playhead (beat 10)",
            Box::new(|c, _| {
                let s = clip_start_beats(c, 2).ok_or("no clip on track 3")?;
                ((s - 10.0).abs() < 1e-6).then_some(()).ok_or(format!("start {s}"))
            }),
        ),
        Do("click track 2 header", Box::new(|a| click(a, tracks_x() + 37.35, track0_y() + PITCH + 10.0))),
        Check(
            "track 2 selected, inspector follows",
            Box::new(|c, a| {
                let t = c.project().tracks[1].id;
                let s = a.global::<Studio>();
                (c.selected_track == Some(t) && s.get_sel_number() == 2 && s.get_sel_name() == "Instrument")
                    .then_some(())
                    .ok_or("selection".into())
            }),
        ),
        Do("click M on track 1", Box::new(|a| click(a, tracks_x() + 33.5, track0_y() + 47.0))),
        Check("track 1 muted (SetTrackMute)", Box::new(|c, _| c.project().tracks[0].mute.then_some(()).ok_or("not muted".into()))),
        Check(
            "Edit menu names the edit in sentence case: Undo Mute change enabled",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_undo_text() == "Undo Mute change" && s.get_can_undo()).then_some(()).ok_or(format!(
                    "{:?} {}",
                    s.get_undo_text(),
                    s.get_can_undo()
                ))
            }),
        ),
        // Slower than the step timer's period, as on a busy CI machine: the runner still has to let
        // the replayed key land before the next check.
        Do(
            "Cmd+Z in a slow step (Edit › Undo shortcut, replayed by the menu)",
            Box::new(|a| {
                std::thread::sleep(STEP_PERIOD + std::time::Duration::from_millis(30));
                key(a, "z", true, false);
            }),
        ),
        Check("undo restored mute=false", Box::new(|c, _| (!c.project().tracks[0].mute).then_some(()).ok_or("still muted".into()))),
        Check(
            "Edit menu: Redo Mute change enabled",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_redo_text() == "Redo Mute change" && s.get_can_redo()).then_some(()).ok_or(format!(
                    "{:?} {}",
                    s.get_redo_text(),
                    s.get_can_redo()
                ))
            }),
        ),
        Do("Cmd+Shift+Z", Box::new(|a| key(a, "Z", true, true))),
        Check("redo muted again", Box::new(|c, _| c.project().tracks[0].mute.then_some(()).ok_or("redo failed".into()))),
        Do("⇧⌘E (file.export_audio)", Box::new(|a| key(a, "E", true, true))),
        Check(
            "export dialog open with a range and a size estimate",
            Box::new(|_c, a| {
                let s = a.global::<Studio>();
                (s.get_export_open() && s.get_export_bars_text().starts_with("Bars 1–") && s.get_export_estimate().contains("MB"))
                    .then_some(())
                    .ok_or(format!("open {} bars {} est {}", s.get_export_open(), s.get_export_bars_text(), s.get_export_estimate()))
            }),
        ),
        DoC(
            "export into a temp folder: click Export",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.export.dir = run_dir().join("export");
                    c.export.name = "mix".into();
                }
                // Export window centred in the window: 442 x 340.4, Export button 52.2 x 22.1.
                click(a, (win().0 - 442.0) / 2.0 + 442.0 - 17.0 - 26.1, (win().1 - 340.4) / 2.0 + 340.4 - 57.8 + 16.15 + 11.05);
            }),
        ),
        Check(
            "mix.wav written: stereo 24-bit at the dialog's rate, the full length, not silent; dialog closed",
            Box::new(|c, a| {
                let path = c.export.dir.join("mix.wav");
                let (rate, ch, s) = crate::wavgen::read_wav(&path)?;
                let peak = s.iter().fold(0f32, |m, v| m.max(v.abs()));
                let frames = s.len() / 2;
                (rate == c.export.rate
                    && ch == 2
                    && frames as u64 == c.export_out_frames()
                    && peak > 0.01
                    && !a.global::<Studio>().get_export_open())
                .then_some(())
                .ok_or(format!("rate {rate} ch {ch} frames {frames} vs {} peak {peak}", c.export_out_frames()))
            }),
        ),
        Do("⇧⌘E for an export at the other sample rate", Box::new(|a| key(a, "E", true, true))),
        DoC(
            "click the other rate",
            Box::new(|a, ctl| {
                let to48 = ctl.borrow().export.rate != 48_000;
                // Rate segments: 71.4 + 197.7 from the window's left, 136.85 from its top, 56.3 wide each.
                let x = 71.4 + 197.7 + 1.7 + if to48 { 56.3 + 28.8 } else { 28.15 };
                click(a, (win().0 - 442.0) / 2.0 + x, (win().1 - 340.4) / 2.0 + 136.85 + 9.35);
            }),
        ),
        Check(
            "the other rate is picked; the size estimate follows it",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let other = 48_000;
                let est = crate::dialogs::estimate_text(c.export_out_frames(), other as f64, if c.export.bits24 { 24 } else { 16 }, 1);
                (c.export.rate == other && s.get_export_rate48() == (other == 48_000) && s.get_export_estimate() == est.as_str())
                    .then_some(())
                    .ok_or(format!("rate {} est {} vs {est}", c.export.rate, s.get_export_estimate()))
            }),
        ),
        DoC(
            "export it as mix-other: click Export",
            Box::new(|a, ctl| {
                ctl.borrow_mut().export.name = "mix-other".into();
                click(a, (win().0 - 442.0) / 2.0 + 442.0 - 17.0 - 26.1, (win().1 - 340.4) / 2.0 + 340.4 - 57.8 + 16.15 + 11.05);
            }),
        ),
        Check(
            "mix-other.wav is at the other rate, as long in seconds as mix.wav and as loud",
            Box::new(|c, _| {
                let (rate, ch, s) = crate::wavgen::read_wav(&c.export.dir.join("mix-other.wav"))?;
                let (mix_rate, _, mix) = crate::wavgen::read_wav(&c.export.dir.join("mix.wav"))?;
                let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt();
                let secs = |n: usize, r: u32| n as f64 / 2.0 / r as f64;
                let (a, b) = (rms(&s), rms(&mix));
                let ok = rate == c.export.rate
                    && rate != mix_rate
                    && ch == 2
                    && (s.len() / 2) as u64 == c.export_out_frames()
                    && (secs(s.len(), rate) - secs(mix.len(), mix_rate)).abs() < 1e-3
                    && b > 0.0
                    && (a / b - 1.0).abs() < 0.02;
                ok.then_some(()).ok_or(format!("rate {rate} vs {mix_rate} frames {} rms {a} vs {b}", s.len() / 2))
            }),
        ),
        DoC(
            "back to the default rate for the next exports",
            Box::new(|_, ctl| {
                let _ = std::fs::remove_file(ctl.borrow().export.dir.join("mix-other.wav"));
                ctl.borrow_mut().export.rate = 44_100;
            }),
        ),
        DoC(
            "loop region over bars 2-3",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let tpb = c.project().ticks_per_bar();
                let enabled = c.project().transport.loop_enabled;
                let _ = c.doc.execute(dstudio_core::Command::SetLoop { enabled, start: tpb, end: 3 * tpb }, dstudio_core::Origin::User);
                c.after_change();
            }),
        ),
        Do("⇧⌘E for a loop-region export", Box::new(|a| key(a, "E", true, true))),
        Do("click the Range picker", Box::new(|a| click(a, (win().0 - 442.0) / 2.0 + 71.4 + 30.0, (win().1 - 340.4) / 2.0 + 105.4 + 10.2))),
        Check(
            "Range menu: Full project (checked), Loop region, the markers and Custom bars",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let markers = c.project().sections.len();
                let rows: Vec<_> =
                    (0..s.get_export_menu_items().row_count()).filter_map(|i| s.get_export_menu_items().row_data(i)).collect();
                let ok = s.get_export_menu() == 2
                    && rows.len() == 4 + if markers > 0 { markers + 1 } else { 0 }
                    && rows[0].checked
                    && !rows[1].checked
                    && !rows[1].hint
                    && c.export_range() == crate::dialogs::ExportRange::Project;
                ok.then_some(()).ok_or(format!("menu {} rows {}", s.get_export_menu(), rows.len()))
            }),
        ),
        // The menu sits 3.4 below the picker; rows are 21 tall after 3 of padding.
        Do(
            "pick Loop region",
            Box::new(|a| click(a, (win().0 - 442.0) / 2.0 + 71.4 + 40.0, (win().1 - 340.4) / 2.0 + 105.4 + 20.4 + 3.4 + 3.0 + 21.0 + 10.5)),
        ),
        Check(
            "the range reads Loop region, Bars 2–3, and the estimate covers two bars",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let est =
                    crate::dialogs::estimate_text(c.export_out_frames(), c.export.rate as f64, if c.export.bits24 { 24 } else { 16 }, 1);
                let p = c.project();
                let two_bars = p.ticks_to_seconds(2 * p.ticks_per_bar());
                let secs = c.export_out_frames() as f64 / c.export.rate as f64;
                let ok = s.get_export_menu() == 0
                    && s.get_export_range_label() == "Loop region"
                    && s.get_export_bars_text() == "Bars 2–3"
                    && s.get_export_estimate() == est.as_str()
                    && (secs - two_bars).abs() < 1e-3;
                ok.then_some(()).ok_or(format!(
                    "label {} bars {} est {} secs {secs} vs {two_bars}",
                    s.get_export_range_label(),
                    s.get_export_bars_text(),
                    s.get_export_estimate()
                ))
            }),
        ),
        DoC(
            "export it as loop: click Export",
            Box::new(|a, ctl| {
                ctl.borrow_mut().export.name = "loop".into();
                click(a, (win().0 - 442.0) / 2.0 + 442.0 - 17.0 - 26.1, (win().1 - 340.4) / 2.0 + 340.4 - 57.8 + 16.15 + 11.05);
            }),
        ),
        Check(
            "loop.wav is the two loop bars, with sound where the mix has it",
            Box::new(|c, a| {
                let (rate, ch, s) = crate::wavgen::read_wav(&c.export.dir.join("loop.wav"))?;
                let (_, _, mix) = crate::wavgen::read_wav(&c.export.dir.join("mix.wav"))?;
                let p = c.project();
                let start = (p.ticks_to_seconds(p.ticks_per_bar()) * rate as f64).round() as usize * 2;
                let peak = |v: &[f32]| v.iter().fold(0f32, |m, x| m.max(x.abs()));
                let mix_peak = peak(mix.get(start..(start + s.len()).min(mix.len())).unwrap_or(&[]));
                let ok = rate == c.export.rate
                    && ch == 2
                    && (s.len() / 2) as u64 == c.export_out_frames()
                    && (mix_peak < 0.01 || peak(&s) > 0.001)
                    && !a.global::<Studio>().get_export_open();
                ok.then_some(()).ok_or(format!(
                    "rate {rate} frames {} vs {} peak {} mix {mix_peak}",
                    s.len() / 2,
                    c.export_out_frames(),
                    peak(&s)
                ))
            }),
        ),
        DoC(
            "back to the full project and the old loop region",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let _ = std::fs::remove_file(c.export.dir.join("loop.wav"));
                c.export.range = crate::dialogs::ExportRange::Project;
                c.undo();
            }),
        ),
        Do("⇧⌘E for an export over mix.wav", Box::new(|a| key(a, "E", true, true))),
        DoC(
            "export it as mix again: click Export",
            Box::new(|a, ctl| {
                ctl.borrow_mut().export.name = "mix".into();
                click(a, (win().0 - 442.0) / 2.0 + 442.0 - 17.0 - 26.1, (win().1 - 340.4) / 2.0 + 340.4 - 57.8 + 16.15 + 11.05);
            }),
        ),
        Check(
            "the dialog asks before it touches mix.wav",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_export_open() && s.get_export_replace_open() && s.get_export_replace_text().contains("“mix.wav”"))
                    .then_some(())
                    .ok_or(format!("open {} asks {}", s.get_export_open(), s.get_export_replace_open()))
            }),
        ),
        // The question is 340 x 132.6, centred; Replace is its button at the right.
        Do("click Replace", Box::new(|a| click(a, win().0 / 2.0 + 170.0 - 17.0 - 25.0, win().1 / 2.0 + 66.3 - 17.0 - 13.6))),
        Check(
            "mix.wav was written again and nothing was put beside it",
            Box::new(|c, a| {
                let (_, _, s) = crate::wavgen::read_wav(&c.export.dir.join("mix.wav"))?;
                let files = std::fs::read_dir(&c.export.dir).map_or(0, |d| d.count());
                (files == 1 && (s.len() / 2) as u64 == c.export_out_frames() && !a.global::<Studio>().get_export_open())
                    .then_some(())
                    .ok_or(format!("{files} files, {} frames", s.len() / 2))
            }),
        ),
        Do("⇧⌘E again", Box::new(|a| key(a, "E", true, true))),
        Check("export dialog open again", Box::new(|_c, a| a.global::<Studio>().get_export_open().then_some(()).ok_or("not open".into()))),
        Do(
            "click the Stems card",
            Box::new(|a| click(a, (win().0 - 442.0) / 2.0 + 17.0 + 131.47 + 6.8 + 65.0, (win().1 - 340.4) / 2.0 + 44.2 + 22.0)),
        ),
        Check(
            "Stems picked: Tracks row, one file per heard track with clips, Folder label",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let n = crate::dialogs::stem_tracks(c.project(), crate::dialogs::StemsPick::AllTracks, &[]).len();
                (s.get_export_recipe() == 1
                    && n > 0
                    && s.get_export_stems_text() == format!("{n} WAV file{}", if n == 1 { "" } else { "s" })
                    && s.get_export_name_label() == "Folder"
                    && s.get_export_tracks_label() == "All individual tracks")
                    .then_some(())
                    .ok_or(format!(
                        "recipe {} files {n} text {} label {}",
                        s.get_export_recipe(),
                        s.get_export_stems_text(),
                        s.get_export_name_label()
                    ))
            }),
        ),
        Do(
            "click the Tracks picker",
            Box::new(|a| click(a, (win().0 - 442.0) / 2.0 + 71.4 + 30.0, (win().1 - 340.4) / 2.0 + 105.4 + 10.2)),
        ),
        Check(
            "Tracks menu lists both choices, a gap and every track",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let rows = s.get_export_menu_items().row_count();
                (s.get_export_menu() == 1 && rows == 3 + c.project().tracks.len())
                    .then_some(())
                    .ok_or(format!("menu {} rows {rows}", s.get_export_menu()))
            }),
        ),
        Do("Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "Escape closed the menu, not the dialog",
            Box::new(|_c, a| {
                let s = a.global::<Studio>();
                (s.get_export_open() && s.get_export_menu() == 0).then_some(()).ok_or("menu or dialog state".into())
            }),
        ),
        DoC(
            "name the stems mix and click Export",
            Box::new(|a, ctl| {
                ctl.borrow_mut().export.name = "mix".into();
                click(a, (win().0 - 442.0) / 2.0 + 442.0 - 17.0 - 26.1, (win().1 - 340.4) / 2.0 + 340.4 - 57.8 + 16.15 + 11.05);
            }),
        ),
        Check(
            "'mix Stems' holds one 'NN Name.wav' per track, full length, summing to the mixdown",
            Box::new(|c, a| {
                let p = c.project();
                let tracks = crate::dialogs::stem_tracks(p, crate::dialogs::StemsPick::AllTracks, &[]);
                let folder = c.export.dir.join("mix Stems");
                let (_, _, mix) = crate::wavgen::read_wav(&c.export.dir.join("mix.wav"))?;
                let mut sum = vec![0f32; mix.len()];
                for (i, id) in tracks.iter().enumerate() {
                    let name = crate::dialogs::stem_file_name(i, &p.track(*id).map_or(String::new(), |t| t.name.clone()));
                    let (rate, ch, s) = crate::wavgen::read_wav(&folder.join(&name))?;
                    if rate != c.export.rate || ch != 2 || s.len() != mix.len() {
                        return Err(format!("{name}: rate {rate} ch {ch} len {} vs {}", s.len(), mix.len()));
                    }
                    sum.iter_mut().zip(&s).for_each(|(a, b)| *a += b);
                }
                let files = std::fs::read_dir(&folder).map_or(0, |d| d.count());
                let _ = std::fs::remove_dir_all(&c.export.dir);
                let err = sum.iter().zip(&mix).fold(0f32, |m, (a, b)| m.max((a - b).abs()));
                let peak = mix.iter().fold(0f32, |m, v| m.max(v.abs()));
                (files == tracks.len() && err < 1e-3 && peak > 0.01 && !a.global::<Studio>().get_export_open())
                    .then_some(())
                    .ok_or(format!("files {files} of {} max error {err} peak {peak}", tracks.len()))
            }),
        ),
        Do("⇧⌘E for the Project export", Box::new(|a| key(a, "E", true, true))),
        Check(
            "export dialog open for Project",
            Box::new(|_c, a| a.global::<Studio>().get_export_open().then_some(()).ok_or("not open".into())),
        ),
        DoC(
            "three returns for the Project export: Return A (sent to at -6 dB from a playing track, and the Out of another track with clips; sends into B and C), Return B (with a device, sent to pre-fader from the playing track; sends pre-fader into C), Return C",
            Box::new(|_a, ctl| {
                let mut c = ctl.borrow_mut();
                EXPORT_UNDO_DEPTH.with(|d| d.set(c.doc.undo_depth()));
                // The sends come from a track that plays (a muted track feeds no return); the Out
                // change goes on another track with clips.
                let mut with_clips: Vec<(bool, dstudio_core::TrackId)> =
                    c.project().tracks.iter().filter(|t| !t.clips.is_empty() || !t.midi_clips.is_empty()).map(|t| (t.mute, t.id)).collect();
                with_clips.sort_by_key(|(mute, _)| *mute);
                let with_clips: Vec<dstudio_core::TrackId> = with_clips.into_iter().map(|(_, id)| id).collect();
                let selected = c.selected_track;
                let (Some(ra), Some(rb), Some(rc)) = (c.add_return_track(true), c.add_return_track(true), c.add_return_track(true)) else {
                    return;
                };
                // Spec 016: A into B (rendered, so left out of the set) and C (a Live return send),
                // B pre-fader into C (carried by B's rendered track).
                for (from, to, pre) in [(ra, rb, false), (ra, rc, false), (rb, rc, true)] {
                    c.set_send_level(from, to, 0.5);
                    c.send_gesture_end();
                    if pre {
                        c.toggle_send_pre(from, to);
                    }
                }
                let plugin = dstudio_core::PluginRef {
                    format: dstudio_core::PluginFormat::Clap,
                    id: "studio.dstudio.test.gain".into(),
                    path: Some(dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap").to_string_lossy().into_owned()),
                    name: "DStudio Test Gain".into(),
                    vendor: "DStudio".into(),
                    version: "1.0.0".into(),
                    kind: dstudio_core::PluginKind::Effect,
                };
                c.trust_test_plugin(plugin.clone());
                c.execute(dstudio_core::Command::AddDevice { track: rb, index: None, device: dstudio_core::Device::new(plugin) });
                if let Some(&t0) = with_clips.first() {
                    c.add_send(t0, ra);
                    c.set_send_level(t0, ra, 0.5);
                    c.send_gesture_end();
                    c.add_send(t0, rb);
                    c.toggle_send_pre(t0, rb);
                }
                if let Some(&t1) = with_clips.get(1) {
                    c.set_track_output(t1, Some(ra));
                }
                if let Some(t) = selected {
                    c.select_track(t);
                }
            }),
        ),
        DoC(
            "click the Project card, name it set, click Export",
            Box::new(|a, ctl| {
                click(a, (win().0 - 442.0) / 2.0 + 17.0 + 2.0 * (131.47 + 6.8) + 65.0, (win().1 - 340.4) / 2.0 + 44.2 + 22.0);
                let mut c = ctl.borrow_mut();
                c.export.dir = run_dir().join("project");
                c.export.name = "set".into();
            }),
        ),
        Check(
            "Project picked: recipe 2, Name label",
            Box::new(|_c, a| {
                let s = a.global::<Studio>();
                (s.get_export_recipe() == 2 && s.get_export_name_label() == "Name")
                    .then_some(())
                    .ok_or(format!("recipe {}", s.get_export_recipe()))
            }),
        ),
        Do(
            "click Export",
            Box::new(|a| click(a, (win().0 - 442.0) / 2.0 + 442.0 - 17.0 - 26.1, (win().1 - 340.4) / 2.0 + 340.4 - 57.8 + 16.15 + 11.05)),
        ),
        Check(
            "'set Project' holds set.als that passes the Live structure check, its renders and the notes",
            Box::new(|c, a| {
                let folder = c.export.dir.join("set Project");
                let gz = std::fs::read(folder.join("set.als")).map_err(|e| format!("set.als: {e}"))?;
                let mut xml = String::new();
                std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&gz[..]), &mut xml).map_err(|e| e.to_string())?;
                let sum = crate::live::set::validate(&xml, Some(&folder))?;
                let p = c.project();
                let with_clips = p.tracks.iter().filter(|t| !t.clips.is_empty() || !t.midi_clips.is_empty()).count();
                let midi: usize = p.tracks.iter().map(|t| t.midi_clips.len()).sum();
                let notes = std::fs::read_to_string(folder.join("Device Export Notes.txt")).unwrap_or_default();
                // Return B has a device and is fed, so it is rendered as one more audio clip.
                let wet = std::fs::read_dir(folder.join("Samples/Processed/Device"))
                    .map_or(0, |d| d.filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().contains("Return B")).count());
                // Plus the rendered Return B's send into Return C.
                let sends = if with_clips > 1 { 4 } else { 3 };
                let _ = std::fs::remove_dir_all(&c.export.dir);
                (sum.audio_clips == with_clips + 1
                    && sum.midi_clips == midi
                    && sum.return_tracks == 3
                    && sum.sends == sends
                    && sum.return_sends == 1
                    && wet == 1
                    && !a.global::<Studio>().get_export_open())
                .then_some(())
                .ok_or(format!(
                    "{sum:?} vs {with_clips} rendered, {midi} MIDI clips, {sends} sends; Return B renders {wet}; tracks {:?}",
                    p.tracks.iter().map(|t| (t.name.as_str(), t.mute, t.devices.len(), t.sends.len())).collect::<Vec<_>>()
                ))?;
                [
                    "Return A, Return B, Return C",
                    "Returns with devices (Return B)",
                    "Pre-fader sends",
                    if with_clips > 1 { "Sends Only" } else { "" },
                    "Sends between return tracks",
                    "Return A to Return C",
                    "Return B to Return C",
                ]
                .iter()
                .try_for_each(|w| notes.contains(w).then_some(()).ok_or(format!("the notes do not mention '{w}': {notes}")))
            }),
        ),
        DoC(
            "undo the returns and sends",
            Box::new(|_a, ctl| {
                let mut c = ctl.borrow_mut();
                let depth = EXPORT_UNDO_DEPTH.with(|d| d.get());
                while c.doc.undo_depth() > depth {
                    c.undo();
                }
            }),
        ),
        Check(
            "the project has no return tracks again",
            Box::new(|c, _| (c.project().returns().count() == 0).then_some(()).ok_or("returns left".into())),
        ),
        Do("⌘N (file.new) with unsaved changes", Box::new(|a| key(a, "n", true, false))),
        Check(
            "Save changes? prompt open, project untouched",
            Box::new(|c, a| {
                let n: usize = c.project().tracks.iter().map(|t| t.clips.len()).sum();
                (a.global::<Studio>().get_unsaved_open() && n == 2)
                    .then_some(())
                    .ok_or(format!("prompt {} clips {n}", a.global::<Studio>().get_unsaved_open()))
            }),
        ),
        Do("Escape (Cancel)", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "prompt closed, project kept",
            Box::new(|c, a| {
                let n: usize = c.project().tracks.iter().map(|t| t.clips.len()).sum();
                (!a.global::<Studio>().get_unsaved_open() && !c.unsaved_open && n == 2).then_some(()).ok_or(format!("clips {n}"))
            }),
        ),
        Do("close the window with unsaved changes", Box::new(|a| a.window().dispatch_event(slint::platform::WindowEvent::CloseRequested))),
        Check(
            "Save changes? prompt open for quitting, window still shown",
            Box::new(|c, a| {
                (a.global::<Studio>().get_unsaved_open()
                    && c.after_unsaved == Some(crate::dialogs::AfterUnsaved::Quit)
                    && !c.quit_confirmed
                    && a.window().is_visible())
                .then_some(())
                .ok_or(format!("prompt {} after {:?}", a.global::<Studio>().get_unsaved_open(), c.after_unsaved))
            }),
        ),
        Do("Escape (Cancel quitting)", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "prompt closed, still running",
            Box::new(|c, _| {
                (!c.unsaved_open && c.after_unsaved.is_none() && !c.quit_confirmed).then_some(()).ok_or("quit still pending".into())
            }),
        ),
        DoC(
            "File › Open another project with unsaved changes",
            Box::new(|_a, ctl| ctl.borrow_mut().open_request(std::env::temp_dir().join("dstudio-selftest-other.dsproj"))),
        ),
        Check(
            "Save changes? prompt open for opening, project untouched",
            Box::new(|c, a| {
                let n: usize = c.project().tracks.iter().map(|t| t.clips.len()).sum();
                (a.global::<Studio>().get_unsaved_open()
                    && matches!(c.after_unsaved, Some(crate::dialogs::AfterUnsaved::Open(_)))
                    && n == 2)
                    .then_some(())
                    .ok_or(format!("prompt {} after {:?} clips {n}", a.global::<Studio>().get_unsaved_open(), c.after_unsaved))
            }),
        ),
        Do("Escape (Cancel opening)", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "prompt closed, project kept",
            Box::new(|c, _| {
                let n: usize = c.project().tracks.iter().map(|t| t.clips.len()).sum();
                (!c.unsaved_open && c.after_unsaved.is_none() && n == 2).then_some(()).ok_or(format!("clips {n}"))
            }),
        ),
        Do(
            "drag track 1 volume slider left",
            Box::new(|a| drag(a, tracks_x() + 115.7 + 5.95 + 0.8 * 56.1, track0_y() + 47.6, tracks_x() + 140.0, track0_y() + 47.6)),
        ),
        Check(
            "track 1 gain lowered, one coalesced undo step",
            Box::new(|c, _| {
                let g = c.project().tracks[0].gain;
                let labels = c.doc.history_labels();
                let n = labels.iter().filter(|l| l.as_str() == "Track Volume Change").count();
                (g < 0.5 && n == 1).then_some(()).ok_or(format!("gain {g}, volume steps {n}"))
            }),
        ),
        Do(
            "drag clip 1 by its title right by ~2 bars",
            Box::new(move |a| drag(a, bx(1.0), track0_y() + 9.0, bx(1.0) + 102.3, track0_y() + 9.0)),
        ),
        Check(
            "clip moved to beat 8 (snapped)",
            Box::new(|c, _| {
                let s = clip_start_beats(c, 0).ok_or("clip gone")?;
                ((s - 8.0).abs() < 1e-6).then_some(()).ok_or(format!("start {s}"))
            }),
        ),
        Do(
            "drag clip 1 right edge left by 2 beats",
            Box::new(move |a| drag(a, bx(16.0) - 2.0, track0_y() + 40.0, bx(14.0) - 2.0, track0_y() + 40.0)),
        ),
        Check(
            "clip trimmed to 6 beats (TrimClip)",
            Box::new(|c, _| {
                let p = c.project();
                let cl = &p.tracks[0].clips[0];
                let beats = p.clip_length_ticks(cl) as f64 / PPQ as f64;
                ((beats - 6.0).abs() < 0.01).then_some(()).ok_or(format!("len {beats} beats"))
            }),
        ),
        Do(
            "drag clip 1 left edge right by 1 beat",
            Box::new(move |a| drag(a, bx(8.0) + 1.5, track0_y() + 40.0, bx(9.0) + 1.5, track0_y() + 40.0)),
        ),
        Check(
            "left trim: start 9, offset 0.5 s of source, length 5 beats",
            Box::new(|c, _| {
                let p = c.project();
                let cl = &p.tracks[0].clips[0];
                let a = p.asset(cl.asset).unwrap();
                let off_s = cl.source_offset as f64 / a.sample_rate;
                let beats = p.clip_length_ticks(cl) as f64 / PPQ as f64;
                ((cl.start as f64 / PPQ as f64 - 9.0).abs() < 1e-6 && (off_s - 0.5).abs() < 1e-3 && (beats - 5.0).abs() < 0.01)
                    .then_some(())
                    .ok_or(format!("start {} off {off_s}s len {beats}", cl.start))
            }),
        ),
        Do("click ruler at bar 5", Box::new(move |a| click(a, bx(16.0), lane_y0() + 6.5))),
        Check(
            "engine playhead at bar 5 (Bar readout 005, Time 00:08.000)",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_bar_text() == "005" && s.get_time_text() == "00:08.000").then_some(()).ok_or(format!(
                    "{} {}",
                    s.get_bar_text(),
                    s.get_time_text()
                ))
            }),
        ),
        Do("Enter (stop + return)", Box::new(|a| key(a, Key::Return, false, false))),
        Check(
            "playhead back at 0",
            Box::new(|c, _| (c.engine.transport().position == 0).then_some(()).ok_or(format!("pos {}", c.engine.transport().position))),
        ),
        Do("click loop button", Box::new(|a| click(a, transport_x() + 481.0, 52.0))),
        Check(
            "loop enabled in project + UI, not an undo step",
            Box::new(|c, a| {
                let on = c.project().transport.loop_enabled;
                let ui = a.global::<Studio>().get_loop_enabled();
                (on && ui && c.doc.undo_label() != Some("Loop Change"))
                    .then_some(())
                    .ok_or(format!("model {on} ui {ui} undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do("click loop button again", Box::new(|a| click(a, transport_x() + 481.0, 52.0))),
        Check("loop disabled", Box::new(|c, _| (!c.project().transport.loop_enabled).then_some(()).ok_or("still on".into()))),
        Check(
            "loop bar hover reports resize on edges and move on body",
            Box::new(|c, _| {
                let (b0, b1) = c.loop_beats();
                let (x0, x1) = (c.view.x_of(b0), c.view.x_of(b1));
                let y = 20.5;
                let (hl, hb, hr) = (c.hover(x0, y), c.hover((x0 + x1) * 0.5, y), c.hover(x1, y));
                (hl == 1 && hb == 2 && hr == 1).then_some(()).ok_or(format!("hover left={hl} body={hb} right={hr}"))
            }),
        ),
        DoC(
            "drag timeline loop bar right edge +4 beats",
            Box::new(|a, ctl| {
                let (x0, x1) = {
                    let c = ctl.borrow();
                    let (_, b1) = c.loop_beats();
                    (lane_x() + c.view.x_of(b1), lane_x() + c.view.x_of(b1 + 4.0))
                };
                let y = lane_y0() + 20.5;
                drag(a, x0, y, x1, y);
            }),
        ),
        Check(
            "loop end extended by 4 beats, not an undo step",
            Box::new(|c, _| {
                let tr = &c.project().transport;
                let want_end = (8 * 4 + 4) * PPQ;
                (tr.loop_start == 0 && tr.loop_end == want_end && c.doc.undo_label() != Some("Loop Change")).then_some(()).ok_or(format!(
                    "loop={}..{} undo={:?}",
                    tr.loop_start,
                    tr.loop_end,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "drag timeline loop bar left edge +4 beats",
            Box::new(|a, ctl| {
                let (x0, x1) = {
                    let c = ctl.borrow();
                    let (b0, _) = c.loop_beats();
                    (lane_x() + c.view.x_of(b0), lane_x() + c.view.x_of(b0 + 4.0))
                };
                let y = lane_y0() + 20.5;
                drag(a, x0, y, x1, y);
            }),
        ),
        Check(
            "loop start moved to bar 2 while end stayed fixed",
            Box::new(|c, _| {
                let tr = &c.project().transport;
                (tr.loop_start == 4 * PPQ && tr.loop_end == 36 * PPQ)
                    .then_some(())
                    .ok_or(format!("loop={}..{}", tr.loop_start, tr.loop_end))
            }),
        ),
        DoC(
            "drag timeline loop bar body +4 beats",
            Box::new(|a, ctl| {
                let (x0, x1) = {
                    let c = ctl.borrow();
                    let (b0, b1) = c.loop_beats();
                    let mid = (b0 + b1) * 0.5;
                    (lane_x() + c.view.x_of(mid), lane_x() + c.view.x_of(mid + 4.0))
                };
                let y = lane_y0() + 20.5;
                drag(a, x0, y, x1, y);
            }),
        ),
        Check(
            "loop bar body drag shifted start and end together",
            Box::new(|c, _| {
                let tr = &c.project().transport;
                (tr.loop_start == 8 * PPQ && tr.loop_end == 40 * PPQ)
                    .then_some(())
                    .ok_or(format!("loop={}..{}", tr.loop_start, tr.loop_end))
            }),
        ),
        DoC("put the timeline loop back", Box::new(|_, ctl| ctl.borrow_mut().set_loop(false, 0, 32 * PPQ))),
        Check(
            "loop region restored to default 0..32 beats",
            Box::new(|c, _| {
                let tr = &c.project().transport;
                (tr.loop_start == 0 && tr.loop_end == 32 * PPQ).then_some(()).ok_or(format!("loop={}..{}", tr.loop_start, tr.loop_end))
            }),
        ),
        Do("click metronome button", Box::new(|a| click(a, transport_x() + 992.0, 52.0))),
        Check(
            "metronome on in controller + UI",
            Box::new(|c, a| (c.metronome_on && a.global::<Studio>().get_metronome_on()).then_some(()).ok_or("metronome off".into())),
        ),
        Check(
            "engine clicks land on the 120 BPM beat grid (offline render)",
            Box::new(|c, _| {
                if c.engine.device_running() {
                    return Ok(()); // offline render is refused while the device owns the audio path
                }
                let e = &c.engine;
                e.seek(0).map_err(|e| e.to_string())?;
                e.play().map_err(|e| e.to_string())?;
                let mut buf = vec![0f32; 2 * 48_100];
                let r = e.render_offline(&mut buf);
                let _ = e.stop();
                r.map_err(|e| e.to_string())?;
                let at = |f: usize| buf[2 * f].abs() + buf[2 * f + 1].abs();
                let loud = |a: usize, b: usize| (a..b).any(|f| at(f) > 1e-3);
                // Clips start at beats 9/10, so the first 2 s hold only clicks:
                // beat 0 at frame 0, beat 1 at 24000, beat 2 at 48000; silence between tails.
                (loud(0, 50) && !loud(2_000, 23_990) && loud(24_000, 24_050) && !loud(26_000, 47_990) && loud(48_000, 48_050))
                    .then_some(())
                    .ok_or("click positions wrong".into())
            }),
        ),
        Do("click metronome button again", Box::new(|a| click(a, transport_x() + 992.0, 52.0))),
        Check("metronome off", Box::new(|c, _| (!c.metronome_on).then_some(()).ok_or("still on".into()))),
        DoC(
            "select clip 1 and open the Clip tab",
            Box::new(move |a, ctl| {
                click(a, bx(11.0), track0_y() + 9.0);
                let mut c = ctl.borrow_mut();
                c.set_bottom_tab(BottomTab::Clip);
                // As the tab does: the panel takes the new state before the next frame, or its cached picture stays.
                c.update_ui(a);
            }),
        ),
        Check(
            "audio clip editor open: gain readout, no piano roll, clip-length ruler",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let bars = (c.project().clip_length_ticks(clip) as f64 / c.project().ticks_per_bar() as f64).ceil() as usize;
                (s.get_ac_visible()
                    && !s.get_pr_visible()
                    && s.get_ac_gain_text() == "0.0 dB"
                    && s.get_pr_bar_labels().row_count() >= bars
                    && c.pr_view().gx == 0.0)
                    .then_some(())
                    .ok_or(format!(
                        "ac {} pr {} gain {} bars {}",
                        s.get_ac_visible(),
                        s.get_pr_visible(),
                        s.get_ac_gain_text(),
                        s.get_pr_bar_labels().row_count()
                    ))
            }),
        ),
        DoC(
            "audio clip editor: Resample",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    RESAMPLE_BEFORE.set((c.project().tracks.len(), c.ac_clip().map_or(0, |k| k.id.0)));
                    if c.clip_render.dir_override.is_none() {
                        c.clip_render.dir_override = Some(run_dir().join("renders"));
                    }
                }
                a.global::<Studio>().invoke_ac_resample();
            }),
        ),
        Check(
            "Resample: the clip rendered to a new '(Bounce)' track below, the source disabled, one undo step",
            Box::new(|c, _| {
                let (tracks, clip) = RESAMPLE_BEFORE.get();
                let p = c.project();
                let (ti, ci) = p.find_clip(ClipId(clip)).ok_or("source clip gone")?;
                let below = p.tracks.get(ti + 1).ok_or("no track below")?;
                let src = &p.tracks[ti].clips[ci];
                let ok = p.tracks.len() == tracks + 1
                    && below.name.ends_with("(Bounce)")
                    && below.clips.len() == 1
                    && below.clips[0].start == src.start
                    && src.disabled
                    && c.doc.undo_label() == Some("Bounce to New Track");
                ok.then_some(()).ok_or(format!(
                    "{} tracks (was {tracks}); below {:?} with {} clips; source disabled {}; undo {:?}; status {:?}",
                    p.tracks.len(),
                    below.name,
                    below.clips.len(),
                    src.disabled,
                    c.doc.undo_label(),
                    c.status_message()
                ))
            }),
        ),
        DoC(
            "Resample: undo, then open the source clip again",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                c.select_clip(Some(ClipId(RESAMPLE_BEFORE.get().1)));
                c.set_bottom_tab(BottomTab::Clip);
            }),
        ),
        Check(
            "Resample undone in one step: tracks as before, the source plays again",
            Box::new(|c, _| {
                let (tracks, clip) = RESAMPLE_BEFORE.get();
                let enabled = c.project().clip(ClipId(clip)).is_some_and(|k| !k.disabled);
                (c.project().tracks.len() == tracks && enabled && c.ac_clip().map(|k| k.id.0) == Some(clip))
                    .then_some(())
                    .ok_or(format!("{} tracks (was {tracks}); enabled {enabled}", c.project().tracks.len()))
            }),
        ),
        Check(
            "audio clip editor draws the clip waveform across the clip",
            Box::new(|c, _| {
                let sc = c.pr_scene(1.0, &[]).ok_or("no clip editor scene")?;
                let mut dl = crate::gpu::DrawList::default();
                crate::clip_editor::pianoroll::build(&mut dl, &sc);
                let (x0, x1) = (sc.view.x_of(sc.range.0), sc.view.x_of(sc.range.1).min(sc.view.w));
                let span = dl.waves.iter().map(|w| w.rect[2]).sum::<f32>();
                (dl.waves.len() == 1 && (span - (x1 - x0)).abs() <= 1.0).then_some(()).ok_or(format!(
                    "waves {} span {span} want {}",
                    dl.waves.len(),
                    x1 - x0
                ))
            }),
        ),
        Check(
            "clip editor ruler: bar numbers start at 1 and step by the ruler's label step",
            Box::new(|c, a| {
                let labels = a.global::<Studio>().get_pr_bar_labels();
                let step = c.pr_steps().label_bars;
                let nums: Vec<i64> =
                    (0..labels.row_count()).filter_map(|i| labels.row_data(i)).filter_map(|l| l.text.parse().ok()).collect();
                (nums.first() == Some(&1) && nums.windows(2).all(|w| w[1] - w[0] == step))
                    .then_some(())
                    .ok_or(format!("step {step} labels {nums:?}"))
            }),
        ),
        Check(
            "clip editor ruler: the editor's grid draws bar lines, and beat lines while the step is below a bar",
            Box::new(|c, _| {
                let sc = c.pr_scene(1.0, &[]).ok_or("no clip editor scene")?;
                let mut dl = crate::gpu::DrawList::default();
                crate::clip_editor::pianoroll::build(&mut dl, &sc);
                let alphas: Vec<f32> = dl.base.iter().filter(|r| r.rect[3] > 20.0 && r.rect[2] <= 1.01).map(|r| r.color[3]).collect();
                let bar = alphas.iter().filter(|a| (**a - 0.06).abs() < 1e-4).count();
                let beat = alphas.iter().filter(|a| (**a - 0.038).abs() < 1e-4).count();
                (bar > 0 && (beat > 0 || sc.steps.tick_beats >= sc.beats_per_bar))
                    .then_some(())
                    .ok_or(format!("bar lines {bar} beat lines {beat} of {}", alphas.len()))
            }),
        ),
        // ---- warp (SAIN-38): Speed / Warp / Mode menus, Original BPM drag, a warp marker ----
        DoC(
            "warp: Warp menu -> On",
            Box::new(|a, ctl| {
                ctl.borrow_mut().clip_menu_open(1);
                a.global::<Studio>().invoke_clip_menu_pick(0);
            }),
        ),
        Check(
            "warp on at the project tempo: same length, Mode enabled",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let w = &clip.warp;
                let plain = c
                    .project()
                    .seconds_to_ticks(clip.source_length as f64 / c.project().asset(clip.asset).map_or(48_000.0, |x| x.sample_rate));
                let len = c.project().clip_length_ticks(clip);
                (w.enabled
                    && w.original_bpm == c.project().transport.bpm
                    && (len - plain).abs() <= 1
                    && s.get_ac_warped()
                    && s.get_ac_speed_text() == "1x"
                    && c.doc.undo_label() == Some("Set clip warp mode"))
                .then_some(())
                .ok_or(format!("warp {w:?} len {len} vs {plain} speed {}", s.get_ac_speed_text()))
            }),
        ),
        DoC(
            "warp: Speed menu -> 2x",
            Box::new(|a, ctl| {
                ctl.borrow_mut().clip_menu_open(0);
                a.global::<Studio>().invoke_clip_menu_pick(5);
            }),
        ),
        Check(
            "double speed halves the clip",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let plain = c
                    .project()
                    .seconds_to_ticks(clip.source_length as f64 / c.project().asset(clip.asset).map_or(48_000.0, |x| x.sample_rate));
                let len = c.project().clip_length_ticks(clip);
                let s = a.global::<Studio>();
                ((len - plain / 2).abs() <= 1 && s.get_ac_speed_text() == "2x" && c.doc.undo_label() == Some("Set clip speed"))
                    .then_some(())
                    .ok_or(format!("len {len} vs {plain} speed {}", s.get_ac_speed_text()))
            }),
        ),
        DoC(
            "warp: Mode menu -> Drums",
            Box::new(|a, ctl| {
                ctl.borrow_mut().clip_menu_open(2);
                a.global::<Studio>().invoke_clip_menu_pick(1);
            }),
        ),
        Check(
            "mode Drums",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                (clip.warp.mode == dstudio_core::WarpMode::Drums && a.global::<Studio>().get_ac_mode_text() == "Drums" && c.pr.menu == -1)
                    .then_some(())
                    .ok_or(format!("mode {:?}", clip.warp.mode))
            }),
        ),
        Do(
            "warp: drag Original BPM right 20 pt",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_ac_bpm_drag(0, 0.0, 0.0);
                s.invoke_ac_bpm_drag(1, 10.0, 0.0);
                s.invoke_ac_bpm_drag(1, 20.0, 0.0);
                s.invoke_ac_bpm_drag(2, 20.0, 0.0);
            }),
        ),
        Check(
            "original BPM +20, one undo step",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let want = c.project().transport.bpm + 20.0;
                (clip.warp.original_bpm == want
                    && a.global::<Studio>().get_ac_bpm_text() == format!("{}", want.round())
                    && c.doc.undo_label() == Some("Set original BPM"))
                .then_some(())
                .ok_or(format!("bpm {} label {:?}", clip.warp.original_bpm, c.doc.undo_label()))
            }),
        ),
        Check(
            "a warped clip without markers shows two, at its start and its end",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let beats = c.ac_marker_beats();
                let len = c.project().clip_length_ticks(clip) as f64 / PPQ as f64;
                (clip.warp.markers.is_empty() && beats.len() == 2 && beats[0].abs() < 1e-6 && (beats[1] - len).abs() < 1e-3)
                    .then_some(())
                    .ok_or(format!("markers {:?} beats {beats:?} len {len}", clip.warp.markers))
            }),
        ),
        DoC(
            "warp: single click in the marker row at beat 1 (changes nothing)",
            Box::new(|_, ctl| {
                let x = ctl.borrow().pr_view().x_of(1.0);
                let mut c = ctl.borrow_mut();
                c.pr.ac_last_down = None;
                c.pr_pointer(0, x, MARKER_Y, false, true, false);
                c.pr_pointer(2, x, MARKER_Y, false, true, false);
            }),
        ),
        Check(
            "a click adds no marker",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                (clip.warp.markers.is_empty() && c.doc.undo_label() == Some("Set original BPM")).then_some(()).ok_or(format!(
                    "markers {:?} undo {:?}",
                    clip.warp.markers,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "warp: double-click the marker row at beat 1 (add a warp marker)",
            Box::new(|_, ctl| {
                let x = ctl.borrow().pr_view().x_of(1.0);
                let mut c = ctl.borrow_mut();
                c.pr.ac_last_down = None;
                for _ in 0..2 {
                    c.pr_pointer(0, x, MARKER_Y, false, true, false);
                    c.pr_pointer(2, x, MARKER_Y, false, true, false);
                }
            }),
        ),
        Check(
            "warp marker added, with the clip's start and end anchors",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let beats = c.ac_marker_beats();
                (clip.warp.markers.len() == 3
                    && beats.len() == 3
                    && beats[0].abs() < 1e-6
                    && (beats[1] - 1.0).abs() < 0.05
                    && c.doc.undo_label() == Some("Add warp marker"))
                .then_some(())
                .ok_or(format!("markers {:?} beats {beats:?}", clip.warp.markers))
            }),
        ),
        DoC(
            "warp: hover the marker, then click it without dragging",
            Box::new(move |_, ctl| {
                let x = ctl.borrow().pr_view().x_of(1.0);
                let mut c = ctl.borrow_mut();
                c.pr.ac_last_down = None;
                c.pr_pointer(3, x + 2.0, MARKER_Y, false, false, false);
                hover_ok.set(c.ac_marker_hover() == Some(1));
                c.pr_pointer(0, x, MARKER_Y, false, false, false);
                c.pr_pointer(2, x, MARKER_Y, false, false, false);
                c.pr_pointer(4, 0.0, 0.0, false, false, false);
            }),
        ),
        Check(
            "hover lit the marker; the click kept it",
            Box::new(move |c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                (hover_ok2.get()
                    && c.ac_marker_hover().is_none()
                    && clip.warp.markers.len() == 3
                    && c.doc.undo_label() == Some("Add warp marker"))
                .then_some(())
                .ok_or(format!("hover {} markers {:?} undo {:?}", hover_ok2.get(), clip.warp.markers, c.doc.undo_label()))
            }),
        ),
        DoC(
            "warp: double-click the marker (remove it)",
            Box::new(|_, ctl| {
                let x = ctl.borrow().pr_view().x_of(1.0);
                let mut c = ctl.borrow_mut();
                c.pr.ac_last_down = None;
                for _ in 0..2 {
                    c.pr_pointer(0, x, MARKER_Y, false, false, false);
                    c.pr_pointer(2, x, MARKER_Y, false, false, false);
                }
            }),
        ),
        Check(
            "double-click removed the marker",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                (clip.warp.markers.len() == 2 && c.doc.undo_label() == Some("Remove warp marker")).then_some(()).ok_or(format!(
                    "markers {:?} undo {:?}",
                    clip.warp.markers,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "warp: undo, then right-click the marker (remove it)",
            Box::new(|_, ctl| {
                ctl.borrow_mut().undo();
                let x = ctl.borrow().pr_view().x_of(1.0);
                ctl.borrow_mut().ac_context(x, MARKER_Y, 0.0, 0.0, (1440.0, 820.0));
            }),
        ),
        Check(
            "right-click removed the marker",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                (clip.warp.markers.len() == 2 && c.doc.undo_label() == Some("Remove warp marker")).then_some(()).ok_or(format!(
                    "markers {:?} undo {:?}",
                    clip.warp.markers,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC("warp: undo the removal", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        Check(
            "the marker is back at beat 1",
            Box::new(|c, _| {
                let beats = c.ac_marker_beats();
                (beats.len() == 3 && (beats[1] - 1.0).abs() < 0.05 && c.doc.undo_label() == Some("Add warp marker"))
                    .then_some(())
                    .ok_or(format!("beats {beats:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "warp: right-click the lane between transients, Insert Transient",
            Box::new(move |_, ctl| {
                // The middle of the widest gap between transients inside the clip's window.
                let end = ctl.borrow().ac_marker_beats().last().copied().unwrap_or(2.0);
                let mut beats = ctl.borrow().ac_transient_beats();
                beats.extend([0.0, end]);
                beats.retain(|b| (0.0..=end).contains(b));
                beats.sort_by(f64::total_cmp);
                let beat = beats.windows(2).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0]))).map_or(2.0, |w| 0.5 * (w[0] + w[1]));
                gap_beat.set(beat);
                let x = ctl.borrow().pr_view().x_of(beat);
                let mut c = ctl.borrow_mut();
                c.ac_context(x, 90.0, 0.0, 0.0, (1440.0, 820.0));
                c.menu_activate(0);
            }),
        ),
        Check(
            "Insert Transient added one",
            Box::new(|c, _| {
                (c.doc.undo_label() == Some("Add transient") && !c.menu.open).then_some(()).ok_or(format!(
                    "undo {:?} menu open {}",
                    c.doc.undo_label(),
                    c.menu.open
                ))
            }),
        ),
        DoC(
            "warp: hover the new transient tick, then right-click it, Delete Transient",
            Box::new(move |_, ctl| {
                let x = ctl.borrow().pr_view().x_of(gap_beat2.get());
                let mut c = ctl.borrow_mut();
                c.pr_pointer(3, x, MARKER_Y, false, false, false);
                ghost_ok.set(c.ac_ghost_beat().is_some_and(|b| (b - gap_beat2.get()).abs() < 0.05));
                c.ac_context(x, MARKER_Y, 0.0, 0.0, (1440.0, 820.0));
                c.menu_activate(1);
            }),
        ),
        Check(
            "a ghost marker showed and Delete Transient removed it",
            Box::new(move |c, _| {
                (ghost_ok2.get() && c.doc.undo_label() == Some("Remove transient")).then_some(()).ok_or(format!(
                    "ghost {} undo {:?}",
                    ghost_ok2.get(),
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "warp: undo both transient edits",
            Box::new(|_, ctl| {
                for _ in 0..2 {
                    let label = ctl.borrow().doc.undo_label().map(str::to_owned);
                    if matches!(label.as_deref(), Some("Add transient" | "Remove transient")) {
                        ctl.borrow_mut().undo();
                    }
                }
            }),
        ),
        Check(
            "the clip editor waveform bends at the warp marker",
            Box::new(|c, _| {
                let sc = c.pr_scene(1.0, &[]).ok_or("no clip editor scene")?;
                let segs = sc.wave.as_ref().map(|w| w.1.clone()).unwrap_or_default();
                let marker = c.ac_marker_beats().get(1).copied().unwrap_or(f64::NAN);
                let mut dl = crate::gpu::DrawList::default();
                crate::clip_editor::pianoroll::build(&mut dl, &sc);
                let lanes = sc.wave.as_ref().map_or(0, |w| w.0.channels as usize);
                (segs.len() == 2
                    && dl.waves.len() == 2 * lanes
                    && (segs[0].beats.1 - marker).abs() < 1e-6
                    && dl.waves[0].rect[0] + dl.waves[0].rect[2] == dl.waves[1].rect[0])
                    .then_some(())
                    .ok_or(format!("segs {segs:?} marker {marker} waves {}", dl.waves.len()))
            }),
        ),
        Check(
            "a mono clip keeps one lane",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let lanes = c.clip_wave(clip).map_or(0, |l| l.0.channels);
                (c.project().asset(clip.asset).is_some_and(|a| a.channels == 1) && lanes == 1).then_some(()).ok_or(format!("lanes {lanes}"))
            }),
        ),
        DoC(
            "open the demo's stereo noise clip in the Clip tab",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let p = c.project();
                let id =
                    p.tracks.iter().flat_map(|t| &t.clips).find(|cl| p.asset(cl.asset).is_some_and(|a| a.channels == 2)).map(|cl| cl.id);
                c.select_clip(id);
                c.set_bottom_tab(BottomTab::Clip);
            }),
        ),
        Check(
            "a stereo clip draws a waveform per channel in the editor and the timeline: left above right",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let stereo = c.project().asset(clip.asset).is_some_and(|a| a.channels == 2);
                let (slot, _) = c.clip_wave(clip).ok_or("no waveform")?;
                let (mut editor, mut lanes) = (crate::gpu::DrawList::default(), crate::gpu::DrawList::default());
                crate::clip_editor::pianoroll::build(&mut editor, &c.pr_scene(1.0, &[]).ok_or("no clip editor scene")?);
                crate::timeline::build(&mut lanes, &c.scene(1.0));
                let tops = |dl: &crate::gpu::DrawList| -> Vec<Option<f32>> {
                    slot.lanes().map(|s| dl.waves.iter().find(|w| w.src[0] == s.base).map(|w| w.rect[1])).collect()
                };
                let below = |t: &[Option<f32>]| matches!(t, [Some(l), Some(r)] if l < r);
                let (editor, lanes) = (tops(&editor), tops(&lanes));
                (stereo && below(&editor) && below(&lanes))
                    .then_some(())
                    .ok_or(format!("stereo {stereo} editor {editor:?} timeline {lanes:?}"))
            }),
        ),
        DoC(
            "back to clip 1 in the Clip tab",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let id = c.project().tracks[0].clips.first().map(|cl| cl.id);
                c.select_clip(id);
                c.set_bottom_tab(BottomTab::Clip);
                c.update_ui(a);
            }),
        ),
        DoC(
            "look at the clip editor's waveform on the screen",
            Box::new(|a, ctl| {
                ctl.borrow_mut().update_ui(a);
                let shot = Shot::take(a);
                let c = ctl.borrow();
                let mut dl = crate::gpu::DrawList::default();
                if let Some(sc) = c.pr_scene(1.0, &[]) {
                    crate::clip_editor::pianoroll::build(&mut dl, &sc);
                }
                // Columns across the clip with the wave's colour just under its centre line.
                let (Some(shot), Some(w)) = (shot, dl.waves.first()) else { return };
                let (ox, oy) = pr_origin();
                let y = oy + w.rect[1] + w.rect[3] / 2.0 + 3.0;
                let drawn = |x: f32| {
                    let near = |seen: u8, want: f32| (f32::from(seen) / 255.0 - want * w.color[3]).abs() < 0.12;
                    shot.at(x, y).is_some_and(|p| (0..3).all(|i| near(p[i], w.color[i])))
                };
                WAVE_COLUMNS.set((0..60).filter(|i| drawn(ox + w.rect[0] + w.rect[2] * (*i as f32 + 0.5) / 60.0)).count());
            }),
        ),
        Check(
            "the clip editor's waveform is on the screen, without a fade too",
            Box::new(|_, _| {
                let n = WAVE_COLUMNS.get();
                (n >= 5).then_some(()).ok_or(format!("{n} of 60 columns show it"))
            }),
        ),
        DoC(
            "warp: Shift-drag the marker half a beat right (slide the audio)",
            Box::new(|_, ctl| {
                let (x0, x1) = {
                    let c = ctl.borrow();
                    let v = c.pr_view();
                    (v.x_of(1.0), v.x_of(1.5))
                };
                let mut c = ctl.borrow_mut();
                c.pr.ac_last_down = None;
                c.pr_pointer(0, x0, MARKER_Y, true, false, false);
                c.pr_pointer(1, x1, MARKER_Y, false, false, false);
                c.pr_pointer(2, x1, MARKER_Y, true, false, false);
            }),
        ),
        Check(
            "slid: the marker stays at beat 1 and pins audio half a beat later",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let beats = c.ac_marker_beats();
                let rate = c.project().asset(clip.asset).unwrap().sample_rate;
                let per_beat = rate * 60.0 / clip.warp.original_bpm * clip.warp.speed;
                let src = clip.warp.markers.get(1).map_or(0.0, |m| m.source as f64);
                let want = clip.source_offset as f64 + 1.5 * per_beat;
                ((beats.get(1).copied().unwrap_or(f64::NAN) - 1.0).abs() < 0.05
                    && (src - want).abs() < 0.02 * per_beat
                    && c.doc.undo_label() == Some("Move warp marker"))
                .then_some(())
                .ok_or(format!("beats {beats:?} source {src} want {want} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "warp: three transients, Cmd-drag the middle one a point right in the marker row",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(clip) = c.ac_clip().cloned() else { return };
                let rate = c.project().asset(clip.asset).unwrap().sample_rate;
                let per_beat = rate * 60.0 / clip.warp.original_bpm * clip.warp.speed;
                let at = |b: f64| (clip.source_offset as f64 + b * per_beat) as u64;
                let warp = dstudio_core::ClipWarp { transients_added: vec![at(2.25), at(2.5), at(2.75)], ..clip.warp.clone() };
                c.execute(dstudio_core::Command::SetClipWarp { clip: clip.id, warp, label: "Add transient".into() });
                drop(c);
                let x = ctl.borrow().ac_transient_beats().get(1).map(|&b| ctl.borrow().pr_view().x_of(b)).unwrap_or(0.0);
                let mut c = ctl.borrow_mut();
                c.pr.ac_last_down = None;
                c.pr_pointer(0, x, MARKER_Y, false, false, true);
                c.pr_pointer(1, x + 1.0, MARKER_Y, false, false, true);
                c.pr_pointer(2, x + 1.0, MARKER_Y, false, false, true);
            }),
        ),
        Check(
            "Add warp markers at transients: the transient and both neighbours, where they play",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let marks = c.ac_marker_beats();
                let tr = c.ac_transient_beats();
                let pinned = tr.iter().filter(|t| marks.iter().any(|m| (m - *t).abs() < 1e-6)).count();
                (clip.warp.markers.len() == 6 && pinned == 3 && c.doc.undo_label() == Some("Add warp marker at transient"))
                    .then_some(())
                    .ok_or(format!("markers {marks:?} transients {tr:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "warp: undo, then press the first transient and drag a quarter beat right in one gesture",
            Box::new(move |_, ctl| {
                ctl.borrow_mut().undo();
                let b = ctl.borrow().ac_transient_beats().first().copied().unwrap_or(0.0);
                press_beat.set(b);
                let (x0, x1) = {
                    let c = ctl.borrow();
                    let v = c.pr_view();
                    (v.x_of(b), v.x_of(b + 0.25))
                };
                let mut c = ctl.borrow_mut();
                c.pr.ac_last_down = None;
                c.pr_pointer(0, x0, MARKER_Y, false, false, false);
                c.pr_pointer(1, x1, MARKER_Y, false, false, false);
                c.pr_pointer(2, x1, MARKER_Y, false, false, false);
            }),
        ),
        Check(
            "the press pinned the transient and the drag moved its marker: one undo step",
            Box::new(move |c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let marks = c.ac_marker_beats();
                let tr = c.ac_transient_beats();
                let pinned = tr.first().is_some_and(|t| marks.iter().any(|m| (m - t).abs() < 1e-6));
                let want = press_beat2.get() + 0.25;
                (clip.warp.markers.len() == 4
                    && pinned
                    && (tr[0] - want).abs() < 0.02
                    && c.doc.undo_label() == Some("Add warp marker at transient"))
                .then_some(())
                .ok_or(format!("markers {marks:?} transients {tr:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC("warp: undo once", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        Check(
            "one undo removes the placed and dragged marker",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                (clip.warp.markers.len() == 3).then_some(()).ok_or(format!("markers {:?}", clip.warp.markers))
            }),
        ),
        DoC("warp: undo the transients", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        DoC(
            "warp: Warp menu -> Off",
            Box::new(|a, ctl| {
                ctl.borrow_mut().clip_menu_open(1);
                a.global::<Studio>().invoke_clip_menu_pick(1);
            }),
        ),
        Check(
            "warp off resets the speed and plays 1:1; Mode disabled",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let plain = c
                    .project()
                    .seconds_to_ticks(clip.source_length as f64 / c.project().asset(clip.asset).map_or(48_000.0, |x| x.sample_rate));
                let s = a.global::<Studio>();
                (!clip.warp.enabled
                    && clip.warp.speed == 1.0
                    && c.project().clip_length_ticks(clip) == plain
                    && !s.get_ac_warped()
                    && c.doc.undo_label() == Some("Reset clip speed"))
                .then_some(())
                .ok_or(format!("warp {:?}", clip.warp))
            }),
        ),
        DoC("warp: Mode menu stays closed with warp off", Box::new(|_, ctl| ctl.borrow_mut().clip_menu_open(2))),
        Check("mode menu closed", Box::new(|c, _| (c.pr.menu == -1).then_some(()).ok_or(format!("menu {}", c.pr.menu)))),
        Do(
            "Cmd+Z x7 (back to the unwarped clip)",
            Box::new(|a| {
                for _ in 0..7 {
                    key(a, "z", true, false);
                }
            }),
        ),
        Check(
            "warp undone",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                clip.warp.is_default().then_some(()).ok_or(format!("warp {:?}", clip.warp))
            }),
        ),
        DoC("reverse: toolbar Reverse -> On", Box::new(|_, ctl| ctl.borrow_mut().ac_reverse_toggle())),
        Check(
            "reversed: toolbar On, the engine's reversed copy exists and the editor draws it, one undo step",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let rev = c.clip_engine_asset(clip).ok_or("no reversed copy")?;
                let slot = c.clip_wave(clip).map(|w| w.0.base);
                (clip.warp.reverse
                    && a.global::<Studio>().get_ac_reversed()
                    && slot == c.peaks.slot(rev).map(|s| s.base)
                    && c.doc.undo_label() == Some("Toggle clip reverse"))
                .then_some(())
                .ok_or(format!(
                    "reverse {} ui {} slot {slot:?} undo {:?}",
                    clip.warp.reverse,
                    a.global::<Studio>().get_ac_reversed(),
                    c.doc.undo_label()
                ))
            }),
        ),
        Do(
            "reversed: drag clip 1 left edge right by 1 beat",
            Box::new(move |a| drag(a, bx(9.0) + 1.5, track0_y() + 40.0, bx(10.0) + 1.5, track0_y() + 40.0)),
        ),
        Check(
            "reversed left trim cuts the window's end: start 10, offset still 0.5 s, 4 beats",
            Box::new(|c, _| {
                let p = c.project();
                let cl = &p.tracks[0].clips[0];
                let a = p.asset(cl.asset).unwrap();
                let off_s = cl.source_offset as f64 / a.sample_rate;
                let beats = p.clip_length_ticks(cl) as f64 / PPQ as f64;
                ((cl.start as f64 / PPQ as f64 - 10.0).abs() < 1e-6 && (off_s - 0.5).abs() < 1e-3 && (beats - 4.0).abs() < 0.01)
                    .then_some(())
                    .ok_or(format!("start {} off {off_s}s len {beats}", cl.start))
            }),
        ),
        DoC(
            "reverse: undo the trim and the toggle",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                c.undo();
            }),
        ),
        Check(
            "reverse undone",
            Box::new(|c, a| {
                let cl = &c.project().tracks[0].clips[0];
                (!cl.warp.reverse && !a.global::<Studio>().get_ac_reversed() && cl.start == 9 * PPQ)
                    .then_some(())
                    .ok_or(format!("reverse {} start {}", cl.warp.reverse, cl.start))
            }),
        ),
        DoC(
            "transpose: drag the Semitones value 50 pt right",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.ac_pitch_drag(crate::clip_editor::warpedit::AcEdit::Transpose, 0, 0.0, 0.0);
                c.ac_pitch_drag(crate::clip_editor::warpedit::AcEdit::Transpose, 1, 20.0, 0.0);
                c.ac_pitch_drag(crate::clip_editor::warpedit::AcEdit::Transpose, 1, 50.0, 0.0);
                c.ac_pitch_drag(crate::clip_editor::warpedit::AcEdit::Transpose, 2, 50.0, 0.0);
            }),
        ),
        Check(
            "transpose +12 with warp off: an octave up, half as long, one undo step",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let plain = dstudio_core::Clip { warp: dstudio_core::ClipWarp::default(), ..clip.clone() };
                let (len, full) = (c.project().clip_length_ticks(clip), c.project().clip_length_ticks(&plain));
                (clip.warp.transpose == 12
                    && s.get_ac_transpose_text() == "+12"
                    && s.get_ac_transpose_enabled()
                    && len * 2 == full
                    && c.doc.undo_label() == Some("Adjust clip pitch"))
                .then_some(())
                .ok_or(format!(
                    "transpose {} text {} len {len} of {full} undo {:?}",
                    clip.warp.transpose,
                    s.get_ac_transpose_text(),
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "transpose: Re-pitch disables it",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(clip) = c.ac_clip().cloned() else { return };
                let warp = dstudio_core::ClipWarp {
                    enabled: true,
                    mode: dstudio_core::WarpMode::Repitch,
                    original_bpm: 60.0,
                    ..clip.warp.clone()
                };
                c.execute(dstudio_core::Command::SetClipWarp { clip: clip.id, warp, label: "Set clip mode".into() });
            }),
        ),
        Check(
            "Re-pitch: Transpose greyed, shows the tempo ratio (+12 st at 120 over 60 BPM)",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (!s.get_ac_transpose_enabled() && s.get_ac_transpose_text() == "+12").then_some(()).ok_or(format!(
                    "enabled {} text {}",
                    s.get_ac_transpose_enabled(),
                    s.get_ac_transpose_text()
                ))
            }),
        ),
        DoC(
            "transpose: undo twice",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                c.undo();
            }),
        ),
        Check(
            "transpose undone",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                (clip.warp.is_default() && a.global::<Studio>().get_ac_transpose_text() == "0")
                    .then_some(())
                    .ok_or(format!("warp {:?}", clip.warp))
            }),
        ),
        Do(
            "audio loop: click the footer Loop switch",
            Box::new(|a| click(a, pr_origin().0 + 202.0 + 10.0, bottom_end() - 54.5 + 13.0 + 7.0)),
        ),
        Check(
            "Loop on over the whole content: same length, one \"Clip Loop\" step, footer Loop on",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let content = c.project().content_length_ticks(clip);
                let l = clip.clip_loop.ok_or("no loop")?;
                (l.on
                    && l.start == 0
                    && l.end == content
                    && l.length == content
                    && c.project().clip_length_ticks(clip) == content
                    && c.doc.undo_label() == Some("Clip Loop")
                    && a.global::<Studio>().get_pr_loop_on())
                .then_some(())
                .ok_or(format!("{l:?} content {content} {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "audio loop: loop the second quarter of the content",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(clip) = c.ac_clip().cloned() else { return };
                let content = c.project().content_length_ticks(&clip);
                let l = dstudio_core::model::AudioLoop { on: true, start: content / 4, end: content / 2, length: content };
                c.execute(dstudio_core::Command::SetClipLoop { clip: clip.id, clip_loop: Some(l) });
            }),
        ),
        DoC(
            "audio loop: drag the loop bar's end from half to three quarters of the content",
            Box::new(|a, ctl| {
                AUDIO_LOOP_HISTORY.with(|h| h.set(ctl.borrow().doc.history_labels().len()));
                let (x0, x1) = {
                    let c = ctl.borrow();
                    let Some(clip) = c.ac_clip() else { return };
                    let content = c.project().content_length_ticks(clip) as f64 / PPQ as f64;
                    let v = c.pr_view();
                    (pr_origin().0 + v.x_of(content / 2.0), pr_origin().0 + v.x_of(content * 0.75))
                };
                let y = pr_origin().1 + 20.5;
                drag(a, x0, y, x1, y);
            }),
        ),
        Check(
            "the loop ends near three quarters (on the snap step), its start kept, one \"Clip Loop\" step",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let content = c.project().content_length_ticks(clip);
                let l = clip.clip_loop.ok_or("no loop")?;
                let g = c.pr_snap_ticks(&c.pr_view());
                (l.on
                    && l.start == content / 4
                    && (l.end - content * 3 / 4).abs() <= g
                    && (l.end % g == 0 || l.end == content)
                    && c.doc.undo_label() == Some("Clip Loop"))
                .then_some(())
                .ok_or(format!("{l:?} content {content}"))
            }),
        ),
        DoC(
            "audio loop: drag the middle of the loop bar right by an eighth of the content",
            Box::new(|a, ctl| {
                let (x0, x1) = {
                    let c = ctl.borrow();
                    let Some(l) = c.ac_clip().and_then(|clip| clip.clip_loop) else { return };
                    let content = c.ac_clip().map_or(0, |clip| c.project().content_length_ticks(clip)) as f64 / PPQ as f64;
                    let v = c.pr_view();
                    let mid = (l.start + l.end) as f64 / 2.0 / PPQ as f64;
                    (pr_origin().0 + v.x_of(mid), pr_origin().0 + v.x_of(mid + content / 8.0))
                };
                let y = pr_origin().1 + 20.5;
                drag(a, x0, y, x1, y);
            }),
        ),
        Check(
            "the whole loop moved later on the grid, length kept, inside the content",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let content = c.project().content_length_ticks(clip);
                let l = clip.clip_loop.ok_or("no loop")?;
                let d = l.start - content / 4;
                let g = c.pr_snap_ticks(&c.pr_view());
                (d > 0
                    && (d % g == 0 || l.end == content)
                    && (d - content / 8).abs() <= g
                    && (l.end - l.start - (content * 3 / 4 - content / 4)).abs() <= g
                    && l.end <= content)
                    .then_some(())
                    .ok_or(format!("{l:?} content {content}"))
            }),
        ),
        DoC(
            "audio loop: drag the footer Position value up 16 pt (two beats later)",
            Box::new(|a, ctl| {
                let mem = ctl.borrow().ac_clip().and_then(|clip| clip.clip_loop).map_or(0, |l| l.start);
                AUDIO_LOOP_START.with(|m| m.set(mem));
                let (x, y) = (pr_origin().0 + 216.5 + 8.0, bottom_end() - 54.5 + 30.0 + 7.0);
                drag(a, x, y, x, y - 16.0);
            }),
        ),
        Check(
            "Position moved the loop two beats later (or to the content's end), length kept, one step",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let content = c.project().content_length_ticks(clip);
                let l = clip.clip_loop.ok_or("no loop")?;
                let (before, len) = (AUDIO_LOOP_START.with(|m| m.get()), l.end - l.start);
                let want = (before + 2 * PPQ).min(content - len);
                let tpb = c.project().ticks_per_bar();
                (l.start == want
                    && a.global::<Studio>().get_pr_position_text() == crate::clip_editor::pianoroll::fmt_pos(want, tpb)
                    && c.doc.undo_label() == Some("Clip Loop"))
                .then_some(())
                .ok_or(format!("{l:?} want start {want} content {content}"))
            }),
        ),
        DoC(
            "audio loop: undo the bar and Position drags",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                while c.doc.history_labels().len() > AUDIO_LOOP_HISTORY.with(|h| h.get()) {
                    c.undo();
                }
            }),
        ),
        Check(
            "audio loop back on the second quarter",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let content = c.project().content_length_ticks(clip);
                let l = clip.clip_loop.ok_or("no loop")?;
                (l.start == content / 4 && l.end == content / 2).then_some(()).ok_or(format!("{l:?}"))
            }),
        ),
        DoC(
            "audio loop: drag the clip's right edge out to twice its content",
            Box::new(move |a, ctl| {
                let (x0, x1, y) = {
                    let c = ctl.borrow();
                    let Some(clip) = c.ac_clip() else { return };
                    let (s, content) = (clip.start as f64 / PPQ as f64, c.project().content_length_ticks(clip) as f64 / PPQ as f64);
                    (
                        lane_x() + c.view.x_of(s + content),
                        lane_x() + c.view.x_of(s + 2.0 * content),
                        track0_y() + 40.0 - c.view.scroll_y as f32,
                    )
                };
                drag(a, x0 - 2.0, y, x1 - 2.0, y);
            }),
        ),
        Check(
            "the clip loops out to about twice its content in one step; waveform and footer follow",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let content = c.project().content_length_ticks(clip);
                let len = c.project().clip_length_ticks(clip);
                let i = c.clip_ids.iter().position(|&id| id == clip.id).ok_or("clip not drawn")?;
                let segs = crate::peaks::wave_segments(c.project(), clip, c.rate);
                let last = segs.last().map_or(0.0, |s| s.beats.1);
                let s = a.global::<Studio>();
                let tpb = c.project().ticks_per_bar();
                let ok = (len - 2 * content).abs() <= PPQ / 2
                    && clip.clip_loop.is_some_and(|l| l.on && l.length == len)
                    && c.doc.undo_label() == Some("Clip Loop")
                    && (c.clip_vis[i].len_beats - len as f64 / PPQ as f64).abs() < 1e-6
                    && (last - len as f64 / PPQ as f64).abs() < 1e-6
                    && segs.len() > 2
                    && s.get_pr_position_text() == crate::clip_editor::pianoroll::fmt_pos(content / 4, tpb)
                    && s.get_pr_length_text() == crate::clip_editor::pianoroll::fmt_len(content / 2 - content / 4, tpb);
                ok.then_some(()).ok_or(format!(
                    "len {len} of {content}, {} pieces to {last}, pos {} length {} {:?}",
                    segs.len(),
                    s.get_pr_position_text(),
                    s.get_pr_length_text(),
                    c.doc.undo_label()
                ))
            }),
        ),
        Do("audio loop: click the Loop switch off", Box::new(|a| click(a, pr_origin().0 + 202.0 + 10.0, bottom_end() - 54.5 + 13.0 + 7.0))),
        Check(
            "Loop off: the source window plays once; the range and looped length are kept",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let content = c.project().content_length_ticks(clip);
                let l = clip.clip_loop.ok_or("no loop")?;
                (!l.on
                    && l.length > content
                    && l.start == content / 4
                    && c.project().clip_length_ticks(clip) == content
                    && !a.global::<Studio>().get_pr_loop_on())
                .then_some(())
                .ok_or(format!("{l:?}"))
            }),
        ),
        DoC(
            "audio loop: undo the four loop edits",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                for _ in 0..4 {
                    c.undo();
                }
            }),
        ),
        Check(
            "audio loop undone",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                clip.clip_loop.is_none().then_some(()).ok_or(format!("{:?}", clip.clip_loop))
            }),
        ),
        DoC(
            "original BPM: double-click to type",
            Box::new(|_, ctl| ctl.borrow_mut().ac_edit_start(crate::clip_editor::warpedit::AcEdit::OriginalBpm)),
        ),
        Check(
            "Original BPM edit box open with the shown value",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_ac_edit_field() == 0 && s.get_ac_edit_text() == "120").then_some(()).ok_or(format!(
                    "field {} text {}",
                    s.get_ac_edit_field(),
                    s.get_ac_edit_text()
                ))
            }),
        ),
        DoC(
            "original BPM: type 96.5, Enter, then reopen it (shows 97) and click away",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.ac_edit_commit("96.5");
                c.ac_edit_start(crate::clip_editor::warpedit::AcEdit::OriginalBpm);
                let shown = c.ac_clip().cloned().map(|clip| c.ac_edit_initial(&clip)).unwrap_or_default();
                c.ac_edit_commit(&shown);
            }),
        ),
        Check(
            "typed BPM turns warp on at 96.5: the clip follows 120 BPM (longer), one undo step",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let p = c.project();
                let secs = clip.source_length as f64 / p.asset(clip.asset).unwrap().sample_rate;
                let beats = p.clip_length_ticks(clip) as f64 / PPQ as f64;
                (clip.warp.enabled
                    && clip.warp.original_bpm == 96.5
                    && (beats - secs * 96.5 / 60.0).abs() < 0.01
                    && a.global::<Studio>().get_ac_edit_field() == -1
                    && c.doc.undo_label() == Some("Set original BPM"))
                .then_some(())
                .ok_or(format!("warp {:?} beats {beats} undo {:?}", clip.warp, c.doc.undo_label()))
            }),
        ),
        DoC(
            "original BPM: clear the field, Enter",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.ac_edit_start(crate::clip_editor::warpedit::AcEdit::OriginalBpm);
                c.ac_edit_commit("");
            }),
        ),
        Check(
            "an empty BPM turns warp off (Clear original BPM)",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                (!clip.warp.enabled && c.doc.undo_label() == Some("Clear original BPM")).then_some(()).ok_or(format!(
                    "warp {:?} undo {:?}",
                    clip.warp,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "transpose: type -7, then nonsense, then Escape, then Enter on an edit opened for another clip",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.ac_edit_start(crate::clip_editor::warpedit::AcEdit::Transpose);
                c.ac_edit_commit("-7");
                c.ac_edit_start(crate::clip_editor::warpedit::AcEdit::Transpose);
                c.ac_edit_commit("abc");
                c.ac_edit_start(crate::clip_editor::warpedit::AcEdit::Transpose);
                c.ac_edit_cancel();
                c.ac_edit_start(crate::clip_editor::warpedit::AcEdit::Transpose);
                if let Some(e) = c.pr.ac_edit.as_mut() {
                    e.1 = dstudio_core::ClipId(u64::MAX);
                }
                c.ac_edit_commit("5");
            }),
        ),
        Check(
            "typed transpose -7 st; nonsense, Escape and another clip's edit change nothing",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let s = a.global::<Studio>();
                (clip.warp.transpose == -7
                    && s.get_ac_transpose_text() == "-7"
                    && s.get_ac_edit_field() == -1
                    && c.doc.undo_label() == Some("Set clip pitch shift"))
                .then_some(())
                .ok_or(format!(
                    "transpose {} text {} field {} undo {:?}",
                    clip.warp.transpose,
                    s.get_ac_transpose_text(),
                    s.get_ac_edit_field(),
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "cents: type 70, then drag Cents 10 pt down",
            Box::new(|_, ctl| {
                use crate::clip_editor::warpedit::AcEdit;
                let mut c = ctl.borrow_mut();
                c.ac_edit_start(AcEdit::Cents);
                c.ac_edit_commit("70");
                c.ac_pitch_drag(AcEdit::Cents, 0, 0.0, 0.0);
                c.ac_pitch_drag(AcEdit::Cents, 1, 0.0, 10.0);
                c.ac_pitch_drag(AcEdit::Cents, 2, 0.0, 10.0);
            }),
        ),
        Check(
            "cents: 70 above -7 semitones is -6 and -30, the drag makes it -40",
            Box::new(|c, a| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                let s = a.global::<Studio>();
                let shown = (s.get_ac_transpose_text().to_string(), s.get_ac_cents_text().to_string());
                ((clip.warp.transpose, clip.warp.cents) == (-6, -40) && (shown.0.as_str(), shown.1.as_str()) == ("-6", "-40"))
                    .then_some(())
                    .ok_or(format!("{:?} shown {shown:?}", (clip.warp.transpose, clip.warp.cents)))
            }),
        ),
        DoC(
            "typed values: undo five times",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                for _ in 0..5 {
                    c.undo();
                }
            }),
        ),
        Check(
            "typed values undone",
            Box::new(|c, _| {
                let clip = c.ac_clip().ok_or("no audio clip open")?;
                clip.warp.is_default().then_some(()).ok_or(format!("warp {:?}", clip.warp))
            }),
        ),
        DoC("back to the Devices tab", Box::new(|_, ctl| ctl.borrow_mut().set_bottom_tab(BottomTab::Devices))),
        Do(
            "select clip 1 and press Delete",
            Box::new(move |a| {
                click(a, bx(11.0), track0_y() + 9.0);
                key(a, Key::Delete, false, false)
            }),
        ),
        Check(
            "clip deleted (RemoveClip)",
            Box::new(|c, _| c.project().tracks[0].clips.is_empty().then_some(()).ok_or("clip still there".into())),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "undo restored the clip",
            Box::new(|c, _| (c.project().tracks[0].clips.len() == 1).then_some(()).ok_or("not restored".into())),
        ),
        Do("click 'Add track'", Box::new(|a| click(a, tracks_x() + 37.35, geo().timeline_y + 45.8))),
        Check(
            "the Add track menu offers Audio, Instrument, Sampler, Drum and Return tracks, with their keys",
            Box::new(|_, a| {
                let l = menu_labels(a);
                let items = a.global::<Studio>().get_menu_items();
                let keys: Vec<String> = (0..items.row_count()).filter_map(|i| items.row_data(i)).map(|m| m.shortcut.to_string()).collect();
                (l == ["Audio track", "Instrument track", "Sampler track", "Drum track", "Return track"] && keys[..2] == ["⌘ T", "⌘⇧ T"])
                    .then_some(())
                    .ok_or(format!("{l:?} {keys:?}"))
            }),
        ),
        Do(
            "pick 'Audio track'",
            Box::new(|a| {
                if let Some((x, y)) = menu_row_xy(a, "Audio track") {
                    click(a, x, y)
                }
            }),
        ),
        Check(
            "4 tracks, new one is Audio and selected",
            Box::new(|c, _| {
                let p = c.project();
                let t = p.tracks.last().unwrap();
                (p.tracks.len() == 4 && t.kind == TrackKind::Audio && c.selected_track == Some(t.id))
                    .then_some(())
                    .ok_or(format!("{} tracks", p.tracks.len()))
            }),
        ),
        Do("Delete (track header selected)", Box::new(|a| key(a, Key::Backspace, false, false))),
        Check(
            "track deleted (RemoveTrack)",
            Box::new(|c, _| (c.project().tracks.len() == 3).then_some(()).ok_or(format!("{} tracks", c.project().tracks.len()))),
        ),
        lanes_to_top(),
        Do("click track 1 header", Box::new(|a| click(a, tracks_x() + 37.35, track0_y() + 10.0))),
        Do(
            "drag inspector pan knob up 30 pt",
            Box::new(|a| drag(a, bottom_x() + 47.0, bottom_y() + 210.0, bottom_x() + 47.0, bottom_y() + 210.0 - 30.0)),
        ),
        Check(
            "track 1 pan moved right, readout updated",
            Box::new(|c, a| {
                let pan = c.project().tracks[0].pan;
                let txt = a.global::<Studio>().get_sel_pan_text();
                (pan > 0.2 && txt.ends_with('R')).then_some(()).ok_or(format!("pan {pan} text {txt}"))
            }),
        ),
        Do("(audio) unmute track 1 (muted by the redo step)", Box::new(|a| click(a, tracks_x() + 33.5, track0_y() + 47.0))),
        Do("(audio) click ruler at beat 9 (start of track 1 clip)", Box::new(move |a| click(a, bx(9.0), lane_y0() + 6.5))),
        Do(
            "(audio) master -40 dB, Space",
            Box::new(|a| {
                a.global::<Studio>().invoke_master_volume(crate::controller::slider_from_gain(0.01));
                key(a, " ", false, false)
            }),
        ),
        Do("wait", Box::new(|_| {})),
        Do("wait", Box::new(|_| {})),
        Do("wait", Box::new(|_| {})),
        Do("wait", Box::new(|_| {})),
        Do("wait", Box::new(|_| {})),
        Do("wait", Box::new(|_| {})),
        Check(
            "(audio) transport running: Time readout advanced, selected-track meter > 0",
            Box::new(|c, a| {
                if !c.engine.device_running() {
                    return Ok(()); // offline run: Space only shows a status message
                }
                let s = a.global::<Studio>();
                let t = s.get_time_text();
                let playing = c.engine.transport().playing;
                (playing && t.as_str() > "00:04.700" && s.get_sel_meter_l() < 0.999)
                    .then_some(())
                    .ok_or(format!("playing {playing} time {t} meter {}", s.get_sel_meter_l()))
            }),
        ),
        Do("Space (pause)", Box::new(|a| key(a, " ", false, false))),
        Check("(audio) paused", Box::new(|c, _| (!c.engine.transport().playing).then_some(()).ok_or("still playing".into()))),
        Do(
            "wheel: scroll timeline right",
            Box::new(|a| {
                let w = a.window();
                dispatch(w, WindowEvent::PointerMoved { position: lanes_point() });
                dispatch(w, WindowEvent::PointerScrolled { position: lanes_point(), delta_x: -51.0, delta_y: 0.0 });
            }),
        ),
        Check(
            "view scrolled by ~4 beats",
            Box::new(|c, _| ((c.view.start_beats - 4.0).abs() < 0.2).then_some(()).ok_or(format!("start {}", c.view.start_beats))),
        ),
        Do(
            "Cmd + wheel: zoom in around x=900",
            Box::new(|a| {
                let w = a.window();
                dispatch(w, WindowEvent::KeyPressed { text: Key::Control.into() });
                dispatch(w, WindowEvent::PointerScrolled { position: lanes_point(), delta_x: 0.0, delta_y: 50.0 });
                dispatch(w, WindowEvent::KeyReleased { text: Key::Control.into() });
            }),
        ),
        Check(
            "zoom changed px/beat, beat under the cursor kept",
            Box::new(|c, _| {
                let ppb = c.view.px_per_beat;
                let anchor = c.view.beat_at(446.35);
                let expected = 4.0 + 446.35_f64 / crate::timeline::DEFAULT_PX_PER_BEAT;
                ((ppb - crate::timeline::DEFAULT_PX_PER_BEAT).abs() > 1.0 && (anchor - expected).abs() < 0.05)
                    .then_some(())
                    .ok_or(format!("ppb {ppb} anchor {anchor} vs {expected}"))
            }),
        ),
        // ---------------- assistant panel (TEST fixture provider, no network) ----------------
        Do("click the assistant toggle", Box::new(|a| click(a, win().0 - 147.0 + 12.5, 48.0))),
        Check(
            "assistant panel open, timeline narrower, fixture provider available",
            Box::new(|c, a| {
                let w = a.get_lanes_width();
                let s = a.global::<Studio>();
                (c.assistant_open
                    && s.get_assistant_open()
                    && s.get_chat_available()
                    && (w - (win().0 - geo().timeline_x - 5.0 - 257.5 - 191.0)).abs() < 1.0)
                    .then_some(())
                    .ok_or(format!("open {} lanes width {w}", c.assistant_open))
            }),
        ),
        // ---------------- Getting started tour (src/tour.rs) ----------------
        Check(
            "Getting started card on step 1 of 4, no coach mark yet",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (s.get_tour_visible()
                    && s.get_tour_counter() == "1 of 4"
                    && !s.get_coach_visible()
                    && !c.settings.prefs.assistant_tour.closed)
                    .then_some(())
                    .ok_or(format!("visible {} counter {} coach {}", s.get_tour_visible(), s.get_tour_counter(), s.get_coach_visible()))
            }),
        ),
        // Card: first transcript item, 16 px under the 32 px header; Continue is its bottom row (ui/assistant.slint TourCard).
        Do(
            "click Continue on the Getting started card",
            Box::new(|a| {
                let g = geo();
                click(a, g.chat_x + g.chat_w / 2.0, g.chat_y + 27.2 + 13.6 + 93.5 - 10.2 - 11.9);
            }),
        ),
        Check(
            "step 1 coach mark rings the browser, which shows Files",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let r = s.get_coach();
                (s.get_coach_visible()
                    && r.title == "Find a sound"
                    && r.x < 6.0
                    && s.get_sounds_visible()
                    && c.files.section == crate::files::SECTION_FILES)
                    .then_some(())
                    .ok_or(format!("coach {} {r:?} files {}", s.get_coach_visible(), c.files.section))
            }),
        ),
        DoC(
            "click Next on the coach mark",
            Box::new(|a, _| {
                let r = a.global::<Studio>().get_coach();
                let w = win().0;
                let x = r.bx.min(w - crate::tour::POPOVER_W - 6.8).max(6.8);
                let y = if r.above { r.by - crate::tour::POPOVER_H } else { r.by };
                click(a, x + crate::tour::POPOVER_W - 11.9 - 23.8, y + crate::tour::POPOVER_H - 10.2 - 10.2);
            }),
        ),
        Check(
            "step 2 of 4, saved in the preferences, ring on the lanes",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (s.get_tour_counter() == "2 of 4"
                    && c.settings.prefs.assistant_tour.step == 1
                    && s.get_coach().title == "Drag it to the timeline")
                    .then_some(())
                    .ok_or(format!("counter {} step {}", s.get_tour_counter(), c.settings.prefs.assistant_tour.step))
            }),
        ),
        Do(
            "close the Getting started card",
            Box::new(|a| {
                let g = geo();
                click(a, g.chat_x + g.chat_w - 6.8 - 6.8 - 8.5, g.chat_y + 27.2 + 13.6 + 5.1 + 8.5);
            }),
        ),
        Check(
            "card and coach mark gone for good",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (!s.get_tour_visible() && !s.get_coach_visible() && c.settings.prefs.assistant_tour.closed).then_some(()).ok_or(format!(
                    "visible {} coach {}",
                    s.get_tour_visible(),
                    s.get_coach_visible()
                ))
            }),
        ),
        Check(
            "recorded project state before the assistant turn",
            Box::new(move |c, _| {
                rt1.set(c.project().tracks.len());
                rg1.set(c.project().tracks[0].gain);
                Ok(())
            }),
        ),
        Do(
            "click the input and type a prompt (Slint key events)",
            Box::new(|a| {
                click(a, card_x() + 60.0, input_y());
                type_text(a, "add drums, tempo 128, audio down 6 db");
            }),
        ),
        Check(
            "typed text reached the composer",
            Box::new(|c, a| {
                let d = a.global::<Studio>().get_chat_draft();
                (d == "add drums, tempo 128, audio down 6 db" && c.assistant.mode == Mode::Assist)
                    .then_some(())
                    .ok_or(format!("draft {d:?}"))
            }),
        ),
        Do("Enter (send in Assist mode)", Box::new(|a| key(a, Key::Return, false, false))),
        Check(
            "Assist turn applied: track added, 128 BPM, Audio at -6 dB, one undo step",
            Box::new(move |c, _| {
                let p = c.project();
                let ok = p.tracks.len() == rt2.get() + 1
                    && p.tracks.last().is_some_and(|t| t.name == "Drums")
                    && p.transport.bpm == 128.0
                    && approx(p.tracks[0].gain, db_to_gain(-6.0), 1e-4)
                    && c.doc.undo_label() == Some("Assistant Edit");
                ok.then_some(()).ok_or(format!(
                    "tracks {} bpm {} gain {} undo {:?}",
                    p.tracks.len(),
                    p.transport.bpm,
                    p.tracks[0].gain,
                    c.doc.undo_label()
                ))
            }),
        ),
        Check(
            "transcript shows the prompt and the plan summary lines",
            Box::new(|c, a| {
                let e = c.assistant.last().ok_or("empty transcript")?;
                let want = ["Added an audio track, Drums.", "Changed tempo to 128 BPM.", "Set Audio volume to -6.0 dB."];
                let s = a.global::<Studio>();
                let chat = s.get_chat();
                let rows = slint::Model::row_count(&chat);
                let ui_lines =
                    slint::Model::row_data(&chat, rows.saturating_sub(1)).map(|r| slint::Model::row_count(&r.lines)).unwrap_or(0);
                let user_ok =
                    slint::Model::row_data(&chat, rows.saturating_sub(2)).is_some_and(|r| r.kind == 0 && r.text.starts_with("add drums"));
                (e.kind == EntryKind::Reply && e.lines == want && rows == 2 && ui_lines == 3 && user_ok && s.get_chat_draft().is_empty())
                    .then_some(())
                    .ok_or(format!("{:?} rows {rows} ui lines {ui_lines}", e.lines))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "one undo reverted the whole assistant turn",
            Box::new(move |c, _| {
                let p = c.project();
                (p.tracks.len() == rt3.get() && p.transport.bpm == 120.0 && approx(p.tracks[0].gain, rg2.get(), 1e-6))
                    .then_some(())
                    .ok_or(format!("tracks {} bpm {} gain {}", p.tracks.len(), p.transport.bpm, p.tracks[0].gain))
            }),
        ),
        Do("click Point", Box::new(|a| click(a, card_x() + 6.8 + 2.125 + 53.125 + 1.7 + 26.5, card_y() + 121.55 - 6.8 - 10.2))),
        Check(
            "Point mode active",
            Box::new(move |c, a| {
                rr1.set(c.doc.revision());
                (c.assistant.mode == Mode::Teach && a.global::<Studio>().get_teach_mode()).then_some(()).ok_or("still Assist".into())
            }),
        ),
        Do(
            "type + Enter (fixture turn with an edit)",
            Box::new(|a| {
                click(a, card_x() + 60.0, input_y());
                type_text(a, "slow it down");
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "Point edit rejected: error entry, project unchanged",
            Box::new(move |c, _| {
                let e = c.assistant.last().ok_or("empty transcript")?;
                (e.kind == EntryKind::Error
                    && e.text.contains("Point mode")
                    && c.doc.revision() == rr2.get()
                    && c.project().transport.bpm == 120.0)
                    .then_some(())
                    .ok_or(format!("{:?} {:?} rev {} vs {}", e.kind, e.text, c.doc.revision(), rr2.get()))
            }),
        ),
        Do(
            "type + Enter (fixture turn highlighting transport.bpm)",
            Box::new(|a| {
                click(a, card_x() + 60.0, input_y());
                type_text(a, "where is the tempo");
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "the walkthrough's step is transport.bpm, its ring mapped",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let r = s.get_walk_visible().then(|| s.get_walk().place);
                // Point ring around the tempo box (700, 42, 57 x 20): padded 6 px (CSS), radius 14
                let mapped = r.as_ref().is_some_and(|r| {
                    (r.x - (transport_x() + 694.9)).abs() < 0.01
                        && (r.y - 36.9).abs() < 0.01
                        && (r.r - 11.9).abs() < 0.01
                        && r.title == "Tempo (BPM)"
                });
                let note = c.assistant.last().is_some_and(|e| e.steps.iter().any(|l| l.starts_with("Tempo (BPM)")));
                (mapped && note).then_some(()).ok_or(format!("ring {r:?} note {note}"))
            }),
        ),
        // ---------------- assistant: listen to audio (src/assistant/listen.rs) ----------------
        DoC(
            "turn on Let the assistant listen to audio, select the first audio clip, send a prompt",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.general.assistant_listen = true;
                c.selected_clip = c.project().tracks.iter().find_map(|t| t.clips.first().map(|cl| cl.id));
                c.assistant_send("how does this sound?");
            }),
        ),
        Check(
            "the turn carried a measurement of the selected clip (loudness, key, tempo)",
            Box::new(|c, _| {
                let heard = c.provider.fixture_heard().unwrap_or_default();
                (c.assistant.busy.is_none() && heard.starts_with("Device listened to the selected clip") && heard.contains("dBFS"))
                    .then_some(())
                    .ok_or(format!("busy {} heard {heard:?}", c.assistant.busy.is_some()))
            }),
        ),
        DoC(
            "turn listening off again",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.general.assistant_listen = false;
                c.walk_close();
            }),
        ),
        // ---------------- assistant: voice input (src/assistant/voice.rs, spec 024) ----------------
        DoC(
            "voice: with no speech model, click the mic",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.downloads.look_at(Download::Speech, std::env::temp_dir().join("dstudio-selftest-no-speech-model.bin"));
            }),
        ),
        Do("voice: the mic button", Box::new(|a| a.global::<Studio>().invoke_voice_mic())),
        Check(
            "voice: Settings › Downloads opened with the speech model to download; not listening",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let speech = s.get_downloads().row_data(0).unwrap_or_default();
                (c.settings.open
                    && c.settings.page == DOWNLOADS_PAGE
                    && s.get_voice_state() == 0
                    && !s.get_voice_ready()
                    && speech.state == 0
                    && speech.button == "Download"
                    && speech.line == "Not downloaded · 82 MB")
                    .then_some(())
                    .ok_or(format!("settings {} page {} line {:?}", c.settings.open, c.settings.page, speech.line))
            }),
        ),
        DoC(
            "voice: close Settings; the next take will say \"make the drums louder\"",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.close_settings();
                c.voice.fixture_text = Some("make the drums louder".into());
            }),
        ),
        Do("voice: click the mic to listen", Box::new(|a| a.global::<Studio>().invoke_voice_mic())),
        Check(
            "voice: listening (the mic is red)",
            Box::new(|c, a| {
                (c.voice.listening() && a.global::<Studio>().get_voice_state() == 1)
                    .then_some(())
                    .ok_or(format!("state {}", a.global::<Studio>().get_voice_state()))
            }),
        ),
        Do("voice: click the mic again to stop", Box::new(|a| a.global::<Studio>().invoke_voice_mic())),
        Check(
            "voice: the text is in the composer, nothing was sent",
            Box::new(|c, a| {
                let d = a.global::<Studio>().get_chat_draft();
                (!c.voice.listening()
                    && a.global::<Studio>().get_voice_state() == 0
                    && d == "make the drums louder"
                    && c.assistant.busy.is_none())
                .then_some(())
                .ok_or(format!("draft {d:?}"))
            }),
        ),
        DoC(
            "voice: Hold talk key to record on; the next take says \"with more reverb\"",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.voice.hold_to_talk = true;
                c.voice.fixture_text = Some("with more reverb".into());
            }),
        ),
        Do(
            "voice: press and hold the talk key (Control, then Option)",
            Box::new(|a| {
                let s = a.global::<Studio>();
                let mac = cfg!(target_os = "macos");
                // Option goes down while Control is held (Slint reports macOS Control as Meta).
                s.invoke_voice_talk_key("\u{12}".into(), true, !mac, false, mac);
            }),
        ),
        Check(
            "voice: listening while the key is held",
            Box::new(|c, a| {
                (c.voice.listening() && c.voice.key_down && a.global::<Studio>().get_voice_state() == 1)
                    .then_some(())
                    .ok_or("not listening".into())
            }),
        ),
        Do(
            "voice: release Option",
            Box::new(|a| {
                let mac = cfg!(target_os = "macos");
                a.global::<Studio>().invoke_voice_talk_key("\u{12}".into(), false, !mac, false, mac);
            }),
        ),
        Check(
            "voice: stopped on release; the text was added after the draft",
            Box::new(|c, a| {
                let d = a.global::<Studio>().get_chat_draft();
                (!c.voice.listening() && !c.voice.key_down && d == "make the drums louder with more reverb")
                    .then_some(())
                    .ok_or(format!("draft {d:?}"))
            }),
        ),
        DoC(
            "voice: clear the draft; Hold talk key off; the next take says \"play it\"",
            Box::new(|a, ctl| {
                a.global::<Studio>().set_chat_draft("".into());
                let mut c = ctl.borrow_mut();
                c.settings.prefs.voice.hold_to_talk = false;
                c.voice.fixture_text = Some("play it".into());
            }),
        ),
        Do(
            "voice: Control+Option+M (a shortcut, not the talk key): chord, M, then let go",
            Box::new(|a| {
                let s = a.global::<Studio>();
                let mac = cfg!(target_os = "macos");
                s.invoke_voice_talk_key("\u{12}".into(), true, !mac, false, mac);
                s.invoke_voice_talk_key("m".into(), true, !mac, true, mac);
                s.invoke_voice_talk_key("m".into(), false, !mac, true, mac);
                s.invoke_voice_talk_key("\u{12}".into(), false, !mac, false, mac);
            }),
        ),
        Check(
            "voice: not listening, and the M press was left to the shortcut",
            Box::new(|c, _| (!c.voice.listening() && !c.voice.key_down).then_some(()).ok_or("listening".into())),
        ),
        Do(
            "voice: press and release the talk key",
            Box::new(|a| {
                let s = a.global::<Studio>();
                let mac = cfg!(target_os = "macos");
                s.invoke_voice_talk_key("\u{12}".into(), true, !mac, false, mac);
                s.invoke_voice_talk_key("\u{12}".into(), false, !mac, false, mac);
            }),
        ),
        Check("voice: listening after the release", Box::new(|c, _| c.voice.listening().then_some(()).ok_or("not listening".into()))),
        Do(
            "voice: press and release it again",
            Box::new(|a| {
                let s = a.global::<Studio>();
                let mac = cfg!(target_os = "macos");
                s.invoke_voice_talk_key("\u{12}".into(), true, !mac, false, mac);
                s.invoke_voice_talk_key("\u{12}".into(), false, !mac, false, mac);
            }),
        ),
        Check(
            "voice: stopped; \"play it\" is in the composer",
            Box::new(|c, a| {
                let d = a.global::<Studio>().get_chat_draft();
                (!c.voice.listening() && d == "play it").then_some(()).ok_or(format!("draft {d:?}"))
            }),
        ),
        Do("voice: clear the draft", Box::new(|a| a.global::<Studio>().set_chat_draft("".into()))),
        // ---------------- mixer ----------------
        Do("click the mixer toggle", Box::new(|a| click(a, win().0 - 119.0 + 12.5, 47.0))),
        Check(
            "mixer open: bottom panel 390 pt, timeline lanes shorter",
            Box::new(move |c, a| {
                let h = a.get_lanes_height();
                rt4.set(c.project().tracks.len());
                (c.mixer_open
                    && a.global::<Studio>().get_mixer_open()
                    && (h - (win().1 - 88.4 - crate::highlight::MIXER_BOTTOM_H - 27.5)).abs() < 1.0)
                    .then_some(())
                    .ok_or(format!("open {} lanes h {h}", c.mixer_open))
            }),
        ),
        Do("click the Instrument strip header", Box::new(|a| click(a, bottom_x() + 108.0 * 0.85 + 40.0, mixer_y() + 35.0))),
        Check(
            "strip click selected track 2",
            Box::new(move |c, _| {
                rv1.set(c.doc.history_labels().iter().filter(|l| l.as_str() == "Track Volume Change").count());
                rm1.set(c.project().tracks[0].mute);
                (c.selected_track == Some(c.project().tracks[1].id)).then_some(()).ok_or("not selected".into())
            }),
        ),
        Do(
            "drag the Audio strip fader from -24 dB to -36 dB",
            Box::new(|a| {
                let y = |f: f32| mixer_y() + MIXER_TRAVEL_TOP + f * MIXER_TRAVEL;
                drag(
                    a,
                    bottom_x() + 53.0 * 0.85,
                    y(crate::controller::fader_from_db(-24.0)),
                    bottom_x() + 53.0 * 0.85,
                    y(crate::controller::fader_from_db(-36.0)),
                );
            }),
        ),
        Check(
            "track 1 gain ≈ -36 dB, exactly one new undo step",
            Box::new(move |c, _| {
                let g = c.project().tracks[0].gain;
                let db = dstudio_core::gain_to_db(g);
                let n = c.doc.history_labels().iter().filter(|l| l.as_str() == "Track Volume Change").count();
                ((db + 36.0).abs() < 0.3 && n == rv2.get() + 1)
                    .then_some(())
                    .ok_or(format!("{db} dB, volume steps {n} (was {})", rv2.get()))
            }),
        ),
        Do("click M on the Audio strip", Box::new(|a| click(a, bottom_x() + 25.0 * 0.85, bottom_end() - 17.0 * 0.85))),
        Check(
            "track 1 mute toggled via the mixer (SetTrackMute)",
            Box::new(move |c, _| {
                (c.project().tracks[0].mute != rm2.get() && c.doc.undo_label() == Some("Mute Change")).then_some(()).ok_or(format!(
                    "mute {} undo {:?}",
                    c.project().tracks[0].mute,
                    c.doc.undo_label()
                ))
            }),
        ),
        Do(
            "drag the master strip fader to ~-24 dB",
            Box::new(|a| {
                let y = |f: f32| mixer_y() + MIXER_TRAVEL_TOP + f * MIXER_TRAVEL;
                let x = win().0 - 5.0 - 108.0 * 0.85 + 53.0 * 0.85;
                drag(a, x, y(0.3), x, y(crate::controller::fader_from_db(-24.0)));
            }),
        ),
        Check(
            "master gain ≈ -24 dB (SetMasterGain), mixer master fader follows",
            Box::new(|c, a| {
                let db = dstudio_core::gain_to_db(c.project().master.gain);
                let f = a.global::<Studio>().get_master_fader();
                ((db + 24.0).abs() < 0.3 && (f - 0.78).abs() < 0.01).then_some(()).ok_or(format!("{db} dB, fader {f}"))
            }),
        ),
        Do("click M on the master strip", Box::new(|a| click(a, win().0 - 5.0 - 108.0 * 0.85 + 25.0 * 0.85, bottom_end() - 17.0 * 0.85))),
        Check(
            "master muted (SetMasterMute), fader untouched, header row says so",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let db = dstudio_core::gain_to_db(c.project().master.gain);
                (c.project().master.mute
                    && s.get_master_mute()
                    && c.doc.undo_label() == Some("Master Mute Change")
                    && (db + 24.0).abs() < 0.3)
                    .then_some(())
                    .ok_or(format!("mute {} ui {} undo {:?} {db} dB", c.project().master.mute, s.get_master_mute(), c.doc.undo_label()))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "undo unmuted the master",
            Box::new(|c, a| {
                (!c.project().master.mute && !a.global::<Studio>().get_master_mute()).then_some(()).ok_or("still muted".into())
            }),
        ),
        Do("click the mixer's collapse button", Box::new(|a| click(a, win().0 - 5.0 - 29.0 + 10.5, mixer_y() + 3.0 + 10.5))),
        Check(
            "mixer shut to its tab row; the button now expands",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.mixer_open
                    && c.bottom_collapsed()
                    && s.get_bottom_collapsed()
                    && (c.bottom_h() - crate::splitters::BOTTOM_COLLAPSED_H).abs() < 0.01)
                    .then_some(())
                    .ok_or(format!("h {} ui {}", c.bottom_h(), s.get_bottom_collapsed()))
            }),
        ),
        Do("click the expand button", Box::new(|a| click(a, win().0 - 5.0 - 29.0 + 10.5, mixer_y() + 3.0 + 10.5))),
        Check(
            "mixer back at its 390 pt height",
            Box::new(|c, a| {
                ((c.bottom_h() - crate::highlight::MIXER_BOTTOM_H).abs() < 0.5 && !a.global::<Studio>().get_bottom_collapsed())
                    .then_some(())
                    .ok_or(format!("h {}", c.bottom_h()))
            }),
        ),
        Do("click '+ Add track' in the mixer", Box::new(|a| click(a, bottom_x() + 3.0 * 108.0 * 0.85 + 46.0, mixer_y() + 210.0))),
        Do(
            "pick 'Audio track' in the Add track menu",
            Box::new(|a| {
                if let Some((x, y)) = menu_row_xy(a, "Audio track") {
                    click(a, x, y)
                }
            }),
        ),
        Check(
            "mixer Add track added an audio track",
            Box::new(move |c, _| {
                let p = c.project();
                (p.tracks.len() == rt5.get() + 1 && p.tracks.last().unwrap().kind == TrackKind::Audio)
                    .then_some(())
                    .ok_or(format!("{} tracks", p.tracks.len()))
            }),
        ),
        Do("Cmd+Opt+M (view.toggle_mixer)", Box::new(|a| key_alt(a, "m", true))),
        Check(
            "the shortcut shut the panel with the mixer in it",
            Box::new(|c, _| {
                (c.mixer_open && c.bottom_collapsed()).then_some(()).ok_or(format!("open {} h {}", c.mixer_open, c.bottom_h()))
            }),
        ),
        Do("Cmd+Opt+M again", Box::new(|a| key_alt(a, "m", true))),
        Check(
            "the mixer is back",
            Box::new(|c, _| {
                (c.mixer_open && !c.bottom_collapsed()).then_some(()).ok_or(format!("open {} h {}", c.mixer_open, c.bottom_h()))
            }),
        ),
        Do("click the mixer button", Box::new(|a| a.global::<Studio>().invoke_toggle_mixer())),
        Check(
            "mixer closed, bottom panel back",
            Box::new(|c, a| {
                let h = a.get_lanes_height();
                (!c.mixer_open && (h - (win().1 - 88.4 - c.bottom_h() - 27.5)).abs() < 1.0)
                    .then_some(())
                    .ok_or(format!("open {} lanes h {h}", c.mixer_open))
            }),
        ),
    ]
}
