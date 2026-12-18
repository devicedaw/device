# Tasks: Multi-output instrument plugins

Plan: [plan.md](plan.md)

Ordered so the tree builds and the tests pass after every task. Tick a task only when its
verification passed.

- [x] T1. Aux output buffers in `PluginInstance` and the CLAP, VST3 and AU instances; multi-out
  test CLAP — verify: engine `ctest` (`plugin_outputs_report_names_and_play_on_the_tracks_that_read_them`)
- [x] T2. `se_session_desc_v13` routing, graph edge, processor summing, validation — verify:
  `plugin_outputs_follow_the_instrument_switch_and_validate`
- [x] T3. PDC source latency for readers — verify: `plugin_outputs_carry_the_source_latency_for_delay_compensation`
- [x] T4. RT safety and bench — verify: `plugin_outputs_render_without_allocating`,
  `dstudio_engine_bench` "Plugin outputs" table
- [x] T5. Rust wrapper, core model, command, persistence — verify: `cargo test -p dstudio-core --test plugin_inputs`,
  `cargo test -p dstudio-engine --test plugins`
- [x] T6. App In popup and Create Tracks for Outputs, self-test steps — verify: release `--self-test --no-audio`
- [x] T7. Docs (ADR 0003, engine README, README, PROGRESS) and full gate: fmt, clippy, tests — verify: all pass
