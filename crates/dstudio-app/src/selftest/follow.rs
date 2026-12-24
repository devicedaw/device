//! Self-test section: Follow's card, and writing what it plays into clips.

use super::harness::*;
use crate::AppWindow;
use crate::controller::{BottomTab, Controller};
use crate::devices::Item;
use dstudio_core::builtin::follow::{self as fo, FOLLOW};
use dstudio_core::chord::{Chord, ChordEvent, Modifier, Quality};
use dstudio_core::midi::Note;
use dstudio_core::{ClipId, Command, Device, MidiClip, PPQ, Track, TrackKind};

fn instrument(c: &Controller) -> Option<&Track> {
    track_of(c, TrackKind::Instrument).map(|t| &c.project().tracks[t])
}

fn follow(c: &Controller) -> Option<&Device> {
    instrument(c)?.devices.iter().find(|d| d.plugin.id == fo::ID)
}

fn values<const N: usize>(c: &Controller, params: [usize; N]) -> [f32; N] {
    params.map(|i| follow(c).map_or(f32::NAN, |d| FOLLOW.value(d, &FOLLOW.params[i])))
}

/// Pitches of the last clip on `track`, in its order.
fn pitches(track: Option<&Track>) -> Vec<u8> {
    track.and_then(|t| t.midi_clips.last()).map_or(Vec::new(), |c| c.notes.iter().map(|n| n.pitch).collect())
}

/// Click a point of Follow's card (pt at 100 %).
fn click_card(a: &AppWindow, x: f32, y: f32) {
    let z = crate::devices_ui::panel::Z;
    if let Some(card) = card_named(a, "Follow") {
        let (x, y) = card_xy(&card, x * z, y * z);
        click(a, x, y);
    }
}

fn is<T: PartialEq + std::fmt::Debug>(got: T, want: T) -> Result<(), String> {
    if got == want { Ok(()) } else { Err(format!("{got:?}, expected {want:?}")) }
}

pub(super) fn follow_steps() -> Vec<Step> {
    use Step::*;
    vec![
        DoC(
            "follow: C and Am on the Chords row, a clip that holds the C key, and Follow on its track",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(track) = instrument(&c).map(|t| t.id) else { return };
                let bar = 4 * PPQ;
                let chord = |start, chord| ChordEvent { start, length: bar, chord };
                let chords = vec![chord(0, Chord::default()), chord(bar, Chord::new(9, Quality::Minor, Modifier::None))];
                c.execute(Command::SetChords { chords });
                let id = ClipId(c.project().next_id);
                let note = |start| Note { id: 1 + start as u32, pitch: 60, start, length: PPQ, velocity: 90, muted: false };
                let clip = MidiClip { id, notes: vec![note(0), note(bar)], ..MidiClip::empty(0, 2 * bar) };
                c.execute(Command::AddMidiClip { track, clip });
                c.add_item_to_track(&Item::Builtin(&FOLLOW), track, None);
                c.set_bottom_tab(BottomTab::Devices);
                c.devices.chain_scroll = 0.0;
                c.ui_dirty = true;
                c.update_ui(a);
            }),
        ),
        Do(
            "follow: click Zones, Keyswitch, Arp, then Bass, Hold and octave up in the footer",
            Box::new(|a| {
                for (x, y) in [(140.0, 50.0), (80.0, 50.0), (97.0, 78.0), (170.0, 294.0), (240.0, 294.0), (420.0, 294.0)] {
                    click_card(a, x, y);
                }
            }),
        ),
        Check(
            "follow: each took",
            Box::new(|c, _| is(values(c, [fo::LAYOUT, fo::ARP, fo::PLAY, fo::HOLD, fo::OCTAVE]), [0.0, 1.0, 2.0, 1.0, 1.0])),
        ),
        Do(
            "follow: back to held chords, the octave down with its key",
            Box::new(|a| {
                for (x, y) in [(60.0, 78.0), (30.0, 294.0), (240.0, 294.0), (72.0, 250.0)] {
                    click_card(a, x, y);
                }
            }),
        ),
        Check("follow: back where it started", Box::new(|c, _| is(values(c, [fo::ARP, fo::PLAY, fo::HOLD, fo::OCTAVE]), [0.0; 4]))),
        Do("follow: open Flatten", Box::new(|a| click_card(a, 490.0, 78.0))),
        DoC(
            "follow: Flatten to new track",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let id = follow(&c).map(|d| d.id);
                if let Some(id) = id {
                    c.follow_pick(id, crate::devices_ui::editors::follow::FLATTEN_NEW);
                }
            }),
        ),
        Check(
            "follow: the track below plays C and Am without Follow, the clip above is off",
            Box::new(|c, _| {
                let i = track_of(c, TrackKind::Instrument).ok_or("no track")?;
                let below = c.project().tracks.get(i + 1);
                is(pitches(below), vec![60, 64, 67, 57, 60, 64])?;
                is(below.map(|t| t.devices.len()), Some(0))?;
                is(instrument(c).and_then(|t| t.midi_clips.last()).map(|c| c.disabled), Some(true))
            }),
        ),
        DoC("follow: undo it", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        DoC(
            "follow: Flatten in place",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let id = follow(&c).map(|d| d.id);
                if let Some(id) = id {
                    c.follow_pick(id, crate::devices_ui::editors::follow::FLATTEN_HERE);
                }
            }),
        ),
        Check(
            "follow: the clip has the chords, Follow is off",
            Box::new(|c, _| {
                is(pitches(instrument(c)), vec![60, 64, 67, 57, 60, 64])?;
                is(follow(c).map(|d| d.enabled), Some(false))
            }),
        ),
        DoC(
            "follow: undo everything",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                while follow(&c).is_some() || !c.project().chords.is_empty() {
                    let before = c.doc.revision();
                    c.undo();
                    if c.doc.revision() == before {
                        break;
                    }
                }
            }),
        ),
        Check("follow: nothing left", Box::new(|c, _| is((follow(c).is_some(), c.project().chords.len()), (false, 0)))),
    ]
}
