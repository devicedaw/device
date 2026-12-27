# dstudio-app

The desktop app (binary `device-studio`): a Slint shell with custom wgpu surfaces for the timeline
and the piano roll. It holds no authoritative state. The project lives in `dstudio_core::Document`,
the sound in `dstudio_engine::Engine`, and the app edits one and reads both.

## How a change flows

`Controller` (`src/controller.rs`) owns the document, the engine handle and the view state. Each
area adds its own `impl Controller` block in its own file.

1. Slint calls a callback (`src/callbacks.rs`) or a key arrives (`src/keys.rs`).
2. A `Controller` method runs. An edit goes through `Controller::execute` as one `Command`;
   `after_change` then publishes a new snapshot to the engine. A drag sends live values to the
   engine and commits one command on release.
3. `Controller::update_ui` copies state into the `Studio` global (`ui/studio.slint`). It updates
   readouts such as the position and meters on every call, and calls `push_models` only when the
   document changed or `ui_dirty` is set. `push_models` and the per-area `push_*` methods fill the
   view models.

Set `ui_dirty` when view state changes without a command. Slow work (files, decoding, network,
renders) runs on worker threads and comes back as a `JobResult` in `poll_jobs`.

## Where things are

| Path | What |
|---|---|
| `src/main.rs` | Startup, the window, the render loop, the poll timer |
| `src/cli.rs` | Command-line options; `--help` prints the file's header comment |
| `src/review_states.rs` | What each `--state` sets up for screenshots (names are parsed in `src/cli.rs`) |
| `src/callbacks.rs`, `src/keys.rs` | Slint callbacks; keyboard events, the keymap and its actions |
| `src/ui_helpers.rs` | Value mappings, text formats, colours and `sync_model` (updates a list model row by row) |
| `src/timeline.rs`, `src/gpu/` | Timeline geometry, hit-testing and draw list; the wgpu renderer |
| `src/theme.rs` | The light theme: the one colour mapping Slint (`Tokens.ink`) and the shaders follow (spec 034) |
| `src/clip_editor/` | Clip menu and clipboard, piano roll, step sequencer, warping, fades |
| `src/devices.rs` | The plugin catalogue, the device chain and the browser's Devices tab |
| `src/devices_ui/` | Device cards: the generic card (`panel.rs`), plotted fields and custom views, modulation |
| `src/devices_ui/window/`, `src/devices_ui/window_*.rs` | Expanded device windows: layout and actions; the larger displays' drawings |
| `src/devices_ui/synth/` | The Synth's card: layout, pictures, edits |
| `src/assistant/` | The assistant's panel, the chat kept with the project, provider, Point's walkthroughs and lessons, what it does to the app, ratings, listening and voice input |
| `src/live/` | Ableton Live sets: import, export, device mapping |
| `src/mcp.rs` | Control from AI apps over the Model Context Protocol |
| `src/selftest/` | `--self-test`: `harness.rs` (steps and input events), `setup.rs` (shared start), one file per area, the list in `SECTIONS` (`mod.rs`) |
| `ui/` | Slint components: `app.slint` the root, `studio.slint` the `Studio` global, `widgets.slint` shared controls, `tokens.slint` colours, sizes and `Tokens.ink()` (every colour goes through it, spec 034) |
| `fixtures/` | Files the tests and the self-test read |

The other files in `src/` are one feature each; the `//!` comment at the top says which.

Changing the interface: `.agents/skills/dstudio-ui/SKILL.md`. Device cards: `docs/devices.md`.
