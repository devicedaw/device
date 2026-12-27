//! Good response / Bad response under an answer (spec 067). Picking one opens a card for a reason and
//! details; Submit posts those to the feedback service (src/feedback.rs), and nothing goes out before
//! that. The question and the answer are never part of it.

use crate::controller::{Controller, JobResult};
use crate::feedback;

/// Reasons on the card for a good and for a bad response.
pub const REASONS: [&[&str]; 2] =
    [&["Did what I asked", "Explained it well", "Sounds good"], &["Not what I asked", "Wrong place", "Hard to follow", "Sounds wrong"]];

#[derive(Default)]
pub struct Rating {
    /// The answer whose two choices are showing.
    pub choosing: Option<usize>,
    /// The card is open for a good (true) or a bad response, with this reason picked.
    pub card: Option<(bool, Option<usize>)>,
}

/// What Submit sends, in words.
fn message(good: bool, reason: Option<usize>, details: &str) -> String {
    let reason = reason.and_then(|i| REASONS[usize::from(!good)].get(i)).map(|r| format!(" Reason: {r}.")).unwrap_or_default();
    let head = format!("Assistant: {} response.{reason}", if good { "good" } else { "bad" });
    let details: String = details.trim().chars().take(feedback::MESSAGE_MAX - 200).collect();
    if details.is_empty() { head } else { format!("{head}\n\n{details}") }
}

impl Controller {
    /// The thumbs button under answer `i`: show or hide its two choices.
    pub fn rate_open(&mut self, i: usize) {
        let r = &mut self.assistant.rating;
        r.choosing = (r.choosing != Some(i)).then_some(i);
        self.ui_dirty = true;
    }

    /// Good or Bad response: that stays, and the card asks why.
    pub fn rate_pick(&mut self, good: bool) {
        let Some(i) = self.assistant.rating.choosing.take() else { return };
        let Some(e) = self.assistant.entries.get_mut(i).filter(|e| e.rated.is_none()) else { return };
        e.rated = Some(good);
        self.assistant.rev += 1;
        self.assistant.rating.card = Some((good, None));
        self.ui_dirty = true;
        self.chat_keep();
    }

    pub fn rate_reason(&mut self, i: usize) {
        if let Some((_, reason)) = &mut self.assistant.rating.card {
            *reason = (*reason != Some(i)).then_some(i);
            self.ui_dirty = true;
        }
    }

    pub fn rate_close(&mut self) {
        self.assistant.rating.card = None;
        self.ui_dirty = true;
    }

    pub fn rate_submit(&mut self, details: &str) {
        let Some((good, reason)) = self.assistant.rating.card.take() else { return };
        self.ui_dirty = true;
        let body = feedback::payload(feedback::Kind::Feedback, &message(good, reason, details), "", None);
        let (url, tx) = (feedback::url(), self.jobs_tx.clone());
        self.pending_jobs += 1;
        let spawned = std::thread::Builder::new().name("rating".into()).spawn(move || {
            let _ = tx.send(JobResult::Rated(feedback::send(&url, &body)));
        });
        if let Err(e) = spawned {
            self.pending_jobs -= 1;
            self.finish_rating(Err(format!("Couldn't start sending: {e}")));
        }
    }

    pub(crate) fn finish_rating(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => self.set_status("Thanks! Your rating was sent.", 4),
            Err(e) => self.set_status(format!("Your rating wasn't sent. {e}"), 6),
        }
    }

    pub(crate) fn push_rating(&self, s: &crate::Studio) {
        let r = &self.assistant.rating;
        s.set_chat_rate_entry(r.choosing.map_or(-1, |i| i as i32));
        s.set_chat_rate_card(r.card.is_some());
        let (good, reason) = r.card.unwrap_or_default();
        s.set_chat_rate_good(good);
        s.set_chat_rate_reason(reason.map_or(-1, |i| i as i32));
        if r.card.is_some() && s.get_chat_rate_shown() != i32::from(good) {
            let reasons: Vec<slint::SharedString> = REASONS[usize::from(!good)].iter().map(|&r| r.into()).collect();
            s.set_chat_rate_reasons(std::rc::Rc::new(slint::VecModel::from(reasons)).into());
            s.set_chat_rate_shown(i32::from(good));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::message;

    #[test]
    fn a_rating_says_what_was_picked_and_written() {
        assert_eq!(message(true, None, "  "), "Assistant: good response.");
        assert_eq!(message(false, Some(1), " Bar 9, not 5 "), "Assistant: bad response. Reason: Wrong place.\n\nBar 9, not 5");
    }
}
