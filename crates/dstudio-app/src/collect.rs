//! File › Collect All and Save, and project templates.
//!
//! Collect All and Save copies every audio file the project uses from somewhere else into the
//! project's own `media` folder, so the project folder is all another computer needs. A template
//! is a project saved that way in `Controller::templates.dir`: opening it (Browser › Projects ›
//! Templates) starts a new, unsaved project from it, whose first save copies the template's audio.
//! Files are copied on a worker thread (`JobResult::Collected`, `JobResult::TemplateSaved`).

use crate::controller::{Controller, JobResult};
use dstudio_core::persist;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Templates {
    /// Where templates are kept: "Templates" in the app's data folder. None in self-tests and
    /// screenshot runs, unless they set one.
    pub dir: Option<PathBuf>,
    /// The name field of Save as Template is open.
    pub naming: bool,
}

/// What collecting did with the files asked for.
#[derive(Debug, Default, PartialEq)]
pub struct Collected {
    /// (old path, path in the project's media folder).
    pub moved: Vec<(String, String)>,
    /// Files that don't exist.
    pub missing: usize,
    /// Why a file couldn't be copied.
    pub failed: Vec<String>,
}

fn same_contents(a: &Path, b: &Path) -> bool {
    use std::io::Read as _;
    let (Ok(x), Ok(y)) = (std::fs::File::open(a), std::fs::File::open(b)) else { return false };
    if x.metadata().ok().map(|m| m.len()) != y.metadata().ok().map(|m| m.len()) {
        return false;
    }
    let (mut x, mut y) = (std::io::BufReader::new(x).bytes(), std::io::BufReader::new(y).bytes());
    loop {
        match (x.next(), y.next()) {
            (None, None) => return true,
            (Some(Ok(p)), Some(Ok(q))) if p == q => {}
            _ => return false,
        }
    }
}

/// Copy the files `paths` that are not in `project` yet into `project/media`. A file that is
/// there already with the same contents is used as it is; one of the same name gets " 2".
pub fn collect(paths: &[String], project: &Path) -> Collected {
    let mut out = Collected::default();
    let media = project.join("media");
    if let Err(e) = std::fs::create_dir_all(&media) {
        out.failed.push(format!("{}: {e}", media.display()));
        return out;
    }
    let Ok(root) = std::fs::canonicalize(project) else { return out };
    let media = root.join("media");
    let mut seen = std::collections::HashSet::new();
    for path in paths.iter().filter(|p| seen.insert(p.as_str())) {
        let from = match std::fs::canonicalize(path) {
            Ok(p) if p.is_file() => p,
            _ => {
                out.missing += 1;
                continue;
            }
        };
        let Some(name) = from.file_name().filter(|_| !from.starts_with(&root)) else { continue };
        let mut to = media.join(name);
        if !(to.exists() && same_contents(&from, &to)) {
            to = crate::unsaved_media::free_name(to);
            if let Err(e) = std::fs::copy(&from, &to) {
                // Never leave half a file behind under a good name.
                let _ = std::fs::remove_file(&to);
                out.failed.push(format!("{path}: {e}"));
                continue;
            }
        }
        out.moved.push((path.clone(), to.to_string_lossy().into_owned()));
    }
    out
}

/// Whether `project` is one of the templates in `dir`.
pub fn is_template(dir: Option<&Path>, project: &Path) -> bool {
    dir.is_some_and(|d| project.parent() == Some(d))
}

impl Controller {
    fn media_paths(&self) -> Vec<String> {
        self.project().assets.iter().map(|a| a.absolute_path.clone()).collect()
    }

    /// File › Collect All and Save, once the project has a folder: save (which brings in takes
    /// and renders), then copy the rest on a worker thread and save again.
    pub fn collect_all_and_save(&mut self, dir: &Path) {
        self.save_to(dir);
        if self.doc.is_dirty() {
            return; // the save failed and said why
        }
        let (paths, dir) = (self.media_paths(), dir.to_path_buf());
        let (tx, doc_epoch) = (self.jobs_tx.clone(), self.doc_epoch);
        self.pending_jobs += 1;
        self.set_background_status("Collecting audio files…", 600);
        std::thread::spawn(move || {
            let result = collect(&paths, &dir);
            let _ = tx.send(JobResult::Collected { dir, doc_epoch, result });
        });
    }

    pub(crate) fn finish_collect(&mut self, dir: &Path, doc_epoch: u64, r: Collected) {
        // Another project was opened meanwhile: the copies are there, the project file still
        // points at the originals, and collecting it again picks the copies up.
        if doc_epoch != self.doc_epoch || self.project_dir.as_deref() != Some(dir) {
            return;
        }
        for (from, to) in &r.moved {
            self.doc.relocate_asset_file(from, to);
        }
        if !r.moved.is_empty() {
            self.save_to(dir);
            if self.doc.is_dirty() {
                return;
            }
        }
        let n = r.moved.len();
        let files = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
        match (r.failed.first(), r.missing) {
            (Some(why), _) => {
                self.set_status(format!("Collected {}, but {} couldn't be copied: {why}", files(n), files(r.failed.len())), 8)
            }
            (None, 0) if n == 0 => self.set_status("Saved. Every audio file is already in the project folder", 4),
            (None, 0) => self.set_status(format!("Collected {} into the project folder and saved", files(n)), 4),
            (None, m) => {
                self.set_status(format!("Collected {} and saved. {} missing: use File › Relink Missing Media…", files(n), files(m)), 8)
            }
        }
    }

    // ---------------------------------------------------------------- templates

    /// File › Save as Template…: ask for its name.
    pub fn template_name_open(&mut self) {
        if self.templates.dir.is_none() {
            self.set_status("Templates need the app's data folder, which couldn't be found", 5);
            return;
        }
        self.templates.naming = true;
        self.ui_dirty = true;
    }

    /// Save the project as template `name` (replacing one of that name), with its audio.
    pub fn template_save(&mut self, name: &str) -> bool {
        self.templates.naming = false;
        self.ui_dirty = true;
        let name = name.trim().to_string();
        if let Err(why) = crate::controller::check_project_name(&name) {
            self.set_status(format!("Can't save the template: {why}"), 5);
            return false;
        }
        let Some(root) = &self.templates.dir else { return false };
        let dir = root.join(format!("{name}.{}", persist::EXTENSION));
        self.prepare_for_save();
        let mut project = self.project().clone();
        project.name = name.clone();
        let tx = self.jobs_tx.clone();
        self.pending_jobs += 1;
        self.set_background_status("Saving the template…", 600);
        std::thread::spawn(move || {
            let paths: Vec<String> = project.assets.iter().map(|a| a.absolute_path.clone()).collect();
            let r = collect(&paths, &dir);
            for (from, to) in r.moved {
                project.assets.iter_mut().filter(|a| a.absolute_path == from).for_each(|a| a.absolute_path = to.clone());
            }
            let result = match r.failed.into_iter().next() {
                Some(why) => Err(why),
                None => persist::save(&project, &dir).map_err(|e| e.to_string()),
            };
            let _ = tx.send(JobResult::TemplateSaved { name, result });
        });
        true
    }

    pub(crate) fn finish_template(&mut self, name: &str, result: Result<(), String>) {
        match result {
            Ok(()) => self.set_status(format!("Saved template \"{name}\". Find it under Projects › Templates in the browser"), 5),
            Err(why) => self.set_status(format!("Couldn't save the template: {why}"), 8),
        }
        self.files_refresh();
        self.ui_dirty = true;
    }

    /// A template was just opened: go on as a new project that has never been saved.
    pub(crate) fn detach_template(&mut self) {
        self.project_dir = None;
        self.doc.set_project_name("Untitled");
        self.doc.mark_saved();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstudio_core::{Asset, AssetId, Project};

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dstudio-collect-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::canonicalize(d).unwrap()
    }

    fn write(p: &Path, bytes: &[u8]) -> String {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn collecting_copies_only_what_is_elsewhere() {
        let d = scratch("copy");
        let project = d.join("Song.dsproj");
        let own = write(&project.join("media/take.wav"), b"take");
        let kick = write(&d.join("a/kick.wav"), b"kick one");
        let other_kick = write(&d.join("b/kick.wav"), b"kick two");
        let gone = d.join("gone.wav").to_string_lossy().into_owned();
        let paths = [own, kick.clone(), kick.clone(), other_kick.clone(), gone];
        let r = collect(&paths, &project);
        let media = |n: &str| project.join("media").join(n).to_string_lossy().into_owned();
        assert_eq!(r.moved, [(kick.clone(), media("kick.wav")), (other_kick, media("kick 2.wav"))]);
        assert_eq!((r.missing, r.failed.len()), (1, 0));
        assert_eq!(std::fs::read(&kick).unwrap(), b"kick one", "the original stays");
        // Collecting again finds the copy instead of making another.
        assert_eq!(collect(std::slice::from_ref(&kick), &project).moved, [(kick, media("kick.wav"))]);
        assert_eq!(std::fs::read_dir(project.join("media")).unwrap().count(), 3);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn finish_jobs(c: &mut Controller) {
        let t = std::time::Instant::now();
        while c.pending_jobs > 0 && t.elapsed().as_secs() < 20 {
            c.poll_jobs();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_template_opens_as_a_new_project_and_saves_with_its_audio() {
        let d = scratch("template");
        let wav = d.join("loops/loop.wav");
        std::fs::create_dir_all(wav.parent().unwrap()).unwrap();
        crate::wavgen::write_wav(&wav, 48_000, 1, &[0.1; 480]).unwrap();
        let mut p = Project::default();
        let id = AssetId(p.next_id);
        p.next_id += 1;
        let path = wav.to_string_lossy().into_owned();
        p.assets.push(Asset { id, relative_path: None, absolute_path: path, sample_rate: 48_000.0, channels: 1, frames: 480 });
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, p);
        c.templates.dir = Some(d.join("Templates"));
        assert!(!c.template_save("a/b"), "a name that is no file name is refused");
        assert!(c.template_save("Beat"));
        finish_jobs(&mut c);
        let template = d.join("Templates/Beat.dsproj");
        assert_eq!(c.project().assets[0].absolute_path, wav.to_string_lossy(), "the open project is untouched");

        c.open_request(template.clone());
        finish_jobs(&mut c);
        assert!(c.project_dir.is_none() && !c.doc.is_dirty() && c.project().name == "Untitled");
        assert!(c.settings.prefs.recent_projects.is_empty());
        let song = d.join("Song.dsproj");
        c.collect_all_and_save(&song);
        finish_jobs(&mut c);
        assert_eq!(Path::new(&c.project().assets[0].absolute_path), song.join("media/loop.wav"));
        assert!(template.join("media/loop.wav").exists(), "the template keeps its own copy");
        let _ = std::fs::remove_dir_all(&d);
    }
}
