//! Self-test sections: the track menu, renaming and groups.

use super::harness::*;
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::TrackKind;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

/// Group (folder) tracks: Cmd+G groups the selected track, the header shows the fold chevron and
/// its track's inset, folding hides the track's row, a track joins from the Out menu, the group
/// moves with its tracks, and Ungroup sends them back to the master. All undone at the end.
pub(super) fn group_steps() -> Vec<Step> {
    use Step::*;
    fn group(c: &Controller) -> Option<&dstudio_core::Track> {
        c.project().tracks.iter().find(|t| t.is_group())
    }
    fn row(a: &AppWindow, i: usize) -> Option<crate::TrackRow> {
        slint::Model::row_data(&a.global::<Studio>().get_tracks(), i)
    }
    fn names(c: &Controller) -> Vec<String> {
        c.project().tracks.iter().map(|t| t.name.clone()).collect()
    }
    let hist = Rc::new(Cell::new(0usize));
    let (h1, h2) = (hist.clone(), hist.clone());
    vec![
        DoC(
            "groups: select track 1, press Cmd+G",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    h1.set(c.doc.history_labels().len());
                    let t = c.project().tracks[0].id;
                    c.select_track(t);
                }
                key(a, "g", true, false);
            }),
        ),
        Check(
            "groups: one Group Tracks step; Group above track 1, which plays into it; the inspector shows a group",
            Box::new(|c, a| {
                let g = group(c).ok_or(format!("no group; tracks {:?}", names(c)))?;
                let t1 = &c.project().tracks[1];
                let (r0, r1) = (row(a, 0).ok_or("no row 0")?, row(a, 1).ok_or("no row 1")?);
                let s = a.global::<Studio>();
                (c.doc.undo_label() == Some("Group Tracks")
                    && c.project().tracks[0].id == g.id
                    && g.name == "Group"
                    && t1.output == Some(g.id)
                    && r0.is_group
                    && r0.depth == 0
                    && r1.depth == 1
                    && c.selected_track == Some(g.id)
                    && s.get_sel_group()
                    && !s.get_sel_return())
                .then_some(())
                .ok_or(format!(
                    "undo {:?} tracks {:?} out {:?} rows ({}, {}) sel-group {}",
                    c.doc.undo_label(),
                    names(c),
                    t1.output,
                    r0.is_group,
                    r1.depth,
                    s.get_sel_group()
                ))
            }),
        ),
        DoC(
            "groups: fold the group (its chevron)",
            Box::new(|a, ctl| {
                let id = group(&ctl.borrow()).map(|g| g.id.0 as i32).unwrap_or(-1);
                a.global::<Studio>().invoke_group_fold(id);
            }),
        ),
        Check(
            "groups: folded, the group's track has no row height and the group stays selected",
            Box::new(|c, a| {
                let (r0, r1) = (row(a, 0).ok_or("no row 0")?, row(a, 1).ok_or("no row 1")?);
                (r0.folded && r1.h == 0.0 && c.view.pitch(1) == 0.0 && c.selected_track == group(c).map(|g| g.id))
                    .then_some(())
                    .ok_or(format!("folded {} h {} pitch {}", r0.folded, r1.h, c.view.pitch(1)))
            }),
        ),
        DoC(
            "groups: unfold, route the next ungrouped track into the group (Out menu)",
            Box::new(|a, ctl| {
                let id = group(&ctl.borrow()).map(|g| g.id).unwrap_or(dstudio_core::TrackId(0));
                a.global::<Studio>().invoke_group_fold(id.0 as i32);
                let mut c = ctl.borrow_mut();
                if let Some(t) = c.project().tracks.iter().find(|t| !t.is_bus() && t.output.is_none()).map(|t| t.id) {
                    c.route_to_group(t, Some(id));
                }
            }),
        ),
        Check(
            "groups: both tracks play into the group, right below it",
            Box::new(|c, a| {
                let g = group(c).ok_or("no group")?;
                let p = c.project();
                let ok = p.tracks[1].output == Some(g.id)
                    && p.tracks[2].output == Some(g.id)
                    && p.group_members(g.id).count() == 2
                    && c.doc.undo_label() == Some("Output Change")
                    && row(a, 2).is_some_and(|r| r.depth == 1 && r.h > 0.0);
                ok.then_some(()).ok_or(format!("tracks {:?} undo {:?}", names(c), c.doc.undo_label()))
            }),
        ),
        DoC(
            "groups: add an audio track at the end, drag the group header below it",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = dstudio_core::Track::new(dstudio_core::TrackId(0), TrackKind::Audio, "Below", dstudio_core::ColorIndex(2));
                c.execute(dstudio_core::Command::AddTrack { index: None, track: t });
                let end = c.project().ordinary_track_count();
                if let Some(g) = group(&c).map(|g| g.id) {
                    c.drop_track(g, end, None);
                }
            }),
        ),
        Check(
            "groups: the group moved with its two tracks (one Move Track step)",
            Box::new(|c, _| {
                let p = c.project();
                let g = group(c).ok_or("no group")?;
                let n = p.ordinary_track_count();
                (c.doc.undo_label() == Some("Move Track")
                    && n >= 4
                    && p.tracks[n - 3].id == g.id
                    && p.tracks[n - 2].output == Some(g.id)
                    && p.tracks[n - 1].output == Some(g.id)
                    && p.tracks[n - 4].name == "Below")
                    .then_some(())
                    .ok_or(format!("tracks {:?} undo {:?}", names(c), c.doc.undo_label()))
            }),
        ),
        DoC(
            "groups: select the group, its strip's Sends +: a new return, send the group to it at -6 dB",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(g) = group(&c).map(|g| g.id) else { return };
                c.select_track(g);
                if let Some(r) = c.sends_add_return(g) {
                    c.set_send_level(g, r, 0.5);
                    c.send_gesture_end();
                }
            }),
        ),
        Check(
            "groups: the group sends into the return, its strip shows Sends and the Out menu",
            Box::new(|c, a| {
                let g = group(c).ok_or("no group")?;
                let r = c.project().returns().last().map(|r| r.id).ok_or("no return")?;
                let st = a.global::<Studio>();
                (g.sends.len() == 1
                    && g.sends[0].target == r
                    && g.sends[0].level == 0.5
                    && c.doc.undo_label() == Some("Send Level Change")
                    && st.get_sel_can_send()
                    && st.get_sel_can_route())
                .then_some(())
                .ok_or(format!(
                    "sends {:?} undo {:?} can send {} can route {}",
                    g.sends,
                    c.doc.undo_label(),
                    st.get_sel_can_send(),
                    st.get_sel_can_route()
                ))
            }),
        ),
        DoC(
            "groups: Ungroup",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some(g) = group(&c).map(|g| g.id) {
                    c.ungroup(g);
                }
            }),
        ),
        Check(
            "groups: the group is gone and its tracks play into the master",
            Box::new(|c, _| {
                (c.doc.undo_label() == Some("Ungroup")
                    && group(c).is_none()
                    && c.project().tracks.iter().all(|t| t.output.is_none_or(|o| c.project().track(o).is_some_and(|r| r.is_return()))))
                .then_some(())
                .ok_or(format!("tracks {:?} undo {:?}", names(c), c.doc.undo_label()))
            }),
        ),
        DoC(
            "groups: undo back to the start",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                for _ in h2.get()..c.doc.history_labels().len() {
                    c.undo();
                }
            }),
        ),
        Check(
            "groups: no group left after undo",
            Box::new(move |c, _| {
                (group(c).is_none() && c.doc.history_labels().len() == hist.get()).then_some(()).ok_or(format!(
                    "tracks {:?} history {}",
                    names(c),
                    c.doc.history_labels().len()
                ))
            }),
        ),
    ]
}

/// Track rename: double-click the selected track's name in the inspector, type, Enter. An
/// empty name and Escape leave the name alone; undo restores it.
/// Track header menu and reorder drag (src/track_menu.rs).
pub(super) fn track_menu_steps() -> Vec<Step> {
    use Step::*;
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
            .find(|m| m.label == label && m.enabled)
            .map(|m| (s.get_menu_x() + 40.0, s.get_menu_y() + m.y + crate::clip_editor::clipedit::MENU_ROW / 2.0))
    }
    // Middle of track `i`'s header row, over its number (no control there).
    fn row_xy(c: &Controller, i: usize) -> (f32, f32) {
        (tracks_x() + 15.0, track0_y() + c.view.track_offset(i) + c.view.pitch(i) / 2.0 - c.view.scroll_y as f32)
    }
    // On track `i`'s name; its row is unscaled and in no group.
    fn name_xy(c: &Controller, i: usize) -> (f32, f32) {
        (tracks_x() + 55.0, row_xy(c, i).1 - c.view.pitch(i) / 2.0 + 28.0)
    }
    fn ids(c: &Controller) -> Vec<u64> {
        c.project().tracks.iter().map(|t| t.id.0).collect()
    }
    let before: Rc<RefCell<Vec<u64>>> = Rc::new(RefCell::new(Vec::new()));
    let (b0, b1, b2, b3, b4) = (before.clone(), before.clone(), before.clone(), before.clone(), before.clone());
    let (b5, b6) = (before.clone(), before.clone());
    vec![
        DoC(
            "track menu: mixer closed, lanes scrolled to the top, two ordinary tracks",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if c.mixer_open {
                    c.toggle_mixer();
                }
                if c.project().ordinary_track_count() < 2 {
                    c.add_audio_track();
                }
                // The swatch step below turns track 1 teal: start from another colour (a part run,
                // --self-test-part, reaches here without the sections that recolour it).
                if let Some(t) = c.project().tracks.first().filter(|t| t.color.0 == 6).map(|t| t.id) {
                    c.execute(dstudio_core::Command::SetTrackColor { track: t, color: dstudio_core::ColorIndex(0) });
                }
                c.view.scroll_y = 0.0;
                c.ui_dirty = true;
                *b0.borrow_mut() = ids(&c);
            }),
        ),
        DoC(
            "track menu: right-click track 1's header",
            Box::new(|a, ctl| {
                let (x, y) = row_xy(&ctl.borrow(), 0);
                right_click(a, x, y);
            }),
        ),
        Check(
            "track menu: Rename… to Delete track and the five add-track rows, in order; track 1 selected",
            Box::new(|c, a| {
                // An instrument track (what track 1 is after the sections before) has its instrument first.
                let first = c.project().tracks.first().ok_or("no tracks")?;
                let open = (first.kind == TrackKind::Instrument)
                    .then(|| [c.menu_label(crate::controller::MenuAction::OpenInstrument), "Insert empty MIDI clip".into()]);
                let rows = [
                    "Rename…",
                    "Duplicate track",
                    "Duplicate with clips",
                    "Bounce track in place",
                    "Reset track height",
                    "Reset all track heights",
                    if c.auto.shown { "Hide automation" } else { "Show automation" },
                    "Group track",
                    "Copy effects",
                    "Delete track",
                    "Audio track",
                    "Instrument track",
                    "Sampler track",
                    "Drum track",
                    "Return track",
                ];
                let want: Vec<String> = open.into_iter().flatten().chain(rows.map(String::from)).collect();
                let l = menu_labels(a);
                let ok = a.global::<Studio>().get_menu_open() && l == want && c.selected_track == Some(first.id);
                ok.then_some(()).ok_or(format!("open {} {l:?} selected {:?}", a.global::<Studio>().get_menu_open(), c.selected_track))
            }),
        ),
        Do(
            "track menu: choose Sampler track",
            Box::new(|a| {
                if let Some((x, y)) = menu_row(a, "Sampler track") {
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "track menu: a Sampler track right below track 1, playing the Sampler, selected, one undo step",
            Box::new(move |c, _| {
                let p = c.project();
                let t = &p.tracks[1];
                let ok = p.tracks.len() == b5.borrow().len() + 1
                    && t.kind == dstudio_core::TrackKind::Instrument
                    && t.instrument_plugin.as_ref().is_some_and(|d| d.plugin.id == "sampler-steam")
                    && c.selected_track == Some(t.id)
                    && c.doc.undo_label() == Some("Add Sampler Track");
                ok.then_some(()).ok_or(format!("{} tracks, undo {:?}", p.tracks.len(), c.doc.undo_label()))
            }),
        ),
        Do("track menu: Cmd+Z the Sampler track", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "track menu: right-click track 1's name",
            Box::new(|a, ctl| {
                let (x, y) = name_xy(&ctl.borrow(), 0);
                right_click(a, x, y);
            }),
        ),
        Do(
            "track menu: choose Duplicate with clips",
            Box::new(|a| {
                if let Some((x, y)) = menu_row(a, "Duplicate with clips") {
                    click(a, x, y);
                }
            }),
        ),
        Check(
            "track menu: the copy sits below track 1 with its name, colour and clips, selected, one undo step",
            Box::new(move |c, _| {
                let p = c.project();
                let n = b1.borrow().len();
                let (src, copy) = (&p.tracks[0], &p.tracks[1]);
                let ok = p.tracks.len() == n + 1
                    && copy.id != src.id
                    && copy.name == src.name
                    && copy.color == src.color
                    && copy.clips.len() == src.clips.len()
                    && copy.midi_clips.len() == src.midi_clips.len()
                    && c.selected_track == Some(copy.id)
                    && c.doc.undo_label() == Some("Duplicate Track with Clips");
                ok.then_some(()).ok_or(format!("{} tracks (was {n}), undo {:?}", p.tracks.len(), c.doc.undo_label()))
            }),
        ),
        Do("track menu: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "track menu: undo removes the copy",
            Box::new(move |c, a| {
                // On failure, say where the ⌘Z could have gone (Windows failed this once, with
                // the copy still there and nothing printed about undo).
                let s = a.global::<Studio>();
                (ids(c) == *b2.borrow()).then_some(()).ok_or(format!(
                    "{:?} (want {:?}), last undo step {:?}, menu open {}, a text field focused {}, modal {}, settings open {}",
                    ids(c),
                    b2.borrow(),
                    c.doc.undo_label(),
                    s.get_menu_open(),
                    crate::app_text_focused(&a.as_weak()),
                    c.modal_open(),
                    c.settings.open,
                ))
            }),
        ),
        DoC(
            "track menu: right-click track 1",
            Box::new(|a, ctl| {
                let (x, y) = row_xy(&ctl.borrow(), 0);
                right_click(a, x, y);
            }),
        ),
        Check(
            "track menu: the colour grid under the rows has 43 swatches, the track's own marked",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let sw = s.get_menu_swatches();
                let n = slint::Model::row_count(&sw);
                let marked: Vec<usize> = (0..n).filter(|&i| slint::Model::row_data(&sw, i).is_some_and(|m| m.selected)).collect();
                let own = c.project().tracks[0].color.0;
                let want = crate::controller::TRACK_COLOR_GRID.iter().position(|&g| g == own);
                (n == 43 && marked.len() == 1 && Some(marked[0]) == want)
                    .then_some(())
                    .ok_or(format!("{n} swatches, marked {marked:?} want {want:?}"))
            }),
        ),
        Do(
            "track menu: click the teal swatch",
            Box::new(|a| {
                let s = a.global::<Studio>();
                // Teal is palette 6; its grid cell, 14 a row (ui/pianoroll.slint ContextMenu).
                let cell = crate::controller::TRACK_COLOR_GRID.iter().position(|&g| g == 6).unwrap_or(0);
                let x = s.get_menu_x() + 11.9 + (cell % 14) as f32 * 15.24 + 6.0;
                let y = s.get_menu_y() + s.get_menu_swatch_y() + (cell / 14) as f32 * 15.3 + 6.0;
                click(a, x, y);
            }),
        ),
        Check(
            "track menu: track 1 is teal (palette 6), one undo step, menu closed",
            Box::new(|c, a| {
                let col = c.project().tracks[0].color.0;
                (col == 6 && c.doc.undo_label() == Some("Track Color Change") && !a.global::<Studio>().get_menu_open())
                    .then_some(())
                    .ok_or(format!("colour {col} undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do("track menu: Cmd+Z the colour", Box::new(|a| key(a, "z", true, false))),
        DoC(
            "reorder: drag track 1's header below track 2",
            Box::new(|a, ctl| {
                let ((x, y0), (_, y1)) = {
                    let c = ctl.borrow();
                    (row_xy(&c, 0), row_xy(&c, 1))
                };
                drag(a, x, y0, x, y1 + crate::timeline::TRACK_PITCH * 0.3);
            }),
        ),
        Check(
            "reorder: track 1 moved to second place (Move Track), the drop line gone",
            Box::new(move |c, a| {
                let b = b3.borrow();
                let now = ids(c);
                (now[0] == b[1] && now[1] == b[0] && c.doc.undo_label() == Some("Move Track") && !a.global::<Studio>().get_track_drop_on())
                    .then_some(())
                    .ok_or(format!("{now:?} (was {b:?}) undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do("reorder: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "reorder: undo puts the tracks back in order",
            Box::new(move |c, _| (ids(c) == *b4.borrow()).then_some(()).ok_or(format!("{:?}", ids(c)))),
        ),
        // Three rows are in view then, on a small screen too.
        DoC("nested groups: the bottom panel out of the way", Box::new(|_, ctl| ctl.borrow_mut().toggle_bottom_collapse())),
        DoC(
            "nested groups: Cmd+G on track 1, then again on it inside its group",
            Box::new(|a, ctl| {
                for _ in 0..2 {
                    {
                        let mut c = ctl.borrow_mut();
                        let first = c.project().tracks.iter().find(|t| !t.is_group()).map(|t| t.id);
                        c.select_track(first.unwrap_or(dstudio_core::TrackId(0)));
                    }
                    key(a, "g", true, false);
                }
            }),
        ),
        Check(
            "nested groups: a group inside the group, its track indented twice beside two rails",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let depths: Vec<i32> = slint::Model::iter(&s.get_tracks()).take(3).map(|r| r.depth).collect();
                let rails: Vec<i32> = slint::Model::iter(&s.get_group_rails()).map(|r| r.level).collect();
                (depths == [0, 1, 2] && rails == [0, 1, 0])
                    .then_some(())
                    .ok_or(format!("depths {depths:?} rails {rails:?} of {:?}", ids(c)))
            }),
        ),
        DoC(
            "nested groups: drag the track's header above both groups",
            Box::new(|a, ctl| {
                let ((x, y0), (_, y1)) = {
                    let c = ctl.borrow();
                    (row_xy(&c, 2), row_xy(&c, 0))
                };
                drag(a, x, y0, x, y1 - crate::timeline::TRACK_PITCH * 0.3);
            }),
        ),
        Check(
            "nested groups: the track is first and in no group (one Move Track step)",
            Box::new(|c, _| {
                let t = &c.project().tracks[0];
                (!t.is_group() && t.output.is_none() && c.doc.undo_label() == Some("Move Track")).then_some(()).ok_or(format!(
                    "{:?} out {:?} undo {:?}",
                    ids(c),
                    t.output,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "nested groups: drag it by its name onto the lower half of the inner group's header",
            Box::new(|a, ctl| {
                let ((x, y0), (_, y1)) = {
                    let c = ctl.borrow();
                    (name_xy(&c, 0), row_xy(&c, 2))
                };
                drag(a, x, y0, x, y1 + crate::timeline::TRACK_PITCH * 0.3);
            }),
        ),
        Check(
            "nested groups: it is back in the inner group",
            Box::new(|c, _| {
                let p = c.project();
                (p.tracks[2].output == Some(p.tracks[1].id) && p.tracks[1].output == Some(p.tracks[0].id))
                    .then_some(())
                    .ok_or(format!("{:?}", ids(c)))
            }),
        ),
        DoC(
            "nested groups: undo all four",
            Box::new(|a, _| {
                for _ in 0..4 {
                    key(a, "z", true, false);
                }
            }),
        ),
        Check(
            "nested groups: the tracks are as before",
            Box::new(move |c, _| (ids(c) == *b6.borrow()).then_some(()).ok_or(format!("{:?}", ids(c)))),
        ),
        DoC("nested groups: the bottom panel back", Box::new(|_, ctl| ctl.borrow_mut().toggle_bottom_collapse())),
        DoC(
            "several tracks: click track 1's header, Shift-click track 2's",
            Box::new(|a, ctl| {
                let ((x, y0), (_, y1)) = {
                    let c = ctl.borrow();
                    (row_xy(&c, 0), row_xy(&c, 1))
                };
                click(a, x, y0);
                with_shift(a, || click(a, x, y1));
            }),
        ),
        Check(
            "several tracks: both headers are lit, the bottom panel still shows track 1",
            Box::new(|c, a| {
                let lit: Vec<bool> = slint::Model::iter(&a.global::<Studio>().get_tracks()).take(2).map(|r| r.selected).collect();
                let first = c.project().tracks[0].id;
                (lit == [true, true] && c.selected_track == Some(first)).then_some(()).ok_or(format!("{lit:?} {:?}", c.selected_track))
            }),
        ),
        Do("several tracks: Cmd+G", Box::new(|a| key(a, "g", true, false))),
        Check(
            "several tracks: one group holds both",
            Box::new(|c, _| {
                let p = c.project();
                let g = p.tracks[0].id;
                (p.tracks[0].is_group() && p.group_members(g).count() == 2).then_some(()).ok_or(format!("{:?}", ids(c)))
            }),
        ),
        Do("several tracks: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
    ]
}

pub(super) fn track_rename_steps() -> Vec<Step> {
    use Step::*;
    let name0 = |c: &Controller| c.project().tracks.first().map(|t| t.name.clone()).unwrap_or_default();
    let name_xy = || (bottom_x() + 60.0, bottom_y() + 14.25);
    let original: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let (o0, o1, o2, o3) = (original.clone(), original.clone(), original.clone(), original.clone());
    let e0 = Rc::new(std::cell::Cell::new(0));
    let e1 = e0.clone();
    let rev0 = Rc::new(std::cell::Cell::new(0u64));
    let rev1 = rev0.clone();
    vec![
        DoC(
            "rename: select track 1, Devices tab, mixer closed",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                *o0.borrow_mut() = c.project().tracks[0].name.clone();
                if c.mixer_open {
                    c.toggle_mixer();
                }
                c.set_bottom_tab(crate::controller::BottomTab::Devices);
                let id = c.project().tracks[0].id;
                c.select_track(id);
            }),
        ),
        Do(
            "rename: double-click the name in the inspector",
            Box::new(move |a| {
                let (x, y) = name_xy();
                double_click(a, x, y);
            }),
        ),
        Do(
            "rename: type a new name and press Enter",
            Box::new(|a| {
                type_text(a, "Lead vox");
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "rename: track 1 is Lead vox, one undo step, shown in the inspector",
            Box::new(move |c, a| {
                let n = name0(c);
                (n == "Lead vox" && c.doc.undo_label() == Some("Rename Track") && a.global::<Studio>().get_sel_name() == "Lead vox")
                    .then_some(())
                    .ok_or(format!("name {n:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do(
            "rename: double-click, clear the name, Enter",
            Box::new(move |a| {
                let (x, y) = name_xy();
                double_click(a, x, y);
            }),
        ),
        Do(
            "rename: an empty name",
            Box::new(|a| {
                key(a, Key::Backspace, false, false);
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "rename: an empty name keeps Lead vox",
            Box::new(move |c, _| (name0(c) == "Lead vox").then_some(()).ok_or(format!("name {:?}", name0(c)))),
        ),
        Do(
            "rename: double-click, type, Escape",
            Box::new(move |a| {
                let (x, y) = name_xy();
                double_click(a, x, y);
            }),
        ),
        Do(
            "rename: Escape cancels",
            Box::new(|a| {
                type_text(a, "Nope");
                key(a, Key::Escape, false, false);
            }),
        ),
        Check("rename: still Lead vox", Box::new(move |c, _| (name0(c) == "Lead vox").then_some(()).ok_or(format!("name {:?}", name0(c))))),
        Do(
            "rename: rename through the callback with spaces around",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_track_rename(s.get_sel_id(), "  Bass  ".into(), s.get_doc_epoch());
            }),
        ),
        Check("rename: trimmed to Bass", Box::new(move |c, _| (name0(c) == "Bass").then_some(()).ok_or(format!("name {:?}", name0(c))))),
        Do(
            "rename: double-click, type Drums, then press in the lanes",
            Box::new(move |a| {
                let (x, y) = name_xy();
                double_click(a, x, y);
                type_text(a, "Drums");
                let p = lanes_point();
                click(a, p.x, p.y);
            }),
        ),
        Do("rename: let the focus move", Box::new(|_| {})),
        Check(
            "rename: the press in the lanes committed Drums",
            Box::new(move |c, _| (name0(c) == "Drums").then_some(()).ok_or(format!("name {:?}", name0(c)))),
        ),
        DoC(
            "rename: select track 1 again",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.set_bottom_tab(crate::controller::BottomTab::Devices);
                let id = c.project().tracks[0].id;
                c.select_track(id);
            }),
        ),
        Do(
            "rename: double-click, type Keys, then select track 2",
            Box::new(move |a| {
                let (x, y) = name_xy();
                double_click(a, x, y);
                type_text(a, "Keys");
            }),
        ),
        DoC(
            "rename: select track 2 while the field is open",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let id = c.project().tracks[1].id;
                c.select_track(id);
            }),
        ),
        Do("rename: let the field see the new selection", Box::new(|_| {})),
        Check(
            "rename: Keys went to track 1, track 2 kept its name",
            Box::new(move |c, _| {
                let t = &c.project().tracks;
                (t[0].name == "Keys" && t[1].name != "Keys").then_some(()).ok_or(format!("names {:?} / {:?}", t[0].name, t[1].name))
            }),
        ),
        DoC(
            "rename: select track 1, Devices tab",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.set_bottom_tab(crate::controller::BottomTab::Devices);
                let id = c.project().tracks[0].id;
                c.select_track(id);
            }),
        ),
        Do(
            "rename: double-click, type Pads, then click the Clip tab",
            Box::new(move |a| {
                let (x, y) = name_xy();
                double_click(a, x, y);
                type_text(a, "Pads");
                click(a, bottom_x() + 261.0 + 8.0, bottom_y() + 14.0);
            }),
        ),
        Check(
            "rename: switching tabs committed Pads",
            Box::new(move |c, _| {
                (name0(c) == "Pads" && c.bottom_tab == crate::controller::BottomTab::Clip && c.rename_draft.is_none())
                    .then_some(())
                    .ok_or(format!("name {:?} tab {:?}", name0(c), c.bottom_tab))
            }),
        ),
        DoC(
            "rename: track 1 selected, no clip",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let id = c.project().tracks[0].id;
                c.select_track(id);
                c.selected_clip = None;
                c.ui_dirty = true;
            }),
        ),
        Do("rename: ⌘R (track.rename)", Box::new(|a| key(a, "r", true, false))),
        Do(
            "rename: type Strings and press Enter",
            Box::new(|a| {
                type_text(a, "Strings");
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "rename: the keyboard opened the header field and Strings was committed",
            Box::new(move |c, _| {
                (name0(c) == "Strings" && c.doc.undo_label() == Some("Rename Track")).then_some(()).ok_or(format!(
                    "name {:?} undo {:?}",
                    name0(c),
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "rename: undo six times",
            Box::new(|_, ctl| {
                for _ in 0..6 {
                    ctl.borrow_mut().undo();
                }
            }),
        ),
        Check(
            "rename: the original name is back",
            Box::new(move |c, _| (name0(c) == *o1.borrow()).then_some(()).ok_or(format!("name {:?} want {:?}", name0(c), o1.borrow()))),
        ),
        Do(
            "rename: a field opened before the project was replaced types and commits",
            Box::new(|a| {
                let s = a.global::<Studio>();
                let stale = s.get_doc_epoch() - 1;
                s.invoke_track_rename_draft(s.get_sel_id(), "Stale".into(), stale);
                s.invoke_track_rename(s.get_sel_id(), "Stale".into(), stale);
            }),
        ),
        Check(
            "rename: the stale field renamed nothing and left no draft",
            Box::new(move |c, _| {
                (name0(c) == *o2.borrow() && c.rename_draft.is_none()).then_some(()).ok_or(format!(
                    "name {:?} draft {:?}",
                    name0(c),
                    c.rename_draft
                ))
            }),
        ),
        DoC(
            "rename: track 1 selected, Devices tab (again)",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.set_bottom_tab(crate::controller::BottomTab::Devices);
                let id = c.project().tracks[0].id;
                c.select_track(id);
                rev0.set(c.doc.revision());
            }),
        ),
        Do(
            "rename: double-click the name and type nothing",
            Box::new(move |a| {
                let (x, y) = name_xy();
                double_click(a, x, y);
            }),
        ),
        Check(
            "rename: the open field holds a draft of the current name",
            Box::new(move |c, _| {
                let want = (c.project().tracks[0].id, name0(c));
                (c.rename_draft.as_ref() == Some(&want)).then_some(()).ok_or(format!("draft {:?}", c.rename_draft))
            }),
        ),
        Do("rename: click the Clip tab with the untouched field open", Box::new(|a| click(a, bottom_x() + 261.0 + 8.0, bottom_y() + 14.0))),
        Do(
            "rename: ⌘R right after",
            Box::new(move |a| {
                e0.set(a.global::<Studio>().get_rename_open_epoch());
                key(a, "r", true, false);
            }),
        ),
        Check(
            "rename: the shortcuts had the keyboard back (⌘R reached the app), no rename step",
            Box::new(move |c, a| {
                let e = a.global::<Studio>().get_rename_open_epoch();
                let rev = c.doc.revision();
                (e == e1.get() + 1 && name0(c) == *o3.borrow() && c.rename_draft.is_some() && rev == rev1.get()).then_some(()).ok_or(
                    format!(
                        "epoch {e} (was {}) name {:?} draft {:?} revision {rev} (was {})",
                        e1.get(),
                        name0(c),
                        c.rename_draft,
                        rev1.get()
                    ),
                )
            }),
        ),
        Do("rename: Escape closes the header field", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "rename: closed without a draft",
            Box::new(|c, _| c.rename_draft.is_none().then_some(()).ok_or(format!("draft {:?}", c.rename_draft))),
        ),
    ]
}
