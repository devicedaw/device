//! Changing the sample rate Device works at (Settings › Audio › Sample rate).
//!
//! An engine keeps the rate it is created with: its files, plugins and delay lines are made for it.
//! So another rate means another engine. The project stays as it is, with its undo history; its files
//! are loaded again and its plugins start again with their settings, as when a project opens.

use crate::controller::Controller;
use crate::files::Audition;
use crate::prefs::Preferences;
use crate::settings::apply_startup_prefs;
use dstudio_core::AssetId;
use dstudio_engine::{Config, Engine};
use std::sync::Arc;

/// The rate Device works at until another one is chosen.
const USUAL: f64 = 48_000.0;

/// The rate chosen in the preferences.
pub fn wanted(prefs: &Preferences) -> f64 {
    let chosen = prefs.audio.sample_rate;
    if chosen > 0.0 { chosen } else { USUAL }
}

/// The engine to start with: a rate it can't work at (a damaged file) gives way to the usual one.
pub fn engine_for(prefs: &Preferences) -> Result<Engine, String> {
    engine_at(wanted(prefs)).or_else(|_| engine_at(USUAL))
}

fn engine_at(rate: f64) -> Result<Engine, String> {
    Engine::new(Config { sample_rate: rate, ..Config::default() }).map_err(|e| e.to_string())
}

impl Controller {
    /// Works at the rate `next` asks for from now on, on the device it names. On an error everything
    /// is as it was.
    pub(crate) fn change_rate(&mut self, next: &Preferences) -> Result<(), String> {
        // Files on their way are loaded into the old engine.
        if self.pending_jobs > 0 {
            return Err("Device is still loading. Try again in a moment.".into());
        }
        let new = engine_at(wanted(next))?;
        apply_startup_prefs(&new, next)?;
        if self.engine.device_running() {
            self.engine.pause().map_err(|e| e.to_string())?;
            // Some devices play for one engine only.
            let _ = self.engine.stop_device();
            if let Err(e) = new.start_device() {
                let _ = self.engine.start_device();
                return Err(e.to_string());
            }
        }
        self.work_with(new);
        Ok(())
    }

    /// Moves the open project over to `engine`.
    fn work_with(&mut self, engine: Engine) {
        let at = self.playhead_ticks();
        self.prepare_for_save();
        self.close_all_editors();
        self.engine = Arc::new(engine);
        self.rate = self.engine.sample_rate();
        self.doc_epoch += 1;
        // What was known about the old engine's files.
        let loaded: Vec<AssetId> = self.asset_map.drain().map(|(id, _)| id).collect();
        self.reversed_assets.clear();
        self.onsets.clear();
        self.onsets_pending.clear();
        self.tempos.clear();
        self.peaks.clear();
        self.files.audition = Audition { solo: self.files.audition.solo, ..Audition::default() };
        self.midi_in.opened = None;
        self.sync_engine_catalog();
        self.published_rev = None;
        self.after_change();
        self.devices_after_open();
        for asset in self.project().assets.clone().iter().filter(|a| loaded.contains(&a.id)) {
            self.load_asset(asset);
        }
        self.cue = None;
        let _ = self.engine.seek(self.project().ticks_to_frames(at, self.rate));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstudio_core::Project;

    #[test]
    fn the_project_goes_on_at_another_rate() {
        let dir = std::env::temp_dir().join(format!("dstudio-rate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Loop.wav");
        crate::wavgen::write_wav(&path, 48_000, 1, &vec![0.5; 48_000]).unwrap();
        let mut c = Controller::new(Arc::new(engine_at(USUAL).unwrap()), Project::default());
        let settle = |c: &mut Controller| {
            while c.pending_jobs > 0 {
                c.poll_jobs();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        c.import_files(vec![path], crate::controller::ImportTarget::Selected, Some(0));
        settle(&mut c);
        let clip = c.project().tracks.iter().flat_map(|t| &t.clips).next().expect("a clip").clone();
        c.seek_beats(2.0);
        let undos = c.doc.undo_depth();

        c.work_with(engine_at(44_100.0).unwrap());
        assert_eq!((c.rate, c.engine.sample_rate()), (44_100.0, 44_100.0));
        settle(&mut c);
        assert_eq!(c.project().clip(clip.id), Some(&clip), "the project is the same");
        assert_eq!(c.doc.undo_depth(), undos);
        assert_eq!(c.playhead_ticks(), 2 * dstudio_core::PPQ);
        // The file is loaded again and plays at the new rate.
        let engine_asset = c.asset_map[&clip.asset];
        assert!(c.peaks.slot(engine_asset).is_some());
        c.seek_beats(0.0);
        c.engine.play().unwrap();
        let mut out = vec![0.0; 2 * 44_100 + 2 * 4_410];
        c.engine.render_offline(&mut out).unwrap();
        let last = out.chunks_exact(2).rposition(|f| f[0].abs() > 0.1).unwrap();
        assert!(last.abs_diff(44_100) < 100, "one second of sound lasts {last} frames");
        c.undo();
        assert!(c.project().tracks.iter().all(|t| t.clips.is_empty()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
