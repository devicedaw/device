//! Device desktop application (milestone 1).
//!
//! Slint shell (FemtoVG on wgpu 30) + our own wgpu timeline renderer
//! (`gpu/`), wired to the real `dstudio_core::Document` and the C++ engine.
//!
//! The command line is in `cli.rs`.

// Drawing and layout code passes geometry, colours and state as plain arguments and keeps
// per-widget closures and tuples inline; splitting those into structs and type aliases
// would add names without making the code clearer.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod api_key;
#[cfg(target_os = "macos")]
mod appmenu;
mod ask;
mod assistant;
mod automation;
mod autosave;
mod callbacks;
mod chord_editor;
mod cli;
mod clip_bench;
mod clip_editor;
mod clip_render;
mod collect;
mod composer;
mod controller;
mod count_in;
mod crash;
mod default_instrument;
mod devices;
mod devices_ui;
mod dialogs;
mod downloads;
mod feedback;
mod files;
mod fit;
mod flatpak;
mod gpu;
mod groups;
mod hear;
mod highlight;
mod keys;
mod live;
mod mcp;
mod midi_export;
mod midi_in;
mod minimap;
mod mixer;
mod mixer_inserts;
mod mp3;
mod peaks;
mod plugin_outputs;
mod pointer;
mod prefs;
mod recording;
mod relink;
mod resample;
mod review_states;
mod routing;
mod sample_rate;
mod sections;
mod selection;
mod selftest;
mod send_to_sampler;
mod settings;
mod settings_search;
mod shortcut_presets;
mod shortcuts;
mod showcase;
mod smart_fill;
mod snap;
mod song_rows;
mod sound_preview;
mod splitters;
mod takes;
mod tempo_lane;
mod text_measure;
mod theme;
mod timeline;
mod tools;
mod tour;
mod track_menu;
mod track_select;
mod transport_fields;
mod typing;
mod ui_helpers;
mod unsaved_media;
mod updates;
mod voice;
mod wavgen;
mod window_buttons;
mod zoom;

use callbacks::LANE_CURSOR;
use cli::parse_args;
use controller::{Controller, ImportTarget};
use dstudio_core::Project;
use dstudio_engine::Engine;
use keys::{app_keymap, app_text_focused, run_action};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

slint::include_modules!();

#[derive(Default)]
struct Series(Vec<f64>);
impl Series {
    fn summary(&self) -> String {
        if self.0.is_empty() {
            return "null".into();
        }
        let mut s = self.0.clone();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let pct = |p: f64| s[((s.len() - 1) as f64 * p).round() as usize];
        let avg = s.iter().sum::<f64>() / s.len() as f64;
        format!(
            "{{\"avg\":{avg:.3},\"p50\":{:.3},\"p95\":{:.3},\"p99\":{:.3},\"max\":{:.3}}}",
            pct(0.5),
            pct(0.95),
            pct(0.99),
            s[s.len() - 1]
        )
    }
}

/// Render-loop state (wgpu renderer + timing), main thread only.
struct Frame {
    renderer: Option<gpu::Renderer>,
    dl: gpu::DrawList,
    /// Piano roll: a second offscreen texture with its own renderer instance.
    pr_renderer: Option<gpu::Renderer>,
    pr_dl: gpu::DrawList,
    pr_visible: bool,
    adapter: String,
    interval: Series,
    ours: Series,
    slint: Series,
    last_before: Option<Instant>,
    slint_start: Option<Instant>,
    ready_frames: u64,
    setup_done: bool,
    shot_taken: bool,
    saved: bool,
    tex: (u32, u32),
    /// --bench-clip-render: 0 before, 1 during, 2 after the render; frames of each phase
    /// (interval, timeline cpu, slint render cpu).
    phase: usize,
    phase_from: u64,
    phases: [[Series; 3]; 3],
    bench: bool,
}

type Ctl = Rc<RefCell<Controller>>;

fn main() {
    let code = match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("device-studio: {e}");
            1
        }
    };
    exit_now(code);
}

/// End the process with `code` once `run` has returned and everything it owns is dropped.
///
/// On Windows a normal exit (returning from `main`, or `std::process::exit`) reported
/// 0x87A instead of our code after any run that had opened the window: something in the
/// graphics stack ends the process with its own code while its DLLs unload, with the wgpu
/// device still alive in Slint's thread-local backend. Nothing of ours is left to run at
/// that point (the project, settings and engine are closed inside `run`), so the process
/// is ended directly, which skips DLL unloading and gives the caller the real result.
#[cfg(windows)]
fn exit_now(code: i32) -> ! {
    use std::io::Write;
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn TerminateProcess(process: *mut std::ffi::c_void, exit_code: u32) -> i32;
    }
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    // SAFETY: both calls take no pointers from us; the pseudo-handle is always valid.
    unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    std::process::exit(code)
}

#[cfg(not(windows))]
fn exit_now(code: i32) -> ! {
    std::process::exit(code)
}

/// AppKit adds Start Dictation, Emoji & Symbols and Enter Full Screen to any Edit and View
/// menus; these menus have none of them. Registered (not saved) defaults.
#[cfg(target_os = "macos")]
fn suppress_appkit_menu_items() {
    use objc2_foundation::{NSDictionary, NSNumber, NSUserDefaults, ns_string};
    let yes = NSNumber::new_bool(true);
    let no = NSNumber::new_bool(false);
    let keys = [
        ns_string!("NSDisabledDictationMenuItem"),
        ns_string!("NSDisabledCharacterPaletteMenuItem"),
        ns_string!("NSFullScreenMenuItemEverywhere"),
    ];
    let values: [&objc2::runtime::AnyObject; 3] = [yes.as_ref(), yes.as_ref(), no.as_ref()];
    let defaults = NSDictionary::from_slices(&keys, &values);
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // `device-studio mcp`: the relay an AI app starts (src/mcp.rs). No window, no audio.
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        exit_now(mcp::run_relay());
    }
    let args = parse_args()?;
    #[cfg(target_os = "macos")]
    suppress_appkit_menu_items();

    // App preferences (Settings › Audio): never read or written by self-tests and
    // `--state` / screenshot runs, so those can never open a real input device.
    let use_prefs = !args.self_test && !args.reference_default && args.screenshot.is_none() && args.exit_after_frames.is_none();
    let prefs_path = if use_prefs { prefs::default_path() } else { None };
    // Crash reports (spec 018): recorded next to the preferences, so never in those runs either.
    let crash_dir = prefs_path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
    if let Some(dir) = &crash_dir {
        crash::install(dir);
        crash::crash_test_from_env();
    }

    // ---- engine ----
    let mut device_error = None;
    let mut saved_prefs = prefs::Preferences::default();
    let mut prefs_error = None;
    if let Some(path) = &prefs_path {
        match prefs::load(path) {
            Ok(Some(p)) => saved_prefs = p,
            // A new user: the assistant starts by showing how things are done.
            Ok(None) => saved_prefs.assistant_point = true,
            Err(e) => prefs_error = Some(format!("Preferences ignored: {e}")),
        }
    }
    let engine = Arc::new(sample_rate::engine_for(&saved_prefs)?);
    if args.audio {
        if let Err(e) = settings::apply_startup_prefs(&engine, &saved_prefs) {
            prefs_error = Some(e);
        }
        if !engine.device_running()
            && let Err(e) = engine.start_device()
        {
            device_error = Some(e.to_string());
        }
    }
    let device_ok = engine.device_running();
    eprintln!(
        "engine: abi {} @ {} Hz, device {}",
        Engine::abi_version(),
        engine.sample_rate(),
        if device_ok { "running" } else { "offline" }
    );

    // ---- Slint backend: our wgpu device + transparent macOS titlebar ----
    let (cfg, adapter) = gpu::make_wgpu_config()?;
    eprintln!("gpu: {adapter}");
    let selector = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("femtovg-wgpu".into()).require_wgpu_30(cfg);
    let offscreen = args.offscreen;
    #[cfg(target_os = "macos")]
    let selector = selector.with_winit_window_attributes_hook(move |attrs| {
        use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;
        let attrs = attrs.with_titlebar_transparent(true).with_fullsize_content_view(true).with_title_hidden(true);
        if offscreen { attrs.with_visible(false).with_active(false) } else { attrs }
    });
    #[cfg(not(target_os = "macos"))]
    let selector = selector.with_winit_window_attributes_hook(move |attrs| {
        let attrs = attrs.with_theme(Some(slint::winit_030::winit::window::Theme::Dark));
        if offscreen { attrs.with_visible(false).with_active(false) } else { attrs }
    });
    selector.select()?;
    // Linux desktops match the window to its desktop entry by this id: the Flatpak's app id
    // (io.github.devicedaw.Device.desktop) or the .tar.gz's device-studio.desktop.
    #[cfg(target_os = "linux")]
    slint::set_xdg_app_id(flatpak::app_id().unwrap_or_else(|| "device-studio".into()))?;

    let app = AppWindow::new()?;

    let ctl: Ctl = Rc::new(RefCell::new(Controller::new(engine, Project::default())));
    // Interface zoom: --zoom, else the saved level, else 100 %. Self-tests keep the
    // design units (85 %) so their scripted geometry is unchanged.
    let zoom_percent = args.zoom.unwrap_or(if args.self_test {
        85
    } else if saved_prefs.interface_zoom > 0 {
        saved_prefs.interface_zoom
    } else {
        zoom::DEFAULT_PERCENT
    });
    let zoom = Rc::new(RefCell::new(zoom::Zoom::new(zoom_percent)));
    ctl.borrow().bind_models(&app);
    {
        // Provider: TEST fixture (flag, or the built-in one for --self-test), else the API key env var,
        // else the key saved in the keychain.
        let mut from_keychain = false;
        let provider = match (&args.assistant_fixture, args.self_test) {
            (Some(path), _) => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("--assistant-fixture {}: {e}", path.display()))?;
                assistant::provider::Provider::fixture_from_json(&text, &path.display().to_string())?
            }
            (None, true) => assistant::provider::Provider::fixture_from_json(
                include_str!("../fixtures/assistant-selftest.json"),
                "built-in self-test fixture",
            )?,
            // review-assistant-key: no key yet (the panel asks for one).
            (None, false) if args.assistant_demo.as_deref() == Some("key") => assistant::provider::Provider::Unavailable,
            // Review renders: a stand-in provider so the composer shows its enabled state (never sends).
            (None, false) if args.assistant_demo.is_some() => {
                assistant::provider::Provider::fixture_from_json("{\"actions\": []}", "assistant demo")?
            }
            (None, false) => match assistant::provider::Provider::from_env() {
                p if p.available() => p,
                // A Finder-launched app has no environment: the key saved in the keychain.
                _ => match api_key::KeyStore::System.load() {
                    Some(k) => {
                        from_keychain = true;
                        assistant::provider::Provider::from_key(&k)
                    }
                    None => assistant::provider::Provider::Unavailable,
                },
            },
        };
        // The self-test never reads or writes the user's keychain.
        if args.self_test {
            ctl.borrow_mut().key_store = api_key::KeyStore::Memory(Default::default());
        }
        eprintln!("assistant: provider {provider:?}{}", if provider.is_fixture() { " (TEST provider, no network)" } else { "" });
        let mut c = ctl.borrow_mut();
        c.provider = Arc::new(provider);
        c.assistant.key_saved = from_keychain;
        c.settings.prefs = saved_prefs;
        if args.self_test {
            c.settings.prefs.general = prefs::GeneralPrefs::self_test();
            c.settings.prefs.export = Default::default();
        }
        let last_export = c.settings.prefs.export.clone();
        c.export.restore(&last_export);
        c.settings.theme_override = args.theme_light;
        if let Some(dir) = prefs_path.as_ref().and_then(|p| p.parent()) {
            c.devices.chains.open(dir.join("Chains"));
        }
        c.settings.prefs_path = prefs_path;
        if let Some(dir) = &crash_dir {
            c.send_crash_report(dir);
        }
        if std::env::var_os("DSTUDIO_PROJECTS_DIR").is_none()
            && let Some(dir) = c.settings.prefs.general.projects_folder.clone()
        {
            c.files.projects_dir = Some(dir);
        }
        c.shortcuts_load();
        c.settings.headless = !use_prefs;
        if use_prefs {
            c.mcp_sync(); // Settings › General › Let AI apps control Device
        }
        if args.self_test {
            // Recording in the self-test uses injected input only (render_offline_with_input)
            // into a scratch directory; it never opens or requires a real input device.
            c.rec.policy = recording::InputPolicy::InjectedOnly;
            c.rec.dir_override = Some(selftest::run_dir().join("rec"));
            c.clip_render.dir_override = Some(selftest::run_dir().join("renders"));
            pointer::simulate(true);
        }
        c.mixer_open = args.open_mixer;
        if args.master_muted {
            c.toggle_master_mute();
        }
        if args.panel_collapsed {
            c.toggle_bottom_collapse();
        }
        c.assistant_open = args.open_assistant || (use_prefs && c.settings.prefs.assistant_open);
        let point = c.settings.prefs.assistant_point;
        c.assistant_set_mode(point);
        if let Some(kind) = args.feedback_demo {
            c.feedback_open(kind);
            let draft = match kind {
                feedback::Kind::Bug => {
                    "The playhead jumps back to bar 1 when I loop a section and press Stop.\n\n1. Set a loop over bars 5-9\n2. Play, then Stop"
                }
                feedback::Kind::Feedback => "Love how fast the arrangement view feels. Would be great to colour a whole group at once.",
            };
            c.feedback.set_fields.set(Some((draft.into(), String::new())));
        }
        if let Some(px) = args.assistant_width {
            c.settings.prefs.assistant_width = px * zoom::DESIGN_LEVEL;
        }
        if args.assistant_full {
            c.settings.prefs.assistant_full = true;
        }
        if let Some(d) = &args.assistant_demo {
            c.assistant_demo(d)?;
            if d == "draft" {
                app.global::<Studio>().set_chat_draft("Make the lead brighter".into());
            }
        }
        // Plugin catalogue: the scan cache in the app support directory (startup reads the cache;
        // Settings › Plugins can force a rescan). The self-test uses its own cache file and never
        // touches the user's. --plugin-fixture (TEST seam) replaces the scan entirely.
        c.devices.catalog.cache_path = if args.self_test { Some(selftest::run_plugin_cache()) } else { prefs::plugin_cache_path() };
        if let Some(path) = &args.plugin_fixture {
            c.devices.catalog.fixture = Some(devices::load_fixture(path)?);
            eprintln!("plugins: catalogue from {} (TEST fixture, no scan)", path.display());
        }
        c.devices.catalog.screenshot_apple_only = args.reference_default;
        c.start_plugin_scan(false);
        c.ui_dirty = true;
    }
    let _clip_menu_timer = review_states::apply(&args, &app, &ctl);
    // Push view models once before the first frame, so conditional panels are built
    // for the initial state (setting them from inside the first BeforeRendering is
    // too late for that frame's item tree).
    ctl.borrow_mut().update_ui(&app);
    if args.reference_default || args.screenshot.is_some() {
        ctl.borrow_mut().show_status = !args.reference_default;
    }
    if let Some(e) = &prefs_error {
        ctl.borrow_mut().set_status(e.clone(), 8);
    }
    if let Some(e) = &device_error {
        ctl.borrow_mut().set_status(format!("Audio device unavailable ({e}); running offline"), 8);
    }

    callbacks::connect(&app, &ctl, &zoom);
    keys::connect(&app, &ctl, &zoom);

    // ---- startup work ----
    if let Some(dir) = &args.open {
        ctl.borrow_mut().open(dir);
    }
    // After --open, which resets the view.
    if let Some(pct) = args.timeline_zoom {
        let mut c = ctl.borrow_mut();
        c.view.px_per_beat = (timeline::DEFAULT_PX_PER_BEAT * pct / 100.0).clamp(timeline::MIN_PX_PER_BEAT, timeline::MAX_PX_PER_BEAT);
        c.ui_dirty = true;
    }
    // After --open (and --timeline-zoom), which reset the view.
    if let Some(view) = &args.showcase {
        let mut c = ctl.borrow_mut();
        showcase::apply(&mut c, view)?;
        c.show_status = false;
        // Builds conditional panels (the piano roll) for the first frame.
        c.update_ui(&app);
    }
    // After --open, so the held voice sounds on the project's own Synth.
    if let Some(pitch) = args.hold_note {
        let c = ctl.borrow();
        if let Some(d) = c.synth_device() {
            let mut out = vec![0f32; 2 * 36_000];
            if let Err(e) = c.engine.builtin_note(d.0, pitch, 100).and_then(|_| c.engine.render_offline(&mut out)) {
                eprintln!("--hold-note: {e}");
            }
        }
    }
    if args.demo {
        let dir = if args.self_test {
            selftest::run_dir().join("demo")
        } else {
            std::env::temp_dir().join(format!("dstudio-demo-{}", std::process::id()))
        };
        std::fs::create_dir_all(&dir)?;
        let sine = dir.join("sine-bursts.wav");
        let noise = dir.join("noise-stereo.wav");
        wavgen::write_wav(&sine, 44_100, 1, &wavgen::sine_bursts(44_100))?;
        wavgen::write_wav(&noise, 44_100, 2, &wavgen::noise(44_100))?;
        eprintln!("demo: wrote {} and {}", sine.display(), noise.display());
        let mut c = ctl.borrow_mut();
        c.import_files(vec![sine], ImportTarget::Selected, Some(0));
        // Second clip at bar 3 beat 3; leave the playhead there too.
        c.import_files(vec![noise], ImportTarget::NewTrack, Some(10 * dstudio_core::PPQ));
        c.seek_beats(10.0);
    }
    // Autosave (src/autosave.rs): backups next to the preferences, so never in self-tests or
    // screenshot runs. While it is asked about one a crashed session left, no session is loaded.
    {
        let mut c = ctl.borrow_mut();
        let support = c.settings.prefs_path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
        c.autosave.dir = support.as_ref().map(|d| d.join("Autosave"));
        // Takes and renders of a project not saved yet: kept where a restart doesn't wipe
        // them, and removed once nobody saved them for a month.
        if let Some(d) = support {
            c.templates.dir = Some(d.join("Templates"));
            c.unsaved_root = crate::unsaved_media::data_root(&d);
            let root = c.unsaved_root.clone();
            std::thread::spawn(move || crate::unsaved_media::prune(&root, crate::unsaved_media::KEEP_UNSAVED));
        }
    }
    let asked = use_prefs && args.open.is_none() && ctl.borrow_mut().autosave_recover();
    let autosave_timer = slint::Timer::default();
    {
        let ctl = ctl.clone();
        autosave_timer.start(slint::TimerMode::Repeated, Duration::from_secs(5), move || {
            if let Ok(mut c) = ctl.try_borrow_mut() {
                c.autosave_tick();
            }
        });
    }
    // Settings › General › Always load last session.
    if use_prefs && !asked && args.import.is_empty() && args.load_sample.is_empty() && args.open.is_none() && !args.demo {
        let last = ctl
            .borrow()
            .settings
            .prefs
            .general
            .load_last_session
            .then(|| ctl.borrow().settings.prefs.recent_projects.first().cloned())
            .flatten();
        if let Some(dir) = last {
            ctl.borrow_mut().open_recent(0);
            eprintln!("startup: reopened {dir}");
        }
    }
    if !args.import.is_empty() {
        ctl.borrow_mut().import_files(args.import.clone(), ImportTarget::Selected, None);
    }
    #[cfg(target_os = "macos")]
    let _app_menu_timer = {
        let t = slint::Timer::default();
        t.start(slint::TimerMode::Repeated, Duration::from_millis(16), appmenu::adopt_items);
        slint::Timer::single_shot(Duration::ZERO, appmenu::set_dock_icon);
        t
    };
    // Updates (updates.rs): a real run checks once at launch, in the background and quietly.
    // Self-tests and review states never use the network: their checks answer at once.
    {
        let mut c = ctl.borrow_mut();
        if use_prefs {
            c.updates.saved_path = updates::saved_path();
        } else {
            let latest = if args.update_review {
                updates::sample_release()
            } else {
                updates::Release { version: env!("CARGO_PKG_VERSION").into(), ..Default::default() }
            };
            c.updates.check_override = Some(Ok(Some(latest)));
        }
        c.updates_check(false);
    }
    let _dialog_timer = review_states::dialog(&args, &ctl)?;
    let _audio_clip_timer = review_states::audio_clip(&args, &ctl)?;

    // ---- job polling (imports finish on worker threads) ----
    let poll_timer = slint::Timer::default();
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        poll_timer.start(slint::TimerMode::Repeated, Duration::from_millis(30), move || {
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            c.poll_test_tone();
            c.midi_tick();
            c.voice_tick();
            c.downloads_tick();
            c.device_poll();
            c.auto_poll();
            if !c.pr.preview_offs.is_empty() {
                c.pr_retry_note_offs();
            }
            c.pr_preview_tick();
            let polling = c.pending_jobs > 0 || c.mcp.server.is_some();
            let redraw = polling && (c.poll_jobs() || c.pending_jobs > 0 || c.ui_dirty);
            if let Some(a) = aw.upgrade() {
                if redraw {
                    a.window().request_redraw();
                }
                // Keep view models current outside the rendering notifier (see the `on!` macro in callbacks.rs).
                // Falling meters, an expiring status or a stop change properties here even when idle,
                // and Slint redraws only if one did.
                c.update_ui(&a);
            }
            let save_as = c.take_save_as();
            drop(c);
            if save_as {
                run_action(&ctl, "file.save_as");
            }
            if let Some(a) = aw.upgrade() {
                let cur = LANE_CURSOR.with(|lc| lc.get());
                let s = a.global::<Studio>();
                if s.get_lane_cursor() != cur {
                    s.set_lane_cursor(cur);
                }
            }
        });
    }
    // Linux plugin windows: plugins there have no system event loop, so the
    // engine runs their X11 fds and timers from se_plugin_idle. While a
    // window is open, idle at ~60 Hz so their input and repaints keep up.
    #[cfg(target_os = "linux")]
    let _editor_timer = {
        let t = slint::Timer::default();
        let ctl = ctl.clone();
        t.start(slint::TimerMode::Repeated, Duration::from_millis(16), move || {
            if let Ok(c) = ctl.try_borrow()
                && c.has_open_editors()
            {
                c.engine.plugin_idle();
            }
        });
        t
    };

    // ---- rendering notifier: the wgpu integration point (ADR 0001) ----
    let frame = Rc::new(RefCell::new(Frame {
        renderer: None,
        dl: gpu::DrawList::default(),
        pr_renderer: None,
        pr_dl: gpu::DrawList::default(),
        pr_visible: false,
        adapter,
        interval: Series::default(),
        ours: Series::default(),
        slint: Series::default(),
        last_before: None,
        slint_start: None,
        ready_frames: 0,
        setup_done: false,
        shot_taken: false,
        saved: false,
        tex: (0, 0),
        phase: 0,
        phase_from: 0,
        phases: Default::default(),
        bench: args.bench_clip_render.is_some(),
    }));
    let measure = args.demo || args.frame_stats || args.exit_after_frames.is_some();
    let bench_clip = args.bench_clip_render.map(|bounce| (bounce, clip_bench::setup(&mut ctl.borrow_mut())));
    let screenshot = args.screenshot.clone();
    let exit_after = args.exit_after_frames;
    let want_menu = args.clip_menu;
    let save_to = args.save_to.clone();
    {
        let aw = app.as_weak();
        let ctl = ctl.clone();
        let fr = frame.clone();
        let zm = zoom.clone();
        app.window().set_rendering_notifier(move |state, api| {
            let Some(app) = aw.upgrade() else { return };
            match state {
                slint::RenderingState::RenderingSetup => {
                    let r = gpu::with_wgpu(api, gpu::Renderer::new);
                    if r.is_none() {
                        eprintln!("RenderingSetup: unexpected graphics API (expected wgpu 30)");
                    }
                    let mut f = fr.borrow_mut();
                    f.pr_renderer = gpu::with_wgpu(api, gpu::Renderer::new);
                    f.renderer = r;
                    window_buttons::install_win32_guard(app.window());
                }
                slint::RenderingState::BeforeRendering => {
                    // Interface zoom: re-apply when the window is new or changed display.
                    if zm.borrow().needs_sync(app.window().scale_factor()) {
                        zm.borrow_mut().pending = true;
                        let (aw, zm) = (app.as_weak(), zm.clone());
                        slint::Timer::single_shot(Duration::ZERO, move || {
                            if let Some(a) = aw.upgrade() {
                                zm.borrow_mut().sync(a.window());
                                window_buttons::place(a.window(), zm.borrow().percent);
                                a.window().request_redraw();
                            }
                        });
                    }
                    let t0 = Instant::now();
                    let Ok(mut c) = ctl.try_borrow_mut() else { return };
                    let mut f = fr.borrow_mut();
                    if let Some(last) = f.last_before
                        && f.ready_frames > 2
                    {
                        let ms = (t0 - last).as_secs_f64() * 1e3;
                        f.interval.0.push(ms);
                        let ph = f.phase;
                        f.phases[ph][0].0.push(ms);
                    }
                    f.last_before = Some(t0);
                    c.poll_jobs();
                    review_states::clip_imported(&mut c);
                    c.lanes_size = (app.get_lanes_width(), app.get_lanes_height());
                    review_states::zoom_fit(&mut c, &app);
                    c.update_ui(&app);
                    c.rebuild_vis();
                    let scale = app.window().scale_factor();
                    let size = ((c.lanes_size.0 * scale).round() as u32, (c.lanes_size.1 * scale).round() as u32);
                    let f = &mut *f;
                    let light = c.light_theme();
                    if let Some(r) = f.renderer.as_mut() {
                        r.set_light(light);
                        r.ensure_target(size);
                        f.tex = r.target_size();
                        r.sync_peaks(c.peaks.generation, &c.peaks.data);
                        let auto = c.auto_scene(scale);
                        let mut sc = c.scene(scale);
                        sc.auto = auto.as_ref();
                        timeline::build(&mut f.dl, &sc);
                        if let Some(tex) = r.render(&f.dl) {
                            match gpu::to_slint_image(tex) {
                                Ok(img) => app.global::<Studio>().set_timeline_image(img),
                                Err(e) => eprintln!("timeline texture import failed: {e}"),
                            }
                        }
                    }
                    // Clip editor texture (only while a MIDI or audio clip is open in the Clip tab).
                    let pr_vis = c.clip_editor_visible();
                    if pr_vis {
                        // The step sequencer draws in Slint; the texture keeps its size for the piano roll tab.
                        let win = app.window().size();
                        let size = ((win.width as f32 / scale) - 10.0 - clip_editor::pianoroll::PANEL_ORIGIN.0 - 0.5, c.pr_panel_h());
                        if c.pr.size != size {
                            c.pr.size = size;
                            c.ui_dirty = true;
                        }
                        let notes = c.pr_notes();
                        if let (false, Some(r), Some(sc)) = (c.seq_visible(), f.pr_renderer.as_mut(), c.pr_scene(scale, &notes)) {
                            let phys = ((size.0 * scale).round() as u32, (size.1 * scale).round() as u32);
                            r.set_light(light);
                            r.ensure_target(phys);
                            r.sync_peaks(c.peaks.generation, &c.peaks.data);
                            clip_editor::pianoroll::build(&mut f.pr_dl, &sc);
                            if let Some(tex) = r.render(&f.pr_dl) {
                                match gpu::to_slint_image(tex) {
                                    Ok(img) => app.global::<Studio>().set_pr_image(img),
                                    Err(e) => eprintln!("piano roll texture import failed: {e}"),
                                }
                            }
                        }
                    }
                    f.pr_visible = pr_vis;
                    let t1 = Instant::now();
                    if f.ready_frames > 2 {
                        let ms = (t1 - t0).as_secs_f64() * 1e3;
                        f.ours.0.push(ms);
                        let ph = f.phase;
                        f.phases[ph][1].0.push(ms);
                    }
                    f.slint_start = Some(t1);
                }
                slint::RenderingState::AfterRendering => {
                    let now = Instant::now();
                    let mut f = fr.borrow_mut();
                    if let Some(r) = f.renderer.as_mut() {
                        r.end_frame();
                    }
                    if let Some(t) = f.slint_start.take()
                        && f.ready_frames > 2
                    {
                        let ms = (now - t).as_secs_f64() * 1e3;
                        f.slint.0.push(ms);
                        let ph = f.phase;
                        f.phases[ph][2].0.push(ms);
                    }
                    let (animating, ready) = match ctl.try_borrow() {
                        Ok(c) => (
                            c.pending_jobs > 0
                                || c.engine.transport().playing
                                || c.files.audition.animating
                                || !c.assistant.highlights.is_empty()
                                || c.assistant.walk.is_some()
                                || c.rec.recording
                                || c.devmm_animating(),
                            c.pending_jobs == 0 && want_menu.is_none_or(|m| c.pr.menu == m),
                        ),
                        Err(_) => (true, false),
                    };
                    if ready {
                        f.setup_done = true;
                    }
                    if f.setup_done {
                        f.ready_frames += 1;
                    }
                    if let Some((bounce, clip)) = bench_clip
                        && f.setup_done
                    {
                        if f.phase == 0 && f.ready_frames >= clip_bench::WARMUP_FRAMES {
                            f.phase = 1;
                            f.phase_from = f.ready_frames;
                            if bounce && let Ok(mut c) = ctl.try_borrow_mut() {
                                c.bounce_clip(clip);
                            }
                        } else if f.phase == 1 {
                            let busy = ctl.try_borrow().map(|c| c.clip_render.busy() || c.pending_jobs > 0).unwrap_or(true);
                            if (bounce && !busy && f.ready_frames > f.phase_from + 1)
                                || (!bounce && f.ready_frames >= f.phase_from + clip_bench::IDLE_WINDOW)
                            {
                                f.phase = 2;
                            }
                        }
                    }
                    if f.setup_done
                        && !f.saved
                        && let Some(dir) = &save_to
                    {
                        f.saved = true;
                        if let Ok(mut c) = ctl.try_borrow_mut() {
                            c.save_to(dir);
                        }
                    }
                    if let Some(n) = exit_after
                        && f.ready_frames >= n
                        && !f.shot_taken
                    {
                        f.shot_taken = true;
                        let aw2 = app.as_weak();
                        let shot = screenshot.clone();
                        let report = stats_json(&f, &app);
                        // take_snapshot is not re-entrant inside the notifier: defer to the event loop.
                        slint::Timer::single_shot(Duration::from_millis(0), move || {
                            if let (Some(a), Some(path)) = (aw2.upgrade(), shot) {
                                save_snapshot(&a, &path);
                            }
                            println!("{report}");
                            let _ = slint::quit_event_loop();
                        });
                    }
                    drop(f);
                    if animating || measure {
                        app.window().request_redraw();
                    }
                }
                slint::RenderingState::RenderingTeardown => {
                    let mut f = fr.borrow_mut();
                    f.renderer = None;
                    f.pr_renderer = None;
                }
                _ => {}
            }
        })?;
    }

    if args.self_test {
        selftest::start(&app, ctl.clone(), args.self_test_part, args.window_height.unwrap_or(820.0));
    }
    // Fallback for --screenshot when the window never presents frames (occluded window
    // or locked screen: macOS stops redraws). `take_snapshot()` renders offscreen and
    // runs the rendering notifier, so the wgpu timeline is included. A few warm-up
    // renders let models/text layout settle before the saved one.
    if let Some(path) = args.screenshot.clone() {
        let aw = app.as_weak();
        let fr = frame.clone();
        let ctl2 = ctl.clone();
        let zm = zoom.clone();
        slint::Timer::single_shot(Duration::from_secs(4), move || {
            if fr.borrow().shot_taken {
                return;
            }
            let Some(a) = aw.upgrade() else { return };
            if ctl2.try_borrow().map(|c| c.pending_jobs > 0).unwrap_or(true) {
                eprintln!("screenshot: jobs still pending at the offscreen fallback");
            }
            eprintln!("screenshot: no frames presented (occluded/locked?), rendering offscreen");
            fr.borrow_mut().shot_taken = true;
            // No frame ran, so the zoom was never applied: apply it before the snapshot.
            zm.borrow_mut().sync(a.window());
            for _ in 0..3 {
                let _ = a.window().take_snapshot();
            }
            save_snapshot(&a, &path);
            let _ = slint::quit_event_loop();
        });
    }
    if args.render_bench > 0 {
        let aw = app.as_weak();
        let zm = zoom.clone();
        let n = args.render_bench as usize;
        let drag = args.drag_bench.clone();
        let dc = ctl.clone();
        slint::Timer::single_shot(Duration::from_secs(4), move || {
            let Some(a) = aw.upgrade() else { return };
            zm.borrow_mut().sync(a.window());
            let mut ms = Vec::with_capacity(n);
            let mut ui_ms = 0.0;
            let track = dc.borrow().project().tracks[0].id.0 as i32;
            match drag.as_deref() {
                Some("track") => dc.borrow_mut().track_resize_drag(track, 0, 200.0),
                Some("bottom") => dc.borrow_mut().bottom_resize(0, 500.0),
                _ => {}
            }
            for i in 0..n + 5 {
                let t = Instant::now();
                let dy = (i % 40) as f32 * 2.0;
                match drag.as_deref() {
                    Some("track") => dc.borrow_mut().track_resize_drag(track, 1, 200.0 + dy),
                    Some("bottom") => dc.borrow_mut().bottom_resize(1, 500.0 - dy),
                    Some(m @ ("devmm" | "devmm-still")) if i % 24 == 0 => dc.borrow_mut().devmm_bench_toggle(m == "devmm-still"),
                    _ => {}
                }
                if drag.is_some() {
                    let t_ui = Instant::now();
                    dc.borrow_mut().update_ui(&a);
                    if i >= 5 {
                        ui_ms += t_ui.elapsed().as_secs_f64() * 1e3;
                    }
                }
                if let Err(e) = a.window().take_snapshot() {
                    eprintln!("--render-bench: snapshot failed: {e}");
                    std::process::exit(1);
                }
                if i >= 5 {
                    ms.push(t.elapsed().as_secs_f64() * 1e3);
                }
            }
            ms.sort_by(f64::total_cmp);
            let mean = ms.iter().sum::<f64>() / n as f64;
            let median = if n.is_multiple_of(2) { (ms[n / 2 - 1] + ms[n / 2]) / 2.0 } else { ms[n / 2] };
            println!(
                "{{\"renders\":{n},\"mean_ms\":{mean:.3},\"median_ms\":{median:.3},\"p95_ms\":{:.3},\"update_ui_mean_ms\":{:.3}}}",
                ms[(n * 95 / 100).min(n - 1)],
                ui_ms / n as f64
            );
            let _ = slint::quit_event_loop();
        });
    }
    // The OS window is 1440×820 pt; interface zoom then sets how much
    // of the (85 %-unit) layout fits in it, see `zoom.rs`.
    app.window().set_size(slint::LogicalSize::new(args.window_width.unwrap_or(1440.0), args.window_height.unwrap_or(820.0)));
    app.run()?;
    // A normal quit: unsaved changes were saved or thrown away on purpose, so no backup stays.
    // A pass still recording (a quit that skipped the prompt) is stopped first, so its takes
    // are finished on disk.
    ctl.borrow_mut().land_takes();
    ctl.borrow_mut().autosave_finish();
    if args.frame_stats && exit_after.is_none() {
        println!("{}", stats_json(&frame.borrow(), &app));
    }
    let _ = ctl.borrow().engine.stop_device();
    Ok(())
}

/// The per-phase statistics of --bench-clip-render, as a JSON member.
fn phases_json(f: &Frame) -> String {
    let one = |name: &str, p: &[Series; 3]| {
        format!(
            "\"{name}\":{{\"frames\":{},\"frame_interval_ms\":{},\"our_cpu_ms\":{},\"slint_render_cpu_ms\":{}}}",
            p[0].0.len(),
            p[0].summary(),
            p[1].summary(),
            p[2].summary()
        )
    };
    format!(",\"phases\":{{{},{},{}}}", one("before", &f.phases[0]), one("during", &f.phases[1]), one("after", &f.phases[2]))
}

fn stats_json(f: &Frame, app: &AppWindow) -> String {
    let w = app.window();
    let sz = w.size();
    let rc = f.renderer.as_ref().map(|r| r.last_counts).unwrap_or((0, 0, 0));
    format!(
        "{{\"adapter\":\"{}\",\"scale_factor\":{},\"window_physical\":[{},{}],\"timeline_tex\":[{},{}],\"instances\":{{\"base_rects\":{},\"waves\":{},\"over_rects\":{}}},\"frames\":{},\"frame_interval_ms\":{},\"our_cpu_ms\":{},\"slint_render_cpu_ms\":{},\"gpu_throttled_frames\":{},\"gpu_throttle_ms\":{:.1}{}}}",
        f.adapter,
        w.scale_factor(),
        sz.width,
        sz.height,
        f.tex.0,
        f.tex.1,
        rc.0,
        rc.1,
        rc.2,
        f.interval.0.len(),
        f.interval.summary(),
        f.ours.summary(),
        f.slint.summary(),
        f.renderer.as_ref().map(|r| r.throttled.0).unwrap_or(0),
        f.renderer.as_ref().map(|r| r.throttled.1.as_secs_f64() * 1e3).unwrap_or(0.0),
        if f.bench { phases_json(f) } else { String::new() }
    )
}

fn save_snapshot(app: &AppWindow, path: &std::path::Path) {
    match app.window().take_snapshot() {
        Ok(buf) => {
            let res = (|| -> Result<(), Box<dyn std::error::Error>> {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let f = std::fs::File::create(path)?;
                let mut enc = png::Encoder::new(std::io::BufWriter::new(f), buf.width(), buf.height());
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header()?.write_image_data(buf.as_bytes())?;
                Ok(())
            })();
            match res {
                Ok(()) => eprintln!("screenshot: wrote {} ({}x{})", path.display(), buf.width(), buf.height()),
                Err(e) => eprintln!("screenshot: write failed: {e}"),
            }
        }
        Err(e) => eprintln!("screenshot: take_snapshot failed: {e}"),
    }
}
