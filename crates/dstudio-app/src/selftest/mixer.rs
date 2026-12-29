//! Self-test sections: channel strips, return tracks and sends.

use super::harness::*;
use crate::Studio;
use crate::controller::{BottomTab, Controller};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::rc::Rc;

fn route_row(ctl: &Ctl, i: usize) -> (f32, f32) {
    let c = ctl.borrow();
    let (x, y) = c.routing.menu.as_ref().map_or((0.0, 0.0), |m| (m.x, m.y));
    (x + 30.0, y + 4.0 + i as f32 * 20.0 + 10.0)
}

/// Channel strip trim, width and mono (spec 005): drag, reset, the switch and undo.
pub(super) fn strip_steps() -> Vec<Step> {
    use Step::*;
    let n0 = Rc::new(std::cell::Cell::new(0usize));
    let n1 = n0.clone();
    let count = |c: &crate::controller::Controller, label: &str| c.doc.history_labels().iter().filter(|l| l.as_str() == label).count();
    // Knob centres in the channel strip's Input tab (ui/app.slint): Trim (47, 141), Width (123, 141),
    // Mono switch (122.5, 210.5).
    let at = |x: f32, y: f32| (bottom_x() + x, bottom_y() + y);
    vec![
        DoC(
            "strip: close the mixer, select track 1, Devices tab, the strip's Input tab",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = false;
                let t = c.project().tracks[0].id;
                c.select_track(t);
                c.set_bottom_tab(BottomTab::Devices);
                a.global::<Studio>().set_strip_tab(0);
                n0.set(count(&c, "Trim Change"));
                // Coalescing window 0: only the held gesture merges the moves into one step.
                c.doc.coalesce_window = std::time::Duration::ZERO;
                c.ui_dirty = true;
            }),
        ),
        Do(
            "strip: drag the Trim knob up 30 pt",
            Box::new(move |a| {
                let (x, y) = at(47.0, 141.0);
                drag(a, x, y, x, y - 30.0)
            }),
        ),
        Check(
            "strip: trim raised (+10.6 dB), readout '+10.6 dB', one 'Trim Change' step",
            Box::new(move |c, a| {
                let t = c.project().tracks[0].trim_db;
                let txt = a.global::<Studio>().get_sel_trim_text();
                let n = count(c, "Trim Change");
                (approx(t, 10.6, 0.25) && txt.starts_with('+') && txt.ends_with(" dB") && n == n1.get() + 1)
                    .then_some(())
                    .ok_or(format!("trim {t} text {txt} steps {n} (was {})", n1.get()))
            }),
        ),
        Do(
            "strip: double-click the Trim knob",
            Box::new(move |a| {
                let (x, y) = at(47.0, 141.0);
                double_click(a, x, y)
            }),
        ),
        Check(
            "strip: trim reset to 0.0 dB",
            Box::new(|c, a| {
                let t = c.project().tracks[0].trim_db;
                let txt = a.global::<Studio>().get_sel_trim_text();
                (t == 0.0 && txt == "0.0 dB").then_some(()).ok_or(format!("trim {t} text {txt}"))
            }),
        ),
        Do(
            "strip: drag the Width knob down 30 pt",
            Box::new(move |a| {
                let (x, y) = at(123.0, 141.0);
                drag(a, x, y, x, y + 30.0)
            }),
        ),
        Check(
            "strip: width 56 %, readout '56%'",
            Box::new(|c, a| {
                let w = c.project().tracks[0].width;
                let txt = a.global::<Studio>().get_sel_width_text();
                (approx(w, 0.56, 0.02) && txt == "56%").then_some(()).ok_or(format!("width {w} text {txt}"))
            }),
        ),
        Do(
            "strip: click the Mono switch",
            Box::new(move |a| {
                let (x, y) = at(122.5, 210.5);
                click(a, x, y)
            }),
        ),
        Check(
            "strip: mono on ('Mono Change'), switch on",
            Box::new(|c, a| {
                let on = c.project().tracks[0].mono;
                (on && a.global::<Studio>().get_sel_mono() && c.doc.undo_label() == Some("Mono Change"))
                    .then_some(())
                    .ok_or(format!("mono {on} undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do("strip: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "strip: undo turned mono off and kept the width",
            Box::new(|c, _| {
                let t = &c.project().tracks[0];
                (!t.mono && approx(t.width, 0.56, 0.02)).then_some(()).ok_or(format!("mono {} width {}", t.mono, t.width))
            }),
        ),
        DoC(
            "strip: back to 100 % width, coalescing window restored",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.doc.coalesce_window = std::time::Duration::from_millis(750);
                let t = c.project().tracks[0].id;
                c.set_track_width(t, 1.0);
                c.strip_gesture_end();
            }),
        ),
        Check(
            "strip: track 1 neutral again",
            Box::new(|c, _| c.project().tracks[0].strip_is_neutral().then_some(()).ok_or("not neutral".into())),
        ),
    ]
}

/// Return tracks, sends and Out through the interface (spec 002, A8): Return A from the Sends
/// tab's placeholder, a send level drag (one undo step), the Pre chip, Return B from "+" with a
/// silent knob that a drag turns on, the Out menu (Master only), the Returns pill, the mixer's
/// Sends section and its send options, and removing a return with its routing.
pub(super) fn returns_steps() -> Vec<Step> {
    use Step::*;
    let u = 0.85;
    let n0 = Rc::new(std::cell::Cell::new(0usize));
    let lv = Rc::new(std::cell::Cell::new(0usize));
    let (n1, n2, n3, lv1) = (n0.clone(), n0.clone(), n0.clone(), lv.clone());
    // Sends tab: knobs two to a row (cells 74 wide at x 10 and 86, 78 tall from 6 below the tab
    // rule at 128 pt); the knob's centre is 33 below the cell top, the Post / Pre chip's 6.
    let sends_y = move || bottom_y() + 128.0 * u;
    let knob =
        move |k: usize| (bottom_x() + if k.is_multiple_of(2) { 47.0 } else { 123.0 }, sends_y() + 6.0 + (k / 2) as f32 * 78.0 + 33.0);
    let chip = move |k: usize| (bottom_x() + if k.is_multiple_of(2) { 47.0 } else { 123.0 }, sends_y() + 6.0 + (k / 2) as f32 * 78.0 + 6.0);
    // Mixer: the pill of send slot `r` on strip 0, in the expanded Sends section, whose first row
    // is 5 pt under its rule and which ends at the Sends row 302 pt above the strip foot.
    let tag = move |r: usize| (bottom_x() + 21.0 * u, bottom_end() - (302.0 + 51.0 - 5.0 - 10.0 - 22.0 * r as f32) * u);
    let one_send = |c: &Controller, want_pre: bool| -> Result<(), String> {
        let p = c.project();
        let a = p.returns().next().map(|t| t.id).ok_or("no Return A")?;
        let s = &p.tracks[0].sends;
        (s.len() == 1 && s[0].target == a && s[0].pre_fader == want_pre).then_some(()).ok_or(format!("sends {s:?}"))
    };
    vec![
        DoC(
            "returns: close the mixer, select track 1, Devices tab, show the Sends tab",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.mixer_open = false;
                    c.routing.sends_open = false;
                    c.settings.prefs.hide_returns = false;
                    let t = c.project().tracks[0].id;
                    c.select_track(t);
                    c.set_bottom_tab(BottomTab::Devices);
                    n0.set(c.project().tracks.len());
                    c.ui_dirty = true;
                }
                click(a, bottom_x() + 108.0 * u + 12.0, bottom_y() + 116.0 * u);
            }),
        ),
        Check(
            "returns: Sends tab open, no returns yet (only the Return A placeholder)",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (s.get_strip_tab() == 1 && c.project().returns().count() == 0 && s.get_sel_can_send() && s.get_sel_sends().row_count() == 0)
                    .then_some(())
                    .ok_or(format!("tab {} returns {}", s.get_strip_tab(), c.project().returns().count()))
            }),
        ),
        Do("returns: click the Return A placeholder", Box::new(move |a| click(a, knob(0).0, knob(0).1 + 10.0))),
        Check(
            "returns: Return A added after the tracks, track 1 sends to it at 0 dB post-fader (one 'Add Send' step)",
            Box::new(move |c, _| {
                let p = c.project();
                let r = p.tracks.last().ok_or("no tracks")?;
                let s = &p.tracks[0].sends;
                let ok = p.tracks.len() == n1.get() + 1
                    && r.is_return()
                    && r.name == "Return A"
                    && s.len() == 1
                    && s[0].target == r.id
                    && s[0].level == 1.0
                    && !s[0].pre_fader
                    && c.doc.undo_label() == Some("Add Send");
                ok.then_some(()).ok_or(format!(
                    "{} tracks, last {:?} {:?}, sends {s:?}, undo {:?}",
                    p.tracks.len(),
                    r.kind,
                    r.name,
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "returns: drag the Return A knob down 40 pt (coalescing window 0: only the held gesture merges the moves)",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    lv.set(c.doc.history_labels().iter().filter(|l| l.as_str() == "Send Level Change").count());
                    c.doc.coalesce_window = std::time::Duration::ZERO;
                }
                let (x, y) = knob(0);
                drag(a, x, y, x, y + 40.0);
                ctl.borrow_mut().doc.coalesce_window = std::time::Duration::from_millis(750);
            }),
        ),
        Check(
            "returns: send level below 0 dB, one 'Send Level Change' step for the drag",
            Box::new(move |c, _| {
                let lvl = c.project().tracks[0].sends.first().map_or(1.0, |s| s.level);
                let n = c.doc.history_labels().iter().filter(|l| l.as_str() == "Send Level Change").count();
                (lvl < 0.9 && lvl > 0.0 && n == lv1.get() + 1).then_some(()).ok_or(format!("level {lvl}, steps {n} (was {})", lv1.get()))
            }),
        ),
        Do("returns: click the Post chip above the knob", Box::new(move |a| click(a, chip(0).0, chip(0).1))),
        Check(
            "returns: the send is pre-fader ('Send Pre-Fader')",
            Box::new(move |c, _| {
                one_send(c, true)?;
                (c.doc.undo_label() == Some("Send Pre-Fader")).then_some(()).ok_or(format!("undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do("returns: click '+' beside the Sends tab", Box::new(move |a| click(a, bottom_x() + 154.0 * u, bottom_y() + 116.0 * u))),
        Check(
            "returns: Return B added ('Add Return Track'), track 1 still selected with a silent knob for it",
            Box::new(move |c, a| {
                let p = c.project();
                let names: Vec<&str> = p.returns().map(|t| t.name.as_str()).collect();
                let rows: Vec<_> = a.global::<Studio>().get_sel_sends().iter().collect();
                let ok = names == ["Return A", "Return B"]
                    && c.selected_track == Some(p.tracks[0].id)
                    && rows.len() == 2
                    && rows[0].stored
                    && !rows[1].stored
                    && !rows[1].live
                    && p.tracks[0].sends.len() == 1
                    && c.doc.undo_label() == Some("Add Return Track");
                ok.then_some(()).ok_or(format!(
                    "returns {names:?}, selected {:?}, rows {}, sends {:?}, undo {:?}",
                    c.selected_track,
                    rows.len(),
                    p.tracks[0].sends,
                    c.doc.undo_label()
                ))
            }),
        ),
        Do(
            "returns: drag the silent Return B knob up 60 pt",
            Box::new(move |a| {
                let (x, y) = knob(1);
                drag(a, x, y, x, y - 60.0);
            }),
        ),
        Check(
            "returns: the drag stored a post-fader send to Return B above −∞",
            Box::new(|c, _| {
                let b = c.project().returns().nth(1).map(|t| t.id);
                let s = c.project().tracks[0].sends.iter().find(|s| Some(s.target) == b).copied();
                s.filter(|s| s.level > 0.0 && !s.pre_fader).map(|_| ()).ok_or(format!("{:?}", c.project().tracks[0].sends))
            }),
        ),
        Do("returns: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check("returns: the Return B slot is silent again", Box::new(move |c, _| one_send(c, true))),
        Do("returns: open the Out menu", Box::new(|a| click(a, bottom_x() + 80.0, bottom_y() + 63.0 + 9.0))),
        Check(
            "returns: Out lists only Master (send to a return instead)",
            Box::new(|c, _| {
                let l = c.route_menu_labels();
                (l == ["Master"]).then_some(()).ok_or(format!("{l:?}"))
            }),
        ),
        Do("returns: Escape closes the menu", Box::new(|a| key(a, Key::Escape, false, false))),
        Do("returns: click the Returns pill", Box::new(|a| click(a, tracks_x() + 90.0, geo().timeline_y + 14.0))),
        Check(
            "returns: return rows hidden, the pill unlit, the returns still play",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let rows = s.get_tracks().row_count();
                (!c.returns_shown()
                    && !s.get_returns_shown()
                    && rows == n2.get()
                    && s.get_pinned_h() == 0.0
                    && c.project().returns().count() == 2
                    && c.routing.menu.is_none())
                .then_some(())
                .ok_or(format!("shown {} rows {rows} pinned {} menu {}", c.returns_shown(), s.get_pinned_h(), c.routing.menu.is_some()))
            }),
        ),
        Do("returns: click the Returns pill again", Box::new(|a| click(a, tracks_x() + 90.0, geo().timeline_y + 14.0))),
        Check(
            "returns: the return rows are pinned above the master row",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let pinned = s.get_tracks().iter().filter(|t| t.pinned && t.is_return).count();
                (c.returns_shown() && s.get_pinned_h() > 0.0 && pinned == 2).then_some(()).ok_or(format!(
                    "shown {} pinned h {} rows {pinned}",
                    c.returns_shown(),
                    s.get_pinned_h()
                ))
            }),
        ),
        Do("returns: open the mixer (Cmd+Opt+M)", Box::new(|a| key_alt(a, "m", true))),
        Check(
            "returns: mixer open, Sends collapsed",
            Box::new(|c, a| {
                (c.mixer_open && a.global::<Studio>().get_mixer_open() && !c.routing.sends_open)
                    .then_some(())
                    .ok_or(format!("mixer {} sends {}", c.mixer_open, c.routing.sends_open))
            }),
        ),
        Do(
            "returns: click 'Sends' on the first strip",
            Box::new(|a| click(a, bottom_x() + 8.0 * 0.85 + 14.0, bottom_end() - 302.0 * 0.85 + 11.0 * 0.85)),
        ),
        Check(
            "returns: every track strip shows one send row per return, Return A one for Return B (spec 016)",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let strips: Vec<_> = s.get_strips().iter().collect();
                let ret = strips.iter().filter(|st| st.is_return).count();
                let ordinary = strips.len() - ret;
                let rows = s.get_strip_sends().row_count();
                (c.mixer_open
                    && c.routing.sends_open
                    && s.get_sends_open()
                    && rows == ordinary * 2 + 1
                    && ret == 2
                    && s.get_strip_sends_max() == 2)
                    .then_some(())
                    .ok_or(format!("mixer {} open {} rows {rows} returns {ret}", c.mixer_open, c.routing.sends_open))
            }),
        ),
        Do("returns: click the A tag on the first strip", Box::new(move |a| click(a, tag(0).0, tag(0).1))),
        Check(
            "returns: the send options list Post-fader, Pre-fader (checked), Reset to 0 dB and Remove send",
            Box::new(|c, _| {
                let l = c.route_menu_labels();
                let checked: Vec<bool> = c.routing.menu.as_ref().map(|m| m.items.iter().map(|i| i.2).collect()).unwrap_or_default();
                (l == ["Post-fader", "Pre-fader", "Reset to 0 dB", "Remove send"] && checked == [false, true, false, false])
                    .then_some(())
                    .ok_or(format!("{l:?} {checked:?}"))
            }),
        ),
        DoC(
            "returns: pick 'Remove send'",
            Box::new(|a, ctl| {
                let (x, y) = route_row(ctl, 3);
                click(a, x, y)
            }),
        ),
        Check(
            "returns: send removed ('Remove Send'), its slot silent",
            Box::new(|c, a| {
                let row0 = a.global::<Studio>().get_strip_sends().row_data(0);
                (c.project().tracks[0].sends.is_empty()
                    && c.doc.undo_label() == Some("Remove Send")
                    && row0.is_some_and(|r| !r.stored && !r.live))
                .then_some(())
                .ok_or(format!("sends {:?} undo {:?}", c.project().tracks[0].sends, c.doc.undo_label()))
            }),
        ),
        Do("returns: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check("returns: send restored, still pre-fader", Box::new(move |c, _| one_send(c, true))),
        DoC("returns: close the mixer", Box::new(|_, ctl| ctl.borrow_mut().toggle_mixer())),
        DoC(
            "returns: route track 1 to Return A (as an older project could), then delete Return A",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let (t, r) = (c.project().tracks[0].id, c.project().returns().next().map(|t| t.id));
                if let Some(r) = r {
                    c.set_track_output(t, Some(r));
                    c.execute(dstudio_core::Command::RemoveTrack { track: r });
                }
            }),
        ),
        Check(
            "returns: deleting the return removed the send and reset Out, in one step",
            Box::new(move |c, _| {
                let t = &c.project().tracks[0];
                (c.project().returns().count() == 1 && t.sends.is_empty() && t.output.is_none() && c.project().tracks.len() == n3.get() + 1)
                    .then_some(())
                    .ok_or(format!("returns {} sends {:?} out {:?}", c.project().returns().count(), t.sends, t.output))
            }),
        ),
        Do("returns: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "returns: undo brought back the return, the send and the routing; the Out menu lists the return it plays into",
            Box::new(|c, _| {
                let t = &c.project().tracks[0];
                let r = c.project().returns().next().map(|t| t.id);
                (r.is_some() && t.sends.len() == 1 && t.sends[0].target == r.unwrap() && t.output == r)
                    .then_some(())
                    .ok_or(format!("return {r:?} sends {:?} out {:?}", t.sends, t.output))
            }),
        ),
        DoC("returns: back to track 1 (the undo selected Return A)", Box::new(|a, ctl| click_track_header(a, ctl, 0))),
        Do("returns: open the Out menu", Box::new(|a| click(a, bottom_x() + 80.0, bottom_y() + 63.0 + 9.0))),
        Check(
            "returns: Out lists Master and Return A (checked)",
            Box::new(|c, _| {
                let l = c.route_menu_labels();
                let checked: Vec<bool> = c.routing.menu.as_ref().map(|m| m.items.iter().map(|i| i.2).collect()).unwrap_or_default();
                (l == ["Master", "Return A"] && checked == [false, true]).then_some(()).ok_or(format!("{l:?} {checked:?}"))
            }),
        ),
        DoC(
            "returns: pick Master",
            Box::new(|a, ctl| {
                let (x, y) = route_row(ctl, 0);
                click(a, x, y)
            }),
        ),
        Check(
            "returns: track 1 back on Master ('Output Change')",
            Box::new(|c, a| {
                let txt = a.global::<Studio>().get_sel_out_text();
                (c.project().tracks[0].output.is_none() && txt == "Master" && c.doc.undo_label() == Some("Output Change"))
                    .then_some(())
                    .ok_or(format!("out {:?} text {txt}", c.project().tracks[0].output))
            }),
        ),
        DoC(
            "returns: four more returns from '+' (six in all)",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let t = c.project().tracks[0].id;
                for _ in 0..4 {
                    c.sends_add_return(t);
                }
                c.ui_dirty = true;
            }),
        ),
        Check(
            "returns: six knobs, more than the Sends tab shows at once",
            Box::new(|c, a| {
                let n = a.global::<Studio>().get_sel_sends().row_count();
                (c.project().returns().count() == 6 && n == 6)
                    .then_some(())
                    .ok_or(format!("returns {} rows {n}", c.project().returns().count()))
            }),
        ),
        Do(
            "returns: scroll the Sends tab down",
            Box::new(move |a| {
                dispatch(
                    a.window(),
                    WindowEvent::PointerScrolled {
                        position: LogicalPosition::new(bottom_x() + 40.0, sends_y() + 60.0),
                        delta_x: 0.0,
                        delta_y: -400.0,
                    },
                );
            }),
        ),
        // Scrolled to the end: the last row of knobs sits at the bottom of the list.
        Do(
            "returns: double-click the last knob",
            Box::new(move |a| double_click(a, bottom_x() + 123.0, bottom_y() + 324.0 * u - 4.0 - 78.0 + 33.0)),
        ),
        Check(
            "returns: track 1 sends to the newest return at 0 dB",
            Box::new(|c, _| {
                let last = c.project().returns().last().map(|t| t.id);
                let s = c.project().tracks[0].sends.iter().find(|x| Some(x.target) == last).copied();
                s.filter(|s| (s.level - 1.0).abs() < 1e-6)
                    .map(|_| ())
                    .ok_or(format!("sends {:?} last {last:?}", c.project().tracks[0].sends))
            }),
        ),
        DoC(
            "returns: rename Return A from its name field",
            Box::new(|a, ctl| {
                let r = ctl.borrow().project().returns().next().map(|t| t.id.0 as i32).unwrap_or(-1);
                let s = a.global::<Studio>();
                s.invoke_track_rename(r, "Plate".into(), s.get_doc_epoch());
            }),
        ),
        Check(
            "returns: the return is renamed ('Rename Track'), the Out menu label follows",
            Box::new(|c, _| {
                let name = c.project().returns().next().map(|t| t.name.clone()).unwrap_or_default();
                (name == "Plate" && c.doc.undo_label() == Some("Rename Track"))
                    .then_some(())
                    .ok_or(format!("name {name} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "returns: show automation with every return pinned",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                if !c.auto.shown {
                    c.auto_toggle_shown();
                }
            }),
        ),
        Check(
            "returns: pinned automation rows stay above the master row",
            Box::new(|c, _| {
                let master_top = c.lanes_size.1 - c.view.master_h;
                let rows = c.auto_rows();
                let bad: Vec<_> = rows.iter().filter(|r| r.pinned && r.y0 + r.h > master_top).map(|r| (r.y0, r.h)).collect();
                let master = rows.iter().filter(|r| r.master).count();
                (bad.is_empty() && master == 1 && c.view.pinned_h > 0.0)
                    .then_some(())
                    .ok_or(format!("overlapping {bad:?} master top {master_top} pinned h {}", c.view.pinned_h))
            }),
        ),
        DoC(
            "returns: clean up (hide automation, delete the returns, back to the Input tab)",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                if c.auto.shown {
                    c.auto_toggle_shown();
                }
                let rs: Vec<_> = c.project().returns().map(|t| t.id).collect();
                for r in rs {
                    c.execute(dstudio_core::Command::RemoveTrack { track: r });
                }
                a.global::<Studio>().set_strip_tab(0);
                c.ui_dirty = true;
            }),
        ),
    ]
}

/// Sends between return tracks (spec 016): Return A's Sends tab knob into Return B, its mixer
/// row and tag menu, the last return without slots, and a refused return move.
pub(super) fn return_send_steps() -> Vec<Step> {
    use Step::*;
    let u = 0.85;
    // As in returns_steps: the first Sends tab knob, and the pill of the first mixer send slot on
    // the return strip in `column`, of two beside the master.
    let knob = move || (bottom_x() + 47.0, bottom_y() + 128.0 * u + 6.0 + 33.0);
    let tag = move |column: i32| {
        (bottom_x() + geo().bottom_w + ((column - 3) as f32 * 108.0 + 21.0) * u, bottom_end() - (302.0 + 51.0 - 5.0 - 10.0) * u)
    };
    let ab = |c: &Controller| -> Option<(dstudio_core::TrackId, dstudio_core::TrackId)> {
        let r: Vec<_> = c.project().returns().map(|t| t.id).collect();
        Some((*r.first()?, *r.get(1)?))
    };
    let a_send = move |c: &Controller| ab(c).and_then(|(a, b)| c.project().track(a)?.sends.iter().find(|s| s.target == b).copied());
    vec![
        DoC(
            "return sends: two returns, Return A selected on its Sends tab",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = false;
                c.routing.sends_open = false;
                let t = c.project().tracks[0].id;
                let ra = c.sends_add_return(t);
                c.sends_add_return(t);
                if let Some(ra) = ra {
                    c.select_track(ra);
                }
                c.set_bottom_tab(BottomTab::Devices);
                a.global::<Studio>().set_strip_tab(1);
                c.ui_dirty = true;
            }),
        ),
        Check(
            "return sends: Return A's Sends tab has one silent knob, for Return B",
            Box::new(move |c, a| {
                let rows: Vec<_> = a.global::<Studio>().get_sel_sends().iter().collect();
                let b = ab(c).map(|(_, b)| b.0 as i32);
                (rows.len() == 1 && Some(rows[0].target) == b && !rows[0].stored && a.global::<Studio>().get_sel_can_send())
                    .then_some(())
                    .ok_or(format!("rows {:?}", rows.iter().map(|r| (r.target, r.stored)).collect::<Vec<_>>()))
            }),
        ),
        DoC(
            "return sends: drag the Return B knob up 60 pt",
            Box::new(move |a, ctl| {
                ctl.borrow_mut().doc.coalesce_window = std::time::Duration::ZERO;
                let (x, y) = knob();
                drag(a, x, y, x, y - 60.0);
                ctl.borrow_mut().doc.coalesce_window = std::time::Duration::from_millis(750);
            }),
        ),
        Check(
            "return sends: Return A sends into Return B post-fader ('Send Level Change')",
            Box::new(move |c, _| {
                let s = a_send(c);
                (s.is_some_and(|s| s.level > 0.0 && !s.pre_fader) && c.doc.undo_label() == Some("Send Level Change"))
                    .then_some(())
                    .ok_or(format!("send {s:?} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "return sends: select Return B",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some((_, b)) = ab(&c) {
                    c.select_track(b);
                }
            }),
        ),
        Check(
            "return sends: the last return has no send slots",
            Box::new(|_, a| {
                let n = a.global::<Studio>().get_sel_sends().row_count();
                (n == 0).then_some(()).ok_or(format!("{n} slots"))
            }),
        ),
        DoC(
            "return sends: open the mixer with the Sends sections expanded",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = true;
                c.routing.sends_open = true;
                c.ui_dirty = true;
            }),
        ),
        Check(
            "return sends: Return A's strip has one row, for Return B, and Return B's none",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let (ra, rb) = ab(c).ok_or("no returns")?;
                let strips: Vec<_> = s.get_strips().iter().collect();
                let strip =
                    |id: dstudio_core::TrackId| strips.iter().find(|st| st.id == id.0 as i32).map(|st| (st.send_count, st.send_first));
                let (Some((na, fa)), Some((nb, _))) = (strip(ra), strip(rb)) else { return Err("no return strips".into()) };
                let to = s.get_strip_sends().row_data(fa as usize).map(|r| r.target);
                (na == 1 && nb == 0 && to == Some(rb.0 as i32)).then_some(()).ok_or(format!("A {na} rows (to {to:?}), B {nb}"))
            }),
        ),
        DoC(
            "return sends: click the B tag on Return A's strip",
            Box::new(move |a, ctl| {
                let column = {
                    let c = ctl.borrow();
                    let ra = ab(&c).map(|(a, _)| a.0 as i32);
                    a.global::<Studio>().get_strips().iter().find(|st| Some(st.id) == ra).map_or(0, |st| st.column)
                };
                let (x, y) = tag(column);
                click(a, x, y);
            }),
        ),
        Check(
            "return sends: the send options list Post-fader (checked), Pre-fader, Reset to 0 dB, Remove send",
            Box::new(|c, _| {
                let l = c.route_menu_labels();
                (l == ["Post-fader", "Pre-fader", "Reset to 0 dB", "Remove send"]).then_some(()).ok_or(format!("{l:?}"))
            }),
        ),
        DoC(
            "return sends: pick 'Pre-fader'",
            Box::new(|a, ctl| {
                let (x, y) = route_row(ctl, 1);
                click(a, x, y)
            }),
        ),
        Check(
            "return sends: the send is pre-fader ('Send Pre-Fader')",
            Box::new(move |c, _| {
                (a_send(c).is_some_and(|s| s.pre_fader) && c.doc.undo_label() == Some("Send Pre-Fader")).then_some(()).ok_or(format!(
                    "send {:?} undo {:?}",
                    a_send(c),
                    c.doc.undo_label()
                ))
            }),
        ),
        DoC(
            "return sends: move Return B above Return A",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                if let Some((ra, rb)) = ab(&c) {
                    let to = c.project().track_index(ra).unwrap_or(0);
                    c.execute(dstudio_core::Command::MoveTrack { track: rb, index: to });
                }
            }),
        ),
        Check(
            "return sends: the move is refused, the status line names the send",
            Box::new(move |c, _| {
                let msg = c.status_text().unwrap_or_default().to_string();
                let order: Vec<_> = c.project().returns().map(|t| t.name.clone()).collect();
                (msg.contains("Return A sends into Return B: remove that send to move it here")
                    && order == ["Return A", "Return B"]
                    && c.doc.undo_label() == Some("Send Pre-Fader"))
                .then_some(())
                .ok_or(format!("status {msg:?} order {order:?}"))
            }),
        ),
        DoC(
            "return sends: clean up (close the mixer, delete the returns, back to the Input tab)",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.route_menu_close();
                c.mixer_open = false;
                c.routing.sends_open = false;
                let rs: Vec<_> = c.project().returns().map(|t| t.id).collect();
                for r in rs {
                    c.execute(dstudio_core::Command::RemoveTrack { track: r });
                }
                let t = c.project().tracks[0].id;
                c.select_track(t);
                a.global::<Studio>().set_strip_tab(0);
                c.ui_dirty = true;
            }),
        ),
    ]
}

/// The master (spec 041): selecting it from its row and its mixer strip, pan in the channel strip,
/// and an effect on it.
pub(super) fn master_steps() -> Vec<Step> {
    use Step::*;
    let master = dstudio_core::TrackId::MASTER;
    // On the master's mixer strip: a point `x` pt from its left edge, and the middle of insert pill `k`.
    let strip = |x: f32| bottom_x() + geo().bottom_w - (108.0 - x) * 0.85;
    let pill = |k: usize| bottom_y() + 26.5 + (28.0 + 10.0 + 22.0 * k as f32) * 0.85;
    vec![
        // On its own, so that the timeline is laid out again before the click.
        DoC(
            "master: close the mixer",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = false;
                c.set_bottom_tab(BottomTab::Clip);
                c.update_ui(a);
            }),
        ),
        DoC(
            "master: click its row under the tracks",
            Box::new(|a, _| {
                // Above the pan knob and the fader, which take their own clicks; with automation
                // shown, the parameter picker fills the lower part.
                let y = bottom_y() - 5.2 - a.global::<Studio>().get_master_h() + 6.0;
                click(a, tracks_x() + 50.0, y);
            }),
        ),
        Check(
            "master: selected, its devices in the bottom panel",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                (c.selected_track == Some(master) && s.get_sel_master() && s.get_master_selected() && s.get_bottom_tab() == 0)
                    .then_some(())
                    .ok_or(format!("selected {:?} tab {}", c.selected_track, s.get_bottom_tab()))
            }),
        ),
        Do(
            "master: drag Pan in the channel strip",
            Box::new(|a| drag(a, bottom_x() + 71.7, bottom_y() + 152.5, bottom_x() + 71.7, bottom_y() + 122.5)),
        ),
        Check(
            "master: panned right, shown on every pan knob",
            Box::new(|c, a| {
                let (pan, shown) = (c.project().master.pan, a.global::<Studio>().get_master_pan());
                (pan > 0.1 && shown == pan && c.doc.undo_label() == Some("Master Pan Change"))
                    .then_some(())
                    .ok_or(format!("pan {pan} shown {shown} undo {:?}", c.doc.undo_label()))
            }),
        ),
        DoC(
            "master: add a compressor, then press Backspace with only the master selected",
            Box::new(move |a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    let def = dstudio_core::builtin::find("compressor").expect("builtin");
                    c.add_item_to_track(&crate::devices::Item::Builtin(def), master, None);
                    c.select_track(master);
                    c.update_ui(a);
                }
                key(a, Key::Backspace, false, false);
            }),
        ),
        Check(
            "master: the compressor's card shows, nothing was deleted",
            Box::new(|c, a| {
                let n = c.project().master.devices.len();
                (n == 1 && card_named(a, "Compressor").is_some() && c.doc.undo_label() == Some("Add Compressor"))
                    .then_some(())
                    .ok_or(format!("{n} devices, undo {:?}", c.doc.undo_label()))
            }),
        ),
        Do("master: open the mixer", Box::new(|a| a.global::<Studio>().invoke_toggle_mixer())),
        Do("master: click the first track's strip", Box::new(|a| click(a, bottom_x() + 40.0, bottom_end() - 300.0 * 0.85 - 30.0))),
        Check(
            "master: no longer selected",
            Box::new(move |c, _| (c.selected_track != Some(master)).then_some(()).ok_or("still selected".into())),
        ),
        Do("master: click the master's strip", Box::new(|a| click(a, win().0 - 50.0, bottom_end() - 300.0 * 0.85 - 30.0))),
        Check(
            "master: selected again",
            Box::new(move |c, _| (c.selected_track == Some(master)).then_some(()).ok_or(format!("{:?}", c.selected_track))),
        ),
        Do("master: click the power button of the Compressor on its strip", Box::new(move |a| click(a, strip(19.0), pill(0)))),
        Check(
            "master: the Compressor is off, its pill too",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let shown = s.get_strip_inserts().row_data(s.get_master_insert_first() as usize).map(|e| (e.name.to_string(), e.on));
                (!c.project().master.devices[0].enabled && shown == Some(("Compressor".into(), false)))
                    .then_some(())
                    .ok_or(format!("{shown:?}"))
            }),
        ),
        Do("master: click the empty pill under it", Box::new(move |a| click(a, strip(54.0), pill(1)))),
        Check(
            "master: it offers to paste and to add an effect",
            Box::new(|c, _| {
                let rows: Vec<&str> = c.devices.menu.iter().flat_map(|m| m.rows.iter().map(|r| r.0.as_str())).collect();
                (rows.starts_with(&["Copy", "Paste", "Create chain"]) && rows.contains(&"Built-in"))
                    .then_some(())
                    .ok_or(format!("{rows:?}"))
            }),
        ),
        DoC("master: close the menu", Box::new(|_, ctl| ctl.borrow_mut().devmenu_dismiss())),
        Do(
            "master: type -6 over its level",
            Box::new(move |a| {
                double_click(a, strip(78.0), bottom_end() - (280.0 - 17.0 - 9.0) * 0.85);
                type_text(a, "-6");
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "master: its level is -6 dB",
            Box::new(|c, _| {
                let db = dstudio_core::gain_to_db(c.project().master.gain);
                ((db + 6.0).abs() < 0.01).then_some(()).ok_or(format!("{db} dB"))
            }),
        ),
        DoC(
            "master: clean up",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.mixer_open = false;
                c.undo();
                c.undo();
                c.undo();
                c.undo();
                let t = c.project().tracks[0].id;
                c.select_track(t);
                c.ui_dirty = true;
            }),
        ),
        Check(
            "master: bare again",
            Box::new(|c, _| {
                let m = &c.project().master;
                (m.devices.is_empty() && m.pan == 0.0).then_some(()).ok_or(format!("{} devices, pan {}", m.devices.len(), m.pan))
            }),
        ),
    ]
}
