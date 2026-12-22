# Plan: Multi-output instrument plugins

Spec: [spec.md](spec.md)

## Approach

The extra outputs live with the plugin instance and are read in place by the audio tracks that
take them. No new mixer node, no copies between tracks.

- **Plugin instances own the aux buffers.** `PluginInstance` gains `init_aux()` (called by the
  format subclass while it sets up its buses, on the main thread) which preallocates
  `2 * max_block` floats per extra output (at most 31). `run()` clears them before `process()`
  and afterwards copies a mono bus to the right channel and zeroes non-finite blocks. Each format
  maps its extra buses to these buffers: CLAP `audio_outputs[1..]`, VST3 output buses 1.. (all
  activated), AU output elements 1.. rendered with the same timestamp after the main element.
- **Routing is a session edge.** `se_session_desc_v13` = v12 + an array of
  `se_plugin_input_desc { track_id, source_track_id, output }`. The graph builder stores
  `pin_src`/`pin_output` on the reader's `TrackNode` and adds a fixed edge source → reader, so the
  existing topological order (`plan_sidechains`) renders the source first. Invalid descriptors
  (reader not an audio track, duplicate, self, output out of range) fail the publish; a missing
  source track or plugin reads silence, as the spec asks for saved projects.
- **The processor sums the source buffer** into the reader after its (absent) instrument stage
  and before monitoring and inserts, so the reader's chain, strip, sends and output all apply.
  A reader with a source is never skipped as silent.
- **PDC** treats the source's instrument latency as the reader's source latency (`source_lat` in
  `plan_pdc`), so the reader's clips are delayed like an instrument track's would be.
- **Core** stores `Track.plugin_input: Option<PluginInput>`; `Command::SetTrackPluginInput`
  ("Input Change") validates, and `remove_track` restores readers in its inverse batch.
- **App** adds plugin entries to the **In** popup (`InputChoice::Plugin`) and a "Create Tracks
  for Outputs" row to the instrument menu (`plugin_outputs.rs`), each one batch.

Alternative rejected: a hidden bus per output fed by a send. It would add a node, a copy and a
second set of meters per output, and the routing would be invisible in the track list.

## Changes by layer

- Engine: `plugins/plugin_instance.hpp`, `clap_instance.cpp`, `vst3_instance.cpp`,
  `au_instance.cpp`, `render_graph.{hpp,cpp}`, `processor.cpp`, `engine.{hpp,cpp}`, `c_api.cpp`;
  test plugin variant `DStudioTestMultiOutClap`; tests in `tests/test_plugins.cpp`; bench case
  "Plugin outputs" in `bench/bench_render.cpp`.
- C ABI: `se_session_desc_v13`, `se_session_publish_v13`, `se_plugin_input_desc`,
  `se_plugin_output_info`, `se_plugin_outputs`, `SE_MAX_PLUGIN_OUTPUTS`. Append only.
- Rust wrapper: `ffi.rs`, `session.rs` (publish v13), `Engine::plugin_outputs`.
- Core: `model.rs`, `command.rs`, `snapshot.rs`, `persist.rs`; tests `tests/plugin_inputs.rs`.
- App: `plugin_outputs.rs`, `recording.rs` (In popup), `devices.rs` (instrument menu),
  self-test section `plugin_output_steps`.

## Risks

- AU aux elements are only compiled on macOS CI; behaviour checked with the CLAP test plugin.
- VST3 plugins that refuse to activate extra buses keep working: the bus stays silent.
