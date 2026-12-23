//! Self-test section: note effects in front of the instrument, and the Arpeggiator's card.

use super::harness::*;
use crate::AppWindow;
use crate::controller::{BottomTab, Controller};
use crate::devices::Item;
use dstudio_core::builtin::arpeggiator::{self as ar, ARPEGGIATOR, Lane};
use dstudio_core::{Device, TrackKind, builtin};

fn arp(c: &Controller) -> Option<&Device> {
    c.project().tracks[track_of(c, TrackKind::Instrument)?].devices.iter().find(|d| d.plugin.id == ar::ID)
}

fn value(c: &Controller, index: usize) -> f32 {
    arp(c).map_or(f32::NAN, |d| ARPEGGIATOR.value(d, &ARPEGGIATOR.params[index]))
}

/// Window point of a card point (pt at 100 %) of the Arpeggiator.
fn at(a: &AppWindow, x: f32, y: f32) -> (f32, f32) {
    let z = crate::devices_ui::panel::Z;
    card_named(a, "Arpeggiator").map_or((0.0, 0.0), |cd| card_xy(&cd, x * z, y * z))
}

fn click_card(a: &AppWindow, x: f32, y: f32) {
    let (x, y) = at(a, x, y);
    click(a, x, y);
}

pub(super) fn note_effect_steps() -> Vec<Step> {
    use Step::*;
    vec![
        DoC(
            "notes: add an Arpeggiator to the instrument track, and one to the audio track",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let (Some(audio), Some(inst)) = (track_of(&c, TrackKind::Audio), track_of(&c, TrackKind::Instrument)) else { return };
                let (audio, inst) = (c.project().tracks[audio].id, c.project().tracks[inst].id);
                let item = Item::Builtin(&ARPEGGIATOR);
                c.add_item_to_track(&item, audio, None);
                c.add_item_to_track(&Item::Builtin(builtin::find("delay").expect("built-in")), inst, None);
                c.add_item_to_track(&item, inst, None);
                c.set_bottom_tab(BottomTab::Devices);
                c.devices.chain_scroll = 0.0;
                c.ui_dirty = true;
                c.update_ui(a);
            }),
        ),
        Check(
            "notes: it stands before the instrument, and only there",
            Box::new(|c, a| {
                let refused = |t: usize| c.project().tracks[t].devices.iter().all(|d| d.display_name() != "Arpeggiator");
                let refused = track_of(c, TrackKind::Audio).is_some_and(refused);
                let (cards, _, synth) = c.chain_layout_unscrolled();
                let names: Vec<_> = cards.iter().map(|(x, d)| (*x, d.name.to_string())).collect();
                let ok = refused
                    && names.first().is_some_and(|(x, n)| n == "Arpeggiator" && synth.is_none_or(|s| *x < s))
                    && names.last().is_some_and(|(x, n)| n == "Delay" && synth.is_none_or(|s| s < *x))
                    && card_named(a, "Arpeggiator").is_some_and(|d| d.kind == "MIDI effect");
                ok.then_some(()).ok_or(format!("audio track without one: {refused}, synth {synth:?}, {names:?}"))
            }),
        ),
        Do(
            "notes: click Latch, then Snap",
            Box::new(|a| {
                click_card(a, 479.0, 48.0);
                click_card(a, 107.0, 290.0);
            }),
        ),
        Check(
            "notes: latched and snapping",
            Box::new(|c, _| {
                let v = [value(c, ar::LATCH), value(c, ar::MODE)];
                (v == [1.0, 1.0]).then_some(()).ok_or(format!("{v:?}"))
            }),
        ),
        Do(
            "notes: draw over the first four velocity steps",
            Box::new(|a| {
                let ((x0, y), (x1, _)) = (at(a, 59.0, 177.0), at(a, 192.0, 177.0));
                drag(a, x0, y, x1, y);
            }),
        ),
        Check(
            "notes: about half, in one undo step",
            Box::new(|c, _| {
                let v: Vec<f32> = (0..5).map(|i| value(c, Lane::Velocity.param(i))).collect();
                let ok = v[..4].iter().all(|x| (x - 50.0).abs() < 4.0) && v[4] == 100.0 && c.doc.undo_label() == Some("Edit Arpeggiator");
                ok.then_some(()).ok_or(format!("{v:?}, undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do(
            "notes: tie step 2 to the next, pick the Octave lane and raise step 1",
            Box::new(|a| {
                click_card(a, 104.0, 254.0);
                click_card(a, 120.0, 82.0);
                click_card(a, 59.0, 112.0);
            }),
        ),
        Check(
            "notes: tied, two octaves up",
            Box::new(|c, _| {
                let v = [value(c, ar::tie(0)), value(c, ar::tie(1)), value(c, Lane::Octave.param(0))];
                (v == [0.0, 1.0, 2.0]).then_some(()).ok_or(format!("{v:?}"))
            }),
        ),
        DoC(
            "notes: remove both devices",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(t) = track_of(&c, TrackKind::Instrument) else { return };
                let ids: Vec<_> = c.project().tracks[t].devices.iter().map(|d| d.id).collect();
                for device in ids {
                    c.execute(dstudio_core::Command::RemoveDevice { device });
                }
            }),
        ),
        Check(
            "notes: the instrument is alone again",
            Box::new(|c, _| {
                let n = track_of(c, TrackKind::Instrument).map_or(usize::MAX, |t| c.project().tracks[t].devices.len());
                (n == 0).then_some(()).ok_or(format!("{n} devices left"))
            }),
        ),
    ]
}
