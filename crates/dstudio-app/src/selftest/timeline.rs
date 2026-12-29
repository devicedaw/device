//! Self-test sections: the timeline view (sections, minimap, snap, tools, zoom) and the transport bar.

use super::harness::*;
use crate::controller::Controller;
use crate::{AppWindow, Studio, Tips};
use dstudio_core::PPQ;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::cell::Cell;
use std::rc::Rc;

/// Section lane under the loop strip (appended last; clears its sections at the end).
pub(super) fn section_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::SectionId;
    // Lane-local (x, y) → window: the lanes start at lane_x(), their ruler at track0_y() - RULER_H.
    fn row_y() -> f32 {
        lane_y0() + 31.8
    }
    fn bar_x(c: &Controller, bar: f64) -> f32 {
        let bpb = c.project().ticks_per_bar() as f64 / PPQ as f64;
        lane_x() + c.view.x_of(bar * bpb)
    }
    fn visible_x(c: &Controller, from: f64, to: f64) -> f32 {
        let lo = bar_x(c, from).max(lane_x());
        let hi = bar_x(c, to).min(lane_x() + c.lanes_size.0 - 10.0);
        (lo + hi) / 2.0
    }
    fn names(c: &Controller) -> Vec<String> {
        c.project().sections.iter().map(|s| s.name.clone()).collect()
    }
    fn bars(c: &Controller) -> Vec<i64> {
        let bar = c.project().ticks_per_bar();
        c.project().sections.iter().map(|s| s.length / bar).collect()
    }
    fn right_click(a: &AppWindow, x: f32, y: f32) {
        let w = a.window();
        let p = LogicalPosition::new(x, y);
        dispatch(w, WindowEvent::PointerMoved { position: p });
        dispatch(w, WindowEvent::PointerPressed { position: p, button: PointerEventButton::Right });
        dispatch(w, WindowEvent::PointerReleased { position: p, button: PointerEventButton::Right });
    }
    fn menu_row(a: &AppWindow, label: &str) -> Option<(f32, f32)> {
        let s = a.global::<Studio>();
        let items = s.get_menu_items();
        (0..slint::Model::row_count(&items))
            .filter_map(|i| slint::Model::row_data(&items, i))
            .find(|m| m.label == label)
            .map(|m| (s.get_menu_x() + 40.0, s.get_menu_y() + m.y + crate::clip_editor::clipedit::MENU_ROW / 2.0))
    }
    let first = Rc::new(Cell::new(0u64));
    let (f1, f2) = (first.clone(), first.clone());
    vec![
        DoC(
            "start the section lane at bar 1, click its +",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.view.start_beats = 0.0;
                    c.ui_dirty = true;
                }
                let x = lane_x() + ctl.borrow().section_add_x();
                click(a, x, row_y());
            }),
        ),
        Check(
            "+ added \"Marker 1\": 8 bars from bar 1, first colour, selected, one undo step",
            Box::new(move |c, _| {
                let p = c.project();
                let s = p.sections.first().ok_or("no section")?;
                f1.set(s.id.0);
                let ok = p.sections.len() == 1
                    && s.name == "Marker 1"
                    && s.length == 8 * p.ticks_per_bar()
                    && s.color == crate::sections::PALETTE[6]
                    && c.selected_section == Some(s.id)
                    && c.doc.undo_label() == Some("Add Section");
                ok.then_some(()).ok_or(format!("{:?} {:?}", names(c), c.doc.undo_label()))
            }),
        ),
        DoC(
            "click the + after it",
            Box::new(|a, ctl| {
                let x = lane_x() + ctl.borrow().section_add_x();
                click(a, x, row_y());
            }),
        ),
        Check(
            "\"Marker 2\" follows at bar 9 in the next colour",
            Box::new(|c, _| {
                let p = c.project();
                let ok = names(c) == ["Marker 1", "Marker 2"]
                    && p.section_start(1) == 8 * p.ticks_per_bar()
                    && p.sections[1].color == crate::sections::PALETTE[7];
                ok.then_some(()).ok_or(format!("{:?} {:?}", names(c), bars(c)))
            }),
        ),
        DoC(
            "drag Marker 1's right edge from bar 9 to bar 5",
            Box::new(|a, ctl| {
                let (x0, x1) = {
                    let c = ctl.borrow();
                    (bar_x(&c, 8.0) - 2.0, bar_x(&c, 4.0))
                };
                drag(a, x0, row_y(), x1, row_y());
            }),
        ),
        Check(
            "Marker 1 is 4 bars and Marker 2 moved with its end",
            Box::new(|c, _| {
                let p = c.project();
                (bars(c) == [4, 8] && p.section_start(1) == 4 * p.ticks_per_bar() && c.doc.undo_label() == Some("Resize Section"))
                    .then_some(())
                    .ok_or(format!("{:?}", bars(c)))
            }),
        ),
        DoC(
            "drag Marker 2 to bar 1",
            Box::new(|a, ctl| {
                let (x0, x1) = {
                    let c = ctl.borrow();
                    (bar_x(&c, 7.0), bar_x(&c, 0.2))
                };
                drag(a, x0, row_y(), x1, row_y());
            }),
        ),
        Check(
            "Marker 2 now comes first",
            Box::new(|c, _| {
                (names(c) == ["Marker 2", "Marker 1"] && c.doc.undo_label() == Some("Move Section"))
                    .then_some(())
                    .ok_or(format!("{:?}", names(c)))
            }),
        ),
        DoC(
            "double-click Marker 1",
            Box::new(|a, ctl| {
                let x = visible_x(&ctl.borrow(), 8.0, 12.0);
                double_click(a, x, row_y());
            }),
        ),
        Check(
            "rename popup open for the section",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                (s.get_rename_open() && s.get_rename_title() == "Rename marker" && c.rename_section == Some(SectionId(f2.get())))
                    .then_some(())
                    .ok_or(format!("open {} title {}", s.get_rename_open(), s.get_rename_title()))
            }),
        ),
        Do(
            "type Chorus, Enter",
            Box::new(|a| {
                key(a, "a", true, false);
                type_text(a, "Chorus");
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "renamed to Chorus (one undo step)",
            Box::new(|c, _| {
                (names(c) == ["Marker 2", "Chorus"] && c.doc.undo_label() == Some("Rename Section")).then_some(()).ok_or(format!(
                    "{:?} {:?}",
                    names(c),
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "right-click Chorus",
            Box::new(|a, ctl| {
                let x = visible_x(&ctl.borrow(), 8.0, 12.0);
                right_click(a, x, row_y());
            }),
        ),
        Check(
            "section menu: Duplicate, Rename, Delete marker, Clear all markers",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let ok = s.get_menu_open()
                    && ["Duplicate", "Rename…", "Delete marker", "Clear all markers"].iter().all(|l| menu_row(a, l).is_some());
                ok.then_some(()).ok_or(format!("open {}", s.get_menu_open()))
            }),
        ),
        Do(
            "choose Delete marker",
            Box::new(|a| {
                if let Some((x, y)) = menu_row(a, "Delete marker") {
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "Chorus deleted, menu closed",
            Box::new(|c, a| {
                (names(c) == ["Marker 2"] && !a.global::<Studio>().get_menu_open()).then_some(()).ok_or(format!("{:?}", names(c)))
            }),
        ),
        Do("Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "click Marker 2, press Delete",
            Box::new(|a, ctl| {
                let x = bar_x(&ctl.borrow(), 2.0);
                click(a, x, row_y());
                key(a, Key::Delete, false, false);
            }),
        ),
        Check(
            "undo restored Chorus; Delete removed the selected section",
            Box::new(|c, _| (names(c) == ["Chorus"]).then_some(()).ok_or(format!("{:?}", names(c)))),
        ),
        DoC(
            "right-click Chorus, Clear all markers",
            Box::new(|a, ctl| {
                let x = bar_x(&ctl.borrow(), 1.0);
                right_click(a, x, row_y());
                if let Some((x, y)) = menu_row(a, "Clear all markers") {
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "no sections left; the + is back at bar 1",
            Box::new(|c, _| {
                let x = c.section_add_x();
                (c.project().sections.is_empty() && approx(x, c.view.x_of(0.0) + 8.5, 0.01))
                    .then_some(())
                    .ok_or(format!("{:?} add x {x}", names(c)))
            }),
        ),
        DoC(
            "click +, right-click the new marker",
            Box::new(|a, ctl| {
                let x = lane_x() + ctl.borrow().section_add_x();
                click(a, x, row_y());
                let x = bar_x(&ctl.borrow(), 2.0);
                right_click(a, x, row_y());
            }),
        ),
        Check(
            "marker menu: Cut, Copy, Color, Insert on; Paste off with nothing copied",
            Box::new(|c, a| {
                let on = |l: &str| c.menu.items.iter().find(|(m, _)| m.label() == l).map(|(_, e)| *e);
                (a.global::<Studio>().get_menu_open()
                    && on("Cut") == Some(true)
                    && on("Copy") == Some(true)
                    && on("Paste") == Some(false)
                    && on("Color") == Some(true)
                    && on("Insert") == Some(true))
                .then_some(())
                .ok_or(format!("items {:?}", c.menu.items))
            }),
        ),
        DoC(
            "Color › Sea",
            Box::new(|a, ctl| {
                if let Some((x, y)) = menu_row(a, "Color") {
                    click(a, x, y);
                }
                let mut c = ctl.borrow_mut();
                let i = crate::sections::PALETTE_NAMES.iter().position(|n| *n == "Sea").unwrap();
                c.submenu_activate(i);
                c.update_ui(a);
            }),
        ),
        Check(
            "the marker takes the colour in one undo step",
            Box::new(|c, _| {
                let s = c.project().sections.first().ok_or("no marker")?;
                (s.color == crate::sections::PALETTE[12] && c.doc.undo_label() == Some("Section Color")).then_some(()).ok_or(format!(
                    "color {:06x} undo {:?}",
                    s.color,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "Copy, then Paste after it; Insert › Marker before the first",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(id) = c.project().sections.first().map(|s| s.id) else { return };
                c.selected_section = Some(id);
                c.copy_section(id);
                c.paste_section(Some(id));
                let x = bar_x(&c, 2.0);
                drop(c);
                right_click(a, x, row_y());
                if let Some((x, y)) = menu_row(a, "Insert") {
                    click(a, x, y);
                }
                let mut c = ctl.borrow_mut();
                c.submenu_activate(0);
                c.update_ui(a);
            }),
        ),
        Check(
            "markers: a new one before, the original, then its pasted copy in the same colour",
            Box::new(|c, _| {
                let p = c.project();
                let colors: Vec<u32> = p.sections.iter().map(|s| s.color).collect();
                let n = names(c);
                (n.len() == 3 && n[1] == "Marker 1" && n[2] == "Marker 1" && colors[1] == colors[2] && n[0].starts_with("Marker "))
                    .then_some(())
                    .ok_or(format!("{n:?} {colors:06x?}"))
            }),
        ),
        DoC(
            "sections move clips: on; two markers, a MIDI clip in the second, move it to the front",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.clear_sections();
                c.settings.prefs.general.sections_move_clips = true;
                c.insert_section(None);
                let second = c.insert_section(None);
                let p = c.project();
                let start = p.section_start(1) + dstudio_core::PPQ;
                let Some(track) = p.tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) else { return };
                let clip = dstudio_core::MidiClip { name: "Follow".into(), ..dstudio_core::MidiClip::empty(start, dstudio_core::PPQ) };
                c.execute(dstudio_core::Command::AddMidiClip { track, clip });
                if let Some(id) = second {
                    c.execute_section(dstudio_core::Command::MoveSection { section: id, index: 0 }, Vec::new());
                }
            }),
        ),
        Check(
            "sections move clips: the clip moved with its marker, in one Move Section undo step",
            Box::new(|c, _| {
                let p = c.project();
                let clip = p.tracks.iter().flat_map(|t| &t.midi_clips).find(|m| m.name == "Follow");
                let label = c.doc.undo_label().unwrap_or_default().to_string();
                (clip.is_some_and(|m| m.start == dstudio_core::PPQ) && label == "Move Section")
                    .then_some(())
                    .ok_or(format!("clip {:?} undo {label:?}", clip.map(|m| m.start)))
            }),
        ),
        DoC("sections move clips: undo once", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        Check(
            "sections move clips: undo puts the marker and the clip back together",
            Box::new(|c, _| {
                let p = c.project();
                let back = p.sections.len() == 2 && p.sections[0].name == "Marker 1";
                let clip = p.tracks.iter().flat_map(|t| &t.midi_clips).find(|m| m.name == "Follow");
                (back && clip.is_some_and(|m| m.start == p.section_start(1) + dstudio_core::PPQ)).then_some(()).ok_or(format!(
                    "{:?} clip {:?}",
                    names(c),
                    clip.map(|m| m.start)
                ))
            }),
        ),
        DoC(
            "sections move clips: delete the second marker removes its clip; then off",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some(id) = c.project().sections.get(1).map(|s| s.id) {
                    c.delete_section(id);
                }
                c.settings.prefs.general.sections_move_clips = false;
            }),
        ),
        Check(
            "sections move clips: the deleted marker took its clip with it",
            Box::new(|c, _| {
                let p = c.project();
                let gone = !p.tracks.iter().flat_map(|t| &t.midi_clips).any(|m| m.name == "Follow");
                (gone && p.sections.len() == 1).then_some(()).ok_or(format!("{:?}", names(c)))
            }),
        ),
        DoC(
            "clean up: clear all markers",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.clear_sections();
                c.section_clipboard = None;
            }),
        ),
    ]
}

/// Header minimap: bars, the window, drag / jump / fit / wheel (src/minimap.rs). Moves the view
/// and restores it at the end.
pub(super) fn minimap_steps() -> Vec<Step> {
    use Step::*;
    fn strip_x() -> f32 {
        geo().timeline_x + 200.6
    }
    fn strip_y() -> f32 {
        geo().timeline_y + 5.1 + 8.5
    }
    let before = Rc::new(Cell::new((0.0f64, 0.0f64)));
    let moved_from = Rc::new(Cell::new((0.0f64, 0.0f64)));
    let (b1, b2, b3) = (before.clone(), moved_from.clone(), moved_from.clone());
    let landing = Rc::new(Cell::new(0.0f32));
    let (l1, l2) = (landing.clone(), landing.clone());
    let moved_start = moved_from.clone();
    fn width(a: &AppWindow) -> f32 {
        a.global::<Studio>().get_minimap_width()
    }
    fn scroll(a: &AppWindow, x: f32, dx: f32, dy: f32) {
        dispatch(
            a.window(),
            WindowEvent::PointerScrolled { position: LogicalPosition::new(strip_x() + x, strip_y()), delta_x: dx, delta_y: dy },
        );
    }
    vec![
        DoC(
            "minimap: view at beat 200",
            Box::new(move |_, ctl| {
                crate::pointer::take_log();
                let mut c = ctl.borrow_mut();
                b1.set((c.view.start_beats, c.view.px_per_beat));
                c.view.start_beats = 200.0;
                c.ui_dirty = true;
            }),
        ),
        Check(
            "the strip is laid out and its window sits at the end of the map",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let span = c.lanes_size.0 as f64 / c.view.px_per_beat;
                let map = (200.0 + span).max(c.minimap_content_end_for_test());
                let (wx, ww) = (s.get_minimap_win_x(), s.get_minimap_win_w());
                let ok = width(a) > 100.0
                    && approx(wx, (200.0 / map) as f32, 1e-3)
                    && approx(ww, (span / map) as f32, 1e-3)
                    && s.get_minimap_bars().row_count() == c.clip_vis.iter().filter(|v| v.track_index < c.project().tracks.len()).count();
                ok.then_some(()).ok_or(format!("w {} win {wx} {ww} bars {}", width(a), s.get_minimap_bars().row_count()))
            }),
        ),
        DoC(
            "drag the window 40 px left",
            Box::new(move |a, ctl| {
                let (w, s) = (width(a), a.global::<Studio>());
                let x0 = (s.get_minimap_win_x() + s.get_minimap_win_w() / 2.0) * w;
                {
                    let c = ctl.borrow();
                    b2.set((c.view.start_beats, c.view.px_per_beat));
                }
                l1.set(strip_x() + x0);
                drag(a, strip_x() + x0, strip_y(), strip_x() + x0 - 40.0, strip_y());
            }),
        ),
        Check(
            "the drag hid the pointer and put it back on the grabbed spot (the window moved that far on the strip), same row, shown again",
            Box::new(move |c, a| {
                use crate::pointer::Op;
                let ops = crate::pointer::take_log();
                let (start0, _) = moved_start.get();
                let span = c.lanes_size.0 as f64 / c.view.px_per_beat;
                let map = (200.0 + span).max(c.minimap_content_end_for_test());
                let want = l2.get() - ((start0 - c.view.start_beats) / map) as f32 * a.global::<Studio>().get_minimap_width();
                let ok = matches!(ops.as_slice(), [Op::Hide, Op::Warp(x, y), Op::Show] if approx(*x, want, 2.0) && approx(*y, strip_y(), 1.0))
                    && !a.global::<Studio>().get_pointer_hidden();
                ok.then_some(()).ok_or(format!("{ops:?} want x {want}"))
            }),
        ),
        Check(
            "the view scrolled back (at most 40 px of map), at the same zoom",
            Box::new(move |c, a| {
                let (start0, ppb0) = b3.get();
                let w = width(a) as f64;
                let span = c.lanes_size.0 as f64 / c.view.px_per_beat;
                let max_move = 40.0 / w * (200.0 + span).max(16.0) + 0.05;
                let moved = start0 - c.view.start_beats;
                let ok = moved > 1.0 && moved <= max_move && approx((c.view.px_per_beat / ppb0) as f32, 1.0, 0.01) && c.mm.drag.is_none();
                ok.then_some(()).ok_or(format!("moved {moved} max {max_move} ppb {}", c.view.px_per_beat))
            }),
        ),
        DoC("click the strip's left end", Box::new(|a, _| click(a, strip_x() + 3.0, strip_y()))),
        Check(
            "the window jumped to the start of the song",
            Box::new(|c, _| approx(c.view.start_beats as f32, 0.0, 1e-3).then_some(()).ok_or(format!("start {}", c.view.start_beats))),
        ),
        DoC(
            "wheel over the strip scrolls",
            Box::new(|a, ctl| {
                ctl.borrow_mut().view.start_beats = 100.0;
                ctl.borrow_mut().ui_dirty = true;
                scroll(a, 20.0, 0.0, 30.0);
            }),
        ),
        Check(
            "the view moved back",
            Box::new(|c, _| {
                (c.view.start_beats < 99.5 && c.view.start_beats > 0.0).then_some(()).ok_or(format!("start {}", c.view.start_beats))
            }),
        ),
        DoC(
            "Ctrl + wheel zooms",
            Box::new(|a, ctl| {
                ctl.borrow_mut().view.px_per_beat = crate::timeline::DEFAULT_PX_PER_BEAT;
                dispatch(a.window(), WindowEvent::KeyPressed { text: Key::Control.into() });
                scroll(a, 20.0, 0.0, 40.0);
                dispatch(a.window(), WindowEvent::KeyReleased { text: Key::Control.into() });
            }),
        ),
        Check(
            "zoomed in",
            Box::new(|c, _| {
                (c.view.px_per_beat > crate::timeline::DEFAULT_PX_PER_BEAT * 1.05)
                    .then_some(())
                    .ok_or(format!("ppb {}", c.view.px_per_beat))
            }),
        ),
        DoC("double-click fits the arrangement", Box::new(|a, _| double_click(a, strip_x() + 30.0, strip_y()))),
        Check(
            "the view starts at 0 and shows the whole song plus slack",
            Box::new(|c, _| {
                let end = c.view.start_beats + c.lanes_size.0 as f64 / c.view.px_per_beat;
                let want = crate::minimap::fit(c.minimap_content_end_for_test()).end;
                (approx(c.view.start_beats as f32, 0.0, 1e-3) && approx(end as f32, want as f32, 0.05))
                    .then_some(())
                    .ok_or(format!("start {} end {end} want {want}", c.view.start_beats))
            }),
        ),
        DoC(
            "minimap: restore the view",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                let (s, p) = before.get();
                c.view.start_beats = s;
                c.view.px_per_beat = p;
                c.ui_dirty = true;
            }),
        ),
        Check(
            "view restored",
            Box::new(|c, _| (c.mm.drag.is_none() && c.view.start_beats < 1e6).then_some(()).ok_or("drag left open".to_string())),
        ),
    ]
}

/// Snap readout and menu in the timeline toolbar (src/snap.rs): Auto, a fixed size, Off.
pub(super) fn snap_steps() -> Vec<Step> {
    use Step::*;
    vec![
        DoC("snap: back to Auto after the sections that pinned a beat", Box::new(|_, ctl| ctl.borrow_mut().snap.grid = None)),
        Check(
            "snap: the readout starts at Auto with snapping on",
            Box::new(|c, a| {
                (a.global::<Studio>().get_snap_text() == "Auto" && c.snap_active())
                    .then_some(())
                    .ok_or(format!("text {}", a.global::<Studio>().get_snap_text()))
            }),
        ),
        DoC("snap: open the menu from the chevron", Box::new(|_, ctl| ctl.borrow_mut().snap_menu_toggle(900.0, 40.0))),
        Check(
            "snap: the menu lists Off, Auto and ten sizes, Auto checked",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let rows = s.get_snap_menu_items();
                let checked: Vec<usize> = (0..rows.row_count()).filter(|i| rows.row_data(*i).is_some_and(|r| r.checked)).collect();
                (s.get_snap_menu_open() && rows.row_count() == 12 && checked == [1]).then_some(()).ok_or(format!(
                    "open {} rows {} checked {checked:?}",
                    s.get_snap_menu_open(),
                    rows.row_count()
                ))
            }),
        ),
        DoC("snap: pick 1/16", Box::new(|a, _| a.global::<Studio>().invoke_snap_menu_pick(6))),
        Check(
            "snap: the readout says 1/16, the menu closed, snapping on",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (s.get_snap_text() == "1/16" && !s.get_snap_menu_open() && c.snap_active()).then_some(()).ok_or(format!(
                    "text {} open {}",
                    s.get_snap_text(),
                    s.get_snap_menu_open()
                ))
            }),
        ),
        DoC(
            "snap: pick Off",
            Box::new(|a, ctl| {
                ctl.borrow_mut().snap_menu_toggle(900.0, 40.0);
                a.global::<Studio>().invoke_snap_menu_pick(0);
            }),
        ),
        Check(
            "snap: Off reads Off and drags move freely",
            Box::new(|c, a| {
                let t = a.global::<Studio>().get_snap_text();
                (t == "Off" && !c.snap_active()).then_some(()).ok_or(format!("text {t}"))
            }),
        ),
        DoC(
            "snap: toggle the readout back on, then pick Auto",
            Box::new(|a, ctl| {
                ctl.borrow_mut().snap_toggle();
                ctl.borrow_mut().snap_menu_toggle(900.0, 40.0);
                a.global::<Studio>().invoke_snap_menu_pick(1);
            }),
        ),
        Check(
            "snap: Auto again",
            Box::new(|c, a| {
                let t = a.global::<Studio>().get_snap_text();
                (t == "Auto" && c.snap_active()).then_some(()).ok_or(format!("text {t}"))
            }),
        ),
    ]
}

/// Timeline header zoom sliders (roadmap G2): the horizontal one sets the zoom, the vertical one
/// every shown track's height (a view change, not an undo step); double-clicks reset both.
pub(super) fn zoom_slider_steps() -> Vec<Step> {
    use crate::timeline::DEFAULT_PX_PER_BEAT;
    use Step::*;
    let before = Rc::new(Cell::new(0usize));
    let b2 = before.clone();
    vec![
        DoC(
            "zoom sliders: drag both to the right end",
            Box::new(move |a, ctl| {
                b2.set(ctl.borrow().doc.undo_depth());
                let s = a.global::<Studio>();
                s.invoke_tl_zoom(1, 1.0);
                s.invoke_tl_zoom(0, 1.0);
            }),
        ),
        Check(
            "zoom sliders: closest zoom, every track five rows tall, knobs at the end, no undo step",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let tall = c.project().tracks.iter().take(c.view.pinned_from).all(|t| t.height == crate::fit::V_SLIDER.1);
                ((c.view.px_per_beat - crate::timeline::MAX_PX_PER_BEAT).abs() < 1e-6
                    && tall
                    && s.get_tl_hzoom() > 0.99
                    && s.get_tl_vzoom() > 0.99
                    && c.doc.undo_depth() == before.get())
                .then_some(())
                .ok_or(format!("ppb {} knobs {} {} undo {}", c.view.px_per_beat, s.get_tl_hzoom(), s.get_tl_vzoom(), c.doc.undo_depth()))
            }),
        ),
        Do(
            "zoom sliders: double-click both",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_tl_zoom_reset(1);
                s.invoke_tl_zoom_reset(0);
            }),
        ),
        Check(
            "zoom sliders: default zoom and row height again",
            Box::new(|c, _| {
                let unit = c.project().tracks.iter().take(c.view.pinned_from).all(|t| t.height == 1.0);
                ((c.view.px_per_beat - DEFAULT_PX_PER_BEAT).abs() < 1e-6 && unit).then_some(()).ok_or(format!("ppb {}", c.view.px_per_beat))
            }),
        ),
    ]
}

/// Edit tools (spec 012): the tool menu picks Scissors, T toggles it, a Scissors click splits a
/// clip (one undo step), a Marquee drag over two tracks then Delete cuts a hole through both,
/// ⌘Z restores it, Escape clears the range but keeps the tool.
pub(super) fn tool_steps() -> Vec<Step> {
    use crate::tools::Tool;
    use Step::*;
    use dstudio_core::{ClipId, Command, MidiClip, Track, TrackId};
    const B: i64 = dstudio_core::PPQ;
    fn spans(c: &Controller, track: usize) -> Vec<(i64, i64)> {
        c.project().tracks.get(track).map(|t| t.midi_clips.iter().map(|k| (k.start, k.end())).collect()).unwrap_or_default()
    }
    // A point low in track `track`'s lane at `beat` (clear of the clip name).
    fn lane_at(c: &Controller, track: usize, beat: f64) -> (f32, f32) {
        (lane_x() + c.view.x_of(beat), lane_y0() + c.view.track_top(track) + c.view.pitch(track) * 0.8)
    }
    let ids = Rc::new(Cell::new(0u64));
    let (i1, i2) = (ids.clone(), ids.clone());
    vec![
        DoC(
            "tools: two instrument tracks on top, each with a MIDI clip on beats 0-8",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.mixer_open {
                    c.toggle_mixer();
                }
                let n = c.project().next_id;
                let track = |id: u64, name: &str| {
                    Track::new(TrackId(id), dstudio_core::TrackKind::Instrument, name, dstudio_core::ColorIndex::FIRST)
                };
                c.execute(Command::Batch {
                    label: "tools test".into(),
                    commands: vec![
                        Command::AddTrack { index: Some(0), track: track(n, "Tools A") },
                        Command::AddTrack { index: Some(1), track: track(n + 1, "Tools B") },
                        Command::AddMidiClip { track: TrackId(n), clip: MidiClip { id: ClipId(n + 2), ..MidiClip::empty(0, 8 * B) } },
                        Command::AddMidiClip { track: TrackId(n + 1), clip: MidiClip { id: ClipId(n + 3), ..MidiClip::empty(0, 8 * B) } },
                    ],
                });
                i1.set(n);
                c.view.scroll_y = 0.0;
                c.view.start_beats = 0.0;
                c.snap.on = true;
                c.snap.grid = None;
                c.select_clip(None);
                c.ui_dirty = true;
            }),
        ),
        Do(
            "tools: open the tool menu and pick Scissors",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_tool_menu_toggle(900.0, 40.0);
                s.invoke_tool_pick(2);
            }),
        ),
        Check(
            "tools: Scissors is the tool, the header shows it, the menu closed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.tools.tool == Tool::Scissors && s.get_tool() == 2 && !s.get_tool_menu_open()).then_some(()).ok_or(format!(
                    "tool {:?} header {} open {}",
                    c.tools.tool,
                    s.get_tool(),
                    s.get_tool_menu_open()
                ))
            }),
        ),
        Do("tools: T", Box::new(|a| key(a, "t", false, false))),
        Check(
            "tools: T went back to Selector",
            Box::new(|c, _| (c.tools.tool == Tool::Selector).then_some(()).ok_or(format!("tool {:?}", c.tools.tool))),
        ),
        Do("tools: T again", Box::new(|a| key(a, "t", false, false))),
        DoC(
            "tools: a Scissors click at beat 4 of the first clip",
            Box::new(|a, ctl| {
                let (x, y) = lane_at(&ctl.borrow(), 0, 4.0);
                click(a, x, y);
            }),
        ),
        Check(
            "tools: the clip is cut in two at beat 4, one Split Clip step",
            Box::new(|c, _| {
                (spans(c, 0) == [(0, 4 * B), (4 * B, 8 * B)] && c.doc.undo_label() == Some("Split Clip")).then_some(()).ok_or(format!(
                    "spans {:?} undo {:?}",
                    spans(c, 0),
                    c.doc.undo_label()
                ))
            }),
        ),
        Do(
            "tools: pick the Marquee tool",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_tool_menu_toggle(900.0, 40.0);
                s.invoke_tool_pick(1);
            }),
        ),
        DoC(
            "tools: drag a range from beat 2 on the first track to beat 6 on the second",
            Box::new(|a, ctl| {
                let ((x0, y0), (x1, y1)) = {
                    let c = ctl.borrow();
                    (lane_at(&c, 0, 2.0), lane_at(&c, 1, 6.0))
                };
                drag(a, x0, y0, x1, y1);
            }),
        ),
        Check(
            "tools: the range covers beats 2-6 on both tracks and shows",
            Box::new(move |c, _| {
                let n = i2.get();
                let want = Some(dstudio_core::range::TimeRange { start: 2 * B, end: 6 * B, tracks: vec![TrackId(n), TrackId(n + 1)] });
                (c.tools.range == want && c.range_vis().is_some()).then_some(()).ok_or(format!("range {:?}", c.tools.range))
            }),
        ),
        Do("tools: Delete", Box::new(|a| key(a, Key::Delete, false, false))),
        Check(
            "tools: both tracks lost beats 2-6 in one Delete Range step",
            Box::new(|c, _| {
                let want = [(0, 2 * B), (6 * B, 8 * B)];
                (spans(c, 0) == want && spans(c, 1) == want && c.doc.undo_label() == Some("Delete Range")).then_some(()).ok_or(format!(
                    "spans {:?} {:?} undo {:?}",
                    spans(c, 0),
                    spans(c, 1),
                    c.doc.undo_label()
                ))
            }),
        ),
        Do("tools: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "tools: undo brought the clips back",
            Box::new(|c, _| {
                (spans(c, 0) == [(0, 4 * B), (4 * B, 8 * B)] && spans(c, 1) == [(0, 8 * B)]).then_some(()).ok_or(format!(
                    "spans {:?} {:?}",
                    spans(c, 0),
                    spans(c, 1)
                ))
            }),
        ),
        Do("tools: Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "tools: Escape cleared the range and kept the Marquee tool",
            Box::new(|c, _| {
                (c.tools.range.is_none() && c.tools.tool == Tool::Marquee)
                    .then_some(())
                    .ok_or(format!("range {:?} tool {:?}", c.tools.range, c.tools.tool))
            }),
        ),
        DoC(
            "tools: back to Selector, remove the test tracks",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.set_tool(Tool::Selector);
                let n = ids.get();
                c.execute(Command::Batch {
                    label: "tools test cleanup".into(),
                    commands: vec![Command::RemoveTrack { track: TrackId(n + 1) }, Command::RemoveTrack { track: TrackId(n) }],
                });
                c.ui_dirty = true;
            }),
        ),
    ]
}

/// The transport bar's project fields: tempo drag (one undo step), typed tempo, tap tempo (one
/// undo step per series), the Sig menu and the key picker. Puts 120 BPM, 4/4 and no key back.
pub(super) fn transport_fields_steps() -> Vec<Step> {
    use Step::*;
    let bpm = |c: &Controller| c.project().transport.bpm;
    vec![
        Check(
            "transport: starts at 120 BPM, 4/4, no key",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let t = &c.project().transport;
                (bpm(c) == 120.0
                    && (t.time_signature.numerator, t.time_signature.denominator) == (4, 4)
                    && t.key.is_none()
                    && s.get_bpm_text() == "120"
                    && s.get_key_text() == "")
                    .then_some(())
                    .ok_or(format!("bpm {} sig {}/{} key {:?}", bpm(c), t.time_signature.numerator, t.time_signature.denominator, t.key))
            }),
        ),
        Do(
            "hint: rest on the loop button for a second",
            Box::new(|a| {
                dispatch(a.window(), WindowEvent::PointerMoved { position: LogicalPosition::new(transport_x() + 481.0, 52.0) });
            }),
        ),
        Do("hint: the second passes", Box::new(|_| std::thread::sleep(std::time::Duration::from_millis(1100)))),
        Do("wait", Box::new(|_| {})),
        Check(
            "hint: it says what the button does, with its key",
            Box::new(|_, a| {
                let t = a.global::<Tips>();
                let want = format!("Toggle loop{}", a.global::<Studio>().get_key_hints().toggle_loop);
                (t.get_on() && t.get_text() == want).then_some(()).ok_or(format!("shown {} {:?}", t.get_on(), t.get_text()))
            }),
        ),
        Do("hint: press Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        Check("hint: a key takes it away", Box::new(|_, a| (!a.global::<Tips>().get_on()).then_some(()).ok_or("still there".to_string()))),
        Do(
            "transport: drag the tempo 25 points (right and up), pausing past the merge window",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_tempo_drag(0, 0.0, 0.0);
                s.invoke_tempo_drag(1, 10.0, 0.0);
                std::thread::sleep(std::time::Duration::from_millis(800));
                s.invoke_tempo_drag(1, 20.0, -5.0);
                s.invoke_tempo_drag(2, 20.0, -5.0);
            }),
        ),
        Check(
            "transport: 145 BPM, readout follows",
            Box::new(move |c, a| {
                let t = a.global::<Studio>().get_bpm_text();
                (bpm(c) == 145.0 && t == "145" && c.doc.undo_label() == Some("Tempo Change"))
                    .then_some(())
                    .ok_or(format!("bpm {} text {t}", bpm(c)))
            }),
        ),
        DoC("transport: one undo takes the whole drag back", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        Check("transport: 120 BPM again", Box::new(move |c, _| (bpm(c) == 120.0).then_some(()).ok_or(format!("bpm {}", bpm(c))))),
        Do(
            "transport: double-click the tempo, type 97.5, Return, then Space",
            Box::new(|a| {
                double_click(a, transport_x() + 744.0, 52.0);
                type_text(a, "97.5");
                key(a, Key::Return, false, false);
                key(a, " ", false, false);
            }),
        ),
        Check(
            "transport: 97.5 BPM shown with its decimal, and Space plays",
            Box::new(move |c, a| {
                let (t, playing) = (a.global::<Studio>().get_bpm_text(), space_plays(c));
                (bpm(c) == 97.5 && t == "97.5" && playing).then_some(()).ok_or(format!("bpm {} text {t} playing {playing}", bpm(c)))
            }),
        ),
        Do("transport: Space (stop)", Box::new(|a| key(a, " ", false, false))),
        DoC(
            "transport: tap four times half a second apart",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                for t in [500.0, 500.5, 501.0, 501.5] {
                    c.tap_tempo_at(t);
                }
            }),
        ),
        Check("transport: taps set 120 BPM", Box::new(move |c, _| (bpm(c) == 120.0).then_some(()).ok_or(format!("bpm {}", bpm(c))))),
        DoC("transport: one undo takes the tap series back", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        Check("transport: 97.5 BPM again", Box::new(move |c, _| (bpm(c) == 97.5).then_some(()).ok_or(format!("bpm {}", bpm(c))))),
        DoC("transport: start a fresh tap series", Box::new(|_, ctl| ctl.borrow_mut().tf.taps.clear())),
        Do(
            "transport: press Shift+T, then hold it (two auto-repeats)",
            Box::new(|a| {
                let w = a.window();
                dispatch(w, WindowEvent::KeyPressed { text: Key::Shift.into() });
                dispatch(w, WindowEvent::KeyPressed { text: "T".into() });
                dispatch(w, WindowEvent::KeyPressRepeated { text: "T".into() });
                dispatch(w, WindowEvent::KeyPressRepeated { text: "T".into() });
                dispatch(w, WindowEvent::KeyReleased { text: "T".into() });
                dispatch(w, WindowEvent::KeyReleased { text: Key::Shift.into() });
            }),
        ),
        Check(
            "transport: the held key counted as one tap, the tempo is unchanged",
            Box::new(move |c, _| {
                (c.tf.taps.len() == 1 && bpm(c) == 97.5).then_some(()).ok_or(format!("taps {} bpm {}", c.tf.taps.len(), bpm(c)))
            }),
        ),
        DoC("transport: end that series", Box::new(|_, ctl| ctl.borrow_mut().tf.taps.clear())),
        DoC(
            "transport: tap at 120 BPM, then twice as fast",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                for t in [600.0, 600.5, 601.0, 601.25] {
                    c.tap_tempo_at(t);
                }
            }),
        ),
        Check(
            "transport: the faster taps set 240 BPM",
            Box::new(move |c, _| (bpm(c) == 240.0).then_some(()).ok_or(format!("bpm {}", bpm(c)))),
        ),
        DoC("transport: undo once", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        Check(
            "transport: the change of pace was its own step: 120 BPM",
            Box::new(move |c, _| (bpm(c) == 120.0).then_some(()).ok_or(format!("bpm {}", bpm(c)))),
        ),
        DoC("transport: undo again", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        Check("transport: 97.5 BPM before the taps", Box::new(move |c, _| (bpm(c) == 97.5).then_some(()).ok_or(format!("bpm {}", bpm(c))))),
        Do(
            "transport: drag the tempo 3 points right from 97.5",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_tempo_drag(0, 0.0, 0.0);
                s.invoke_tempo_drag(1, 3.0, 0.0);
                s.invoke_tempo_drag(2, 3.0, 0.0);
            }),
        ),
        Check(
            "transport: the drag keeps the half beat: 100.5 BPM",
            Box::new(move |c, _| (bpm(c) == 100.5).then_some(()).ok_or(format!("bpm {}", bpm(c)))),
        ),
        DoC("transport: undo the drag", Box::new(|_, ctl| ctl.borrow_mut().undo())),
        Check(
            "transport: 97.5 BPM after the drag's undo",
            Box::new(move |c, _| (bpm(c) == 97.5).then_some(()).ok_or(format!("bpm {}", bpm(c)))),
        ),
        Do("transport: open the Sig menu", Box::new(|a| a.global::<Studio>().invoke_sig_menu_toggle())),
        Check(
            "transport: the Sig menu lists twelve signatures, 4/4 checked",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                let rows = s.get_sig_menu_items();
                let checked: Vec<String> =
                    (0..rows.row_count()).filter_map(|i| rows.row_data(i)).filter(|r| r.checked).map(|r| r.label.to_string()).collect();
                (s.get_sig_menu_open() && rows.row_count() == 12 && checked == ["4/4"]).then_some(()).ok_or(format!(
                    "open {} rows {} checked {checked:?}",
                    s.get_sig_menu_open(),
                    rows.row_count()
                ))
            }),
        ),
        Do("transport: pick 6/8", Box::new(|a| a.global::<Studio>().invoke_sig_menu_pick(8))),
        Check(
            "transport: 6/8, menu closed, bars are three beats",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (s.get_sig_text() == "6/8" && !s.get_sig_menu_open() && c.project().ticks_per_bar() == 3 * dstudio_core::PPQ)
                    .then_some(())
                    .ok_or(format!("sig {} open {}", s.get_sig_text(), s.get_sig_menu_open()))
            }),
        ),
        Do(
            "transport: open the key picker, choose Minor, then A",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_key_menu_toggle();
                s.invoke_key_mode(true);
                s.invoke_key_pick(9);
            }),
        ),
        Check(
            "transport: A minor, readout Am, picker still open",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let k = c.project().transport.key;
                (k == Some(dstudio_core::model::ProjectKey { root: 9, minor: true })
                    && s.get_key_text() == "Am"
                    && s.get_key_menu_open()
                    && s.get_key_root() == 9)
                    .then_some(())
                    .ok_or(format!("key {k:?} text {} open {}", s.get_key_text(), s.get_key_menu_open()))
            }),
        ),
        Do("transport: switch to Major", Box::new(|a| a.global::<Studio>().invoke_key_mode(false))),
        Check(
            "transport: A major",
            Box::new(|c, a| {
                let k = c.project().transport.key;
                (k == Some(dstudio_core::model::ProjectKey { root: 9, minor: false }) && a.global::<Studio>().get_key_text() == "A")
                    .then_some(())
                    .ok_or(format!("key {k:?}"))
            }),
        ),
        Do("transport: No key", Box::new(|a| a.global::<Studio>().invoke_key_clear())),
        Check(
            "transport: no key, dash shown, picker closed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.project().transport.key.is_none() && s.get_key_text() == "" && !s.get_key_menu_open())
                    .then_some(())
                    .ok_or(format!("key {:?}", c.project().transport.key))
            }),
        ),
        Do(
            "transport: open the Sig menu, Down, Enter",
            Box::new(|a| {
                a.global::<Studio>().invoke_sig_menu_toggle();
                key(a, Key::DownArrow, false, false);
            }),
        ),
        Check(
            "transport: the highlight moved from 6/8 to 7/8",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_sig_menu_open() && s.get_sig_menu_active() == 9).then_some(()).ok_or(format!(
                    "open {} active {}",
                    s.get_sig_menu_open(),
                    s.get_sig_menu_active()
                ))
            }),
        ),
        Do("transport: Enter picks it", Box::new(|a| key(a, Key::Return, false, false))),
        Check(
            "transport: 7/8 from the keyboard, menu closed",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_sig_text() == "7/8" && !s.get_sig_menu_open()).then_some(()).ok_or(format!(
                    "sig {} open {}",
                    s.get_sig_text(),
                    s.get_sig_menu_open()
                ))
            }),
        ),
        Do(
            "transport: key picker from the keyboard: Right, Right, Down, Enter, M",
            Box::new(|a| {
                a.global::<Studio>().invoke_key_menu_toggle();
                key(a, Key::RightArrow, false, false);
                key(a, Key::RightArrow, false, false);
                key(a, Key::DownArrow, false, false);
                key(a, Key::Return, false, false);
                key(a, "m", false, false);
            }),
        ),
        Check(
            "transport: F# minor, picker open",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let k = c.project().transport.key;
                (k == Some(dstudio_core::model::ProjectKey { root: 6, minor: true }) && s.get_key_text() == "F#m" && s.get_key_menu_open())
                    .then_some(())
                    .ok_or(format!("key {k:?} open {}", s.get_key_menu_open()))
            }),
        ),
        Do("transport: Backspace is No key", Box::new(|a| key(a, Key::Backspace, false, false))),
        Check(
            "transport: no key after Backspace, picker closed",
            Box::new(|c, a| {
                (c.project().transport.key.is_none() && !a.global::<Studio>().get_key_menu_open())
                    .then_some(())
                    .ok_or(format!("key {:?}", c.project().transport.key))
            }),
        ),
        Do("transport: type 120slow", Box::new(|a| a.global::<Studio>().invoke_tempo_text("120slow".into()))),
        Check(
            "transport: text after the number is refused, still 97.5",
            Box::new(move |c, _| (bpm(c) == 97.5).then_some(()).ok_or(format!("bpm {}", bpm(c)))),
        ),
        DoC(
            "transport: three taps at 120, type 97.5, one more tap",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                for t in [700.0, 700.5, 701.0] {
                    c.tap_tempo_at(t);
                }
                c.tempo_text("97.5");
                c.tap_tempo_at(701.5);
            }),
        ),
        Check(
            "transport: typing ended the tap series: still 97.5",
            Box::new(move |c, _| (bpm(c) == 97.5).then_some(()).ok_or(format!("bpm {}", bpm(c)))),
        ),
        DoC("transport: type 97.5 again (ends the series)", Box::new(|_, ctl| ctl.borrow_mut().tempo_text("97.5"))),
        // The key press is checked for routing only; the second tap gets a timestamp half a
        // second after it, so the tempo does not depend on how fast the runner is.
        Do("transport: Shift+T", Box::new(|a| key(a, "T", false, true))),
        Check(
            "transport: Shift+T started a tap series, the tempo is unchanged",
            Box::new(move |c, _| {
                (c.tf.taps.len() == 1 && bpm(c) == 97.5).then_some(()).ok_or(format!("taps {} bpm {}", c.tf.taps.len(), bpm(c)))
            }),
        ),
        DoC(
            "transport: a second tap half a second after the key press",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.tf.taps.first().copied().unwrap_or(0.0) + 0.5;
                c.tap_tempo_at(t);
            }),
        ),
        Check(
            "transport: the two taps set 120 BPM",
            Box::new(move |c, _| (bpm(c) == 120.0).then_some(()).ok_or(format!("bpm {}", bpm(c)))),
        ),
        DoC(
            "transport: back to 97.5, then Settings open with the Sig menu",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.tempo_text("97.5");
                c.sig_menu_toggle();
                c.toggle_settings();
            }),
        ),
        Do(
            "transport: Down and Enter behind Settings",
            Box::new(|a| {
                key(a, Key::DownArrow, false, false);
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "transport: the signature did not change behind Settings",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_sig_text() == "7/8").then_some(()).ok_or(format!("sig {}", s.get_sig_text()))
            }),
        ),
        DoC(
            "transport: close Settings and the menu",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.toggle_settings();
                c.transport_menus_dismiss();
            }),
        ),
        DoC(
            "transport: back to 120 BPM and 4/4",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.execute(dstudio_core::Command::SetTempo { bpm: 120.0, at: None });
                c.execute(dstudio_core::Command::SetTimeSignature { numerator: 4, denominator: 4 });
            }),
        ),
    ]
}

/// Zoom to fit: W fits the song, then the selected clip, to the lanes' width; H sizes the
/// track rows to fill the lanes' height. The view and row heights are put back at the end.
pub(super) fn zoom_fit_steps() -> Vec<Step> {
    use Step::*;
    type Saved = (f64, f64, f64, Vec<(dstudio_core::TrackId, f32)>);
    let saved: Rc<std::cell::RefCell<Option<Saved>>> = Rc::new(std::cell::RefCell::new(None));
    let (s1, s2) = (saved.clone(), saved.clone());
    fn span_ok(c: &Controller, range: (f64, f64)) -> Result<(), String> {
        let w = c.lanes_size.0;
        let (a, b) = (c.view.x_of(range.0), c.view.x_of(range.1));
        // Inside the lanes and filling most of them.
        (a >= -0.5 && b <= w + 0.5 && b - a > 0.9 * w)
            .then_some(())
            .ok_or(format!("range {range:?} at x {a}..{b} of {w}, start {} ppb {}", c.view.start_beats, c.view.px_per_beat))
    }
    vec![
        DoC(
            "zoom fit: zoom far in and scroll to beat 40, then press W",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    let heights = c.project().tracks.iter().map(|t| (t.id, t.height)).collect();
                    *s1.borrow_mut() = Some((c.view.start_beats, c.view.px_per_beat, c.view.scroll_y, heights));
                    c.select_clip(None);
                    c.view.px_per_beat = 400.0;
                    c.view.start_beats = 40.0;
                    c.ui_dirty = true;
                }
                key(a, "w", false, false);
            }),
        ),
        Check(
            "zoom fit: the whole song spans the lanes",
            Box::new(|c, _| {
                let end = crate::minimap::content_end(&c.clip_vis);
                if end <= 0.0 {
                    return Err("no clips in the project".into());
                }
                span_ok(c, (0.0, end))
            }),
        ),
        DoC(
            "zoom fit: select the first clip, press W",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    let id = c
                        .project()
                        .tracks
                        .iter()
                        .flat_map(|t| t.clips.iter().map(|cl| cl.id).chain(t.midi_clips.iter().map(|m| m.id)))
                        .next();
                    c.select_clip(id);
                    c.rebuild_vis();
                }
                key(a, "w", false, false);
            }),
        ),
        Check(
            "zoom fit: the selected clip spans the lanes",
            Box::new(|c, _| {
                let sel: Vec<_> = c.clip_vis.iter().filter(|v| v.selected).collect();
                let [v] = sel[..] else { return Err(format!("{} clips selected", sel.len())) };
                span_ok(c, (v.start_beats, v.start_beats + v.len_beats.max(4.0)))
            }),
        ),
        Do("zoom fit: press H", Box::new(|a| key(a, "h", false, false))),
        Check(
            "zoom fit: every shown row has the same height and together they fill the lanes",
            Box::new(|c, _| {
                let p = c.project();
                let n = p.tracks.len().min(c.view.pinned_from);
                let shown: Vec<_> = (0..n).filter(|&i| !c.hidden_by_fold(&p.tracks[i])).collect();
                let h0 = p.tracks[shown[0]].height;
                let same = shown.iter().all(|&i| p.tracks[i].height == h0);
                let (lo, hi) = dstudio_core::Track::HEIGHT_RANGE;
                let bottom = c.view.track_top(n.saturating_sub(1)) + c.view.track_span(n.saturating_sub(1));
                let limit = c.lanes_size.1 - c.view.footer_h();
                let fills = h0 == lo || h0 == hi || (bottom <= limit + 0.5 && bottom > limit - 2.0 * shown.len() as f32);
                (same && fills && c.view.scroll_y == 0.0).then_some(()).ok_or(format!(
                    "heights {:?} bottom {bottom} limit {limit}",
                    shown.iter().map(|&i| p.tracks[i].height).collect::<Vec<_>>()
                ))
            }),
        ),
        DoC(
            "zoom fit: put the view and row heights back",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some((start, ppb, scroll, heights)) = s2.borrow_mut().take() {
                    c.view.start_beats = start;
                    c.view.px_per_beat = ppb;
                    c.view.scroll_y = scroll;
                    for (id, h) in heights {
                        let _ = c.doc.set_track_height(id, h);
                    }
                }
                c.select_clip(None);
                c.ui_dirty = true;
            }),
        ),
    ]
}

/// The timeline ruler's bar labels at several zooms: the rule is a label every
/// power-of-two bars once the bars are 50 px apart, starting at bar 1.
pub(super) fn ruler_zoom_steps() -> Vec<Step> {
    use Step::*;
    let saved = Rc::new(Cell::new((0.0f64, 0.0f64)));
    let save = saved.clone();
    let mut v: Vec<Step> = vec![DoC(
        "ruler: remember the view",
        Box::new(move |_, ctl| {
            let c = ctl.borrow();
            save.set((c.view.start_beats, c.view.px_per_beat));
        }),
    )];
    let zooms: [(&'static str, &'static str, f64, i64); 5] = [
        ("ruler: zoom out to 12.5 %", "labels every 8 bars at 12.5 %", 0.125, 8),
        ("ruler: zoom out to 25 %", "labels every 4 bars at 25 %", 0.25, 4),
        ("ruler: default zoom", "a label on every bar at 100 %", 1.0, 1),
        ("ruler: zoom in to 400 %", "a label on every bar at 400 %", 4.0, 1),
        ("ruler: zoom in to 1500 %", "a label on every bar at 1500 %", 15.0, 1),
    ];
    for (name, check, factor, want_bars) in zooms {
        v.push(DoC(
            name,
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.view.start_beats = 0.0;
                c.view.px_per_beat = crate::timeline::DEFAULT_PX_PER_BEAT * factor;
                c.ui_dirty = true;
            }),
        ));
        v.push(Check(
            check,
            Box::new(move |c, a| {
                let labels = a.global::<Studio>().get_ruler_labels();
                let rows: Vec<(f32, String)> = (0..slint::Model::row_count(&labels))
                    .filter_map(|i| slint::Model::row_data(&labels, i))
                    .map(|l| (l.x, l.text.to_string()))
                    .collect();
                let gap = want_bars as f64 * 4.0 * c.view.px_per_beat;
                let ok = !rows.is_empty()
                    && rows[0].1 == "1"
                    && rows.windows(2).all(|w| {
                        let (n0, n1): (i64, i64) = (w[0].1.parse().unwrap_or(0), w[1].1.parse().unwrap_or(0));
                        n1 - n0 == want_bars && ((w[1].0 - w[0].0) as f64 - gap).abs() < 0.5 && gap >= 49.0
                    });
                ok.then_some(()).ok_or(format!("labels {rows:?} want every {want_bars} bars"))
            }),
        ));
    }
    let saved_check = saved.clone();
    v.push(DoC(
        "ruler: restore the view",
        Box::new(move |_, ctl| {
            let mut c = ctl.borrow_mut();
            let (s, p) = saved.get();
            c.view.start_beats = s;
            c.view.px_per_beat = p;
            c.ui_dirty = true;
        }),
    ));
    v.push(Check(
        "ruler: view restored",
        Box::new(move |c, _| {
            approx(c.view.px_per_beat as f32, saved_check.get().1 as f32, 0.01).then_some(()).ok_or(format!("ppb {}", c.view.px_per_beat))
        }),
    ));
    v
}
