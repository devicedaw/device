//! Self-test sections: plugin devices, the device chain and adding devices.

use super::harness::*;
use super::run_dir;
use crate::controller::{BottomTab, Controller};
use crate::{AppWindow, Studio};
use dstudio_core::TrackKind;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

/// Settings › Plugins custom folders (issue #33): add one holding a copy of the test gain CLAP
/// and one that does not exist, remove them again.
pub(super) fn plugin_folder_steps() -> Vec<Step> {
    use Step::*;
    let root = std::env::temp_dir().join(format!("dstudio-selftest-plugins-{}", std::process::id()));
    let (kept, gone) = (root.join("Custom Plugins"), root.join("Moved Away"));
    let (k1, k2, k3, g1, g2, r1) = (kept.clone(), kept.clone(), kept.clone(), gone.clone(), gone.clone(), root.clone());
    let custom_rows = |a: &AppWindow| -> Vec<(usize, crate::PluginRow)> {
        let m = a.global::<Studio>().get_scan_dirs();
        (0..m.row_count()).filter_map(|i| m.row_data(i).map(|r| (i, r))).filter(|(_, r)| r.badge == crate::devices::CUSTOM_BADGE).collect()
    };
    let in_kept = move |c: &Controller, dir: &std::path::Path| {
        c.devices.catalog.plugins.iter().any(|p| {
            p.plugin.id == "studio.dstudio.test.gain" && p.plugin.path.as_deref().is_some_and(|q| std::path::Path::new(q).starts_with(dir))
        })
    };
    vec![
        DoC(
            "plugin folders: Settings › Plugins, add a folder holding the test gain CLAP and one that does not exist",
            Box::new(move |_, ctl| {
                let _ = std::fs::create_dir_all(&k1);
                let src = dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap");
                if src.is_file() {
                    let _ = std::fs::copy(&src, k1.join("DStudioTestGain.clap"));
                }
                let mut c = ctl.borrow_mut();
                c.settings.prefs.plugin_folders.clear();
                c.open_settings();
                c.settings_page(crate::settings::PLUGINS_PAGE);
                c.plugins_add_folder(&k1);
                c.plugins_add_folder(&g1);
                c.plugins_add_folder(&k1); // twice: refused
            }),
        ),
        Check(
            "plugin folders: both listed last with the Custom badge, the missing one marked Missing, the scan found the copied plugin there [needs engine plugin scanning]",
            Box::new(move |c, a| {
                let rows = custom_rows(a);
                let warn: Vec<bool> = rows.iter().map(|(_, r)| r.warn).collect();
                let total = a.global::<Studio>().get_scan_dirs().row_count();
                let last = rows.last().map_or(0, |(i, _)| *i + 1);
                if warn != [false, true] || last != total || c.settings.prefs.plugin_folders.len() != 2 {
                    return Err(format!(
                        "custom rows {:?} of {total}, prefs {:?}",
                        rows.iter().map(|(_, r)| r.name.to_string()).collect::<Vec<_>>(),
                        c.settings.prefs.plugin_folders
                    ));
                }
                if c.devices.catalog.fixture.is_some() || !dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap").is_file() {
                    return Ok(());
                }
                in_kept(c, &k2).then_some(()).ok_or(format!("no test gain plugin from {} in the catalogue", k2.display()))
            }),
        ),
        DoC(
            "plugin folders: click the missing folder's remove button",
            Box::new(move |a, ctl| {
                let Some((i, r)) = custom_rows(a).into_iter().last() else { return };
                if i < 6 {
                    let row_w = set_w() - SIDEBAR_W - 41.0;
                    click(a, set_x() + SIDEBAR_W + 20.5 + row_w - 22.0 + 8.0, set_y() + 93.5 + i as f32 * 30.6 + 13.6);
                } else {
                    ctl.borrow_mut().plugins_remove_folder(r.detail.as_str()); // scrolled out of the 6-row list
                }
            }),
        ),
        Check(
            "plugin folders: the missing folder is gone, the other stays",
            Box::new(move |c, a| {
                let want = vec![k3.to_string_lossy().into_owned()];
                (c.settings.prefs.plugin_folders == want && custom_rows(a).len() == 1).then_some(()).ok_or(format!(
                    "prefs {:?}, gone {}",
                    c.settings.prefs.plugin_folders,
                    g2.display()
                ))
            }),
        ),
        DoC(
            "plugin folders: remove the other one, close Settings",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let all = c.settings.prefs.plugin_folders.clone();
                for f in all {
                    c.plugins_remove_folder(&f);
                }
                c.close_settings();
            }),
        ),
        Check(
            "plugin folders: none left, and the copied plugin left the catalogue with its folder",
            Box::new(move |c, _| {
                let _ = std::fs::remove_dir_all(&r1);
                let dir = r1.join("Custom Plugins");
                (c.settings.prefs.plugin_folders.is_empty() && !in_kept(c, &dir))
                    .then_some(())
                    .ok_or(format!("prefs {:?}", c.settings.prefs.plugin_folders))
            }),
        ),
    ]
}

fn track_devices(c: &Controller, kind: TrackKind) -> Vec<(u64, String, bool)> {
    track_of(c, kind)
        .map(|i| c.project().tracks[i].devices.iter().map(|d| (d.id.0, d.plugin.name.clone(), d.enabled)).collect())
        .unwrap_or_default()
}

/// Replace the text of the focused-on-click search field (End, Backspace x n, type).
fn retype(a: &AppWindow, field: (f32, f32), text: &str) {
    click(a, field.0, field.1);
    key(a, Key::End, false, false);
    for _ in 0..24 {
        key(a, Key::Backspace, false, false);
    }
    type_text(a, text);
}

fn browser_search() -> (f32, f32) {
    let g = geo();
    (g.browser_x + 8.5 + 120.0, g.browser_y + 34.0 + 10.0)
}
fn effects_tab() -> (f32, f32) {
    let g = geo();
    (g.browser_x + 86.0, g.browser_y + 67.0)
}

/// Plugin devices (appended last). Checks marked [needs engine plugin …] depend on the
/// engine's plugin hosting; with the engine stub they FAIL (the catalogue is empty and no
/// instance exists), never pass by default.
fn device_steps() -> Vec<Step> {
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
    let removed = Rc::new(Cell::new(0u64));
    let (rm1, rm2) = (removed.clone(), removed.clone());
    let scans = Rc::new(Cell::new(0usize));
    let (sc1, sc2) = (scans.clone(), scans.clone());
    // Editor step result: None = skipped (engine reports no editor), Some((opened, closed, error)).
    let editor: Rc<RefCell<Option<(bool, bool, String)>>> = Rc::new(RefCell::new(None));
    let (ed1, ed2) = (editor.clone(), editor.clone());
    let saved: Rc<RefCell<Vec<(u64, String, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    let (sv1, sv2) = (saved.clone(), saved.clone());
    let save_dir = run_dir().join("devices.dsproj");
    let (sd1, sd2, sd3) = (save_dir.clone(), save_dir.clone(), save_dir);
    let (h0, h1, h2, h3, h4, h5, h6, h7, h8, h9, h10, h11, h12) = (h(), h(), h(), h(), h(), h(), h(), h(), h(), h(), h(), h(), h());
    fn scan_state(c: &Controller) -> String {
        format!("{:?}", c.devices.catalog.state)
    }
    vec![
        Do(
            "devices: Enter; Escape (close menus)",
            Box::new(|a| {
                key(a, Key::Return, false, false);
                key(a, Key::Escape, false, false);
            }),
        ),
        DoC(
            "devices: select the first audio track, Devices tab, browser Effects sub-tab",
            Box::new(|a, ctl| {
                let i = track_of(&ctl.borrow(), TrackKind::Audio).unwrap_or(0);
                click_track_header(a, ctl, i);
                if ctl.borrow().bottom_tab == crate::controller::BottomTab::Clip {
                    click(a, bottom_x() + 286.0 + 15.0, bottom_y() + 14.0);
                }
                click(a, effects_tab().0, effects_tab().1);
            }),
        ),
        Check(
            "devices: Effects tab lists the categories and Audio Units with plugins (catalogue scanned) [needs engine plugin scanning]",
            Box::new(|c, a| {
                let rows = tree_labels(a);
                let au = rows.iter().position(|r| r.1 == "Audio Units").and_then(|i| a.global::<Studio>().get_tree().row_data(i));
                let ok = a.global::<Studio>().get_browser_tab() == 1
                    && rows.first().is_some_and(|r| r.1 == "EQ & Filter")
                    && au.is_some_and(|r| r.expander != 0);
                ok.then_some(()).ok_or(format!("tab {} rows {rows:?}; scan {}", a.global::<Studio>().get_browser_tab(), scan_state(c)))
            }),
        ),
        Do("devices: type “AULowpass” into the browser search", Box::new(|a| retype(a, browser_search(), "AULowpass"))),
        Check(
            "devices: search shows AULowpass from Audio Units · Apple; record history [needs engine plugin scanning]",
            Box::new(move |c, a| {
                h0.set(c.doc.history_labels().len());
                let rows = tree_labels(a);
                let names: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
                (rows.first().is_some_and(|r| r.2 == "Audio Units · Apple")
                    && tree_row_of(a, "AULowpass").is_some()
                    && a.global::<Studio>().get_browser_search() == "AULowpass")
                    .then_some(())
                    .ok_or(format!("rows {names:?}, search {:?}; scan {}", a.global::<Studio>().get_browser_search(), scan_state(c)))
            }),
        ),
        Do(
            "devices: double-click AULowpass",
            Box::new(|a| {
                if let Some(i) = tree_row_of(a, "AULowpass") {
                    let (x, y) = tree_row_xy(a, i);
                    double_click(a, x, y);
                }
            }),
        ),
        Check(
            "devices: AULowpass added to the audio track (AddDevice), one undo step, card shown [needs engine plugin scanning]",
            Box::new(move |c, a| {
                one(&h1, c, "Add AULowpass")?;
                let d = track_devices(c, TrackKind::Audio);
                (d.iter().map(|x| x.1.as_str()).collect::<Vec<_>>() == ["AULowpass"] && card_named(a, "AULowpass").is_some())
                    .then_some(())
                    .ok_or(format!("devices {d:?}"))
            }),
        ),
        Check(
            "engine: AULowpass is instantiated (plugin_states lists it, no load error) [needs engine plugin hosting]",
            Box::new(|c, _| {
                let id =
                    track_of(c, TrackKind::Audio).and_then(|i| c.project().tracks[i].devices.first().map(|d| d.id)).ok_or("no device")?;
                let states = c.engine.plugin_states();
                let errors = c.engine.plugin_load_errors();
                (states.iter().any(|(d, s)| *d == id && !s.is_empty()) && !errors.iter().any(|(d, _)| *d == id))
                    .then_some(())
                    .ok_or(format!("plugin_states {} entries (none for {}), load errors {errors:?}", states.len(), id.0))
            }),
        ),
        Do(
            "devices: AULowpass power toggle off",
            Box::new(|a| {
                if let Some(cd) = card_named(a, "AULowpass") {
                    let (x, y) = card_xy(&cd, 19.0, 13.25);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "devices: AULowpass bypassed (SetDeviceEnabled false), one undo step, toggle drawn off [needs engine plugin scanning]",
            Box::new(move |c, a| {
                one(&h2, c, "Bypass Device")?;
                let d = track_devices(c, TrackKind::Audio);
                (d.first().is_some_and(|x| !x.2) && card_named(a, "AULowpass").is_some_and(|cd| !cd.enabled))
                    .then_some(())
                    .ok_or(format!("devices {d:?}"))
            }),
        ),
        Do(
            "devices: AULowpass power toggle on",
            Box::new(|a| {
                if let Some(cd) = card_named(a, "AULowpass") {
                    let (x, y) = card_xy(&cd, 19.0, 13.25);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "devices: AULowpass enabled again, one undo step [needs engine plugin scanning]",
            Box::new(move |c, _| {
                one(&h3, c, "Enable Device")?;
                track_devices(c, TrackKind::Audio).first().is_some_and(|x| x.2).then_some(()).ok_or("still bypassed".into())
            }),
        ),
        DoC(
            "devices: clear the search; Add device › Audio Units",
            Box::new(|a, ctl| {
                retype(a, browser_search(), "");
                key(a, Key::Escape, false, false);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                add_panel_page(a, ctl, "Audio Units");
                add_panel_pick(a, ctl, &["Apple"]);
            }),
        ),
        Check(
            "devices: Audio Units list open with AUDelay [needs engine plugin scanning]",
            Box::new(|c, a| {
                let items = add_panel_labels(a);
                items.iter().any(|r| r == "AUDelay").then_some(()).ok_or(format!("rows {items:?}; scan {}", scan_state(c)))
            }),
        ),
        DoC("devices: pick AUDelay", Box::new(|a, ctl| add_panel_pick(a, ctl, &["AUDelay"]))),
        Check(
            "devices: chain = AULowpass, AUDelay (AddDevice), one undo step, list closed [needs engine plugin scanning]",
            Box::new(move |c, a| {
                one(&h4, c, "Add AUDelay")?;
                let d = track_devices(c, TrackKind::Audio);
                (d.iter().map(|x| x.1.as_str()).collect::<Vec<_>>() == ["AULowpass", "AUDelay"] && !a.global::<Studio>().get_devmenu_open())
                    .then_some(())
                    .ok_or(format!("devices {d:?}"))
            }),
        ),
        Do(
            "devices: drag the AUDelay card (header) before AULowpass",
            Box::new(|a| {
                if let (Some(lp), Some(dl)) = (card_named(a, "AULowpass"), card_named(a, "AUDelay")) {
                    let (x0, y0) = card_xy(&dl, 140.0, 13.0);
                    let (x1, _) = card_xy(&lp, 30.0, 13.0);
                    drag(a, x0, y0, x1, y0);
                }
            }),
        ),
        Check(
            "devices: reordered to AUDelay, AULowpass in one undo step (MoveDevice) [needs engine plugin scanning]",
            Box::new(move |c, _| {
                one(&h5, c, "Move Device")?;
                let d = track_devices(c, TrackKind::Audio);
                (d.iter().map(|x| x.1.as_str()).collect::<Vec<_>>() == ["AUDelay", "AULowpass"])
                    .then_some(())
                    .ok_or(format!("devices {d:?}"))
            }),
        ),
        DoC(
            "devices: ✕ on the AULowpass card",
            Box::new(move |a, ctl| {
                rm1.set(track_devices(&ctl.borrow(), TrackKind::Audio).iter().find(|x| x.1 == "AULowpass").map(|x| x.0).unwrap_or(0));
                if let Some(cd) = card_named(a, "AULowpass") {
                    let (x, y) = card_xy(&cd, crate::devices::CARD_W - 14.5, 13.5);
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "devices: AULowpass removed (RemoveDevice), one undo step [needs engine plugin scanning]",
            Box::new(move |c, a| {
                one(&h6, c, "Remove Device")?;
                let d = track_devices(c, TrackKind::Audio);
                (d.iter().map(|x| x.1.as_str()).collect::<Vec<_>>() == ["AUDelay"] && card_named(a, "AULowpass").is_none())
                    .then_some(())
                    .ok_or(format!("devices {d:?}"))
            }),
        ),
        Do("devices: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "devices: ⌘Z restored AULowpass with the same device id, after AUDelay [needs engine plugin scanning]",
            Box::new(move |c, _| {
                h7.set(c.doc.history_labels().len());
                let d = track_devices(c, TrackKind::Audio);
                (d.iter().map(|x| (x.0, x.1.as_str())).collect::<Vec<_>>().get(1) == Some(&(rm2.get(), "AULowpass")) && rm2.get() != 0)
                    .then_some(())
                    .ok_or(format!("devices {d:?}, removed id {}", rm2.get()))
            }),
        ),
        // Opens a real plugin window for an instant (it can take focus); runs only when the
        // engine reports the plugin has an editor.
        DoC(
            "devices: open and close the AULowpass plugin window (only if the engine reports an editor)",
            Box::new(move |a, ctl| {
                let has_editor = {
                    let c = ctl.borrow();
                    c.devices.catalog.plugins.iter().any(|p| p.plugin.name == "AULowpass" && p.has_editor)
                        && c.devices.catalog.fixture.is_none()
                };
                if !has_editor {
                    *ed1.borrow_mut() = None;
                    return;
                }
                let Some(cd) = card_named(a, "AULowpass") else { return };
                let id = dstudio_core::DeviceId(cd.id as u64);
                let (x, y) = card_xy(&cd, crate::devices::CARD_W - 53.0 * crate::devices_ui::panel::Z, 16.0 * crate::devices_ui::panel::Z);
                click(a, x, y);
                let (opened, err) = {
                    let c = ctl.borrow();
                    (c.engine.plugin_editor_is_open(id), a.global::<Studio>().get_status_text().to_string())
                };
                // Settings › General › Keep plugin windows on top (on by default): the editor floats.
                let levels = crate::devices::plugin_window_levels();
                let err = if cfg!(target_os = "macos") && opened && !levels.contains(&3) {
                    format!("editor window levels {levels:?}, expected floating (3)")
                } else {
                    err
                };
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                if let Some(cd) = card_named(a, "AULowpass") {
                    let (x, y) =
                        card_xy(&cd, crate::devices::CARD_W - 53.0 * crate::devices_ui::panel::Z, 16.0 * crate::devices_ui::panel::Z);
                    click(a, x, y);
                }
                let closed = !ctl.borrow().engine.plugin_editor_is_open(id);
                *ed1.borrow_mut() = Some((opened, closed, err));
            }),
        ),
        Check(
            "devices: plugin window opened, then closed (plugin_editor_is_open toggled) [needs engine plugin editors]",
            Box::new(move |_, _| match &*ed2.borrow() {
                None => Err("SKIP: the engine reports no editor for AULowpass (no scan, fixture catalogue or has_editor false)".into()),
                Some((true, true, e)) if !e.starts_with("editor window levels") => Ok(()),
                Some((o, cl, e)) => Err(format!("opened {o} closed {cl}; status {e:?}")),
            }),
        ),
        DoC(
            "devices: select the Instrument track; open the Inst selector",
            Box::new(move |a, ctl| {
                let i = track_of(&ctl.borrow(), TrackKind::Instrument).unwrap_or(1);
                click_track_header(a, ctl, i);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                click(a, insp_in().0, insp_in().1);
            }),
        ),
        Check(
            "devices: Inst list shows Synth ✓ and DLSMusicDevice; record history [needs engine plugin scanning]",
            Box::new(move |c, a| {
                h8.set(c.doc.history_labels().len());
                let items = devmenu_labels(a);
                (items.first().is_some_and(|r| r.0 == "Synth" && r.1 == "✓") && items.iter().any(|r| r.0 == "DLSMusicDevice" && r.2))
                    .then_some(())
                    .ok_or(format!("items {:?}; scan {}", items.iter().take(5).collect::<Vec<_>>(), scan_state(c)))
            }),
        ),
        Do(
            "devices: pick DLSMusicDevice",
            Box::new(|a| {
                if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == "DLSMusicDevice") {
                    let (x, y) = devmenu_row(a, i);
                    click(a, x, y);
                } else {
                    key(a, Key::Escape, false, false);
                }
            }),
        ),
        Check(
            "devices: DLSMusicDevice is the instrument (SetInstrumentPlugin), one undo step; its card replaces the Synth card [needs engine plugin scanning]",
            Box::new(move |c, a| {
                one(&h9, c, "Load DLSMusicDevice")?;
                let i = track_of(c, TrackKind::Instrument).ok_or("no instrument track")?;
                let ip = c.project().tracks[i].instrument_plugin.as_ref().map(|d| d.plugin.name.clone());
                let s = a.global::<Studio>();
                (ip.as_deref() == Some("DLSMusicDevice")
                    && !s.get_synth_visible()
                    && card_named(a, "DLSMusicDevice").is_some_and(|cd| cd.instrument)
                    && s.get_sel_inst_text() == "DLSMusicDevice")
                    .then_some(())
                    .ok_or(format!("instrument {ip:?}, synth visible {}, inst text {}", s.get_synth_visible(), s.get_sel_inst_text()))
            }),
        ),
        Do(
            "devices: Inst selector → Synth",
            Box::new(|a| {
                click(a, insp_in().0, insp_in().1);
                let (x, y) = devmenu_row(a, 0);
                click(a, x, y);
            }),
        ),
        Check(
            "devices: back to the built-in Synth (a new Synth device), one undo step, Synth card shown [needs engine plugin scanning]",
            Box::new(move |c, a| {
                one(&h10, c, "Load Synth")?;
                let i = track_of(c, TrackKind::Instrument).ok_or("no instrument track")?;
                (c.project().tracks[i].instrument_plugin.as_ref().is_some_and(crate::devices::is_builtin_synth)
                    && a.global::<Studio>().get_synth_visible())
                .then_some(())
                .ok_or("still a plugin instrument".into())
            }),
        ),
        DoC(
            "devices: search “AUDelay”, drag it from the browser onto the Instrument track lane",
            Box::new(|a, ctl| {
                retype(a, browser_search(), "AUDelay");
                key(a, Key::Escape, false, false);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                let Some(r) = tree_row_of(a, "AUDelay") else { return };
                let (x0, y0) = tree_row_xy(a, r);
                let (ti, sy) = {
                    let c = ctl.borrow();
                    (track_of(&c, TrackKind::Instrument).unwrap_or(1), c.view.scroll_y as f32)
                };
                drag(a, x0, y0, lane_x() + 300.0, track0_y() + ti as f32 * PITCH + 37.0 - sy);
            }),
        ),
        Check(
            "devices: AUDelay dropped on the Instrument track (AddDevice), one undo step [needs engine plugin scanning]",
            Box::new(move |c, a| {
                one(&h11, c, "Add AUDelay")?;
                let d = track_devices(c, TrackKind::Instrument);
                (d.iter().map(|x| x.1.as_str()).collect::<Vec<_>>() == ["AUDelay"] && !a.global::<Studio>().get_dnd_active())
                    .then_some(())
                    .ok_or(format!("instrument devices {d:?}"))
            }),
        ),
        DoC(
            "devices: search “AULowpass”, drag it into the device chain before AUDelay",
            Box::new(|a, ctl| {
                retype(a, browser_search(), "AULowpass");
                key(a, Key::Escape, false, false);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                let (Some(r), Some(dl)) = (tree_row_of(a, "AULowpass"), card_named(a, "AUDelay")) else { return };
                let (x0, y0) = tree_row_xy(a, r);
                let (x1, y1) = card_xy(&dl, 30.0, 120.0);
                drag(a, x0, y0, x1, y1);
            }),
        ),
        Check(
            "devices: AULowpass dropped into the chain at index 0 (AddDevice), one undo step [needs engine plugin scanning]",
            Box::new(move |c, _| {
                one(&h12, c, "Add AULowpass")?;
                let d = track_devices(c, TrackKind::Instrument);
                (d.iter().map(|x| x.1.as_str()).collect::<Vec<_>>() == ["AULowpass", "AUDelay"])
                    .then_some(())
                    .ok_or(format!("instrument devices {d:?}"))
            }),
        ),
        // ⌘, is the app menu's Settings… shortcut, which replays the key on the next tick.
        DoC(
            "devices: ⌘, (Settings…); record scans",
            Box::new(move |a, ctl| {
                sc1.set(ctl.borrow().devices.catalog.scans);
                key(a, ",", true, false);
            }),
        ),
        Do(
            "settings: click Plugins",
            Box::new(|a| {
                let (x, y) = settings_row(crate::settings::PLUGINS_PAGE);
                click(a, x, y);
            }),
        ),
        Check(
            "settings: Plugins page shows scan directories, scan status and every catalogue entry",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let rows = slint::Model::row_count(&s.get_plugin_rows());
                let dirs = slint::Model::row_count(&s.get_scan_dirs());
                (s.get_settings_open()
                    && s.get_settings_page() == crate::settings::PLUGINS_PAGE as i32
                    && dirs >= 3
                    && rows == c.devices.catalog.plugins.len()
                    && !s.get_plugins_status().is_empty())
                .then_some(())
                .ok_or(format!("page {} dirs {dirs} rows {rows} status {:?}", s.get_settings_page(), s.get_plugins_status()))
            }),
        ),
        Do(
            "settings: click “Rescan all plugins”",
            Box::new(|a| {
                let dirs = slint::Model::row_count(&a.global::<Studio>().get_scan_dirs()).min(6) as f32; // list is at most 6 rows tall
                let content_w = set_w() - SIDEBAR_W;
                let card_x = 20.5 + ((content_w - 41.0) / 2.0 + 4.5);
                let card_y = 90.1 + dirs * 30.6 + 81.6 + 13.6;
                click(a, set_x() + SIDEBAR_W + card_x + 11.0 + 30.0, set_y() + card_y + 32.5 + 13.0);
            }),
        ),
        Check(
            "settings: a forced rescan ran (scan_plugins with rescan = true) and finished",
            Box::new(move |c, _| {
                let st = &c.devices.catalog.state;
                (c.devices.catalog.scans == sc2.get() + 1 && c.devices.catalog.last_rescan && *st != crate::devices::ScanState::Scanning)
                    .then_some(())
                    .ok_or(format!(
                        "scans {} -> {}, rescan {}, state {st:?}",
                        sc2.get(),
                        c.devices.catalog.scans,
                        c.devices.catalog.last_rescan
                    ))
            }),
        ),
        Do("settings: Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "devices: ⌘S into a scratch project folder, then reopen it",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    let mut all = track_devices(&c, TrackKind::Audio);
                    all.extend(track_devices(&c, TrackKind::Instrument));
                    *sv1.borrow_mut() = all;
                    c.project_dir = Some(sd1.clone());
                }
                key(a, "s", true, false);
                ctl.borrow_mut().open(&sd1);
            }),
        ),
        Check(
            "devices: reopened project has the same devices (ids, plugins, order, bypass) [needs engine plugin scanning]",
            Box::new(move |c, _| {
                let mut all = track_devices(c, TrackKind::Audio);
                all.extend(track_devices(c, TrackKind::Instrument));
                let want = sv2.borrow().clone();
                (!want.is_empty() && all == want && c.project_dir.as_deref() == Some(sd2.as_path()))
                    .then_some(())
                    .ok_or(format!("reopened {all:?}, saved {want:?}"))
            }),
        ),
        Check(
            "engine: the saved project carries each device's plugin state (plugin_states before save) [needs engine plugin hosting]",
            Box::new(move |_, _| {
                let l = dstudio_core::persist::load(&sd3).map_err(|e| e.to_string())?;
                let devs: Vec<(String, bool)> = l
                    .project
                    .tracks
                    .iter()
                    .flat_map(|t| t.devices.iter())
                    .map(|d| (d.plugin.name.clone(), d.state.as_ref().is_some_and(|s| !s.is_empty())))
                    .collect();
                let _ = std::fs::remove_dir_all(&sd3);
                (!devs.is_empty() && devs.iter().all(|d| d.1)).then_some(()).ok_or(format!("devices with state: {devs:?}"))
            }),
        ),
    ]
}

/// The devices section drives Apple's Audio Units (AULowpass, AUDelay,
/// DLSMusicDevice). Elsewhere its actions are not performed and its checks
/// are reported as skipped (counted like the other guarded skips).
pub(super) fn platform_device_steps() -> Vec<Step> {
    if cfg!(target_os = "macos") {
        return device_steps();
    }
    device_steps()
        .into_iter()
        .filter_map(|s| match s {
            Step::Check(name, _) => {
                Some(Step::Check(name, Box::new(|_, _| Err("SKIP: Audio Units are macOS-only (this section uses Apple's AUs)".into()))))
            }
            Step::Do(..) | Step::DoC(..) => None,
        })
        .collect()
}

/// Add device card search (CHR-17): picking a search result hands the keyboard back to the
/// shortcuts, so ⌘Z undoes the add instead of editing the search text.
pub(super) fn add_search_steps() -> Vec<Step> {
    use Step::*;
    let hist = Rc::new(Cell::new(0usize));
    let (h0, h1, h2) = (hist.clone(), hist.clone(), hist);
    let card_xy = |a: &AppWindow, x: f32, y: f32| (bottom_x() + a.global::<Studio>().get_add_device_x() + x, bottom_y() + 34.5 + y);
    let refresh = |a: &AppWindow, ctl: &Ctl| {
        if let Ok(mut c) = ctl.try_borrow_mut() {
            c.update_ui(a);
        }
    };
    vec![
        DoC(
            "add search: select the Audio track (empty chain), Devices tab",
            Box::new(move |a, ctl| {
                let i = track_of(&ctl.borrow(), TrackKind::Audio).unwrap_or(0);
                click_track_header(a, ctl, i);
                ctl.borrow_mut().set_bottom_tab(BottomTab::Devices);
                refresh(a, ctl);
                h0.set(ctl.borrow().doc.history_labels().len());
            }),
        ),
        Do(
            "add search: click the search field and type Utility",
            Box::new(move |a| {
                let (x, y) = card_xy(a, 5.5 + 26.0 + 40.0, 31.5 + 10.0);
                click(a, x, y);
                type_text(a, "Utility");
            }),
        ),
        Check(
            "add search: the field has the focus and lists Utility",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let found = add_panel_labels(a).iter().any(|l| l == "Utility");
                let empty = track_devices(c, TrackKind::Audio).is_empty();
                (s.get_search_focused() && found && empty)
                    .then_some(())
                    .ok_or(format!("focused {} found {found} empty chain {empty}", s.get_search_focused()))
            }),
        ),
        DoC(
            "add search: click the Utility result",
            Box::new(move |a, ctl| {
                refresh(a, ctl);
                add_panel_pick(a, ctl, &["Utility"]);
            }),
        ),
        Check(
            "add search: Utility added in one step; the search field gave up the focus",
            Box::new(move |c, a| {
                let n = c.doc.history_labels().len();
                let names: Vec<String> = track_devices(c, TrackKind::Audio).into_iter().map(|d| d.1).collect();
                let focused = a.global::<Studio>().get_search_focused();
                (n == h1.get() + 1 && names == ["Utility"] && !focused)
                    .then_some(())
                    .ok_or(format!("history {} -> {n}, chain {names:?}, focused {focused}", h1.get()))
            }),
        ),
        Do("add search: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "add search: Cmd+Z undid the add (the search text is untouched)",
            Box::new(move |c, a| {
                let names: Vec<String> = track_devices(c, TrackKind::Audio).into_iter().map(|d| d.1).collect();
                let text = a.global::<Studio>().get_add_search();
                (c.doc.history_labels().len() == h2.get() && names.is_empty() && text == "Utility")
                    .then_some(())
                    .ok_or(format!("chain {names:?}, search {text:?}"))
            }),
        ),
        DoC(
            "add search: clear the search",
            Box::new(move |a, ctl| {
                ctl.borrow_mut().add_panel_search("");
                refresh(a, ctl);
            }),
        ),
    ]
}

/// Devices minimap: shown while the chain is wider than the panel; jump, drag (pointer hidden, put back), Esc,
/// wheel (src/devices_ui/devminimap.rs, src/pointer.rs). Selects the audio track, adds built-in effects until the chain
/// scrolls and removes them again.
pub(super) fn devminimap_steps() -> Vec<Step> {
    use crate::devices_ui::devminimap as dm;
    use crate::pointer::Op;
    use Step::*;
    // The strip in the window: the bottom panel (x 5, 1430 wide) less 252.45 from its right edge; mid-height.
    fn strip_x() -> f32 {
        let g = geo();
        g.bottom_x + g.bottom_w - dm::X_FROM_RIGHT
    }
    fn strip_y() -> f32 {
        bottom_y() + dm::Y + 10.2
    }
    const CSS: f32 = crate::minimap::CSS;
    fn clear(a: &AppWindow, ctl: &Ctl) {
        let Some(i) = track_of(&ctl.borrow(), TrackKind::Audio) else { return };
        click_track_header(a, ctl, i);
        let mut c = ctl.borrow_mut();
        let ids: Vec<dstudio_core::DeviceId> = c.project().tracks[i].devices.iter().map(|d| d.id).collect();
        for d in ids {
            c.execute(dstudio_core::Command::RemoveDevice { device: d });
        }
        c.devices.chain_scroll = 0.0;
        c.update_ui(a);
    }
    fn window_mid(a: &AppWindow) -> f32 {
        let s = a.global::<Studio>();
        strip_x() + s.get_devmm_win_x() + s.get_devmm_win_w() / 2.0
    }
    fn wait_chain(c: &Controller) -> Result<&dm::Chain, String> {
        c.devmm_chain_for_test().ok_or("no chain".to_string())
    }
    let before = Rc::new(Cell::new(0.0f32));
    let press_at = Rc::new(Cell::new(0.0f32));
    let (b1, b2, p1, p2) = (before.clone(), before.clone(), press_at.clone(), press_at.clone());
    let first = Rc::new(Cell::new((false, 1.0f32, 0usize)));
    let first2 = first.clone();
    vec![
        DoC(
            "devices minimap: select the audio track, clear its chain, add effects until the chain scrolls",
            Box::new(|a, ctl| {
                key(a, Key::Escape, false, false);
                clear(a, ctl);
                let Some(i) = track_of(&ctl.borrow(), TrackKind::Audio) else { return };
                let mut c = ctl.borrow_mut();
                let t = c.project().tracks[i].id;
                c.set_bottom_tab(BottomTab::Devices);
                for id in
                    ["compressor", "channeleq", "delay", "reverb", "limiter", "gate", "glue-compressor", "phaser"].iter().cycle().take(16)
                {
                    c.update_ui(a);
                    if c.devmm_chain_for_test().is_some_and(|ch| ch.scrollable() && ch.window(0.0, dm::WIDTH).1 <= dm::WIDTH / 2.0) {
                        break;
                    }
                    if let Some(def) = dstudio_core::builtin::find(id) {
                        c.add_item_to_track(&crate::devices::Item::Builtin(def), t, None);
                    }
                }
                c.devices.chain_scroll = 0.0;
                c.update_ui(a);
                crate::pointer::take_log();
            }),
        ),
        Check(
            "devices minimap: shown, one tile per device, 227 reference px wide, the window at the start",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let ch = wait_chain(c)?;
                let n = c.project().track(c.selected_track.ok_or("no track")?).map_or(0, |t| t.devices.len());
                let (_, w) = ch.window(0.0, dm::WIDTH);
                let ok = s.get_devmm_visible()
                    && ch.scrollable()
                    && approx(s.get_devmm_width(), dm::WIDTH * CSS, 0.05)
                    && s.get_devmm_tiles().row_count() == n
                    && approx(s.get_devmm_win_x(), 0.0, 0.01)
                    && approx(s.get_devmm_win_w(), w * CSS, 0.05);
                ok.then_some(()).ok_or(format!(
                    "visible {} width {} tiles {} of {n} window {} {}",
                    s.get_devmm_visible(),
                    s.get_devmm_width(),
                    s.get_devmm_tiles().row_count(),
                    s.get_devmm_win_x(),
                    s.get_devmm_win_w()
                ))
            }),
        ),
        Check(
            "devices minimap: every device tile carries its picture (neutral and accent paths) in the track colour",
            Box::new(|c, a| {
                let tiles = a.global::<Studio>().get_devmm_tiles();
                let pics = (0..tiles.row_count())
                    .filter_map(|i| tiles.row_data(i))
                    .filter(|t| !t.frame && !t.art.is_empty() && !t.art_accent.is_empty() && t.art.starts_with('M'))
                    .count();
                let n = c.project().track(c.selected_track.ok_or("no track")?).map_or(0, |t| t.devices.len());
                (pics == n && n > 0).then_some(()).ok_or(format!("{pics} pictures for {n} devices"))
            }),
        ),
        DoC("devices minimap: click the strip's far end (the window jumps there)", Box::new(|a, _| click(a, strip_x() + 190.0, strip_y()))),
        Check(
            "the chain scrolled so the window is centred on the click, and the pointer was not hidden",
            Box::new(|c, _| {
                let ch = wait_chain(c)?;
                let want = ch.scroll_at(190.0 / CSS, dm::WIDTH) * CSS;
                let ok = approx(c.devices.chain_scroll, want, 1.0)
                    && c.devices.chain_scroll > 10.0
                    && crate::pointer::take_log().is_empty()
                    && c.dm.drag.is_none();
                ok.then_some(()).ok_or(format!("scroll {} want {want}", c.devices.chain_scroll))
            }),
        ),
        DoC(
            "devices minimap: back to the start, drag the window 60 px right",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.devices.chain_scroll = 0.0;
                    c.update_ui(a);
                }
                let x0 = window_mid(a);
                p1.set(x0);
                drag(a, x0, strip_y(), x0 + 60.0, strip_y());
            }),
        ),
        Check(
            "the chain followed the pointer one to one (in strip px) and the drag is over",
            Box::new(|c, _| {
                let ch = wait_chain(c)?;
                let want = 60.0 / ch.ratio(dm::WIDTH);
                let ok = approx(c.devices.chain_scroll, want, 2.0) && c.dm.drag.is_none();
                ok.then_some(()).ok_or(format!("scroll {} want {want}", c.devices.chain_scroll))
            }),
        ),
        Check(
            "the drag hid the pointer and put it back on the window's spot, same row, shown again",
            Box::new(move |_, a| {
                let ops = crate::pointer::take_log();
                let ok = matches!(ops.as_slice(), [Op::Hide, Op::Warp(x, y), Op::Show] if approx(*x, p2.get() + 60.0, 2.0) && approx(*y, strip_y(), 1.0))
                    && !a.global::<Studio>().get_pointer_hidden();
                ok.then_some(()).ok_or(format!("{ops:?} want x {}", p2.get() + 60.0))
            }),
        ),
        DoC(
            "devices minimap: press the window, drag 50 px, press Esc",
            Box::new(move |a, ctl| {
                let x0 = window_mid(a);
                b1.set(ctl.borrow().devices.chain_scroll);
                let w = a.window();
                press(a, x0, strip_y());
                for i in 1..=6 {
                    dispatch(w, WindowEvent::PointerMoved { position: LogicalPosition::new(x0 + 50.0 * i as f32 / 6.0, strip_y()) });
                }
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
                key(a, Key::Escape, false, false);
            }),
        ),
        Check(
            "Esc put the chain back, ended the drag and put the pointer on the pressed spot",
            Box::new(move |c, a| {
                let ops = crate::pointer::take_log();
                let ok = approx(c.devices.chain_scroll, b2.get(), 0.01)
                    && c.dm.drag.is_none()
                    && matches!(ops.as_slice(), [Op::Hide, Op::Warp(_, y), Op::Show] if approx(*y, strip_y(), 1.0))
                    && !a.global::<Studio>().get_pointer_hidden();
                ok.then_some(()).ok_or(format!("scroll {} was {} ops {ops:?}", c.devices.chain_scroll, b2.get()))
            }),
        ),
        DoC(
            "devices minimap: the held button keeps moving after Esc, then is released",
            Box::new(|a, _| {
                let w = a.window();
                dispatch(w, WindowEvent::PointerMoved { position: LogicalPosition::new(strip_x() + 150.0, strip_y()) });
                release(a, strip_x() + 150.0, strip_y());
            }),
        ),
        Check(
            "nothing scrolled after Esc",
            Box::new(move |c, _| {
                approx(c.devices.chain_scroll, before.get(), 0.01).then_some(()).ok_or(format!("scroll {}", c.devices.chain_scroll))
            }),
        ),
        DoC(
            "devices minimap: from the start, wheel over the strip",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.devices.chain_scroll = 0.0;
                    c.update_ui(a);
                }
                dispatch(
                    a.window(),
                    WindowEvent::PointerScrolled {
                        position: LogicalPosition::new(strip_x() + 80.0, strip_y()),
                        delta_x: 0.0,
                        delta_y: -20.0,
                    },
                );
            }),
        ),
        Check(
            "the wheel scrolled the chain forward by the same strip distance",
            Box::new(|c, _| {
                let want = 20.0 / wait_chain(c)?.ratio(dm::WIDTH);
                approx(c.devices.chain_scroll, want, 2.0).then_some(()).ok_or(format!("scroll {} want {want}", c.devices.chain_scroll))
            }),
        ),
        DoC(
            "devices minimap: let a running fade finish, then add one more effect",
            Box::new(move |a, ctl| {
                for _ in 0..40 {
                    if !ctl.borrow().devmm_animating() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    ctl.borrow_mut().update_ui(a);
                }
                let mut c = ctl.borrow_mut();
                let Some(t) = c.selected_track else { return };
                if let Some(def) = dstudio_core::builtin::find("delay") {
                    c.add_item_to_track(&crate::devices::Item::Builtin(def), t, None);
                }
                c.update_ui(a);
                let tiles = a.global::<Studio>().get_devmm_tiles();
                let newest = tiles.row_data(tiles.row_count().saturating_sub(1)).map_or(1.0, |t| t.opacity);
                first.set((c.devmm_animating(), newest, tiles.row_count()));
            }),
        ),
        Check(
            "devices minimap: the new tile started transparent and the strip asked for redraws",
            Box::new(move |c, _| {
                let (animating, opacity, rows) = first2.get();
                let n = c.project().track(c.selected_track.ok_or("no track")?).map_or(0, |t| t.devices.len());
                (animating && opacity < 0.05 && rows == n)
                    .then_some(())
                    .ok_or(format!("animating {animating} newest opacity {opacity} tiles {rows} of {n}"))
            }),
        ),
        DoC(
            "devices minimap: wait for the glide to settle",
            Box::new(|a, ctl| {
                for _ in 0..80 {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    let mut c = ctl.borrow_mut();
                    c.update_ui(a);
                    if !c.devmm_animating() {
                        break;
                    }
                }
            }),
        ),
        Check(
            "devices minimap: at rest every tile is fully opaque and nothing keeps the strip redrawing",
            Box::new(|c, a| {
                let tiles = a.global::<Studio>().get_devmm_tiles();
                let dim = (0..tiles.row_count()).filter_map(|i| tiles.row_data(i)).filter(|t| t.opacity < 0.999).count();
                (!c.devmm_animating() && dim == 0).then_some(()).ok_or(format!("animating {} dim tiles {dim}", c.devmm_animating()))
            }),
        ),
        DoC("devices minimap: remove the effects again", Box::new(clear)),
        Check(
            "the chain is empty again and the strip is hidden",
            Box::new(|c, a| {
                let n = c.selected_track.and_then(|t| c.project().track(t)).map_or(1, |t| t.devices.len());
                (n == 0 && !a.global::<Studio>().get_devmm_visible() && c.devices.chain_scroll == 0.0)
                    .then_some(())
                    .ok_or(format!("devices {n}"))
            }),
        ),
    ]
}

/// Settings › MIDI › Default instrument (spec 013): the dropdown lists the built-in
/// instruments, picking Drum Rack is saved, and ⇧⌘T then makes a Drum Rack track.
pub(super) fn default_instrument_steps() -> Vec<Step> {
    use Step::*;
    fn labels(a: &AppWindow) -> Vec<String> {
        let items = a.global::<Studio>().get_settings_menu_items();
        (0..slint::Model::row_count(&items))
            .filter_map(|i| slint::Model::row_data(&items, i))
            .map(|it| format!("{}{}", it.label, if it.checked { " ✓" } else { "" }))
            .collect()
    }
    vec![
        DoC(
            "default instrument: open Settings › MIDI and the Default instrument menu",
            Box::new(|a, ctl| {
                ctl.borrow_mut().open_settings();
                let s = a.global::<Studio>();
                s.invoke_settings_page_select(crate::midi_in::MIDI_PAGE as i32);
                s.invoke_settings_dropdown(5);
            }),
        ),
        Check(
            "default instrument: Synth (checked), Sampler, Pad Sampler, Drum Rack",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let l = labels(a);
                (s.get_settings_menu_open()
                    && s.get_midi_instrument_text() == "Synth"
                    && l.len() >= 4
                    && l[..4] == ["Synth ✓", "Sampler", "Pad Sampler", "Drum Rack"])
                .then_some(())
                .ok_or(format!("{l:?}"))
            }),
        ),
        Do("default instrument: pick Drum Rack", Box::new(|a| a.global::<Studio>().invoke_settings_menu_pick(3))),
        Check(
            "default instrument: Drum Rack is shown and kept in the preferences",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let kept = matches!(&c.settings.prefs.midi.default_instrument,
                    Some(crate::prefs::InstrumentChoice::Builtin { id }) if id == "drum-rack");
                (kept && !s.get_settings_menu_open() && s.get_midi_instrument_text() == "Drum Rack").then_some(()).ok_or(format!(
                    "{:?} / {}",
                    c.settings.prefs.midi.default_instrument,
                    s.get_midi_instrument_text()
                ))
            }),
        ),
        DoC(
            "default instrument: close Settings, press ⇧⌘T",
            Box::new(|a, ctl| {
                ctl.borrow_mut().close_settings();
                key(a, "t", true, true);
            }),
        ),
        Check(
            "default instrument: the new track is \"Drum Rack\", plays a Drum Rack, one undo step",
            Box::new(|c, _| {
                let t = c.selected_track.and_then(|id| c.project().track(id));
                let dev = t.and_then(|t| t.instrument_plugin.as_ref()).map(|d| d.plugin.id.clone());
                (t.is_some_and(|t| t.name == "Drum Rack")
                    && dev.as_deref() == Some("drum-rack")
                    && c.doc.undo_label() == Some("Add Instrument Track"))
                .then_some(())
                .ok_or(format!("{:?} {dev:?} {:?}", t.map(|t| &t.name), c.doc.undo_label()))
            }),
        ),
        DoC(
            "default instrument: undo the track, set Synth back",
            Box::new(|a, ctl| {
                ctl.borrow_mut().undo();
                ctl.borrow_mut().open_settings();
                let s = a.global::<Studio>();
                s.invoke_settings_page_select(crate::midi_in::MIDI_PAGE as i32);
                s.invoke_settings_dropdown(5);
                s.invoke_settings_menu_pick(0);
            }),
        ),
        Check(
            "default instrument: Synth again, nothing left in the preferences",
            Box::new(|c, a| {
                (c.settings.prefs.midi.default_instrument.is_none() && a.global::<Studio>().get_midi_instrument_text() == "Synth")
                    .then_some(())
                    .ok_or(format!("{:?}", c.settings.prefs.midi.default_instrument))
            }),
        ),
        DoC("default instrument: close Settings", Box::new(|_, ctl| ctl.borrow_mut().close_settings())),
    ]
}

/// Selected effects in the device chain (src/devices_ui/effect_select.rs): a header click selects, Cmd+G
/// makes a chain of them, Cmd+Shift+G unpacks it, Cmd+D, X, C and V copy them, Delete removes them, a
/// drag onto another track copies one there, Escape clears.
pub(super) fn effect_select_steps() -> Vec<Step> {
    use Step::*;
    thread_local! {
        static START: Cell<usize> = const { Cell::new(0) };
        static IDS: std::cell::RefCell<Vec<dstudio_core::DeviceId>> = const { std::cell::RefCell::new(Vec::new()) };
        static TRACKS: Cell<usize> = const { Cell::new(0) };
        static CHAIN: Cell<usize> = const { Cell::new(0) };
        static ONTO: std::cell::RefCell<Option<(dstudio_core::TrackId, usize)>> = const { std::cell::RefCell::new(None) };
    }
    fn chain(c: &Controller) -> Vec<dstudio_core::Device> {
        c.selected_track.and_then(|t| c.project().track(t)).map(|t| t.devices.clone()).unwrap_or_default()
    }
    fn selected_cards(a: &AppWindow) -> Vec<String> {
        cards(a).into_iter().filter(|c| c.selected).map(|c| c.name.to_string()).collect()
    }
    vec![
        DoC(
            "effects: three effects on the audio track",
            Box::new(|a, ctl| {
                key(a, Key::Escape, false, false);
                let mut c = ctl.borrow_mut();
                let Some(t) = track_of(&c, TrackKind::Audio).map(|i| c.project().tracks[i].id) else { return };
                c.select_track(t);
                c.set_bottom_tab(crate::controller::BottomTab::Devices);
                START.set(c.doc.history_labels().len());
                let n = chain(&c).len();
                for id in ["channeleq", "delay", "reverb"] {
                    c.add_item_to_track(&crate::devices::Item::Builtin(dstudio_core::builtin::find(id).expect("builtin")), t, None);
                }
                IDS.with(|v| *v.borrow_mut() = chain(&c)[n..].iter().map(|d| d.id).collect());
                drop(c);
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(a);
                }
            }),
        ),
        DoC(
            "effects: click the first one's header",
            Box::new(|a, ctl| {
                let first = IDS.with(|v| v.borrow().first().copied());
                let name = first.and_then(|id| cards(a).into_iter().find(|c| c.id as u64 == id.0)).map(|c| c.name.to_string());
                let Some(cd) = name.and_then(|n| card_in_view(a, ctl, &n)) else { return };
                let (x, y) = card_xy(&cd, cd.width / 2.0, 16.0);
                click(a, x, y);
            }),
        ),
        Check(
            "effects: the clicked card is selected and outlined, and the FX slot keys apply",
            Box::new(|c, a| {
                let want = IDS.with(|v| v.borrow().first().copied()).ok_or("no effects")?;
                (c.selected_effects() == [want] && c.fx_slot_selected() && selected_cards(a).len() == 1).then_some(()).ok_or(format!(
                    "selected {:?}, cards {:?}",
                    c.selected_effects(),
                    selected_cards(a)
                ))
            }),
        ),
        DoC(
            "effects: Shift-click the third",
            Box::new(|a, _| {
                if let Some(id) = IDS.with(|v| v.borrow().get(2).copied()) {
                    a.global::<Studio>().invoke_device_select(id.0 as i32, true);
                }
            }),
        ),
        Do("effects: Cmd+G", Box::new(|a| key(a, "g", true, false))),
        Check(
            "effects: Create Chain puts both in a new chain where the first was, one undo step; the chain is selected",
            Box::new(|c, _| {
                let ids = IDS.with(|v| v.borrow().clone());
                let devs = chain(c);
                let at = devs.iter().position(|d| d.id == ids[0]).ok_or("first gone")?;
                let head =
                    devs.get(at.wrapping_sub(1)).filter(|d| dstudio_core::modulation::is_rack(d)).ok_or("no chain head before it")?;
                let in_chain = |id| devs.iter().any(|d| d.id == id && d.chain == Some(head.id));
                (c.doc.undo_label() == Some("Create Chain")
                    && in_chain(ids[0])
                    && in_chain(ids[2])
                    && !in_chain(ids[1])
                    && c.selected_effects() == [head.id])
                .then_some(())
                .ok_or(format!("last {:?}, selected {:?}", c.doc.undo_label(), c.selected_effects()))
            }),
        ),
        Do("effects: Cmd+Shift+G", Box::new(|a| key(a, "G", true, true))),
        Check(
            "effects: Unpack Chain frees them, one undo step; they stay selected",
            Box::new(|c, _| {
                let ids = IDS.with(|v| v.borrow().clone());
                let devs = chain(c);
                (c.doc.undo_label() == Some("Unpack Chain")
                    && !devs.iter().any(dstudio_core::modulation::is_rack)
                    && c.selected_effects() == [ids[0], ids[2]])
                .then_some(())
                .ok_or(format!("last {:?}, selected {:?}", c.doc.undo_label(), c.selected_effects()))
            }),
        ),
        Do("effects: Cmd+D", Box::new(|a| key(a, "d", true, false))),
        Check(
            "effects: Duplicate Effects adds copies after them, one undo step; the copies are selected",
            Box::new(|c, _| {
                let devs = chain(c);
                let sel = c.selected_effects();
                let fresh = sel.iter().all(|id| IDS.with(|v| !v.borrow().contains(id)));
                (c.doc.undo_label() == Some("Duplicate Effects") && sel.len() == 2 && fresh && devs.len() >= 5)
                    .then_some(())
                    .ok_or(format!("last {:?}, selected {sel:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "effects: Cmd+X",
            Box::new(|a, ctl| {
                TRACKS.set(ctl.borrow().project().tracks.len());
                CHAIN.set(chain(&ctl.borrow()).len());
                key(a, "x", true, false);
            }),
        ),
        Check(
            "effects: Cut takes the selected two",
            Box::new(|c, _| {
                (chain(c).len() + 2 == CHAIN.get() && c.doc.undo_label() == Some("Remove Effects")).then_some(()).ok_or(format!(
                    "{} of {} devices, last {:?}",
                    chain(c).len(),
                    CHAIN.get(),
                    c.doc.undo_label()
                ))
            }),
        ),
        Do("effects: Cmd+V", Box::new(|a| key(a, "v", true, false))),
        Check(
            "effects: Paste brings two copies, selected",
            Box::new(|c, _| {
                (chain(c).len() == CHAIN.get() && c.doc.undo_label() == Some("Paste Effects") && c.selected_effects().len() == 2)
                    .then_some(())
                    .ok_or(format!("{} devices, last {:?}", chain(c).len(), c.doc.undo_label()))
            }),
        ),
        Do("effects: Delete", Box::new(|a| key(a, Key::Delete, false, false))),
        Check(
            "effects: Delete removes the selected effects and leaves the track",
            Box::new(|c, _| {
                (chain(c).len() + 2 == CHAIN.get()
                    && c.project().tracks.len() == TRACKS.get()
                    && c.doc.undo_label() == Some("Remove Effects"))
                .then_some(())
                .ok_or(format!("{} devices, {} tracks, last {:?}", chain(c).len(), c.project().tracks.len(), c.doc.undo_label()))
            }),
        ),
        DoC(
            "effects: drag the first card onto the instrument track",
            Box::new(|a, ctl| {
                let first = IDS.with(|v| v.borrow().first().copied());
                let name = first.and_then(|id| cards(a).into_iter().find(|c| c.id as u64 == id.0)).map(|c| c.name.to_string());
                let Some(cd) = name.and_then(|n| card_in_view(a, ctl, &n)) else { return };
                let (x, y) = card_xy(&cd, cd.width / 2.0, 16.0);
                let to = {
                    let c = ctl.borrow();
                    let Some(t) = track_of(&c, TrackKind::Instrument).map(|i| c.project().tracks[i].clone()) else { return };
                    ONTO.with(|o| *o.borrow_mut() = Some((t.id, t.devices.len())));
                    c.track_rect(t.id)
                };
                let Some((tx, ty, tw, th)) = to else { return };
                drag(a, x, y, tx + tw / 2.0, ty + th / 2.0);
            }),
        ),
        Check(
            "effects: a copy stands at the end of that track's chain, one undo step",
            Box::new(|c, _| {
                let (t, n) = ONTO.with(|o| *o.borrow()).ok_or("no instrument track")?;
                let devs = &c.project().track(t).ok_or("track gone")?.devices;
                (devs.len() == n + 1
                    && devs[n].plugin.id == "channeleq"
                    && c.doc.undo_label() == Some("Copy Effect to Track")
                    && chain(c).len() + 2 == CHAIN.get())
                .then_some(())
                .ok_or(format!("{} devices for {n}, last {:?}", devs.len(), c.doc.undo_label()))
            }),
        ),
        Do("effects: Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "effects: Escape clears the selection",
            Box::new(|c, a| {
                (c.selected_effects().is_empty() && selected_cards(a).is_empty())
                    .then_some(())
                    .ok_or(format!("cards {:?}", selected_cards(a)))
            }),
        ),
        DoC(
            "effects: undo back to the start",
            Box::new(|_, ctl| {
                while ctl.borrow().doc.history_labels().len() > START.get() {
                    crate::run_action(ctl, "edit.undo");
                }
            }),
        ),
    ]
}
