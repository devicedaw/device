//! Self-test sections: the file browser, renaming the project and Ableton Live sets.

use super::harness::*;
use super::run_dir;
use crate::controller::BottomTab;
use crate::{AppWindow, Studio};
use dstudio_core::{PPQ, TrackKind};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};
use std::cell::Cell;
use std::rc::Rc;

fn files_labels(a: &AppWindow) -> Vec<String> {
    let m = a.global::<Studio>().get_files();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).map(|r| r.label.to_string()).collect()
}

/// Browser sections, Back / Forward, and Files › Folders and Projects on generated files.
pub(super) fn files_steps() -> Vec<Step> {
    use crate::files::{SECTION_DEVICES, SECTION_FILES, TAB_FOLDERS, TAB_PROJECTS, TAB_TEMPLATES};
    use Step::*;
    let root = run_dir().join("files");
    let kit = root.join("kit");
    let (r1, k1, k2) = (root.clone(), kit.clone(), kit.clone());
    let tracks = Rc::new(Cell::new(0usize));
    let (t1, t2, t3, t4) = (tracks.clone(), tracks.clone(), tracks.clone(), tracks.clone());
    vec![
        DoC(
            "files: generated projects folder and sample folder; Devices section",
            Box::new(move |_, ctl| {
                let _ = std::fs::remove_dir_all(&r1);
                let _ = std::fs::create_dir_all(k1.join("loops"));
                let _ = std::fs::create_dir_all(r1.join("Projects"));
                let _ = crate::wavgen::write_wav(&k1.join("kick.wav"), 48_000, 1, &crate::wavgen::sine_bursts(48_000));
                let mut c = ctl.borrow_mut();
                c.files.projects_dir = Some(r1.join("Projects"));
                c.browser_section(SECTION_DEVICES);
                t1.set(c.project().tracks.len());
            }),
        ),
        Do("files: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        Do("files: click the Projects tab", Box::new(|a| click(a, geo().browser_x + 33.0, geo().browser_y + 13.8))),
        Check(
            "files: Projects is empty, Back is enabled",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let ok = c.files.section == SECTION_FILES
                    && c.files.tab == TAB_PROJECTS
                    && s.get_browser_can_back()
                    && !s.get_browser_can_forward()
                    && s.get_files_empty_title() == "No projects yet"
                    && s.get_files_meta() == "";
                ok.then_some(()).ok_or(format!("section {} tab {} title {:?}", c.files.section, c.files.tab, s.get_files_empty_title()))
            }),
        ),
        Do("files: click the Templates sub-tab", Box::new(|a| click(a, geo().browser_x + 65.0, geo().browser_y + 66.5))),
        Check(
            "files: Templates is empty with its hint",
            Box::new(|c, a| {
                let title = a.global::<Studio>().get_files_empty_title();
                (c.files.tab == TAB_TEMPLATES && title == "No templates yet").then_some(()).ok_or(format!("tab {} {title:?}", c.files.tab))
            }),
        ),
        Do("files: Back to Projects", Box::new(|a| click(a, geo().browser_x + 224.5, geo().browser_y + 13.0))),
        Do("files: click the Files tab", Box::new(|a| click(a, geo().browser_x + 111.0, geo().browser_y + 13.8))),
        Check(
            "files: Folders is empty with its hint",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.files.tab == TAB_FOLDERS && s.get_files_empty_title() == "No folders yet").then_some(()).ok_or(format!(
                    "tab {} title {:?}",
                    c.files.tab,
                    s.get_files_empty_title()
                ))
            }),
        ),
        DoC("files: add the sample folder", Box::new(move |_, ctl| ctl.borrow_mut().files_add_folder(&k2))),
        Check(
            "files: one folder row and the count row",
            Box::new(|_, a| {
                let s = a.global::<Studio>();
                (files_labels(a) == ["kit"] && s.get_files_meta() == "1 folder" && s.get_files_sort() == "Recent")
                    .then_some(())
                    .ok_or(format!("{:?} {:?}", files_labels(a), s.get_files_meta()))
            }),
        ),
        DoC(
            "files: click the sort button",
            Box::new(|a, _| {
                let y = geo().browser_y + a.global::<Studio>().get_files_list_y() - 10.2;
                click(a, geo().browser_x + 242.25 - 12.0, y);
            }),
        ),
        Check(
            "files: the sort menu opens on Recent",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.files.sort_open && s.get_files_sort_open() && s.get_files_sort_index() == 0).then_some(()).ok_or(format!(
                    "open {} index {}",
                    s.get_files_sort_open(),
                    s.get_files_sort_index()
                ))
            }),
        ),
        DoC(
            "files: pick Name in the sort menu",
            Box::new(|a, _| {
                let y = geo().browser_y + a.global::<Studio>().get_files_list_y() + 3.4 + 3.4 + 18.7 * 1.5;
                click(a, geo().browser_x + 242.25 - 15.0, y);
            }),
        ),
        Check(
            "files: sorted by Name, menu closed",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.files.sort_name && !s.get_files_sort_open() && s.get_files_sort() == "Name").then_some(()).ok_or(format!(
                    "sort {:?} open {}",
                    s.get_files_sort(),
                    s.get_files_sort_open()
                ))
            }),
        ),
        DoC(
            "files: open the menu and click outside it",
            Box::new(|a, ctl| {
                ctl.borrow_mut().files_sort_open_menu(true);
                ctl.borrow_mut().update_ui(a);
                click(a, lane_x() + 146.35, track0_y() + 255.5);
            }),
        ),
        Check(
            "files: a click outside closes the menu and keeps Name",
            Box::new(|c, _| {
                (!c.files.sort_open && c.files.sort_name)
                    .then_some(())
                    .ok_or(format!("open {} name {}", c.files.sort_open, c.files.sort_name))
            }),
        ),
        DoC("files: back to Recent", Box::new(|_, ctl| ctl.borrow_mut().files_sort_pick(0))),
        DoC(
            "files: click the folder row",
            Box::new(|a, _| {
                let Some((x, y)) = files_row_xy(a, 0) else { return };
                click(a, x, y);
            }),
        ),
        Check(
            "files: the folder opens to its subfolder and WAV",
            Box::new(|_, a| {
                let m = a.global::<Studio>().get_files();
                let wav = (0..m.row_count()).filter_map(|i| m.row_data(i)).find(|r| r.label == "kick.wav");
                let ok = files_labels(a) == ["kit", "loops", "kick.wav"]
                    && wav.is_some_and(|r| r.depth == 1 && r.detail == "wav")
                    && a.global::<Studio>().get_files_guides().row_count() == 1;
                ok.then_some(()).ok_or(format!("{:?}", files_labels(a)))
            }),
        ),
        DoC(
            "files: click kick.wav to preview it",
            Box::new(|a, _| {
                let Some(i) = files_row_of(a, "kick.wav") else { return };
                let Some((x, y)) = files_row_xy(a, i) else { return };
                click(a, x, y);
            }),
        ),
        Check(
            "files: kick.wav loads into the preview bar and plays",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let au = &c.files.audition;
                let m = s.get_files();
                let row = (0..m.row_count()).filter_map(|i| m.row_data(i)).find(|r| r.label == "kick.wav");
                let ok = au.path.as_ref().is_some_and(|p| p.ends_with("kick.wav"))
                    && au.asset.is_some()
                    && au.playing
                    && s.get_preview_active()
                    && s.get_preview_playing()
                    && row.as_ref().is_some_and(|r| r.detail == "Playing");
                ok.then_some(()).ok_or(format!(
                    "{:?} asset {:?} playing {} detail {:?}",
                    au.path,
                    au.asset,
                    au.playing,
                    row.map(|r| r.detail)
                ))
            }),
        ),
        DoC(
            "files: pause the preview and solo it",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.audition_toggle();
                c.audition_solo();
            }),
        ),
        Check(
            "files: paused and soloed; the row shows its type again",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                let m = s.get_files();
                let row = (0..m.row_count()).filter_map(|i| m.row_data(i)).find(|r| r.label == "kick.wav");
                let ok = !c.files.audition.playing
                    && !s.get_preview_playing()
                    && s.get_preview_solo()
                    && row.as_ref().is_some_and(|r| r.detail == "wav");
                ok.then_some(()).ok_or(format!(
                    "playing {} solo {} detail {:?}",
                    c.files.audition.playing,
                    s.get_preview_solo(),
                    row.map(|r| r.detail)
                ))
            }),
        ),
        DoC("files: solo off", Box::new(|_, ctl| ctl.borrow_mut().audition_solo())),
        Do("files: Back (chevron)", Box::new(|a| click(a, geo().browser_x + 224.5, geo().browser_y + 13.0))),
        Check(
            "files: Back returns to Projects with Forward enabled",
            Box::new(|c, a| {
                (c.files.section == SECTION_FILES && c.files.tab == TAB_PROJECTS && a.global::<Studio>().get_browser_can_forward())
                    .then_some(())
                    .ok_or(format!("section {} tab {}", c.files.section, c.files.tab))
            }),
        ),
        Do("files: Back again", Box::new(|a| click(a, geo().browser_x + 224.5, geo().browser_y + 13.0))),
        Check(
            "files: Back reaches Devices",
            Box::new(|c, a| {
                (c.files.section == SECTION_DEVICES && a.global::<Studio>().get_browser_section() == SECTION_DEVICES as i32)
                    .then_some(())
                    .ok_or(format!("section {}", c.files.section))
            }),
        ),
        DoC(
            "files: Forward, then the Devices › Effects sub-tab",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.browser_forward();
                c.browser_tab(1);
            }),
        ),
        Check(
            "files: a new location drops the Forward entries",
            Box::new(|c, a| {
                let s = a.global::<Studio>();
                (c.files.section == SECTION_DEVICES && c.devices.tab == 1 && !s.get_browser_can_forward() && s.get_browser_can_back())
                    .then_some(())
                    .ok_or(format!("section {} tab {}", c.files.section, c.devices.tab))
            }),
        ),
        DoC(
            "files: Folders again, search \"KICK\"",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.browser_tab(0);
                c.files_tab(TAB_FOLDERS);
                c.browser_search("KICK");
            }),
        ),
        Check(
            "files: search keeps the folder and its match only",
            Box::new(|c, a| {
                let shown = a.global::<Studio>().get_browser_search();
                let ok = files_labels(a) == ["kit", "kick.wav"] && shown == "KICK" && c.files.search == "KICK";
                ok.then_some(()).ok_or(format!("{:?} field {shown:?} devices {:?}", files_labels(a), c.devices.search))
            }),
        ),
        DoC(
            "files: clear the search; double-click kick.wav",
            Box::new(|a, ctl| {
                ctl.borrow_mut().browser_search("");
                ctl.borrow_mut().update_ui(a);
                let Some(i) = files_row_of(a, "kick.wav") else { return };
                let Some((x, y)) = files_row_xy(a, i) else { return };
                double_click(a, x, y);
            }),
        ),
        Check(
            "files: the WAV lands on a new audio track",
            Box::new(move |c, _| {
                let p = c.project();
                let last = p.tracks.last();
                let ok = p.tracks.len() == t2.get() + 1
                    && last.is_some_and(|t| t.kind == TrackKind::Audio && t.clips.first().is_some_and(|k| k.name == "kick"));
                ok.then_some(()).ok_or(format!("{} tracks (was {})", p.tracks.len(), t2.get()))
            }),
        ),
        DoC(
            "files: undo; save the project into the projects folder; open Projects",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                let dir = c.files.projects_dir.clone().unwrap_or_default().join("Song.dsproj");
                c.save_to(&dir);
                c.files_tab(TAB_PROJECTS);
            }),
        ),
        Check(
            "files: the saved project is listed",
            Box::new(|_, a| {
                (files_labels(a) == ["Song"] && a.global::<Studio>().get_files_meta() == "1 project")
                    .then_some(())
                    .ok_or(format!("{:?}", files_labels(a)))
            }),
        ),
        DoC(
            "files: open the project with its chevron",
            Box::new(|a, _| {
                let Some((_, y)) = files_row_xy(a, 0) else { return };
                click(a, geo().browser_x + 10.2 + 4.0, y);
            }),
        ),
        Check(
            "files: the project lists its tracks and MIDI clips",
            Box::new(|_, a| {
                let l = files_labels(a);
                (l.first().map(String::as_str) == Some("Song")
                    && l.contains(&"Tracks".to_string())
                    && files_row_of(a, "Instrument").is_some())
                .then_some(())
                .ok_or(format!("{l:?}"))
            }),
        ),
        DoC(
            "files: double-click the project's Instrument track",
            Box::new(move |a, ctl| {
                t3.set(ctl.borrow().project().tracks.len());
                let Some(i) = files_row_of(a, "Instrument") else { return };
                let Some((x, y)) = files_row_xy(a, i) else { return };
                double_click(a, x, y);
            }),
        ),
        Check(
            "files: the track is added as a new track (one undo step)",
            Box::new(move |c, _| {
                let p = c.project();
                let ok = p.tracks.len() == t4.get() + 1
                    && p.tracks.last().is_some_and(|t| t.kind == TrackKind::Instrument)
                    && c.doc.undo_label() == Some("Add Track");
                ok.then_some(()).ok_or(format!("{} tracks, undo {:?}", p.tracks.len(), c.doc.undo_label()))
            }),
        ),
        DoC(
            "files: undo; back to Devices; forget the folder",
            Box::new(move |_, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                let _ = c.engine.preview_stop();
                c.files.audition.playing = false;
                c.settings.prefs.browser_folders.clear();
                c.browser_section(SECTION_DEVICES);
                c.project_dir = None;
                let _ = std::fs::remove_dir_all(&root);
            }),
        ),
    ]
}

/// Rename the project from the title bar (roadmap G10): an unsaved project keeps the name for
/// its first save; a saved one's folder is renamed on disk with Open Recent following; a name
/// that is taken or can't name a folder is refused with a message and changes nothing.
pub(super) fn rename_project_steps() -> Vec<Step> {
    use Step::*;
    fn dir() -> std::path::PathBuf {
        run_dir().join("rename-project")
    }
    fn title_xy() -> (f32, f32) {
        (win().0 / 2.0, 20.0)
    }
    vec![
        DoC(
            "rename project: start a fresh unsaved project",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.replace_project(dstudio_core::Project::default());
                c.project_dir = None;
                let _ = std::fs::remove_dir_all(dir());
                std::fs::create_dir_all(dir()).unwrap();
            }),
        ),
        Do(
            "rename project: click the title",
            Box::new(|a| {
                let (x, y) = title_xy();
                click(a, x, y);
            }),
        ),
        Check(
            "rename project: the title is a field with the keyboard",
            Box::new(|_, a| a.global::<Studio>().get_title_focused().then_some(()).ok_or("no field".into())),
        ),
        Do(
            "rename project: type Night Drive, Return",
            Box::new(|a| {
                key(a, "a", true, false);
                type_text(a, "Night Drive");
                key(a, Key::Return, false, false);
            }),
        ),
        Check(
            "rename project: the unsaved project is named Night Drive, no folder made",
            Box::new(|c, a| {
                let ok = c.project().name == "Night Drive" && c.project_dir.is_none() && !a.global::<Studio>().get_title_focused();
                ok.then_some(()).ok_or(format!("name {:?} dir {:?}", c.project().name, c.project_dir))
            }),
        ),
        DoC(
            "rename project: save it as First.dsproj, rename it to Second",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                c.save_to(&dir().join("First.dsproj"));
                c.rename_project("Second");
            }),
        ),
        Check(
            "rename project: the folder is Second.dsproj on disk, the project opens there and is in Open Recent",
            Box::new(|c, a| {
                let new = dir().join("Second.dsproj");
                let ok = new.join("project.json").exists()
                    && !dir().join("First.dsproj").exists()
                    && c.project_dir.as_deref() == Some(new.as_path())
                    && a.global::<Studio>().get_project_name() == "Second"
                    && c.settings.prefs.recent_projects.first().is_some_and(|p| p.ends_with("Second.dsproj"))
                    && !c.settings.prefs.recent_projects.iter().any(|p| p.ends_with("First.dsproj"));
                ok.then_some(()).ok_or(format!("dir {:?} recent {:?}", c.project_dir, c.settings.prefs.recent_projects.first()))
            }),
        ),
        DoC(
            "rename project: try a name that is taken, then one with a slash",
            Box::new(|_, ctl| {
                std::fs::create_dir_all(dir().join("Taken.dsproj")).unwrap();
                let mut c = ctl.borrow_mut();
                c.rename_project("Taken");
                c.rename_project("a/b");
            }),
        ),
        Check(
            "rename project: both refused with a reason, the project still Second",
            Box::new(|c, _| {
                let ok = c.project_dir.as_deref() == Some(dir().join("Second.dsproj").as_path())
                    && c.status_message().is_some_and(|m| m.starts_with("Can't rename the project"));
                ok.then_some(()).ok_or(format!("dir {:?} status {:?}", c.project_dir, c.status_message()))
            }),
        ),
        DoC(
            "rename project: back to an unsaved project, remove the folder",
            Box::new(|_, ctl| {
                let mut c = ctl.borrow_mut();
                let recent: Vec<String> =
                    c.settings.prefs.recent_projects.iter().filter(|p| !p.contains("rename-project")).cloned().collect();
                c.settings.prefs.recent_projects = recent;
                c.settings.prefs.recent_resolved.clear();
                c.replace_project(dstudio_core::Project::default());
                c.project_dir = None;
                let _ = std::fs::remove_dir_all(dir());
            }),
        ),
    ]
}

/// Browser drag and drop and double-click, driven with real pointer events: a sample dragged
/// onto a track, below the tracks and onto a sampler; an instrument double-clicked with no
/// instrument track selected, dragged onto an instrument track and below the tracks.
pub(super) fn browser_drop_steps() -> Vec<Step> {
    use crate::files::{SECTION_DEVICES, TAB_FOLDERS};
    use Step::*;
    let root = run_dir().join("drop");
    let (r1, r2) = (root.clone(), root.clone());
    let count = Rc::new(Cell::new(0usize));
    let (n0, n1, n2, n3, n4, n5, n6) =
        (count.clone(), count.clone(), count.clone(), count.clone(), count.clone(), count.clone(), count.clone());
    let ghost_x = Rc::new(Cell::new(0f32));
    let (g0, g1, g2) = (ghost_x.clone(), ghost_x.clone(), ghost_x);
    // Drag browser row (x, y) to the centre of a window rectangle the controller computes.
    fn drag_to(a: &AppWindow, from: Option<(f32, f32)>, to: Option<(f32, f32, f32, f32)>) {
        let (Some((x0, y0)), Some((x, y, w, h))) = (from, to) else { return };
        drag(a, x0, y0, x + w.min(160.0) / 2.0, y + h.min(40.0) / 2.0);
    }
    fn kick_row(a: &AppWindow) -> Option<(f32, f32)> {
        files_row_xy(a, files_row_of(a, "kick.wav")?)
    }
    fn undo_to(ctl: &Ctl, n: usize) {
        let mut c = ctl.borrow_mut();
        while c.project().tracks.len() > n && c.doc.undo_label().is_some() {
            c.undo();
        }
    }
    vec![
        Do("drop: Escape (close menus)", Box::new(|a| key(a, Key::Escape, false, false))),
        DoC(
            "drop: a sample folder in Files › Folders, opened; select the audio track",
            Box::new(move |a, ctl| {
                let _ = std::fs::remove_dir_all(&r1);
                let _ = std::fs::create_dir_all(&r1);
                let _ = crate::wavgen::write_wav(&r1.join("kick.wav"), 48_000, 1, &crate::wavgen::sine_bursts(48_000));
                let mut c = ctl.borrow_mut();
                c.settings.prefs.browser_folders.clear();
                c.files_add_folder(&r1);
                c.browser_section(crate::files::SECTION_FILES);
                c.files_tab(TAB_FOLDERS);
                c.set_bottom_tab(BottomTab::Devices);
                if let Some(i) = track_of(&c, TrackKind::Audio) {
                    let t = c.project().tracks[i].id;
                    c.select_track(t);
                }
                n0.set(c.project().tracks.len());
                c.update_ui(a);
            }),
        ),
        Do(
            "drop: click the folder row to open it",
            Box::new(|a| {
                if let Some((x, y)) = files_row_xy(a, 0) {
                    click(a, x, y);
                }
            }),
        ),
        DoC(
            "drop: press kick.wav and move it over the audio track's lane at beat 8 (held)",
            Box::new(move |a, ctl| {
                let to = {
                    let c = ctl.borrow();
                    let y = track_of(&c, TrackKind::Audio).and_then(|i| c.track_rect(c.project().tracks[i].id)).map(|r| r.1 + r.3 / 2.0);
                    y.map(|y| (c.layout().lanes_x() + c.view.x_of(8.0) + 1.0, y))
                };
                let (Some((x0, y0)), Some((x, y))) = (kick_row(a), to) else { return };
                g0.set(x - 1.0);
                press(a, x0, y0);
                for i in 1..=12 {
                    let t = i as f32 / 12.0;
                    dispatch(
                        a.window(),
                        WindowEvent::PointerMoved { position: LogicalPosition::new(x0 + (x - x0) * t, y0 + (y - y0) * t) },
                    );
                }
                ctl.borrow_mut().update_ui(a);
            }),
        ),
        Check(
            "drop: a clip preview in the track's colour starts at beat 8, under the pointer",
            Box::new(move |c, a| {
                let s = a.global::<Studio>();
                let t = track_of(c, TrackKind::Audio).map(|i| c.project().tracks[i].color);
                let want = t.map(|t| crate::controller::slint_color(crate::controller::track_color(t)));
                let ok = s.get_dnd_active()
                    && s.get_dnd_clip_visible()
                    && approx(s.get_dnd_clip_x(), g1.get(), 0.5)
                    && want == Some(s.get_dnd_clip_color());
                ok.then_some(()).ok_or(format!("visible {} x {} (want {})", s.get_dnd_clip_visible(), s.get_dnd_clip_x(), g1.get()))
            }),
        ),
        DoC(
            "drop: let go",
            Box::new(move |a, ctl| {
                let y = {
                    let c = ctl.borrow();
                    track_of(&c, TrackKind::Audio).and_then(|i| c.track_rect(c.project().tracks[i].id)).map(|r| r.1 + r.3 / 2.0)
                };
                if let Some(y) = y {
                    release(a, g2.get() + 1.0, y);
                }
            }),
        ),
        Check(
            "drop: the sample lands on that track at beat 8, where the preview was (no new track)",
            Box::new(move |c, a| {
                let p = c.project();
                let t = track_of(c, TrackKind::Audio).map(|i| &p.tracks[i]);
                let start = t.and_then(|t| t.clips.iter().find(|k| k.name == "kick")).map(|k| k.start);
                let ok = p.tracks.len() == n1.get() && start == Some(8 * PPQ) && !a.global::<Studio>().get_dnd_active();
                ok.then_some(()).ok_or(format!("{} tracks (was {}), start {start:?} (want {})", p.tracks.len(), n1.get(), 8 * PPQ))
            }),
        ),
        DoC(
            "drop: undo; drag kick.wav below the last track",
            Box::new(|a, ctl| {
                ctl.borrow_mut().undo();
                ctl.borrow_mut().update_ui(a);
                let to = ctl.borrow().new_track_rect();
                drag_to(a, kick_row(a), to);
            }),
        ),
        Check(
            "drop: below the tracks, the sample gets a new audio track",
            Box::new(move |c, _| {
                let p = c.project();
                let ok = p.tracks.len() == n2.get() + 1
                    && p.tracks.iter().rev().find(|t| t.kind == TrackKind::Audio).is_some_and(|t| t.clips.iter().any(|k| k.name == "kick"));
                ok.then_some(()).ok_or(format!("{} tracks (was {})", p.tracks.len(), n2.get()))
            }),
        ),
        DoC(
            "drop: undo; a new Sampler track; drag kick.wav onto the Devices panel",
            Box::new(move |a, ctl| {
                undo_to(ctl, n3.get());
                ctl.borrow_mut().add_item_as_new_track(&crate::devices::Item::Builtin(&dstudio_core::builtin::sampler::SAMPLER));
                ctl.borrow_mut().update_ui(a);
                let to = ctl.borrow().sampler_drop_rect();
                drag_to(a, kick_row(a), to);
            }),
        ),
        Check(
            "drop: the sample loads into the sampler",
            Box::new(|c, _| {
                let d = c
                    .selected_sampler()
                    .and_then(|id| c.project().tracks.iter().find_map(|t| t.instrument_plugin.as_ref().filter(|d| d.id == id)));
                let ok = d.is_some_and(|d| d.sample(0).is_some());
                ok.then_some(()).ok_or(format!("sampler {:?}, undo {:?}", d.map(|d| d.id), c.doc.undo_label()))
            }),
        ),
        DoC(
            "drop: undo both; select the audio track; Devices › Instruments, search Sampler",
            Box::new(move |a, ctl| {
                undo_to(ctl, n4.get());
                let mut c = ctl.borrow_mut();
                if let Some(i) = track_of(&c, TrackKind::Audio) {
                    let t = c.project().tracks[i].id;
                    c.select_track(t);
                }
                c.browser_section(SECTION_DEVICES);
                c.browser_tab(0);
                c.browser_search("Sampler");
                c.update_ui(a);
            }),
        ),
        Do(
            "drop: double-click Sampler with the audio track selected",
            Box::new(|a| {
                if let Some(i) = tree_row_of(a, "Sampler") {
                    let (x, y) = tree_row_xy(a, i);
                    double_click(a, x, y);
                }
            }),
        ),
        Check(
            "drop: a new instrument track named Sampler plays it (one undo step)",
            Box::new(move |c, _| {
                let p = c.project();
                let last = p.tracks.iter().rev().find(|t| t.kind == TrackKind::Instrument);
                let ok = p.tracks.len() == n5.get() + 1
                    && last.is_some_and(|t| t.name == "Sampler" && c.selected_track == Some(t.id))
                    && c.selected_sampler().is_some()
                    && c.doc.undo_label() == Some("Add Instrument Track");
                ok.then_some(()).ok_or(format!("{} tracks (was {}), undo {:?}", p.tracks.len(), n5.get(), c.doc.undo_label()))
            }),
        ),
        DoC(
            "drop: undo; drag Sampler onto the instrument track's lane",
            Box::new(|a, ctl| {
                ctl.borrow_mut().undo();
                ctl.borrow_mut().update_ui(a);
                let to = {
                    let c = ctl.borrow();
                    track_of(&c, TrackKind::Instrument).and_then(|i| c.track_rect(c.project().tracks[i].id))
                };
                drag_to(a, tree_row_of(a, "Sampler").map(|i| tree_row_xy(a, i)), to);
            }),
        ),
        Check(
            "drop: the instrument track's instrument is replaced by the Sampler",
            Box::new(move |c, _| {
                let p = c.project();
                let t = track_of(c, TrackKind::Instrument).map(|i| &p.tracks[i]);
                let ok =
                    p.tracks.len() == n6.get() && t.and_then(|t| t.instrument_plugin.as_ref()).is_some_and(|d| d.plugin.name == "Sampler");
                ok.then_some(()).ok_or(format!("{} tracks, undo {:?}", p.tracks.len(), c.doc.undo_label()))
            }),
        ),
        DoC(
            "drop: undo; drag Sampler below the last track",
            Box::new(|a, ctl| {
                ctl.borrow_mut().undo();
                ctl.borrow_mut().update_ui(a);
                let to = ctl.borrow().new_track_rect();
                drag_to(a, tree_row_of(a, "Sampler").map(|i| tree_row_xy(a, i)), to);
            }),
        ),
        Check(
            "drop: below the tracks, the instrument gets a new instrument track",
            Box::new(move |c, _| {
                let p = c.project();
                let last = p.tracks.last();
                let ok = p.tracks.len() == count.get() + 1
                    && last.is_some_and(|t| t.kind == TrackKind::Instrument && t.name == "Sampler")
                    && c.selected_sampler().is_some();
                ok.then_some(()).ok_or(format!("{} tracks (was {})", p.tracks.len(), count.get()))
            }),
        ),
        DoC(
            "drop: undo; clear the search; forget the folder",
            Box::new(move |a, ctl| {
                let mut c = ctl.borrow_mut();
                c.undo();
                c.browser_search("");
                let _ = c.engine.preview_stop();
                c.files.audition.playing = false;
                c.settings.prefs.browser_folders.clear();
                c.browser_section(SECTION_DEVICES);
                c.update_ui(a);
                let _ = std::fs::remove_dir_all(&r2);
            }),
        ),
    ]
}

/// File › Import Ableton Live Set…: a set written by our own exporter (a warped audio clip on a
/// generated WAV, a MIDI clip) replaces the project after the unsaved-changes prompt.
pub(super) fn live_import_steps() -> Vec<Step> {
    use crate::live::set::{LiveSet, SetAudioClip, SetContent, SetMidiClip, SetNote, SetTrack};
    use Step::*;
    let dir = || run_dir().join("live");
    vec![
        DoC(
            "live import: write a set and its sample, then File › Import Ableton Live Set…",
            Box::new(move |_, ctl| {
                let d = dir();
                let _ = std::fs::remove_dir_all(&d);
                std::fs::create_dir_all(d.join("Samples")).unwrap();
                let wav = d.join("Samples/loop.wav");
                let samples: Vec<f32> =
                    (0..48_000 * 4).map(|i| 0.3 * (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin()).collect();
                crate::wavgen::write_wav(&wav, 48_000, 1, &samples).unwrap();
                let set = LiveSet {
                    bpm: 100.0,
                    tempo: Vec::new(),
                    numerator: 4,
                    denominator: 4,
                    loop_on: false,
                    loop_start: 0.0,
                    loop_length: 16.0,
                    returns: Vec::new(),
                    tracks: vec![
                        SetTrack {
                            name: "Loop".into(),
                            color: 3,
                            on: true,
                            volume: 0.5,
                            pan: 0.0,
                            sends: Vec::new(),
                            sends_only: false,
                            content: SetContent::Audio(vec![SetAudioClip {
                                name: "loop".into(),
                                start: 4.0,
                                length: 4.0,
                                relative_path: "Samples/loop.wav".into(),
                                absolute_path: wav.display().to_string(),
                                file_size: std::fs::metadata(&wav).map_or(0, |m| m.len()),
                                frames: 192_000,
                                sample_rate: 48_000,
                                markers: vec![(0.0, 0.0), (1.0, 2.0), (3.0, 4.0)],
                            }]),
                            devices: Vec::new(),
                        },
                        SetTrack {
                            name: "Keys".into(),
                            color: 9,
                            on: true,
                            volume: 1.0,
                            pan: 0.0,
                            sends: Vec::new(),
                            sends_only: false,
                            content: SetContent::Midi(vec![SetMidiClip {
                                name: "keys".into(),
                                start: 0.0,
                                length: 4.0,
                                notes: vec![SetNote { pitch: 60, time: 0.0, duration: 1.0, velocity: 100, muted: false }],
                            }]),
                            devices: Vec::new(),
                        },
                    ],
                };
                let kick = d.join("Samples/kick.wav");
                let hit: Vec<f32> = (0..4_800).map(|i| 0.5 * (1.0 - i as f32 / 4_800.0)).collect();
                crate::wavgen::write_wav(&kick, 48_000, 1, &hit).unwrap();
                let rack = format!(
                    r#"<Devices><DrumGroupDevice Id="0"><Branches><DrumBranch Id="0"><BranchInfo><ReceivingNote Value="92" /></BranchInfo><DeviceChain><MidiToAudioDeviceChain><Devices><OriginalSimpler Id="0"><Player><MultiSampleMap><SampleParts><MultiSamplePart Id="0"><SampleRef><FileRef><RelativePathType Value="3" /><RelativePath Value="Samples/kick.wav" /><Path Value="{}" /></FileRef><DefaultDuration Value="4800" /></SampleRef></MultiSamplePart></SampleParts></MultiSampleMap></Player><Globals><PlaybackMode Value="1" /></Globals></OriginalSimpler></Devices></MidiToAudioDeviceChain></DeviceChain></DrumBranch></Branches></DrumGroupDevice></Devices>"#,
                    kick.display()
                );
                let xml = crate::live::set::to_xml(&set);
                let at = xml.find("<MidiTrack").unwrap();
                let at = at + xml[at..].find("<Devices />").unwrap();
                let xml = format!("{}{rack}{}", &xml[..at], &xml[at + "<Devices />".len()..]);
                let fx = r#"<Devices><PluginDevice Id="0"><PluginDesc><Vst3PluginInfo Id="0"><Name Value="Missing FX" /><Uid><Fields.0 Value="1" /><Fields.1 Value="2" /><Fields.2 Value="3" /><Fields.3 Value="4" /></Uid><DeviceType Value="2" /></Vst3PluginInfo></PluginDesc></PluginDevice></Devices>"#;
                let at = xml.find("<AudioTrack").unwrap();
                let at = at + xml[at..].find("<Devices />").unwrap();
                let xml = format!("{}{fx}{}", &xml[..at], &xml[at + "<Devices />".len()..]);
                let als = d.join("Imported Set.als");
                std::fs::write(&als, crate::live::set::gzip(&xml).unwrap()).unwrap();
                ctl.borrow_mut().import_live_set_request(als);
            }),
        ),
        Check(
            "live import: unsaved changes are asked about first",
            Box::new(|c, a| {
                (c.unsaved_open && c.pending_import.is_some() && a.global::<Studio>().get_unsaved_open()).then_some(()).ok_or(format!(
                    "prompt {} pending {}",
                    c.unsaved_open,
                    c.pending_import.is_some()
                ))
            }),
        ),
        Do("live import: Don't Save", Box::new(|a| a.global::<Studio>().invoke_unsaved_dont_save())),
        Check(
            "live import: the set replaced the project (tempo, tracks, warped clip with its markers and sample loaded, MIDI notes, Drum Rack pad with its sample loaded, a plugin that isn't installed as a placeholder)",
            Box::new(move |c, _| {
                let p = c.project();
                let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
                let clip = p.tracks.first().and_then(|t| t.clips.first()).ok_or(format!("tracks {names:?}"))?;
                let markers: Vec<(u64, f64)> = clip.warp.markers.iter().map(|m| (m.source, m.beat)).collect();
                let notes = p.tracks.get(1).map_or(0, |t| t.midi_clips.iter().map(|m| m.notes.len()).sum::<usize>());
                let pad = p
                    .tracks
                    .get(1)
                    .and_then(|t| t.instrument_plugin.as_ref())
                    .filter(|d| d.plugin.id == "drum-rack")
                    .and_then(|d| d.samples.first())
                    .map(|s| (s.slot, s.name.clone(), c.asset_map.contains_key(&s.asset)));
                let errors = c.engine.plugin_load_errors();
                let fx: Vec<(&str, bool)> = p.tracks.first().map_or(Vec::new(), |t| {
                    t.devices.iter().map(|d| (d.plugin.name.as_str(), errors.iter().any(|e| e.0 == d.id))).collect()
                });
                let ok = p.name == "Imported Set"
                    && p.transport.bpm == 100.0
                    && names == ["Loop", "Keys"]
                    && p.tracks[1].kind == TrackKind::Instrument
                    && clip.warp.enabled
                    && markers == [(0, 0.0), (48_000, 2.0), (144_000, 4.0)]
                    && clip.start == 4 * PPQ
                    && c.asset_map.contains_key(&clip.asset)
                    && notes == 1
                    && pad == Some((0, "kick".into(), true))
                    && fx == [("Missing FX", true)]
                    && !c.unsaved_open
                    && c.project_dir.is_none();
                let _ = std::fs::remove_dir_all(dir());
                ok.then_some(()).ok_or(format!(
                    "{} {} {names:?} {markers:?} start {} loaded {} notes {notes} pad {pad:?} fx {fx:?}",
                    p.name,
                    p.transport.bpm,
                    clip.start,
                    c.asset_map.contains_key(&clip.asset)
                ))
            }),
        ),
    ]
}

/// Export › Project with Effects › Convert to Live devices (spec 019): a track whose only effect is
/// a Compressor gets a Live Compressor and a render without compression.
pub(super) fn live_convert_steps() -> Vec<Step> {
    use Step::*;
    thread_local! {
        static TRACK: Cell<u64> = const { Cell::new(0) };
        static START: Cell<usize> = const { Cell::new(0) };
    }
    vec![
        DoC(
            "convert: a Compressor on a track with clips and no other effect, export a Project with Convert to Live devices",
            Box::new(|a, ctl| {
                key(a, Key::Escape, false, false);
                let mut c = ctl.borrow_mut();
                START.set(c.doc.history_labels().len());
                let pick = c
                    .project()
                    .tracks
                    .iter()
                    .find(|t| {
                        !t.is_return()
                            && (!t.clips.is_empty() || !t.midi_clips.is_empty())
                            && t.devices.is_empty()
                            && t.automation.is_empty()
                    })
                    .map(|t| t.id);
                let Some(t) = pick else { return };
                TRACK.set(t.0);
                let comp = dstudio_core::builtin::find("compressor").expect("compressor");
                c.add_item_to_track(&crate::devices::Item::Builtin(comp), t, None);
                let id = c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id);
                if let Some(id) = id {
                    c.execute(dstudio_core::Command::SetDeviceParam { device: id, param: "threshold".into(), value: -30.0 });
                }
                c.export_open();
                c.export_pick_recipe(2);
                c.export_toggle_menu(crate::dialogs::ExportMenu::Effects);
                c.export_pick(1);
                c.export.dir = run_dir().join("convert");
                c.export.name = "conv".into();
                c.export_run();
            }),
        ),
        Check(
            "convert: the set has a Live Compressor at -30 dB on that track, the notes list it, the set passes its check",
            Box::new(|c, _| {
                let t = c.project().track(dstudio_core::TrackId(TRACK.get())).ok_or("no track with clips and no effects")?;
                let folder = c.export.dir.join("conv Project");
                let gz = std::fs::read(folder.join("conv.als")).map_err(|e| format!("conv.als: {e}"))?;
                let mut xml = String::new();
                std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&gz[..]), &mut xml).map_err(|e| e.to_string())?;
                crate::live::set::validate(&xml, Some(&folder))?;
                let notes = std::fs::read_to_string(folder.join("Device Export Notes.txt")).unwrap_or_default();
                let at = xml.find("<Compressor2 Id=").ok_or("no Compressor in the set")?;
                let threshold = xml[at..]
                    .find("<Threshold>")
                    .map(|i| &xml[at + i..])
                    .and_then(|x| x.split("Manual Value=\"").nth(1))
                    .and_then(|x| x.split('"').next());
                let want = format!("{}", 10f64.powf(-30.0 / 20.0));
                let _ = std::fs::remove_dir_all(&c.export.dir);
                (threshold.is_some_and(|v| v.parse::<f64>().is_ok_and(|v| (v - want.parse::<f64>().unwrap()).abs() < 1e-6))
                    && notes.contains(&format!("{} (Compressor)", t.name)))
                .then_some(())
                .ok_or(format!("threshold {threshold:?}, notes: {notes}"))
            }),
        ),
        DoC(
            "convert: back to Render, undo the Compressor",
            Box::new(|_, ctl| {
                ctl.borrow_mut().export.convert_fx = false;
                while ctl.borrow().doc.history_labels().len() > START.get() {
                    crate::run_action(ctl, "edit.undo");
                }
            }),
        ),
    ]
}
