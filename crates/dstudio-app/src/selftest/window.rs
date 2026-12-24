//! Self-test sections: the panel splitters, the menu bar and the update dialog.

use super::harness::*;
use super::run_dir;
use crate::controller::{BottomTab, Controller};
use crate::{AppWindow, Studio};
use dstudio_core::TrackKind;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use std::cell::Cell;
use std::rc::Rc;

/// Track height handle and timeline / bottom-panel splitter (appended last; restores both).
pub(super) fn splitter_steps() -> Vec<Step> {
    use Step::*;
    fn edge_y(c: &Controller) -> f32 {
        track0_y() + c.view.pitch(0) - 2.5 - c.view.scroll_y as f32
    }
    fn splitter_y(c: &Controller) -> f32 {
        win().1 - 5.0 - c.bottom_h() - 1.0
    }
    let base_h = Rc::new(Cell::new(0f32));
    let (b1, b2, b3, b4) = (base_h.clone(), base_h.clone(), base_h.clone(), base_h.clone());
    let undo_n = Rc::new(Cell::new(0usize));
    let (u1, u2) = (undo_n.clone(), undo_n.clone());
    vec![
        Check(
            "record the undo depth",
            Box::new(move |c, _| {
                u1.set(c.doc.undo_depth());
                Ok(())
            }),
        ),
        DoC(
            "drag track 1's bottom edge down half a row",
            Box::new(|a, ctl| {
                let y = edge_y(&ctl.borrow());
                drag(a, tracks_x() + 37.35, y, tracks_x() + 37.35, y + PITCH / 2.0);
            }),
        ),
        Check(
            "track 1 is 1.5x tall in the model and the view, not an undo step",
            Box::new(move |c, _| {
                let h = c.project().tracks[0].height;
                let ok = approx(h, 1.5, 0.02) && approx(c.view.pitch(0), PITCH * h, 0.5) && c.doc.undo_depth() == u2.get();
                ok.then_some(()).ok_or(format!("height {h} pitch {} undo depth {} vs {}", c.view.pitch(0), c.doc.undo_depth(), u2.get()))
            }),
        ),
        DoC(
            "reset track 1's height",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.project().tracks[0].id;
                let _ = c.doc.set_track_height(t, 1.0);
                c.ui_dirty = true;
            }),
        ),
        Check(
            "track 1 back to its default height",
            Box::new(|c, _| {
                let h = c.project().tracks[0].height;
                (h == 1.0 && approx(c.view.pitch(0), PITCH, 0.01)).then_some(()).ok_or(format!("height {h}"))
            }),
        ),
        DoC(
            "drag the bottom-panel splitter up 100 pt",
            Box::new(move |a, ctl| {
                let (y, h) = {
                    let c = ctl.borrow();
                    (splitter_y(&c), c.bottom_h())
                };
                b1.set(h);
                drag(a, lane_x() + 246.35, y, lane_x() + 246.35, y - 100.0);
            }),
        ),
        Check(
            "bottom panel 100 pt taller and saved with the project",
            Box::new(move |c, a| {
                let h = c.bottom_h();
                let saved = c.project().bottom_panel_heights.values().copied().next();
                let ok = approx(h, b2.get() + 100.0, 0.5) && saved == Some(h) && approx(a.global::<Studio>().get_bottom_h(), h, 0.01);
                ok.then_some(()).ok_or(format!("h {h} base {} saved {saved:?}", b2.get()))
            }),
        ),
        Do("click the panel's collapse button", Box::new(|a| click(a, win().0 - 5.0 - 29.0 + 10.5, bottom_y() + 3.0 + 10.5))),
        Check(
            "panel shut to its tab row (saved), the taller height remembered",
            Box::new(|c, a| {
                let saved = c.project().bottom_panel_heights.values().copied().next();
                (c.bottom_collapsed() && a.global::<Studio>().get_bottom_collapsed() && saved == Some(crate::splitters::BOTTOM_COLLAPSED_H))
                    .then_some(())
                    .ok_or(format!("h {} saved {saved:?}", c.bottom_h()))
            }),
        ),
        Do("click it again", Box::new(|a| click(a, win().0 - 5.0 - 29.0 + 10.5, bottom_y() + 3.0 + 10.5))),
        Check(
            "panel reopened at the height it had (100 pt above the default)",
            Box::new(move |c, a| {
                let h = c.bottom_h();
                (approx(h, b3.get() + 100.0, 0.5) && !a.global::<Studio>().get_bottom_collapsed())
                    .then_some(())
                    .ok_or(format!("h {h} base {}", b3.get()))
            }),
        ),
        Do("collapse it with the button again", Box::new(|a| click(a, win().0 - 5.0 - 29.0 + 10.5, bottom_y() + 3.0 + 10.5))),
        DoC(
            "drag the splitter up 200 pt from the tab row",
            Box::new(|a, ctl| {
                let y = splitter_y(&ctl.borrow());
                drag(a, lane_x() + 246.35, y, lane_x() + 246.35, y - 200.0);
            }),
        ),
        Check(
            "the drag opened the panel and dropped the height the button kept",
            Box::new(|c, _| {
                (!c.bottom_collapsed() && c.bottom_restore.is_empty()).then_some(()).ok_or(format!(
                    "h {} restore {:?}",
                    c.bottom_h(),
                    c.bottom_restore
                ))
            }),
        ),
        DoC(
            "drag the splitter to the bottom edge",
            Box::new(|a, ctl| {
                let y = splitter_y(&ctl.borrow());
                drag(a, lane_x() + 246.35, y, lane_x() + 246.35, win().1 - 5.0);
            }),
        ),
        Check(
            "bottom panel collapses to its tab row",
            Box::new(|c, _| {
                approx(c.bottom_h(), crate::splitters::BOTTOM_COLLAPSED_H, 0.01).then_some(()).ok_or(format!("h {}", c.bottom_h()))
            }),
        ),
        Do(
            "click the expand button after a drag shut the panel",
            Box::new(|a| click(a, win().0 - 5.0 - 29.0 + 10.5, bottom_y() + 3.0 + 10.5)),
        ),
        Check(
            "the panel opens at its default height",
            Box::new(move |c, _| {
                let h = c.bottom_h();
                (approx(h, b4.get(), 0.5) && c.project().bottom_panel_heights.is_empty())
                    .then_some(())
                    .ok_or(format!("h {h} default {}", b4.get()))
            }),
        ),
        DoC(
            "restore the default panel height",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let kinds: Vec<String> = c.project().bottom_panel_heights.keys().cloned().collect();
                for k in kinds {
                    c.doc.set_bottom_panel_height(&k, None);
                }
                c.ui_dirty = true;
            }),
        ),
    ]
}

/// The panel header's stack button: the clip editor over the devices, both in use, the splitter
/// and the way back (leaves the project as it found it).
pub(super) fn stacked_panel_steps() -> Vec<Step> {
    use crate::highlight::DEFAULT_BOTTOM_H;
    use Step::*;
    fn stack_button(a: &AppWindow) {
        click(a, win().0 - 5.0 - 53.0 + 10.5, devices_y() + 3.0 + 10.5);
    }
    fn state(c: &Controller) -> (usize, bool) {
        let notes = c.pr_clip().map_or(0, |m| m.notes.len());
        (notes, c.selected_track.and_then(|t| c.project().track(t)).is_some_and(|t| t.mono))
    }
    let undo_n = Rc::new(Cell::new(0usize));
    let (u1, u2) = (undo_n.clone(), undo_n.clone());
    vec![
        DoC(
            "stack: a MIDI clip open in the piano roll",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                u1.set(c.doc.undo_depth());
                let t = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).map(|t| t.id);
                if let Some(t) = t {
                    c.select_track(t);
                }
                let clip = c.insert_midi_clip();
                c.select_clip(clip);
            }),
        ),
        Do("click the stack button", Box::new(stack_button)),
        Check(
            "the piano roll stands over the devices, which keep their height",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let lower = c.bottom_h() - c.stack_h();
                let ok = s.get_panels_stacked()
                    && s.get_pr_visible()
                    && c.synth_device().is_some()
                    && c.stack_h() >= 120.0
                    && approx(lower, DEFAULT_BOTTOM_H, 0.5)
                    && approx(devices_y() - bottom_y(), c.stack_h(), 0.5)
                    && c.project().bottom_panel_heights.is_empty();
                ok.then_some(()).ok_or(format!("h {} stack {} pr {}", c.bottom_h(), c.stack_h(), s.get_pr_visible()))
            }),
        ),
        DoC(
            "double-click a cell of the piano roll",
            Box::new(|a, ctl| {
                let v = ctl.borrow().pr_view();
                // No header row over the editor: its grid starts at the panel's top.
                let (x, y) = (pr_origin().0, pr_origin().1 - crate::splitters::BOTTOM_COLLAPSED_H);
                let pitch = v.pitch_at((crate::clip_editor::pianoroll::GRID_Y + v.h.min(ctl.borrow().pr_panel_h())) / 2.0);
                double_click(a, x + v.x_of(1.1), y + v.y_of(pitch) + 5.0);
            }),
        ),
        Do("click the inspector's Mono switch under it", Box::new(|a| click(a, bottom_x() + 122.5, devices_y() + 210.5))),
        Check(
            "the clip has a note and the track is mono",
            Box::new(|c, _| (state(c) == (1, true)).then_some(()).ok_or(format!("{:?}", state(c)))),
        ),
        DoC(
            "drag the splitter 60 pt down",
            Box::new(|a, ctl| {
                let y = win().1 - 5.0 - ctl.borrow().bottom_h() - 1.0;
                drag(a, lane_x() + 246.35, y, lane_x() + 246.35, y + 60.0);
            }),
        ),
        Check(
            "the piano roll gave the room, not the devices",
            Box::new(|c, _| {
                let saved = c.project().bottom_panel_heights.get("stacked").copied();
                (approx(c.bottom_h() - c.stack_h(), DEFAULT_BOTTOM_H, 0.5) && saved == Some(c.bottom_h())).then_some(()).ok_or(format!(
                    "h {} stack {} saved {saved:?}",
                    c.bottom_h(),
                    c.stack_h()
                ))
            }),
        ),
        Do("click the stack button again", Box::new(stack_button)),
        Check(
            "one tab again at the height it had",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (!s.get_panels_stacked() && approx(c.bottom_h(), DEFAULT_BOTTOM_H, 0.5) && s.get_pr_visible() && c.synth_device().is_none())
                    .then_some(())
                    .ok_or(format!("h {} tab {}", c.bottom_h(), s.get_bottom_tab()))
            }),
        ),
        DoC(
            "undo the note, the switch and the clip",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.doc.set_bottom_panel_height("stacked", None);
                while c.doc.undo_depth() > u2.get() && c.doc.can_undo() {
                    c.undo();
                }
                c.set_bottom_tab(BottomTab::Devices);
            }),
        ),
    ]
}

/// Docked assistant width splitter: drag, narrowing to the header's room, double-click reset
/// (appended last; restores the panel state and the saved width).
pub(super) fn chat_dock_steps() -> Vec<Step> {
    use crate::splitters::{CHAT_GAP, CHAT_MAX_W, CHAT_MIN_W, chat_drag_max, chat_room};
    use Step::*;
    fn split_x(c: &Controller) -> f32 {
        win().0 - 5.0 - c.chat_w() - CHAT_GAP / 2.0
    }
    fn sliders_hidden() -> bool {
        chat_room(win().0, true) < CHAT_MIN_W
    }
    let was_open = Rc::new(Cell::new(false));
    let (w1, w2) = (was_open.clone(), was_open.clone());
    let undo_n = Rc::new(Cell::new(0usize));
    let (u1, u2) = (undo_n.clone(), undo_n.clone());
    vec![
        DoC(
            "open the assistant at its default width",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                w1.set(c.assistant_open);
                u1.set(c.doc.undo_depth());
                c.assistant_open = true;
                c.settings.prefs.assistant_width = 0.0;
                c.ui_dirty = true;
            }),
        ),
        Check(
            "default width 297 px, zoom sliders shown when the header has room",
            Box::new(|c, a| {
                let ok = approx(c.chat_w(), CHAT_MIN_W, 0.01)
                    && approx(a.global::<Studio>().get_assistant_pref_w(), CHAT_MIN_W, 0.01)
                    && a.get_header_zoom_hidden() == sliders_hidden();
                ok.then_some(()).ok_or(format!("w {} hidden {}", c.chat_w(), a.get_header_zoom_hidden()))
            }),
        ),
        DoC(
            "drag the splitter 60 pt left",
            Box::new(|a, ctl| {
                let x = split_x(&ctl.borrow());
                drag(a, x, track0_y() + 155.5, x - 60.0, track0_y() + 155.5);
            }),
        ),
        Check(
            "chat 60 pt wider (as far as the header's room allows), saved as a preference, timeline narrower, not an undo step",
            Box::new(move |c, a| {
                let w = c.chat_w();
                let saved = c.settings.prefs.assistant_width;
                let lanes = a.get_lanes_width();
                let ok = approx(w, (CHAT_MIN_W + 60.0).min(chat_drag_max(win().0, true)), 0.6)
                    && approx(saved, w, 0.01)
                    && approx(lanes, win().0 - geo().timeline_x - 5.0 - 5.0 - w - 191.0, 1.0)
                    && c.doc.undo_depth() == u2.get();
                ok.then_some(()).ok_or(format!("w {w} saved {saved} lanes {lanes}"))
            }),
        ),
        DoC(
            "drag the splitter far left: stops at the room that keeps the sliders",
            Box::new(|a, ctl| {
                let x = split_x(&ctl.borrow());
                drag(a, x, track0_y() + 155.5, tracks_x() - 62.65, track0_y() + 155.5);
            }),
        ),
        Check(
            "chat narrowed to the header's room (below 600 px, never below the minimum), sliders shown when they fit",
            Box::new(|c, a| {
                let room = crate::splitters::chat_room(win().0, true);
                let w = c.chat_w();
                let ok = room < CHAT_MAX_W
                    && approx(w, chat_drag_max(win().0, true), 0.01)
                    && a.get_header_zoom_hidden() == sliders_hidden()
                    && approx(a.get_lanes_width(), win().0 - geo().timeline_x - 5.0 - 5.0 - w - 191.0, 1.0);
                ok.then_some(()).ok_or(format!("w {w} room {room} hidden {}", a.get_header_zoom_hidden()))
            }),
        ),
        DoC(
            "drag the splitter right: stops at the minimum",
            Box::new(|a, ctl| {
                let x = split_x(&ctl.borrow());
                drag(a, x, track0_y() + 155.5, win().0 - 40.0, track0_y() + 155.5);
            }),
        ),
        Check("chat at 297 px", Box::new(|c, _| approx(c.chat_w(), CHAT_MIN_W, 0.01).then_some(()).ok_or(format!("w {}", c.chat_w())))),
        DoC(
            "widen, then double-click the splitter",
            Box::new(|a, ctl| {
                let x = split_x(&ctl.borrow());
                drag(a, x, track0_y() + 155.5, x - 40.0, track0_y() + 155.5);
                let x = split_x(&ctl.borrow());
                double_click(a, x, track0_y() + 155.5);
            }),
        ),
        Check(
            "double-click restored the default and cleared the preference",
            Box::new(|c, _| {
                let ok = approx(c.chat_w(), CHAT_MIN_W, 0.01) && c.settings.prefs.assistant_width == 0.0;
                ok.then_some(()).ok_or(format!("w {} pref {}", c.chat_w(), c.settings.prefs.assistant_width))
            }),
        ),
        DoC(
            "restore the panel state",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.assistant_open = w2.get();
                c.ui_dirty = true;
            }),
        ),
    ]
}

/// Menu bar items without a shortcut: Check for Updates…, Export Project for Ableton Live…
/// and Open Recent (appended last; it saves and reopens the current project).
pub(super) fn menu_bar_steps() -> Vec<Step> {
    use Step::*;
    let dir = run_dir().join("recent").join("Recent Song.dsproj");
    let (d1, d2, d3) = (dir.clone(), dir.clone(), dir);
    let menu_bar_probe = Rc::new(Cell::new((0.0_f32, 0_u8)));
    let (mb_write, mb_read) = (menu_bar_probe.clone(), menu_bar_probe);
    vec![
        Do(
            "menu: sample in-window menu bar band when present",
            Box::new(move |a| {
                let dy = menu_bar_h();
                if dy <= 0.0 {
                    mb_write.set((0.0, 255));
                    return;
                }
                let Some(shot) = Shot::take(a) else {
                    mb_write.set((dy, 0));
                    return;
                };
                let bar_px = ((dy * shot.scale) as u32).min(shot.buf.height());
                let w = shot.buf.width();
                let mut peak = 0_u8;
                for py in 0..bar_px {
                    for px in 0..w.min((360.0 * shot.scale) as u32) {
                        let p = shot.buf.as_slice()[(py * w + px) as usize];
                        peak = peak.max(p.r).max(p.g).max(p.b);
                    }
                }
                mb_write.set((dy, peak));
            }),
        ),
        Check(
            "menu: Linux in-window menu bar is compact and renders readable light text",
            Box::new(move |_, _| {
                let (dy, peak) = mb_read.get();
                if dy <= 0.0 {
                    return Ok(());
                }
                (dy <= 32.0 && peak >= 140)
                    .then_some(())
                    .ok_or(format!("menu_bar_h={dy:.1}, max_channel={peak} (expected compact <=32 and light text >=140)"))
            }),
        ),
        DoC("menu: Options › Check for Updates…", Box::new(|_, ctl| ctl.borrow_mut().menu_action("options.check_updates"))),
        Check(
            "menu: the updates dialog is open and says this version is the latest",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let want = format!("You're running Device v{}, the latest version.", env!("CARGO_PKG_VERSION"));
                (s.get_updates_open() && s.get_updates_text() == want.as_str() && !s.get_updates_download()).then_some(()).ok_or(format!(
                    "open {} text {:?}",
                    s.get_updates_open(),
                    s.get_updates_text()
                ))
            }),
        ),
        Do("menu: Escape closes it", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "menu: the updates dialog is closed",
            Box::new(|c, a| (!c.updates_open && !a.global::<Studio>().get_updates_open()).then_some(()).ok_or("still open".into())),
        ),
        DoC("menu: File › Export Project for Ableton Live…", Box::new(|_, ctl| ctl.borrow_mut().menu_action("file.export_ableton"))),
        Check(
            "menu: the export dialog opens on Project",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_export_open() && s.get_export_recipe() == 2).then_some(()).ok_or(format!(
                    "open {} recipe {}",
                    s.get_export_open(),
                    s.get_export_recipe()
                ))
            }),
        ),
        Do("menu: Escape closes the export dialog", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "menu: solo track 1 twice (two edits); Edit › Undo History…",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.project().tracks[0].id;
                c.toggle_solo(t);
                c.toggle_solo(t);
                c.menu_action("edit.undo_history");
            }),
        ),
        Check(
            "menu: Undo History lists Open Project and every edit, the last one current",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let rows: Vec<_> = s.get_undo_history_rows().iter().collect();
                let n = c.doc.history_steps().len();
                let last = rows.last();
                (s.get_undo_history_open()
                    && rows.len() == n + 1
                    && rows[0].label == "Open Project"
                    && last.is_some_and(|r| r.state == 1 && r.label == "Solo change" && r.time.contains(':')))
                .then_some(())
                .ok_or(format!("open {} rows {} steps {n}", s.get_undo_history_open(), rows.len()))
            }),
        ),
        DoC(
            "menu: pick the row two above the current one",
            Box::new(|_, ctl| {
                let depth = ctl.borrow().doc.undo_depth() as i32;
                ctl.borrow_mut().undo_history_travel(depth - 2);
            }),
        ),
        Check(
            "menu: both solo edits are undone and still listed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let rows: Vec<_> = s.get_undo_history_rows().iter().collect();
                let undone = rows.iter().filter(|r| r.state == 2).count();
                (!c.project().tracks[0].solo && undone == 2 && c.doc.can_redo())
                    .then_some(())
                    .ok_or(format!("solo {} undone rows {undone}", c.project().tracks[0].solo))
            }),
        ),
        DoC(
            "menu: Redo button (one step)",
            Box::new(|a, ctl| {
                let cur = a.global::<Studio>().get_undo_history_current();
                ctl.borrow_mut().undo_history_travel(cur + 1);
            }),
        ),
        Check("menu: the first solo edit is back", Box::new(|c, _| c.project().tracks[0].solo.then_some(()).ok_or("not soloed".into()))),
        DoC(
            "menu: undo it; Escape closes Undo History",
            Box::new(|a, ctl| {
                ctl.borrow_mut().undo();
                key(a, Key::Escape, false, false);
            }),
        ),
        Check(
            "menu: Undo History closed, track 1 not soloed",
            Box::new(|c, a| {
                (!c.undo_history_open && !a.global::<Studio>().get_undo_history_open() && !c.project().tracks[0].solo)
                    .then_some(())
                    .ok_or("still open or soloed".into())
            }),
        ),
        DoC(
            "menu: save the project, then forget its folder",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.recent_projects.clear();
                c.save_to(&d1);
                c.project_dir = None;
            }),
        ),
        Check(
            "menu: File › Open Recent lists it",
            Box::new(|_, a| {
                let names: Vec<String> = a.global::<Studio>().get_recent_projects().iter().map(|s| s.to_string()).collect();
                (names == ["Recent Song"]).then_some(()).ok_or(format!("{names:?}"))
            }),
        ),
        DoC("menu: open it from Open Recent", Box::new(|_, ctl| ctl.borrow_mut().open_recent(0))),
        Check(
            "menu: the project is open from its folder",
            Box::new(move |c, _| (c.project_dir.as_ref() == Some(&d2)).then_some(()).ok_or(format!("{:?}", c.project_dir))),
        ),
        DoC(
            "menu: Open Recent › Clear Menu; remove the folder",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.menu_action("file.clear_recent");
                c.project_dir = None;
                if let Some(parent) = d3.parent() {
                    let _ = std::fs::remove_dir_all(parent);
                }
            }),
        ),
        Check(
            "menu: Open Recent is empty",
            Box::new(|_, a| (a.global::<Studio>().get_recent_projects().row_count() == 0).then_some(()).ok_or("not empty".into())),
        ),
        DoC(
            "menu: open a recent project whose folder is gone",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.recent_projects = vec![run_dir().join("missing.dsproj").to_string_lossy().into_owned()];
                c.open_recent(0);
            }),
        ),
        Check(
            "menu: it leaves Open Recent",
            Box::new(|c, _| {
                c.settings.prefs.recent_projects.is_empty().then_some(()).ok_or(format!("{:?}", c.settings.prefs.recent_projects))
            }),
        ),
    ]
}

/// Update check (spec 022): a newer release shows the title-bar pill, which opens the dialog with
/// the version and notes; Download opens the release page (recorded: the self-test never opens a
/// browser or uses the network); with Settings › General's launch check off, nothing is shown.
pub(super) fn updates_steps() -> Vec<Step> {
    use Step::*;
    let reset = |c: &mut Controller, latest: crate::updates::Release| {
        c.dialogs_close();
        c.updates.state = Default::default();
        c.updates.opened = None;
        c.updates.check_override = Some(Ok(Some(latest)));
    };
    let current = || crate::updates::Release { version: env!("CARGO_PKG_VERSION").into(), ..Default::default() };
    vec![
        Check(
            "updates: no pill when this version is the latest",
            Box::new(|_, a| {
                let v = a.global::<Studio>().get_update_version();
                v.is_empty().then_some(()).ok_or(format!("pill {v:?}"))
            }),
        ),
        DoC(
            "updates: a launch check finds a newer release",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                reset(&mut c, crate::updates::sample_release());
                c.updates_check(false);
            }),
        ),
        Check(
            "updates: the pill shows the new version and the dialog stays closed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let want = crate::updates::sample_release().version;
                (s.get_update_version() == want.as_str() && !c.updates_open).then_some(()).ok_or(format!(
                    "pill {:?} open {}",
                    s.get_update_version(),
                    c.updates_open
                ))
            }),
        ),
        Do("updates: click the pill", Box::new(|a| click(a, win().0 - 227.0 - 15.0, 9.45 + 11.0))),
        Check(
            "updates: the dialog shows the new version, notes and Download",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let r = crate::updates::sample_release();
                let want = format!("Device {} is available. You're running v{}.", r.version, env!("CARGO_PKG_VERSION"));
                (c.updates_open
                    && s.get_updates_text() == want.as_str()
                    && s.get_updates_notes().row_count() == 3
                    && s.get_updates_more() == "and 12 more changes"
                    && s.get_updates_download())
                .then_some(())
                .ok_or(format!("open {} text {:?} more {:?}", c.updates_open, s.get_updates_text(), s.get_updates_more()))
            }),
        ),
        Do("updates: click Download", Box::new(|a| a.global::<Studio>().invoke_updates_download_clicked())),
        Check(
            "updates: the release page is opened and the dialog closed",
            Box::new(|c, _| {
                let want = crate::updates::sample_release().page;
                (c.updates.opened.as_deref() == Some(want.as_str()) && !c.updates_open)
                    .then_some(())
                    .ok_or(format!("opened {:?} open {}", c.updates.opened, c.updates_open))
            }),
        ),
        DoC(
            "updates: with the launch check off in Settings › General, a launch check shows nothing",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                reset(&mut c, crate::updates::sample_release());
                c.general_toggle(5);
                c.updates_check(false);
            }),
        ),
        Check(
            "updates: no pill",
            Box::new(|c, a| {
                let v = a.global::<Studio>().get_update_version();
                (v.is_empty() && !c.settings.prefs.general.check_updates_at_launch).then_some(()).ok_or(format!("pill {v:?}"))
            }),
        ),
        DoC(
            "updates: the menu still checks; restore the defaults",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.menu_action("options.check_updates");
                c.general_toggle(5);
            }),
        ),
        Check(
            "updates: the menu found it",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.updates_open && s.get_updates_download() && c.settings.prefs.general == crate::prefs::GeneralPrefs::self_test())
                    .then_some(())
                    .ok_or(format!("open {} download {}", c.updates_open, s.get_updates_download()))
            }),
        ),
        DoC(
            "updates: back to no update",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                reset(&mut c, current());
            }),
        ),
        Check(
            "updates: the pill is gone",
            Box::new(|c, a| {
                let v = a.global::<Studio>().get_update_version();
                (v.is_empty() && !c.updates_open).then_some(()).ok_or(format!("pill {v:?}"))
            }),
        ),
    ]
}
