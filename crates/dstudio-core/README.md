# dstudio-core

The application core: the project model and every way to change, save and play it. Pure Rust with no
UI, audio or FFI, so all of it is testable on its own. The app, the tests, scripts and the assistant
use the same API.

| Path | What |
|---|---|
| `src/model.rs` | `Project`, `Track`, `Clip`, `Asset`, transport; positions in ticks |
| `src/device.rs`, `src/modulation.rs`, `src/chains.rs` | Device chains, LFO and macro links, chain presets |
| `src/midi.rs`, `src/steps.rs`, `src/warp.rs`, `src/tempo.rs`, `src/automation.rs` | Notes, step patterns, clip warping, the tempo map, automation lanes |
| `src/command.rs` | `Command`: the only way to edit a project. `apply` validates, edits and returns the exact inverse |
| `src/history.rs` | `Document`: the project with undo, redo, coalescing and revisions |
| `src/persist.rs` | Saving and loading `Name.dsproj/`: schema version, `migrate`, `repair_project`, media paths |
| `src/snapshot.rs` | `build`: the project as the immutable `SessionSnapshot` the engine plays, with ticks turned into frames |
| `src/render_plan.rs` | The cut-down project a clip render (Consolidate, Bounce) plays |
| `src/builtin/` | One `DeviceDef` per built-in device (parameters, card layout, presets), listed by `all()` in `mod.rs` |
| `src/builtin/synth_v2/` | The Synth: parameters, factory sounds, and the upgrade from the classic synth (`legacy.rs`) |
| `src/assistant.rs` | The assistant's tool schema, and the checks on what a model returns |
| `src/keymap.rs` | Keyboard shortcuts with context conditions |
| `src/library.rs`, `src/shape.rs` | The pattern library and the Shape rack's transforms |

## Contracts the tests lock

- Projects saved by every release keep loading: `tests/compat.rs`, with projects each release wrote in
  `tests/fixtures/compat/` (never edited).
- Built-in parameter ids are append-only: `tests/param_lock.rs` against
  `tests/fixtures/builtin_params.lock`. Bless additions with
  `DSTUDIO_BLESS=1 cargo test -p dstudio-core --test param_lock`.
- A definition's parameter order is the engine's order; `crates/dstudio-engine/tests/builtin.rs`
  compares the two.

Adding or changing an edit: `.agents/skills/dstudio-command/SKILL.md`. A built-in device:
`.agents/skills/dstudio-builtin-device/SKILL.md`. Benchmarks are in `benches/`.
