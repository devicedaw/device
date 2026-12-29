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

/// The assistant's chat (spec 067): stopping, waiting messages, what it does to the app, the buttons
/// that lead on from an answer, and the chat kept with the project. On a provider of its own; the
/// self-test's is put back afterwards.
pub(super) fn assistant_chat_steps() -> Vec<Step> {
    use crate::assistant::panel::{EntryKind, Offer, Tag};
    use crate::assistant::provider::Provider;
    use crate::dialogs::ExportRange;
    use Step::*;
    use dstudio_core::assistant::Mode;
    use dstudio_core::{Command, PPQ, Section, SectionId};

    thread_local! {
        static BEFORE: std::cell::RefCell<Option<std::sync::Arc<Provider>>> = const { std::cell::RefCell::new(None) };
        static SECTION: Cell<u64> = const { Cell::new(0) };
        static TRACKS: Cell<usize> = const { Cell::new(0) };
    }
    fn provider(turns: String) -> std::sync::Arc<Provider> {
        std::sync::Arc::new(Provider::fixture_from_json(&turns, "assistant chat").expect("turns"))
    }
    fn texts(c: &Controller) -> Vec<(EntryKind, &str)> {
        c.assistant.entries.iter().map(|e| (e.kind, e.text.as_str())).collect()
    }
    fn state(c: &Controller) -> String {
        format!("{:?} waiting {:?} busy {}", texts(c), c.assistant.queue, c.assistant.busy.is_some())
    }
    // The composer's round button, at the card's bottom right (ui/assistant.slint).
    fn send_button(a: &AppWindow) {
        let g = geo();
        click(a, g.chat_x + g.chat_w - 6.8 - 6.8 - 10.2, g.chat_y + g.chat_h - 6.8 - 6.8 - 10.2);
    }
    vec![
        DoC(
            "chat: a section, an empty chat and answers that add a track",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let id = c.project().next_id;
                let section = Section { id: SectionId(id), name: "Chorus".into(), color: 0x3a77d5, length: 16 * PPQ };
                c.execute(Command::InsertSection { index: Some(0), section });
                SECTION.set(id);
                TRACKS.set(c.project().tracks.len());
                let add = r#"{"actions":[{"type":"edit","command":{"op":"add_track","track":{"id":0,"kind":"audio","name":"Asked","color":2,"gain":1,"pan":0,"mute":false,"solo":false,"clips":[]}}}]}"#;
                BEFORE.replace(Some(std::mem::replace(&mut c.provider, provider(add.into()))));
                c.assistant_open = true;
                c.assistant_new_chat();
                c.assistant_set_mode(false);
            }),
        ),
        DoC(
            "chat: a new chat while a message is answered; then three more, with one taken out",
            Box::new(|a, ctl| {
                let mut c = ctl.borrow_mut();
                // Its answer belongs to the chat that is left at once.
                c.assistant_send("add a track");
                c.assistant_new_chat();
                c.assistant_send("first");
                c.assistant_send("second");
                c.assistant_send("third");
                c.update_ui(a);
                let shown = slint::Model::row_count(&a.global::<Studio>().get_chat_queue());
                assert_eq!(shown, 2, "two messages wait in the panel");
                c.assistant_unqueue(0);
            }),
        ),
        Check("chat: a moment for the answers", Box::new(|_, _| Ok(()))),
        Check(
            "chat: the first and the third message are answered in turn; the one taken out and the old chat's answer changed nothing",
            Box::new(|c, _| {
                let asked: Vec<&str> = texts(c).into_iter().filter(|(k, _)| *k == EntryKind::User).map(|(_, t)| t).collect();
                (asked == ["first", "third"] && c.assistant.busy.is_none() && c.project().tracks.len() == TRACKS.get() + 2)
                    .then_some(())
                    .ok_or(format!("{} tracks (were {}), {}", c.project().tracks.len(), TRACKS.get(), state(c)))
            }),
        ),
        DoC(
            "chat: send a message and press Stop before its answer is in",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    c.assistant_new_chat();
                    c.assistant_send("one more track");
                    c.update_ui(a);
                }
                send_button(a);
            }),
        ),
        Check("chat: a moment for the late answer", Box::new(|_, _| Ok(()))),
        Check(
            "chat: it says Stopped and the late answer changed nothing",
            Box::new(|c, _| {
                (texts(c) == [(EntryKind::User, "one more track"), (EntryKind::Note, "Stopped.")]
                    && c.assistant.busy.is_none()
                    && c.project().tracks.len() == TRACKS.get() + 2)
                    .then_some(())
                    .ok_or(format!("{} tracks, {}", c.project().tracks.len(), state(c)))
            }),
        ),
        DoC(
            "chat: \"never mind\" stops an answer too; then ask for the chorus as an MP3",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.assistant_send("and another");
                c.assistant_send("Never mind.");
                assert!(c.assistant.busy.is_none() && c.assistant.queue.is_empty(), "never mind stops the answer");
                let export = r#"{"actions":[{"type":"app","action":{"do":"export","format":"mp3","section":SECTION}}]}"#;
                c.provider = provider(export.replace("SECTION", &SECTION.get().to_string()));
                c.assistant_send("export the chorus as an MP3");
            }),
        ),
        Check("chat: a moment for the export window", Box::new(|_, _| Ok(()))),
        Check(
            "chat: the export window is open on MP3 and the section, and nothing was written",
            Box::new(|c, a| {
                let ok = c.export.open && c.export.mp3 && c.export.range == ExportRange::Section(SectionId(SECTION.get()));
                (ok && a.global::<Studio>().get_export_open() && c.assistant.last().is_some_and(|e| e.lines.len() == 1))
                    .then_some(())
                    .ok_or(format!("open {} mp3 {} range {:?} {}", c.export.open, c.export.mp3, c.export.range, state(c)))
            }),
        ),
        DoC(
            "chat: close it, ask how something is done, and choose Show me how",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.export_set_mp3(false);
                c.export.range = ExportRange::Project;
                c.dialogs_close();
                let turns = r#"[{"actions":[{"type":"explain","text":"Double-click the tempo."},{"type":"offer_to_show"}]},
                    {"actions":[{"type":"highlight","target":"transport.bpm","note":"Double-click it."}]},
                    {"actions":[{"type":"edit","command":{"op":"set_tempo","bpm":121}}]}]"#;
                c.provider = provider(turns.into());
                c.assistant_send("how do I change the tempo?");
            }),
        ),
        DoC("chat: Show me how", Box::new(|_, ctl| ctl.borrow_mut().assistant_offer())),
        Check("chat: a moment for the Point answer", Box::new(|_, _| Ok(()))),
        Check(
            "chat: the same question was asked in Point mode, and its answer offers to do it",
            Box::new(|c, _| {
                let e = &c.assistant.entries;
                let asked = e.iter().rev().find(|e| e.kind == EntryKind::User).map(|e| (e.text.as_str(), e.tag));
                (c.assistant.mode == Mode::Teach
                    && asked == Some(("how do I change the tempo?", Tag::Point))
                    && e.last().is_some_and(|e| e.offer == Offer::DoItForMe))
                .then_some(())
                .ok_or(format!("{:?} {}", c.assistant.mode, state(c)))
            }),
        ),
        DoC(
            "chat: say \"do it for me\" in Point mode",
            Box::new(|_, ctl| {
                ctl.borrow_mut().assistant_send("Do it for me");
            }),
        ),
        Check("chat: a moment for it to be done", Box::new(|_, _| Ok(()))),
        Check(
            "chat: it is done (121 BPM), the message has the Assist tag, and Point stays on",
            Box::new(|c, _| {
                let tag = c.assistant.entries.iter().rev().find(|e| e.kind == EntryKind::User).map(|e| e.tag);
                (c.project().transport.bpm == 121.0 && tag == Some(Tag::Assist) && c.assistant.mode == Mode::Teach)
                    .then_some(())
                    .ok_or(format!("{} BPM {tag:?} {}", c.project().transport.bpm, state(c)))
            }),
        ),
        DoC(
            "chat: undo what was asked for and put the provider back",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                // The tempo, two tracks and the section.
                for _ in 0..4 {
                    c.undo();
                }
                if let Some(p) = BEFORE.take() {
                    c.provider = p;
                }
                c.assistant_set_mode(false);
                c.assistant_new_chat();
                c.assistant_open = false;
            }),
        ),
        Check(
            "chat: the project is as before",
            Box::new(|c, _| {
                let p = c.project();
                (p.tracks.len() == TRACKS.get() && p.section_index(SectionId(SECTION.get())).is_none()).then_some(()).ok_or(format!(
                    "{} tracks, {} sections",
                    p.tracks.len(),
                    p.sections.len()
                ))
            }),
        ),
    ]
}

/// A Point answer walked through (spec 068): the metronome pressed where the ring is, then a control
/// behind the mixer, reached with Show me; Escape closes it. Then one of Device's own lessons.
pub(super) fn walkthrough_steps() -> Vec<Step> {
    use crate::assistant::provider::Provider;
    use Step::*;
    thread_local! {
        static BEFORE: std::cell::RefCell<Option<std::sync::Arc<Provider>>> = const { std::cell::RefCell::new(None) };
        static METRONOME: Cell<bool> = const { Cell::new(false) };
    }
    /// The bubble: its title, counter and button.
    fn bubble(a: &AppWindow) -> Option<(String, String, String)> {
        let s = a.global::<Studio>();
        let w = s.get_walk();
        s.get_walk_visible().then(|| (w.place.title.into(), w.counter.into(), w.next.into()))
    }
    fn is(a: &AppWindow, title: &str, counter: &str, next: &str) -> Result<(), String> {
        let shown = bubble(a);
        (shown == Some((title.into(), counter.into(), next.into()))).then_some(()).ok_or(format!("{shown:?}"))
    }
    // The ring's control.
    fn press_ringed(a: &AppWindow) {
        let p = a.global::<Studio>().get_walk().place;
        click(a, p.x + p.w / 2.0, p.y + p.h / 2.0);
    }
    let rest =
        || Box::new(|_: &AppWindow, _: &Rc<std::cell::RefCell<Controller>>| std::thread::sleep(std::time::Duration::from_millis(950)));
    vec![
        DoC(
            "walkthrough: with the mixer open, ask in Point mode for something with two steps",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                METRONOME.set(c.metronome_on);
                let answer = r#"{"actions":[{"type":"highlight","target":"transport.metronome","note":"Turn on the metronome."},
                    {"type":"highlight","target":"inspector.pan","note":"Move the track to one side."}]}"#;
                let turns = Provider::fixture_from_json(answer, "walkthrough").expect("turns");
                BEFORE.replace(Some(std::mem::replace(&mut c.provider, std::sync::Arc::new(turns))));
                c.assistant_open = true;
                c.assistant_new_chat();
                c.assistant_set_mode(true);
                if !c.mixer_open {
                    c.toggle_mixer();
                }
                c.assistant_send("how do I practise with a click?");
            }),
        ),
        Check("walkthrough: a moment for the answer", Box::new(|_, _| Ok(()))),
        Check("walkthrough: only the first step shows", Box::new(|_, a| is(a, "Metronome", "1 of 2", "Next"))),
        DoC("walkthrough: press the ringed metronome", Box::new(|a, _| press_ringed(a))),
        Check(
            "walkthrough: the metronome is on",
            Box::new(|c, _| (c.metronome_on != METRONOME.get()).then_some(()).ok_or("unchanged".into())),
        ),
        DoC("walkthrough: a second later", rest()),
        Check(
            "walkthrough: the second step starts with the mixer it is behind",
            Box::new(|_, a| is(a, "Close the mixer", "2 of 2", "Done")),
        ),
        DoC("walkthrough: Show me", Box::new(|_, ctl| ctl.borrow_mut().walk_action("show"))),
        Check(
            "walkthrough: the mixer is closed and the pan knob ringed",
            Box::new(|c, a| (!c.mixer_open).then_some(()).ok_or("mixer open".to_string()).and_then(|()| is(a, "Pan", "2 of 2", "Done"))),
        ),
        DoC("walkthrough: Escape", Box::new(|a, _| key(a, Key::Escape, false, false))),
        Check(
            "walkthrough: it is closed, and the chat has its steps",
            Box::new(|c, a| {
                let steps = c.assistant.last().map(|e| e.steps.len());
                (bubble(a).is_none() && steps == Some(2)).then_some(()).ok_or(format!("{:?} {steps:?}", bubble(a)))
            }),
        ),
        DoC(
            "walkthrough: start Device's lesson about the devices",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.assistant_new_chat();
                c.basics_start(Some(3));
            }),
        ),
        Check(
            "walkthrough: its card and first step show",
            Box::new(|c, a| {
                let card = a.global::<Studio>().get_lesson();
                (card.shown && card.part == "Open the devices" && bubble(a).is_some())
                    .then_some(())
                    .ok_or(format!("{card:?} {:?}", c.lesson_card()))
            }),
        ),
        DoC(
            "walkthrough: through its steps with Next",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                (0..3).for_each(|_| c.walk_action("next"));
            }),
        ),
        Check(
            "walkthrough: the lesson is ticked off and its card offers Done",
            Box::new(|c, a| {
                let button = a.global::<Studio>().get_lesson().button;
                let taken = c.settings.prefs.lessons.done.iter().any(|t| t == "Open the devices");
                (button == "Done" && taken && bubble(a).is_none()).then_some(()).ok_or(format!("{button:?} taken {taken}"))
            }),
        ),
        DoC(
            "walkthrough: put everything back",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.lesson_close();
                c.settings.prefs.lessons = Default::default();
                if c.metronome_on != METRONOME.get() {
                    c.toggle_metronome();
                }
                if let Some(p) = BEFORE.take() {
                    c.provider = p;
                }
                c.assistant_set_mode(false);
                c.assistant_new_chat();
                c.assistant_open = false;
            }),
        ),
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
        c.pointer_mods(0, x0, y, false, false);
        c.pointer_mods(1, (x0 + x1) / 2.0, y, false, false);
        c.pointer_mods(2, x1, y, false, false);
    }
    // Window point at (x, y) in the open box, and in a menu under it.
    fn in_box(a: &AppWindow, x: f32, y: f32) -> (f32, f32) {
        (a.get_smart_box_x() + x, a.get_smart_box_y() + y)
    }
    fn in_menu(a: &AppWindow, x: f32, y: f32, height: f32) -> (f32, f32) {
        let top = a.get_smart_box_y() + a.global::<Studio>().get_smart_h();
        (a.get_smart_box_x() + x, top.min(win().1 - height - 5.0) + y)
    }
    // The Bass row of the Type menu, and the first row of the Genre menu (under its search field).
    fn type_row(a: &AppWindow) -> (f32, f32) {
        in_menu(a, 60.0, MENU_PAD + 3.5 * MENU_ROW, MENU_PAD * 2.0 + 6.0 * MENU_ROW)
    }
    fn genre_row(a: &AppWindow) -> (f32, f32) {
        in_menu(a, 110.0, 25.0 + MENU_PAD + 0.5 * MENU_ROW, 227.0)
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
            "smart fill: drag again and open Controls",
            Box::new(|a, ctl| {
                {
                    let mut c = ctl.borrow_mut();
                    drag(&mut c);
                    c.update_ui(a);
                }
                let (x, y) = in_box(a, 129.0, 65.0);
                click(a, x, y);
            }),
        ),
        Do(
            "smart fill: drag Density to the right",
            Box::new(|a| {
                let (x, y) = in_menu(a, 194.0, 17.0, 102.0);
                super::harness::drag(a, x, y, x + 20.0, y);
            }),
        ),
        Check(
            "smart fill: Density is up in the box, and nothing in the project changed",
            Box::new(|c, _| {
                let density = c.smart.fill.as_ref().map_or(0, |f| f.controls.get(dstudio_core::steer::Control::Density));
                (density > 30 && c.doc.redo_label() == Some("Smart Fill")).then_some(()).ok_or(format!("density {density}"))
            }),
        ),
        Do("smart fill: Escape closes the Controls", Box::new(|a| key(a, Key::Escape, false, false))),
        Do(
            "smart fill: the Record tab",
            Box::new(|a| {
                let (x, y) = in_box(a, 268.0, 17.0);
                click(a, x, y);
            }),
        ),
        Do(
            "smart fill: its Record button",
            Box::new(|a| {
                let (x, y) = in_box(a, 290.0, 43.0);
                click(a, x, y);
            }),
        ),
        Check(
            "smart fill: it records from bar 21, and the box says which take",
            Box::new(|c, a| {
                if c.engine.device_running() {
                    return Ok(());
                }
                let s = a.global::<Studio>();
                let bar = c.playhead_ticks() / c.project().ticks_per_bar();
                (c.rec.recording && s.get_smart_rec() != 0 && s.get_smart_take() == 1 && bar == 20).then_some(()).ok_or(format!(
                    "recording {} box {} take {} bar {bar}",
                    c.rec.recording,
                    s.get_smart_rec(),
                    s.get_smart_take()
                ))
            }),
        ),
        Do(
            "smart fill: Stop",
            Box::new(|a| {
                let (x, y) = in_box(a, 300.0, 41.0);
                click(a, x, y);
            }),
        ),
        Check(
            "smart fill: nothing was played, so the box is back and says so",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let back = s.get_smart_open() && s.get_smart_rec() == 0 && s.get_smart_missed();
                (c.engine.device_running() || (!c.rec.recording && back)).then_some(()).ok_or(format!(
                    "recording {} open {} rec {} missed {}",
                    c.rec.recording,
                    s.get_smart_open(),
                    s.get_smart_rec(),
                    s.get_smart_missed()
                ))
            }),
        ),
        Do("smart fill: Escape", Box::new(|a| key(a, Key::Escape, false, false))),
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
