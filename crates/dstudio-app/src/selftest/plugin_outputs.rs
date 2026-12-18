//! Self-test section: instrument plugins with extra outputs (specs/032-multi-output-plugins).

use super::harness::*;
use crate::Studio;
use crate::controller::Controller;
use dstudio_core::{PluginInput, TrackKind};
use slint::ComponentHandle;
use std::cell::Cell;
use std::rc::Rc;

fn multiout() -> dstudio_core::PluginRef {
    crate::plugin_outputs::test_plugin()
}

/// The instrument track of the default project.
fn inst(c: &Controller) -> Option<dstudio_core::TrackId> {
    c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).map(|t| t.id)
}

/// The first audio track that plays no plugin output (the one the In popup steps use).
fn reader(c: &Controller) -> Option<dstudio_core::TrackId> {
    c.project().tracks.iter().find(|t| t.kind == TrackKind::Audio && t.plugin_input.is_none()).map(|t| t.id)
}

/// The engine's multi-output test CLAP on the instrument track: the instrument menu offers
/// "Create Tracks for Outputs" (one audio track per extra output, one undo step), and the "In"
/// popup of an audio track lists the outputs and plays the one picked. All undone at the end.
pub(super) fn plugin_output_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    let (h0, h1, h2) = (hist.clone(), hist.clone(), hist.clone());
    fn one(hc: &Rc<Cell<usize>>, c: &Controller, label: &str) -> Result<(), String> {
        let n = c.doc.history_labels().len();
        let was = hc.get();
        hc.set(n);
        (n == was + 1 && c.doc.undo_label() == Some(label))
            .then_some(())
            .ok_or(format!("history {was} -> {n}, last {:?} (want {label})", c.doc.undo_label()))
    }
    vec![
        DoC(
            "outputs: load the multi-output test CLAP on the instrument track and select it",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(t) = inst(&c) else { return };
                c.trust_test_plugin(multiout());
                c.execute(dstudio_core::Command::SetInstrumentPlugin { track: t, device: Some(dstudio_core::Device::new(multiout())) });
                h0.set(c.doc.history_labels().len());
                c.select_track(t);
                c.open_inst_menu(400.0, 300.0);
            }),
        ),
        Check(
            "outputs: the engine reports Kick and Snare; the instrument menu offers Create Tracks for Outputs (2)",
            Box::new(|c, _| {
                let t = inst(c).ok_or("no instrument track")?;
                let names = c.plugin_output_names(t);
                let row = c.devices.menu.as_ref().and_then(|m| m.rows.iter().find(|r| r.0 == "Create Tracks for Outputs"));
                (names == ["Kick", "Snare"] && row.is_some_and(|r| r.1 == "2" && r.2.is_some()))
                    .then_some(())
                    .ok_or(format!("outputs {names:?} row {row:?} load errors {:?}", c.engine.plugin_load_errors()))
            }),
        ),
        DoC(
            "outputs: pick Create Tracks for Outputs",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let i = c.devices.menu.as_ref().and_then(|m| m.rows.iter().position(|r| r.0 == "Create Tracks for Outputs"));
                if let Some(i) = i {
                    c.devmenu_pick(i);
                }
            }),
        ),
        Check(
            "outputs: audio tracks Kick and Snare follow the instrument track, playing outputs 1 and 2; one undo step",
            Box::new(move |c, _| {
                one(&h1, c, "Create Tracks for Outputs")?;
                let t = inst(c).ok_or("no instrument track")?;
                let at = c.project().track_index(t).ok_or("no instrument")?;
                let next: Vec<_> = c.project().tracks[at + 1..].iter().take(2).map(|t| (t.name.clone(), t.kind, t.plugin_input)).collect();
                let want = vec![
                    ("Kick".to_string(), TrackKind::Audio, Some(PluginInput { track: t, output: 1 })),
                    ("Snare".to_string(), TrackKind::Audio, Some(PluginInput { track: t, output: 2 })),
                ];
                (next == want && c.unrouted_outputs(t).is_empty()).then_some(()).ok_or(format!("tracks after the instrument {next:?}"))
            }),
        ),
        DoC(
            "outputs: select the first audio track that takes no output and open its In popup",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(t) = reader(&c) else { return };
                c.select_track(t);
                c.open_input_menu();
            }),
        ),
        Check(
            "outputs: the In popup lists \"<instrument> › Kick\" and \"› Snare\" after the device inputs",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let items = s.get_input_menu_items();
                let labels: Vec<String> = (0..slint::Model::row_count(&items))
                    .filter_map(|i| slint::Model::row_data(&items, i))
                    .map(|r| r.label.to_string())
                    .collect();
                let name = inst(c).and_then(|t| c.project().track(t)).map(|t| t.name.clone()).unwrap_or_default();
                let tail = labels.len() >= 2 && labels[labels.len() - 2..] == [format!("{name} › Kick"), format!("{name} › Snare")];
                (s.get_input_menu_open() && tail).then_some(()).ok_or(format!("rows {labels:?}"))
            }),
        ),
        DoC(
            "outputs: pick \"› Snare\"",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let n = c.rec.input_menu.as_ref().map_or(0, |m| m.len());
                let hint = usize::from(!c.rec.input_hint.is_empty());
                c.input_menu_pick(n - 1 + hint);
            }),
        ),
        Check(
            "outputs: the selected audio track plays output 2 (Input Change); the In field names it",
            Box::new(move |c, a| {
                one(&h2, c, "Input Change")?;
                let t = inst(c).ok_or("no instrument track")?;
                let text = a.global::<Studio>().get_sel_input_text().to_string();
                let input = c.selected_track.and_then(|r| c.project().track(r)).and_then(|r| r.plugin_input);
                (input == Some(PluginInput { track: t, output: 2 }) && text.ends_with("› Snare"))
                    .then_some(())
                    .ok_or(format!("plugin input {input:?} text {text:?}"))
            }),
        ),
        DoC(
            "outputs: Cmd+Z three times (input, tracks, instrument)",
            Box::new(|a, _| {
                for _ in 0..3 {
                    key(a, "z", true, false);
                }
            }),
        ),
        Check(
            "outputs: back to the built-in instrument, no output tracks, no track takes a plugin output",
            Box::new(|c, _| {
                let clean = c.project().tracks.iter().all(|t| t.plugin_input.is_none() && t.name != "Kick" && t.name != "Snare");
                let plugin_gone = inst(c)
                    .and_then(|t| c.project().track(t))
                    .and_then(|t| t.instrument_plugin.as_ref())
                    .is_none_or(|d| d.plugin.id != "studio.dstudio.test.multiout");
                (clean && plugin_gone).then_some(()).ok_or("not undone".into())
            }),
        ),
    ]
}
