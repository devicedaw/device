# dstudio-engine

The safe Rust wrapper around the C++ engine in `engine/`. The C header
`engine/include/dstudio_engine.h` is the contract; this crate mirrors it by hand, with no bindgen.
`build.rs` builds the engine, the plugin scanner and the test plugins with CMake and links the
engine statically.

`Engine` is `Send + Sync`: its methods may be called from any non-real-time thread, and the audio
callback lives entirely in C++. Calls that create or drive plugins (`publish`, editors,
`plugin_idle`) belong on the app's main thread, because plugins expect it.

| Path | What |
|---|---|
| `src/ffi.rs` | Raw declarations mirroring the header; the `abi_layout` tests check every struct's size and offsets |
| `src/lib.rs` | `Engine` itself, `EngineError`, assets, transport, meters, metronome, preview, export |
| `src/session.rs` | `Engine::publish`: a `dstudio_core` snapshot as C descriptors |
| `src/builtin.rs` | Built-in devices: state blobs, the processor registry, live parameters, readouts |
| `src/synth_params.rs` | The classic synth's parameters as the engine's C struct |
| `src/automation.rs` | Automation lanes and plugin parameters |
| `src/plugins.rs` | Plugin scanning, states, editors, delay compensation |
| `src/devices_io.rs`, `src/recording.rs`, `src/midi.rs` | Audio devices, recording and voice capture, MIDI input |
| `src/offline.rs` | Rendering a project on a private engine, for jobs on a worker thread |
| `examples/render_project.rs` | Render a saved project from the command line |

Integration tests in `tests/` run the core and the real engine together, offline.
`tests/common/mod.rs` has what they share: WAV fixtures, an engine without a device, offline
renders, the CLAP test plugins, and shortcuts for adding assets and clips. Tests that need real audio
hardware (`tests/real_loopback.rs`) are ignored by default.

Changing the ABI: `.agents/skills/dstudio-engine-abi/SKILL.md`. How the engine works:
`engine/README.md`.
