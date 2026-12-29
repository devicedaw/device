# PROGRESS: Device

Living handoff document for future agent sessions. Read this first, then `docs/architecture.md`.

**Keep the README current.** `README.md` is the public front page. Any change that adds, finishes or removes a
feature, device, platform or build step, or visibly changes the screens it shows, updates the README (and
`docs/building.md`, re-rendered `docs/assets/art/` artwork) in the same PR. The checklist is in README.md ›
Development › Keeping this README up to date.

## Where things stand

Version 0.5.3 is released (2026-12-18; [CHANGELOG.md](CHANGELOG.md)). What works and what is missing, area by area, is
in [README.md](README.md) › Status. The work still to build, in priority order, is the
[song-ready roadmap](specs/025-song-ready-roadmap/spec.md) (spec 025, in progress). The status log below is a dated
history: an entry describes the code as it was that day.

## Repository map

| Path | What | Owner role |
|---|---|---|
| `engine/` | C++23 real-time engine, C ABI `engine/include/dstudio_engine.h` | Audio engineering |
| `crates/dstudio-core` | Model, commands, undo/redo, persistence, snapshots | App architecture |
| `crates/dstudio-engine` | Safe Rust FFI wrapper + end-to-end tests | App architecture |
| `crates/dstudio-app` | Desktop app (Slint shell + wgpu surfaces) | UI engineering |
| `docs/` | Architecture spec, ADRs, built-in devices, build guide | Lead |
| `specs/` | Principles, the spec workflow, one folder per spec | Lead |

The folder map inside each crate is in [AGENTS.md](AGENTS.md) › Folder map and the crates' READMEs.

## How to build and test

```bash
export PATH=$HOME/.cargo/bin:$PATH
cmake --preset default -S engine && cmake --build engine/build && ctest --test-dir engine/build   # engine
cargo test --workspace                                                                          # core + FFI + e2e
```

Windows: from an x64 MSVC developer prompt with Ninja; Linux: needs `pkg-config` and
`libpipewire-0.3-dev` (plus the X11/Wayland/xkbcommon/fontconfig/udev dev packages for the app;
see `.github/workflows/ci.yml`). Platform status: `engine/README.md` › Platforms.

## Status log

### 2026-11-08: session 1

**Implemented and verified**
- Engine (C++23): 34/34 ctest (Release and ASan/UBSan), zero allocations on the audio path, Core Audio playback
  (manual tool), bench: 128 tracks × 4 clips = 12.4 µs per 256-frame block (≈430× real-time, one thread, M4).
- Core (Rust): model, validated invertible commands, undo/redo with coalescing, persistence, snapshots,
  assistant layer (Assist/Teach), context-aware keymap: 28 tests.
- FFI + end-to-end: 6 tests (ABI layout, multitrack summing with sample-accurate placement, mute/solo/gain/pan,
  seek/stop/trim, peaks, export).
- UI rendering decision: Slint 1.18.1 + wgpu 30.0.1, offscreen texture via `Image::try_from` (ADR 0001):
  ≈0.15 ms CPU/frame for 8,192 clips at a locked 60 fps.

- App (`crates/dstudio-app`, binary `device-studio`): app shell + wgpu timeline with real waveforms,
  wired to core/engine (transport, mixer controls, import, clip move/trim, undo/redo, save/open).
  `--self-test` 21/21;
  60 fps with ≈0.06 ms of our render CPU per frame.
  Run: `cargo run --release -p dstudio-app -- --demo`.

**Known gaps / next steps** (as of this session; most are done since, see README.md › Status)
1. Note preview/audition, velocity lane, clip loop, synth bypass + modulation/macros/effects; SIMD unison;
   splitters, track rename/resize, native menu bar.
   Engine: input/recording, loop crossfade, tempo map for the metronome.
2. Engine: device selection, input/recording, worker-pool parallel track rendering, WASAPI/ASIO and PipeWire/JACK backends.
3. MIDI: model + piano roll + built-in instrument; plugin hosting (VST3/CLAP/AU) with an out-of-process scanner.
4. Assistant: provider adapter (outside core), assistant panel, highlight overlay.
5. Original branding and icons before any public release; the Söhne display face must not ship.

### 2026-11-08: session 1, round 2 (engine fixes + fonts)
- Engine ABI v1 additions (append-only): `se_meters_peek` (non-destructive ~50 ms window), `se_transport_set_loop`
  (sample-accurate wrap), `se_metronome_set` (+ `se_metronome_desc`); transport commands now apply immediately
  when no device runs (race-free ownership hand-off; see engine/README.md). 46/46 ctest in default and ASan;
  bench unchanged (128 tracks ≈12.4 µs/block).
- App: Inter 4.1 bundled (OFL, `crates/dstudio-app/ui/fonts/`), sizes ×0.91 after a sweep.
  Loop (⌘L, button, `SetLoop` undoable) and metronome wired; offline-seek workaround removed; meters use peek.
  `--self-test` 26/26 offline and with Core Audio.

### 2026-11-08: session 1, round 3 (mixer + assistant panels)
- Mixer (header toggle / ⇧⌘X): per-track strips with real fader, pan, stereo `peek_meters`, M/S, peak hold;
  Master strip; add-track column.
- Assistant panel (header toggle / ⇧⌘A): Assist/Teach over `dstudio_core::assistant`, one undo step per turn,
  highlight overlay (`src/highlight.rs`), Anthropic Messages API provider (`src/assistant/provider.rs`, key from
  `ANTHROPIC_API_KEY` only, model `DSTUDIO_ASSISTANT_MODEL`, default `claude-opus-5-5`). **No live API call has been
  exercised yet** (no key in the dev environment); the pipeline is covered by the labelled TEST provider
  `--assistant-fixture`.
- Self-test 42/42 offline and with Core Audio; workspace tests 49 pass.

### 2026-11-08: session 1, round 4 (MIDI + piano roll)
- Core: MIDI clips/notes, commands (AddMidiClip/Remove/Move/Resize/SetMidiNotes), seeded note transforms, note
  snapshots in engine frames. Engine ABI additions `se_session_publish_v2` (+ note/track v2 structs); original
  16-voice polyBLEP synth with sample-accurate events, republish-safe voices: 60/60 ctest (default + ASan),
  pitch within ±0.5 Hz. Bench: 32 MIDI tracks × 8 voices ≈ 396 µs per 256-frame block (unoptimised).
- App: MIDI clips on the timeline, piano roll (wgpu) with editing, toolbar transforms, footer, context menu.
  Self-test 60/60 offline and with Core Audio, incl. a check that notes drawn in the piano roll sound on the
  instrument track.
- Requested core API: RenameClip command, clip loop fields; engine: note audition call.

### 2026-11-08: session 1, round 5 (synth Devices panel)
- Core: `SynthParams` contract + 6 original factory presets, `Command::SetSynthParams`, `Document::seal_coalescing`.
- Engine: `se_session_publish_v3` with `se_synth_params`; every parameter drives the DSP (polyBLEP/BLAMP oscillators,
  shape morph/fold, cross-FM, sub/noise, TPT SVF LP/HP/BP, ADSRs, LFO, mono legato/glide, unison) with 10 ms
  smoothing; 76/76 ctest (default + ASan). Bench 32 tracks: default patch 573 µs/block, heavy patch 3489 µs (65 % of
  deadline).
- App: Synth device card, preset browser, 6 real pages, live displays derived from
  the engine formulas; self-test 76/76 offline and with Core Audio, incl. a rendered-audio check that a panel cutoff
  change reaches the engine.

### 2026-11-08: session 1, round 6 (recording + input)
- Core: Track arm/monitor/input + commands; ADR 0002.
- Engine: device enumeration/config (private aggregate device for separate mic/speaker clocks), per-track input
  routing + monitoring, disk recording via SPSC rings + writer thread, latency-compensated takes, input-injected
  offline render. 94/94 ctest (default + ASan). Input opens ONLY when a device is configured by name/default.
- App: R/I buttons, In popup, record transport, live recording clip, Settings › Audio panel with saved preferences
  (`~/Library/Application Support/Device Studio/preferences.json`). Self-test 99/99 both modes (recording checks via
  injected input). The session rate is fixed at 48 kHz; the Audio page says so when a different device rate is picked.
- Real microphone verified (2026-11-08, with the user's permission): MacBook Air mic via the private aggregate
  device, 3 s take, 0 overruns, real room signal. An acoustic loopback test (metronome → speakers → mic,
  `DSTUDIO_TEST_REAL_INPUT=1 cargo test -p dstudio-engine --test real_loopback -- --ignored --nocapture`) found the
  latency compensation 18.5 ms too early (an extra IO buffer per side); fixed, residual now +2.7..6.2 ms late.
  Next: per-device manual recording offset (calibration) in Settings › Audio.

### 2026-11-08: session 1, round 7 (plugin hosting)
- Core: device chains (`Track.devices`, `Track.instrument_plugin`), commands, base64 plugin state,
  `Document::sync_device_states`; ADR 0003.
- Engine: AU/VST3 (SDK v3.8.1, MIT)/CLAP (1.2.10, MIT) hosting, publish v5, out-of-process scanner with cache and
  blocklist, sample-accurate instrument plugins, state save/restore, native editor windows; own test plugins
  (VST3/CLAP gain, CLAP sine, crashing CLAP). 111/111 ctest (default + ASan). Scan on the dev Mac: 68 plugins.
- App: browser Devices tab from the real catalog, device cards (power, editor, remove, reorder), Add device
  menus, Inst selector, Settings › Plugins with rescan, plugin state synced on save. Self-test 120/120 both modes.
- Screenshot states only show Apple's built-in AUs; never commit names of the user's installed plugins.

### 2026-11-08: session 1, round 8 (plugin delay compensation)
- Engine (ADR 0004): per-track alignment delays, whole-mix delay L, bypass keeps timing, monitored input skips the
  compensation delay, metronome/export/recording compensated, runtime latency changes via plugin_idle, 2^17-frame
  cap, global toggle (off = bit-identical to before). 125/125 ctest (default + ASan); bench L=0 unchanged.
- App: playhead and Bar/Time readouts show the audible position; Settings › Audio has a compensation switch
  (preference `pdc_off`) and a plugin-latency readout. Self-test 125/125 both modes, incl. an offline check that a
  4800-frame plugin puts the readout 100 ms behind the transport.
- Not run: acoustic loopback with plugins (`acoustic_loopback_latency_with_pdc`, opens the mic).

### 2026-11-08: session 1, round 9 (automation)
- Core: automation lanes (Volume dB, Pan, 20 synth params, plugin params; master volume), curve contract,
  `SetAutomationLane`; ADR 0005.
- Engine: publish v6 with lanes; evaluation bit-identical to core (135k random samples); volume/pan per ≤32
  samples (per sample near silence), synth at 16-frame control rate, plugin params as sample-offset events
  (VST3/CLAP/AU); PDC-aligned per stage incl. loop wraps; editor gesture capture for all formats. 139/139 ctest
  (default + ASan). Bench: 32 tracks × 4 lanes ≈ 0.6 % of the deadline.
- App: lanes toggle, header automation row with power + parameter picker, gold overlay lanes with labels,
  point/curve/marquee/freehand editing, Automation Arm touch-write, controls follow automation. Self-test 146/146
  offline, 145/145 (+1 offline-only skip) with Core Audio.

### 2026-11-08: session 1, round 10 (Windows and Linux port, branch `port/windows-linux`)
- CI green on macos-15, windows-2025 (MSVC /W4 /WX) and ubuntu-24.04 (GCC -Werror): engine build,
  145 ctest (139 + 5 FrameRing + 1 Win32 editor test; AU and device tests skip off macOS with a
  reason, CTest "Skipped"), `cargo build/test --workspace` (120 tests) on all three.
- Engine: `platform/os.{hpp,cpp}` (UTF-8 paths/_wfopen, env, ChildProcess over
  CreateProcessW/posix_spawn), scanner ported (per-OS folders, NTSTATUS crash detection), VST3/CLAP
  loading via LoadLibraryExW/dlopen with the VST3 bundle layout, canonical cross-platform VST3 class
  id strings, test plugins built as Windows/Linux modules.
- Audio: WASAPI shared/event/float32 backend (separate capture client + drift-tolerant
  `FrameRing`, MMCSS) and PipeWire backend (playback/capture streams). **Neither has run on real
  audio hardware** (CI runners have none); ASIO is future work (licence).
- Editors: Windows HWND host and Linux X11 host (both tested in CI with `DStudioTestGui.clap`; Linux
  under Xvfb, with the host run loop for plugin fds and timers).
- App: builds on all three; macOS-only winit hook stays cfg-gated; per-OS plugin folders. Off macOS
  the self-test reports its Audio Unit devices section as skipped.
- macOS-visible changes: two hardware-/compiler-dependent tests relaxed (PDC golden hashes only on
  Apple clang/arm64; output latency plausibility instead of `>= 512`), ABI header comment fixed
  (no buffer term in latency), `on_platform_main_thread` unchanged on macOS.
- CI now runs on the self-hosted Mac mini only (as on main, 30a5ccb); the hosted Windows/Linux matrix
  was dropped. The Windows/Linux results above are from hosted run 42464468427 (`6cecd4f`); later
  changes are not compiled on those systems until a self-hosted Windows/Linux runner is added.

### 2026-11-08: Windows and Linux back in CI

- CI is a three-job matrix again: macOS stays on the self-hosted Mac mini, Windows and Linux run on
  GitHub-hosted `windows-latest` / `ubuntu-latest` (engine `-Werror`/`/W4 /WX`, ctest, Rust
  workspace build + tests, app self-test). All three pass.
- Fix found by the Linux job: an import into the "selected track" was resolved when the import
  finished, so when imports finished out of order (the demo's second, new-track import first) the
  file landed on the newly selected track. The target track is now resolved when the import starts.
- Windows app self-test: 125/125 pass; the process still exits 0x87A afterwards (step stays
  informational, as before).

### 2026-11-10: step sequencer, part 1: pattern clips in core and engine (SAIN-37)

- Core (`steps.rs`): a pattern clip is a MIDI clip with a step grid (`MidiClip.pattern`): rate 1/1 to 1/32T,
  8 to 64 steps, swing, and Velocity, Offset, Repeat and Tie per cell. Step edits bake the notes
  (`Command::SetStepPattern`); piano-roll edits read only the changed rows back into the grid; `None` converts
  the clip to plain MIDI (its repeats become notes). The snapshot repeats the pattern over the clip. Old project
  files load unchanged.
- Engine: patterns play as ordinary notes; a new ctest checks that dense repeats republished while playing
  don't allocate, and bench_render has a Pattern table. `cargo bench -p dstudio-core --bench steps` times bake,
  read-back and snapshot builds.

### 2026-11-10: minimap pointer hide and Devices minimap (SAIN-33)

- Header minimap drags (window and zoom grabs) hide the pointer and put it back on the grabbed spot on release
  (`src/pointer.rs`: NSCursor + winit warp; self-test records the requests).
- Devices minimap at the right of the Clip / Devices strip (`src/devices_ui/devminimap.rs`, `DevMinimap` in `ui/app.slint`):
  tiles with glyphs, chain frames, window, jump / drag / wheel, Esc restores. Not done: the hover name.

### 2026-11-10: grid size and snap, clip-editor rulers, minimap pictures and motion (SAIN-33)

- Timeline toolbar snap control (`src/snap.rs`): the readout toggles snapping, the chevron opens Off / Auto / 1 Bar ...
  1/32 / triplet sizes. Auto follows the ruler step for the zoom (two beats at the default zoom), a
  fixed size overrides it when finer (doubled to 6 px), Cmd at the press drags off the grid.
- Piano roll and audio clip editor rulers and grids use the same `RulerSteps` rules (bar labels by power-of-two
  steps, ticks, 16 / 8 px sub and beat lines).
- Devices minimap tiles show pictures we draw from each device's own layout (`Art`), and fade in (300 ms) and glide
  (spring) when the chain changes; the strip redraws only while they run. `--drag-bench devmm`
  benchmarks it; `--state review-snap-menu` shows the menu.

### 2026-11-10: step sequencer, gaps closed (SAIN-37)

- Paging: the grid shows 16 or 32 steps at a time (by width), with page tabs and a Follow
  playhead button at the right of the toolbar. A MIDI clip longer than 64 steps now converts with its own step
  count (up to `STEP_LIMIT`, 4096) instead of being refused; Length and Double still stop at 64.
- While the transport plays inside the clip, the playing step's column has a white ring and the cells it hits
  flash (230 ms, Steps lane).
- Toolbar tooltips (Double, Clear, the lane tabs, Follow playhead) with a 1 s hover delay; Clear is
  disabled when the pattern has no cells.
- Value lanes: empty steps dark, Velocity filled from the bottom on a lighter base.
### 2026-11-10: pattern library, Genre list and Shape tab (SAIN-37, PR B)

- Genre now lists Any and 21 genres. The ten new ones come after the old eleven, because saved
  clips store the index. Each new genre has its own feel (scale, grid, swing, density, octave, progressions) and
  its own drum grooves, including two new grooves, Dembow and Warehouse pulse. Drum swing now follows the
  genre's feel, which gives the same result as before for the old genres. The Genre menu shows 12 rows and
  scrolls to the active one.
- Shape tab (`dstudio_core::shape`, `composer.rs`): Octave, Voices, Density, Length, Velocity, Nudge, Repeat and
  Arp reshape what the clip plays. The unshaped notes stay in `Composer::base`. Each part, and the kept
  notes, keep their own Shape. A slider drag is one undo step ("Shape Change"). If you edit notes after they
  were shaped, they play as edited under a neutral Shape. The other rack rows show disabled with
  tips.
- Review states: `--state review-patterns-3` (Shape on a lead) and `review-patterns-4` (the Genre menu).
- Next: Shape option A, the full rack with drawn curves and the remaining transforms.

### 2026-11-10: Shape rack, full (SAIN-37, PR C)

- `dstudio_core::shape` now has all 16 controls: Octave, Voices, Density, Length, Velocity, Vary, Nudge, Repeat,
  Air, Sub, Spread, Tension, Inversion, Arp, and the arp's Pattern and Octaves. Each one has a base value and a
  drawn curve (one offset per beat). Shapes saved before this change load unchanged.
- `shape_rack.rs` holds the rack rows (click a label to choose the curve to edit). The piano roll toolbar has
  Shape (draw), the Pencil, Steps and Ramp brushes, and Reset. The curves are drawn into the piano roll's wgpu
  draw list. A stroke or a slider drag is one undo step.
- Review states: `review-patterns-5` (Velocity and Density curves) and `review-patterns-6` (Air, a Tension
  curve, and the arp).

### 2026-11-11: Clip renders through plugins (CHR-38)
- Consolidate's sibling renders (Bounce to new track, Export audio) now render tracks with VST3, AU and CLAP plugins
  and instrument plugins. The UI thread prepares the instances in the private engine, one per tick, from the live
  instances' current state; the worker renders; the engine is dropped on the UI thread. New engine entry points
  `se_plugin_prepare`, `se_plugin_save_state`, `se_plugin_set_detached` (engine/README.md "Plugins in offline renders").
- The render honours plugin delay compensation (renders L more frames, drops the first L) and the project tempo.
- Self-test section "clip render plugin", ctest `offline_*`, `tests/clip_render.rs`, `dstudio_offline_plugin_bench`.

### 2026-11-09: Renamed to Device Studio (user-facing)

- Window title, binary (`device-studio`), built-in device vendor, preferences folder
  (`Device Studio` / `device-studio`), recording temp folder, CLAP host name, Core Audio aggregate and
  PipeWire stream names, assistant prompt and README/docs now say Device Studio.
- Projects save as `Name.dsproj/` with format `device-studio-project`, by default in `~/Documents/Device Studio`.
  (Opening projects from before the rename and moving the old support and projects folders over were supported
  at first, then removed on 2026-11-11: open old projects in an earlier build and use Save As with a `.dsproj`
  name, and move any projects kept in the old projects folder into `~/Documents/Device Studio` or point
  `DSTUDIO_PROJECTS_DIR` at it.)
  The macOS bundle id is `com.devicestudio.app` (microphone permission is asked again once).
- Internal names use `dstudio` (`dstudio-*` crates, `dstudio::` namespace, `dstudio_engine.h`,
  `DSTUDIO_*` CMake options and env vars, `DStudioTest*` test plugins, `studio.dstudio.test.*` ids).
  Not `device`: it already names the effects/instruments concept. The GitHub repo was `chrislaupama/device`
  (transferred to `devicedaw/device` on 2026-11-12).

### 2026-11-10: Linux audio runs in CI; Linux plugin windows; Windows CI GPU memory

- Linux CI starts a headless PipeWire graph (`tools/ci/headless-pipewire.sh`: null sink + `pw-loopback`
  to a virtual source). The device tests now open real PipeWire streams instead of skipping, and the
  new opt-in `device_duplex_loopback_take_lands_on_the_clicks` records a click track back through the
  loopback: every click lands sample-exact on its timeline position. The app also runs
  `--self-test-audio` there (265/265).
- Fix found by the loopback test: when one PipeWire stream missed a cycle (an xrun), the duplex input
  ring kept the extra cycle forever, so every later take landed one quantum late. Both streams now
  share a `node.group` (one clock), and `FrameRing` re-syncs after a window of 32 cycles that is off
  by more than half a quantum (`dstudio_frame_ring_bench`: no measurable cost). WASAPI keeps the old
  policy (separate clocks; re-sync off).
- Linux plugin editor windows (X11): `plugin_editor_x11.cpp` plus a main-thread run loop
  (`run_loop.cpp`) dispatched from `se_plugin_idle`, serving VST3 `Linux::IRunLoop` and CLAP
  `posix-fd-support` / `timer-support`. `DStudioTestGui.clap` is cross-platform now; the Xvfb test checks
  size, timer and fd callbacks, close box, re-open and retire. Dragonfly Room (CLAP, VST3) and an LSP
  CLAP open and run by hand. The app's "Open device window" button is enabled on Linux.
- Windows CI self-test crashed out of GPU memory (WARP) partway through: the runner's window is
  occluded, so presenting never blocks and frames queued faster than WARP drew them. The app now keeps
  at most 2 frames in flight (`gpu::Renderer::end_frame`, after each Slint frame); the self-test
  prints how many frames had to wait. No cost when the GPU keeps up (0 waits on Linux, frame times
  unchanged).
- Still open: WASAPI has never run against an audio device (the hosted Windows runner has none);
  Linux editors pass no HiDPI scale to plugins.

### 2026-11-10: spec-driven workflow and agent skills

- `specs/` holds specs for non-trivial work (`specs/README.md`: write, plan, build, verify, with a stop for agreement
  after the spec and after the plan), templates in `specs/_template/`, and `specs/principles.md`. Spec 001 is the
  worked example.
- `AGENTS.md` is the entry point for coding agents; codebase skills live in `.agents/skills/` (commands, C ABI and
  audio thread, built-in devices, UI, benchmarks, pull requests, plus the spec phases and bug fixing).
  `python3 tools/agents/check_skills.py` fails when a skill names a file that no longer exists.

### 2026-11-11: return tracks and sends, part 1: core (spec 002)

- Spec `specs/002-return-tracks-and-sends/` (spec, plan, tasks). Return tracks are `TrackKind::Return` in
  `Project::tracks`, always after the ordinary tracks (at most 16); `Track::sends` (`TrackSend`: return, level 0..+6 dB,
  pre/post fader) and `Track::output` (a return, or the master). Commands `SetSends` (level drags coalesce per track)
  and `SetTrackOutput`; removing a return removes the sends to it and resets outputs to it in one undo step. Clips,
  input, arm, monitor and instrument plugins are refused on returns. Old projects load unchanged; damaged routing is
  repaired on load. The snapshot carries the routing; single-track renders stay dry.
- Not yet: the engine ignores the routing (returns publish as empty tracks) and the app has no UI for it. Next: engine
  (spec 002 T4-T8), then the UI (T9).

### 2026-11-11: transport bar tempo, time signature and key

- The transport bar's BPM, TAP, Key and Sig fields were display-only; they now edit the project
  (`src/transport_fields.rs`, `ui/transport.slint`). Tempo: drag right or up (1 BPM per point), double-click to type
  (two decimals kept, shown when not whole), or tap (the average of up to eight taps; a pause over 2 s or a sudden
  change of pace starts over). A drag or a tap series is one "Tempo Change" undo step whatever its length. Sig opens a
  menu of twelve common signatures; Key opens a picker (Major / Minor, twelve roots, No key) that sets
  `Command::SetProjectKey`, which the composer, Shape and key-following devices already read.
- A change of pace while tapping starts a new undo step. Keyboard: in the open Sig menu Up/Down and Enter or Space;
  in the open key picker the arrows move over the roots, Enter or Space picks, M switches Major / Minor, Delete or
  Backspace is No key (not while Settings or a dialog is open). Both openers and every choice have accessible default
  actions. Opening or replacing the project drops a tempo gesture in progress.
- Shift+T taps the tempo (`transport.tap_tempo`). The tempo field's accessible default action opens the typed editor
  and its increment / decrement step one BPM. A typed tempo takes an optional "bpm" suffix and refuses other text;
  typing or dragging the tempo ends a tap series.
- Self-test section `transport_fields_steps`; review states `review-transport-sig` and `review-transport-key`.

### 2026-11-11: return tracks and sends, part 2: engine (spec 002)

- `se_session_publish_v9` (v8 + `se_track_route`, `se_send_desc`, `SE_MAX_RETURNS` 16); `Engine::publish` in Rust
  now publishes v9. Each return owns a preallocated stereo bus; sends tap pre-fader (after the chain) or post-fader,
  outputs replace the master path. Order is a topological sort over routing and sidechain edges (only sidechain
  edges are cut on a cycle). Mute/solo: muted tracks send nothing, soloing tracks keeps returns playing, soloing a
  return plays only soloed returns.
- Delay compensation aligns every input of every bus (ADR 0004 note): main line to the earliest destination, edge
  lines for later ones. Without latent returns no edge line exists; sessions without routing render bit-identically.
- Tests: `engine/tests/test_routing.cpp` (9), `crates/dstudio-engine/tests/routing.rs` (2). Bench: "Returns" table in
  `dstudio_engine_bench`.
- Next: the UI (spec 002 T9): Returns pill and rows, return strips, Sends sections, Out menu.

### 2026-11-11: track rename

- Double-click a track's name in its header, in the Devices tab's inspector or in the Clip tab's title to rename it
  (`TrackName` in `ui/track_header.slint`, `Controller::rename_track`): Enter or clicking away commits, Escape
  cancels, surrounding spaces are dropped and an empty name keeps the old one. `Command::RenameTrack` already existed.
- The field commits to the track it opened on, also when the selection moves first, and a press in the lanes or a
  clip editor commits it (`Controller::press_epoch` moves the focus back to the shortcuts). The name's accessible
  default action opens the field, and ⌘R (`track.rename`, a track selected and no clip) opens the selected track's
  header field, scrolled into view (a row taller than the lanes is centred).
- The open field mirrors its text to `Controller::rename_draft`; when the bottom panel holding it goes away (tab
  switch, mixer, selection cleared) `push_models` commits the draft, since the field never sees its focus loss, and
  gives the keyboard back to the shortcuts. A field records its draft as soon as it opens, so an untouched one counts.
- Rename and draft calls carry the `doc_epoch` the field opened in (`Studio.doc-epoch`): when another project
  replaces the open one (Open, Live Set import) the field closes and a late commit from it renames nothing.
- Undo of a rename is `Command::RestoreTrackName`, which puts the old name back exactly (an imported name over the
  128-character limit included). It is never deserialized, so the assistant cannot send one.
- Self-test section `track_rename_steps` drives the inspector name with real double-clicks and keys.

### 2026-11-11: piano roll velocity lane

- The velocity button in the piano-roll toolbar opens a 68-unit lane under the note grid (the grid gives up that
  height). Each note has a stem from the lane floor to its velocity (1 to 127). Dragging a stem moves the velocity
  of that note, or of the whole selection when the note is selected; a press on empty lane paints the stems the
  pointer sweeps across (the selection only, when there is one). Each gesture is one "Note Velocity" undo step.
- Code: `pianoroll.rs` (`VEL_H`, `vel_y`/`vel_at`, `PrDrag::Velocity`, `pr_vel_pointer`, `paint_velocity`, the
  `vel_lane` draw). Review state `review-pr-velocity`; self-test section "velocity"; unit test
  `velocity_lane_maps_and_paints`.

### 2026-11-11: MIDI input, engine side (spec 003)

- Spec `specs/003-midi-input-and-recording/` (spec, plan, tasks). This first part is the engine and the C ABI; the
  app side (R/I on instrument tracks, Settings › MIDI inputs, recorded MIDI clips) follows.
- Engine: MIDI input backends (Core MIDI, Windows `midiIn*`, ALSA sequencer, stub) behind `MidiBackend`;
  `MidiInputHub` (per-port SPSC queues, normalisation, held-note release on close); routing in `render_block` to
  armed/monitoring instrument tracks, else the focus track; `LiveSynth` plays the built-in Synth live; capture ring
  with latency compensation and loop folding. `se_midi_*` in the header, `Engine::midi_inputs` and friends in Rust.
- Core: `SetTrackArm` / `SetTrackMonitor` accept instrument tracks.
- Tests: `engine/tests/test_midi_input.cpp`, `crates/dstudio-engine/tests/midi_input.rs`; bench: "MIDI input"
  table in `dstudio_engine_bench`.
- Not verified on hardware yet: Core MIDI with a real keyboard (Mac mini), WinMM (CI build only).

### 2026-11-11: MIDI recording, app side (spec 003)

- Core: `midi_record` turns a pass's captured note events into one `AddMidiClip` per armed instrument track (clip
  from the start bar to the bar after the last note or stop; looped passes cover the loop and overdub).
- App (`midi_in.rs`, `recording.rs`): R and I work on instrument tracks, and only armed or monitoring instrument
  tracks play the keyboard (selecting a track does not); record starts MIDI capture (MIDI-only passes start the
  transport themselves) and stop adds the clips to the pass's single "Record" undo step, after any audio takes; the
  live "Recording" clip draws the notes as they are played. Settings › MIDI lists the inputs (activity light, on/off switch, preference
  `midi.disabled_inputs`); ports are rescanned every 2 s (every 100 ms while that page shows). Self-test and
  screenshot runs never open real ports.
- Review states: `--state review-midi-recording`, `--state review-settings-midi` (fake input list).
- Self-test: instrument R/I steps and a recorded MIDI pass (inject, live clip, stop, clip and notes, undo).

### 2026-11-11: timeline shortcuts

- Default keymap actions that resolved but did nothing are wired: ⇧⌘T `track.add_instrument` (new Instrument track,
  selected), ⌘R `clip.reverse` (MIDI notes mirrored in the clip as one "Reverse Clip" step; with the clip's loop on,
  the part before the loop and the loop itself are each mirrored in place, so every note that played still plays; audio clips toggle
  `ClipWarp::reverse`; step patterns are left alone with a status message), ⌘L `transport.loop_selection` (loop exactly
  the selected clip or section, turned on; with nothing selected ⌘L still toggles the loop), ⌘D `section.duplicate`.
  The key context now reports `section_selected`, so the section bindings resolve at all.
- Still unwired: `tool.scissors` (T) and the range actions (`range.duplicate`, `clip.split_at_range`): there is no
  scissors tool or range selection yet.
- Self-test section "shortcuts" (real key presses); unit test `reversing_mirrors_notes_in_the_clip`.

### 2026-11-11: master mute and bottom panel collapse

- `Project::master_mute` (saved only when on) and `Command::SetMasterMute` ("Master Mute Change"). The snapshot sends a
  muted master as gain 0 with no master volume lane, so automation cannot bring it back; the fader keeps its value.
  The mixer's master M toggles it, and the timeline's master row dims and reads "Master (muted)".
- The collapse button in the bottom panel header (Clip/Devices and the mixer) shuts the panel to its tab row and reopens
  it at the height it had (`Controller::toggle_bottom_collapse`, src/splitters.rs). Like the splitter it is a view
  change saved with the project, not an undo step; a panel shut by dragging reopens at its default height.

### 2026-11-11: return tracks and sends, part 3: app (spec 002)

- `crates/dstudio-app/src/routing.rs`: the Returns pill (view state, saved as `hide_returns` in the preferences),
  the Add track menu (Audio, Instrument, Return track; the timeline and mixer buttons open it, Cmd+T still adds an
  audio track), the add-send menu (existing returns, then "New return track"), the Out menu, send edits.
- Timeline: return rows are pinned above the master row (`View::pinned_from` / `pinned_h`; the pinned band is cut
  off in a very short timeline, leaving half a track row of scrolling lanes). They have no R button and no expanded
  automation rows, and take no clips.
- Mixer: return strips after the track strips with a divider; the Sends chevron expands every strip's Sends section
  (one slider per send). Channel strip: the Sends tab (knob, Pre switch, remove), Out lists Master and the returns,
  In reads "Return" on a return track. `Studio.strip-tab` makes the strip tab reachable from review states.
- Send lists scroll with the wheel when they outgrow their room (the Sends tab, and the mixer's Sends section, which
  takes at most the room under the insert pill). A held send knob is one undo step however long it pauses
  (`Document::hold_coalescing`, sealed on release). Pinned return automation rows stop at the master row.
- Stems are dry: a stem pass clears every track's sends and output (`dialogs::stem_snapshot`), so a track routed
  into a return still renders. Return tracks are renamed like any track (double-click the name).
- Review states `review-returns` and `review-returns-strip`; self-test section `returns_steps`.

### 2026-11-11: export at 44.1 or 48 kHz

- The Export dialog's 44.1 kHz / 48 kHz switch now sets the rate of the Mixdown and Stems files; before, it showed a
  placeholder and every file had the engine's rate. The default is the rate nearest the engine's (48 kHz at 47 kHz
  and up). The size estimate follows the picked rate. Project exports stay at the engine rate, which the Live set
  records.
- `src/resample.rs`: a polyphase Kaiser-windowed sinc converter (128 taps, about 85 dB stopband, cutoff at 93 % of the
  lower Nyquist frequency) for rate pairs whose ratio reduces to at most 2048 output steps (44.1 / 48 kHz and their
  multiples). The render happens at the engine rate and is converted once per file.
- Tests: `resample::tests` (pitch and level both ways, 18 kHz passes, 23 kHz stopped going to 44.1 kHz, channels
  stay apart, odd ratios refused) and `the_export_rate_follows_the_engine_until_one_is_picked`. The self-test exports
  the mix again at the other rate and checks its rate, length in seconds and level against the first file. Review
  state `review-export-44k`.

### 2026-11-11: export the loop region

- The Export dialog's Range pill is now a menu: Full project (bar 1 to the end of the last clip, plus the 2 s tail, as
  before) or Loop region. The loop region renders from its start for exactly its length, with no tail, so the file
  loops seamlessly; it can be exported whether or not looping is on. The bars readout ("Bars 3–4") and the size
  estimate follow the range, and Stems use it too. A project without a loop region falls back to the full project.
- Escape or a click outside closes the menu without closing the dialog.
- Tests: `the_range_text_counts_the_bars_the_loop_touches` and
  `the_loop_range_renders_the_loop_exactly_and_falls_back_without_one`. The self-test sets a loop over bars 2-3, picks
  Loop region in the menu, checks the readout and estimate, exports it and checks the file's length and sound. Review
  state `review-export-range`.

### 2026-11-12: Device Studio GitHub organization

- Transferred the existing public repository to `devicedaw/device`, preserving its history, branches and issues.
- Updated the README badges and clone command, private security-report links, release-provenance examples and
  pull request media guidance to the organization URL. The old repository URL redirects to the new location.
- The project website is https://devicedaw.github.io/. Repository ownership and documentation links changed;
  application code and CI behavior are unchanged.

### 2026-11-12: channel strip trim, width and mono (spec 005)

- The channel strip's Trim, Width and Mono controls work (they were placeholders). Trim is ±24 dB in 0.1 dB steps,
  width 0-200 % (100 % unchanged), and Mono folds the track to mono whatever the width. Double-click resets a knob; a
  held knob drag is one undo step ("Trim Change", "Width Change"; the switch is "Mono Change"). Return tracks have
  them too. Saved per track as `trim` (dB), `width` and `mono`, left out of the file when neutral.
- Core: `Track::trim_db` / `width` / `mono`, `Command::SetTrackTrim` / `SetTrackWidth` / `SetTrackMono`.
  Bounce-in-place and material renders are taken before them (the track keeps its settings); stems keep them.
- Engine: `se_session_publish_v10` adds `se_track_strip` entries (only for tracks that are not neutral). Trim, width
  and mono fold into one 2x2 matrix per track at publish time, applied in place after the insert chain and before
  pre-fader sends, the fader and pan (`kernel_strip`). A neutral track is untouched, bit for bit.
- Tests: `engine/tests/test_strip.cpp`, `crates/dstudio-core/tests/strip.rs`, self-test section `strip_steps`.
  Bench: `dstudio_engine_bench` "Channel strip" table. Review state `review-strip-trim`.

### 2026-11-12: custom plugin folders

- Settings › Plugins › Add folder works (it was a placeholder): it opens a folder picker, keeps the folder in the
  preferences (`plugin_folders`) and checks for new plugins, so what the folder holds shows up. Custom folders are
  listed after the standard ones with a "Custom" badge and a remove button; the standard ones can't be removed. A
  folder that is gone shows the "Missing" badge and is skipped by the scan. "Check for new plugins" and "Rescan all
  plugins" include them, and removing one drops the plugins only it held. A folder already scanned, or whose path the
  scanner can't take (a ':' on macOS and Linux), is refused with a status message. Folder changes during a scan queue
  one more check.
- Engine: `dstudio_engine::scan_plugins_in` passes extra folders to the scanner process first in its
  `$DSTUDIO_PLUGIN_PATH` (no scanner change).
- Tests: `scanner_searches_custom_folders` (a copy of the test gain CLAP in a temp folder is found, a missing folder
  is skipped, and the plugin goes when the folder does), `custom_plugin_folders_are_added_once_and_never_shadow_a_standard_one`,
  the preferences round trip, and self-test section `plugin_folder_steps`. Review state `review-plugin-folders`.

### 2026-11-12: Device public name

- Public organization/profile, website, current docs, README hero and sharing artwork use **Device**.
- Desktop windows, menus, update text, export creator and audio/MIDI/plugin host display names use Device.
- macOS bundles are `Device.app`; release titles, download archives, Windows installer/shortcuts and
  Linux launcher labels use Device. Windows upgrades remove legacy default shortcuts.
- Existing `.dsproj` format, preferences/cache/project/scratch paths, executable, crate names,
  platform identities and installer AppId remain stable; see `docs/building.md` › Compatibility names.
- Historical entries retain the name used at the time. See spec 004 for requirements and verification.

### 2026-11-12: return tracks and sends in the Live set export (spec 006)

- Export › Project now writes return tracks and sends into the Live set (they were dropped). Each return is a Live
  return track with its volume, pan and on/off state; every track has one send per return at its level. A track whose
  Out is a return is "Sends Only" with a full send. Tracks are still rendered dry.
- A return with devices that a playing track feeds is also rendered (wet) onto "<return> (rendered)", and its Live
  return is written turned off so nothing sounds twice. `stem_snapshot` given a return solos it for that pass.
- Approximations, each listed per track in the notes file: sends above 0 dB are set to 0 dB (Live's maximum), and a
  pre-fader send on a rendered track becomes post-fader with its level divided by the track volume.
- `live_set::validate` checks one send per return on every track, levels in range, returns last and the pre/post
  list. Opened in Live 12 later (spec 006, T5).

### 2026-11-12: making MIDI clips from the timeline

- Double-click an empty spot on an instrument track's lane: a one-bar MIDI clip in that bar (on the beat while snapping
  is off or bypassed), moved past a clip it would start inside and cut short rather than running into the next one.
  It is selected and opens in the piano roll, so notes can be drawn straight away. A double-click on a clip opens it
  in the Clip tab. Double-clicks in the lanes are timed by the app (500 ms from the first click's release), not by
  Slint, because the first click often selects a track and rebuilding the panels for it can outlast Slint's window.
- Right-click on an empty spot: Insert MIDI clip (instrument tracks) and Paste (when the copied clip fits the track),
  both acting at that spot.
- ⌘⇧M now opens the new clip in the piano roll (the Clip tab used to say "No clip selected").
- New Create menu in the menu bar: Audio Track (⌘T), Instrument Track (⇧⌘T), MIDI Clip (⇧⌘M).
- Tests: `double_click_on_an_empty_instrument_lane_makes_a_clip_ready_for_notes`,
  `a_new_clip_fits_between_its_neighbours`, `the_empty_lane_menu_inserts_and_pastes_where_it_was_opened`.
- From a hand walkthrough on a Mac (new project, clips, notes, play, sections, save and reopen):
  - The piano roll showed only the first of several notes added one after another until the panel was switched
    away and back. The bottom panel's rounded corners make Slint keep it as a cached picture (a layer) that it redraws
    only when a property it read changes, and drawing new notes into our own texture changed none. The renderer now
    hands its texture to Slint again whenever the picture changed (a new `Image`, which Slint never treats as equal),
    and skips drawing when nothing changed; the timeline gets the same. Self-test section `note_redraw_steps` checks
    the screen itself (a snapshot through Slint's caches): before the fix only the first of three notes showed.
  - ⇧⌘M and Create › MIDI Clip with the playhead inside a clip stacked a second clip exactly on top of it. The new
    clip now goes after the clips at the playhead and stops at the next one (`insert_at_the_playhead_never_stacks_clips`).
  - A double-click that makes a clip or renames a section no longer moves the playhead (the first click's seek is
    taken back), and renaming a section keeps the clip open in the Clip tab.
  - Saving names the project after its folder (the title and `project.json` used to stay "Untitled"), and the window
    title says "Edited" while there are unsaved changes.

### 2026-11-12: return tracks and sends read as one pair

- A return track is the shared effect track ("Return A"); a send is how much of one track goes into it. Every
  ordinary track now has a send slot for every return, so the two always appear together: the channel strip's Sends
  tab shows one knob per return (two to a row, like the Input tab) with the return's name, its dB value and a
  Post / Pre chip, and the mixer's Sends section one row per return on every strip. A slot with nothing sent is
  silent and dim; moving it stores a post-fader send ("Send Level Change"), double-clicking sets 0 dB.
- The "+" beside Sends (Sends tab and mixer strips) adds the next lettered return ("Add Return Track") and keeps the
  track selected; the add-send menu is gone. With no returns, the Sends tab shows a dim "Return A" placeholder that
  creates the return and a 0 dB send, and the Timeline's Returns pill adds Return A.
- Mixer: a send row's letter tag opens its options: Post-fader, Pre-fader, Reset to 0 dB, Remove send.
- Out lists Master only (send to a return to share an effect); a track an older project routed into a return lists
  that return too, so it can be moved back. Spec 002 is updated to match.
- Tests: `every_return_is_a_send_slot_on_every_track`, `moving_a_silent_send_turns_it_on`,
  `returns_pill_and_out_menu`, and the self-test's returns section rewritten for the new flow.
- Not yet: sends from one return track into another (needs engine routing and solo rules), and return rows in the
  timeline without a pan knob.

### 2026-11-12: automate any device control, mute and device on/off

- Every device control's right-click menu starts with "Automate <parameter>": built-in device knobs, buttons, choice
  switches and menus, plugin cards, and every Synth control (knobs, faders, pills, switches, mod matrix). A device's
  power switch offers "Automate On"; the channel's volume, pan and M (track header, inspector, mixer) and the
  inspector's trim, width and mono offer "Automate <name>". Choosing one shows the lanes with that parameter.
- New lane targets: Track › Mute, Trim, Width, Mono and <device> › On (listed last under each device in the lane
  picker). Mute, Mono and On are stepped: a value holds until the next point. Built-in choice parameters are stepped
  too. The M button, the inspector's trim, width and mono, and power switches follow an active lane; clicking a switch
  while armed and playing writes one step at the playhead. Bounce to new track now carries the strip's trim, width and
  mono (and their lanes) over to the new track, since the render is taken before them.
- Lane labels read in the parameter's own units, taken from the device's own text (Hz, dB, ms, ct, choice names,
  On/Off, the Synth's legacy parameters in Hz, ct, dB, ms and %), and a hovered or dragged point shows its value.
- Engine: `se_auto_lane_desc.flags` (was padding) with `SE_AUTO_FLAG_STEPPED`; `SE_AUTO_MUTE` (per-sample gain before
  the fader, replaces the static mute), `SE_AUTO_DEVICE_ON` (per block, replaces `enabled`, with a bypass delay line
  so switching keeps delay compensation) and `SE_AUTO_TRIM/WIDTH/MONO` (per sample, replace the strip settings).
  Tests: four engine tests in `test_automation.cpp`, core `switch_lanes_*`, app `automation::tests` (units, picker,
  right-click menus, switches and strip controls following lanes).

### 2026-11-13: Fine Signal public artwork

Applied the selected fine blue dot material to the public README, feature and sharing artwork.
The source texture and exact generation prompt live in `docs/art/textures/`; the HTML renderer
uses it at lower strength behind feature and architecture cards. App source, screenshots,
installation identities and settings are unchanged. The website uses compressed versions of
the same material in its own repository.

### 2026-11-14: export to MP3

- The Export dialog's Format segments now pick WAV or MP3 for Mixdown and Stems. With MP3 the second segments pick the
  bitrate (192 or 320 kbps, 320 by default) in place of the bit depth; the sample rate and range choices work as for
  WAV, the Name field ends in ".mp3", and the size estimate follows the bitrate. A Project export (Live set) stays WAV.
- `src/mp3.rs`: constant-bitrate joint stereo through LAME (`mp3lame-encoder` 0.3.0, LAME built from source by
  `mp3lame-sys`, LGPL), quality setting 2, with LAME's Info tag in the first frame so decoders trim the encoder delay
  and padding and the file has exactly the rendered length.
- Tests: `mp3::tests` encodes one second of a sine at both bitrates and reads it back through the engine's MP3
  decoder (same frame count, peak within 0.05 of the source, size within four MP3 frames of the estimate).

### 2026-11-14: Resample in the audio clip editor

- The Resample button in the audio clip editor's title row (a placeholder until now) renders the open clip through its
  track's devices, as Bounce to new track (⌘B) does: rendering onto the same track would run the devices twice, so the
  printed clip lands on a new "<track> (Bounce)" track below, at the same time and with the track's fader and pan, and
  the source clip is disabled. The source file stays on disk, the render covers the whole clip (not only the visible
  range) and runs in the background, and the result is one undo step.
- `Controller::resample_open_clip` (src/clip_render.rs). Self-test: the audio clip editor section presses Resample,
  checks the new track, the disabled source and the undo label, then undoes it in one step.


### 2026-11-15: dithered public artwork

The fine blue dot material behind the README, feature and sharing artwork is replaced by an ordered-dither
material: `tools/art/dither.mjs` (no dependencies) computes a bloom toward the lower right with one faint sine cycle,
quantises it to four colours from the app's tokens with an 8x8 Bayer matrix and writes small palette PNGs to
`docs/art/textures/`. `art.css` shows each texel as a crisp 3 px square (`image-rendering: pixelated`), so the pattern
survives GitHub scaling the images down. The generated bitmap and its prompt are gone. The website uses
`dither-site.png` from the same script and draws its sine waves dithered too. App views are unchanged.

### 2026-11-20: ASIO on Windows

Windows gets a second audio backend: installed ASIO drivers are listed in Settings › Audio as "<driver> (ASIO)"
and play and record through the driver, at the driver's buffer sizes and latencies (spec 011). The Steinberg ASIO SDK
(GPLv3 since 2025-10) is downloaded by CMake and checked by SHA-256; only its headers are used.
`windows_audio_device.cpp` picks WASAPI or ASIO per setup (`asio:` ids), `asio_device.cpp` drives the driver,
`asio_convert.hpp` converts its sample formats. Checked with FlexASIO on the Windows test PC (its WASAPI backend; the
default DirectSound backend stalls after a second, a FlexASIO issue). No hardware ASIO driver tried yet.

### 2026-11-20: edit tools

The timeline header's tool button opens its menu: Selector, Marquee tool and Scissors (spec 012). T toggles Scissors
with the tool used before. The Marquee tool drags a time range across tracks (snapped, drawn over their lanes);
Delete, ⌘X, ⌘C, ⌘V, ⌘D, ⌘E and ⌘L act on it, each one undo step. Range edits live in `dstudio_core::range`: they split
clips at the edges on a copy of the project first, so the batch carries every id and redo is exact, and clips that
can't be split (warped, reversed, patterns) stay whole. Scissors click splits the clip under the pointer at the snapped
position. App side: `src/tools.rs`; review states `review-tool-menu` and `review-marquee-range`; self-test section
`tool_steps`; core tests `tests/range.rs`.

### 2026-11-20: default instrument for new instrument tracks (spec 013)

- Settings › MIDI › Default instrument works (it was a placeholder that always read "Synth"). Its menu lists Synth,
  Sampler, Pad Sampler and Drum Rack, then the instrument plugins of the last scan under "Plugins" (by name, with
  their format); a long list scrolls. The choice is an app preference (`midi.default_instrument`), saved at once.
- Every empty-track path (⇧⌘T, Create › Instrument Track, the add-track entries in the timeline and the mixer) goes
  through `Controller::add_instrument_track` (now in `src/default_instrument.rs`): one "Add Instrument Track" step
  that adds the track named after the instrument and, unless Synth, sets its instrument. Synth makes exactly the
  track it made before. A MIDI clip dragged from the Files browser onto empty space makes its track the same way.
- A chosen plugin the last scan didn't find shows "Missing" in the dropdown; new tracks play the Synth with a status
  message, and the choice is kept for when the plugin is back. A preferences entry that doesn't parse loads as Synth
  without losing the rest of the file.
- Tests: `default_instrument::tests` (Synth unchanged, built-in named and undone in one step, missing and found
  plugin), `files::tests::a_dropped_midi_clip_gets_the_default_instrument`, `prefs::tests::a_default_instrument_round_trips_and_bad_entries_load_as_the_synth`, self-test section
  `default_instrument_steps`. Review states `review-default-instrument` and `review-default-instrument-missing`.

### 2026-11-20: Search settings (spec 014)

- The Search settings field at the top of the Settings sidebar works (it was drawn only). Typing filters the sidebar to
  the pages with a match, packed together, and highlights the matching rows on the open page; when the open page has no
  match the first matching page opens. A setting matches by its label or a few keywords ("latency" finds Sample rate,
  Buffer size and Plugin delay compensation). Nothing matching shows "No settings match your search". Escape clears
  the text (and closes Settings when it is empty), ⌘F puts the cursor in the field, and the text clears on close.
- `src/settings_search.rs` holds the table of settings (page, label, keywords). Each highlightable row in
  `ui/settings.slint` is a `SearchHit`, and a test compares the two so they can't drift apart.
- Fixed on the way: closing Settings with the cursor in one of its search fields (this one or Shortcuts' own) left the
  keyboard with the field, so no shortcut worked until something else took the focus. The key handler now takes the
  focus back when Settings closes.
- Tests: `settings_search::tests`, self-test section `settings_search_steps` (incl. ⇧⌘T working after closing with the
  cursor in the field). Review states `review-settings-search` and `review-settings-search-none`.

### 2026-11-20: timeline zoom sliders

The two sliders in the timeline header, painted until now, work: the horizontal one follows and sets the zoom (log
scale from half the default zoom to the closest), the vertical one sets every shown track's height (0.75 to 6 times
the default row), both as view changes, not undo steps. Double-click resets either; the clip editor's pair gains the
same double-click. `ZoomSlider` moved to `ui/widgets.slint` for both headers; mapping in `src/fit.rs`. Self-test
section `zoom_slider_steps`.
### 2026-11-20: note audition
### 2026-11-20: full-height assistant

The assistant header's layout button (a placeholder until now) toggles the docked panel between the timeline row and
the full window height; at full height the bottom panel and the mixer end where the assistant begins, so nothing
overlaps. Saved with the preferences (`assistant_full`). Layout in `ui/app.slint` (`chat-full`, `chat-h`,
`bottom-w`, which the layout anchors report). Review state `review-assistant-full`; self-test `assistant_full_steps`.

The piano roll already previewed a pressed key, a note being drawn and a note dragged to another pitch, but only
while the mouse was down, and a plain click on a note was silent. Now a click on a note plays it too, and a released
preview keeps sounding until the note has played its length, capped at one second (`AUDITION_CAP_S`); a click on the
keyboard sounds at least a quarter of a second. Previews go through the engine's preview path, so nothing is recorded
or added to the undo history. `pr_audition`, `pr_preview_release` and `pr_preview_tick` in `src/clip_editor/pianoroll.rs`; the
poll timer ends released previews. Self-test: the audition steps in `midi_steps`.

### 2026-11-20: sends between return tracks

A return track sends into the returns after it (spec 016): a delay return into a reverb, a reverb into a shimmer.
Signal always flows down the return list, so sends can't loop; a return move that would turn a send upward is
refused and the status line names the send. The mixer's Sends section shows on return strips (a row for each later
return, on that return's line) and a selected return's Sends tab has a knob for each later return, with the same
Post / Pre, dB readout, tag menu and undo as ordinary sends. Return sends are saved in the track's existing `sends`
list (`SCHEMA_VERSION` stays 1); a hand-edited upward or looping send is dropped on load, and builds before this one
drop return-to-return sends when they open a project.
- Engine: one solo rule for returns and groups. A soloed bus is heard with the buses it feeds (which take only what
  comes down that path); buses feeding it keep sending without being heard. Before, soloing a return silenced a
  group's send into it. `SendNode::live` is computed when the graph is built; with no bus soloed nothing changes.
- Live set export: return sends into later returns are written as active Live return sends, a rendered return's
  audio track carries its sends, no send goes into a rendered return, and a rendered return's audio includes the
  returns feeding it. The notes list them.
- Tests: `tests/return_sends.rs` (core), five `routing_*` engine cases (pre/post, solo with returns and a group,
  chained delay compensation, RT-guarded export parity), app unit tests, self-test `return_send_steps` and the
  Project export section. `bench_render` gets a "+ A into B" Returns row. Review states `review-return-sends` and
  `review-return-sends-strip`.
### 2026-11-21: assistant key and devices

The assistant no longer needs `ANTHROPIC_API_KEY` (which a Finder-launched app never sees): with no key, its panel
asks for one and keeps it in the system keychain (`src/api_key.rs`, the `keyring` crate: Keychain, Credential Manager,
Secret Service over zbus); "Remove API key" under the greeting deletes it. The variable still wins, for development.
The self-test uses an in-memory store and never touches the keychain. The model now sees each track's chain
(`devices`, `instrument`, with only the parameters changed from their defaults), sends, output, lanes and the
project's audio files, and can `add_builtin_device` (effects into the chain, instruments onto the track) and
`load_sample` besides any edit command (device parameters, sends, automation, audio clips). The built-in device
catalogue (44 devices, about 2000 parameters) goes into the system prompt as a cached block instead of every turn's
state. Still to do: one run against the live API.
### 2026-11-20: Bounce Track in Place

Clip menu › Bounce › Bounce track in place prints the clip's whole track (spec 017): every enabled clip rendered
through its devices, before the channel strip, to one audio clip from the first clip's start; the track becomes an
audio track holding it, keeping its name, colour, mix, sends, output and lanes, with its effects and instrument kept
but switched off. One undo step through a new `Command::ReplaceTrack`, which swaps a track for a new version of
itself at the same place and id (removing and re-adding would drop references to it). The render reuses the clip
render path (`ClipOp::BounceInPlace`). Core tests `tests/bounce_in_place.rs`; self-test `bounce_in_place_steps`.

### 2026-11-20: tempo changes in the core and engine

A song can change tempo (spec 015, first of three pull requests). `Transport::tempo` holds sorted points (tick, BPM,
hold or ramp to the next point, linear in BPM over beats); `dstudio_core::tempo::TempoMap` integrates them exactly and
every conversion between ticks, seconds and frames goes through it, so notes, automation, the loop, fades and clip
starts stay on their beats. Warped clips get warp-map points at each tempo change and every sixteenth inside a ramp
(within 1 ms per beat in every mode, reversed clips mirrored in beats); unwarped clips keep their frames and their tick
length follows the map. Commands: `SetTempoMap` ("Edit Tempo Automation", "Delete Tempo Automation") and `SetTempo`
with an optional position (the point in effect there, "Tempo Change"). Projects with changes are saved as schema 2,
without as schema 1. The engine gets the map as segments in `se_session_publish_v12` and evaluates the same formula
for the metronome and for the tempo and song position built-in devices and plugins see. A song without changes
converts and renders exactly as before. Tests: `crates/dstudio-core/tests/tempo_map.rs`, `engine/tests/test_tempo.cpp`,
`rt_tempo_map_does_not_allocate`, `crates/dstudio-engine/tests/tempo.rs`; benchmarks: a "Tempo map" table in
`dstudio_engine_bench`, `cargo bench -p dstudio-core --bench tempo`.

### 2026-11-20: the tempo lane

Tempo changes get their editor (spec 015, second of three pull requests). The master row's lane picker lists
Song › Tempo above Master › Volume; the lane draws the tempo map in BPM on a scale fitted to its points (at least
40 BPM wide) and uses the lane gestures: click the line to add a point (the first one keeps the old tempo from bar 1
up to it), drag points in whole BPM (⌥ for hundredths and free time), Delete, Draw mode. A point's right-click menu
switches between "Ramp to Next Point" and "Hold Until Next Point". Each gesture is one `SetTempoMap` ("Edit Tempo
Automation"). The ruler shows a mark and the BPM at every point (an arrow on a ramp) whenever the song has changes;
clicking one shows the lane. The transport field shows the tempo at the playhead, follows it in playback and edits the
point in effect there ("Tempo Change"). Device readouts, "warp on", Smart Quantize and the recording's live clip use the
tempo at the playhead or the clip's start. App side: `src/tempo_lane.rs` and the Tempo target in `src/automation.rs`;
review state `review-tempo-lane`; self-test section `tempo_steps`.

### 2026-11-20: tempo changes in exports

The last of three pull requests for spec 015. Mixdown, Stems and render in place already rendered on the tempo map
(they render the published snapshot); a test now renders a project with a step offline and finds the click on the
frame the map gives its beat, in an export as long as the map says. Clip menu › Export MIDI writes a tempo event at
the clip's start and at each change inside it, a ramp as a step every sixteenth note holding that step's average tempo
(`smf::tempo_events`), so every step ends when it does in Device. The Live set export writes the tempo envelope with
an event per point (a step as two events at one beat, ramps as straight segments with an event every sixteenth) and
gives the rendered audio clips warp markers at every tempo change and ramp sixteenth they cross, so the set plays them
unstretched; `live_set::validate` checks the envelope's order and range. No set saved by the other application is in
the repository to confirm how it interpolates between envelope events, so the extra events keep every beat within
1 ms of Device's timing for a linear or a stepped reading (checked in `tempo_changes_become_an_envelope_and_render_markers`).
### 2026-11-20: Ask from a clip

The clip menu's Ask row (disabled until now) and ⌘K with a clip selected open the assistant with the clip as the
composer's context chip and the cursor in the composer (`Controller::ask_about_clip`). The panel may not exist yet when
Ask opens it, so the focus request waits for the next interface update (`AssistantState::focus_pending`) before it
bumps `chat-focus-epoch`, which the panel's composer follows. Self-test section `ask_clip_steps`.
### 2026-11-21: rename the project from the title bar
### 2026-11-21: main-window details

Audio track headers show I (input monitoring) like instrument headers: every recordable track has M S R I. A new
project's tracks are teal (audio) and orange (instrument), `ColorIndex::FIRST` / `SECOND`; later tracks keep taking
the next unused colour (coral, amber, ...). The piano roll's loop bar is the track colour at full strength, like the
clip header on the timeline. The clip sidebar's Shape tab is selectable on an empty MIDI clip, which still opens on
Patterns. Self-test: `header_monitor_steps` and a Shape check in the MIDI steps; the core test pins the colours.

Clicking the project name in the title bar opens a field (Return renames, Escape cancels, leaving the field renames).
A saved project's `Name.dsproj` folder is renamed on disk; media inside it, Open Recent and the window follow
(`Controller::rename_project`, `Document::relocate_media`, which moves only the absolute paths the open project uses).
An unsaved project keeps the name, and the first Save offers it. A name that is taken, empty, hidden or has a
character file systems refuse is refused with a reason (`check_project_name`); no undo step, as it is a file
operation. Review state `review-title-rename`; self-test `rename_project_steps`.
### 2026-11-21: track, lane and Add track menus

The track header menu is complete: Rename…, Duplicate track (⌘D), Duplicate with clips (⇧⌘D), Bounce track in
place, Show / Hide automation, Group track (⌘G), Delete track, then Audio, Instrument, Sampler, Drum and Return track,
which insert the new track right below (`track_menu_items`, `add_track_action`), then the colour grid: 43 colours,
14 a row, the track's own outlined (`TRACK_COLOR_GRID`); the first 13 palette indexes keep their colours, so saved
projects look the same. Copy effects (and Paste effects once something is copied) sit between Group track and Delete
track; group tracks show Group track and Ungroup (⌘⇧G) and no Bounce or effects rows. The empty-lane menu starts with Open <instrument> (the Devices view) and Insert empty MIDI clip on instrument
tracks, Paste when the copy fits, then the track menu. The Add track menu (timeline and mixer) is the general context
menu now, with the five add-track rows and their keys; the Group track row is gone (groups come from a selection).
Sampler and Drum tracks are instrument tracks playing the Sampler or the Drum Rack. A new project closes these menus.
Review states `review-add-track-menu` and `review-lane-menu`.


### 2026-11-21: help on every setting

Roadmap G12. Every working setting on Settings › General, Audio, MIDI and Plugins has an (i) after its name; hovering
it shows one sentence saying what the setting does, under the (i), in the step sequencer's tooltip style (long
sentences wrap). Greyed rows (the assistant and voice ones) say "Not available in Device." The sentences live in
`src/settings_search.rs` next to the search keywords, so search and help share one table; a test checks that every
row on those pages has one, in one short sentence, and that the table and `ui/settings.slint` name the same rows.
Review state `review-settings-help`; self-test section `settings_help_steps`.
### 2026-11-21: update check

Roadmap G16, spec 022. Options › Check for Updates… asks GitHub for the latest published release
(`/repos/devicedaw/device/releases/latest`) and compares versions by Semantic Versioning; pre-releases and drafts are
never offered. A launch check runs once in the background (Settings › General › Check for updates at launch, on by
default), shows nothing when off-line or rate limited, and reuses the last answer for 12 hours (`update-check.json`
next to the preferences). A newer release shows a blue "Update available" pill with its version left of Report a bug;
the pill and the menu open the dialog with the version, the first three items of the release notes and Download, which
opens the release page. The request carries only `User-Agent: Device/<version>` and GitHub's API headers. The in-app
install from the draft (download, checksum, swap and restart) is left for a follow-up that runs it against a real
release on each platform. App side: `src/updates.rs`; review states `review-update-available`,
`review-update-dialog`; self-test section `updates_steps`.
### 2026-11-21: Synth factory library

The Synth has 100 factory sounds (12 before): 88 new ones written for Device take the place of the numbered
placeholders 13 to 100 in the preset choice list, so every saved index keeps its meaning (`synth_v2::PRESETS`,
`FACTORY`). `synth_v2::CATEGORIES` sorts them into ten categories, which the Synth's preset list and the device
header's preset menu show as headings; the header arrows step through all 100. The engine test
`every_factory_preset_renders_a_sane_c4` now lists every sound that is silent, clips or goes non-finite, instead of
stopping at the first. Review state `review-synth-presets`.


### 2026-11-21: The Synth's sounds in the Instruments browser

Devices › Instruments › Built-in shows the Synth as a folder with its sound count. It opens into the ten
categories (each with its count) and then the sounds (`Item::BuiltinSynth(Option<u16>)`, the factory index).
Dropping or double-clicking a sound adds the Synth with that sound (`devices::synth_with`). On a track that
already plays the Synth, the sound loads into it as one `SetDeviceParams` step. Dragging the Synth folder still
adds the plain Synth. A search lists the sounds whose name matches, inside their category. Review state
`review-instrument-sounds`; unit test `synth_folder_opens_into_categories_and_sounds`; self-test step "synth: a
browser sound loads into the track's Synth". Clicking a sound to preview it is G40.

### 2026-11-21: Preview the Synth's sounds from the browser

Clicking a sound in Devices › Instruments › Synth plays a C4 note with it in the browser's preview bar
(`sound_preview.rs`). A worker renders the note on a private offline engine from a one-track project, writes a
WAV to the temp folder (named by a hash of the sound's settings, so a second click plays at once) and loads it
like a clicked audio file. Nothing is added to the project. Review state `review-sound-preview`; unit tests in
`sound_preview`; self-test step "synth: a clicked sound plays in the preview bar, rendered to a file".
### 2026-11-21: Settings › Privacy and crash reports

Roadmap G14 (spec 018). Settings › Privacy has "Send crash reports" (on by default, saved in the preferences) and
"Usage tracking" (off and greyed: Device collects no usage data, and the row says so), each with its (i). A panic
anywhere in the app writes `crash-report.json` next to the preferences (message, location, backtrace); on macOS and
Linux a fatal signal writes one naming the signal from an async-signal-safe handler that then hands the crash on to
the previous handler. The next launch sends it once through the feedback service as kind `crash`, with home paths and
the user name removed, and deletes it; with the switch off it is only deleted. Self-test, `--state` and screenshot
runs never record or send. `DSTUDIO_CRASH_TEST=panic|segv` crashes on purpose to check it by hand. Settings ›
Account and Usage and the sample licensing switch are gone (roadmap Q3), leaving seven pages. Review state
`review-settings-privacy`; self-test section `privacy_steps`.
### 2026-11-21: Selected effects and their shortcuts

A press on an effect card's header selects the effect; Shift or Cmd adds it to the selection or takes it out
(`effect_select.rs`, `DevicesUi::fx_sel`). Selected cards get an accent outline. With effects selected, and no
clip, section or range, the FX slot keys act on them: ⌘D Duplicate selected effects (copies right after them,
"Duplicate Effects"), ⌘G Create chain from selected effects (a new chain where the first was, "Create Chain"),
⌘⇧G Unpack selected chain ("Unpack Chain"). Each is one undo step built in `dstudio_core::effect_edit`, which
the chain card's Unpack chain now uses too. Selecting a clip, a section, a range or a track, or pressing
Escape, clears the selection. Settings › Shortcuts lists the three under Editing, bindable like the others.
Review state `review-effect-selection`; unit tests in `effect_edit`; self-test `effect_select_steps`.
### 2026-11-21: Live sets keep effects as Live devices

Export › Project's Effects pill now offers Convert to Live devices (spec 019). A track whose effects are all
Compressor, Utility or Channel EQ (on, not in a chain, not modulated, no automation, neutral trim, width and
mono) is rendered before its effects; the set puts Live's Compressor, Utility and EQ Eight on that track with
the settings mapped to Live's units, and Live's mixer gets the track's volume and pan. Other tracks render
after their effects as before. The notes list both, with the reason, and any setting clamped to Live's range.
`live/devices.rs` holds the mappings; `live/set.rs` writes them; `dialogs.rs::live_chain` decides per track
and `make_dry` renders before the effects. Tests: `live::devices` unit tests, a structure check test, and the
self-test section `live_convert_steps`.

### 2026-11-21: Settings › Downloads

Roadmap G15. Settings › Downloads replaces "Not available yet" with two plain sentences: there is nothing to download
yet, and optional content such as a sound library for the sampler will be listed there with its version and size. It
shows nothing else until there is content (the multi-sample instrument's library, roadmap G27, would be the first);
the page's comment in `ui/settings.slint` says where the list goes. Search settings finds it ("sound library",
"download"). Review state `review-settings-downloads`; self-test section `downloads_steps`.

### 2026-11-21: The assistant against the real API

`assistant_provider::live_api` (ignored; needs `DSTUDIO_TEST_ANTHROPIC_API_KEY` or `ANTHROPIC_API_KEY`) sends five
real prompts through provider → `plan` → `commit` on a fresh project each and checks the result: a Bass track with
a bassline, a reverb at 45 % mix, a compressor at 6:1, tempo and volume, and a Point mode question that must not
edit. Its first run found two ways a good reply was thrown away: a CSS colour (`"#3a7bd5"`) where a palette index
belongs, and a highlight of a track created in the same turn. `parse_turn` now turns a non-numeric `color` into 0,
the schema lists the palette and the state shows each track's colour, and `plan` checks highlights after the dry
run (core test `a_real_reply_that_colours_and_points_at_a_new_track_is_accepted`). The provider's HTTPS client
trusts the system's certificates (ureq `platform-verifier`). The second run passed: 28.5 s for the five prompts,
about 21 s of it the bassline.
### 2026-11-21: Smart Fill

The timeline header's Smart Fill pill switches a mode (spec 021): dragging over empty space on a track marks a
range and opens a box under it with the track, Create and Record. Create with an empty description fills the
range at once with a MIDI clip from Device's pattern library for the Type and Genre, in the project key, as one
"Smart Fill" undo step; the clip's Patterns tab swaps it. With a description, the assistant writes the part.
Record arms the track, optionally loops the range and records into it, with the Typing and Count-in switches.
`smart_fill.rs`; review states `review-smart-fill`, `review-smart-fill-type`, `review-smart-fill-record`;
self-test section `smart_fill_steps`.

### 2026-11-21: Faster CI feedback

- Native benchmark timing runs on eligible main pushes and on demand. The Callgrind PR gate stays required.
- The full Windows WARP test runs nightly or on demand. Main pushes still build and screenshot the Windows app.
### 2026-11-21: recording offset per audio device

Spec 020 (roadmap G11). Settings › Audio has a Recording offset row: milliseconds for the selected input device,
−100..+100 in 0.1 ms steps (− and + move it by 0.5 ms, or type a value), positive moving takes earlier. It is kept per
input device id in the preferences (`AudioPrefs::recording_offsets`), restored at launch and when the input device
changes, and greyed with no input device. The engine adds it to the recording compensation
(`se_record_set_offset`, engine frames, ±1 s): `start_frame = position − (in + out) − L − offset`, for audio takes only
(MIDI capture does not use the input latency). Engine tests check a take moves by exactly the offset (216, −4800 and
0 frames, the samples unchanged), that a change while recording starts a new take, and that it adds to a fake
device's reported latency; a Rust test does the same through the wrapper. Review state
`review-settings-recording-offset`; self-test section `recording_offset_steps`. Searchable in Settings.

### 2026-11-21: AI apps can control Device (MCP)

Spec 023. Settings › General › Let AI apps control Device (off by default) starts a listener on 127.0.0.1 and writes
its port and a fresh secret to `mcp.json` next to the preferences file (0600; `DSTUDIO_MCP_FILE` overrides it). Copy
setup copies a config snippet that makes the AI app start `device-studio mcp`, a windowless relay that speaks MCP
over stdio and forwards tool calls to the app. Tools: `get_project`, `get_builtin_devices`, `apply_actions` (the
assistant's action schema, checked by `assistant::plan` and committed as one **AI App Edit** undo step), `undo`,
`redo` and `transport`. Calls run on the UI thread from `poll_jobs`; the first call from each app opens an
"Allow <app>?" prompt and Allow is kept in preferences. Edits are refused while recording. Code: `mcp.rs`; unit tests
cover the relay, the secret check and the discovery file. A scripted MCP client against the app under Xvfb added a
track with an 8-note bassline, volume, tempo and a Reverb, had a bad batch and a malformed action refused with nothing
changed, and undid and redid the edit as one step. It found that `poll_jobs` only ran while a background job was
pending, so AI app calls waited forever; the poll timer now also runs while the server is on.

### 2026-11-21: 85 factory chains

The factory chains grow from 27 to 85, ten or eleven in each of the eight folders, all built from Device's own
effects with their own settings and macros (`dstudio_core::chains::FACTORY`); the "FX" folder is now "FX & Glitch".
Saved chains are unaffected: they live in My chains, and factory chains are found by name, which none changed.

### 2026-11-21: AI apps, first real run

Claude Code on the Mac mini, connected through `device-studio mcp`, added a Bass track with a 32-note C minor bassline,
a Reverb and 96 BPM as one AI App Edit (52 s). It showed two rough edges, both fixed: `get_builtin_devices` returned
the whole catalogue with every parameter (76 KB on one line, more than an AI app takes as one tool result), so it now
lists id, name, kind and category, narrows with `query`, and gives parameters only for the `ids` asked for; and the
model sent every new note with id 0, which failed as "duplicate note id 0", so `parse_turn` now numbers notes sent with
id 0 (or none) after the largest id in their list. Tests: `builtin_devices_are_a_short_list_until_asked_for_parameters`
and core `notes_sent_with_id_zero_get_their_own_ids`.


### 2026-11-26: warp marker editing

Spec 027. Warp markers in the audio clip editor now live in the handle band's lower row as pins in the clip colour,
with the transients as grey ticks in the same row (the faint lines through the lane stay for editing them, and the
pins under the clip handles are the clip's start and end markers rather than decoration). A warped clip without markers shows those
two; the first edit makes them real (`warpedit::anchored`). Double-click adds a marker (on a transient under the
pointer unless ⌥), drag moves one and stops at its neighbours, a press on a transient becomes a marker on the first
move (one "Add warp marker at transient" step), and double-click or right-click removes one. A single click changes
nothing. Hovering a marker lights it and drops a line through the lane (`pr-pointer` kinds 3 hover, 4 leave).
Hovering a transient tick shows a grey ghost marker where a press would pin one. Right-clicking a marker removes it;
right-clicking elsewhere in the marker row or the lane (warp on) opens an Insert Transient / Delete Transient menu
(`ac-context`, `MenuAction::InsertTransient` and `DeleteTransient`). With warp off the markers stay, dimmed, and cannot be edited. A press in the upper row moves the playhead,
and so does a click on an empty spot of the lane; a transient line still drags to move the transient, and a
double-click in the lane still adds or removes one. Review states `review-warp-hover`, `review-warp-off`;
self-test steps in the warp section; unit tests for the anchors and the neighbour clamp.

### 2026-11-26: Windows self-test in parts, nightly alerts, release gate

The Windows WARP self-test had grown to 44 to 55 minutes against a 60-minute limit, and the nightly failed in 6 of 12
runs with nobody told. `--self-test-part 1..3` runs the shared setup and one contiguous third of the sections
(`SECTIONS` in `selftest/mod.rs`); CI runs the three parts side by side on the Windows app job's build, a failed scheduled
CI or Security run opens or comments on a `ci-nightly` issue, and the release draft waits for the three parts on the
packaged Windows build. The piano roll's keyboard preview ends on a cancelled press (the window lost the pointer), which
had left the note sounding; the preview steps press and slide in one step so a pointer-exit between timer ticks cannot
end the hold, and a new step checks the cancelled press.


### 2026-12-18: Flatpak (spec 032, #196)

`tools/flatpak/` builds Device as a Flatpak (`io.github.devicedaw.Device`, Freedesktop 26.08 runtime + Rust
extension), offline: `build.sh` generates the crate sources from `Cargo.lock` and checks the engine's third-party
git sources against the pins in `engine/CMakeLists.txt` (`build.rs` now forwards all six
`FETCHCONTENT_SOURCE_DIR_DSTUDIO_*`). The `flatpak` app module (`FLATPAK_ID`) adds the Flathub plugin extensions and
the host's `/run/host/usr` plugin folders (app and scanner), turns the update check off and makes the AI apps snippet
use `flatpak run`. Linux windows now set the XDG app id so the desktop entry's icon shows. The Flatpak workflow
builds, validates, installs and screenshots the bundle; releases attach it. Flathub submission is still to do.

### 2026-12-18: multi-output instrument plugins (spec 033, issue #190)

Extra output buses of AU, VST3 and CLAP instruments (up to 31) get buffers in `PluginInstance` and play on audio tracks
that take them as input (`Track.plugin_input`, command `SetTrackPluginInput`, ABI `se_session_desc_v13` and
`se_plugin_outputs`). The reader reads the source's buffer in place after a fixed render-order edge; PDC counts the
source's instrument latency. App: plugin outputs in the **In** popup, **Create Tracks for Outputs** in the instrument
menu (`plugin_outputs.rs`). Test plugin `DStudioTestMultiOut.clap`; engine tests in `test_plugins.cpp`, core tests in
`tests/plugin_inputs.rs`, self-test section `plugin_output_steps`, bench table "Plugin outputs".

### 2026-12-23: tempo and chords rows (spec 035)

A Tempo row and a Chords row between the ruler and the first track (`src/song_rows.rs`, button beside Add track, hidden
at first). Chords are `Project::chords` (`dstudio_core::chord`, command `SetChords`): parsing and writing symbols,
finding the chords MIDI clips play, transposing with the key. The chord editor is `src/chord_editor.rs` with
`ui/chords.slint` (its own `SongUi` global). Code that means "where the tracks start" now asks `View::tracks_top()`
instead of using `RULER_H`. Self-test section `song_row_steps`; review states `review-song-rows` and
`review-chord-editor(-builder)`. Next: devices that follow the chords, chords from audio.

### 2026-12-23: Collect All and Save, project templates (spec 036)

`src/collect.rs`: File › Collect All and Save saves, copies every file that is still elsewhere into the project folder on
a worker thread, repoints the assets (`Document::relocate_asset_file`, undo history included) and saves again. A template
is a collected project folder under the app's data folder (`Templates/`), listed in the browser's Projects › Templates;
opening one drops the link to it, and the first save copies its audio (`unsaved_media::adopt`). Self-test section
`files_steps`; review state `review-files-templates`.

### 2026-12-23: clip automation, import choices, Settings window (spec 037)

`src/ask.rs` asks after an edit (`Question::Automation`, `ImportMany`, `IntoGroup`; popup `AskPopup` in
`ui/dialogs.slint`): the edit has already run, and the answer joins its undo step through `Document::amend`.
`dstudio_core::clip_automation` reads the automation under a clip (`carry`) and writes it where the clip went (`bring`).
Several files import in one background job (`import_in_a_row`), and imported audio plays at the project's tempo when its
own is found (General preference `auto_warp_imports`). Settings is 705 × 571 with eight pages; its drop-down lists are
`Field` and `choices` in `src/settings.rs`. Self-test section `ask_steps`; review states `review-ask-automation`,
`review-settings-general`, `review-settings-files(-menu)`.

### 2026-12-23: compare shortcuts, muted and painted notes (spec 038)

`Note::muted` is left out by `playing_notes` and the snapshot, and maps to Live's `IsEnabled`. Settings › Shortcuts › ⇄ is
the dropdown `Field::CompareKeys`; `shortcut_presets.rs` lists each DAW's keys for the new actions as well. Arrow keys move
clips through `nudge_clips` in `selection.rs` (`Nudge` is shared with the piano roll). `PrDrag::Paint` is the pencil's drag
and `PrDrag::Draw` the MIDI pen's. `files.focused` says the browser was clicked last. Self-test sections `more_key_steps` and
`piano_roll_steps`; review states `review-shortcuts-compare`, `review-pr-muted`.

### 2026-12-23: controller lanes, clip swing, two-column Shape rack (spec 039)

`MidiClip.controllers` holds points per `Controller` (`dstudio_core::controllers`); the snapshot joins a track's clips and
`se_session_publish_v14` hands them to the engine, where a `ControllerFeeder` per track sends what changed in a block, the
values in effect after a jump, and rest values on stop. The sampler and the synth now follow expression (CC 11).
`MidiClip.swing` is applied by `swung_notes`, which playback, drawing and export read notes through; a split or trim off
the swing's grid writes it into the notes (`with_swing_written`). The lane lives in `clip_editor/lanes.rs`, drawn into the
note grid's texture. The Shape rack is two controls to a row with `ShapeTools` under it. Recording controllers is not done.
Self-test section `piano_roll_steps` ("lanes:", "swing:"); review states `review-pr-lane(-menu)`; bench table "Controllers in
clips" and `--bench steps`.

### 2026-12-23: remove silence, pitch in cents, record options (spec 040)

`dstudio_core::silence` finds the audible parts of a clip in the peaks the app draws with and replaces the clip with one
copy per part (they can be warped or reversed, which a split can't). `ClipWarp.cents` sits beside `transpose`;
`pitch_cents()` is the whole shift. A recorded pass stays `midi_record::Recorded` until `land` writes it into the clips it
was played over (`RecordMode`), or into new ones between them. `ui/transport.slint` › `RecordOptions` replaced the count-in
menu. Self-test steps "silence:", "cents:", "count-in:"; review states `review-count-in-menu`, `review-warp`.

### 2026-12-23: effects on the master (spec 041)

`Project.master` is a `Track` (`TrackKind::Master`, `TrackId::MASTER` = 0) outside `Project.tracks`; `Project::track`,
`track_mut`, `find_device` and `with_master` reach it. The file keeps the `master_*` keys and is written as version 3 only
when the master has devices, trim, pan or lanes other than volume. The engine gets it as a bus (`SE_ROUTE_MASTER`, id
`MASTER_BUS`) that every main output plays through, before the master fader. In the app `selected_track` can be the
master; lanes keep `None` as its key (`lane_key`). Stems leave the master's effects out. Self-test section `master_steps`;
review states `review-master(-mixer)`.

### 2026-12-23: note effects and the Arpeggiator (spec 042)

A built-in in the category `MIDI_CATEGORY` is a note effect: `chain_slot` in `command.rs` keeps them at the start of an
instrument track's `devices`, and the app draws those cards before the instrument (`chain_layout_unscrolled`). In the
engine `run_note_effects` (processor.cpp) passes a block's notes through them before the instrument runs, and
`NoteGate` ends their notes when the running effects change. The Arpeggiator is `engine/src/devices/arpeggiator.cpp`,
`builtin/arpeggiator.rs` and `devices_ui/editors/arp.rs`; the core works out its `notes` parameter from the scale. Self-test
section `note_effect_steps`; review state `reference-arpeggiator`; bench table "Controllers in clips and note effects".

### 2026-12-23: Follow (spec 043)

`builtin/follow.rs` works out the song's chords for a track (`harmonies`: the Chords row, a chosen track, or all other MIDI
tracks) and sends them to `engine/src/devices/follow.cpp` as two stepped lanes that `snapshot.rs` adds to the track. `play`
is the same rule without the engine, for the strip on the card and for Flatten; the two must be changed together. Switch
keys change what plays without writing parameters: the card reads it back from the device's readouts, and `touch` makes the
engine take the panel's values again. Card: `devices_ui/editors/follow.rs`; self-test section `follow_steps`; review state
`reference-follow`; benchmark rows "Follow" in `steps` (snapshot) and in the engine's table above.

### 2026-12-24: Envelope Follower, modulation on the dials (spec 044)

`builtin/envelope_follower.rs` and `engine/src/devices/envelope_follower.cpp`: a second modulator with the LFO's links and
one output. `modulation::modulator_span` holds the one rule that differs: a follower only moves away from the set value.
Routes are worked out before a block's audio runs, so a target follows one block later. The scrolling level comes from
`engine/src/devices/scope_columns.hpp`, which the Transient Shaper uses too. Cards, menu and the arcs on dials:
`devices_ui/modulation.rs`; self-test section `modulation`; review state `reference-envelope-follower`.

### 2026-12-24: effect cards, second layout (spec 045)

`Layout` in `crates/dstudio-core/src/builtin/mod.rs` describes a card as a control row (`picker`), a view, sliders and
clusters of dials, and no longer has switches between the dials. `dsp::OutputGain` is the Output level the effects share. The
dials' arcs start at the minimum; the layout's `centred` names the few with a neutral middle. Review states
`reference-<effect>`.

### 2026-12-24: five new effects (spec 046)

Ducker (`shape_curve.hpp`, shared with the Shaper; `editors/ducker.rs`), Carve (`dsp::StereoStft` with a second signal, shared
with the De-Noiser; `panel_graph.rs`), Depth EQ (`eq::split_bands`: a boost of depth d keeps d less of itself on the side, a cut
(1 - d)² of itself on the middle; `stage.rs`), Voice Shifter (pitch-synchronous grains; `editors/voice.rs`) and Weave
(`weave_styles.hpp` and `builtin/weave.rs` hold the same laws and must be changed together; `panel_fields/weave.rs`). Self-test
section `new_effect_steps`; review states `reference-<id>` and `window-<id>`; rows in `dstudio_device_bench`.

### 2026-12-24: effect windows that fit their effect (spec 047)

`kit(def)` in `devices_ui/window/mod.rs` holds each window's size and frame, `window/controls.rs` lays out headers and
control cards from lists of `Head` and `Item`, and `window/{dynamics,effects,fields,eq}.rs` name what is in each window.
`ACT_*` pills carry what is not a parameter (bands, sections, Hold view). The Trance Gate's steps that are on in a row are one
gate in `trance_gate.cpp` and in its picture. A Slint `Path` fits its viewbox inside its own stroke, so the canvases grow
their paths by the stroke width. Review states `window-<id>`; tests in `window/tests.rs`.

### 2026-12-24: Granular reverb and three new Grains controls (spec 048)

The Granular mode reads the Haze network's output back as grains (`start_grain` in `reverb.cpp`), so its decay law stays
that of the network. `GRAINS_DRAWN` in `panel_fields.rs` sets how many dashes the picture has. Swell warps the position in a
grain's window, Octaves comes after the scale, and Follow scales the grains by the input's level.

### 2026-12-24: devices by category, likes, the Add device list (spec 049)

`devices_ui/browser_tree.rs` builds Browser › Devices, `devices_ui/add_panel.rs` the Add device panel. A row's key
(`b/echo`, `b/echo/Space Dub`, `p/vst3/<id>`, `c/Drums/<chain>`) is the same in the tree, a search and the likes in
the preferences, so it must not change with where the row is listed. `Item::device` makes the device of any item.

### 2026-12-24: the clip editor over the devices (spec 050)

The bottom panel can show the clip editor above the devices (`splitters.rs`: `panels_stacked`, `stack_h`). Ask
`clip_panel_shown` and `device_panel_shown` what is on screen, not `bottom_tab`, which is only the open tab.
`Layout::devices_y` is the top of the devices' part in both arrangements. Review states: `review-stacked(-empty)`.

### 2026-12-24: arming by selection, lanes in the track's colour (spec 051)

`Controller::is_armed` is true for a track armed with R and, while there is none, for the selected one; `Track::arm` is only the
R button. The engine gets the result in the snapshot (`auto_arm_tick`). Automation lanes take the track's colour
(`lane_color` in `automation.rs`). Return strips stand in the master's block of the mixer.

### 2026-12-24: chords from audio clips (spec 052)

`listen::pitches` hears the notes in a stretch of audio, `chord::chords_in_audio` makes chords of them, on the same path as
notes from MIDI clips. The clip is rendered as Consolidate renders it, on a worker (`hear.rs`).

### 2026-12-24: pattern controls and descriptions (spec 053)

`steer.rs` in the core bends the notes a pattern style has written: eight Controls, and `read_wish` turns a description into
Controls, a genre and a style. A made set stores them, so its patterns come out the same when the project opens. The app's part
is `composer.rs`; a request to the Assistant goes the same way as Smart Fill's.

### 2026-12-27: audio to MIDI (spec 054)

`transcribe::notes` in the core turns a recording into notes. It stands on `listen::Tones`, the peaks of a spectrum, which
`listen::pitches` uses too. The instrument's overtones are measured first, so a clarinet's or a horn's aren't written as notes.
`hear.rs` in the app renders and listens for it and for Write chords.

### 2026-12-27: splitting into stems (spec 055)

`crates/dstudio-stems` runs Hybrid Transformer Demucs on the processor without a runtime library; its output matches the original's to
81 dB or better. **Split into stems** is a clip render with one more step (`clip_render.rs`). `downloads.rs` keeps what Settings ›
Downloads offers, now two models.

### 2026-12-27: sample rate (spec 056)

An engine keeps the rate it is made with, so the sample rate setting makes a new one and moves the open project over to it
(`sample_rate.rs`). At launch the engine is made at the saved rate.

### 2026-12-27: splitting any clip (spec 057)

`SplitClip` takes warped, reversed and pattern clips. A pattern's right part stays a pattern where its grid, started at the cut,
plays the same notes. Clip edits work on the whole selection.

### 2026-12-27: groups in groups (spec 058)

A group's `output` may be another group. `Project::groups_around` walks outwards from a track; depth, folding, muting and contents
all go through it. In the engine, bus order, delay compensation and solo follow outputs between buses as they follow sends.
`groups::drop_spot` decides where a dragged track header lands.

### 2026-12-27: several selected tracks (spec 059)

`Controller::selected_track` is still the one track the panels show; `also_tracks` holds the others, valid only while that one is
selected. Edits ask `tracks_with(id)` which tracks they change (`track_select.rs`).

### 2026-12-27: take lanes (spec 060)

`Clip::comp` lists where a clip plays another of its takes, in frames of its file (`comp.rs`). A comped clip plays a copy of the
asset with the parts in place (`se_asset_comp`), as a reversed clip plays a reversed one; `Clip::copy_key` names the copy and
`ensure_asset_copies` makes and releases them. `takes.rs` in the app draws the lanes under the track and handles them.

### 2026-12-27: a question after a crash (spec 026)

`autosave_recover` no longer opens a crashed session's backup: it holds it in `Autosave::crash`, with the claim on its files, until
`crash_answer`. `Alert` in `dialogs.slint` is the modal such questions share.

### 2026-12-27: fade curves (spec 061)

`ClipFades` has a curve per fade, in the terms of an automation segment's (`automation::shape`). `se_session_publish_v15` hands
them to the engine, which evaluates a curve every 16 frames (`FadeCurve`). In the timeline a diamond halfway along the fade sets it.

### 2026-12-27: fewer steps for common moves (spec 062)

`Drag::Move::new_track` marks an ⌥-drag below the last track; `copy_clips_to_new_tracks` builds the tracks from `track_copies`.
`arm_selected_tracks` runs before a take, and `loop_command` is the one place that turns a clip's loop on or off.

### 2026-12-27: moving devices around (spec 063)

`effect_edit::paste` is the one way copies of devices get onto a track: ⌘V, Paste effects in the track menu and a card dropped on
another track. `effects_paste_next` says that effects were copied last. `Condition::ClipsOrEffectsSelected` lets the clip keys
reach the selected effects, and `clip.delete` looks at those first.

### 2026-12-27: what an export covers (spec 064)

`range_ticks` turns an `ExportRange` into its start and end. The dialog's four menus share one model (`ExportMenu`,
`export_menu_rows`, `export_pick`). `stem_snapshot` drops the master bus, so a stem never goes through the master's effects.
`Existing` says what happens to a file that is there; a replaced one is renamed over after the render. `ExportPrefs` keeps the
last choices.

### 2026-12-27: recording on a Drum Rack (spec 065)

`midi_record::land` makes a step pattern of a new clip on a Drum Rack (`on_the_grid`) and puts notes played over a pattern of its
pads on its steps. `StepPattern::played` does the rounding.

### 2026-12-27: choosing a pattern (spec 066)

`ComposerUi::keys` holds the clip and press count of the last use of the pattern list; `composer_key` takes ↑ and ↓ before the key map
while they match. `ComposerEdit::Keep` drops the kept notes.

### 2026-12-27: Point's walkthroughs and lessons (spec 068)

A Point answer's highlights are the steps of a `Walk` (`assistant/walkthrough.rs`). Each control's state is one number
(`target_state`); a step is done once that number has changed and rested for 0.9 s, so it doesn't matter how the user changed it. A
control that is out of sight is reached through another one (`way_to`), or with Show me. A lesson (`assistant/lesson.rs`) is a list of
such walkthroughs with a card, kept in `chat.json`; the four in `BASICS` need no API key and are kept out of it. The timed rings
stay for the record setup hints, Assist answers and other apps.

### 2026-12-27: the assistant's chat (spec 067)

A message is an `Ask`: its text with the mode and selection it was written for. One runs at a time and the rest wait in
`AssistantState::queue`; stopping clears `busy`, so the late answer is dropped by the check that already guarded New chat. The chat is
`chat.json` in the project folder (`assistant/chat_file.rs`), apart from the document, so undo leaves it alone. What the assistant
does to the app is an `AppAction`: checked by `assistant::plan`, run by `assistant/app_actions.rs` after the turn's edits, and left out
of the schema other apps get (`project_tool_schema`).

### 2026-12-29: marking time on clips (spec 069)

`Zone::Title` is a clip's title strip, which moves it; a press on `Zone::Body` goes to `range_press`/`range_drag`, shared with the
Marquee tool. `shown_clip` is a clip the editors show without it being selected. `smart_press`, `smart_move` and `smart_release` turn a
selection box that stays on one empty lane into a marked range for Smart Fill. The timeline draws the range itself (`RangeVis`),
under notes and waveforms. Audio and MIDI clips share `clip_box`.

### 2026-12-29: the Smart Fill box (spec 070)

Record in the box starts a `LanePass`. While it runs, `Controller::loop_now` answers for the project's loop, so the engine, the ruler and
the takes go round the marked bars and nothing has to be put back afterwards. `smart_pass_tick` ends the pass with the bars; the few
milliseconds a UI tick is late are cut from the audio in `finish_recorded` and from the notes by `Recorded::fit`. `PassEnd` carries the
pass to the takes that load on a worker, so `smart_landed` can select what came of it. The Patterns tab and the box share `WayMenu` and
`ControlSliders`. `PartType::Pads` is the last variant because a part's number is part of what its sets are made from.

### 2026-12-29: take lanes as clips (spec 071)

`View::pitch` is a track's whole row, its open take lanes included, so the header and the other clips stretch with it; `own_pitch` is the
part above the lanes, which the height drag, Zoom to fit and the automation row use. A `TakeVis` holds a `ClipVis`, so a lane is drawn
by the code that draws clips, with a dark cover where another take plays. `rebuild_live` cuts a recording in progress with `loop_cut`,
as the finished one is: the last whole pass in the track's colour and the one going on in red over it.

### 2026-12-29: S-shaped fades (spec 072)

`model::fade_gain` is the shape of a clip's fade; `FadeCurve` in the engine and `fade_gain` in `gpu/shaders.wgsl` are the same formula.
The curve's range and sign are those of spec 061, so projects saved since then open with a similar bend. A wave instance carries the
clip's fades, so the waveform shrinks in the shader and a fade costs no more instances.

### 2026-12-29: both channels on the timeline (spec 073)

`Pyramid::of_asset` makes a pyramid per channel for a stereo asset, one after the other, and a `Slot` hands them out with `lanes()`. The
clip editor and the timeline draw from the same slot, so opening a stereo clip no longer works anything out. `PeakStore::level0` takes
the two together for what reads one waveform. The peak texture is 8192 wide, for the same longest audio with twice the data.

### 2026-12-29: takes for MIDI (spec 074)

`dstudio_core::midi_takes`: a clip's `takes` hold the notes of each round and which one plays where; `notes` stay what plays, so the
engine, exports and edits are as before. An edit goes into its take when another one is chosen (`with_edits`). `CapturedEvent::round` is
set in `poll_update`, by which side of the wrap the playhead is nearer to, because the capture is read a UI frame late. In the app
`takes::Folder` is an audio or a MIDI clip with takes; the lanes, the title and the menus go through it.

### 2026-12-29: mixer strips (spec 079)

`mixer_inserts.rs` fills one flat `strip-inserts` model with every strip's pills, and a strip has its range in it, as with the sends.
The pill's menu is the "+" menu of the Devices tab. `StripValue` in
`channel_strip.slint` is a value that a double-click opens for typing; `Studio.strip-text` takes them all, by the control numbers of
`strip-menu`. A drag over several tracks (`LinkedDrag`) works from the values it began with, and a `Batch` of volumes or pans has a
coalescing key, so the drag is one step.

### 2026-12-29: keys after a control (spec 080)

`ParamKeys` in `device_panel.slint` takes the arrows, Return and Space only when Tab brought the focus (`FocusReason`), and leaves the
rest to the window's key handler, which it sits in. A field that closes from the keyboard has to hand the focus on: Slint drops keys
when the focused item is gone. `KeyRest` is there for places without a key scope of their own. `KnobDrag.travel` in `widgets.slint`
and `panel::KNOB_RATE` are the one knob speed.

### 2026-12-29: the track menu for several tracks (spec 081)

`Controller::menu_label` asks `several_tracks_label` when the open track menu is for more than one track (`menu_track_count`), and
`track_menu_items` leaves out the rows that act on one. The empty-lane menu is the same list with Paste put in.

### 2026-12-29: one menu to choose a device (spec 082)

`devices_ui/device_menu.rs` builds the rows for a slot (`InsertAt`, or the track's instrument) and keeps the search text and the open
folders in `DevMenu.device`; the other device popups are plain lists (`DevMenu::list`). The pages, the search and its order are the
Add device panel's (`add_panel.rs`). `DevMenuList` draws the menu and the lists beside it. The rows of an open folder have models that
stay (`devmenu_side_models`): a fresh model would make the row under the pointer new, and hover it again.

### 2026-12-29: hints for the buttons (spec 083)

`Tips` (ui/widgets.slint) holds the one hint there is; a `Tip` in a control hands it the control's text and place when the pointer
comes, and `TipLayer`, the last thing in the window, times and draws it. The step sequencer's own tooltips and the (i) of the settings
use the same box. `KeyHints` has the shortcuts, pushed only when they change.

### 2026-12-29: the Master button (spec 084)

`prefs.hide_master` works as `hide_returns` does. A hidden row is `view.master_h == 0.0`, which hit-testing, the pinned rows and the drop
areas already work from; drawing and `auto_rows` leave the row out.
