//! Assistant panel state and flow. The provider call runs on a worker thread
//! (`provider`); its result comes back through the controller's
//! job channel and goes `parse_turn` → `plan(doc, mode, turn)` → (Assist)
//! `commit` (one undo step, `Origin::Assistant`) → `after_change()`.
//! Plan errors are shown as an error entry and nothing is executed.
//!
//! One request runs at a time; messages sent meanwhile wait in `AssistantState::queue`, each with the
//! mode and selection it was written for (spec 067).

use crate::assistant::chat_file::Chat;
use crate::assistant::lesson::Course;
use crate::assistant::provider::Provider;
use crate::controller::{Controller, JobResult};
use crate::highlight::{self, Layout};
use crate::{ChatEntry, HighlightRect};
use dstudio_core::assistant::{self, Mode};
use serde::{Deserialize, Serialize};
use slint::{ModelRc, SharedString, VecModel};
use std::time::{Duration, Instant};

/// How long a highlight pulses.
pub const HIGHLIGHT_SECS: f32 = 3.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    #[default]
    User = 0,
    Reply = 1,
    Error = 2,
    Pending = 3,
    /// Something the panel says about the chat ("Stopped.").
    Note = 4,
}

/// The mode tag under a user's message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    #[default]
    None = 0,
    /// Sent in Point mode.
    Point = 1,
    /// Done for the user while Point stays on.
    Assist = 2,
}

/// The button under an answer that leads on from it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Offer {
    #[default]
    None = 0,
    /// A how-to in words: show it in Point mode.
    ShowMeHow = 1,
    /// A Point answer: do it in Assist mode.
    DoItForMe = 2,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub kind: EntryKind,
    /// User prompt, assistant explanation, or error message.
    pub text: String,
    /// Action log (plan summary lines, then highlight notes).
    pub lines: Vec<String>,
    /// The numbered list under an answer: a walkthrough's steps, or a lesson's parts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    pub secs: f32,
    /// Step log open (replies start collapsed).
    #[serde(skip)]
    pub expanded: bool,
    pub tag: Tag,
    pub offer: Offer,
    /// Good (true) or Bad response, once picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rated: Option<bool>,
}

impl Entry {
    pub fn new(kind: EntryKind, text: impl Into<String>) -> Entry {
        Entry { kind, text: text.into(), ..Default::default() }
    }

    pub fn user(text: impl Into<String>, tag: Tag) -> Entry {
        Entry { tag, ..Entry::new(EntryKind::User, text) }
    }
}

/// A message on its way: what was asked, in which mode, about what.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub prompt: String,
    pub mode: Mode,
    pub tag: Tag,
    /// What was selected when it was written.
    pub selection: Option<String>,
}

/// A message that stops the running answer rather than joining the queue.
fn is_stop(text: &str) -> bool {
    let said = text.trim().trim_end_matches(['.', '!']).to_lowercase();
    matches!(said.as_str(), "stop" | "stop it" | "cancel" | "cancel that" | "never mind" | "nevermind")
}

/// The selection as the chat names it.
pub struct Selected {
    pub name: String,
    /// "Clip", "Effect", "Section", "Track", or their plurals.
    pub scope: &'static str,
    pub color: dstudio_core::ColorIndex,
    pub instrument: bool,
    /// For the model, with ids.
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct Highlight {
    pub target: String,
    pub note: String,
    pub until: Instant,
}

pub struct AssistantState {
    pub mode: Mode,
    pub entries: Vec<Entry>,
    pub notice_visible: bool,
    /// Request in flight (start time). One at a time.
    pub busy: Option<Instant>,
    /// Messages waiting for their turn, oldest first.
    pub queue: Vec<Ask>,
    pub rating: crate::assistant::rating::Rating,
    /// Asked to save a project that has no file yet (`Controller::take_save_as`).
    pub save_as: bool,
    pub highlights: Vec<Highlight>,
    /// The Point answer being walked through (spec 068).
    pub walk: Option<crate::assistant::walkthrough::Walk>,
    pub lesson: Option<crate::assistant::lesson::Course>,
    /// The user removed the selection from the chat context (until it changes).
    pub context_removed: Option<String>,
    /// The key in use came from the keychain (the panel offers to remove it).
    pub key_saved: bool,
    /// Bumped to put the cursor in the composer (Ask, ⌘K).
    pub focus_epoch: i32,
    /// Ask is waiting for the panel to exist before it bumps `focus_epoch`.
    pub focus_pending: bool,
    /// The panel was open at the last interface update.
    pub shown: bool,
    /// Bumped when entries change, so the Slint model is rebuilt only then.
    pub rev: u64,
    /// Entries from this index on are new since the last model rebuild (entry animation).
    pub fresh_from: usize,
}

impl Default for AssistantState {
    fn default() -> Self {
        AssistantState {
            mode: Mode::Assist,
            entries: Vec::new(),
            notice_visible: true,
            busy: None,
            queue: Vec::new(),
            rating: Default::default(),
            save_as: false,
            highlights: Vec::new(),
            walk: None,
            lesson: None,
            context_removed: None,
            key_saved: false,
            focus_epoch: 0,
            focus_pending: false,
            shown: false,
            rev: 0,
            fresh_from: 0,
        }
    }
}

impl AssistantState {
    pub fn last(&self) -> Option<&Entry> {
        self.entries.iter().rev().find(|e| e.kind != EntryKind::Pending)
    }

    fn push(&mut self, e: Entry) {
        self.entries.retain(|e| e.kind != EntryKind::Pending);
        self.fresh_from = self.fresh_from.min(self.entries.len());
        self.entries.push(e);
        self.rev += 1;
    }

    /// Slint rows. A reply shows its explanation; without one, its action lines stand in.
    /// Only the newest answer leads on.
    pub fn to_model(&self) -> Vec<ChatEntry> {
        let last = self.entries.len().saturating_sub(1);
        let rows = |l: &[String]| ModelRc::new(VecModel::from(l.iter().map(|l| SharedString::from(l.as_str())).collect::<Vec<_>>()));
        self.entries
            .iter()
            .enumerate()
            .map(|(i, e)| ChatEntry {
                kind: e.kind as i32,
                text: if e.kind == EntryKind::Reply && e.text.is_empty() { e.lines.join("\n\n").into() } else { e.text.clone().into() },
                lines: rows(&e.lines),
                steps: rows(&e.steps),
                worked: worked_label(e.secs, e.lines.len()).into(),
                expanded: e.expanded,
                tag: e.tag as i32,
                offer: if i == last { e.offer as i32 } else { Offer::None as i32 },
                rated: e.rated.map_or(0, |good| if good { 1 } else { 2 }),
                fresh: i >= self.fresh_from,
            })
            .collect()
    }

    /// The chat without its live row: what is kept with the project.
    fn settled(&self) -> Vec<Entry> {
        self.entries.iter().filter(|e| e.kind != EntryKind::Pending).cloned().collect()
    }

    /// (user prompt, reply text) pairs for the model's conversation history.
    fn history(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut it = self.entries.iter().peekable();
        while let Some(e) = it.next() {
            if e.kind == EntryKind::User
                && let Some(next) = it.peek()
                && next.kind == EntryKind::Reply
            {
                let mut reply = next.lines.iter().chain(&next.steps).map(String::as_str).collect::<Vec<_>>().join("\n");
                if !next.text.is_empty() {
                    reply = format!("{}\n{reply}", next.text);
                }
                out.push((e.text.clone(), reply.trim().to_string()));
            }
        }
        // Keep the request small: last 6 exchanges.
        let n = out.len().saturating_sub(6);
        out.split_off(n)
    }
}

impl Controller {
    pub fn toggle_assistant(&mut self) {
        self.assistant_open = !self.assistant_open;
        self.ui_dirty = true;
    }

    /// The assistant panel's key field: save `key` in the system keychain and use it.
    pub fn assistant_save_key(&mut self, key: &str) -> bool {
        let key = key.trim();
        if let Err(why) = crate::api_key::check(key) {
            self.set_status(format!("Can't use that API key: {why}"), 5);
            return false;
        }
        if let Err(e) = self.key_store.save(key) {
            self.set_status(format!("Couldn't save the API key in the keychain: {e}"), 6);
            return false;
        }
        self.provider = std::sync::Arc::new(Provider::from_key(key));
        self.assistant.key_saved = true;
        self.set_status("API key saved in your keychain", 3);
        self.ui_dirty = true;
        true
    }

    /// Remove the saved key from the keychain; the assistant stops until a key is added again.
    pub fn assistant_remove_key(&mut self) {
        if let Err(e) = self.key_store.delete() {
            self.set_status(format!("Couldn't remove the API key: {e}"), 6);
            return;
        }
        self.provider = std::sync::Arc::new(Provider::Unavailable);
        self.assistant.key_saved = false;
        self.set_status("API key removed", 3);
        self.ui_dirty = true;
    }

    /// Ask (clip menu, ⌘K): open the assistant with clip `id` as its context and the cursor in
    /// the composer.
    pub fn ask_about_clip(&mut self, id: dstudio_core::ClipId) {
        if let Some(track) = self.clip_track(id) {
            self.select_track(track);
        }
        self.select_clip(Some(id));
        self.assistant.context_removed = None;
        self.assistant_open = true;
        self.assistant.focus_pending = true;
        self.ui_dirty = true;
    }

    /// ⌘K with a track selected: the assistant with the track as its context.
    pub fn ask_about_track(&mut self, id: dstudio_core::TrackId) {
        self.select_track(id);
        self.assistant.context_removed = None;
        self.assistant_open = true;
        self.assistant.focus_pending = true;
        self.ui_dirty = true;
    }

    /// The header's layout button: the full window height, or the timeline row only. Saved.
    pub fn assistant_toggle_full(&mut self) {
        self.settings.prefs.assistant_full = !self.settings.prefs.assistant_full;
        self.save_prefs();
        self.ui_dirty = true;
    }

    pub fn assistant_set_mode(&mut self, teach: bool) {
        self.assistant.mode = if teach { Mode::Teach } else { Mode::Assist };
        if self.settings.prefs.assistant_point != teach {
            self.settings.prefs.assistant_point = teach;
            self.save_prefs();
        }
        self.ui_dirty = true;
    }

    /// ⇧Tab in the message box: Assist to Point and back.
    pub fn assistant_switch_mode(&mut self) {
        self.assistant_set_mode(self.assistant.mode != Mode::Teach);
    }

    pub fn assistant_new_chat(&mut self) {
        self.assistant_set_chat(Default::default());
        self.chat_keep();
    }

    /// Shows `chat`: a new one, or the one kept with a project that was opened. What
    /// was running or waiting belongs to the old one: a request in flight is not cancelled, its
    /// result is dropped (busy cleared).
    pub(crate) fn assistant_set_chat(&mut self, chat: Chat) {
        self.lesson_set(chat.lesson);
        let entries = chat.entries;
        let a = &mut self.assistant;
        a.fresh_from = entries.len();
        a.entries = entries;
        a.busy = None;
        a.queue.clear();
        a.rating = Default::default();
        a.highlights.clear();
        a.rev += 1;
        self.ui_dirty = true;
    }

    /// Keeps the chat with a project that has nothing else to save; one with unsaved changes keeps
    /// it when they are saved.
    pub(crate) fn chat_keep(&mut self) {
        if let Some(dir) = self.project_dir.clone().filter(|_| !self.doc.is_dirty()) {
            self.chat_save(&dir);
        }
    }

    /// The chat as it is kept with the project.
    pub(crate) fn chat_now(&self) -> Chat {
        Chat { entries: self.assistant.settled(), lesson: self.lesson_kept() }
    }

    /// Writes the chat into the project folder `dir`.
    pub(crate) fn chat_save(&mut self, dir: &std::path::Path) {
        if let Err(e) = crate::assistant::chat_file::save(&self.chat_now(), dir) {
            self.set_status(format!("The assistant's chat wasn't saved: {e}"), 6);
        }
    }

    /// Stop: the answer being worked on is dropped when it arrives, and what waits goes on.
    pub fn assistant_stop(&mut self) {
        if self.assistant.busy.take().is_some() {
            self.assistant.push(Entry::new(EntryKind::Note, "Stopped."));
            self.ui_dirty = true;
            self.assistant_next();
        }
    }

    /// × on a waiting message.
    pub fn assistant_unqueue(&mut self, i: usize) {
        if i < self.assistant.queue.len() {
            self.assistant.queue.remove(i);
            self.ui_dirty = true;
        }
    }

    /// The oldest waiting message gets its turn.
    fn assistant_next(&mut self) {
        if self.assistant.busy.is_none() && !self.assistant.queue.is_empty() {
            let ask = self.assistant.queue.remove(0);
            self.assistant_run(ask);
        }
    }

    /// The button under the newest answer: Show me how asks the same question in Point mode, Do it
    /// for me has what was shown done in Assist mode.
    pub fn assistant_offer(&mut self) {
        let Some(offer) = self.assistant.entries.last().map(|e| e.offer) else { return };
        let asked = self.assistant.entries.iter().rev().find(|e| e.kind == EntryKind::User).map(|e| e.text.clone());
        match (offer, asked) {
            (Offer::ShowMeHow, Some(asked)) => {
                self.assistant_set_mode(true);
                self.assistant_send(&asked);
            }
            (Offer::DoItForMe, _) => self.assistant_do_for_me(),
            _ => {}
        }
    }

    /// Do it for me: what the last answer showed, done in Assist mode.
    pub(crate) fn assistant_do_for_me(&mut self) {
        self.assistant_set_mode(false);
        self.assistant_send("Do it for me");
    }

    /// Remembers whether the panel is open for the next launch.
    pub(crate) fn assistant_remember_open(&mut self) {
        if self.settings.prefs.assistant_open != self.assistant_open && !self.settings.headless {
            self.settings.prefs.assistant_open = self.assistant_open;
            self.save_prefs();
        }
    }

    /// Getting started tour actions: "continue", "next", "back", "close-coach", "close",
    /// "collapse", "restart" (src/tour.rs).
    pub fn tour_action(&mut self, action: &str) {
        let p = &mut self.settings.prefs.assistant_tour;
        let change = match action {
            "continue" => self.tour.resume(),
            "next" => self.tour.next(p),
            "back" => self.tour.back(p),
            "close-coach" => self.tour.hide_coach(),
            "close" => self.tour.finish(p),
            "collapse" => self.tour.toggle_collapsed(),
            "restart" => {
                self.assistant_open = true;
                self.tour.restart(p)
            }
            _ => return,
        };
        self.tour_show_step_area();
        if self.tour.coach {
            self.walk_close(); // one guide at a time
        }
        if change == crate::tour::Change::Saved {
            self.save_prefs();
        }
        self.ui_dirty = true;
    }

    /// The first step is about the browser's Files: show them.
    fn tour_show_step_area(&mut self) {
        if self.tour.coach && crate::tour::Tour::step_index(&self.settings.prefs.assistant_tour) == 0 {
            self.tour.show_browser = true;
            if self.files.section != crate::files::SECTION_FILES {
                self.browser_top(4);
            }
        }
    }

    pub fn assistant_dismiss_notice(&mut self) {
        self.assistant.notice_visible = false;
        self.ui_dirty = true;
    }

    pub fn assistant_toggle_entry(&mut self, i: usize) {
        if let Some(e) = self.assistant.entries.get_mut(i) {
            e.expanded = !e.expanded;
            self.assistant.rev += 1;
            self.ui_dirty = true;
        }
    }

    pub fn assistant_remove_context(&mut self) {
        self.assistant.context_removed = self.selection().map(|s| s.description);
        self.ui_dirty = true;
    }

    /// Chat context chip: the selection, unless the user took it out of the chat.
    pub fn assistant_context(&self) -> Option<Selected> {
        self.selection().filter(|s| self.assistant.context_removed.as_ref() != Some(&s.description))
    }

    /// What is selected: clips, then effects, a section, several tracks, one track.
    fn selection(&self) -> Option<Selected> {
        let p = self.project();
        let several = |n: usize, scope, color, instrument, description: Vec<String>| Selected {
            name: format!("{n} selected"),
            scope,
            color,
            instrument,
            description: description.join(", "),
        };
        let clips: Vec<Selected> = self.selected_clips().into_iter().filter_map(|c| self.selected_clip_info(c)).collect();
        if let [first, _, ..] = clips.as_slice() {
            let (color, instrument) = (first.color, first.instrument);
            return Some(several(clips.len(), "Clips", color, instrument, clips.into_iter().map(|c| c.description).collect()));
        }
        if let Some(clip) = clips.into_iter().next() {
            return Some(clip);
        }
        let track = self.selected_track.and_then(|id| p.track(id));
        if let Some(t) = track {
            let color = t.color;
            let on = format!("on track \"{}\" (id {})", t.name, t.id.0);
            let effects: Vec<_> = t.devices.iter().filter(|d| self.devices.fx_sel.contains(&d.id)).collect();
            let about = |d: &&dstudio_core::Device| format!("effect \"{}\" (id {}) {on}", d.display_name(), d.id.0);
            match effects.as_slice() {
                [] => {}
                [d] => {
                    return Some(Selected {
                        name: d.display_name().to_string(),
                        scope: "Effect",
                        color,
                        instrument: false,
                        description: about(d),
                    });
                }
                many => return Some(several(many.len(), "Effects", color, false, many.iter().map(about).collect())),
            }
        }
        if let Some(i) = self.selected_section.and_then(|s| p.section_index(s)) {
            let s = &p.sections[i];
            let bar = 1.0 + p.section_start(i) as f64 / p.ticks_per_bar() as f64;
            return Some(Selected {
                name: s.name.clone(),
                scope: "Section",
                color: dstudio_core::ColorIndex::FIRST,
                instrument: false,
                description: format!("section \"{}\" (id {}) from bar {bar}", s.name, s.id.0),
            });
        }
        let t = track?;
        let instrument = t.kind == dstudio_core::TrackKind::Instrument;
        let about = |id: dstudio_core::TrackId| match (p.track_index(id), p.track(id)) {
            (Some(i), Some(t)) => format!("track {} \"{}\" (id {})", i + 1, t.name, id.0),
            _ => "the master".to_string(),
        };
        let tracks = self.selected_tracks();
        if tracks.len() > 1 {
            return Some(several(tracks.len(), "Tracks", t.color, instrument, tracks.into_iter().map(about).collect()));
        }
        Some(Selected { name: t.name.clone(), scope: "Track", color: t.color, instrument, description: about(t.id) })
    }

    fn selected_clip_info(&self, c: dstudio_core::ClipId) -> Option<Selected> {
        let p = self.project();
        let (ti, name, midi) = match (p.find_clip(c), p.find_midi_clip(c)) {
            (Some((ti, ci)), _) => (ti, p.tracks[ti].clips[ci].name.clone(), false),
            (_, Some((ti, ci))) => (ti, p.tracks[ti].midi_clips[ci].name.clone(), true),
            _ => return None,
        };
        let t = &p.tracks[ti];
        let kind = if midi { "MIDI clip" } else { "clip" };
        let description = format!("{kind} \"{name}\" (id {}) on track {} \"{}\" (id {})", c.0, ti + 1, t.name, t.id.0);
        let instrument = t.kind == dstudio_core::TrackKind::Instrument;
        Some(Selected { name, scope: "Clip", color: t.color, instrument, description })
    }

    /// Send a prompt, or have it wait while another one is answered. Never blocks: the provider
    /// runs on a worker thread. "Do it for me" in Point mode is done, and Point stays on.
    pub fn assistant_send(&mut self, text: &str) -> bool {
        let point = self.assistant.mode == Mode::Teach;
        let for_me = point && text.to_lowercase().contains("do it for me");
        self.assistant_ask(text, if point && !for_me { Mode::Teach } else { Mode::Assist })
    }

    /// Have the assistant do something for another part of the app: an Assist request, whatever the
    /// panel's mode.
    pub(crate) fn assistant_do(&mut self, text: &str) -> bool {
        self.assistant_ask(text, Mode::Assist)
    }

    fn assistant_ask(&mut self, text: &str, mode: Mode) -> bool {
        let prompt = text.trim().to_string();
        if prompt.is_empty() {
            return false;
        }
        if self.assistant.busy.is_some() && is_stop(&prompt) {
            self.assistant_stop();
            return true;
        }
        if !self.provider.available() {
            self.set_status("Add your Anthropic API key to use the assistant", 4);
            return false;
        }
        let tag = match mode {
            Mode::Teach => Tag::Point,
            Mode::Assist if self.assistant.mode == Mode::Teach => Tag::Assist,
            Mode::Assist => Tag::None,
        };
        let ask = Ask { prompt, mode, tag, selection: self.assistant_context().map(|s| s.description) };
        if self.assistant.busy.is_some() {
            self.assistant.queue.push(ask);
        } else {
            self.assistant_run(ask);
        }
        self.ui_dirty = true;
        true
    }

    fn assistant_run(&mut self, ask: Ask) {
        let Ask { prompt, mode, tag, selection } = ask;
        self.walk_close();
        let mut state = assistant::describe_state(self.project());
        state["next_id_hint"] = serde_json::json!(self.project().next_id);
        let bar = 1.0 + self.playhead_ticks() as f64 / self.project().ticks_per_bar() as f64;
        state["playhead_bar"] = serde_json::json!((bar * 100.0).round() / 100.0);
        state["playing"] = serde_json::json!(self.engine.transport().playing);
        state["recording"] = serde_json::json!(self.rec.recording);
        // A message that waited is about what was selected then, which is not what would be heard now.
        let heard_is_meant = selection == self.assistant_context().map(|s| s.description);
        let mut req = crate::assistant::provider::Request {
            mode,
            prompt: prompt.clone(),
            state,
            selection,
            history: self.assistant.history(),
            audio: None,
        };
        let listen = if self.settings.prefs.general.assistant_listen && heard_is_meant { self.listen_job() } else { None };
        self.assistant.push(Entry::user(prompt, tag));
        self.assistant.entries.push(Entry::new(EntryKind::Pending, if listen.is_some() { "Listening" } else { "Reasoning" }));
        self.assistant.rev += 1;
        let started = Instant::now();
        self.assistant.busy = Some(started);
        let provider = self.provider.clone();
        let tx = self.jobs_tx.clone();
        self.pending_jobs += 1;
        let spawned = std::thread::Builder::new().name("assistant".into()).spawn(move || {
            // Listening first (render + measure); a failed render only leaves the measurement out.
            if let Some(job) = listen {
                req.audio =
                    Some(crate::assistant::listen::describe(job).unwrap_or_else(|e| format!("Device could not listen this time ({e}).")));
            }
            let result = provider.complete(&req);
            let _ = tx.send(JobResult::Assistant { started, mode, result });
        });
        if let Err(e) = spawned {
            self.pending_jobs -= 1;
            self.assistant.busy = None;
            self.assistant.push(Entry::new(EntryKind::Error, format!("Could not start the request: {e}")));
        }
        self.ui_dirty = true;
    }

    /// Called from `poll_jobs` on the main thread.
    pub fn finish_assistant(&mut self, started: Instant, mode: Mode, result: Result<String, String>) {
        if self.assistant.busy != Some(started) {
            return; // stopped, or another chat
        }
        self.assistant.busy = None;
        self.assistant_answer(started.elapsed().as_secs_f32(), mode, result);
        self.chat_keep();
        self.assistant_next();
    }

    fn assistant_answer(&mut self, secs: f32, mode: Mode, result: Result<String, String>) {
        self.ui_dirty = true;
        let error = |s: &mut Self, msg: String| {
            s.assistant.push(Entry { secs, ..Entry::new(EntryKind::Error, msg) });
        };
        let raw = match result {
            Ok(r) => r,
            Err(e) => return error(self, e),
        };
        let turn = match assistant::parse_turn(&raw) {
            Ok(t) => t,
            Err(e) => return error(self, format!("Couldn't use the reply: {e}")),
        };
        let plan = match assistant::plan(&self.doc, mode, &turn) {
            Ok(p) => p,
            Err(e) => return error(self, format!("Nothing was changed: {e}.")),
        };
        if mode == Mode::Assist && plan.batch.is_some() {
            if let Err(e) = assistant::commit(&mut self.doc, &plan) {
                return error(self, format!("Nothing was changed: {e}."));
            }
            self.after_change();
        }
        let until = Instant::now() + Duration::from_secs_f32(HIGHLIGHT_SECS);
        let walked = mode == Mode::Teach;
        if walked && !plan.highlights.is_empty() {
            self.walk_start(plan.highlights.clone(), 0, false);
        } else {
            let shown = plan.highlights.iter();
            self.assistant.highlights =
                shown.map(|h| Highlight { target: self.ui_target(&h.target), note: h.note.clone(), until }).collect();
        }
        let mut lines = plan.summary.clone();
        let mut failed = Vec::new();
        for action in &plan.app {
            match self.assistant_app_action(action) {
                Ok(done) => lines.push(done),
                Err(why) => failed.push(why),
            }
        }
        let named = plan.highlights.iter().map(|h| match h.note.as_str() {
            "" => format!("Look at {}.", target_label(&h.target)),
            note => format!("{}: {note}", target_label(&h.target)),
        });
        let mut steps = Vec::new();
        if walked { &mut steps } else { &mut lines }.extend(named);
        if let Some(lesson) = plan.lesson {
            steps = lesson.parts.iter().map(|p| p.title.clone()).collect();
            self.lesson_set(Some(Course::new(lesson)));
        }
        let mut text = plan.explanations.join("\n\n");
        if text.is_empty() && lines.is_empty() && steps.is_empty() && failed.is_empty() {
            text = "No changes were needed.".into();
        }
        let offer = match mode {
            Mode::Teach if !plan.highlights.is_empty() => Offer::DoItForMe,
            Mode::Assist if plan.offer_to_show && plan.batch.is_none() => Offer::ShowMeHow,
            _ => Offer::None,
        };
        if !(text.is_empty() && lines.is_empty() && steps.is_empty()) {
            self.assistant.push(Entry { lines, steps, secs, offer, ..Entry::new(EntryKind::Reply, text) });
        }
        if !failed.is_empty() {
            self.assistant.push(Entry::new(EntryKind::Error, format!("{}.", failed.join(". "))));
        }
    }

    /// TEST seam for the `--state` renders (`--state reference-assistant`,
    /// `review-assistant-<name>`): a canned transcript in one of the panel's states.
    pub fn assistant_demo(&mut self, name: &str) -> Result<(), String> {
        // review-assistant-tour, -tour-collapsed, -tour-<step>: the Getting started card on an
        // empty panel, folded, or with step <step>'s coach mark (1-4).
        if let Some(rest) = name.strip_prefix("tour") {
            let p = &mut self.settings.prefs.assistant_tour;
            *p = crate::tour::TourPrefs::default();
            match rest {
                "" => {}
                "-collapsed" => self.tour.collapsed = true,
                "-closed" => p.closed = true,
                n => {
                    let step: u8 = n.trim_start_matches('-').parse().map_err(|_| format!("unknown tour state {name}"))?;
                    p.step = step.clamp(1, crate::tour::STEPS.len() as u8) - 1;
                    self.tour.coach = true;
                }
            }
            self.tour_show_step_area();
            self.ui_dirty = true;
            return Ok(());
        }
        // review-assistant-voice-listening: the mic listening (red, with its level ring);
        // review-assistant-voice-draft: recognised speech waiting in the message box.
        match name {
            "voice-listening" => {
                self.voice.phase = crate::assistant::voice::Phase::Listening { take: crate::voice::Take::new(48_000) };
                self.voice.level = 0.6;
                self.voice.frozen = true;
                self.ui_dirty = true;
                return Ok(());
            }
            "voice-draft" => {
                self.downloads.show_ready(crate::downloads::Download::Speech);
                self.voice.draft = Some("Make the drums louder and add a little reverb to the vocal".into());
                self.ui_dirty = true;
                return Ok(());
            }
            _ => {}
        }
        let entry = |kind, text: &str, lines: &[&str], secs, expanded, point: bool| Entry {
            lines: lines.iter().map(|l| l.to_string()).collect(),
            secs,
            expanded,
            tag: if point { Tag::Point } else { Tag::None },
            offer: if point && kind == EntryKind::Reply { Offer::DoItForMe } else { Offer::None },
            ..Entry::new(kind, text)
        };
        let point = matches!(name, "point" | "highlight");
        self.assistant.mode = if point { Mode::Teach } else { Mode::Assist };
        let ask = if point { "How do I change the tempo?" } else { "Make me a short plucky synth lead" };
        let steps = ["Added an instrument track, Synth.", "Loaded Synth on Synth."];
        let reply = if point {
            "The tempo lives in the transport bar. Double-click it and type a new value."
        } else {
            "Added an instrument track, Synth, and gave it a short plucky lead sound."
        };
        let mut e = vec![entry(EntryKind::User, ask, &[], 0.0, false, point)];
        match name {
            "empty" | "key" => e.clear(),
            "turn" | "point" | "draft" => e.push(entry(EntryKind::Reply, reply, if point { &[] } else { &steps }, 4.8, false, point)),
            "steps" => e.push(entry(EntryKind::Reply, reply, &steps, 4.8, true, false)),
            "error" => e.push(entry(
                EntryKind::Error,
                "Nothing was changed: Point mode cannot modify the project (action 1).",
                &[],
                1.2,
                false,
                false,
            )),
            "busy" => {
                e.push(entry(EntryKind::Pending, "Reasoning", &[], 0.0, false, false));
                self.assistant.busy = Some(Instant::now());
            }
            // review-assistant-queue: two messages wait while the first is answered.
            "queue" => {
                e.push(entry(EntryKind::Pending, "Reasoning", &[], 0.0, false, false));
                self.assistant.busy = Some(Instant::now());
                let wait = |prompt: &str| Ask { prompt: prompt.into(), mode: Mode::Assist, tag: Tag::None, selection: None };
                self.assistant.queue = vec![wait("Put a little reverb on it"), wait("Export the chorus as an MP3")];
            }
            // review-assistant-how: a how-to in words, with its Show me how button.
            "how" => {
                e = vec![entry(EntryKind::User, "How do I add a delay to the vocals?", &[], 0.0, false, false)];
                let text = "Select the vocal track, open the devices panel under the timeline and press + at the end of the chain. \
                            Delay is under Reverb & Delay.";
                e.push(Entry { offer: Offer::ShowMeHow, ..entry(EntryKind::Reply, text, &[], 3.2, false, false) });
            }
            // review-assistant-rate, -rate-card: Good or Bad response, and the card that asks why.
            "rate" | "rate-card" => {
                e.push(entry(EntryKind::Reply, reply, &steps, 4.8, false, false));
                self.assistant.rating.choosing = (name == "rate").then_some(1);
                if name == "rate-card" {
                    e[1].rated = Some(false);
                    self.assistant.rating.card = Some((false, Some(0)));
                }
            }
            // review-assistant-walk, -walk-behind: the first of a walkthrough's steps, or one in a
            // panel that is closed.
            "walk" | "walk-behind" => {
                self.assistant.mode = Mode::Teach;
                let step = |target: &str, note: &str| assistant::PointAt { target: target.into(), note: note.into(), track: None };
                let mut steps = vec![
                    step("transport.bpm", "Double-click the tempo and type 84."),
                    step("transport.metronome", "Turn on the metronome."),
                    step("inspector.pan", "Move the track a little to the left."),
                ];
                if name == "walk-behind" {
                    steps.rotate_left(2);
                    self.mixer_open = true;
                }
                let ask = "How do I set the tempo, turn on the metronome and move a track to the left?";
                let mut answer = entry(EntryKind::Reply, "Here is where each of them is.", &[], 3.9, false, true);
                answer.steps = steps.iter().map(|s| format!("{}: {}", target_label(&s.target), s.note)).collect();
                e = vec![entry(EntryKind::User, ask, &[], 0.0, false, true), answer];
                self.walk_start(steps, 0, false);
            }
            // review-assistant-lesson, -lesson-next: a lesson's card before it starts, and with its
            // first part in place.
            "lesson" | "lesson-next" => {
                self.assistant.mode = Mode::Teach;
                let part = |title: &str| assistant::LessonPart {
                    title: title.into(),
                    steps: vec![assistant::PointAt { target: "transport.bpm".into(), note: "Type 84.".into(), track: None }],
                    bars: None,
                };
                let parts: Vec<_> = ["Set the tempo", "Drums", "Bass", "Chords"].map(part).into();
                let mut answer = entry(EntryKind::Reply, "A slow beat in four parts. Start when you are ready.", &[], 6.4, false, false);
                answer.steps = parts.iter().map(|p| p.title.clone()).collect();
                e = vec![entry(EntryKind::User, "Teach me to make a slow beat with a bass line", &[], 0.0, false, true), answer];
                self.lesson_set(Some(Course::new(assistant::Lesson { title: "A slow beat".into(), parts })));
                if name == "lesson-next" {
                    self.lesson_go_on();
                    self.walk_action("next");
                }
            }
            // review-assistant-basics: Device's own lessons, one of them taken.
            "basics" => {
                e.clear();
                self.settings.prefs.assistant_tour.closed = true;
                self.settings.prefs.lessons.done = vec!["Use a sound".into()];
            }
            "highlight" => {
                e.push(entry(EntryKind::Reply, reply, &[], 2.1, false, true));
                let until = Instant::now() + Duration::from_secs(3600);
                self.assistant.highlights =
                    vec![Highlight { target: "transport.bpm".into(), note: "Double-click the tempo and type a new value.".into(), until }];
            }
            _ => return Err(format!("unknown assistant demo {name}")),
        }
        self.assistant.entries = e;
        self.assistant.fresh_from = self.assistant.entries.len();
        self.assistant.rev += 1;
        self.ui_dirty = true;
        Ok(())
    }

    /// Current highlight rects (expired ones dropped). Unknown-to-layout targets are skipped.
    pub fn highlight_rects(&mut self, layout: &Layout) -> Vec<HighlightRect> {
        let now = Instant::now();
        let before = self.assistant.highlights.len();
        self.assistant.highlights.retain(|h| h.until > now);
        if self.assistant.highlights.len() != before {
            self.ui_dirty = true;
        }
        self.assistant
            .highlights
            .iter()
            .filter_map(|h| {
                let t = self.rect_of(layout, &h.target)?;
                let r = highlight::ring(t, layout.w, layout.h);
                let (bx, by, above) = highlight::bubble_anchor(r, layout.h);
                Some(HighlightRect {
                    x: r.0,
                    y: r.1,
                    w: r.2,
                    h: r.3,
                    r: r.4,
                    bx,
                    by,
                    above,
                    title: target_label(&h.target).into(),
                    note: h.note.clone().into(),
                })
            })
            .collect()
    }
}

/// Step-log label: "Worked for 4.8s" (or "1m 5s" past a minute); "N steps" without a duration.
pub fn worked_label(secs: f32, steps: usize) -> String {
    if secs > 0.0 {
        if secs < 60.0 {
            return format!("Worked for {secs:.1}s");
        }
        let s = secs.round() as u32;
        return format!("Worked for {}m {}s", s / 60, s % 60);
    }
    format!("{steps} {}", if steps == 1 { "step" } else { "steps" })
}

/// Friendly name for a target id in the action log.
pub fn target_label(t: &str) -> String {
    let named = match t {
        "transport.bpm" => "Tempo (BPM)",
        "transport.play" => "Play",
        "transport.loop" => "Loop",
        "transport.metronome" => "Metronome",
        "transport.time_signature" => "Time signature",
        "header.master_volume" => "Master volume",
        "header.mixer_toggle" => "Mixer button",
        "header.settings" => "Audio settings",
        "timeline.add_track" => "Add track",
        "inspector.fader" => "Track fader",
        "inspector.input" => "Track input (In)",
        _ => "",
    };
    if !named.is_empty() {
        return named.into();
    }
    if let Some(rest) = t.strip_prefix("track:") {
        let part = rest.rsplit(':').next().unwrap_or("");
        if part == "arm" {
            return "Arm track (R)".into();
        }
        return format!("Track {part}");
    }
    let leaf = t.rsplit('.').next().unwrap_or(t).replace('_', " ");
    let mut c = leaf.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels() {
        assert_eq!(target_label("transport.bpm"), "Tempo (BPM)");
        assert_eq!(target_label("timeline.smart_fill"), "Smart fill");
        assert_eq!(target_label("track:3:volume"), "Track volume");
    }
    #[test]
    fn worked_labels() {
        assert_eq!(worked_label(4.8, 2), "Worked for 4.8s");
        assert_eq!(worked_label(65.4, 2), "Worked for 1m 5s");
        assert_eq!(worked_label(0.0, 1), "1 step");
        assert_eq!(worked_label(0.0, 3), "3 steps");
    }
    #[test]
    fn fresh_marks_only_new_entries() {
        let mut s = AssistantState::default();
        s.push(Entry::user("a", Tag::None));
        s.entries.push(Entry::new(EntryKind::Pending, "Reasoning"));
        assert!(s.to_model().iter().all(|r| r.fresh));
        s.fresh_from = s.entries.len();
        s.push(Entry { lines: vec!["Did x.".into()], secs: 1.0, ..Entry::new(EntryKind::Reply, "") });
        let m = s.to_model();
        assert_eq!((m.len(), m[0].fresh, m[1].fresh), (2, false, true));
        assert_eq!(m[1].text, "Did x.");
    }
    #[test]
    fn history_pairs_user_and_reply() {
        let mut s = AssistantState::default();
        s.push(Entry::user("a", Tag::None));
        s.push(Entry { lines: vec!["Did x.".into()], secs: 1.0, ..Entry::new(EntryKind::Reply, "") });
        s.push(Entry::user("b", Tag::None));
        s.push(Entry::new(EntryKind::Error, "e"));
        assert_eq!(s.history(), vec![("a".to_string(), "Did x.".to_string())]);
    }
}
