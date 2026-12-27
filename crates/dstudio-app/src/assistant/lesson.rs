//! Lessons (spec 068): several parts, each a walkthrough (`walkthrough`), with a card above the
//! message box. The assistant plans them; the four in `BASICS` come with Device.

use crate::LessonCard;
use crate::controller::Controller;
use dstudio_core::Command;
use dstudio_core::assistant::{Lesson, LessonPart, PointAt};
use serde::{Deserialize, Serialize};

/// Where the current part of a lesson is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    #[default]
    Ready,
    /// Begun: being walked through, or closed on the way.
    Begun,
    /// In place, and playing if it has bars.
    Done,
}

/// A lesson being taken, kept with the chat.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Course {
    lesson: Lesson,
    part: usize,
    step: usize,
    stage: Stage,
    /// One of Device's own: about the app, so it isn't kept with the project.
    #[serde(skip)]
    basics: bool,
}

/// A lesson of Device's own: its title, and each step's control and what to do with it.
struct Basic {
    title: &'static str,
    steps: &'static [(&'static str, &'static str)],
}

const BASICS: [Basic; 4] = [
    Basic {
        title: "Use a sound",
        steps: &[
            ("browser.panel", "Open a folder under Files and click a sound to hear it."),
            ("timeline.lanes", "Drag the sound from the browser onto an audio track."),
            ("transport.play", "Press Play, or Space, to hear it in your song."),
        ],
    },
    Basic {
        title: "Fill a range",
        steps: &[
            ("timeline.smart_fill", "Turn on Smart Fill."),
            ("timeline.lanes", "Drag over an empty stretch of an instrument track, then press Create."),
            ("transport.play", "Play what it wrote. Press Create again for another idea."),
        ],
    },
    Basic {
        title: "Write a MIDI part",
        steps: &[
            ("timeline.add_track", "Add an instrument track."),
            ("track:selected:lane", "Double-click the track's lane to make a clip."),
            ("clip.editor", "Double-click in the grid to add notes, and drag them where you want them."),
            ("transport.play", "Play your part."),
        ],
    },
    Basic {
        title: "Open the devices",
        steps: &[
            ("devices.add_device", "These are the selected track's devices. Add an effect, such as Reverb."),
            ("inspector.fader", "Set how loud the track is."),
            ("transport.play", "Play to hear the change."),
        ],
    },
];

impl Basic {
    fn part(&self) -> LessonPart {
        let step = |&(target, note): &(&str, &str)| PointAt { target: target.into(), note: note.into(), track: None };
        LessonPart { title: self.title.into(), steps: self.steps.iter().map(step).collect(), bars: None }
    }
}

impl Course {
    pub fn new(lesson: Lesson) -> Course {
        Course { lesson, ..Default::default() }
    }

    fn last(&self) -> bool {
        self.part + 1 >= self.lesson.parts.len()
    }

    /// Whether this can be taken: a chat file may hold anything.
    fn sound(&self) -> bool {
        self.part < self.lesson.parts.len()
    }
}

impl Controller {
    /// The lesson as it is kept with the chat, on the step the walkthrough is at.
    pub(crate) fn lesson_kept(&self) -> Option<Course> {
        let mut course = self.assistant.lesson.clone().filter(|c| !c.basics)?;
        if let Some(walk) = self.assistant.walk.as_ref().filter(|w| w.lesson) {
            course.step = walk.at;
        }
        Some(course)
    }

    /// Shows `course`'s card (one planned by the assistant, or kept with a project).
    pub(crate) fn lesson_set(&mut self, course: Option<Course>) {
        self.walk_close();
        self.assistant.lesson = course.filter(Course::sound);
        self.ui_dirty = true;
    }

    /// Start on the row of Device's own lessons: the ones that are left, or only the `i`th.
    pub fn basics_start(&mut self, i: Option<usize>) {
        let done = &self.settings.prefs.lessons.done;
        let parts: Vec<LessonPart> = match i.and_then(|i| BASICS.get(i)) {
            Some(b) => vec![b.part()],
            None => BASICS.iter().filter(|b| !done.iter().any(|d| d == b.title)).map(Basic::part).collect(),
        };
        self.lesson_set(Some(Course { basics: true, ..Course::new(Lesson { title: "Learn the basics".into(), parts }) }));
        self.lesson_go_on();
    }

    pub fn basics_close(&mut self) {
        self.settings.prefs.lessons.closed = true;
        self.save_prefs();
        self.ui_dirty = true;
    }

    /// The card's button: Start lesson, Resume, Continue, or Done after the last part.
    pub fn lesson_go_on(&mut self) {
        let Some(c) = &mut self.assistant.lesson else { return };
        if c.stage == Stage::Done {
            if c.last() {
                return self.lesson_set(None);
            }
            (c.part, c.step) = (c.part + 1, 0);
        }
        c.stage = Stage::Begun;
        let (steps, step) = (c.lesson.parts[c.part].steps.clone(), c.step);
        self.walk_start(steps, step, true);
    }

    /// × on the card.
    pub fn lesson_close(&mut self) {
        self.lesson_set(None);
        self.chat_keep();
    }

    /// The walkthrough was closed at `step`.
    pub(crate) fn lesson_pause(&mut self, step: usize) {
        if let Some(c) = &mut self.assistant.lesson {
            c.step = step;
        }
    }

    /// The part's last step is done: it plays in a loop over its bars.
    pub(crate) fn lesson_part_done(&mut self) {
        let Some(c) = &mut self.assistant.lesson else { return };
        c.stage = Stage::Done;
        let part = &c.lesson.parts[c.part];
        let (title, bars) = (part.title.clone(), part.bars);
        if c.basics && !self.settings.prefs.lessons.done.contains(&title) {
            self.settings.prefs.lessons.done.push(title);
            self.save_prefs();
        }
        if let Some((first, last)) = bars {
            let bar = self.project().ticks_per_bar();
            self.doc.seal_coalescing();
            self.execute(Command::SetLoop { enabled: true, start: (first - 1) * bar, end: last * bar });
            if !self.engine.transport().playing && self.engine.device_running() {
                self.seek_beats(((first - 1) * bar) as f64 / dstudio_core::PPQ as f64);
                self.play_toggle();
            }
        }
        self.chat_keep();
        self.ui_dirty = true;
    }

    pub(crate) fn lesson_card(&self) -> LessonCard {
        let Some(c) = &self.assistant.lesson else { return LessonCard::default() };
        let (count, done) = (c.lesson.parts.len(), c.part + usize::from(c.stage == Stage::Done));
        let part = &c.lesson.parts[c.part];
        LessonCard {
            shown: true,
            title: c.lesson.title.as_str().into(),
            counter: format!("{} of {count}", c.part + 1).into(),
            progress: done as f32 / count as f32,
            part: part.title.as_str().into(),
            button: match c.stage {
                _ if self.assistant.walk.as_ref().is_some_and(|w| w.lesson) => "",
                Stage::Ready => "Start lesson",
                Stage::Begun => "Resume",
                Stage::Done if c.last() => "Done",
                Stage::Done => "Continue",
            }
            .into(),
        }
    }

    /// The row of Device's own lessons, title and whether it was taken: once the tour is over, on
    /// an empty chat, until all were taken or it is closed.
    pub(crate) fn basics_rows(&self) -> Vec<(&'static str, bool)> {
        let prefs = &self.settings.prefs;
        let rows: Vec<_> = BASICS.iter().map(|b| (b.title, prefs.lessons.done.iter().any(|d| d == b.title))).collect();
        let shown = prefs.assistant_tour.closed && !prefs.lessons.closed && rows.iter().any(|r| !r.1);
        if shown && self.assistant.entries.is_empty() && self.assistant.lesson.is_none() { rows } else { Vec::new() }
    }
}

/// Which of Device's own lessons were taken. Saved in the preferences file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LessonPrefs {
    /// Titles of the ones taken.
    pub done: Vec<String>,
    /// The row was closed.
    pub closed: bool,
}

impl LessonPrefs {
    pub fn is_default(&self) -> bool {
        *self == LessonPrefs::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstudio_core::assistant::UI_TARGETS;

    fn controller() -> Controller {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        Controller::new(engine, dstudio_core::Project::default())
    }

    fn lesson() -> Lesson {
        let step = |target: &str| PointAt { target: target.into(), note: "Do it.".into(), track: None };
        let part = |title: &str, bars| LessonPart { title: title.into(), steps: vec![step("transport.bpm"), step("transport.key")], bars };
        Lesson { title: "A beat".into(), parts: vec![part("Tempo", None), part("Drums", Some((1, 4)))] }
    }

    #[test]
    fn a_lesson_goes_from_part_to_part_and_can_be_picked_up_again() {
        let mut c = controller();
        let button = |c: &Controller| c.lesson_card().button.to_string();
        c.lesson_set(Some(Course::new(lesson())));
        assert_eq!(button(&c), "Start lesson");
        c.lesson_go_on();
        assert_eq!(button(&c), "", "the walkthrough leads now");
        c.walk_action("next");
        c.walk_action("close");
        assert_eq!(button(&c), "Resume");
        // Kept with the project, on the step it was at.
        let dir = std::env::temp_dir().join(format!("dstudio-lesson-{}", std::process::id()));
        let song = dir.join("Song.dsproj");
        std::fs::create_dir_all(&dir).unwrap();
        c.save_to(&song);
        c.new_project();
        assert!(!c.lesson_card().shown);
        assert!(c.open(&song));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(button(&c), "Resume");
        c.lesson_go_on();
        assert_eq!(c.assistant.walk.as_ref().map(|w| w.at), Some(1));
        c.walk_action("next");
        assert_eq!((button(&c), c.lesson_card().progress), ("Continue".into(), 0.5));
        assert!(!c.project().transport.loop_enabled, "that part has no bars");
        c.lesson_go_on();
        c.walk_action("next");
        c.walk_action("next");
        let tr = &c.project().transport;
        assert_eq!((tr.loop_enabled, tr.loop_start, tr.loop_end), (true, 0, 4 * c.project().ticks_per_bar()));
        assert_eq!(button(&c), "Done");
        c.lesson_go_on();
        assert!(!c.lesson_card().shown);
    }

    #[test]
    fn the_basics_point_at_real_controls_and_are_ticked_off() {
        for (target, _) in BASICS.iter().flat_map(|b| b.steps) {
            assert!(UI_TARGETS.contains(target) || *target == "track:selected:lane", "{target}");
        }
        let mut c = controller();
        c.settings.headless = true;
        assert!(c.basics_rows().is_empty(), "the tour comes first");
        c.settings.prefs.assistant_tour.closed = true;
        c.basics_start(Some(1));
        BASICS[1].steps.iter().for_each(|_| c.walk_action("next"));
        c.lesson_go_on();
        assert_eq!(c.basics_rows().iter().map(|r| r.1).collect::<Vec<_>>(), [false, true, false, false]);
        c.basics_start(None);
        assert_eq!(c.lesson_card().counter, "1 of 3");
        assert!(c.lesson_kept().is_none());
    }
}
