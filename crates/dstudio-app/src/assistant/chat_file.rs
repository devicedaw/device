//! The chat, kept with the project (spec 067): `chat.json` in the project's folder, beside
//! `project.json`. It is not part of the project document, so undo never touches it and a damaged
//! one never keeps a project from opening.
//!
//! It is written when the project is saved, and after an answer while nothing else is unsaved, so
//! it never talks about changes the saved project doesn't have. The crash backup has its own.

use crate::assistant::lesson::Course;
use crate::assistant::panel::Entry;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "chat.json";
/// Older messages are left out of the file.
const KEEP: usize = 400;

/// A chat, and the lesson being taken in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub entries: Vec<Entry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lesson: Option<Course>,
}

impl From<Vec<Entry>> for Chat {
    fn from(entries: Vec<Entry>) -> Chat {
        Chat { entries, lesson: None }
    }
}

/// The chat kept in the project folder `dir`; empty when there is none that can be read.
pub fn load(dir: &Path) -> Chat {
    std::fs::read(dir.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Writes `chat` into the project folder `dir`; an empty one takes the file away.
pub fn save(chat: &Chat, dir: &Path) -> std::io::Result<()> {
    let path = dir.join(FILE);
    let entries = &chat.entries;
    if entries.is_empty() && chat.lesson.is_none() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let kept = entries[entries.len().saturating_sub(KEEP)..].to_vec();
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&Chat { entries: kept, lesson: chat.lesson.clone() })?)?;
    std::fs::rename(&tmp, &path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::panel::{EntryKind, Tag};

    #[test]
    fn a_chat_comes_back_as_it_was_and_a_damaged_file_is_an_empty_chat() {
        let dir = std::env::temp_dir().join(format!("dstudio-chat-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load(&dir), Chat::default());
        let chat = vec![
            Entry::user("Make it louder", Tag::Assist),
            Entry {
                lines: vec!["Set Drums volume to -3.0 dB.".into()],
                secs: 2.0,
                rated: Some(true),
                ..Entry::new(EntryKind::Reply, "Done.")
            },
        ];
        save(&chat.clone().into(), &dir).unwrap();
        assert_eq!(load(&dir).entries, chat);
        std::fs::write(dir.join(FILE), "{\"entries\": [{\"kind\": ").unwrap();
        assert_eq!(load(&dir), Chat::default());
        save(&Chat::default(), &dir).unwrap();
        assert!(!dir.join(FILE).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// Saved with the project and there when it is opened; not carried into another project.
    #[test]
    fn the_chat_belongs_to_its_project() {
        use crate::controller::Controller;
        let dir = std::env::temp_dir().join(format!("dstudio-chat-project-{}", std::process::id()));
        let song = dir.join("Song.dsproj");
        std::fs::create_dir_all(&dir).unwrap();
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        let chat = vec![Entry::user("Hello", Tag::None), Entry::new(EntryKind::Reply, "Hi.")];
        c.assistant_set_chat(chat.clone().into());
        c.save_to(&song);
        c.new_project();
        assert!(c.assistant.entries.is_empty());
        assert!(c.open(&song));
        assert_eq!(c.assistant.entries, chat);
        // With nothing unsaved, a message more is kept at once; with a change unsaved, at the next save.
        c.assistant.entries.push(Entry::user("More", Tag::None));
        c.execute(dstudio_core::Command::SetTempo { bpm: 97.0, at: None });
        c.chat_keep();
        assert_eq!(load(&song).entries, chat);
        c.undo();
        c.save_to(&song);
        c.assistant.entries.truncate(1);
        c.chat_keep();
        assert_eq!(load(&song).entries.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
