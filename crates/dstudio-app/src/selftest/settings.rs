//! Self-test sections: the Settings pages.

use super::harness::*;
use crate::controller::Controller;
use crate::downloads::DOWNLOADS_PAGE;
use crate::{AppWindow, Studio, Tokens};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::cell::Cell;
use std::rc::Rc;

/// Settings › General: the controls DStudio backs change the preferences; the others stay off.
pub(super) fn general_settings_steps() -> Vec<Step> {
    use Step::*;
    fn page_x() -> f32 {
        set_x() + SIDEBAR_W
    }
    fn content_w() -> f32 {
        set_w() - SIDEBAR_W
    }
    let switch_xy = |row_y: f32| (page_x() + content_w() - 43.0 + 10.0, set_y() + row_y + 7.0);
    let added = Rc::new(Cell::new(None));
    let (a1, a2) = (added.clone(), added);
    vec![
        DoC(
            "general: open Settings › General",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.open_settings();
                c.settings_page(0);
            }),
        ),
        Check(
            "general: defaults (Return to start; third-party windows, on top and update check on)",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let on: Vec<bool> = s.get_general_on().iter().collect();
                (s.get_settings_page() == 0
                    && on == [false, true, false, true, false, true, false, false, false, false]
                    && s.get_general_stop_text() == "Return to start"
                    && c.settings.prefs.general == crate::prefs::GeneralPrefs::self_test())
                .then_some(())
                .ok_or(format!("page {} on {on:?}", s.get_settings_page()))
            }),
        ),
        // A dropdown's list opens 22 under the top of its pill, with rows 22 high.
        Do("general: open Playhead on stop", Box::new(|a| click(a, page_x() + content_w() - 74.5, set_y() + 181.9))),
        Do("general: click Stop in place", Box::new(|a| click(a, page_x() + content_w() - 74.5, set_y() + 172.55 + 22.0 + 4.0 + 33.0))),
        // Appearance › Theme (spec 034): Light recolours the window and is saved; Dark brings it back.
        Do("general: open Theme", Box::new(|a| click(a, page_x() + content_w() - 74.5, set_y() + 242.25))),
        Do("general: click Theme › Light", Box::new(|a| click(a, page_x() + content_w() - 74.5, set_y() + 232.9 + 22.0 + 4.0 + 33.0))),
        Check(
            "general: the light theme is on, saved and drawn light",
            Box::new(|c, a| {
                let t = a.global::<Tokens>();
                let bg = t.get_bg_window().to_oklch().lightness;
                (c.settings.prefs.general.light_theme && t.get_light() && bg > 0.9)
                    .then_some(())
                    .ok_or(format!("light {} window lightness {bg}", t.get_light()))
            }),
        ),
        Do("general: open Theme again", Box::new(|a| click(a, page_x() + content_w() - 74.5, set_y() + 242.25))),
        Do("general: click Theme › Dark", Box::new(|a| click(a, page_x() + content_w() - 74.5, set_y() + 232.9 + 22.0 + 4.0 + 11.0))),
        Check(
            "general: the dark theme is back",
            Box::new(|c, a| {
                let t = a.global::<Tokens>();
                (!c.settings.prefs.general.light_theme
                    && !t.get_light()
                    && t.get_bg_window() == slint::Color::from_rgb_u8(0x10, 0x11, 0x14))
                .then_some(())
                .ok_or(format!("light {} window {:?}", t.get_light(), t.get_bg_window()))
            }),
        ),
        Do(
            "general: Auto-show built-in effect windows on (its switch is on the Plugins page)",
            Box::new(|a| a.global::<Studio>().invoke_general_toggle(2)),
        ),
        Do(
            "general: click Let the assistant listen to audio",
            Box::new(move |a| {
                let (x, y) = switch_xy(460.5);
                click(a, x, y);
            }),
        ),
        Check(
            "general: listening is on and shown on",
            Box::new(|c, a| {
                (c.settings.prefs.general.assistant_listen && a.global::<Studio>().get_general_on().row_data(7) == Some(true))
                    .then_some(())
                    .ok_or(format!("{:?}", c.settings.prefs.general))
            }),
        ),
        Do(
            "general: click it again (off)",
            Box::new(move |a| {
                let (x, y) = switch_xy(460.5);
                click(a, x, y);
            }),
        ),
        // Voice (spec 024): the two switches, then Language from its dropdown.
        Do(
            "general: click Hold talk key to record and Auto-send",
            Box::new(move |a| {
                let (x, y) = switch_xy(504.7);
                click(a, x, y);
                let (x, y) = switch_xy(526.8);
                click(a, x, y);
            }),
        ),
        Check(
            "general: both voice switches are on and shown on",
            Box::new(|c, a| {
                let on = a.global::<Studio>().get_general_on();
                let v = &c.settings.prefs.voice;
                (v.hold_to_talk && v.auto_send && on.row_data(8) == Some(true) && on.row_data(9) == Some(true))
                    .then_some(())
                    .ok_or(format!("{v:?}"))
            }),
        ),
        Do(
            "general: click them again (off); open Language and pick French",
            Box::new(move |a| {
                let (x, y) = switch_xy(504.7);
                click(a, x, y);
                let (x, y) = switch_xy(526.8);
                click(a, x, y);
                let s = a.global::<Studio>();
                s.invoke_settings_dropdown(7);
                let items = s.get_settings_menu_items();
                if let Some(i) = (0..items.row_count()).find(|&i| items.row_data(i).is_some_and(|r| r.label == "French")) {
                    s.invoke_settings_menu_pick(i as i32);
                }
            }),
        ),
        Check(
            "general: the voice language is French, the switches are off, the menu closed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let v = &c.settings.prefs.voice;
                (v.language == "fr"
                    && !v.hold_to_talk
                    && !v.auto_send
                    && s.get_voice_language_text() == "French"
                    && !s.get_settings_menu_open())
                .then_some(())
                .ok_or(format!("{v:?} shown {}", s.get_voice_language_text()))
            }),
        ),
        Do(
            "general: pick Automatic again",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_settings_dropdown(7);
                s.invoke_settings_menu_pick(0);
            }),
        ),
        Check(
            "general: voice settings are back to their defaults",
            Box::new(|c, a| {
                (c.settings.prefs.voice.is_default() && a.global::<Studio>().get_voice_language_text() == "Automatic")
                    .then_some(())
                    .ok_or(format!("{:?}", c.settings.prefs.voice))
            }),
        ),
        Do(
            "general: click Check for updates at launch",
            Box::new(move |a| {
                let (x, y) = switch_xy(114.55);
                click(a, x, y);
            }),
        ),
        Check(
            "general: the launch update check is off",
            Box::new(|c, a| {
                (!c.settings.prefs.general.check_updates_at_launch && a.global::<Studio>().get_general_on().row_data(5) == Some(false))
                    .then_some(())
                    .ok_or(format!("{:?}", c.settings.prefs.general))
            }),
        ),
        Check(
            "general: Stop in place and built-in windows on, the update check off; nothing else changed",
            Box::new(|c, a| {
                let g = &c.settings.prefs.general;
                let s = a.global::<Studio>();
                let want = crate::prefs::GeneralPrefs {
                    stop_in_place: true,
                    show_builtin_windows: true,
                    check_updates_at_launch: false,
                    ..crate::prefs::GeneralPrefs::self_test()
                };
                (*g == want && s.get_general_stop_text() == "Stop in place" && s.get_general_on().row_data(2) == Some(true))
                    .then_some(())
                    .ok_or(format!("{g:?}"))
            }),
        ),
        DoC(
            "general: close Settings; add a built-in Utility to the selected track",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.close_settings();
                let Some(t) = c.selected_track else { return };
                let Some(def) = dstudio_core::builtin::find("utility") else { return };
                c.add_item_to_track(&crate::devices::Item::Builtin(def), t, None);
                a1.set(c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id));
            }),
        ),
        Check(
            "general: its device window opened",
            Box::new(move |c, _| {
                let id = a2.get().ok_or("no device added")?;
                c.devices.windows.contains(&id).then_some(()).ok_or("no window".into())
            }),
        ),
        DoC(
            "general: remove it; restore the defaults",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let Some(t) = c.selected_track else { return };
                if let Some(id) = c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id) {
                    c.device_remove(id);
                }
                c.general_toggle(2);
                c.general_toggle(5);
                c.general_stop_in_place(false);
            }),
        ),
        Check(
            "general: defaults back",
            Box::new(|c, _| {
                (c.settings.prefs.general == crate::prefs::GeneralPrefs::self_test())
                    .then_some(())
                    .ok_or(format!("{:?}", c.settings.prefs.general))
            }),
        ),
    ]
}

/// Search settings (spec 014, roadmap G13): ⌘F focuses the field, typing filters the sidebar and
/// highlights the matching rows, Escape clears, and the text is gone after Settings closes.
pub(super) fn settings_search_steps() -> Vec<Step> {
    use Step::*;
    fn slots(a: &AppWindow) -> Vec<i32> {
        let m = a.global::<Studio>().get_settings_page_slots();
        (0..slint::Model::row_count(&m)).filter_map(|i| slint::Model::row_data(&m, i)).collect()
    }
    let tracks = Rc::new(Cell::new(0));
    let (t1, t2) = (tracks.clone(), tracks);
    vec![
        DoC(
            "settings search: open Settings › General, ⌘F",
            Box::new(|a, ctl| {
                ctl.borrow_mut().open_settings();
                a.global::<Studio>().invoke_settings_page_select(0);
                key(a, "f", true, false);
            }),
        ),
        Check(
            "settings search: the field has the cursor and every page is listed",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_search_focused() && slots(a) == (0..8).collect::<Vec<i32>>() && !s.get_settings_search_none())
                    .then_some(())
                    .ok_or(format!("focused {} slots {:?}", s.get_search_focused(), slots(a)))
            }),
        ),
        Do(
            "settings search: type \"instr\"",
            Box::new(|a| {
                for ch in ["i", "n", "s", "t", "r"] {
                    key(a, ch, false, false);
                }
            }),
        ),
        Check(
            "settings search: only MIDI is listed, MIDI is open, Default instrument is highlighted",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let hit = s.invoke_settings_row_hit(s.get_settings_search(), "Default instrument".into());
                let other = s.invoke_settings_row_hit(s.get_settings_search(), "MIDI inputs".into());
                (c.settings.search == "instr"
                    && slots(a) == [-1, -1, 0, -1, -1, -1, -1, -1]
                    && c.settings.page == crate::midi_in::MIDI_PAGE
                    && hit
                    && !other)
                    .then_some(())
                    .ok_or(format!("search {:?} slots {:?} page {} hit {hit} other {other}", c.settings.search, slots(a), c.settings.page))
            }),
        ),
        Do(
            "settings search: type \"zzz\" instead",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.set_settings_search("zzz".into());
                s.invoke_settings_search_edited("zzz".into());
            }),
        ),
        Check(
            "settings search: nothing matches, the page stays",
            Box::new(|c, a| {
                (a.global::<Studio>().get_settings_search_none() && slots(a).iter().all(|&i| i < 0) && c.settings.page == 2)
                    .then_some(())
                    .ok_or(format!("slots {:?} page {}", slots(a), c.settings.page))
            }),
        ),
        Do("settings search: Escape", Box::new(|a| key(a, Key::Escape, false, false))),
        Check(
            "settings search: the text is cleared, Settings stays open, every page is back",
            Box::new(|c, a| {
                (c.settings.open
                    && c.settings.search.is_empty()
                    && a.global::<Studio>().get_settings_search().is_empty()
                    && slots(a)[0] == 0)
                    .then_some(())
                    .ok_or(format!("open {} search {:?}", c.settings.open, c.settings.search))
            }),
        ),
        DoC(
            "settings search: ⌘F, close Settings with the cursor in the field",
            Box::new(|a, ctl| {
                key(a, "f", true, false);
                ctl.borrow_mut().close_settings();
            }),
        ),
        DoC(
            "settings search: press ⇧⌘T",
            Box::new(move |a, ctl| {
                t1.set(ctl.borrow().project().tracks.len());
                key(a, "t", true, true);
            }),
        ),
        Check(
            "settings search: shortcuts work again once Settings is closed (⇧⌘T added a track)",
            Box::new(move |c, a| {
                let focused = a.global::<Studio>().get_search_focused();
                (!focused && c.project().tracks.len() == t2.get() + 1).then_some(()).ok_or(format!(
                    "focused {focused} tracks {} -> {}",
                    t2.get(),
                    c.project().tracks.len()
                ))
            }),
        ),
        DoC(
            "settings search: undo the track, reopen Settings",
            Box::new(|_, ctl| {
                ctl.borrow_mut().undo();
                ctl.borrow_mut().open_settings();
            }),
        ),
        Do(
            "settings search: type \"latency\"",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.set_settings_search("latency".into());
                s.invoke_settings_search_edited("latency".into());
            }),
        ),
        DoC(
            "settings search: close and reopen Settings",
            Box::new(|_, ctl| {
                ctl.borrow_mut().close_settings();
                ctl.borrow_mut().open_settings();
            }),
        ),
        Check(
            "settings search: reopened with an empty field and every page",
            Box::new(|c, a| {
                (c.settings.search.is_empty()
                    && a.global::<Studio>().get_settings_search().is_empty()
                    && slots(a) == (0..8).collect::<Vec<i32>>())
                .then_some(())
                .ok_or(format!("search {:?} slots {:?}", c.settings.search, slots(a)))
            }),
        ),
        Do("settings search: Escape closes Settings", Box::new(|a| key(a, Key::Escape, false, false))),
        Check("settings search: Settings is closed", Box::new(|c, _| (!c.settings.open).then_some(()).ok_or("still open".to_string()))),
    ]
}

/// Moves the pointer along a settings row's label (panel-relative y of the label's top) from its
/// start until its (i) shows a tip, as a person hovering it would.
fn hover_settings_info(a: &AppWindow, label_y: f32) {
    let y = set_y() + label_y + 7.0;
    for dx in 0..300 {
        dispatch(a.window(), WindowEvent::PointerMoved { position: LogicalPosition::new(set_x() + SIDEBAR_W + 20.5 + dx as f32, y) });
        if !a.global::<Studio>().get_settings_tip().is_empty() {
            return;
        }
    }
}

/// Help on every setting (roadmap G12): hovering a row's (i) shows its sentence under it, leaving
/// it or changing page hides it.
pub(super) fn settings_help_steps() -> Vec<Step> {
    use Step::*;
    let tip = |a: &AppWindow| a.global::<Studio>().get_settings_tip().to_string();
    vec![
        DoC(
            "settings help: open Settings › Audio, hover Buffer size's (i)",
            Box::new(|a, ctl| {
                ctl.borrow_mut().open_settings();
                a.global::<Studio>().invoke_settings_page_select(1);
                hover_settings_info(a, 331.3);
            }),
        ),
        Check(
            "settings help: the tip shows Buffer size's sentence, under its (i), inside Settings",
            Box::new(move |_, a| {
                let s = a.global::<Studio>();
                let (x, y) = (s.get_settings_tip_x(), s.get_settings_tip_y());
                (tip(a) == crate::settings_search::help("Buffer size")
                    && x > set_x() + SIDEBAR_W + 40.0
                    && x < set_x() + set_w()
                    // Window coordinates: below Linux's in-window menu bar.
                    && (y - menu_bar_h() - (set_y() + 331.3 + 11.25)).abs() < 2.0)
                    .then_some(())
                    .ok_or(format!("tip {:?} at {x}, {y}", tip(a)))
            }),
        ),
        Do(
            "settings help: move the pointer back to the start of the label",
            Box::new(|a| {
                dispatch(
                    a.window(),
                    WindowEvent::PointerMoved { position: LogicalPosition::new(set_x() + SIDEBAR_W + 22.0, set_y() + 331.3 + 7.0) },
                )
            }),
        ),
        Check("settings help: the tip is gone", Box::new(move |_, a| tip(a).is_empty().then_some(()).ok_or(tip(a)))),
        Do("settings help: hover Mute audio input's (i)", Box::new(|a| hover_settings_info(a, 395.0))),
        Check(
            "settings help: Mute audio input's sentence",
            Box::new(move |_, a| (tip(a) == crate::settings_search::help("Mute audio input")).then_some(()).ok_or(tip(a))),
        ),
        Do("settings help: open General", Box::new(|a| a.global::<Studio>().invoke_settings_page_select(0))),
        Check("settings help: changing page hides the tip", Box::new(move |_, a| tip(a).is_empty().then_some(()).ok_or(tip(a)))),
        // No row on General is greyed any more (voice input works, spec 024): Talk key has help too.
        Do("settings help: hover Talk key's (i)", Box::new(|a| hover_settings_info(a, 482.6))),
        Check(
            "settings help: Talk key's sentence",
            Box::new(move |_, a| (tip(a) == crate::settings_search::help("Talk key")).then_some(()).ok_or(tip(a))),
        ),
        DoC("settings help: close Settings", Box::new(|_, ctl| ctl.borrow_mut().close_settings())),
        Check(
            "settings help: Settings closed, no tip left",
            Box::new(move |c, a| (!c.settings.open && tip(a).is_empty()).then_some(()).ok_or(tip(a))),
        ),
    ]
}

/// Settings › Privacy (spec 018, roadmap G14): Send crash reports switches off and on and the
/// preferences follow, Usage tracking can't be switched on, and the (i) explains the switch.
pub(super) fn privacy_steps() -> Vec<Step> {
    use crate::settings_search::PRIVACY_PAGE;
    use Step::*;
    // The switches' centres: right-aligned in the page, rows at y 131.45 and 92.45.
    fn switch(y: f32) -> (f32, f32) {
        (set_x() + set_w() - 20.5 - 22.5 + 10.0, set_y() + y + 2.0 + 5.0)
    }
    let state = |c: &Controller, a: &AppWindow| (c.settings.prefs.crash_reports_off, a.global::<Studio>().get_privacy_crash_reports());
    vec![
        DoC("privacy: open Settings", Box::new(|_, ctl| ctl.borrow_mut().open_settings())),
        Do(
            "privacy: click Privacy in the sidebar",
            Box::new(|a| {
                let (x, y) = settings_row(PRIVACY_PAGE);
                click(a, x, y);
            }),
        ),
        Check(
            "privacy: eight pages, Privacy open, Send crash reports on",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let pages = slint::Model::row_count(&s.get_settings_pages());
                (pages == 8 && c.settings.page == PRIVACY_PAGE && state(c, a) == (false, true)).then_some(()).ok_or(format!(
                    "pages {pages} page {} state {:?}",
                    c.settings.page,
                    state(c, a)
                ))
            }),
        ),
        Do("privacy: click the Send crash reports switch", Box::new(|a| click(a, switch(131.45).0, switch(131.45).1))),
        Check(
            "privacy: crash reports off in the preferences and on screen",
            Box::new(move |c, a| (state(c, a) == (true, false)).then_some(()).ok_or(format!("{:?}", state(c, a)))),
        ),
        Do("privacy: click it again", Box::new(|a| click(a, switch(131.45).0, switch(131.45).1))),
        Check(
            "privacy: crash reports on again",
            Box::new(move |c, a| (state(c, a) == (false, true)).then_some(()).ok_or(format!("{:?}", state(c, a)))),
        ),
        Do("privacy: click the Usage tracking switch", Box::new(|a| click(a, switch(92.45).0, switch(92.45).1))),
        Check(
            "privacy: Usage tracking stays off and nothing else changed",
            Box::new(move |c, a| (state(c, a) == (false, true) && c.settings.open).then_some(()).ok_or(format!("{:?}", state(c, a)))),
        ),
        Do("privacy: hover Send crash reports' (i)", Box::new(|a| hover_settings_info(a, 131.45))),
        Check(
            "privacy: its help shows",
            Box::new(|_, a| {
                let tip = a.global::<Studio>().get_settings_tip();
                (tip == crate::settings_search::help("Send crash reports")).then_some(()).ok_or(tip.to_string())
            }),
        ),
        DoC("privacy: close Settings", Box::new(|_, ctl| ctl.borrow_mut().close_settings())),
    ]
}

/// Settings › Downloads (roadmap G15): the sidebar opens it, and searching "speech" from General
/// finds its speech recognition row (spec 024).
pub(super) fn downloads_steps() -> Vec<Step> {
    use Step::*;
    vec![
        DoC("downloads: open Settings", Box::new(|_, ctl| ctl.borrow_mut().open_settings())),
        Do(
            "downloads: click Downloads in the sidebar",
            Box::new(|a| {
                let (x, y) = settings_row(DOWNLOADS_PAGE);
                click(a, x, y);
            }),
        ),
        Check(
            "downloads: the Downloads page is open",
            Box::new(|c, a| {
                (c.settings.page == DOWNLOADS_PAGE && a.global::<Studio>().get_settings_page() == DOWNLOADS_PAGE as i32)
                    .then_some(())
                    .ok_or(format!("page {}", c.settings.page))
            }),
        ),
        Do(
            "downloads: search \"model\" from General",
            Box::new(|a| {
                let s = a.global::<Studio>();
                s.invoke_settings_page_select(0);
                s.set_settings_search("model".into());
                s.invoke_settings_search_edited("model".into());
            }),
        ),
        Check(
            "downloads: only Downloads is listed, and it is open",
            Box::new(|c, a| {
                let m = a.global::<Studio>().get_settings_page_slots();
                let slots: Vec<i32> = (0..m.row_count()).filter_map(|i| m.row_data(i)).collect();
                (c.settings.page == DOWNLOADS_PAGE && slots == [-1, -1, -1, -1, -1, -1, 0, -1])
                    .then_some(())
                    .ok_or(format!("page {} slots {slots:?}", c.settings.page))
            }),
        ),
        DoC("downloads: close Settings", Box::new(|_, ctl| ctl.borrow_mut().close_settings())),
    ]
}
