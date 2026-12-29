//! Self-test section: modulators, macros and device chains.

use super::harness::*;
use crate::Studio;
use crate::controller::Controller;
use dstudio_core::TrackKind;
use slint::ComponentHandle;
use slint::platform::Key;
use std::cell::Cell;
use std::rc::Rc;

// ------------------------------------------------------------------ modulation and containers

fn device_where(c: &Controller, f: impl Fn(&dstudio_core::Device) -> bool) -> Option<dstudio_core::Device> {
    let t = track_of(c, TrackKind::Audio)?;
    c.project().tracks[t].devices.iter().find(|d| f(d)).cloned()
}

fn lfo_device(c: &Controller) -> Option<dstudio_core::Device> {
    device_where(c, dstudio_core::modulation::is_lfo)
}

fn chain_head(c: &Controller) -> Option<dstudio_core::Device> {
    device_where(c, dstudio_core::modulation::is_rack)
}

/// LFO from a control's menu, chain head with a member and a macro, folding,
/// collapsing, the swap picker and the plugin card's "+ Add".
pub(super) fn modulation_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    let h = || hist.clone();
    fn one(hc: &Rc<Cell<usize>>, c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let was = hc.get();
        hc.set(n);
        (n == was + 1 && c.doc.undo_label() == Some(label))
            .then_some(())
            .ok_or(format!("history {was} -> {n}, last {:?} (want {label})", c.doc.undo_label()))
    }
    let first_comp = |c: &Controller| device_where(c, |d| d.plugin.id == "compressor" && d.chain.is_none()).map(|d| d.id);
    let (f0, f1, f2) = (h(), h(), h());
    let (h0, h1, h2, h3, h4, h5, h6, h7, h8, h9, h10, h11) = (h(), h(), h(), h(), h(), h(), h(), h(), h(), h(), h(), h());
    vec![
        DoC(
            "modulation: right-click the Compressor's Threshold knob",
            Box::new(move |a, ctl| {
                key(a, Key::Escape, false, false);
                h0.set(ctl.borrow().doc.history_labels().len());
                let Some(id) = first_comp(&ctl.borrow()) else { return };
                a.global::<Studio>().invoke_mod_menu(id.0 as i32, 0, 600.0, 500.0);
            }),
        ),
        Check(
            "modulation: the control menu offers Automate Threshold and Modulators › New LFO",
            Box::new(|_, a| {
                let items = devmenu_labels(a);
                (items.iter().any(|r| r.0 == "Automate Threshold" && r.2) && items.iter().any(|r| r.0 == "New LFO" && r.2))
                    .then_some(())
                    .ok_or(format!("items {items:?}"))
            }),
        ),
        Do(
            "modulation: pick New LFO",
            Box::new(|a| {
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == "New LFO") {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "modulation: an LFO at the chain start aims at Threshold (±25%) in one undo step; its card lists the target; the knob shows the reach",
            Box::new(move |c, a| {
                one(&h1, c, "New LFO")?;
                let t = track_of(c, TrackKind::Audio).ok_or("no audio track")?;
                let lfo = c.project().tracks[t].devices.first().filter(|d| dstudio_core::modulation::is_lfo(d)).ok_or("no LFO first")?;
                let l = lfo.links.first().ok_or("no link")?;
                let cd = card_named(a, "LFO").ok_or("no LFO card")?;
                let comp = card_named(a, "Compressor").and_then(|cd| slint::Model::row_data(&cd.knobs, 0)).ok_or("no knob")?;
                let row = slint::Model::row_data(&cd.modv.targets, 0).ok_or("no target row")?;
                (l.param == dstudio_core::ModParam::Builtin("threshold".into())
                    && approx(l.max, 0.25, 1e-6)
                    && approx(l.min, -0.25, 1e-6)
                    && cd.modv.kind == 1
                    && row.amount == "25%"
                    && comp.mod_on
                    && comp.mod_hi > comp.mod_lo)
                    .then_some(())
                    .ok_or(format!(
                        "link {l:?} card kind {} row {:?} knob reach {}..{}",
                        cd.modv.kind, row.amount, comp.mod_lo, comp.mod_hi
                    ))
            }),
        ),
        Check(
            "engine: the LFO is live and reports its readouts (position, depth, cycle)",
            Box::new(|c, _| {
                let id = lfo_device(c).ok_or("no LFO")?.id;
                let mut r = Vec::new();
                c.engine.builtin_readouts(id.0, &mut r).map_err(|e| e.to_string())?;
                (r.len() == 3).then_some(()).ok_or(format!("readouts {r:?}"))
            }),
        ),
        DoC(
            "modulation: drag the target amount up 34 px",
            Box::new(|_, ctl| {
                let Some(id) = lfo_device(&ctl.borrow()).map(|d| d.id) else { return };
                let mut c = ctl.borrow_mut();
                c.mod_amount_drag(id, 0, 0, 0.0, false);
                for _ in 0..34 {
                    c.mod_amount_drag(id, 0, 1, 1.0, false);
                }
                c.mod_amount_drag(id, 0, 2, 0.0, false);
            }),
        ),
        Check(
            "modulation: amount 25% → 50% (±), one undo step",
            Box::new(move |c, _| {
                one(&h2, c, "Modulation Amount Change")?;
                let l = lfo_device(c).and_then(|d| d.links.first().cloned()).ok_or("no link")?;
                (approx(l.max, 0.5, 1e-4) && approx(l.min, -l.max, 1e-6)).then_some(()).ok_or(format!("link {l:?}"))
            }),
        ),
        Do(
            "modulation: fold the LFO (header −)",
            Box::new(|a| {
                if let Some(cd) = card_named(a, "LFO") {
                    let z = crate::devices_ui::panel::Z;
                    let (x, y) = card_xy(&cd, cd.width - 33.0 * z, 16.0 * z);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "modulation: the LFO folds to a 30 pt strip, one undo step",
            Box::new(move |c, a| {
                one(&h3, c, "Fold Device")?;
                let cd = card_named(a, "LFO").ok_or("no card")?;
                (cd.folded && approx(cd.width, crate::devices_ui::modulation::FOLDED_W, 0.01))
                    .then_some(())
                    .ok_or(format!("folded {} width {}", cd.folded, cd.width))
            }),
        ),
        DoC(
            "modulation: click the folded strip",
            Box::new(|a, ctl| {
                if let Some(cd) = card_in_view(a, ctl, "LFO") {
                    let (x, y) = card_xy(&cd, 15.0, 150.0);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "modulation: a click unfolds it, one undo step",
            Box::new(move |c, a| {
                one(&h4, c, "Unfold Device")?;
                card_named(a, "LFO").is_some_and(|cd| !cd.folded).then_some(()).ok_or("still folded".into())
            }),
        ),
        DoC(
            "modulation: New Envelope Follower from the Ratio knob's menu",
            Box::new(move |a, ctl| {
                f0.set(ctl.borrow().doc.history_labels().len());
                let Some(id) = first_comp(&ctl.borrow()) else { return };
                a.global::<Studio>().invoke_mod_menu(id.0 as i32, 1, 600.0, 500.0);
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == "New Envelope Follower") {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "modulation: it aims at Ratio from the set value up (one undo step), listens to its own track, and the engine runs it",
            Box::new(move |c, a| {
                one(&f1, c, "New Envelope Follower")?;
                let d = device_where(c, dstudio_core::modulation::is_follower).ok_or("no follower")?;
                let l = d.links.first().ok_or("no link")?;
                let cd = card_named(a, "Envelope Follower").ok_or("no card")?;
                let row = slint::Model::row_data(&cd.modv.targets, 0).ok_or("no target row")?;
                let source = slint::Model::row_data(&cd.picks, 0).ok_or("no source menu")?;
                let mut r = Vec::new();
                c.engine.builtin_readouts(d.id.0, &mut r).map_err(|e| e.to_string())?;
                (l.param == dstudio_core::ModParam::Builtin("ratio".into())
                    && (l.min, l.max) == (0.0, dstudio_core::modulation::FOLLOWER_AMOUNT)
                    && row.amount == "50%"
                    && source.value == "This track"
                    && r.len() == 2)
                    .then_some(())
                    .ok_or(format!("link {l:?} amount {} source {} readouts {r:?}", row.amount, source.value))
            }),
        ),
        Do("modulation: ⌘Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "modulation: undo takes the follower away",
            Box::new(move |c, _| {
                f2.set(c.doc.history_labels().len());
                device_where(c, dstudio_core::modulation::is_follower).is_none().then_some(()).ok_or("still there".into())
            }),
        ),
        DoC(
            "chain: Add device › Chains, its + ",
            Box::new(|a, ctl| {
                add_panel_page(a, ctl, "Chains");
                click(a, bottom_x() + add_card_x(a, ctl) + 182.5 - 17.0, bottom_y() + 34.5 + 13.0);
            }),
        ),
        Check(
            "chain: a chain head with 8 macros, one undo step; its empty frame offers Add effect",
            Box::new(move |c, a| {
                one(&h5, c, "Add Chain")?;
                let cd = card_named(a, "Chain").ok_or("no Chain card")?;
                let frames = a.global::<Studio>().get_chain_frames();
                let f = slint::Model::row_data(&frames, 0).ok_or("no frame")?;
                (cd.modv.kind == 2 && slint::Model::row_count(&cd.knobs) == 8 && f.empty).then_some(()).ok_or(format!(
                    "kind {} macros {} empty {}",
                    cd.modv.kind,
                    slint::Model::row_count(&cd.knobs),
                    f.empty
                ))
            }),
        ),
        DoC(
            "chain: Add effect › Compressor",
            Box::new(|a, ctl| {
                let Some(head) = chain_head(&ctl.borrow()).map(|d| d.id) else { return };
                a.global::<Studio>().invoke_chain_add_effect(head.0 as i32, 600.0, 300.0);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                type_text(a, "compressor");
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "chain: the Compressor joins the chain right after the head, one undo step; the frame wraps it",
            Box::new(move |c, a| {
                one(&h6, c, "Add Compressor")?;
                let head = chain_head(c).ok_or("no head")?;
                let member = device_where(c, |d| d.chain == Some(head.id)).ok_or("no member")?;
                let f = slint::Model::row_data(&a.global::<Studio>().get_chain_frames(), 0).ok_or("no frame")?;
                (member.plugin.id == "compressor" && !f.empty)
                    .then_some(())
                    .ok_or(format!("member {:?} empty {}", member.plugin.id, f.empty))
            }),
        ),
        DoC(
            "chain: open Macro 1, press Map, click the member's Threshold knob",
            Box::new(|_, ctl| {
                let (head, member) = {
                    let c = ctl.borrow();
                    let Some(h) = chain_head(&c) else { return };
                    let Some(m) = device_where(&c, |d| d.chain == Some(h.id)) else { return };
                    (h.id, m.id)
                };
                // The member card may be scrolled out of the window: press its knob through the panel callback.
                let mut c = ctl.borrow_mut();
                c.macro_select(head, 0);
                c.mod_map(head, 0);
                c.panel_drag(member, 0, 0, 0.0, 1.0 / 160.0, false);
                c.panel_drag(member, 0, 2, 0.0, 1.0 / 160.0, false);
            }),
        ),
        Check(
            "chain: Macro 1 targets the member's Threshold (one undo step) and is drawn mapped",
            Box::new(move |c, a| {
                one(&h7, c, "Add Modulation")?;
                let head = chain_head(c).ok_or("no head")?;
                let l = head.links.first().ok_or("no link")?;
                let cd = card_named(a, "Chain").ok_or("no card")?;
                let m1 = slint::Model::row_data(&cd.knobs, 0).ok_or("no macro")?;
                (l.slot == 0
                    && l.param == dstudio_core::ModParam::Builtin("threshold".into())
                    && m1.mapped
                    && m1.selected
                    && slint::Model::row_count(&cd.modv.targets) == 1)
                    .then_some(())
                    .ok_or(format!("link {l:?} mapped {} selected {}", m1.mapped, m1.selected))
            }),
        ),
        Do("chain: Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "chain: Escape stops mapping",
            Box::new(|c, _| c.devices.modu.map.is_none().then_some(()).ok_or(format!("map {:?}", c.devices.modu.map))),
        ),
        DoC(
            "chain: drag Macro 1 to the top",
            Box::new(|_, ctl| {
                let Some(head) = chain_head(&ctl.borrow()).map(|d| d.id) else { return };
                let mut c = ctl.borrow_mut();
                c.panel_drag(head, 0, 0, 0.0, 1.0 / 100.0, false);
                c.panel_drag(head, 0, 1, 120.0, 1.0 / 100.0, false);
                c.panel_drag(head, 0, 2, 0.0, 1.0 / 100.0, false);
            }),
        ),
        Check(
            "chain: Macro 1 at 100% moves the member's Threshold to the top of its range (shown on the knob)",
            Box::new(move |c, a| {
                one(&h8, c, "Device Parameter Change")?;
                let head = chain_head(c).ok_or("no head")?;
                let member = device_where(c, |d| d.chain == Some(head.id)).ok_or("no member")?;
                let k = cards(a)
                    .into_iter()
                    .find(|cd| cd.id as u64 == member.id.0)
                    .and_then(|cd| slint::Model::row_data(&cd.knobs, 0))
                    .ok_or("no knob")?;
                (k.mod_on && approx(k.mod_now, 1.0, 1e-4)).then_some(()).ok_or(format!("knob now {}", k.mod_now))
            }),
        ),
        DoC(
            "chain: collapse the chain («)",
            Box::new(|a, ctl| {
                let Some(head) = chain_head(&ctl.borrow()).map(|d| d.id) else { return };
                a.global::<Studio>().invoke_device_collapse(head.0 as i32);
            }),
        ),
        Check(
            "chain: collapsed, the member's card is hidden (one undo step)",
            Box::new(move |c, a| {
                one(&h9, c, "Unfold Device")?;
                let head = chain_head(c).ok_or("no head")?;
                let member = device_where(c, |d| d.chain == Some(head.id)).ok_or("no member")?;
                (head.collapsed && !cards(a).iter().any(|cd| cd.id as u64 == member.id.0)).then_some(()).ok_or("member still shown".into())
            }),
        ),
        DoC(
            "chain: ✕ on the chain head",
            Box::new(|a, ctl| {
                let Some(head) = chain_head(&ctl.borrow()).map(|d| d.id) else { return };
                // A row wider than the view has the Add device panel over it: folded, on the last
                // 48 pt; open, a click beside it only folds it.
                let s = a.global::<Studio>();
                let open_to = if s.get_add_over() { 0.0 } else { win().0 - 5.0 - if s.get_add_strip() { 48.0 } else { 0.0 } };
                match cards(a).into_iter().find(|cd| cd.id as u64 == head.0) {
                    // Click the ✕ when it is in the open; otherwise (a smaller window, or a
                    // longer device row) press it through its callback.
                    Some(cd) if bottom_x() + cd.x + cd.width <= open_to => {
                        let (x, y) = card_xy(&cd, cd.width - 14.5, 13.5);
                        click(a, x, y);
                    }
                    _ => a.global::<Studio>().invoke_device_remove(head.0 as i32),
                }
            }),
        ),
        Check(
            "chain: removing the head removes its member in one undo step",
            Box::new(move |c, _| {
                one(&h10, c, "Remove Chain")?;
                (chain_head(c).is_none() && device_where(c, |d| d.chain.is_some()).is_none())
                    .then_some(())
                    .ok_or("chain left behind".into())
            }),
        ),
        Do("chain: ⌘Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "chain: undo brings back the head and its member",
            Box::new(move |c, _| {
                h11.set(c.doc.history_labels().len());
                let head = chain_head(c)
                    .ok_or(format!("no head; history {:?}", c.doc.history_labels().iter().rev().take(3).collect::<Vec<_>>()))?;
                device_where(c, |d| d.chain == Some(head.id)).map(|_| ()).ok_or("no member".into())
            }),
        ),
        DoC(
            "swap: open the Compressor's name menu",
            Box::new(move |a, ctl| {
                let Some(id) = first_comp(&ctl.borrow()) else { return };
                a.global::<Studio>().invoke_device_swap_menu(id.0 as i32, 600.0, 100.0);
                devmenu_open_folder(a, ctl, "Modulators");
            }),
        ),
        Check(
            "swap: the menu has the keyboard and its Modulators open beside it",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_search_focused() && s.get_devmenu_title() == "Add effect" && devmenu_side_row(a, "LFO").is_some())
                    .then_some(())
                    .ok_or(format!("focused {} items {:?}", s.get_search_focused(), devmenu_labels(a)))
            }),
        ),
        Do("swap: search for the Compressor", Box::new(|a| type_text(a, "comp"))),
        Check(
            "swap: it is found first, with a check, and lit for Return",
            Box::new(|_, a| {
                let items = devmenu_labels(a);
                let first = items.iter().position(|r| r.0 == "Compressor" && r.1 == "✓");
                let lit = a.global::<Studio>().get_devmenu_current();
                (first.is_some_and(|i| i as i32 == lit)).then_some(()).ok_or(format!("items {items:?} lit {lit}"))
            }),
        ),
        DoC(
            "chains: add the factory chain Bus Glue to the audio track",
            Box::new(|a, ctl| {
                key(a, Key::Escape, false, false);
                let mut c = ctl.borrow_mut();
                let Some(t) = track_of(&c, TrackKind::Audio).map(|i| c.project().tracks[i].id) else { return };
                let r = crate::devices_ui::chain_presets::ChainRef { user: false, name: "Bus Glue".into() };
                c.add_item_to_track(&crate::devices::Item::Chain(r), t, None);
                c.update_ui(a);
            }),
        ),
        Check(
            "chains: the chain arrives whole (head, two members, two macro links) in one undo step",
            Box::new(|c, _| {
                let head = device_where(c, |d| d.label.as_deref() == Some("Bus Glue")).ok_or("no Bus Glue head")?;
                let members =
                    c.project().tracks[track_of(c, TrackKind::Audio).unwrap()].devices.iter().filter(|d| d.chain == Some(head.id)).count();
                let last = c.doc.history_labels().last().cloned().unwrap_or_default();
                (members == 2 && head.links.len() == 2 && last.contains("Add Chain"))
                    .then_some(())
                    .ok_or(format!("members {members} links {} last {last}", head.links.len()))
            }),
        ),
        DoC(
            "chains: open the chain card's name menu",
            Box::new(|a, ctl| {
                let Some(h) = device_where(&ctl.borrow(), |d| d.label.as_deref() == Some("Bus Glue")) else { return };
                a.global::<Studio>().invoke_device_swap_menu(h.id.0 as i32, 600.0, 300.0);
            }),
        ),
        Check(
            "chains: the menu offers Save as…, Rename…, Unpack; Save is off for a factory chain",
            Box::new(|_, a| {
                let items = devmenu_labels(a);
                let on = |l: &str| items.iter().find(|r| r.0 == l).map(|r| r.2);
                (on("Save") == Some(false)
                    && on("Save as…") == Some(true)
                    && on("Unpack chain") == Some(true)
                    && on("Delete saved chain") == Some(false))
                .then_some(())
                .ok_or(format!("items {items:?}"))
            }),
        ),
        DoC(
            "chains: Save as… \"My Glue\"",
            Box::new(|a, ctl| {
                key(a, Key::Escape, false, false);
                let mut c = ctl.borrow_mut();
                let Some(h) = device_where(&c, |d| d.label.as_deref() == Some("Bus Glue")) else { return };
                c.chain_pick(crate::devices::MenuPick::ChainSaveAs(h.id), (0.0, 0.0));
                c.update_ui(a);
                c.chain_rename_done(h.id, "My Glue");
                c.update_ui(a);
            }),
        ),
        Check(
            "chains: the saved chain is listed under My chains and the card takes its name",
            Box::new(|c, _| {
                let listed = c.devices.chains.in_folder(crate::devices_ui::chain_presets::MY_CHAINS).iter().any(|r| r.name == "My Glue");
                let head = device_where(c, |d| d.label.as_deref() == Some("My Glue"));
                (listed && head.is_some_and(|h| h.preset.as_deref() == Some("My Glue"))).then_some(()).ok_or(format!("listed {listed}"))
            }),
        ),
        DoC(
            "chains: Unpack chain",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(h) = device_where(&c, |d| d.label.as_deref() == Some("My Glue")) else { return };
                c.chain_pick(crate::devices::MenuPick::ChainUnpack(h.id), (0.0, 0.0));
                c.update_ui(a);
            }),
        ),
        Check(
            "chains: unpacking keeps the effects in place, outside any chain",
            Box::new(|c, _| {
                let glue = device_where(c, |d| d.plugin.id == "glue-compressor").ok_or("glue gone")?;
                let head = device_where(c, |d| d.label.as_deref() == Some("My Glue"));
                (head.is_none() && glue.chain.is_none()).then_some(()).ok_or("still chained".into())
            }),
        ),
        DoC(
            "chains: undo the unpack, the save and the add",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                for _ in 0..3 {
                    c.undo();
                }
                c.update_ui(a);
            }),
        ),
        Check(
            "chains: the track is back to its earlier chain",
            Box::new(|c, _| device_where(c, |d| d.plugin.id == "glue-compressor").is_none().then_some(()).ok_or("glue left".into())),
        ),
        DoC(
            "plugin card: add the CLAP test gain, open + Add",
            Box::new(|a, ctl| {
                key(a, Key::Escape, false, false);
                let gain = dstudio_core::PluginRef {
                    format: dstudio_core::PluginFormat::Clap,
                    id: "studio.dstudio.test.gain".into(),
                    path: Some(dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap").to_string_lossy().into_owned()),
                    name: "DStudio Test Gain".into(),
                    vendor: "DStudio".into(),
                    version: "1.0.0".into(),
                    kind: dstudio_core::PluginKind::Effect,
                };
                let id = {
                    let mut c = ctl.borrow_mut();
                    let Some(t) = track_of(&c, TrackKind::Audio).map(|i| c.project().tracks[i].id) else { return };
                    c.trust_test_plugin(gain.clone());
                    c.add_item_to_track(&crate::devices::Item::Plugin(gain), t, None);
                    c.update_ui(a);
                    c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id)
                };
                if let Some(id) = id {
                    a.global::<Studio>().invoke_card_add_menu(id.0 as i32, 600.0, 300.0);
                }
            }),
        ),
        Check(
            "plugin card: a new card shows only + Add; the list names the plugin's parameters",
            Box::new(|_, a| {
                let cd = card_named(a, "DStudio Test Gain").ok_or("no card")?;
                let items = devmenu_labels(a);
                (!cd.builtin && slint::Model::row_count(&cd.knobs) == 0 && items.iter().any(|r| r.2))
                    .then_some(())
                    .ok_or(format!("knobs {} items {items:?}", slint::Model::row_count(&cd.knobs)))
            }),
        ),
        Do(
            "plugin card: pick the first parameter",
            Box::new(|a| {
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.2) {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "plugin card: the control is on the card (SetCardParams, one undo step)",
            Box::new(|c, a| {
                let cd = card_named(a, "DStudio Test Gain").ok_or("no card")?;
                (c.doc.undo_label() == Some("Device Controls Change") && slint::Model::row_count(&cd.knobs) == 1)
                    .then_some(())
                    .ok_or(format!("last {:?} knobs {}", c.doc.undo_label(), slint::Model::row_count(&cd.knobs)))
            }),
        ),
    ]
}
