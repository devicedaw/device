//! Self-test sections: the built-in effects.

use super::harness::*;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::TrackKind;
use slint::ComponentHandle;
use slint::platform::Key;
use std::cell::Cell;
use std::rc::Rc;

// ------------------------------------------------------------------ built-in devices

fn builtin_device(c: &Controller) -> Option<&dstudio_core::Device> {
    let t = track_of(c, TrackKind::Audio)?;
    c.project().tracks[t].devices.iter().find(|d| d.plugin.format == dstudio_core::PluginFormat::Builtin)
}

fn builtin_value(c: &Controller, param: &str) -> Option<f32> {
    let d = builtin_device(c)?;
    let def = dstudio_core::builtin::def_of(d)?;
    Some(def.value(d, def.param(param)?))
}

/// Window centre of knob `i` of a built-in card (ui/device_panel.slint KnobCell).
fn panel_knob_xy(cd: &crate::DeviceCard, i: usize) -> Option<(f32, f32)> {
    let k = slint::Model::row_data(&cd.knobs, i)?;
    let z = crate::devices_ui::panel::Z;
    Some(card_xy(cd, k.x + 31.0 * z, k.y + 16.0 * z))
}

fn builtin_of<'a>(c: &'a Controller, id: &str) -> Option<&'a dstudio_core::Device> {
    let t = track_of(c, TrackKind::Audio)?;
    c.project().tracks[t].devices.iter().find(|d| dstudio_core::builtin::def_of(d).is_some_and(|def| def.id == id))
}

/// Each other built-in: add it from the Built-in list, check its card, defaults and engine
/// state, drag its first knob (one undo step), then undo back to the empty chain.
pub(super) fn builtin_each_steps() -> Vec<Step> {
    use Step::*;
    let mut steps: Vec<Step> = vec![Do("builtins: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false)))];
    for def in dstudio_core::builtin::all()
        .iter()
        .filter(|d| ["distortion", "tapesaturation", "soft-clipper", "bitcrusher", "widener", "utility"].contains(&d.id))
    {
        let (id, name) = (def.id, def.name);
        let base = Rc::new(Cell::new(0usize));
        let before = Rc::new(Cell::new(0.0f32));
        let (b0, b1, b2, b3) = (base.clone(), base.clone(), base.clone(), base);
        let (v0, v1) = (before.clone(), before);
        steps.push(DoC(
            format!("{name}: Add device › Built-in › {name}").leak(),
            Box::new(move |a, ctl| {
                b0.set(ctl.borrow().doc.history_labels().len());
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                let add_x = add_card_x(a, ctl);
                click(a, bottom_x() + add_x + 60.0, bottom_y() + 34.5 + 56.5 + 11.0);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == name) {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ));
        steps.push(Check(
            format!("{name}: added at its defaults in one undo step; card drawn; engine live").leak(),
            Box::new(move |c, a| {
                let n = c.doc.history_labels().len();
                let label = format!("Add {name}");
                if n != b1.get() + 1 || c.doc.undo_label() != Some(label.as_str()) {
                    return Err(format!("history {} -> {n}, last {:?}", b1.get(), c.doc.undo_label()));
                }
                let d = builtin_of(c, id).ok_or("no device")?;
                let def = dstudio_core::builtin::def_of(d).ok_or("no def")?;
                if let Some(p) = def.params.iter().find(|p| def.value(d, p) != p.default) {
                    return Err(format!("{} = {} (default {})", p.id, def.value(d, p), p.default));
                }
                let cd = card_named(a, name).ok_or("no card")?;
                if !cd.builtin || slint::Model::row_count(&cd.knobs) == 0 {
                    return Err(format!("builtin {} knobs {}", cd.builtin, slint::Model::row_count(&cd.knobs)));
                }
                let errors = c.engine.plugin_load_errors();
                (!errors.iter().any(|(e, _)| *e == d.id)).then_some(()).ok_or(format!("load errors {errors:?}"))
            }),
        ));
        steps.push(DoC(
            format!("{name}: drag the first knob 40 px").leak(),
            Box::new(move |a, ctl| {
                let Some(cd) = card_named(a, name) else { return };
                let Some(k) = slint::Model::row_data(&cd.knobs, 0) else { return };
                {
                    let c = ctl.borrow();
                    let Some(d) = builtin_of(&c, id) else { return };
                    let def = dstudio_core::builtin::def_of(d).unwrap();
                    v0.set(def.value(d, &def.params[k.param as usize]));
                }
                if let Some((x, y)) = panel_knob_xy(&cd, 0) {
                    drag(a, x, y, x, if k.norm > 0.5 { y + 40.0 } else { y - 40.0 });
                }
            }),
        ));
        steps.push(Check(
            format!("{name}: the drag changed the first knob's parameter in ONE undo step").leak(),
            Box::new(move |c, a| {
                let n = c.doc.history_labels().len();
                if n != b2.get() + 2 || c.doc.undo_label() != Some("Device Parameter Change") {
                    return Err(format!("history {} -> {n}, last {:?}", b2.get() + 1, c.doc.undo_label()));
                }
                let cd = card_named(a, name).ok_or("no card")?;
                let k = slint::Model::row_data(&cd.knobs, 0).ok_or("no knob")?;
                let d = builtin_of(c, id).ok_or("no device")?;
                let def = dstudio_core::builtin::def_of(d).ok_or("no def")?;
                let v = def.value(d, &def.params[k.param as usize]);
                (v != v1.get()).then_some(()).ok_or(format!("value stayed {v}"))
            }),
        ));
        steps.push(Do(
            format!("{name}: ⌘Z twice").leak(),
            Box::new(|a| {
                key(a, "z", true, false);
                key(a, "z", true, false);
            }),
        ));
        steps.push(Check(
            format!("{name}: undo removes the device").leak(),
            Box::new(move |c, _| {
                let n = c.doc.history_labels().len();
                (builtin_of(c, id).is_none() && n == b3.get()).then_some(()).ok_or(format!("history {n}, want {}", b3.get()))
            }),
        ));
    }
    steps
}

/// The built-in Compressor driven through its generated panel (no plugins needed).
pub(super) fn builtin_device_steps() -> Vec<Step> {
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
    let (h0, h1, h2, h3, h4, h5, h6, h7, h8) = (h(), h(), h(), h(), h(), h(), h(), h(), h());
    vec![
        Do("builtin: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "builtin: select the first audio track, Devices tab, Add device › Built-in",
            Box::new(move |a, ctl| {
                let i = track_of(&ctl.borrow(), TrackKind::Audio).unwrap_or(0);
                click_track_header(a, ctl, i);
                if ctl.borrow().bottom_tab == crate::controller::BottomTab::Clip {
                    click(a, bottom_x() + 286.0 + 15.0, bottom_y() + 14.0);
                }
                h0.set(ctl.borrow().doc.history_labels().len());
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                let add_x = add_card_x(a, ctl);
                click(a, bottom_x() + add_x + 60.0, bottom_y() + 34.5 + 56.5 + 11.0);
            }),
        ),
        Check(
            "builtin: the Built-in list offers Compressor",
            Box::new(|_, a| {
                let items = devmenu_labels(a);
                (a.global::<Studio>().get_devmenu_open() && items.iter().any(|r| r.0 == "Compressor" && r.2))
                    .then_some(())
                    .ok_or(format!("items {items:?}"))
            }),
        ),
        Do(
            "builtin: pick Compressor",
            Box::new(|a| {
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == "Compressor") {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "builtin: Compressor added (AddDevice) at its defaults, one undo step; generated card has 7 knobs, 1 slider, a strip",
            Box::new(move |c, a| {
                one(&h1, c, "Add Compressor")?;
                let cd = card_named(a, "Compressor").ok_or("no card")?;
                let n = |m: usize| m;
                let ok = cd.builtin
                    && n(slint::Model::row_count(&cd.knobs)) == 7
                    && slint::Model::row_count(&cd.sliders) == 1
                    && cd.strip.visible
                    && approx(cd.width, 521.0 * crate::devices_ui::panel::Z, 0.01)
                    && builtin_value(c, "threshold") == Some(-24.0);
                ok.then_some(()).ok_or(format!("builtin {} knobs {} width {}", cd.builtin, slint::Model::row_count(&cd.knobs), cd.width))
            }),
        ),
        Check(
            "engine: the Compressor is live (readouts available, no load error)",
            Box::new(|c, _| {
                let id = builtin_device(c).ok_or("no device")?.id;
                let mut r = Vec::new();
                c.engine.builtin_readouts(id.0, &mut r).map_err(|e| e.to_string())?;
                let errors = c.engine.plugin_load_errors();
                (r.len() == 3 && !errors.iter().any(|(d, _)| *d == id)).then_some(()).ok_or(format!("readouts {r:?} errors {errors:?}"))
            }),
        ),
        DoC(
            "builtin: drag the Threshold knob up 40 px",
            Box::new(|a, _| {
                if let Some((x, y)) = card_named(a, "Compressor").and_then(|cd| panel_knob_xy(&cd, 0)) {
                    drag(a, x, y, x, y - 40.0);
                }
            }),
        ),
        Check(
            "builtin: Threshold −24 → −9 dB (40 px at 1/160 per px), ONE undo step for the drag",
            Box::new(move |c, a| {
                one(&h2, c, "Device Parameter Change")?;
                let v = builtin_value(c, "threshold").unwrap_or(f32::NAN);
                let shown = card_named(a, "Compressor")
                    .and_then(|cd| slint::Model::row_data(&cd.knobs, 0))
                    .map(|k| k.value.to_string())
                    .unwrap_or_default();
                (approx(v, -9.0, 0.05) && shown == "\u{2212}9.0 dB").then_some(()).ok_or(format!("threshold {v}, knob shows {shown:?}"))
            }),
        ),
        DoC(
            "builtin: double-click the Threshold knob",
            Box::new(|a, _| {
                if let Some((x, y)) = card_named(a, "Compressor").and_then(|cd| panel_knob_xy(&cd, 0)) {
                    double_click(a, x, y);
                }
            }),
        ),
        Check(
            "builtin: double-click reset Threshold to −24 dB, one undo step",
            Box::new(move |c, _| {
                one(&h3, c, "Device Parameter Change")?;
                let v = builtin_value(c, "threshold").unwrap_or(f32::NAN);
                (v == -24.0).then_some(()).ok_or(format!("threshold {v}"))
            }),
        ),
        DoC(
            "builtin: click › (next preset)",
            Box::new(|a, _| {
                if let Some(cd) = card_named(a, "Compressor") {
                    let z = crate::devices_ui::panel::Z;
                    // Header: next-preset arrow centre (fold, window, rule and nav from the right edge).
                    let (x, y) = card_xy(&cd, cd.width - 71.25 * z, 16.0 * z);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "builtin: first factory preset loaded (SetDeviceParams), one undo step, header names it",
            Box::new(move |c, a| {
                let def = dstudio_core::builtin::find("compressor").unwrap();
                let first = def.factory[0];
                one(&h4, c, &format!("Load Preset {}", first.name))?;
                let want = def.factory_values(&first);
                let d = builtin_device(c).ok_or("no device")?;
                let shown = card_named(a, "Compressor").map(|cd| cd.preset.to_string()).unwrap_or_default();
                (def.params.iter().all(|p| def.value(d, p) == want[p.id]) && shown == first.name)
                    .then_some(())
                    .ok_or(format!("preset {:?}, header {shown:?}", d.preset))
            }),
        ),
        DoC(
            "builtin: Sidechain menu, pick the Instrument track",
            Box::new(|a, ctl| {
                let (id, name) = {
                    let c = ctl.borrow();
                    let Some(d) = builtin_device(&c) else { return };
                    let Some(t) = track_of(&c, TrackKind::Instrument) else { return };
                    (d.id.0 as i32, c.project().tracks[t].name.clone())
                };
                a.global::<Studio>().invoke_panel_menu(id, -1, 600.0, 600.0);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == name) {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "builtin: sidechain source set and enabled in one undo step; the Gain pill is live",
            Box::new(move |c, a| {
                one(&h5, c, "Sidechain Change")?;
                let d = builtin_device(c).ok_or("no device")?;
                let inst = track_of(c, TrackKind::Instrument).map(|t| c.project().tracks[t].id);
                let pill = card_named(a, "Compressor").and_then(|cd| {
                    (0..slint::Model::row_count(&cd.picks)).filter_map(|i| slint::Model::row_data(&cd.picks, i)).find(|p| p.kind == 3)
                });
                (d.sidechain == inst && builtin_value(c, "sidechainEnable") == Some(1.0) && pill.is_some_and(|p| p.enabled))
                    .then_some(())
                    .ok_or(format!("sidechain {:?} enable {:?}", d.sidechain, builtin_value(c, "sidechainEnable")))
            }),
        ),
        Do("builtin: ⌘Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "builtin: undo removes the sidechain (source and enable)",
            Box::new(move |c, _| {
                let d = builtin_device(c).ok_or("no device")?;
                h6.set(c.doc.history_labels().len());
                (d.sidechain.is_none() && builtin_value(c, "sidechainEnable") == Some(0.0))
                    .then_some(())
                    .ok_or(format!("sidechain {:?}", d.sidechain))
            }),
        ),
        DoC(
            "builtin: pick the Instrument track as sidechain, then load the second factory preset",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let (Some(d), Some(t)) = (builtin_device(&c).map(|d| d.id), track_of(&c, TrackKind::Instrument)) else { return };
                let src = c.project().tracks[t].id;
                c.panel_set_sidechain(d, Some(src));
                c.panel_load_preset(d, 1);
            }),
        ),
        Check(
            "builtin: a preset keeps the sidechain source and its enable switch, and is not marked edited",
            Box::new(|c, a| {
                let d = builtin_device(c).ok_or("no device")?;
                let shown = card_named(a, "Compressor").map(|cd| cd.preset.to_string()).unwrap_or_default();
                (d.sidechain.is_some() && builtin_value(c, "sidechainEnable") == Some(1.0) && !shown.is_empty() && !shown.ends_with('*'))
                    .then_some(())
                    .ok_or(format!("sidechain {:?} enable {:?} header {shown:?}", d.sidechain, builtin_value(c, "sidechainEnable")))
            }),
        ),
        DoC(
            "builtin: reset Threshold, then drag it up 40 px as forty 1 px events",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(d) = builtin_device(&c).map(|d| d.id) else { return };
                c.panel_reset(d, 0);
                c.panel_drag(d, 0, 0, 0.0, 1.0 / 160.0, false);
                for _ in 0..40 {
                    c.panel_drag(d, 0, 1, 1.0, 1.0 / 160.0, false);
                }
                c.panel_drag(d, 0, 2, 0.0, 1.0 / 160.0, false);
            }),
        ),
        Check(
            "builtin: small drag events add up like one large event (−24 → −9 dB)",
            Box::new(|c, _| {
                let v = builtin_value(c, "threshold").unwrap_or(f32::NAN);
                approx(v, -9.0, 0.05).then_some(()).ok_or(format!("threshold {v}"))
            }),
        ),
        DoC(
            "builtin: drag Threshold 20 px, press Escape, release",
            Box::new(move |a, ctl| {
                h7.set(ctl.borrow().doc.history_labels().len());
                let Some(d) = builtin_device(&ctl.borrow()).map(|d| d.id) else { return };
                ctl.borrow_mut().panel_drag(d, 0, 0, 0.0, 1.0 / 160.0, false);
                ctl.borrow_mut().panel_drag(d, 0, 1, 20.0, 1.0 / 160.0, false);
                key(a, Key::Escape, false, false);
                ctl.borrow_mut().panel_drag(d, 0, 2, 0.0, 1.0 / 160.0, false);
            }),
        ),
        Check(
            "builtin: Escape cancels the drag (Threshold stays −9 dB, no undo step)",
            Box::new(move |c, _| {
                let v = builtin_value(c, "threshold").unwrap_or(f32::NAN);
                let n = c.doc.history_labels().len();
                (approx(v, -9.0, 0.05) && n == h8.get()).then_some(()).ok_or(format!("threshold {v}, history {} -> {n}", h8.get()))
            }),
        ),
    ]
}

fn analyzer_device<'a>(c: &'a Controller, id: &str) -> Option<&'a dstudio_core::Device> {
    let t = track_of(c, TrackKind::Audio)?;
    c.project().tracks[t].devices.iter().find(|d| d.plugin.format == dstudio_core::PluginFormat::Builtin && d.plugin.id == id)
}

/// Pitch Corrector, Tuner and Spectrum: added from the Built-in list's
/// definitions, generated cards with their analyzer fields, live engine
/// instances (readouts and analysis frames), latency reported for PDC, and
/// Key Follow (picking a Key while following the project turns Follow off
/// in one undo step).
pub(super) fn analyzer_device_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    let (h0, h1) = (hist.clone(), hist.clone());
    vec![
        DoC(
            "analyzers: select the audio track, clear its chain, add Pitch Corrector, Tuner and Spectrum",
            Box::new(move |a, ctl| {
                key(a, Key::Escape, false, false);
                let Some(i) = track_of(&ctl.borrow(), TrackKind::Audio) else { return };
                click_track_header(a, ctl, i);
                let mut c = ctl.borrow_mut();
                let t = c.project().tracks[i].id;
                let ids: Vec<dstudio_core::DeviceId> = c.project().tracks[i].devices.iter().map(|d| d.id).collect();
                for d in ids {
                    c.execute(dstudio_core::Command::RemoveDevice { device: d });
                }
                for id in ["pitch-corrector", "tuner", "spectrum"] {
                    if let Some(def) = dstudio_core::builtin::find(id) {
                        c.add_item_to_track(&crate::devices::Item::Builtin(def), t, None);
                    }
                }
                c.update_ui(a);
            }),
        ),
        Check(
            "analyzers: three cards with their canvases (Pitch trace, tuner, Spectrum) at the reference widths",
            Box::new(|_, a| {
                let z = crate::devices_ui::panel::Z;
                let want = [("Pitch Corrector", 375.0, "Pitch"), ("Tuner", 335.0, ""), ("Spectrum", 397.0, "Spectrum")];
                for (name, w, caption) in want {
                    let cd = card_named(a, name).ok_or(format!("no {name} card"))?;
                    if !(cd.builtin && cd.canvas.visible && cd.canvas.caption == caption && approx(cd.width, w * z, 0.01)) {
                        return Err(format!(
                            "{name}: builtin {} field {} caption {:?} width {}",
                            cd.builtin, cd.canvas.visible, cd.canvas.caption, cd.width
                        ));
                    }
                }
                Ok(())
            }),
        ),
        Check(
            "engine: the three are live (readouts, analysis frames, no load error); Pitch Corrector reports 1024 frames latency",
            Box::new(|c, _| {
                let errors = c.engine.plugin_load_errors();
                for id in ["pitch-corrector", "tuner", "spectrum"] {
                    let d = analyzer_device(c, id).ok_or(format!("no {id}"))?;
                    let (mut r, mut f) = (Vec::new(), Vec::new());
                    c.engine.builtin_readouts(d.id.0, &mut r).map_err(|e| format!("{id} readouts: {e}"))?;
                    c.engine.builtin_analysis(d.id.0, &mut f).map_err(|e| format!("{id} analysis: {e}"))?;
                    if errors.iter().any(|(e, _)| *e == d.id) {
                        return Err(format!("{id}: load error {errors:?}"));
                    }
                }
                let lat = analyzer_device(c, "pitch-corrector").map_or(0, |d| c.engine.plugin_latency(d.id));
                (lat == 1024).then_some(()).ok_or(format!("Pitch Corrector latency {lat} (want 1024 at 48 kHz)"))
            }),
        ),
        DoC(
            "analyzers: with no project key, pick Key E on the Pitch Corrector",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(d) = analyzer_device(&c, "pitch-corrector").map(|d| d.id) else { return };
                let key = dstudio_core::builtin::find("pitch-corrector").and_then(|def| def.index_of("key")).unwrap_or(0);
                c.panel_choice(d, key as i32, 4);
                c.update_ui(a);
            }),
        ),
        Check(
            "analyzers: nothing is followed without a project key: Key E, Follow stays Project",
            Box::new(|c, _| {
                let d = analyzer_device(c, "pitch-corrector").ok_or("no device")?;
                let def = dstudio_core::builtin::def_of(d).ok_or("no def")?;
                let v = |id: &str| def.param(id).map(|p| def.value(d, p));
                (v("key") == Some(4.0) && v("key_follow") == Some(1.0)).then_some(()).ok_or(format!(
                    "key {:?} follow {:?}",
                    v("key"),
                    v("key_follow")
                ))
            }),
        ),
        DoC(
            "analyzers: set the project key to A minor, then pick Key D on the following Pitch Corrector",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                c.execute(dstudio_core::Command::SetProjectKey { key: Some(dstudio_core::ProjectKey { root: 9, minor: true }) });
                h0.set(c.doc.history_labels().len());
                let Some(d) = analyzer_device(&c, "pitch-corrector").map(|d| d.id) else { return };
                let key = dstudio_core::builtin::find("pitch-corrector").and_then(|def| def.index_of("key")).unwrap_or(0);
                c.panel_choice(d, key as i32, 2);
                c.update_ui(a);
            }),
        ),
        Check(
            "analyzers: Follow → Manual, Key D, Scale Minor (the shown project scale) in ONE undo step",
            Box::new(move |c, _| {
                let d = analyzer_device(c, "pitch-corrector").ok_or("no device")?;
                let def = dstudio_core::builtin::def_of(d).ok_or("no def")?;
                let v = |id: &str| def.param(id).map(|p| def.value(d, p));
                let n = c.doc.history_labels().len();
                (n == h1.get() + 1 && v("key_follow") == Some(0.0) && v("key") == Some(2.0) && v("scale") == Some(2.0))
                    .then_some(())
                    .ok_or(format!("history {} -> {n}, follow {:?} key {:?} scale {:?}", h1.get(), v("key_follow"), v("key"), v("scale")))
            }),
        ),
        DoC(
            "analyzers: undo",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                c.update_ui(a);
            }),
        ),
        Check(
            "analyzers: undo restores Follow = Project",
            Box::new(|c, _| {
                let d = analyzer_device(c, "pitch-corrector").ok_or("no device")?;
                let def = dstudio_core::builtin::def_of(d).ok_or("no def")?;
                let f = def.param("key_follow").map(|p| def.value(d, p));
                (f == Some(1.0)).then_some(()).ok_or(format!("follow {f:?}"))
            }),
        ),
        DoC(
            "analyzers: remove the three devices and the project key",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.execute(dstudio_core::Command::SetProjectKey { key: None });
                for id in ["pitch-corrector", "tuner", "spectrum"] {
                    if let Some(d) = analyzer_device(&c, id).map(|d| d.id) {
                        c.execute(dstudio_core::Command::RemoveDevice { device: d });
                    }
                }
                c.update_ui(a);
            }),
        ),
        Check(
            "analyzers: the audio track's chain is empty again",
            Box::new(|c, _| {
                let t = track_of(c, TrackKind::Audio).ok_or("no audio track")?;
                let n = c.project().tracks[t].devices.len();
                (n == 0 && c.project().transport.key.is_none())
                    .then_some(())
                    .ok_or(format!("{n} devices left, key {:?}", c.project().transport.key))
            }),
        ),
    ]
}

/// Built-in device of definition `id` on the first audio track.
fn builtin_def_of<'a>(c: &'a Controller, id: &str) -> Option<(&'a dstudio_core::Device, &'static dstudio_core::builtin::DeviceDef)> {
    let t = track_of(c, TrackKind::Audio)?;
    c.project().tracks[t].devices.iter().find_map(|d| dstudio_core::builtin::def_of(d).filter(|def| def.id == id).map(|def| (d, def)))
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Character and Multiband Compressor: added from the Built-in list, live in the engine,
/// and their custom controls (Opto latch, band selector) drive the card.
pub(super) fn dynamics_device_steps() -> Vec<Step> {
    use Step::*;
    let mut v = Vec::new();
    for (id, name, readouts) in
        [("character-compressor", "Character Compressor", 4usize), ("multiband-compressor", "Multiband Compressor", 8)]
    {
        let hist = Rc::new(Cell::new(0usize));
        let h0 = hist.clone();
        v.push(DoC(
            format!("dynamics: Add device › Built-in › {name}").leak(),
            Box::new(move |a, ctl| {
                h0.set(ctl.borrow().doc.history_labels().len());
                key(a, Key::Escape, false, false);
                let add_x = add_card_x(a, ctl);
                click(a, bottom_x() + add_x + 60.0, bottom_y() + 34.5 + 56.5 + 11.0);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == name) {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ));
        v.push(Check(
            format!("dynamics: {name} added in one undo step, card built, engine live ({readouts} readouts)").leak(),
            Box::new(move |c, a| {
                let n = c.doc.history_labels().len();
                if n != hist.get() + 1 || c.doc.undo_label() != Some(&format!("Add {name}")) {
                    return Err(format!("history {} -> {n}, last {:?}", hist.get(), c.doc.undo_label()));
                }
                let d = builtin_of(c, id).ok_or("no device")?;
                let cd = card_named(a, name).ok_or("no card")?;
                let mut r = Vec::new();
                c.engine.builtin_readouts(d.id.0, &mut r).map_err(|e| e.to_string())?;
                let errors = c.engine.plugin_load_errors();
                let ok = cd.builtin
                    && slint::Model::row_count(&cd.knobs) >= 6
                    && (cd.strip.visible || cd.bands.visible)
                    && r.len() == readouts
                    && !errors.iter().any(|(e, _)| *e == d.id);
                ok.then_some(()).ok_or(format!("knobs {} readouts {r:?} errors {errors:?}", slint::Model::row_count(&cd.knobs)))
            }),
        ));
    }
    v.push(DoC(
        "dynamics: Character Compressor model › Opto",
        Box::new(|_, ctl| {
            let mut c = ctl.borrow_mut();
            let Some(d) = builtin_of(&c, "character-compressor").map(|d| d.id) else { return };
            let def = dstudio_core::builtin::find("character-compressor").unwrap();
            let i = def.params.iter().position(|p| p.id == "model").unwrap_or(0) as i32;
            let opto = def.param("model").and_then(|p| p.choices.iter().position(|c| *c == "Opto")).unwrap_or(0) as i32;
            c.panel_choice(d, i, opto);
        }),
    ));
    v.push(Check(
        "dynamics: Opto shows the Comp/Limit latch in the dial row",
        Box::new(|_, a| {
            let cd = card_named(a, "Character Compressor").ok_or("no card")?;
            let latch = (0..slint::Model::row_count(&cd.knobs)).filter_map(|i| slint::Model::row_data(&cd.knobs, i)).find(|k| k.face == 2);
            latch.is_some_and(|k| k.value == "Comp" || k.value == "Limit").then_some(()).ok_or("no latch".into())
        }),
    ));
    v.push(DoC(
        "dynamics: Multiband band selector › Mid",
        Box::new(|a, ctl| {
            let Some(d) = builtin_of(&ctl.borrow(), "multiband-compressor").map(|d| d.id.0 as i32) else { return };
            a.global::<Studio>().invoke_panel_view(d, 1, 1.0);
        }),
    ));
    v.push(Check(
        "dynamics: the Threshold knob follows the Mid band (−20.0 dB)",
        Box::new(|_, a| {
            let cd = card_named(a, "Multiband Compressor").ok_or("no card")?;
            let k = slint::Model::row_data(&cd.knobs, 0).ok_or("no knob")?;
            (k.label == "Threshold" && k.value == "\u{2212}20.0 dB").then_some(()).ok_or(format!("{} {}", k.label, k.value))
        }),
    ));
    // Leave the chain as the later sections expect it (their clicks assume its width).
    v.push(DoC(
        "dynamics: remove both devices again",
        Box::new(|a, ctl| {
            let mut c = ctl.borrow_mut();
            for id in ["character-compressor", "multiband-compressor"] {
                if let Some(d) = builtin_of(&c, id).map(|d| d.id) {
                    c.execute(dstudio_core::Command::RemoveDevice { device: d });
                }
            }
            c.update_ui(a);
        }),
    ));
    v.push(Check(
        "dynamics: both devices are gone",
        Box::new(|c, _| {
            (builtin_of(c, "character-compressor").is_none() && builtin_of(c, "multiband-compressor").is_none())
                .then_some(())
                .ok_or("still in the chain".into())
        }),
    ));
    v
}

/// The dynamics built-ins (limiter, gate, glue, transient shaper, mastering
/// limiter): each added from Add device › Built-in with its generated card and a
/// live engine instance, then the gestures the generic panel gained for them:
/// a style choice that writes its overlays, the strip's Alt+drag of two lines,
/// and latches (one undo step each).
pub(super) fn limiter_family_steps() -> Vec<Step> {
    use Step::*;
    fn clear_audio_chain(a: &AppWindow, ctl: &Ctl) {
        let Some(t) = track_of(&ctl.borrow(), TrackKind::Audio) else { return };
        click_track_header(a, ctl, t);
        let mut c = ctl.borrow_mut();
        let ids: Vec<dstudio_core::DeviceId> = c.project().tracks[t].devices.iter().map(|d| d.id).collect();
        for d in ids {
            c.execute(dstudio_core::Command::RemoveDevice { device: d });
        }
        c.update_ui(a);
    }
    let mut out = vec![DoC("dynamics: select the audio track and clear its chain", Box::new(clear_audio_chain))];
    for id in ["limiter", "gate", "glue-compressor", "transient-shaper", "mastering-limiter"] {
        let def = dstudio_core::builtin::find(id).expect("registered");
        let name = def.name;
        out.push(DoC(
            leak(format!("{id}: Add device › Built-in, pick {name}")),
            Box::new(move |a, ctl| {
                key(a, Key::Escape, false, false);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                let add_x = add_card_x(a, ctl);
                click(a, bottom_x() + add_x + 60.0, bottom_y() + 34.5 + 56.5 + 11.0);
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == name) {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ));
        out.push(Check(
            leak(format!(
                "{id}: added at its defaults in one undo step; card has its knobs, sliders, view and width; engine instance live"
            )),
            Box::new(move |c, a| {
                let (d, def) = builtin_def_of(c, id).ok_or("not added")?;
                let cd = card_named(a, name).ok_or("no card")?;
                let knobs: usize = def.layout.clusters.iter().map(|k| k.len()).sum();
                let mut r = Vec::new();
                c.engine.builtin_readouts(d.id.0, &mut r).map_err(|e| e.to_string())?;
                let errors = c.engine.plugin_load_errors();
                let ok = c.doc.undo_label() == Some(&format!("Add {name}"))
                    && def.params.iter().all(|p| def.value(d, p) == p.default)
                    && slint::Model::row_count(&cd.knobs) == knobs
                    && slint::Model::row_count(&cd.sliders) == def.layout.sliders.len()
                    && (cd.strip.visible || slint::Model::row_count(&cd.canvas.paths) > 0)
                    && approx(cd.width, def.layout.width() * crate::devices_ui::panel::Z, 0.01)
                    && r.len() == 3
                    && !errors.iter().any(|(e, _)| *e == d.id);
                ok.then_some(()).ok_or(format!(
                    "undo {:?} knobs {} sliders {} strip {} width {} readouts {r:?}",
                    c.doc.undo_label(),
                    slint::Model::row_count(&cd.knobs),
                    slint::Model::row_count(&cd.sliders),
                    cd.strip.visible,
                    cd.width
                ))
            }),
        ));
    }
    let undo_len = Rc::new(Cell::new(0usize));
    let (u0, u1, u2, u3, u4, u5) =
        (undo_len.clone(), undo_len.clone(), undo_len.clone(), undo_len.clone(), undo_len.clone(), undo_len.clone());
    let param = |c: &Controller, dev: &str, p: &str| builtin_def_of(c, dev).and_then(|(d, def)| Some(def.value(d, def.param(p)?)));
    let invoke = |dev: &'static str, f: fn(&Studio, i32, &'static dstudio_core::builtin::DeviceDef)| -> Box<dyn Fn(&AppWindow, &Ctl)> {
        Box::new(move |a, ctl| {
            let Some((id, def)) = builtin_def_of(&ctl.borrow(), dev).map(|(d, def)| (d.id.0 as i32, def)) else { return };
            f(&a.global::<Studio>(), id, def);
        })
    };
    out.push(DoC(
        "mastering-limiter: pick Style › Loud",
        Box::new(move |a, ctl| {
            u0.set(ctl.borrow().doc.history_labels().len());
            invoke("mastering-limiter", |s, id, def| s.invoke_panel_choice(id, def.index_of("style").map_or(-1, |i| i as i32), 1))(a, ctl);
        }),
    ));
    out.push(Check(
        "mastering-limiter: the style and its overlay values (times, links, auto release) change in ONE undo step",
        Box::new(move |c, _| {
            let (d, def) = builtin_def_of(c, "mastering-limiter").ok_or("no device")?;
            let want = def.choice_values("style", 1.0);
            let n = c.doc.history_labels().len();
            (n == u1.get() + 1 && want.len() > 1 && want.iter().all(|(k, v)| def.value(d, def.param(k).unwrap()) == *v))
                .then_some(())
                .ok_or(format!("history {} -> {n}, want {want:?}", u1.get()))
        }),
    ));
    out.push(DoC(
        "mastering-limiter: Alt+drag the strip lines down 20 px (threshold and ceiling together)",
        Box::new(move |a, ctl| {
            u2.set(ctl.borrow().doc.history_labels().len());
            let Some((id, rate)) = builtin_def_of(&ctl.borrow(), "mastering-limiter")
                .and_then(|(d, _)| Some((d.id.0 as i32, card_named(a, "Mastering Limiter")?.strip.thresh_rate)))
            else {
                return;
            };
            let s = a.global::<Studio>();
            let def = dstudio_core::builtin::find("mastering-limiter").unwrap();
            let (t, ce) = (def.index_of("threshold").unwrap() as i32, def.index_of("ceiling").unwrap() as i32);
            s.invoke_panel_drag_pair(id, t, ce, 0, 0.0, rate, false);
            for _ in 0..4 {
                s.invoke_panel_drag_pair(id, t, ce, 1, -5.0, rate, false);
            }
            s.invoke_panel_drag_pair(id, t, ce, 2, 0.0, rate, false);
        }),
    ));
    out.push(Check(
        "mastering-limiter: both lines moved down by the same dB, ONE undo step",
        Box::new(move |c, _| {
            let (t, ce) = (
                param(c, "mastering-limiter", "threshold").unwrap_or(f32::NAN),
                param(c, "mastering-limiter", "ceiling").unwrap_or(f32::NAN),
            );
            let n = c.doc.history_labels().len();
            (n == u3.get() + 1 && t < -1.0 && approx(t, ce + 1.0, 0.051))
                .then_some(())
                .ok_or(format!("history {} -> {n}, threshold {t} ceiling {ce}", u3.get()))
        }),
    ));
    out.push(Check(
        "mastering-limiter: Auto Release is a right-aligned picker latch reading \"Auto Release On\"",
        Box::new(|_, a| {
            let cd = card_named(a, "Mastering Limiter").ok_or("no card")?;
            let picks: Vec<_> = (0..slint::Model::row_count(&cd.picks)).filter_map(|i| slint::Model::row_data(&cd.picks, i)).collect();
            let latch = picks.iter().position(|p| p.kind == 5).ok_or("no latch")?;
            let p = &picks[latch];
            let label = p.label.to_string();
            (picks[..latch].iter().any(|q| q.kind == 4) && p.selected == 1 && label == "Auto Release On")
                .then_some(())
                .ok_or(format!("label {label:?}"))
        }),
    ));
    out.push(DoC(
        "transient-shaper: switch the Clip latch on (panel-choice)",
        Box::new(move |a, ctl| {
            u4.set(ctl.borrow().doc.history_labels().len());
            invoke("transient-shaper", |s, id, def| s.invoke_panel_choice(id, def.index_of("clip").map_or(-1, |i| i as i32), 1))(a, ctl);
        }),
    ));
    out.push(Check(
        "transient-shaper: Clip on in one undo step; its dial cell is a latch reading On",
        Box::new(move |c, a| {
            let n = c.doc.history_labels().len();
            let cd = card_named(a, "Transient Shaper").ok_or("no card")?;
            let k = (0..slint::Model::row_count(&cd.knobs))
                .filter_map(|i| slint::Model::row_data(&cd.knobs, i))
                .find(|k| k.face == 2)
                .ok_or("no latch")?;
            (n == u5.get() + 1
                && c.doc.undo_label() == Some("Device Parameter Change")
                && param(c, "transient-shaper", "clip") == Some(1.0)
                && k.norm > 0.5
                && k.value == "On")
                .then_some(())
                .ok_or(format!("history {} -> {n}, clip {:?}", u5.get(), param(c, "transient-shaper", "clip")))
        }),
    ));
    out.push(DoC("dynamics: remove the section's devices", Box::new(clear_audio_chain)));
    out.push(Check(
        "dynamics: the audio track's chain is empty again",
        Box::new(|c, _| {
            let n = track_of(c, TrackKind::Audio).map_or(usize::MAX, |t| c.project().tracks[t].devices.len());
            (n == 0).then_some(()).ok_or(format!("{n} devices left"))
        }),
    ));
    out
}

// ------------------------------------------------------------------ custom device views

fn device_of<'a>(c: &'a Controller, id: &str) -> Option<&'a dstudio_core::Device> {
    let t = track_of(c, TrackKind::Audio)?;
    c.project().tracks[t].devices.iter().find(|d| dstudio_core::builtin::def_of(d).is_some_and(|def| def.id == id))
}

fn value_of(c: &Controller, device: &str, param: &str) -> Option<f32> {
    let d = device_of(c, device)?;
    let def = dstudio_core::builtin::def_of(d)?;
    Some(def.value(d, def.param(param)?))
}

/// A pointer event on a custom view at a card-relative point (pt at 100%).
fn field_event(a: &AppWindow, ctl: &Ctl, device: &str, kind: i32, x: f32, y: f32) {
    let Some(id) = device_of(&ctl.borrow(), device).map(|d| d.id.0 as i32) else { return };
    let z = crate::devices_ui::panel::Z;
    a.global::<Studio>().invoke_panel_editor(id, kind, x * z, y * z - 27.0, 600.0, 400.0, false, false, 0.0);
}

/// Window click on the Trance Gate's ring hole (no action): gives its field keyboard focus.
fn focus_trance_gate(a: &AppWindow) {
    if let Some(cd) = card_named(a, "Trance Gate") {
        let z = crate::devices_ui::panel::Z;
        let (x, y) = card_xy(&cd, 98.0 * z, 157.5 * z + 30.0 * z);
        click(a, x, y);
    }
}

/// Trance Gate ring: card point (pt at 100%) in the middle of step i of 16.
fn ring_xy(i: usize) -> (f32, f32) {
    let a = std::f32::consts::TAU * (i as f32 + 0.5) / 16.0;
    let r = 0.8 * 83.0;
    (98.0 + r * a.sin(), 157.5 - r * a.cos())
}

/// Trance Gate and Shaper: added from the Built-in list, then driven through their custom views.
pub(super) fn custom_view_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    let mask0 = Rc::new(Cell::new(0u32));
    fn grew(hc: &Rc<Cell<usize>>, c: &Controller, n: usize) -> Result<(), String> {
        let now = c.doc.history_labels().len();
        let was = hc.get();
        hc.set(now);
        (now == was + n).then_some(()).ok_or(format!("history {was} -> {now} (want +{n}), last {:?}", c.doc.undo_label()))
    }
    fn mask(c: &Controller) -> u32 {
        dstudio_core::builtin::trance_gate::mask(
            value_of(c, "trance-gate", "p1_lo").unwrap_or(0.0),
            value_of(c, "trance-gate", "p1_hi").unwrap_or(0.0),
        )
    }
    fn act(ctl: &Ctl, a: &AppWindow, f: impl FnOnce(&AppWindow, &Controller) -> Vec<(i32, f32, f32)>, device: &str) {
        let events = f(a, &ctl.borrow());
        for (kind, x, y) in events {
            field_event(a, ctl, device, kind, x, y);
        }
        if let Ok(mut c) = ctl.try_borrow_mut() {
            c.update_ui(a);
        }
    }
    let (h0, h1, h2, h3, h4, h5, h6, h7) =
        (hist.clone(), hist.clone(), hist.clone(), hist.clone(), hist.clone(), hist.clone(), hist.clone(), hist.clone());
    let (m0, m1, m2, m3) = (mask0.clone(), mask0.clone(), mask0.clone(), mask0.clone());
    vec![
        Do("views: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "views: select the first audio track, clear its chain, add Trance Gate and Shaper",
            Box::new(move |a, ctl| {
                let Some(i) = track_of(&ctl.borrow(), TrackKind::Audio) else { return };
                click_track_header(a, ctl, i);
                let mut c = ctl.borrow_mut();
                let ids: Vec<dstudio_core::DeviceId> = c.project().tracks[i].devices.iter().map(|d| d.id).collect();
                for d in ids {
                    c.execute(dstudio_core::Command::RemoveDevice { device: d });
                }
                h0.set(c.doc.history_labels().len());
                let t = c.project().tracks[i].id;
                for id in ["trance-gate", "shaper"] {
                    let def = dstudio_core::builtin::find(id).expect("registered");
                    c.add_item_to_track(&crate::devices::Item::Builtin(def), t, None);
                }
                c.update_ui(a);
            }),
        ),
        Check(
            "views: both added (two undo steps); cards are 528 / 501 pt with an interactive canvas, 6 / 4 knobs on the dial row; engine loaded them",
            Box::new(move |c, a| {
                grew(&h1, c, 2)?;
                let z = crate::devices_ui::panel::Z;
                let tg = card_named(a, "Trance Gate").ok_or("no Trance Gate card")?;
                let sh = card_named(a, "Shaper").ok_or("no Shaper card")?;
                let errors = c.engine.plugin_load_errors();
                let ok = tg.canvas.visible
                    && sh.canvas.visible
                    && approx(tg.width, 528.0 * z, 0.01)
                    && approx(sh.width, 501.0 * z, 0.01)
                    && slint::Model::row_count(&tg.knobs) == 6
                    && slint::Model::row_count(&sh.knobs) == 4
                    && slint::Model::row_count(&tg.canvas.paths) > 10
                    && slint::Model::row_count(&sh.canvas.paths) > 10
                    && tg.canvas.interactive
                    && sh.canvas.interactive
                    && [&tg.knobs, &sh.knobs]
                        .iter()
                        .all(|k| slint::Model::iter(*k).all(|k| approx(k.y, crate::devices_ui::panel::DIAL_Y * z, 0.01)))
                    && ["trance-gate", "shaper"].iter().all(|id| device_of(c, id).is_some_and(|d| !errors.iter().any(|(e, _)| *e == d.id)));
                ok.then_some(())
                    .ok_or(format!("tg {} {} sh {} {} errors {errors:?}", tg.width, tg.canvas.visible, sh.width, sh.canvas.visible))
            }),
        ),
        DoC(
            "views: click step 1 on the Trance Gate ring",
            Box::new(move |a, ctl| {
                m0.set(mask(&ctl.borrow()));
                act(
                    ctl,
                    a,
                    |_, _| {
                        let (x, y) = ring_xy(0);
                        vec![(0, x, y), (2, x, y)]
                    },
                    "trance-gate",
                );
            }),
        ),
        Check(
            "views: step 1 toggled, one undo step",
            Box::new(move |c, _| {
                grew(&h2, c, 1)?;
                let (was, now) = (m1.get(), mask(c));
                (now == was ^ 1).then_some(()).ok_or(format!("mask {was:#x} -> {now:#x}"))
            }),
        ),
        DoC(
            "views: paint steps 2-4 in one drag",
            Box::new(move |a, ctl| {
                m2.set(mask(&ctl.borrow()));
                act(
                    ctl,
                    a,
                    |_, _| {
                        let ((x1, y1), (x2, y2), (x3, y3)) = (ring_xy(1), ring_xy(2), ring_xy(3));
                        vec![(0, x1, y1), (1, x2, y2), (1, x3, y3), (2, x3, y3)]
                    },
                    "trance-gate",
                );
            }),
        ),
        Check(
            "views: steps 2-4 all take the first step's new state, ONE undo step",
            Box::new(move |c, _| {
                grew(&h3, c, 1)?;
                let (was, now) = (m3.get(), mask(c));
                let want = if was >> 1 & 1 == 1 { was & !0b1110 } else { was | 0b1110 };
                (now == want).then_some(()).ok_or(format!("mask {was:#x} -> {now:#x}, want {want:#x}"))
            }),
        ),
        DoC(
            "views: paint steps 6-7, press Escape before release",
            Box::new(move |a, ctl| {
                focus_trance_gate(a);
                act(
                    ctl,
                    a,
                    |_, _| {
                        let ((x1, y1), (x2, y2)) = (ring_xy(5), ring_xy(6));
                        vec![(0, x1, y1), (1, x2, y2)]
                    },
                    "trance-gate",
                );
                key(a, Key::Escape, false, false);
                act(ctl, a, |_, _| vec![(2, 0.0, 0.0)], "trance-gate");
            }),
        ),
        Check("views: Escape cancels the paint (no undo step)", Box::new(move |c, _| grew(&h4, c, 0))),
        DoC(
            "views: drag the Shaper's middle point down 40 px",
            Box::new(|a, ctl| {
                act(
                    ctl,
                    a,
                    |_, _| {
                        let (x, y) = (48.0 + 0.5 * 435.0, 108.0);
                        let d = 40.0 / crate::devices_ui::panel::Z;
                        vec![(0, x, y), (1, x, y + d / 2.0), (1, x, y + d), (2, x, y + d)]
                    },
                    "shaper",
                );
            }),
        ),
        Check(
            "views: the point follows (Volume 100% -> about 51%), one undo step",
            Box::new(move |c, _| {
                grew(&h5, c, 1)?;
                let v = value_of(c, "shaper", "vol_p2_y").unwrap_or(f32::NAN);
                approx(v, 51.0, 1.5).then_some(()).ok_or(format!("vol_p2_y {v}"))
            }),
        ),
        DoC(
            "views: Shaper › Filter tab, switch the lane on, pick the second library shape",
            Box::new(|a, ctl| {
                act(
                    ctl,
                    a,
                    |_, _| vec![(0, 291.5 + 30.0, 50.0), (2, 291.5 + 30.0, 50.0), (0, 291.5, 50.0), (2, 291.5, 50.0), (0, 60.0, 81.0)],
                    "shaper",
                );
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == dstudio_core::builtin::shaper::SHAPES[4][1].name) {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "views: Filter lane on and shaped (two undo steps); the strip names the shape",
            Box::new(move |c, _| {
                grew(&h6, c, 2)?;
                let d = device_of(c, "shaper").ok_or("no shaper")?;
                let def = dstudio_core::builtin::def_of(d).ok_or("no def")?;
                let pts = dstudio_core::builtin::shaper::lane_points(&def.values(d), 4);
                let name = dstudio_core::builtin::shaper::matching_shape(4, &pts);
                (value_of(c, "shaper", "filter_on") == Some(1.0) && name == Some(dstudio_core::builtin::shaper::SHAPES[4][1].name))
                    .then_some(())
                    .ok_or(format!("filter_on {:?} shape {name:?}", value_of(c, "shaper", "filter_on")))
            }),
        ),
        Do(
            "views: click the Trance Gate's ring hole, ⌘Z",
            Box::new(|a| {
                focus_trance_gate(a);
                key(a, "z", true, false);
            }),
        ),
        Check(
            "views: undo restores the Filter lane's default shape",
            Box::new(move |c, _| {
                h7.set(c.doc.history_labels().len());
                let d = device_of(c, "shaper").ok_or("no shaper")?;
                let def = dstudio_core::builtin::def_of(d).ok_or("no def")?;
                let pts = dstudio_core::builtin::shaper::lane_points(&def.values(d), 4);
                let name = dstudio_core::builtin::shaper::matching_shape(4, &pts);
                (name == Some(dstudio_core::builtin::shaper::SHAPES[4][0].name)).then_some(()).ok_or(format!("shape {name:?}"))
            }),
        ),
        DoC(
            "views: remove Trance Gate and Shaper",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let ids: Vec<dstudio_core::DeviceId> =
                    ["trance-gate", "shaper"].iter().filter_map(|id| device_of(&c, id).map(|d| d.id)).collect();
                for d in ids {
                    c.execute(dstudio_core::Command::RemoveDevice { device: d });
                }
                c.update_ui(a);
            }),
        ),
        Check(
            "views: the audio track's chain is empty again",
            Box::new(|c, _| {
                let t = track_of(c, TrackKind::Audio).ok_or("no audio track")?;
                let n = c.project().tracks[t].devices.len();
                (n == 0).then_some(()).ok_or(format!("{n} devices left"))
            }),
        ),
    ]
}

/// The restoration devices (De-Clipper, De-Esser, De-Hummer, De-Noiser): each one is added
/// through Add device › Built-in, checked against its definition and the engine, and its field
/// is dragged with real pointer events (one undo step), then undone.
pub(super) fn restoration_device_steps() -> Vec<Step> {
    use Step::*;
    // (display name, id, readouts, field drag in px, params the drag must move)
    type Moves = &'static [&'static str];
    const DEVICES: [(&str, &str, usize, (f32, f32), Moves); 4] = [
        ("De-Clipper", "declipper", 0, (40.0, 0.0), &["threshold"]),
        ("De-Esser", "deesser", 49, (30.0, 20.0), &["frequency", "reduction"]),
        ("De-Hummer", "dehummer", 48, (-30.0, 20.0), &["frequency", "depth"]),
        ("De-Noiser", "denoiser", 49, (0.0, -20.0), &["threshold"]),
    ];
    fn device<'a>(c: &'a Controller, id: &str) -> Option<&'a dstudio_core::Device> {
        let t = track_of(c, TrackKind::Audio)?;
        c.project().tracks[t].devices.iter().find(|d| d.plugin.format == dstudio_core::PluginFormat::Builtin && d.plugin.id == id)
    }
    fn value(c: &Controller, id: &str, param: &str) -> Option<f32> {
        let d = device(c, id)?;
        let def = dstudio_core::builtin::def_of(d)?;
        Some(def.value(d, def.param(param)?))
    }
    let mut steps = Vec::new();
    for (name, id, readouts, (dx, dy), moves) in DEVICES {
        let hist = Rc::new(Cell::new(0usize));
        let (h0, h1, h2, h3) = (hist.clone(), hist.clone(), hist.clone(), hist.clone());
        steps.push(DoC(
            leak(format!("restoration: clear the audio track's chain, open Add device › Built-in for {name}")),
            Box::new(move |a, ctl| {
                key(a, Key::Escape, false, false);
                let i = track_of(&ctl.borrow(), TrackKind::Audio).unwrap_or(0);
                click_track_header(a, ctl, i);
                {
                    let mut c = ctl.borrow_mut();
                    let ids: Vec<dstudio_core::DeviceId> = c.project().tracks[i].devices.iter().map(|d| d.id).collect();
                    for d in ids {
                        c.execute(dstudio_core::Command::RemoveDevice { device: d });
                    }
                    h0.set(c.doc.history_labels().len());
                    c.update_ui(a);
                }
                let add_x = add_card_x(a, ctl);
                click(a, bottom_x() + add_x + 60.0, bottom_y() + 34.5 + 56.5 + 11.0);
            }),
        ));
        steps.push(Do(
            leak(format!("restoration: pick {name}")),
            Box::new(move |a| {
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == name && r.2) {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ));
        steps.push(Check(
            leak(format!("restoration: {name} added at its defaults (one undo step); card follows the definition (width, knobs, field)")),
            Box::new(move |c, a| {
                let n = c.doc.history_labels().len();
                let want = format!("Add {name}");
                if n != h1.get() + 1 || c.doc.undo_label() != Some(want.as_str()) {
                    return Err(format!("history {} -> {n}, last {:?}", h1.get(), c.doc.undo_label()));
                }
                let def = dstudio_core::builtin::find(id).ok_or("not registered")?;
                let d = device(c, id).ok_or("not in the chain")?;
                let cd = card_named(a, name).ok_or("no card")?;
                let knobs: usize = def.layout.clusters.iter().map(|c| c.len()).sum();
                let ok = cd.builtin
                    && cd.canvas.visible
                    && slint::Model::row_count(&cd.knobs) == knobs
                    && approx(cd.width, def.layout.width() * crate::devices_ui::panel::Z, 0.01)
                    && def.params.iter().all(|p| def.value(d, p) == p.default);
                ok.then_some(()).ok_or(format!(
                    "knobs {} width {} field {}",
                    slint::Model::row_count(&cd.knobs),
                    cd.width,
                    cd.canvas.visible
                ))
            }),
        ));
        steps.push(Check(
            leak(format!("engine: {name} is live with {readouts} readouts (spectrum bands where the field draws one)")),
            Box::new(move |c, _| {
                let d = device(c, id).ok_or("no device")?.id;
                let mut r = Vec::new();
                c.engine.builtin_readouts(d.0, &mut r).map_err(|e| e.to_string())?;
                let errors = c.engine.plugin_load_errors();
                (r.len() == readouts && !errors.iter().any(|(e, _)| *e == d))
                    .then_some(())
                    .ok_or(format!("readouts {} errors {errors:?}", r.len()))
            }),
        ));
        steps.push(DoC(
            leak(format!("restoration: drag {name}'s field ({dx:+}, {dy:+}) px")),
            Box::new(move |a, ctl| {
                h2.set(ctl.borrow().doc.history_labels().len());
                let Some(cd) = card_named(a, name) else { return };
                let f = &cd.canvas;
                // The De-Esser grabs its band handle (the circle path "M{x - r} {y} a..."), the
                // De-Noiser its threshold line; the others drag the plane.
                let handle = || {
                    let p = slint::Model::iter(&f.paths).find(|p| p.commands.contains(" a"))?;
                    let mut n = p.commands.trim_start_matches('M').split_whitespace().map(|t| t.parse::<f32>().unwrap_or(0.0));
                    Some((n.next()? + 5.0 * crate::devices_ui::panel::Z, n.next()?))
                };
                let (wx, wy) = match id {
                    "deesser" => handle().unwrap_or((0.0, 0.0)),
                    "denoiser" => (f.w * 0.75, slint::Model::row_data(&f.grips, 0).map_or(0.0, |p| p.y)),
                    _ => (f.w / 2.0, (f.h - f.well_y) / 2.0),
                };
                let (x, y) = card_xy(&cd, f.x + wx, f.y + f.well_y + wy);
                drag(a, x, y, x + dx, y + dy);
            }),
        ));
        steps.push(Check(
            leak(format!("restoration: the {name} field gesture moved {moves:?} in ONE undo step")),
            Box::new(move |c, _| {
                let n = c.doc.history_labels().len();
                if n != h3.get() + 1 || c.doc.undo_label() != Some("Device Parameter Change") {
                    return Err(format!("history {} -> {n}, last {:?}", h3.get(), c.doc.undo_label()));
                }
                let def = dstudio_core::builtin::find(id).ok_or("not registered")?;
                let still: Vec<&str> = moves.iter().copied().filter(|p| value(c, id, p) == def.param(p).map(|p| p.default)).collect();
                still.is_empty().then_some(()).ok_or(format!("unchanged: {still:?}"))
            }),
        ));
        steps.push(Do(leak(format!("restoration: ⌘Z after the {name} gesture")), Box::new(|a| key(a, "z", true, false))));
        steps.push(Check(
            leak(format!("restoration: undo restores every {name} parameter")),
            Box::new(move |c, _| {
                let def = dstudio_core::builtin::find(id).ok_or("not registered")?;
                let d = device(c, id).ok_or("no device")?;
                let off: Vec<&str> = def.params.iter().filter(|p| def.value(d, p) != p.default).map(|p| p.id).collect();
                let vals: Vec<(&str, f32)> = def.params.iter().map(|p| (p.id, def.value(d, p))).collect();
                off.is_empty().then_some(()).ok_or(format!(
                    "not at default: {off:?} values {vals:?} history {:?}",
                    c.doc.history_labels().iter().rev().take(4).collect::<Vec<_>>()
                ))
            }),
        ));
    }
    // The De-Esser's Listen latch in the dial row (the De-Esser is still in the chain from above).
    let hl = Rc::new(Cell::new(0usize));
    let hl2 = hl.clone();
    steps.push(DoC(
        "restoration: click the De-Esser's Listen latch",
        Box::new(move |a, ctl| {
            {
                let mut c = ctl.borrow_mut();
                let Some(t) = track_of(&c, TrackKind::Audio) else { return };
                let ids: Vec<dstudio_core::DeviceId> = c.project().tracks[t].devices.iter().map(|d| d.id).collect();
                for d in ids {
                    c.execute(dstudio_core::Command::RemoveDevice { device: d });
                }
                let tid = c.project().tracks[t].id;
                let def = dstudio_core::builtin::find("deesser").expect("registered");
                c.add_item_to_track(&crate::devices::Item::Builtin(def), tid, None);
                hl.set(c.doc.history_labels().len());
                c.update_ui(a);
            }
            let Some(cd) = card_named(a, "De-Esser") else { return };
            let z = crate::devices_ui::panel::Z;
            if let Some(k) =
                (0..slint::Model::row_count(&cd.knobs)).filter_map(|i| slint::Model::row_data(&cd.knobs, i)).find(|k| k.face == 2)
            {
                let (x, y) = card_xy(&cd, k.x + 31.0 * z, (229.0 + 24.0) * z);
                click(a, x, y);
            }
        }),
    ));
    steps.push(Check(
        "restoration: the Listen latch turns Listen on (one undo step) and shows On",
        Box::new(move |c, a| {
            let n = c.doc.history_labels().len();
            let shown = card_named(a, "De-Esser")
                .and_then(|cd| {
                    (0..slint::Model::row_count(&cd.knobs)).filter_map(|i| slint::Model::row_data(&cd.knobs, i)).find(|k| k.face == 2)
                })
                .map(|k| k.value.to_string());
            (n == hl2.get() + 1 && value(c, "deesser", "listen") == Some(1.0) && shown.as_deref() == Some("On"))
                .then_some(())
                .ok_or(format!("history {} -> {n}, listen {:?}, latch {shown:?}", hl2.get(), value(c, "deesser", "listen")))
        }),
    ));
    steps
}

fn index_of(id: &str, param: &str) -> i32 {
    dstudio_core::builtin::find(id).and_then(|def| def.index_of(param)).map_or(-1, |i| i as i32)
}

/// Delay, Echo, Reverb, Pitch Shifter and Grains: added from the Built-in list, then
/// their latches, view switches and custom fields driven through the panel entry points.
pub(super) fn time_fx_steps() -> Vec<Step> {
    use Step::*;
    const IDS: [&str; 5] = ["delay", "echo", "reverb", "pitch-shifter", "grains"];
    thread_local! {
        /// History length at the last mark (A) and a second mark inside one step (B).
        static A: Cell<usize> = const { Cell::new(0) };
        static B: Cell<usize> = const { Cell::new(0) };
    }
    fn mark(m: &'static std::thread::LocalKey<Cell<usize>>, c: &Controller) {
        m.with(|m| m.set(c.doc.history_labels().len()));
    }
    fn steps(m: &'static std::thread::LocalKey<Cell<usize>>, c: &Controller) -> usize {
        c.doc.history_labels().len() - m.with(|m| m.get())
    }
    fn id_of(c: &Controller, id: &str) -> Option<dstudio_core::DeviceId> {
        device_of(c, id).map(|d| d.id)
    }
    vec![
        Do("time fx: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "time fx: select the audio track, clear its chain, Add device › Built-in",
            Box::new(|a, ctl| {
                let i = track_of(&ctl.borrow(), TrackKind::Audio).unwrap_or(0);
                click_track_header(a, ctl, i);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    let ids: Vec<dstudio_core::DeviceId> = c.project().tracks[i].devices.iter().map(|d| d.id).collect();
                    for d in ids {
                        c.execute(dstudio_core::Command::RemoveDevice { device: d });
                    }
                    c.update_ui(a);
                }
                let add_x = add_card_x(a, ctl);
                click(a, bottom_x() + add_x + 60.0, bottom_y() + 34.5 + 56.5 + 11.0);
            }),
        ),
        Check(
            "time fx: the Built-in list offers Delay, Echo, Reverb, Pitch Shifter and Grains",
            Box::new(|_, a| {
                let items = devmenu_labels(a);
                let all = ["Delay", "Echo", "Reverb", "Pitch Shifter", "Grains"].iter().all(|n| items.iter().any(|r| r.0 == *n && r.2));
                all.then_some(()).ok_or(format!("items {items:?}"))
            }),
        ),
        DoC(
            "time fx: pick Delay, add the other four",
            Box::new(|a, ctl| {
                mark(&A, &ctl.borrow());
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == "Delay") {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
                let mut c = ctl.borrow_mut();
                let Some(t) = track_of(&c, TrackKind::Audio).map(|i| c.project().tracks[i].id) else { return };
                for id in &IDS[1..] {
                    c.add_item_to_track(&crate::devices::Item::Builtin(dstudio_core::builtin::find(id).unwrap()), t, None);
                }
            }),
        ),
        Check(
            "time fx: five cards at their defaults, reference widths, each with its field, one undo step each",
            Box::new(|c, a| {
                let n = steps(&A, c);
                for (id, name, w) in [
                    ("delay", "Delay", 615.0),
                    ("echo", "Echo", 521.0),
                    ("reverb", "Reverb", 543.0),
                    ("pitch-shifter", "Pitch Shifter", 332.0),
                    ("grains", "Grains", 532.0),
                ] {
                    let cd = card_named(a, name).ok_or(format!("no {name} card"))?;
                    if !cd.builtin
                        || !cd.canvas.visible
                        || slint::Model::row_count(&cd.canvas.paths) == 0
                        || !approx(cd.width, w * crate::devices_ui::panel::Z, 0.01)
                    {
                        return Err(format!("{name}: builtin {} field {} width {}", cd.builtin, cd.canvas.visible, cd.width));
                    }
                    let d = device_of(c, id).ok_or(format!("no {id}"))?;
                    let def = dstudio_core::builtin::def_of(d).unwrap();
                    if def.params.iter().any(|p| def.value(d, p) != p.default) {
                        return Err(format!("{id} not at defaults"));
                    }
                }
                (n == 5).then_some(()).ok_or(format!("history +{n}"))
            }),
        ),
        DoC(
            "time fx: Delay Link latch off",
            Box::new(|_, ctl| {
                mark(&A, &ctl.borrow());
                let Some(d) = id_of(&ctl.borrow(), "delay") else { return };
                ctl.borrow_mut().panel_latch(d, index_of("delay", "link"), 0);
            }),
        ),
        Check(
            "time fx: Link off, Note L / Note R named, Note R live; one undo step",
            Box::new(|c, a| {
                let cd = card_named(a, "Delay").ok_or("no card")?;
                let knobs: Vec<_> = (0..slint::Model::row_count(&cd.knobs)).filter_map(|i| slint::Model::row_data(&cd.knobs, i)).collect();
                let ok = value_of(c, "delay", "link") == Some(0.0)
                    && knobs.iter().any(|k| k.label == "Note L")
                    && knobs.iter().any(|k| k.label == "Note R" && !k.inert)
                    && steps(&A, c) == 1;
                ok.then_some(()).ok_or(format!(
                    "link {:?} knobs {:?}",
                    value_of(c, "delay", "link"),
                    knobs.iter().map(|k| (k.label.to_string(), k.inert)).collect::<Vec<_>>()
                ))
            }),
        ),
        DoC(
            "time fx: drag the Delay echoes field 30 px down",
            Box::new(|_, ctl| {
                mark(&A, &ctl.borrow());
                let Some(d) = id_of(&ctl.borrow(), "delay") else { return };
                let mut c = ctl.borrow_mut();
                c.panel_field_pointer(d, 0, 60.0, 40.0, false, false);
                for i in 1..=30 {
                    c.panel_field_pointer(d, 1, 60.0, 40.0 + i as f32, false, false);
                }
                c.panel_field_pointer(d, 2, 60.0, 70.0, false, false);
            }),
        ),
        Check(
            "time fx: the echoes drag lowers Feedback, one undo step",
            Box::new(|c, _| {
                let fb = value_of(c, "delay", "feedback").unwrap_or(f32::NAN);
                (fb < 50.0 && fb > 0.0 && steps(&A, c) == 1).then_some(()).ok_or(format!("feedback {fb} history +{}", steps(&A, c)))
            }),
        ),
        DoC(
            "time fx: Delay view EQ",
            Box::new(|_, ctl| {
                let Some(d) = id_of(&ctl.borrow(), "delay") else { return };
                ctl.borrow_mut().card_view_select(d, 1);
            }),
        ),
        Check(
            "time fx: the EQ view is selected and drawn (UI state, no undo step)",
            Box::new(|c, a| {
                let cd = card_named(a, "Delay").ok_or("no card")?;
                let view = (0..slint::Model::row_count(&cd.picks))
                    .filter_map(|i| slint::Model::row_data(&cd.picks, i))
                    .find(|p| p.kind == 7)
                    .map(|p| p.selected);
                (view == Some(1) && slint::Model::row_count(&cd.canvas.grips) == 1 && steps(&A, c) == 1)
                    .then_some(())
                    .ok_or(format!("view {view:?}"))
            }),
        ),
        DoC(
            "time fx: hold the Echo Throw latch",
            Box::new(|_, ctl| {
                mark(&A, &ctl.borrow());
                let Some(d) = id_of(&ctl.borrow(), "echo") else { return };
                ctl.borrow_mut().panel_latch(d, index_of("echo", "throw"), 1);
            }),
        ),
        Check(
            "time fx: Throw shows on while held, live only (model off, no undo step)",
            Box::new(|c, a| {
                let cd = card_named(a, "Echo").ok_or("no card")?;
                let on = (0..slint::Model::row_count(&cd.knobs))
                    .filter_map(|i| slint::Model::row_data(&cd.knobs, i))
                    .any(|k| k.label == "Throw" && k.latch && k.on);
                (on && value_of(c, "echo", "throw") == Some(0.0) && steps(&A, c) == 0).then_some(()).ok_or(format!("on {on}"))
            }),
        ),
        DoC(
            "time fx: release Throw, then drag the first Echo head right",
            Box::new(|_, ctl| {
                let Some(d) = id_of(&ctl.borrow(), "echo") else { return };
                ctl.borrow_mut().panel_latch(d, index_of("echo", "throw"), 2);
                mark(&A, &ctl.borrow());
                // Defaults: heads 2+3 of the tape loop; the first repeat of head 2 sits at 0.2 s of a 3 s span.
                let (w, x) = {
                    let c = ctl.borrow();
                    let def = dstudio_core::builtin::find("echo").unwrap();
                    let (_, _, w, _, _) = crate::devices_ui::panel_fields::field_rect(def, crate::devices_ui::panel::view_right(def));
                    let pic = c.echo_picture(device_of(&c, "echo").unwrap(), def);
                    let ms = pic.heads.iter().filter(|h| h.on).map(|h| h.ms).fold(f32::MAX, f32::min);
                    let (left, right) = (40.0 * crate::devices_ui::panel::Z, w - 6.0 * crate::devices_ui::panel::Z);
                    (w, left + ms / 1000.0 / 3.0 * (right - left))
                };
                let _ = w;
                let mut c = ctl.borrow_mut();
                c.panel_field_pointer(d, 0, x, 80.0, false, false);
                c.panel_field_pointer(d, 1, x + 20.0, 80.0, false, false);
                c.panel_field_pointer(d, 2, x + 20.0, 80.0, false, false);
            }),
        ),
        Check(
            "time fx: Throw released; the head drag authors the heads (Heads, Heads Machine, pinned position) in one undo step",
            Box::new(|c, _| {
                let heads = value_of(c, "echo", "heads").unwrap_or(0.0);
                let machine = value_of(c, "echo", "heads_machine").unwrap_or(0.0);
                let ok = value_of(c, "echo", "throw") == Some(0.0) && heads >= 1.0 && machine == 1.0 && steps(&A, c) == 1;
                ok.then_some(()).ok_or(format!("heads {heads} machine {machine} history +{}", steps(&A, c)))
            }),
        ),
        DoC(
            "time fx: Reverb Mode › Shimmer",
            Box::new(|_, ctl| {
                mark(&A, &ctl.borrow());
                let Some(d) = id_of(&ctl.borrow(), "reverb") else { return };
                ctl.borrow_mut().panel_choice(d, index_of("reverb", "mode2"), 4);
            }),
        ),
        Check(
            "time fx: Shimmer dial row [Decay] [Pre-Delay, Mod Depth] [Shift 1, Shift 2, Shimmer] [Mix]",
            Box::new(|c, a| {
                let cd = card_named(a, "Reverb").ok_or("no card")?;
                let labels: Vec<String> = (0..slint::Model::row_count(&cd.knobs))
                    .filter_map(|i| slint::Model::row_data(&cd.knobs, i))
                    .map(|k| k.label.to_string())
                    .collect();
                let want = ["Decay", "Pre-Delay", "Mod Depth", "Shift 1", "Shift 2", "Shimmer", "Mix"];
                (labels == want && steps(&A, c) == 1).then_some(()).ok_or(format!("{labels:?}"))
            }),
        ),
        DoC(
            "time fx: drag the Reverb pre-delay line 20 px right",
            Box::new(|_, ctl| {
                mark(&A, &ctl.borrow());
                let Some(d) = id_of(&ctl.borrow(), "reverb") else { return };
                // Pre-delay 10 ms on a span of a few seconds: the line sits at the left edge of the plot.
                let x = 26.0 * crate::devices_ui::panel::Z + 1.0;
                let mut c = ctl.borrow_mut();
                c.panel_field_pointer(d, 0, x, 60.0, false, false);
                c.panel_field_pointer(d, 1, x + 20.0, 60.0, false, false);
                c.panel_field_pointer(d, 2, x + 20.0, 60.0, false, false);
            }),
        ),
        Check(
            "time fx: Pre-Delay grows, one undo step",
            Box::new(|c, _| {
                let v = value_of(c, "reverb", "predelay").unwrap_or(f32::NAN);
                (v > 10.0 && steps(&A, c) == 1).then_some(()).ok_or(format!("pre-delay {v}"))
            }),
        ),
        DoC(
            "time fx: press the Pitch Shifter field at +7 st",
            Box::new(|_, ctl| {
                mark(&A, &ctl.borrow());
                let Some(d) = id_of(&ctl.borrow(), "pitch-shifter") else { return };
                let def = dstudio_core::builtin::find("pitch-shifter").unwrap();
                let mut c = ctl.borrow_mut();
                let (_, _, w, _, _) = crate::devices_ui::panel_fields::field_rect(def, crate::devices_ui::panel::view_right(def));
                let x = (7.0 + 24.5) / 49.0 * w;
                c.panel_field_pointer(d, 0, x - 10.0, 40.0, false, false);
                c.panel_field_pointer(d, 1, x, 40.0, false, false);
                c.panel_field_pointer(d, 2, x, 40.0, false, false);
            }),
        ),
        Check(
            "time fx: Semitones +7, the caption reads Fifth up, one undo step",
            Box::new(|c, a| {
                let cd = card_named(a, "Pitch Shifter").ok_or("no card")?;
                let st = value_of(c, "pitch-shifter", "semitones");
                (st == Some(7.0) && cd.canvas.readout == "Fifth up" && steps(&A, c) == 1)
                    .then_some(())
                    .ok_or(format!("semitones {st:?} caption {}", cd.canvas.readout))
            }),
        ),
        DoC(
            "time fx: Grains Freeze latch, then drag Position 30 px left and press Escape",
            Box::new(|a, ctl| {
                mark(&A, &ctl.borrow());
                let Some(d) = id_of(&ctl.borrow(), "grains") else { return };
                ctl.borrow_mut().panel_latch(d, index_of("grains", "freeze"), 0);
                mark(&B, &ctl.borrow());
                let def = dstudio_core::builtin::find("grains").unwrap();
                let x = {
                    let (_, _, w, _, _) = crate::devices_ui::panel_fields::field_rect(def, crate::devices_ui::panel::view_right(def));
                    let right = w - 5.0 * crate::devices_ui::panel::Z;
                    // Frozen defaults: reach 0.25 s on a 0.5 s span.
                    right - 0.5 * (right - 4.0 * crate::devices_ui::panel::Z)
                };
                ctl.borrow_mut().panel_field_pointer(d, 0, x, 50.0, false, false);
                ctl.borrow_mut().panel_field_pointer(d, 1, x - 30.0, 50.0, false, false);
                // The press focuses the field in the UI; here the pointer is synthetic, so run the Escape action.
                let _ = a;
                crate::run_action(ctl, "view.escape");
                ctl.borrow_mut().panel_field_pointer(d, 2, x - 30.0, 50.0, false, false);
            }),
        ),
        Check(
            "time fx: Freeze on (one undo step); Escape cancels the Position drag (250 ms, no undo step)",
            Box::new(|c, _| {
                let pos = value_of(c, "grains", "position").unwrap_or(f32::NAN);
                let ok = value_of(c, "grains", "freeze") == Some(1.0) && pos == 250.0 && steps(&A, c) == 1 && steps(&B, c) == 0;
                ok.then_some(()).ok_or(format!("freeze {:?} position {pos}", value_of(c, "grains", "freeze")))
            }),
        ),
        DoC(
            "time fx: remove the five devices",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let ids: Vec<dstudio_core::DeviceId> = IDS.iter().filter_map(|id| device_of(&c, id).map(|d| d.id)).collect();
                for d in ids {
                    c.execute(dstudio_core::Command::RemoveDevice { device: d });
                }
            }),
        ),
        Check(
            "time fx: the audio track's chain is empty again",
            Box::new(|c, _| {
                let n = track_of(c, TrackKind::Audio).map_or(usize::MAX, |t| c.project().tracks[t].devices.len());
                (n == 0).then_some(()).ok_or(format!("{n} devices left"))
            }),
        ),
    ]
}

fn named_builtin<'a>(c: &'a Controller, id: &str) -> Option<&'a dstudio_core::Device> {
    let t = track_of(c, TrackKind::Audio)?;
    c.project().tracks[t].devices.iter().find(|d| dstudio_core::builtin::def_of(d).is_some_and(|def| def.id == id))
}

fn named_value(c: &Controller, id: &str, param: &str) -> Option<f32> {
    let d = named_builtin(c, id)?;
    let def = dstudio_core::builtin::def_of(d)?;
    Some(def.value(d, def.param(param)?))
}

/// The modulation devices: each one added from Add device › Built-in, checked
/// live in the engine with its generated field card, then removed; plus the
/// Tremolo field drag (one undo step for both axes), the Sync swap of the Rate
/// knob, and Character Mod's circuit switch moving untouched artifacts.
pub(super) fn modulation_device_steps() -> Vec<Step> {
    use Step::*;
    const DEVICES: [(&str, &str, usize); 7] = [
        ("tremolo", "Tremolo", 4),
        ("autopanner", "Auto-Panner", 4),
        ("chorus", "Chorus", 5),
        ("flanger", "Flanger", 5),
        ("phaser", "Phaser", 5),
        ("ring-mod", "Ring Mod", 5),
        ("character-mod", "Character Mod", 5),
    ];
    let hist = Rc::new(Cell::new(0usize));
    fn one(hc: &Rc<Cell<usize>>, c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let was = hc.get();
        hc.set(n);
        (n == was + 1 && c.doc.undo_label() == Some(label))
            .then_some(())
            .ok_or(format!("history {was} -> {n}, last {:?} (want {label})", c.doc.undo_label()))
    }
    let id_of = |ctl: &Ctl, id: &str| named_builtin(&ctl.borrow(), id).map(|d| d.id.0 as i32);
    let refresh = |a: &AppWindow, ctl: &Ctl| {
        if let Ok(mut c) = ctl.try_borrow_mut() {
            c.update_ui(a);
        }
    };
    let mut steps = vec![DoC(
        "modulation: remove the Compressor",
        Box::new(move |a, ctl| {
            if let Some(id) = id_of(ctl, "compressor") {
                a.global::<Studio>().invoke_device_remove(id);
            }
            refresh(a, ctl);
        }),
    )];
    for (id, name, knobs) in DEVICES {
        let (h0, h1) = (hist.clone(), hist.clone());
        steps.push(DoC(
            leak(format!("modulation: Add device › Built-in › {name}")),
            Box::new(move |a, ctl| {
                h0.set(ctl.borrow().doc.history_labels().len());
                refresh(a, ctl);
                let add_x = add_card_x(a, ctl);
                click(a, bottom_x() + add_x + 60.0, bottom_y() + 34.5 + 56.5 + 11.0);
                refresh(a, ctl);
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == name) {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ));
        steps.push(Check(
            leak(format!("{name}: added at its defaults in one step; field card with {knobs} knobs; live in the engine (LFO readout)")),
            Box::new(move |c, a| {
                one(&h1, c, &format!("Add {name}"))?;
                let d = named_builtin(c, id).ok_or("not added")?;
                let def = dstudio_core::builtin::def_of(d).ok_or("no def")?;
                let cd = card_named(a, name).ok_or("no card")?;
                let mut r = Vec::new();
                c.engine.builtin_readouts(d.id.0, &mut r).map_err(|e| e.to_string())?;
                let errors = c.engine.plugin_load_errors();
                let ok = cd.field.visible
                    && !cd.field.main.is_empty()
                    && slint::Model::row_count(&cd.knobs) == knobs
                    && approx(cd.width, def.layout.width() * crate::devices_ui::panel::Z, 0.01)
                    && r.len() == 1
                    && !errors.iter().any(|(e, _)| *e == d.id);
                ok.then_some(()).ok_or(format!(
                    "field {} knobs {} width {} readouts {r:?} errors {errors:?}",
                    cd.field.visible,
                    slint::Model::row_count(&cd.knobs),
                    cd.width
                ))
            }),
        ));
        match id {
            "tremolo" => {
                let (h2, h3) = (hist.clone(), hist.clone());
                steps.push(DoC(
                    "tremolo: drag the field 40 px right and 30 px up",
                    Box::new(|a, _| {
                        if let Some(cd) = card_named(a, "Tremolo") {
                            let f = &cd.field;
                            let (x, y) = card_xy(&cd, f.x + f.plot_x + f.plot_w / 2.0, f.y + f.plot_y + f.plot_h / 2.0);
                            drag(a, x, y, x + 40.0, y - 30.0);
                        }
                    }),
                ));
                steps.push(Check(
                    "tremolo: Rate and Depth both moved, ONE undo step for the drag",
                    Box::new(move |c, _| {
                        one(&h2, c, "Device Parameter Change")?;
                        let (r, d) = (named_value(c, "tremolo", "rate").unwrap_or(0.0), named_value(c, "tremolo", "depth").unwrap_or(0.0));
                        (r > 5.5 && d > 75.0).then_some(()).ok_or(format!("rate {r} depth {d}"))
                    }),
                ));
                steps.push(Do("tremolo: Cmd+Z", Box::new(|a| key(a, "z", true, false))));
                steps.push(Check(
                    "tremolo: one undo restores Rate 5 Hz and Depth 70%",
                    Box::new(move |c, _| {
                        h3.set(c.doc.history_labels().len());
                        let (r, d) = (named_value(c, "tremolo", "rate").unwrap_or(0.0), named_value(c, "tremolo", "depth").unwrap_or(0.0));
                        (r == 5.0 && d == 70.0).then_some(()).ok_or(format!("rate {r} depth {d}"))
                    }),
                ));
                let h4 = hist.clone();
                steps.push(DoC(
                    "tremolo: Timebase › Sync",
                    Box::new(move |a, ctl| {
                        let Some(id) = id_of(ctl, "tremolo") else { return };
                        let p = dstudio_core::builtin::find("tremolo").and_then(|d| d.index_of("sync")).map_or(-1, |i| i as i32);
                        a.global::<Studio>().invoke_panel_choice(id, p, 1);
                        refresh(a, ctl);
                    }),
                ));
                steps.push(Check(
                    "tremolo: Sync on swaps the Rate knob for Rate Sync (1/4)",
                    Box::new(move |c, a| {
                        one(&h4, c, "Device Parameter Change")?;
                        let k = card_named(a, "Tremolo").and_then(|cd| slint::Model::row_data(&cd.knobs, 0)).ok_or("no knob")?;
                        (k.value == "1/4" && k.label == "Rate").then_some(()).ok_or(format!("knob {} {}", k.label, k.value))
                    }),
                ));
            }
            "character-mod" => {
                let h2 = hist.clone();
                steps.push(DoC(
                    "character mod: Character dropdown › Phaser",
                    Box::new(move |a, ctl| {
                        let Some(id) = id_of(ctl, "character-mod") else { return };
                        let p = dstudio_core::builtin::find("character-mod").and_then(|d| d.index_of("model")).map_or(-1, |i| i as i32);
                        a.global::<Studio>().invoke_panel_menu(id, p, 600.0, 600.0);
                        refresh(a, ctl);
                        if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == "Phaser") {
                            let (x, y) = devmenu_row(a, i);
                            click(a, x, y);
                        }
                    }),
                ));
                steps.push(Check(
                    "character mod: Phaser chosen, untouched Hiss moved to 0 in the same undo step; Mode now lists Phaser modes",
                    Box::new(move |c, a| {
                        one(&h2, c, "Character Change, with Hiss moved to its own defaults")?;
                        let (m, hiss) = (named_value(c, "character-mod", "model"), named_value(c, "character-mod", "art_hiss"));
                        let mode = card_named(a, "Character Mod")
                            .and_then(|cd| {
                                (0..slint::Model::row_count(&cd.picks))
                                    .filter_map(|i| slint::Model::row_data(&cd.picks, i))
                                    .find(|p| p.label == "Mode")
                            })
                            .map(|p| p.value.to_string())
                            .unwrap_or_default();
                        (m == Some(7.0) && hiss == Some(0.0) && mode == "Four Plain")
                            .then_some(())
                            .ok_or(format!("model {m:?} hiss {hiss:?} mode {mode:?}"))
                    }),
                ));
            }
            _ => {}
        }
        let h5 = hist.clone();
        steps.push(DoC(
            leak(format!("modulation: remove {name}")),
            Box::new(move |a, ctl| {
                if let Some(i) = id_of(ctl, id) {
                    a.global::<Studio>().invoke_device_remove(i);
                }
                refresh(a, ctl);
                h5.set(ctl.borrow().doc.history_labels().len());
            }),
        ));
    }
    steps
}

/// Window point of a canvas-local point of a card's canvas view.
fn canvas_xy(cd: &crate::DeviceCard, x: f32, y: f32) -> (f32, f32) {
    card_xy(cd, cd.canvas.x + x, cd.canvas.y + cd.canvas.well_y + y)
}

fn add_builtin(a: &AppWindow, ctl: &Ctl, name: &str) {
    if let Ok(mut c) = ctl.try_borrow_mut() {
        c.update_ui(a);
    }
    let add_x = add_card_x(a, ctl);
    click(a, bottom_x() + add_x + 60.0, bottom_y() + 34.5 + 56.5 + 11.0);
    if let Ok(mut c) = ctl.try_borrow_mut() {
        c.update_ui(a);
    }
    if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == name) {
        let (x, y) = devmenu_row(a, i);
        click(a, x, y);
    }
}

/// Picks row \`label\` of the parameter menu of \`param\` (a device panel pill).
fn pick_param_menu(a: &AppWindow, ctl: &Ctl, device: &str, param: &str, label: &str) {
    let ids = {
        let c = ctl.borrow();
        named_builtin(&c, device)
            .and_then(|d| dstudio_core::builtin::def_of(d).and_then(|def| def.index_of(param)).map(|i| (d.id.0 as i32, i as i32)))
    };
    let Some((id, p)) = ids else { return };
    a.global::<Studio>().invoke_panel_menu(id, p, 600.0, 600.0);
    if let Ok(mut c) = ctl.try_borrow_mut() {
        c.update_ui(a);
    }
    if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == label) {
        let (x, y) = devmenu_row(a, i);
        click(a, x, y);
    }
}

/// Channel EQ, Character EQ and Auto Filter driven through their canvas views.
pub(super) fn field_device_steps() -> Vec<Step> {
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
    fn live(c: &Controller, id: &str) -> Result<(), String> {
        let d = named_builtin(c, id).ok_or("no device")?.id;
        let mut r = Vec::new();
        c.engine.builtin_readouts(d.0, &mut r).map_err(|e| e.to_string())?;
        let errors = c.engine.plugin_load_errors();
        (!errors.iter().any(|(x, _)| *x == d)).then_some(()).ok_or(format!("load errors {errors:?}"))
    }
    let (h0, h1, h2, h3, h4, h5, h6, h7, h8, h9, h10) = (h(), h(), h(), h(), h(), h(), h(), h(), h(), h(), h());
    let (h1b, h4b, h8b) = (h1.clone(), h4.clone(), h8.clone());
    let (h5b, h7b, h10b) = (h(), h(), h());
    vec![
        Do("eq: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "eq: select the first audio track, clear its chain, add Channel EQ from Add device › Built-in",
            Box::new(move |a, ctl| {
                let i = track_of(&ctl.borrow(), TrackKind::Audio).unwrap_or(0);
                click_track_header(a, ctl, i);
                let ids: Vec<dstudio_core::DeviceId> = ctl.borrow().project().tracks[i].devices.iter().map(|d| d.id).collect();
                for id in ids {
                    ctl.borrow_mut().device_remove(id);
                }
                h0.set(ctl.borrow().doc.history_labels().len());
                add_builtin(a, ctl, "Channel EQ");
            }),
        ),
        Check(
            "eq: Channel EQ added in one undo step; card has the EQ field, 8 band tabs, 3 cells, the Output slider, 528 pt wide",
            Box::new(move |c, a| {
                one(&h1b, c, "Add Channel EQ")?;
                live(c, "channeleq")?;
                let cd = card_named(a, "Channel EQ").ok_or("no card")?;
                let ok = cd.canvas.visible
                    && cd.eq.visible
                    && slint::Model::row_count(&cd.eq.tabs) == 8
                    && slint::Model::row_count(&cd.eq.cells) == 3
                    && slint::Model::row_count(&cd.sliders) == 1
                    && approx(cd.width, 528.0 * crate::devices_ui::panel::Z, 0.01)
                    && cd.eq.selected == 2;
                ok.then_some(()).ok_or(format!(
                    "field {} eq {} tabs {} width {}",
                    cd.canvas.visible,
                    cd.eq.visible,
                    slint::Model::row_count(&cd.eq.tabs),
                    cd.width
                ))
            }),
        ),
        DoC(
            "eq: drag the band 3 node up 40 px",
            Box::new(|a, _| {
                let Some(cd) = card_named(a, "Channel EQ") else { return };
                // The selected node is drawn as a ring dot (ring > 0) then the node dot.
                let Some(dot) = (0..slint::Model::row_count(&cd.canvas.dots))
                    .filter_map(|i| slint::Model::row_data(&cd.canvas.dots, i))
                    .find(|d| d.ring > 0.0)
                else {
                    return;
                };
                let (x, y) = canvas_xy(&cd, dot.x, dot.y);
                drag(a, x, y, x, y - 40.0);
            }),
        ),
        Check(
            "eq: band 3 gain rises, frequency stays at 100 Hz, ONE undo step",
            Box::new(move |c, _| {
                one(&h2, c, "Device Parameter Change")?;
                let (g, f) = (
                    named_value(c, "channeleq", "band2_gain2").unwrap_or(f32::NAN),
                    named_value(c, "channeleq", "band2_freq").unwrap_or(f32::NAN),
                );
                (g > 3.0 && approx(f, 100.0, 1.0)).then_some(()).ok_or(format!("gain {g} freq {f}"))
            }),
        ),
        DoC(
            "eq: click band tab 5, then the Bell glyph's neighbour (Low Shelf) in the type picker",
            Box::new(|a, ctl| {
                let Some(id) = named_builtin(&ctl.borrow(), "channeleq").map(|d| d.id.0 as i32) else { return };
                a.global::<Studio>().invoke_panel_eq(id, 0, 4);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                let Some(cd) = card_named(a, "Channel EQ") else { return };
                if let Some(g) = (0..slint::Model::row_count(&cd.eq.glyphs))
                    .filter_map(|i| slint::Model::row_data(&cd.eq.glyphs, i))
                    .find(|g| g.name == "Low Shelf")
                {
                    a.global::<Studio>().invoke_panel_eq(id, 2, g.choice);
                }
            }),
        ),
        Check(
            "eq: band 5 is selected and becomes a Low Shelf in one undo step",
            Box::new(move |c, a| {
                one(&h3, c, "Device Parameter Change")?;
                let cd = card_named(a, "Channel EQ").ok_or("no card")?;
                let t = named_value(c, "channeleq", "band4_type").unwrap_or(f32::NAN);
                (cd.eq.selected == 4 && t == 1.0).then_some(()).ok_or(format!("selected {} type {t}", cd.eq.selected))
            }),
        ),
        DoC(
            "eq: double-click the band 3 node (parks it)",
            Box::new(move |a, ctl| {
                h4.set(ctl.borrow().doc.history_labels().len());
                let Some(id) = named_builtin(&ctl.borrow(), "channeleq").map(|d| d.id.0 as i32) else { return };
                a.global::<Studio>().invoke_panel_eq(id, 0, 2);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                let Some(cd) = card_named(a, "Channel EQ") else { return };
                let Some(dot) = (0..slint::Model::row_count(&cd.canvas.dots))
                    .filter_map(|i| slint::Model::row_data(&cd.canvas.dots, i))
                    .find(|d| d.ring > 0.0)
                else {
                    return;
                };
                let (x, y) = canvas_xy(&cd, dot.x, dot.y);
                double_click(a, x, y);
            }),
        ),
        Check(
            "eq: band 3 is off, its gain kept",
            Box::new(move |c, _| {
                let (on, g) = (
                    named_value(c, "channeleq", "band2_enabled").unwrap_or(f32::NAN),
                    named_value(c, "channeleq", "band2_gain2").unwrap_or(f32::NAN),
                );
                let n = c.doc.history_labels().len();
                (on == 0.0 && g > 3.0 && n > h4b.get()).then_some(()).ok_or(format!("on {on} gain {g}"))
            }),
        ),
        DoC(
            "eq: replace it with Character EQ (Add device › Built-in)",
            Box::new(move |a, ctl| {
                let old = named_builtin(&ctl.borrow(), "channeleq").map(|d| d.id);
                if let Some(id) = old {
                    ctl.borrow_mut().device_remove(id);
                }
                h5.set(ctl.borrow().doc.history_labels().len());
                add_builtin(a, ctl, "Character EQ");
            }),
        ),
        Check(
            "eq: Character EQ added; 12 band tabs, a Bank menu, no band enabled",
            Box::new(move |c, a| {
                one(&h5b, c, "Add Character EQ")?;
                live(c, "character-eq")?;
                let cd = card_named(a, "Character EQ").ok_or("no card")?;
                let ok = slint::Model::row_count(&cd.eq.tabs) == 12
                    && cd.eq.bank_param >= 0
                    && !cd.eq.on
                    && approx(cd.width, 575.0 * crate::devices_ui::panel::Z, 0.01);
                ok.then_some(()).ok_or(format!("tabs {} bank {} on {}", slint::Model::row_count(&cd.eq.tabs), cd.eq.bank_param, cd.eq.on))
            }),
        ),
        DoC(
            "eq: click empty field space at 2 kHz, +6 dB",
            Box::new(|a, _| {
                let Some(cd) = card_named(a, "Character EQ") else { return };
                let (w, h) = (cd.canvas.w, cd.canvas.h);
                let x = w * (100f32).log10() / 1000f32.log10();
                let y = (24.0 - 6.0) / 48.0 * h;
                let (x, y) = canvas_xy(&cd, x, y);
                click(a, x, y);
            }),
        ),
        Check(
            "eq: band 1 created there (on, about 2 kHz, about +6 dB) in one undo step",
            Box::new(move |c, _| {
                one(&h6, c, "Device Parameter Change")?;
                let g = |p: &str| named_value(c, "character-eq", p).unwrap_or(f32::NAN);
                let (on, f, gain) = (g("band1_enabled"), g("band1_freq"), g("band1_gain"));
                (on == 1.0 && (f / 2000.0 - 1.0).abs() < 0.05 && approx(gain, 6.0, 0.5))
                    .then_some(())
                    .ok_or(format!("on {on} freq {f} gain {gain}"))
            }),
        ),
        DoC(
            "eq: Bank menu › Passive Valve",
            Box::new(move |a, ctl| {
                h7.set(ctl.borrow().doc.history_labels().len());
                pick_param_menu(a, ctl, "character-eq", "bank", "Passive Valve");
            }),
        ),
        Check(
            "eq: the bank and the band's re-snapped frequency change in one undo step",
            Box::new(move |c, _| {
                one(&h7b, c, "Device Parameter Change")?;
                let bank = named_value(c, "character-eq", "bank").unwrap_or(f32::NAN);
                let f = named_value(c, "character-eq", "band1_freq").unwrap_or(f32::NAN);
                let detents = dstudio_core::builtin::eq::bank(1.0).detents;
                (bank == 1.0 && (detents.is_empty() || detents.contains(&f))).then_some(()).ok_or(format!("bank {bank} freq {f}"))
            }),
        ),
        DoC(
            "eq: replace it with Auto Filter (Add device › Built-in)",
            Box::new(move |a, ctl| {
                let old = named_builtin(&ctl.borrow(), "character-eq").map(|d| d.id);
                if let Some(id) = old {
                    ctl.borrow_mut().device_remove(id);
                }
                h8.set(ctl.borrow().doc.history_labels().len());
                add_builtin(a, ctl, "Auto Filter");
            }),
        ),
        Check(
            "eq: Auto Filter added; Response field, 4 picker pills, 7 knobs (Rate shows the free rate)",
            Box::new(move |c, a| {
                one(&h8b, c, "Add Auto Filter")?;
                live(c, "auto-filter")?;
                let cd = card_named(a, "Auto Filter").ok_or("no card")?;
                let knobs: Vec<String> = (0..slint::Model::row_count(&cd.knobs))
                    .filter_map(|i| slint::Model::row_data(&cd.knobs, i))
                    .map(|k| k.label.to_string())
                    .collect();
                let pills = (0..slint::Model::row_count(&cd.picks))
                    .filter_map(|i| slint::Model::row_data(&cd.picks, i))
                    .filter(|p| p.kind != 4)
                    .count();
                let ok = cd.canvas.visible
                    && cd.canvas.caption == "Response"
                    && !cd.eq.visible
                    && pills == 4
                    && knobs.len() == 7
                    && knobs[5] == "Rate";
                ok.then_some(()).ok_or(format!("canvas {} pills {pills} knobs {knobs:?}", cd.canvas.visible))
            }),
        ),
        DoC(
            "eq: drag the filter corner left 120 px and up 30 px",
            Box::new(|a, _| {
                let Some(cd) = card_named(a, "Auto Filter") else { return };
                let Some(dot) =
                    (0..slint::Model::row_count(&cd.canvas.dots)).filter_map(|i| slint::Model::row_data(&cd.canvas.dots, i)).next_back()
                else {
                    return;
                };
                let (x, y) = canvas_xy(&cd, dot.x, dot.y);
                drag(a, x, y, x - 120.0, y - 30.0);
            }),
        ),
        Check(
            "eq: frequency falls and resonance rises, in ONE undo step",
            Box::new(move |c, _| {
                one(&h9, c, "Device Parameter Change")?;
                let (f, r) = (
                    named_value(c, "auto-filter", "frequency").unwrap_or(f32::NAN),
                    named_value(c, "auto-filter", "resonance").unwrap_or(f32::NAN),
                );
                (f < 5000.0 && r > 0.1).then_some(()).ok_or(format!("freq {f} reso {r}"))
            }),
        ),
        DoC(
            "eq: Filter menu › DJ, then Filter menu › HP",
            Box::new(|a, ctl| {
                pick_param_menu(a, ctl, "auto-filter", "filter_type", "DJ");
            }),
        ),
        Check(
            "eq: DJ entry switches the mode on; the Filter pill reads DJ",
            Box::new(move |c, a| {
                let m = named_value(c, "auto-filter", "mode").unwrap_or(f32::NAN);
                let cd = card_named(a, "Auto Filter").ok_or("no card")?;
                let pill = slint::Model::row_data(&cd.picks, 0).map(|p| p.value.to_string()).unwrap_or_default();
                h10.set(c.doc.history_labels().len());
                (m == 1.0 && pill == "DJ").then_some(()).ok_or(format!("mode {m} pill {pill:?}"))
            }),
        ),
        DoC(
            "eq: Filter menu › HP",
            Box::new(|a, ctl| {
                pick_param_menu(a, ctl, "auto-filter", "filter_type", "HP");
            }),
        ),
        Check(
            "eq: HP sets the type and leaves DJ mode in one undo step",
            Box::new(move |c, _| {
                one(&h10b, c, "Device Parameter Change")?;
                let (t, m) = (
                    named_value(c, "auto-filter", "filter_type").unwrap_or(f32::NAN),
                    named_value(c, "auto-filter", "mode").unwrap_or(f32::NAN),
                );
                (t == 1.0 && m == 0.0).then_some(()).ok_or(format!("type {t} mode {m}"))
            }),
        ),
        DoC(
            "eq: remove this section's devices from the audio track",
            Box::new(|a, ctl| {
                key(a, Key::Escape, false, false);
                let i = track_of(&ctl.borrow(), TrackKind::Audio).unwrap_or(0);
                let ids: Vec<dstudio_core::DeviceId> = ctl.borrow().project().tracks[i].devices.iter().map(|d| d.id).collect();
                for id in ids {
                    ctl.borrow_mut().device_remove(id);
                }
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
            }),
        ),
        Check(
            "eq: the audio track's chain is empty again",
            Box::new(|c, _| {
                let n = track_of(c, TrackKind::Audio).map_or(0, |i| c.project().tracks[i].devices.len());
                (n == 0).then_some(()).ok_or(format!("{n} devices left"))
            }),
        ),
    ]
}
