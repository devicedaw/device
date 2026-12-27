//! What the assistant does to the app itself (spec 067): play, stop, record, save, open the export
//! window, switch the mode. `dstudio_core::assistant::plan` has checked every one of them, and the
//! turn's edits are in the project when these run.

use crate::controller::Controller;
use crate::dialogs::ExportRange;
use dstudio_core::assistant::{AppAction, ExportFormat, Mode};

impl Controller {
    /// Runs one action: what happened, for the action log, or why it didn't.
    pub(crate) fn assistant_app_action(&mut self, action: &AppAction) -> Result<String, String> {
        match action {
            AppAction::Play { bar } => {
                if self.rec.recording {
                    return Err("Device is recording".into());
                }
                if !self.engine.device_running() {
                    return Err("There is no audio device to play on. Choose one in Settings › Audio".into());
                }
                self.seek_to_bar(*bar);
                if !self.engine.transport().playing {
                    self.play_toggle();
                }
                Ok(bar.map_or_else(|| "Started playback.".into(), |b| format!("Playing from bar {b}.")))
            }
            AppAction::Stop => {
                let recording = self.rec.recording;
                if recording {
                    self.stop_recording();
                }
                if self.engine.transport().playing {
                    self.play_toggle();
                }
                Ok(if recording { "Stopped recording.".into() } else { "Stopped playback.".into() })
            }
            AppAction::Record { track, bar } => {
                if self.rec.recording {
                    return Err("Device is recording already".into());
                }
                if let Some(id) = *track {
                    self.select_track(id);
                    self.auto_arm_tick();
                    if self.project().track(id).is_some_and(|t| !self.is_armed(t)) {
                        self.toggle_arm(id);
                    }
                }
                self.seek_to_bar(*bar);
                self.start_recording();
                match self.rec.recording {
                    true => Ok("Started recording.".into()),
                    // start_recording says why in the status line.
                    false => Err(self.status.as_ref().map_or_else(|| "Recording didn't start".into(), |s| s.0.clone())),
                }
            }
            AppAction::Save => match self.project_dir.clone() {
                Some(dir) => {
                    self.save_to(&dir);
                    if self.doc.is_dirty() {
                        return Err(self.status.as_ref().map_or_else(|| "The project couldn't be saved".into(), |s| s.0.clone()));
                    }
                    Ok("Saved the project.".into())
                }
                None => {
                    self.assistant.save_as = true;
                    Ok("Opened the save window: the project has no file yet.".into())
                }
            },
            AppAction::Export { format, section, bars } => {
                self.export_open();
                if !self.export.open {
                    return Err("Stop recording before exporting".into());
                }
                if let Some(f) = format {
                    self.export_set_mp3(*f == ExportFormat::Mp3);
                }
                self.export.range = match (section, bars) {
                    (Some(id), _) => ExportRange::Section(*id),
                    (None, Some((a, b))) => ExportRange::Bars(*a, *b),
                    (None, None) => ExportRange::Project,
                };
                Ok("Opened the export window. Press Export to write the file.".into())
            }
            AppAction::SetMode { mode } => {
                let point = Mode::from(*mode) == Mode::Teach;
                self.assistant_set_mode(point);
                Ok(format!("Switched to {}.", if point { "Point" } else { "Assist" }))
            }
        }
    }

    /// The playhead to the start of `bar` (1-based), if there is one.
    fn seek_to_bar(&mut self, bar: Option<f64>) {
        if let Some(bar) = bar {
            let beats = self.project().ticks_per_bar() as f64 / dstudio_core::PPQ as f64;
            self.seek_beats((bar - 1.0) * beats);
        }
    }

    /// The project has never been saved and the assistant was asked to save it: whether to show the
    /// save window now (a file dialog runs outside the controller, see `keys::run_action`).
    pub(crate) fn take_save_as(&mut self) -> bool {
        std::mem::take(&mut self.assistant.save_as)
    }
}
