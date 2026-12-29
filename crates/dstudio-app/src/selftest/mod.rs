//! `--self-test`: drives the real UI input path with synthetic Slint window
//! events (pointer + keyboard → TouchArea/FocusScope → callbacks → Commands)
//! and checks the resulting `Document` / engine state. Does not touch the
//! system cursor or keyboard. Click targets are offsets from the live panel positions
//! (AppWindow.anchors) or from positions the controller reports, in window units.

mod asks;
mod assistant;
mod automation;
mod builtin_devices;
mod clip_render;
mod clips;
mod devices;
mod files;
mod follow;
mod harness;
mod instruments;
mod mixer;
mod modulation;
mod new_effects;
mod note_effects;
mod patterns;
mod piano_roll;
mod plugin_outputs;
mod recording;
mod settings;
mod setup;
mod shortcuts;
mod song_rows;
mod timeline;
mod tracks;
mod window;

use crate::AppWindow;
use asks::ask_steps;
use assistant::{api_key_steps, ask_clip_steps, assistant_chat_steps, assistant_full_steps, smart_fill_steps, walkthrough_steps};
use automation::{automation_lane_steps, automation_steps, tempo_steps};
use builtin_devices::{
    analyzer_device_steps, builtin_device_steps, builtin_each_steps, custom_view_steps, dynamics_device_steps, field_device_steps,
    limiter_family_steps, modulation_device_steps, restoration_device_steps, time_fx_steps,
};
use clip_render::{bounce_in_place_steps, clip_render_plugin_steps, clip_render_steps};
use clips::{clip_fade_steps, clip_menu_steps, clip_selection_steps};
use devices::{
    add_search_steps, default_instrument_steps, devminimap_steps, effect_select_steps, platform_device_steps, plugin_folder_steps,
};
use files::{browser_drop_steps, files_steps, live_convert_steps, live_import_steps, rename_project_steps};
use follow::follow_steps;
use harness::{APP, Ctl, Step, lanes_to_top};
use instruments::{sampler_steps, synth_steps};
use mixer::{master_steps, return_send_steps, returns_steps, strip_steps};
use modulation::modulation_steps;
use new_effects::new_effect_steps;
use note_effects::note_effect_steps;
use patterns::{pattern_library_steps, step_sequencer_steps};
use piano_roll::{key_change_steps, midi_steps, note_redraw_steps, velocity_lane_steps};
use plugin_outputs::plugin_output_steps;
use recording::{header_monitor_steps, recording_offset_steps, recording_steps};
use settings::{downloads_steps, general_settings_steps, privacy_steps, settings_help_steps, settings_search_steps};
use setup::steps;
use shortcuts::{default_key_steps, gesture_steps, held_modifier_steps, more_key_steps, shortcut_page_steps, shortcut_steps};
use slint::ComponentHandle;
use song_rows::song_row_steps;
use std::rc::Rc;
use timeline::{
    minimap_steps, ruler_zoom_steps, section_steps, snap_steps, tool_steps, transport_fields_steps, zoom_fit_steps, zoom_slider_steps,
};
use tracks::{group_steps, track_menu_steps, track_rename_steps};
use window::{chat_dock_steps, menu_bar_steps, splitter_steps, stacked_panel_steps, updates_steps};

/// This run's scratch folder: every file the self-test writes (exports, saved projects, WAVs,
/// recordings, clip renders, its plugin cache) lives under it, so runs that overlap on one
/// machine never share a path. Created on first use; removed when every check passes.
pub fn run_dir() -> &'static std::path::Path {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let base = std::env::temp_dir();
        (0..1000)
            .map(|n| base.join(format!("dstudio-selftest-{}-{n}", std::process::id())))
            .find(|d| std::fs::create_dir(d).is_ok())
            .expect("self-test: cannot create a scratch folder in the temp directory")
    })
}

/// The plugin scan cache the self-tests share between runs (so a run does not rescan every
/// plugin). A run works on its own copy and puts it back atomically when it ends.
pub fn shared_plugin_cache() -> std::path::PathBuf {
    std::env::temp_dir().join("dstudio-selftest-plugin-cache.json")
}

/// The run's copy of the shared plugin cache.
pub fn run_plugin_cache() -> std::path::PathBuf {
    let mine = run_dir().join("plugin-cache.json");
    if !mine.exists() {
        let _ = std::fs::copy(shared_plugin_cache(), &mine);
    }
    mine
}

/// End of a run: the run's plugin cache replaces the shared one (rename, so a run that starts
/// meanwhile reads a whole file), and the scratch folder goes unless a check failed.
fn finish_run(failed: usize) {
    let dir = run_dir();
    let tmp = std::env::temp_dir().join(format!("dstudio-selftest-plugin-cache.json.{}", std::process::id()));
    if std::fs::copy(dir.join("plugin-cache.json"), &tmp).is_ok() && std::fs::rename(&tmp, shared_plugin_cache()).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    if failed == 0 {
        if let Err(e) = std::fs::remove_dir_all(dir) {
            println!("self-test: could not remove the scratch folder {}: {e}", dir.display());
        }
    } else {
        println!("self-test: scratch files kept in {}", dir.display());
    }
}

/// The self-test's sections after the shared setup, in the order the full run takes them, each
/// with its part (`--self-test-part`). A part is a contiguous run of this list, so each section
/// still sees what the sections before it in its part left; a part starts at a section that sets
/// up the state it needs itself (`snap_steps` puts the Auto grid back that the setup pinned).
/// A new section goes where it belongs in the order and takes the part of its neighbours.
const SECTIONS: &[(usize, &str, fn() -> Vec<Step>)] = &[
    // Part 1: the Synth, the piano roll, recording and the built-in devices.
    (1, "synth_steps", synth_steps),
    (1, "midi_steps", midi_steps),
    (1, "recording_steps", recording_steps),
    (1, "platform_device_steps", platform_device_steps),
    (1, "builtin_device_steps", builtin_device_steps),
    (1, "dynamics_device_steps", dynamics_device_steps),
    (1, "modulation_steps", modulation_steps),
    (1, "builtin_each_steps", builtin_each_steps),
    (1, "modulation_device_steps", modulation_device_steps),
    (1, "custom_view_steps", custom_view_steps),
    (1, "limiter_family_steps", limiter_family_steps),
    (1, "restoration_device_steps", restoration_device_steps),
    (1, "analyzer_device_steps", analyzer_device_steps),
    // Part 2: the Sampler, time effects, automation, sequencing, panels, files, clips and rendering.
    (2, "sampler_steps", sampler_steps),
    (2, "time_fx_steps", time_fx_steps),
    (2, "automation_steps", automation_steps),
    (2, "field_device_steps", field_device_steps),
    (2, "step_sequencer_steps", step_sequencer_steps),
    (2, "pattern_library_steps", pattern_library_steps),
    (2, "splitter_steps", splitter_steps),
    (2, "stacked_panel_steps", stacked_panel_steps),
    (2, "chat_dock_steps", chat_dock_steps),
    (2, "files_steps", files_steps),
    (2, "browser_drop_steps", browser_drop_steps),
    (2, "section_steps", section_steps),
    (2, "minimap_steps", minimap_steps),
    (2, "devminimap_steps", devminimap_steps),
    (2, "clip_menu_steps", clip_menu_steps),
    (2, "clip_selection_steps", clip_selection_steps),
    (2, "clip_fade_steps", clip_fade_steps),
    (2, "clip_render_steps", clip_render_steps),
    (2, "bounce_in_place_steps", bounce_in_place_steps),
    (2, "clip_render_plugin_steps", clip_render_plugin_steps),
    (2, "plugin_output_steps", plugin_output_steps),
    (2, "ruler_zoom_steps", ruler_zoom_steps),
    // Part 3: timeline tools, tracks, keys, menus, settings and the assistant.
    (3, "snap_steps", snap_steps),
    (3, "tool_steps", tool_steps),
    (3, "zoom_slider_steps", zoom_slider_steps),
    (3, "transport_fields_steps", transport_fields_steps),
    (3, "tempo_steps", tempo_steps),
    (3, "song_row_steps", song_row_steps),
    (3, "ask_steps", ask_steps),
    (3, "track_rename_steps", track_rename_steps),
    (3, "track_menu_steps", track_menu_steps),
    (3, "group_steps", group_steps),
    (3, "zoom_fit_steps", zoom_fit_steps),
    (3, "key_change_steps", key_change_steps),
    (3, "automation_lane_steps", automation_lane_steps),
    (3, "shortcut_page_steps", shortcut_page_steps),
    (3, "default_key_steps", default_key_steps),
    (3, "more_key_steps", more_key_steps),
    (3, "held_modifier_steps", held_modifier_steps),
    (3, "gesture_steps", gesture_steps),
    (3, "menu_bar_steps", menu_bar_steps),
    (3, "updates_steps", updates_steps),
    (3, "general_settings_steps", general_settings_steps),
    (3, "add_search_steps", add_search_steps),
    (3, "live_import_steps", live_import_steps),
    (3, "strip_steps", strip_steps),
    (3, "returns_steps", returns_steps),
    (3, "return_send_steps", return_send_steps),
    (3, "master_steps", master_steps),
    (3, "note_effect_steps", note_effect_steps),
    (3, "follow_steps", follow_steps),
    (3, "new_effect_steps", new_effect_steps),
    (3, "plugin_folder_steps", plugin_folder_steps),
    (3, "default_instrument_steps", default_instrument_steps),
    (3, "settings_search_steps", settings_search_steps),
    (3, "settings_help_steps", settings_help_steps),
    (3, "privacy_steps", privacy_steps),
    (3, "downloads_steps", downloads_steps),
    (3, "recording_offset_steps", recording_offset_steps),
    (3, "shortcut_steps", shortcut_steps),
    (3, "velocity_lane_steps", velocity_lane_steps),
    (3, "note_redraw_steps", note_redraw_steps),
    (3, "header_monitor_steps", header_monitor_steps),
    (3, "api_key_steps", api_key_steps),
    (3, "live_convert_steps", live_convert_steps),
    (3, "smart_fill_steps", smart_fill_steps),
    (3, "ask_clip_steps", ask_clip_steps),
    (3, "assistant_full_steps", assistant_full_steps),
    (3, "assistant_chat_steps", assistant_chat_steps),
    (3, "walkthrough_steps", walkthrough_steps),
    (3, "rename_project_steps", rename_project_steps),
    (3, "effect_select_steps", effect_select_steps),
];

/// How often the step timer fires: one step per tick.
const STEP_PERIOD: std::time::Duration = std::time::Duration::from_millis(120);

/// The number of parts `--self-test-part` takes (1..=PARTS).
pub const PARTS: usize = 3;

/// Runs the self-test: every section, or with `part` (1..=[PARTS]) the shared setup (the window
/// checks and [steps], which builds the project the other sections work on) and that part's
/// sections only. `height` is the window to test in, 820 pt unless `--window-height` says
/// otherwise (677 is what GitHub's Mac gives). The scripted steps run one per timer tick; the end prints a summary and quits.
pub fn start(app: &AppWindow, ctl: Ctl, part: Option<usize>, height: f32) {
    APP.with(|a| *a.borrow_mut() = Some(app.as_weak()));
    let mut all = steps();
    // Auto snap follows the ruler step (two beats at the default zoom); the sections below that
    // drag clips to beats pin the grid to a beat (1/4), and snap_steps puts Auto back.
    all.insert(
        0,
        Step::DoC(
            "snap: pin the grid to a beat for the drag sections",
            Box::new(|_, ctl| ctl.borrow_mut().snap.grid = Some(crate::timeline::GridSize::Quarter)),
        ),
    );
    eprintln!("self-test: shared setup: {} steps, {} checks", all.len(), all.iter().filter(|s| matches!(s, Step::Check(..))).count());
    let mut sections = 0;
    for &(p, name, f) in SECTIONS {
        if part.is_none_or(|k| k == p) {
            let s = f();
            eprintln!(
                "self-test: section {name} (part {p}): {} steps, {} checks",
                s.len(),
                s.iter().filter(|s| matches!(s, Step::Check(..))).count()
            );
            all.push(lanes_to_top());
            all.extend(s);
            sections += 1;
        }
    }
    if let Some(k) = part {
        eprintln!("self-test: part {k} of {PARTS}: the shared setup and {sections} of {} sections", SECTIONS.len());
    }
    // The checks aim at a 1440×820 pt window. A window opened larger than the screen is shrunk to
    // fit when it is shown (macOS; GitHub's Mac runners have a 1024×768 display), so ask again
    // once it is on screen, and say what we got.
    let ask = move |a: &AppWindow| {
        let s = a.window().size().to_logical(a.window().scale_factor());
        if s.width < 1440.0 || s.height < height {
            a.window().set_size(slint::LogicalSize::new(s.width.max(1440.0), s.height.max(height)));
        }
    };
    all.insert(
        0,
        Step::Do(
            "window: ask for the size again now that it is shown",
            Box::new(move |a| {
                let s = a.window().size().to_logical(a.window().scale_factor());
                eprintln!("self-test: window {}×{} pt at scale {}", s.width, s.height, a.window().scale_factor());
                ask(a);
            }),
        ),
    );
    // The width is what the click targets need (a narrower window squeezes the bottom panels); a
    // shorter window only scrolls the lanes, which the steps handle. GitHub's Mac gives 1440×677.
    // The resize is asynchronous (a window-manager round trip on X11): give it about a second.
    // On GitHub's Mac the first ask is lost now and then, so half-way through ask once more.
    for i in 1..=8 {
        let wait: Box<dyn Fn(&AppWindow)> = if i == 4 { Box::new(ask) } else { Box::new(|_| {}) };
        all.insert(i, Step::Do("window: wait for the resize", wait));
    }
    all.insert(
        9,
        Step::Check(
            "window: at least 1440 pt wide and 600 pt tall, the room the click targets assume",
            Box::new(|_, a| {
                let s = a.window().size().to_logical(a.window().scale_factor());
                (s.width >= 1440.0 && s.height >= 600.0)
                    .then_some(())
                    .ok_or(format!("window {}×{} pt: the screen is too small for the self-test", s.width, s.height))
            }),
        ),
    );
    eprintln!("self-test: {} steps, {} checks", all.len(), all.iter().filter(|s| matches!(s, Step::Check(..))).count());
    let steps = Rc::new(all);
    let idx = Rc::new(std::cell::Cell::new(0usize));
    let fails = Rc::new(std::cell::Cell::new(0usize));
    let skips = Rc::new(std::cell::Cell::new(0usize));
    // A menu shortcut's key (⌘Z) acts from a zero-delay timer (callbacks.rs, on_menu_key). When a
    // step outlasts this timer's period, the next tick is due before that replay and would run
    // first, so a check would see the state before the key. Each step queues a zero-delay timer of
    // its own after its events, and the next step waits until it has fired: it is due no earlier
    // than the replays, and Slint runs all due timers in one go before this one comes round again.
    let settled = Rc::new(std::cell::Cell::new(true));
    let timer = Rc::new(slint::Timer::default());
    let aw = app.as_weak();
    let t2 = timer.clone();
    timer.start(slint::TimerMode::Repeated, STEP_PERIOD, move || {
        let Some(app) = aw.upgrade() else { return };
        if !settled.get() {
            return;
        }
        {
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            if c.pending_jobs > 0 {
                c.poll_jobs();
                return;
            }
            // The whole script makes more undo steps than a project keeps, and once the oldest
            // are dropped the number of steps no longer says how far to undo. Set here because
            // opening a project starts a new document.
            c.doc.max_history = usize::MAX;
        }
        let i = idx.get();
        if i >= steps.len() {
            let n = steps.iter().filter(|s| matches!(s, Step::Check(..))).count() - skips.get();
            let skipped = if skips.get() > 0 { format!(" ({} skipped)", skips.get()) } else { String::new() };
            let fixture = ctl.try_borrow().map(|c| c.devices.catalog.fixture.is_some()).unwrap_or(false);
            let note =
                if fixture { " [plugin catalogue from a TEST fixture: the plugin checks did not exercise the engine scanner]" } else { "" };
            eprintln!(
                "self-test: {} frames waited for the GPU (at most {} in flight)",
                crate::gpu::THROTTLED_FRAMES.load(std::sync::atomic::Ordering::Relaxed),
                crate::gpu::MAX_FRAMES_IN_FLIGHT
            );
            let of_part = part.map(|k| format!(" (part {k} of {PARTS})")).unwrap_or_default();
            println!("self-test: {} / {n} checks passed{of_part}{skipped}{note}", n - fails.get());
            finish_run(fails.get());
            t2.stop();
            let _ = slint::quit_event_loop();
            return;
        }
        match &steps[i] {
            Step::DoC(name, f) => {
                eprintln!("self-test: > {name}");
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(&app);
                }
                f(&app, &ctl);
            }
            Step::Do(name, f) => {
                eprintln!("self-test: > {name}");
                // Push models first, as a rendered frame would: when the window is not
                // presenting frames (occluded/locked screen) the UI would otherwise act
                // on stale view models.
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(&app);
                }
                f(&app);
            }
            Step::Check(name, f) => {
                // Let the frame update readouts first.
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(&app);
                }
                let r = f(&ctl.borrow(), &app);
                match r {
                    Ok(()) => println!("PASS {name}"),
                    // A guarded check that did not run (e.g. needs a plugin window): not counted.
                    Err(e) if e.starts_with("SKIP: ") => {
                        skips.set(skips.get() + 1);
                        println!("SKIP {name}: {}", &e[6..]);
                    }
                    Err(e) => {
                        fails.set(fails.get() + 1);
                        println!("FAIL {name}: {e}");
                    }
                }
            }
        }
        if !matches!(steps[i], Step::Check(..)) {
            settled.set(false);
            let settled = settled.clone();
            slint::Timer::single_shot(std::time::Duration::ZERO, move || settled.set(true));
        }
        idx.set(i + 1);
    });
    // Keep the timer alive for the lifetime of the event loop.
    std::mem::forget(timer);
}

#[cfg(test)]
mod tests {
    use super::{PARTS, SECTIONS};

    /// Each part is one contiguous run of the sections in the full run's order, no part is
    /// empty, and no section is listed twice: the parts together run exactly the full run's
    /// sections, each once, each after the same predecessors within its part.
    #[test]
    fn parts_cover_the_sections_in_order() {
        let parts: Vec<usize> = SECTIONS.iter().map(|s| s.0).collect();
        assert!(parts.windows(2).all(|w| w[0] <= w[1]), "parts out of order: {parts:?}");
        assert_eq!(parts.first(), Some(&1));
        assert_eq!(parts.last(), Some(&PARTS));
        for k in 1..=PARTS {
            assert!(parts.contains(&k), "part {k} has no sections");
        }
        let mut names: Vec<&str> = SECTIONS.iter().map(|s| s.1).collect();
        names.sort_unstable();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "a section is listed twice");
    }
}
