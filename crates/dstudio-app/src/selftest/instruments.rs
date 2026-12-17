//! Self-test sections: the Synth and the sampler instruments.

use super::harness::*;
use super::run_dir;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::TrackKind;
use dstudio_core::builtin::synth_v2::SYNTH_V2;
use slint::ComponentHandle;
use slint::platform::Key;
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

fn synth_xy(cx: f32, cy: f32) -> (f32, f32) {
    (synth().0 + cx, synth().1 + cy)
}

/// Centre of category row `i` in the device's left list.
fn synth_category(i: usize) -> (f32, f32) {
    synth_xy(60.0, 31.85 + i as f32 * 25.3 + 12.65)
}

/// Centre of row `i` of the open synth popup list (same clamping as ui/app.slint).
fn synth_menu_row(app: &AppWindow, i: usize) -> (f32, f32) {
    let s = app.global::<Studio>();
    let (w, h) = (s.get_synth_menu_w(), s.get_synth_menu_h());
    let x = s.get_synth_menu_x().min(win().0 - 5.0 - w);
    let y = s.get_synth_menu_y().min(win().1 - 5.0 - h).max(5.0);
    (
        x + 30.0,
        y + crate::devices_ui::synth::MENU_PAD + i as f32 * crate::devices_ui::synth::MENU_ROW + crate::devices_ui::synth::MENU_ROW / 2.0,
    )
}

/// The Instrument track's Synth: (values, preset name).
fn inst_synth(c: &Controller) -> Option<(Vec<f32>, Option<String>)> {
    let d = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument)?.instrument_plugin.as_ref()?;
    Some((SYNTH_V2.values(d), d.preset.clone()))
}

fn sx(id: &str) -> usize {
    crate::devices_ui::synth::ix(id)
}

/// Factory sound n as the Synth's values.
fn factory_values(n: usize) -> Vec<f32> {
    let m = dstudio_core::builtin::DevicePreset::factory(&SYNTH_V2, &SYNTH_V2.factory[n]).load_values(&SYNTH_V2);
    SYNTH_V2.params.iter().map(|p| m.get(p.id).copied().unwrap_or(p.default)).collect()
}

/// Synth device (Devices tab on the Instrument track). Leaves the synth back at its
/// starting parameters (everything undone).
pub(super) fn synth_steps() -> Vec<Step> {
    let bright_low = Rc::new(Cell::new(-1f32));
    let bright_low2 = bright_low.clone();
    let fold_hist = Rc::new(Cell::new(0usize));
    let fold_hist2 = fold_hist.clone();
    use Step::*;
    #[derive(Default)]
    struct Rec {
        hist: usize,
        start: Option<(Vec<f32>, Option<String>)>,
        before: Vec<f32>,
        path: String,
        routes: usize,
    }
    let rec = Rc::new(RefCell::new(Rec::default()));
    let r = |n: usize| -> Vec<Rc<RefCell<Rec>>> { (0..n).map(|_| rec.clone()).collect() };
    let rs = r(18);
    let [r0, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14, r15, r16, r16b] =
        <[Rc<RefCell<Rec>>; 18]>::try_from(rs).ok().unwrap();
    // One new undo step with this label since the last record; re-records.
    fn one_step(rc: &Rc<RefCell<Rec>>, c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let was = rc.borrow().hist;
        rc.borrow_mut().hist = n;
        (n == was + 1 && c.doc.undo_label().is_some_and(|l| l.starts_with(label)))
            .then_some(())
            .ok_or(format!("history {was} -> {n}, last {:?}", c.doc.undo_label()))
    }
    fn values(c: &Controller) -> Result<Vec<f32>, String> {
        inst_synth(c).map(|v| v.0).ok_or_else(|| "no Synth on the instrument track".to_string())
    }
    fn param_text(a: &AppWindow, i: usize) -> String {
        slint::Model::row_data(&a.global::<Studio>().get_synth_params(), i).map(|p| p.text.to_string()).unwrap_or_default()
    }
    fn others_equal(a: &[f32], b: &[f32], except: &[usize]) -> bool {
        a.iter().zip(b).enumerate().all(|(i, (x, y))| except.contains(&i) || x == y)
    }
    const P: &str = "Device Parameter Change";
    vec![
        DoC(
            "click the Instrument track header",
            Box::new(|a, ctl| {
                let sy = ctl.borrow().view.scroll_y as f32;
                click(a, tracks_x() + 37.35, track0_y() + PITCH + 10.0 - sy);
            }),
        ),
        Check(
            "synth: Instrument track selected -> Devices tab shows the Synth (Oscillators page)",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let mut r = r0.borrow_mut();
                r.hist = c.doc.history_labels().len();
                r.start = inst_synth(c);
                let ok = s.get_synth_visible()
                    && s.get_bottom_tab() == 0
                    && s.get_synth_page() == 0
                    && c.synth_track().is_some()
                    && slint::Model::row_count(&s.get_synth_knobs()) == 5;
                ok.then_some(()).ok_or(format!("visible {} tab {} page {}", s.get_synth_visible(), s.get_bottom_tab(), s.get_synth_page()))
            }),
        ),
        Do(
            "click preset ›",
            Box::new(|a| {
                let (x, y) = synth_xy(crate::devices::SYNTH_W - 45.0, 16.0);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: preset › loaded the first factory sound in one undo step",
            Box::new(move |c, a| {
                one_step(&r1, c, "Load Preset")?;
                let (v, name) = inst_synth(c).ok_or("no instrument")?;
                let want = SYNTH_V2.factory[0].name;
                (v == factory_values(0) && name.as_deref() == Some(want) && a.global::<Studio>().get_synth_preset() == want)
                    .then_some(())
                    .ok_or(format!("preset {name:?}"))
            }),
        ),
        Do(
            "click the preset name, pick Rubber Acid (Bass, under its heading)",
            Box::new(|a| {
                let (x, y) = synth_xy(crate::devices::SYNTH_W - 74.0, 16.0);
                click(a, x, y);
                // Rows: Bass, Basement Sub, Rubber Acid, …
                let (x, y) = synth_menu_row(a, 2);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: preset list loaded Rubber Acid (factory sound 4) in one undo step, list closed",
            Box::new(move |c, a| {
                one_step(&r2, c, "Load Preset")?;
                let (v, name) = inst_synth(c).ok_or("no instrument")?;
                (v == factory_values(3) && !a.global::<Studio>().get_synth_menu_open()).then_some(()).ok_or(format!("preset {name:?}"))
            }),
        ),
        Do(
            "Cmd+Z, then the Filter page",
            Box::new(|a| {
                key(a, "z", true, false);
                let (x, y) = synth_category(2);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: undo back to the first sound; Filter page shown",
            Box::new(move |c, a| {
                let mut r = r3.borrow_mut();
                r.hist = c.doc.history_labels().len();
                r.before = values(c)?;
                (r.before == factory_values(0) && a.global::<Studio>().get_synth_page() == 2)
                    .then_some(())
                    .ok_or(format!("page {}", a.global::<Studio>().get_synth_page()))
            }),
        ),
        Do(
            "drag the Cutoff knob down 60 pt",
            Box::new(|a| {
                let (x, y) = synth_xy(152.5, 212.0);
                drag(a, x, y, x, y + 60.0);
            }),
        ),
        Check(
            "synth: cutoff decreased (log taper) with exactly one undo step; readout in Hz",
            Box::new(move |c, a| {
                one_step(&r4, c, P)?;
                let before = r4.borrow().before.clone();
                let v = values(c)?;
                let (i, p) = (sx("cutoff"), &SYNTH_V2.params[sx("cutoff")]);
                let want = p.from_normalized(p.to_normalized(before[i]) - 0.4);
                let text = param_text(a, i);
                (v[i] < before[i] && (v[i] - want).abs() < want * 0.03 && others_equal(&v, &before, &[i]) && text.ends_with("Hz"))
                    .then_some(())
                    .ok_or(format!("cutoff {} -> {} (want ≈{want}), readout {text:?}", before[i], v[i]))
            }),
        ),
        Check(
            "audio: rendered output with the lowered cutoff (measured for the next check)",
            Box::new(move |c, _| {
                if let Some(b) = rendered_brightness(c)? {
                    bright_low.set(b);
                }
                Ok(())
            }),
        ),
        Do(
            "double-click the Cutoff knob",
            Box::new(|a| {
                let (x, y) = synth_xy(152.5, 212.0);
                double_click(a, x, y);
            }),
        ),
        Check(
            "synth: double-click reset cutoff to its default in one undo step",
            Box::new(move |c, _| {
                one_step(&r5, c, P)?;
                let v = values(c)?;
                let i = sx("cutoff");
                (v[i] == SYNTH_V2.params[i].default).then_some(()).ok_or(format!("cutoff {}", v[i]))
            }),
        ),
        Check(
            "audio: panel cutoff reaches the engine (brighter after reset than with the lowered cutoff)",
            Box::new(move |c, _| {
                let Some(reset) = rendered_brightness(c)? else { return Ok(()) };
                let low = bright_low2.get();
                (low >= 0.0 && reset > low * 1.15).then_some(()).ok_or(format!("brightness low {low} vs reset {reset}"))
            }),
        ),
        Do(
            "Oscillators page, open the Osc 2 wave dropdown",
            Box::new(|a| {
                let (x, y) = synth_category(0);
                click(a, x, y);
                let (x, y) = synth_xy(433.0 + 45.0, 42.0);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: wave list open with the six waves; record the Osc 2 picture",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let items: Vec<String> = (0..slint::Model::row_count(&s.get_synth_menu_items()))
                    .filter_map(|i| slint::Model::row_data(&s.get_synth_menu_items(), i))
                    .map(|m| m.label.to_string())
                    .collect();
                r6.borrow_mut().path = slint::Model::row_data(&s.get_synth_displays(), 1).map(|d| d.line.to_string()).unwrap_or_default();
                r6.borrow_mut().hist = c.doc.history_labels().len();
                (s.get_synth_page() == 0 && s.get_synth_menu_open() && items == ["Sine", "Triangle", "Saw", "Square", "Sync", "FM"])
                    .then_some(())
                    .ok_or(format!("page {} open {} {items:?}", s.get_synth_page(), s.get_synth_menu_open()))
            }),
        ),
        Do(
            "pick Square",
            Box::new(|a| {
                let (x, y) = synth_menu_row(a, 3);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: Osc 2 wave = Square (one undo step), pill text and picture updated",
            Box::new(move |c, a| {
                one_step(&r7, c, P)?;
                let s = a.global::<Studio>();
                let v = values(c)?;
                let i = sx("osc2_wave");
                let line = slint::Model::row_data(&s.get_synth_displays(), 1).map(|d| d.line.to_string()).unwrap_or_default();
                let pills = s.get_synth_pills();
                let text = (0..slint::Model::row_count(&pills))
                    .filter_map(|k| slint::Model::row_data(&pills, k))
                    .find(|p| p.action == 0 && p.arg == i as i32)
                    .map(|p| p.value.to_string())
                    .unwrap_or_default();
                let changed = line != r7.borrow().path;
                r7.borrow_mut().path = line;
                (v[i] == 3.0 && text == "Square" && changed && !s.get_synth_menu_open())
                    .then_some(())
                    .ok_or(format!("wave {} text {text} path changed {changed}", v[i]))
            }),
        ),
        Do(
            "Osc 2 wave dropdown -> Saw",
            Box::new(|a| {
                let (x, y) = synth_xy(433.0 + 45.0, 42.0);
                click(a, x, y);
                let (x, y) = synth_menu_row(a, 2);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: Osc 2 wave = Saw; Saw and Square pictures differ",
            Box::new(move |c, a| {
                one_step(&r8, c, P)?;
                let v = values(c)?;
                let line =
                    slint::Model::row_data(&a.global::<Studio>().get_synth_displays(), 1).map(|d| d.line.to_string()).unwrap_or_default();
                (v[sx("osc2_wave")] == 2.0 && line != r8.borrow().path && !line.is_empty())
                    .then_some(())
                    .ok_or(format!("wave {}", v[sx("osc2_wave")]))
            }),
        ),
        Do(
            "drag the Osc 1 Level fader up 10 pt",
            Box::new(|a| {
                let (x, y) = synth_xy(117.5 + 273.3, 61.5 + 45.0);
                drag(a, x, y, x, y - 10.0);
            }),
        ),
        Check(
            "synth: Osc 1 level +10/91 in one undo step, readout in %",
            Box::new(move |c, a| {
                let i = sx("osc1_level");
                let before = factory_values(0)[i];
                one_step(&r9, c, P)?;
                let v = values(c)?;
                let text = param_text(a, i);
                (approx(v[i], before + 10.0 / 91.0, 0.01) && text == format!("{:.0}%", v[i] * 100.0))
                    .then_some(())
                    .ok_or(format!("level {} text {text}", v[i]))
            }),
        ),
        Do(
            "Envelopes page",
            Box::new(|a| {
                let (x, y) = synth_category(3);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: Envelopes page; record params",
            Box::new(move |c, a| {
                r10.borrow_mut().before = values(c)?;
                r10.borrow_mut().hist = c.doc.history_labels().len();
                (a.global::<Studio>().get_synth_page() == 3).then_some(()).ok_or("page".into())
            }),
        ),
        Do(
            "drag the Amp Attack knob up 45 pt",
            Box::new(|a| {
                let (x, y) = synth_xy(117.5 + 27.5, 212.0);
                drag(a, x, y, x, y - 45.0);
            }),
        ),
        Check(
            "synth: amp attack increased (one undo step), Env 2 unchanged, readout in ms/s",
            Box::new(move |c, a| {
                one_step(&r11, c, P)?;
                let before = r11.borrow().before.clone();
                let v = values(c)?;
                let i = sx("amp_attack");
                let text = param_text(a, i);
                (v[i] > before[i] * 2.0 && others_equal(&v, &before, &[i]) && (text.ends_with(" ms") || text.ends_with(" s")))
                    .then_some(())
                    .ok_or(format!("attack {} -> {} {text}", before[i], v[i]))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "synth: ⌘Z restored the previous parameters exactly",
            Box::new(move |c, _| {
                let before = r12.borrow().before.clone();
                (values(c)? == before).then_some(()).ok_or("params differ after undo".into())
            }),
        ),
        Do(
            "Modulation page",
            Box::new(|a| {
                let (x, y) = synth_category(5);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: Modulation page lists the routes",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let n = slint::Model::row_count(&s.get_synth_routes());
                let want = crate::devices_ui::synth::routes(&values(c)?).len();
                r13.borrow_mut().routes = n;
                r13.borrow_mut().hist = c.doc.history_labels().len();
                (s.get_synth_page() == 5 && n == want && s.get_synth_add_show()).then_some(()).ok_or(format!("{n} rows, {want} routes"))
            }),
        ),
        Do(
            "+ Add modulation",
            Box::new(|a| {
                let y = a.global::<Studio>().get_synth_add_y();
                let (x, y) = synth_xy(112.0 + 40.0, 35.0 + y + 10.0);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: the source list is open",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let n = slint::Model::row_count(&s.get_synth_menu_items());
                (s.get_synth_menu_open() && n == 9).then_some(()).ok_or(format!("open {} rows {n}", s.get_synth_menu_open()))
            }),
        ),
        Do(
            "pick Velocity",
            Box::new(|a| {
                let (x, y) = synth_menu_row(a, 4);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: a Velocity route was added in one undo step",
            Box::new(move |c, a| {
                one_step(&r14, c, "Device Parameters Change")?;
                let v = values(c)?;
                let rs = crate::devices_ui::synth::routes(&v);
                let n = slint::Model::row_count(&a.global::<Studio>().get_synth_routes());
                (rs.len() == r14.borrow().routes + 1 && n == rs.len() && rs.iter().any(|r| r.1 == 5))
                    .then_some(())
                    .ok_or(format!("{} routes", rs.len()))
            }),
        ),
        Do(
            "Effects page",
            Box::new(|a| {
                let (x, y) = synth_category(8);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: Effects page shows the four slot tabs, the mix fader and the dials",
            Box::new(move |_, a| {
                let s = a.global::<Studio>();
                let tabs = (0..slint::Model::row_count(&s.get_synth_pills()))
                    .filter_map(|k| slint::Model::row_data(&s.get_synth_pills(), k))
                    .filter(|p| p.action == 9)
                    .count();
                let _ = &r15;
                (s.get_synth_page() == 8
                    && tabs == 4
                    && slint::Model::row_count(&s.get_synth_faders()) == 1
                    && slint::Model::row_count(&s.get_synth_knobs()) >= 4)
                    .then_some(())
                    .ok_or(format!("{tabs} tabs"))
            }),
        ),
        Do(
            "Cmd+Z x7 (route, level, Saw, Square, reset, cutoff drag, preset ›)",
            Box::new(|a| {
                for _ in 0..7 {
                    key(a, "z", true, false);
                }
            }),
        ),
        Check(
            "synth: every synth edit undone -> starting parameters exactly",
            Box::new(move |c, _| {
                let start = r16.borrow().start.clone().ok_or("no record")?;
                (inst_synth(c).as_ref() == Some(&start)).then_some(()).ok_or(format!("preset {:?}", inst_synth(c).map(|p| p.1)))
            }),
        ),
        DoC(
            "click the Synth header's fold button",
            Box::new(move |a, ctl| {
                fold_hist.set(ctl.borrow().doc.history_labels().len());
                let (x, y) = synth_xy(crate::devices::SYNTH_W - 27.5, 16.0);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: folds to the 30 pt strip in one undo step",
            Box::new(move |c, a| {
                let card = a.global::<Studio>().get_synth_card();
                let n = c.doc.history_labels().len();
                (n == fold_hist2.get() + 1 && card.folded && card.width == crate::devices_ui::modulation::FOLDED_W)
                    .then_some(())
                    .ok_or(format!("history {} -> {n}, folded {} width {}", fold_hist2.get(), card.folded, card.width))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "synth: undo unfolds it to full width",
            Box::new(move |_, a| {
                let card = a.global::<Studio>().get_synth_card();
                (!card.folded && card.width == crate::devices::SYNTH_W)
                    .then_some(())
                    .ok_or(format!("folded {} width {}", card.folded, card.width))
            }),
        ),
        Do(
            "click the Synth header's remove button",
            Box::new(|a| {
                let (x, y) = synth_xy(crate::devices::SYNTH_W - 9.5, 16.0);
                click(a, x, y);
            }),
        ),
        Check(
            "synth: removed, the slot is empty",
            Box::new(|c, a| {
                (c.synth_device().is_none() && !a.global::<Studio>().get_synth_visible())
                    .then_some(())
                    .ok_or("the Synth is still there".to_string())
            }),
        ),
        DoC(
            "choose Synth for the empty slot",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.selected_track.expect("selected track");
                c.add_item_to_track(&crate::devices::Item::BuiltinSynth(None), t, None);
            }),
        ),
        Check(
            "synth: choosing Synth restores it",
            Box::new(|c, a| {
                (c.synth_device().is_some() && a.global::<Studio>().get_synth_visible()).then_some(()).ok_or("no Synth".to_string())
            }),
        ),
        DoC(
            "drop the Synth's Analog Kick sound from the browser on the track",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.selected_track.expect("selected track");
                let i =
                    dstudio_core::builtin::synth_v2::SYNTH_V2.factory.iter().position(|f| f.name == "Analog Kick").expect("Analog Kick");
                c.add_item_to_track(&crate::devices::Item::BuiltinSynth(Some(i as u16)), t, None);
            }),
        ),
        Check(
            "synth: a browser sound loads into the track's Synth",
            Box::new(|c, _| {
                let p = inst_synth(c).and_then(|p| p.1);
                (p.as_deref() == Some("Analog Kick")).then_some(()).ok_or(format!("preset {p:?}"))
            }),
        ),
        DoC(
            "click Analog Kick in Devices › Instruments › Synth › Drums",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.browser_tab(0);
                for k in ["i/builtin", "i/b/synth", "i/b/synth/Drums"] {
                    c.devices.expanded.insert(k.into());
                }
                c.update_ui(a);
                if let Some(i) = c.devices.entries.iter().position(|e| e.key == "i/b/synth/Drums/Analog Kick") {
                    c.tree_click(i);
                }
            }),
        ),
        Check(
            "synth: a clicked sound plays in the preview bar, rendered to a file",
            Box::new(|c, _| {
                let a = &c.files.audition;
                let path = a.path.as_ref().ok_or(format!("nothing in the bar (loading {:?})", a.loading))?;
                (path.to_string_lossy().contains("Sound previews") && a.asset.is_some_and(|(_, n)| n > 0) && path.exists())
                    .then_some(())
                    .ok_or(format!("path {path:?} asset {:?}", a.asset))
            }),
        ),
        Do(
            "Cmd+Z x3 (sound, add, remove)",
            Box::new(|a| {
                for _ in 0..3 {
                    key(a, "z", true, false);
                }
            }),
        ),
        Check(
            "synth: undo brings back the original Synth",
            Box::new(move |c, _| {
                let start = r16b.borrow().start.clone().ok_or("no record")?;
                (inst_synth(c).as_ref() == Some(&start)).then_some(()).ok_or(format!("preset {:?}", inst_synth(c).map(|p| p.1)))
            }),
        ),
    ]
}

/// Render ~100 ms offline of a test note (C3) on the selected instrument
/// track, using the controller's current session (so the synth parameters are
/// exactly what the Devices panel set), then restore the real session.
/// Returns a brightness measure: RMS of the first difference over RMS of the
/// signal (higher = more high-frequency energy).
fn rendered_brightness(c: &Controller) -> Result<Option<f32>, String> {
    if c.engine.device_running() {
        return Ok(None); // offline render is refused while the device owns the audio path
    }
    let id = c.selected_track.ok_or("no selected track")?;
    let mut snap = c.current_snapshot();
    for t in &mut snap.tracks {
        if t.track_id == id.0 {
            t.notes = vec![dstudio_core::snapshot::NoteSnapshot { start: 0, end: 48_000, pitch: 48, velocity: 100 }];
        } else {
            t.mute = true; // isolate the instrument under test
        }
    }
    let e = &c.engine;
    e.publish(&snap).map_err(|e| e.to_string())?;
    e.seek(0).map_err(|e| e.to_string())?;
    e.play().map_err(|e| e.to_string())?;
    let mut buf = vec![0f32; 2 * 4_800];
    let r = e.render_offline(&mut buf);
    let _ = e.stop();
    e.publish(&c.current_snapshot()).map_err(|e| e.to_string())?;
    r.map_err(|e| e.to_string())?;
    let l: Vec<f32> = buf.iter().step_by(2).copied().collect();
    let rms = |v: &mut dyn Iterator<Item = f32>| {
        let (s, n) = v.fold((0f64, 0usize), |(s, n), x| (s + (x as f64).powi(2), n + 1));
        (s / n.max(1) as f64).sqrt() as f32
    };
    let level = rms(&mut l.iter().copied());
    if level < 1e-4 {
        return Err(format!("render is silent (rms {level})"));
    }
    Ok(Some(rms(&mut l.windows(2).map(|w| w[1] - w[0])) / level))
}

// ------------------------------------------------------------------ built-in samplers

fn inst_device(c: &Controller) -> Option<dstudio_core::Device> {
    let t = track_of(c, TrackKind::Instrument)?;
    c.project().tracks[t].instrument_plugin.clone()
}

fn sampler_card(a: &AppWindow) -> Option<crate::DeviceCard> {
    cards(a).into_iter().find(|c| c.sampler.visible)
}

/// Drum Rack, Pad Sampler and Sampler in the instrument slot: added from the
/// Built-in list, files loaded as drops, pads pressed, slices and a picture handle.
pub(super) fn sampler_steps() -> Vec<Step> {
    use Step::*;
    let wav = run_dir().join("sampler.wav");
    let _ = crate::wavgen::write_wav(&wav, 48_000, 1, &crate::wavgen::sine_bursts(48_000));
    let hist = Rc::new(Cell::new(0usize));
    fn one(hc: &Rc<Cell<usize>>, c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let was = hc.get();
        hc.set(n);
        (n == was + 1 && c.doc.undo_label() == Some(label))
            .then_some(())
            .ok_or(format!("history {was} -> {n}, last {:?} (want {label})", c.doc.undo_label()))
    }
    let (h0, h1, h2, h3, h4, h5, h6) = (hist.clone(), hist.clone(), hist.clone(), hist.clone(), hist.clone(), hist.clone(), hist.clone());
    let (w1, w2, w3, w4, w5) = (wav.clone(), wav.clone(), wav.clone(), wav.clone(), wav);
    let h4b = h4.clone();
    let h3b = hist.clone();
    let first_asset = Rc::new(Cell::new(0u64));
    let first_asset2 = first_asset.clone();
    let knobs_before: Rc<Cell<Option<slint::ModelRc<crate::PanelKnob>>>> = Rc::new(Cell::new(None));
    let knobs_before2 = knobs_before.clone();
    let wheel_hist2 = Rc::new(Cell::new(0usize));
    let wheel_hist3 = wheel_hist2.clone();
    let wheel_before = Rc::new(Cell::new(0.0f32));
    let wheel_before2 = wheel_before.clone();
    let (hp, hp2) = (hist.clone(), hist.clone());
    vec![
        Do("sampler: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "sampler: select the instrument track, Devices tab, Add device › Built-in",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    let t = track_of(&c, TrackKind::Instrument).map(|i| c.project().tracks[i].id);
                    if let Some(t) = t {
                        c.select_track(t);
                    }
                    c.set_bottom_tab(crate::controller::BottomTab::Devices);
                    c.devmenu_dismiss();
                    h0.set(c.doc.history_labels().len());
                    // The chain is long here (Synth + plugin inserts): open Add device › Built-in directly.
                    c.add_category(0, 600.0, 520.0);
                    c.update_ui(a);
                }
            }),
        ),
        Check(
            "sampler: the Built-in list offers Sampler, Drum Rack and Pad Sampler",
            Box::new(|c, a| {
                let items = devmenu_labels(a);
                let has = |n: &str| items.iter().any(|r| r.0 == n && r.2);
                (a.global::<Studio>().get_devmenu_open() && has("Sampler") && has("Drum Rack") && has("Pad Sampler"))
                    .then_some(())
                    .ok_or(format!("items {items:?} selected {:?}", c.selected_track))
            }),
        ),
        Do(
            "sampler: pick Drum Rack",
            Box::new(|a| {
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == "Drum Rack") {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "sampler: Drum Rack is the track's instrument (one undo step); card has 16 pads, 5 knobs, an empty well; engine instance live (48 readouts)",
            Box::new(move |c, a| {
                one(&h1, c, "Load Drum Rack")?;
                let d = inst_device(c).ok_or("no instrument")?;
                let cd = sampler_card(a).ok_or("no sampler card")?;
                let s = &cd.sampler;
                let mut r = Vec::new();
                c.engine.builtin_readouts(d.id.0, &mut r).map_err(|e| e.to_string())?;
                let ok = d.plugin.id == "drum-rack"
                    && s.kind == 2
                    && slint::Model::row_count(&s.pads) == 16
                    && slint::Model::row_count(&s.knobs) == 5
                    && !s.loaded
                    && r.len() == 48;
                ok.then_some(()).ok_or(format!(
                    "id {} kind {} pads {} knobs {} loaded {} readouts {}",
                    d.plugin.id,
                    s.kind,
                    slint::Model::row_count(&s.pads),
                    slint::Model::row_count(&s.knobs),
                    s.loaded,
                    r.len()
                ))
            }),
        ),
        DoC("sampler: drop a WAV on the window (pad 1)", Box::new(move |_, ctl| ctl.borrow_mut().drop_files(vec![w1.clone()]))),
        Check(
            "sampler: the file is pad 1's first sound (asset + sample, one undo step); the pad and well show it",
            Box::new(move |c, a| {
                one(&h2, c, "Load Sample")?;
                let d = inst_device(c).ok_or("no instrument")?;
                let cd = sampler_card(a).ok_or("no card")?;
                let pad = slint::Model::row_data(&cd.sampler.pads, 0).ok_or("no pad")?;
                let ok = d.sample(0).is_some()
                    && pad.filled
                    && cd.sampler.loaded
                    && !cd.sampler.wave.is_empty()
                    && cd.sampler.layer_text == "1/1";
                ok.then_some(()).ok_or(format!(
                    "sample {:?} pad {} well {} layer {}",
                    d.sample(0).map(|s| &s.name),
                    pad.filled,
                    cd.sampler.loaded,
                    cd.sampler.layer_text
                ))
            }),
        ),
        DoC(
            "sampler: drop it again (replaces pad 1's shown sound)",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                first_asset.set(inst_device(&c).and_then(|d| d.sample(0).map(|s| s.asset.0)).unwrap_or(0));
                c.drop_files(vec![w2.clone()]);
            }),
        ),
        Check(
            "sampler: pad 1 still holds one sound, now the new file (one undo step), shown as 1/1",
            Box::new(move |c, a| {
                one(&h3, c, "Load Sample")?;
                let d = inst_device(c).ok_or("no instrument")?;
                let cd = sampler_card(a).ok_or("no card")?;
                let asset = d.sample(0).map(|s| s.asset.0);
                let ok = asset.is_some_and(|x| x != first_asset2.get()) && d.sample(1).is_none() && cd.sampler.layer_text == "1/1";
                ok.then_some(()).ok_or(format!(
                    "asset {asset:?} (was {}) slot1 {} layer {}",
                    first_asset2.get(),
                    d.sample(1).is_some(),
                    cd.sampler.layer_text
                ))
            }),
        ),
        DoC(
            "sampler: step to the pad's empty second sound and drop the file there",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some(d) = inst_device(&c) {
                    c.sampler_layer(d.id, 1);
                }
                c.drop_files(vec![w5.clone()]);
            }),
        ),
        Check(
            "sampler: pad 1 holds two alternating sounds (slots 0 and 1); the panel shows sound 2/2",
            Box::new(move |c, a| {
                one(&h3b, c, "Load Sample")?;
                let d = inst_device(c).ok_or("no instrument")?;
                let cd = sampler_card(a).ok_or("no card")?;
                (d.sample(1).is_some() && cd.sampler.layer_text == "2/2").then_some(()).ok_or(format!(
                    "slot1 {} layer {}",
                    d.sample(1).is_some(),
                    cd.sampler.layer_text
                ))
            }),
        ),
        Do(
            "sampler: press the D1 pad",
            Box::new(|a| {
                if let Some(cd) = sampler_card(a)
                    && let Some(p) = slint::Model::row_data(&cd.sampler.pads, 2)
                {
                    let (x, y) = card_xy(&cd, p.x + p.w / 2.0, p.y + p.h / 2.0);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "sampler: D1 is selected (UI only, no undo step): the sub-card shows Pad 3, Mapped to D1, an empty well, and edits p3_ parameters",
            Box::new(|c, a| {
                let cd = sampler_card(a).ok_or("no card")?;
                let s = &cd.sampler;
                let def = dstudio_core::builtin::find("drum-rack").unwrap();
                let k = slint::Model::row_data(&s.knobs, 0).ok_or("no knob")?;
                let ok = s.layer_name == "Pad 3"
                    && s.mapped == "Mapped to D1"
                    && !s.loaded
                    && def.params[k.param as usize].id == "p3_gain"
                    && c.doc.undo_label() == Some("Load Sample");
                ok.then_some(())
                    .ok_or(format!("{} / {} / loaded {} / knob {}", s.layer_name, s.mapped, s.loaded, def.params[k.param as usize].id))
            }),
        ),
        DoC(
            "sampler: drag D1's Transpose up, refreshing the panel between moves",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(d) = inst_device(&c) else { return };
                let i = dstudio_core::builtin::find("drum-rack").unwrap().index_of("p3_transpose").unwrap() as i32;
                knobs_before.set(sampler_card(a).map(|cd| cd.sampler.knobs));
                c.panel_drag(d.id, i, 0, 0.0, 1.0 / 160.0, false);
                for _ in 0..20 {
                    c.panel_drag(d.id, i, 1, 4.0, 1.0 / 160.0, false);
                    c.update_ui(a);
                }
                c.panel_drag(d.id, i, 2, 0.0, 1.0 / 160.0, false);
            }),
        ),
        Check(
            "sampler: Transpose moved well past a step or two (the dial row kept its model, so the knob kept its drag)",
            Box::new(move |c, a| {
                let d = inst_device(c).ok_or("no instrument")?;
                let def = dstudio_core::builtin::find("drum-rack").unwrap();
                let v = def.value(&d, def.param("p3_transpose").unwrap());
                let same = sampler_card(a).zip(knobs_before2.take()).is_some_and(|(cd, k)| cd.sampler.knobs == k);
                (v >= 10.0 && same).then_some(()).ok_or(format!("transpose {v} same knobs model {same}"))
            }),
        ),
        DoC(
            "sampler: two mouse-wheel notches down over D1's Transpose",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(d) = inst_device(&c) else { return };
                let i = dstudio_core::builtin::find("drum-rack").unwrap().index_of("p3_transpose").unwrap() as i32;
                wheel_before
                    .set(dstudio_core::builtin::find("drum-rack").map_or(0.0, |def| def.value(&d, def.param("p3_transpose").unwrap())));
                wheel_hist2.set(c.doc.history_labels().len());
                c.panel_knob_wheel(d.id, i, -120.0);
                c.panel_knob_wheel(d.id, i, -120.0);
            }),
        ),
        Check(
            "sampler: each notch is one semitone, and both are one undo step",
            Box::new(move |c, _| {
                let d = inst_device(c).ok_or("no instrument")?;
                let def = dstudio_core::builtin::find("drum-rack").unwrap();
                let v = def.value(&d, def.param("p3_transpose").unwrap());
                let n = c.doc.history_labels().len();
                (v == wheel_before2.get() - 2.0 && n == wheel_hist3.get() + 1).then_some(()).ok_or(format!(
                    "transpose {v} (was {}) history {} -> {n}",
                    wheel_before2.get(),
                    wheel_hist3.get()
                ))
            }),
        ),
        DoC(
            "sampler: switch the track to the Sampler and back to the Drum Rack",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = track_of(&c, TrackKind::Instrument).map(|i| c.project().tracks[i].id);
                if let Some(t) = t {
                    for id in ["sampler-steam", "drum-rack"] {
                        c.add_item_to_track(&crate::devices::Item::Builtin(dstudio_core::builtin::find(id).unwrap()), t, None);
                    }
                }
            }),
        ),
        Check(
            "sampler: the Drum Rack comes back with pad 1's two sounds, not empty",
            Box::new(move |c, a| {
                let d = inst_device(c).ok_or("no instrument")?;
                let cd = sampler_card(a).ok_or("no card")?;
                let filled = slint::Model::row_data(&cd.sampler.pads, 0).is_some_and(|p| p.filled);
                (d.plugin.id == "drum-rack" && d.sample(0).is_some() && d.sample(1).is_some() && filled).then_some(()).ok_or(format!(
                    "id {} slot0 {} slot1 {} pad filled {filled}",
                    d.plugin.id,
                    d.sample(0).is_some(),
                    d.sample(1).is_some()
                ))
            }),
        ),
        DoC(
            "sampler: load the Pad Sampler as the instrument and drop the WAV on it",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = track_of(&c, TrackKind::Instrument).map(|i| c.project().tracks[i].id);
                if let Some(t) = t {
                    c.add_item_to_track(&crate::devices::Item::Builtin(dstudio_core::builtin::find("pad-sampler").unwrap()), t, None);
                }
                hp.set(c.doc.history_labels().len());
                c.drop_files(vec![w4.clone()]);
            }),
        ),
        Check(
            "sampler: the Pad Sampler holds the file as sound 1/1, answers every key, and shows its 5 knobs",
            Box::new(move |c, a| {
                one(&hp2, c, "Load Sample")?;
                let d = inst_device(c).ok_or("no instrument")?;
                let cd = sampler_card(a).ok_or("no card")?;
                let s = &cd.sampler;
                let ok = d.plugin.id == "pad-sampler"
                    && d.sample(0).is_some()
                    && s.kind == 1
                    && s.loaded
                    && s.layer_text == "1/1"
                    && s.mapped == "Mapped to all keys"
                    && slint::Model::row_count(&s.knobs) == 5;
                ok.then_some(())
                    .ok_or(format!("id {} kind {} loaded {} layer {} mapped {}", d.plugin.id, s.kind, s.loaded, s.layer_text, s.mapped))
            }),
        ),
        DoC(
            "sampler: load the Sampler as the instrument and drop the WAV on it",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = track_of(&c, TrackKind::Instrument).map(|i| c.project().tracks[i].id);
                if let Some(t) = t {
                    c.add_item_to_track(&crate::devices::Item::Builtin(dstudio_core::builtin::find("sampler-steam").unwrap()), t, None);
                }
                h4b.set(c.doc.history_labels().len());
                c.drop_files(vec![w3.clone()]);
            }),
        ),
        Check(
            "sampler: the Sampler plays the file (One Shot); tabs Sample..Mod; start/end read in seconds (0.00 s / 4.00 s)",
            Box::new(move |c, a| {
                one(&h4, c, "Load Sample")?;
                let d = inst_device(c).ok_or("no instrument")?;
                let cd = sampler_card(a).ok_or("no card")?;
                let s = &cd.sampler;
                let v: Vec<String> = slint::Model::iter(&s.knobs).map(|k| k.value.to_string()).collect();
                let ok = d.plugin.id == "sampler-steam"
                    && d.sample(0).is_some()
                    && s.loaded
                    && slint::Model::row_count(&s.tab_pick.choices) == 5
                    && v.first().map(String::as_str) == Some("0.00 s")
                    && v.get(1).map(String::as_str) == Some("4.00 s");
                ok.then_some(()).ok_or(format!("id {} loaded {} knobs {v:?}", d.plugin.id, s.loaded))
            }),
        ),
        DoC(
            "sampler: switch the mode to Slice",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some(d) = inst_device(&c) {
                    let i = dstudio_core::builtin::find("sampler-steam").unwrap().index_of("mode").unwrap();
                    c.panel_choice(d.id, i as i32, 2);
                }
            }),
        ),
        Check(
            "sampler: Slice mode chops the sample by beat (quarter notes at 120 BPM: 8 slices of 4 s) in the same undo step",
            Box::new(move |c, _| {
                one(&h5, c, "Device Parameter Change")?;
                let d = inst_device(c).ok_or("no instrument")?;
                let n = d.sample(0).map_or(0, |s| s.slices.len());
                (n == 8).then_some(()).ok_or(format!("{n} slices"))
            }),
        ),
        DoC(
            "sampler: Amp tab, drag the attack handle to the right",
            Box::new(|a, ctl| {
                let id = inst_device(&ctl.borrow()).map(|d| d.id);
                let Some(id) = id else { return };
                ctl.borrow_mut().sampler_tab(id, 3);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                let Some(h) = sampler_card(a).and_then(|cd| slint::Model::row_data(&cd.sampler.handles, 0)) else { return };
                let mut c = ctl.borrow_mut();
                c.sampler_handle(id, 0, 0, h.x, h.y);
                c.sampler_handle(id, 0, 1, h.x + 40.0, h.y);
                c.sampler_handle(id, 0, 2, h.x + 40.0, h.y);
            }),
        ),
        Check(
            "sampler: the attack handle drag is one undo step (Amp Envelope) and lengthens the attack",
            Box::new(move |c, _| {
                one(&h6, c, "Amp Envelope")?;
                let d = inst_device(c).ok_or("no instrument")?;
                let def = dstudio_core::builtin::def_of(&d).ok_or("def")?;
                let v = def.value(&d, def.param("ampAttack").unwrap());
                (v > 2.0).then_some(()).ok_or(format!("attack {v} ms"))
            }),
        ),
    ]
}
