//! Self-test sections: the assistant and Smart Fill.

use super::harness::*;
use crate::clip_editor::clipedit::{MENU_PAD, MENU_ROW};
use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::TrackKind;
use dstudio_core::library::GENRES;
use slint::ComponentHandle;
use slint::platform::Key;
use std::cell::Cell;
use std::rc::Rc;

/// The assistant's API key (roadmap G22): a key with a space is refused; a good one is saved
/// (in the self-test's in-memory store, never the keychain) and the assistant can use it;
/// removing it stops the assistant. The test provider is put back afterwards.
pub(super) fn api_key_steps() -> Vec<Step> {
    use Step::*;
    let saved: Rc<std::cell::RefCell<Option<std::sync::Arc<crate::assistant::provider::Provider>>>> = Rc::new(Default::default());
    let (s1, s2) = (saved.clone(), saved.clone());
    vec![
        DoC(
            "api key: try a key with a space, then a good one",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                *s1.borrow_mut() = Some(c.provider.clone());
                c.assistant_save_key("sk-ant bad");
                c.assistant_save_key("  sk-ant-test-key  ");
            }),
        ),
        Check(
            "api key: the good key is saved (trimmed) and the assistant is available with it",
            Box::new(|c, a| {
                let ok = c.key_store.load().as_deref() == Some("sk-ant-test-key")
                    && c.provider.available()
                    && !c.provider.is_fixture()
                    && a.global::<Studio>().get_chat_key_saved();
                ok.then_some(()).ok_or(format!("stored {:?} provider {:?}", c.key_store.load(), c.provider))
            }),
        ),
        DoC("api key: remove it", Box::new(|_, ctl| ctl.borrow_mut().assistant_remove_key())),
        Check(
            "api key: gone from the store and the assistant asks for a key",
            Box::new(|c, a| {
                let ok = c.key_store.load().is_none() && !c.provider.available() && !a.global::<Studio>().get_chat_available();
                ok.then_some(()).ok_or(format!("stored {:?}", c.key_store.load()))
            }),
        ),
        DoC(
            "api key: put the test provider back",
            Box::new(move |_, ctl| {
                if let Some(p) = s2.borrow_mut().take() {
                    ctl.borrow_mut().provider = p;
                }
            }),
        ),
    ]
}

/// Ask from a clip (roadmap G17): with a clip selected, ⌘K opens the assistant with the clip as
/// its context and the cursor in the composer.
pub(super) fn ask_clip_steps() -> Vec<Step> {
    use Step::*;
    use dstudio_core::ClipId;
    let id = Rc::new(std::cell::RefCell::new((0u64, String::new())));
    let (i1, i2) = (id.clone(), id.clone());
    vec![
        DoC(
            "ask: a MIDI clip named Hook on the instrument track, selected; assistant closed",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.assistant_open = false;
                let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) else {
                    return;
                };
                let k = ClipId(c.project().next_id);
                let clip = dstudio_core::MidiClip {
                    id: k,
                    name: "Hook".into(),
                    ..dstudio_core::MidiClip::empty(300 * dstudio_core::PPQ, 4 * dstudio_core::PPQ)
                };
                c.execute(dstudio_core::Command::AddMidiClip { track: t, clip });
                *i1.borrow_mut() = (k.0, "Hook".into());
                c.select_track(t);
                c.select_clip(Some(k));
                c.pr.focused = false;
                c.ui_dirty = true;
            }),
        ),
        Do("ask: Cmd+K", Box::new(|a| key(a, "k", true, false))),
        // The panel opens on this update and its composer takes the focus on the next.
        DoC(
            "ask: let the panel open",
            Box::new(|a, ctl| {
                ctl.borrow_mut().update_ui(a);
            }),
        ),
        DoC(
            "ask: let the composer take the focus",
            Box::new(|a, ctl| {
                ctl.borrow_mut().update_ui(a);
            }),
        ),
        Check(
            "ask: the assistant is open with the clip as its context and the cursor in the composer",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let (k, name) = i2.borrow().clone();
                let ok = k != 0
                    && c.assistant_open
                    && s.get_chat_context_visible()
                    && s.get_chat_context_name() == name.as_str()
                    && s.get_chat_context_scope() == "Clip"
                    && s.get_chat_focused()
                    && c.selected_clip == Some(ClipId(k));
                ok.then_some(()).ok_or(format!(
                    "clip {k} open {} context {} {:?} focused {}",
                    c.assistant_open,
                    s.get_chat_context_visible(),
                    s.get_chat_context_name(),
                    s.get_chat_focused()
                ))
            }),
        ),
        DoC(
            "ask: close the assistant",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.assistant_open = false;
                a.global::<Studio>().set_chat_focused(false);
                c.select_clip(None);
                c.ui_dirty = true;
            }),
        ),
    ]
}

/// Assistant full height (roadmap G21): the header's layout button takes the docked assistant
/// down over the bottom panel's right end, which narrows; pressing it again puts it back. Saved.
pub(super) fn assistant_full_steps() -> Vec<Step> {
    use Step::*;
    let w0 = Rc::new(Cell::new(0.0f32));
    let (w1, w2) = (w0.clone(), w0.clone());
    vec![
        DoC(
            "assistant height: open the assistant at the timeline row height",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                c.settings.prefs.assistant_full = false;
                c.assistant_open = true;
                c.update_ui(a);
            }),
        ),
        DoC(
            "assistant height: press the header's layout button",
            Box::new(move |a, ctl| {
                ctl.borrow_mut().update_ui(a);
                w1.set(geo().bottom_w);
                a.global::<Studio>().invoke_chat_toggle_full();
            }),
        ),
        Check(
            "assistant height: full height is on and saved, the bottom panel narrowed by the assistant's width",
            Box::new(move |c, _| {
                let (before, now) = (w2.get(), geo().bottom_w);
                (c.settings.prefs.assistant_full && now < before - 200.0)
                    .then_some(())
                    .ok_or(format!("full {} bottom {before} -> {now}", c.settings.prefs.assistant_full))
            }),
        ),
        Do("assistant height: press it again", Box::new(|a| a.global::<Studio>().invoke_chat_toggle_full())),
        Check(
            "assistant height: back to the timeline row, the bottom panel full width again",
            Box::new(move |c, _| {
                let now = geo().bottom_w;
                (!c.settings.prefs.assistant_full && (now - w0.get()).abs() < 0.5).then_some(()).ok_or(format!("bottom {now}"))
            }),
        ),
        DoC("assistant height: close the assistant", Box::new(|_, ctl| ctl.borrow_mut().assistant_open = false)),
    ]
}

/// Smart Fill (spec 021): the mode on, a range dragged on the instrument track, the box, a Type and
/// a Genre picked from their menus, a Create from the library as one undo step, undo, Escape.
pub(super) fn smart_fill_steps() -> Vec<Step> {
    use Step::*;
    thread_local! {
        static START: Cell<usize> = const { Cell::new(0) };
        static CLIPS: Cell<usize> = const { Cell::new(0) };
    }
    fn inst(c: &Controller) -> Option<usize> {
        c.project().tracks.iter().position(|t| t.kind == TrackKind::Instrument)
    }
    // Drag over bars 21 to 23 (empty in every earlier section) on the instrument track, in lane coordinates.
    fn drag(c: &mut Controller) {
        let Some(i) = inst(c) else { return };
        let bar = c.project().ticks_per_bar() as f64 / dstudio_core::PPQ as f64;
        let y = c.view.track_top(i) + c.view.pitch(i) / 2.0;
        let (x0, x1) = (c.view.x_of(20.0 * bar), c.view.x_of(22.0 * bar));
        c.smart_pointer(0, x0, y);
        c.smart_pointer(1, (x0 + x1) / 2.0, y);
        c.smart_pointer(2, x1, y);
    }
    // Window point at (x, y) in the open box (329 x 79 pt on the Create tab, placed as ui/app.slint does).
    fn in_box(a: &AppWindow, x: f32, y: f32) -> (f32, f32) {
        let (s, g, (w, h)) = (a.global::<Studio>(), geo(), win());
        let left = (g.lanes_x + s.get_smart_x() - 329.0 / 2.0).min(w - 329.0 - 5.0).max(5.0);
        let top = (g.lanes_y + s.get_smart_y() + 8.0).min(h - 79.0 - 5.0);
        (left + x, top + y)
    }
    // The Bass row of the Type menu, and the first row of the Genre menu (under its search field).
    fn type_row(a: &AppWindow) -> (f32, f32) {
        in_box(a, 60.0, 82.0 + MENU_PAD + 2.5 * MENU_ROW)
    }
    fn genre_row(a: &AppWindow) -> (f32, f32) {
        in_box(a, 110.0, 82.0 + 25.0 + MENU_PAD + 0.5 * MENU_ROW)
    }
    vec![
        DoC(
            "smart fill: click the pill, drag over bars 21 to 23 on the instrument track",
            Box::new(|a, ctl| {
                key(a, Key::Escape, false, false);
                let mut c = ctl.borrow_mut();
                START.set(c.doc.history_labels().len());
                if let Some(i) = inst(&c) {
                    CLIPS.set(c.project().tracks[i].midi_clips.len());
                }
                c.smart_fill_toggle();
                drag(&mut c);
                c.update_ui(a);
            }),
        ),
        Check(
            "smart fill: the pill is lit and the box is open on Create with the track's name; nothing changed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let name = inst(c).map(|i| c.project().tracks[i].name.clone()).unwrap_or_default();
                (s.get_smart_on()
                    && s.get_smart_open()
                    && s.get_smart_tab() == 0
                    && s.get_smart_track() == name.as_str()
                    && c.doc.history_labels().len() == START.get())
                .then_some(())
                .ok_or(format!(
                    "on {} open {} tab {} track {}",
                    s.get_smart_on(),
                    s.get_smart_open(),
                    s.get_smart_tab(),
                    s.get_smart_track()
                ))
            }),
        ),
        // Press and release are separate steps: the UI updates in between, as it does during a real
        // click, and the pressed row has to survive that.
        Do(
            "smart fill: open the Type menu",
            Box::new(|a| {
                let (x, y) = in_box(a, 20.0, 65.0);
                click(a, x, y);
            }),
        ),
        Do(
            "smart fill: press the Bass row",
            Box::new(|a| {
                let (x, y) = type_row(a);
                press(a, x, y);
            }),
        ),
        Do(
            "smart fill: release it after the UI has updated",
            Box::new(|a| {
                let (x, y) = type_row(a);
                release(a, x, y);
            }),
        ),
        Check(
            "smart fill: a click held across UI updates picks Bass and closes the Type menu",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_smart_type() == "Bass" && s.get_smart_menu() == 0).then_some(()).ok_or(format!(
                    "type {} menu {}",
                    s.get_smart_type(),
                    s.get_smart_menu()
                ))
            }),
        ),
        Do(
            "smart fill: open the Genre menu",
            Box::new(|a| {
                let (x, y) = in_box(a, 75.0, 65.0);
                click(a, x, y);
            }),
        ),
        Do(
            "smart fill: press its first row",
            Box::new(|a| {
                let (x, y) = genre_row(a);
                press(a, x, y);
            }),
        ),
        Do(
            "smart fill: release it after the UI has updated",
            Box::new(|a| {
                let (x, y) = genre_row(a);
                release(a, x, y);
            }),
        ),
        Check(
            "smart fill: a click held across UI updates picks the first genre and closes the Genre menu",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (s.get_smart_genre() == GENRES[1] && s.get_smart_menu() == 0).then_some(()).ok_or(format!(
                    "genre {} menu {}",
                    s.get_smart_genre(),
                    s.get_smart_menu()
                ))
            }),
        ),
        DoC(
            "smart fill: Create with an empty field",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                c.smart_create();
                c.update_ui(a);
            }),
        ),
        Check(
            "smart fill: one 'Smart Fill' undo step adds a Bass clip spanning bars 21 to 23 exactly; the box closed",
            Box::new(|c, a| {
                let i = inst(c).ok_or("no instrument track")?;
                let t = &c.project().tracks[i];
                let tpb = c.project().ticks_per_bar();
                let added = t.midi_clips.len() == CLIPS.get() + 1;
                let clip =
                    t.midi_clips.iter().find(|m| m.start == 20 * tpb).ok_or(format!("no clip at bar 21; {} clips", t.midi_clips.len()))?;
                (added
                    && clip.length == 2 * tpb
                    && !clip.notes.is_empty()
                    && clip.composer.as_ref().is_some_and(|k| k.part == dstudio_core::library::PartType::Bass)
                    && c.doc.undo_label() == Some("Smart Fill")
                    && c.doc.history_labels().len() == START.get() + 1
                    && !a.global::<Studio>().get_smart_open())
                .then_some(())
                .ok_or(format!("len {} notes {} last {:?}", clip.length, clip.notes.len(), c.doc.undo_label()))
            }),
        ),
        Do("smart fill: Cmd+Z", Box::new(|a| key(a, "z", true, false))),
        Check(
            "smart fill: undo removes the clip",
            Box::new(|c, _| {
                let n = inst(c).map_or(0, |i| c.project().tracks[i].midi_clips.len());
                (n == CLIPS.get()).then_some(()).ok_or(format!("{n} clips"))
            }),
        ),
        DoC(
            "smart fill: drag again, then Escape",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    drag(&mut c);
                    c.update_ui(a);
                }
                key(a, Key::Escape, false, false);
            }),
        ),
        Check(
            "smart fill: Escape closes the box and keeps the mode on",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (!s.get_smart_open() && c.smart.on).then_some(()).ok_or(format!("open {}", s.get_smart_open()))
            }),
        ),
        DoC("smart fill: the pill again turns the mode off", Box::new(|_, ctl| ctl.borrow_mut().smart_fill_toggle())),
    ]
}
