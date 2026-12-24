//! Self-test section: what is drawn on the cards of Ducker, Carve, Depth EQ, Voice Shifter and Weave can be
//! clicked and dragged, and each drag is one undo step.

use super::harness::*;
use crate::AppWindow;
use crate::controller::{BottomTab, Controller};
use crate::devices::Item;
use dstudio_core::builtin::{self, DeviceDef};
use dstudio_core::{Device, TrackKind};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};

fn device<'a>(c: &'a Controller, id: &str) -> Option<&'a Device> {
    c.project().tracks[track_of(c, TrackKind::Audio)?].devices.iter().find(|d| d.plugin.id == id)
}

fn value(c: &Controller, def: &DeviceDef, param: &str) -> f32 {
    device(c, def.id).zip(def.param(param)).map_or(f32::NAN, |(d, p)| def.value(d, p))
}

/// Window point of a card point (pt at 100 %).
fn at(a: &AppWindow, def: &DeviceDef, (x, y): (f32, f32)) -> (f32, f32) {
    let z = crate::devices_ui::panel::Z;
    card_named(a, def.name).map_or((0.0, 0.0), |card| card_xy(&card, x * z, y * z))
}

/// What a step does to the card: clicks, or one drag.
enum Act {
    Click(&'static [(f32, f32)]),
    Drag((f32, f32), (f32, f32)),
}

/// One device alone on the audio track, `act` on its card, what must have come of it, and gone again.
fn on_card(id: &'static str, what: &'static str, act: Act, edits: usize, check: fn(&Controller, &DeviceDef) -> bool) -> Vec<Step> {
    let def = builtin::find(id).expect("a built-in");
    let edited = |c: &Controller, def: &DeviceDef| c.doc.history_labels().iter().rev().take_while(|l| !l.contains(def.name)).count();
    vec![
        Step::DoC(
            what,
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(t) = track_of(&c, TrackKind::Audio) else { return };
                let track = c.project().tracks[t].id;
                let old: Vec<_> = c.project().tracks[t].devices.iter().map(|d| d.id).collect();
                for device in old {
                    c.execute(dstudio_core::Command::RemoveDevice { device });
                }
                c.add_item_to_track(&Item::Builtin(def), track, None);
                c.devices.chain_scroll = 0.0;
                c.ui_dirty = true;
                c.update_ui(a);
            }),
        ),
        // Slint makes the parts of a new card as the pointer comes in, so it arrives before it presses.
        Step::Do(
            "new effects: point at its card",
            Box::new(move |a| {
                for p in [(20.0, 60.0), (24.0, 60.0)] {
                    let (x, y) = at(a, def, p);
                    dispatch(a.window(), WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
                }
            }),
        ),
        Step::Do(
            "new effects: use its card",
            Box::new(move |a| match act {
                Act::Click(points) => points.iter().for_each(|p| {
                    let (x, y) = at(a, def, *p);
                    click(a, x, y);
                }),
                Act::Drag(from, to) => {
                    let ((x0, y0), (x1, y1)) = (at(a, def, from), at(a, def, to));
                    drag(a, x0, y0, x1, y1);
                }
            }),
        ),
        Step::Check(
            what,
            Box::new(move |c, _| {
                let n = edited(c, def);
                if check(c, def) && n == edits { Ok(()) } else { Err(format!("{n} edits, {:?}", device(c, def.id).map(|d| &d.params))) }
            }),
        ),
    ]
}

pub(super) fn new_effect_steps() -> Vec<Step> {
    let select = Step::DoC(
        "new effects: select the audio track",
        Box::new(|a, ctl| {
            key(a, Key::Escape, false, false);
            let i = track_of(&ctl.borrow(), TrackKind::Audio).unwrap_or(0);
            click_track_header(a, ctl, i);
            ctl.borrow_mut().set_bottom_tab(BottomTab::Devices);
        }),
    );
    let cards = [
        on_card("ducker", "new effects: drag the Ducker's third point down", Act::Drag((265.5, 75.0), (265.5, 140.0)), 1, |c, def| {
            (value(c, def, "p3_y") - 50.0).abs() < 5.0
        }),
        on_card("carve", "new effects: drag Carve's Amount line to -12 dB", Act::Drag((190.0, 83.0), (190.0, 101.0)), 1, |c, def| {
            value(c, def, "amount") > 90.0
        }),
        on_card(
            "depth-eq",
            "new effects: drag a band's mark back on Depth EQ's stage",
            Act::Drag((190.0, 267.0), (195.0, 200.0)),
            1,
            |c, def| value(c, def, "band4_depth") > 40.0 && value(c, def, "band4_gain") == 0.0,
        ),
        on_card("voice-shifter", "new effects: Voice Shifter in Key, C off", Act::Click(&[(139.0, 48.0), (38.0, 206.0)]), 2, |c, def| {
            value(c, def, "mode") == 1.0 && value(c, def, "notes_follow") == 0.0 && value(c, def, "notes") as u32 & 1 == 0
        }),
        on_card("weave", "new effects: Weave on Hold", Act::Click(&[(601.0, 48.0)]), 1, |c, def| value(c, def, "hold") == 1.0),
    ];
    let last = Step::DoC(
        "new effects: take the last one off",
        Box::new(|_, ctl| {
            let mut c = ctl.borrow_mut();
            let last = device(&c, "weave").map(|d| d.id);
            if let Some(device) = last {
                c.execute(dstudio_core::Command::RemoveDevice { device });
            }
        }),
    );
    std::iter::once(select).chain(cards.into_iter().flatten()).chain([last]).collect()
}
