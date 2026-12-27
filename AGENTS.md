# Working on Device with a coding agent

This file is for coding agents (and the people driving them). Humans start with
[README.md](README.md) › Development, [PROGRESS.md](PROGRESS.md) and
[docs/architecture.md](docs/architecture.md); everything below points back at those.

Device is a cross-platform DAW for macOS, Windows and Linux, in three layers:

| Layer | Where | What it owns |
|---|---|---|
| App | `crates/dstudio-app` (binary `device-studio`) | Slint shell and wgpu surfaces. No authoritative state: it draws from the `Document` and the engine's readouts |
| Core | `crates/dstudio-core` | The project model, commands, undo, persistence, built-in device definitions, and the snapshots the engine plays. No UI, no audio, no FFI |
| Engine | `engine/` (C++23), wrapped by `crates/dstudio-engine` | Real-time audio, devices' DSP, plugin hosting, audio and MIDI I/O, behind the C ABI in `engine/include/dstudio_engine.h` |

Beside them, `crates/dstudio-stems` splits a mix into stems.

One edit travels: gesture or key → `Controller::execute` → `Command::apply` on the `Document` →
`snapshot::build` → `Engine::publish` → the audio thread swaps in the new render graph. The app
then redraws through `Controller::update_ui`.

## Rules that are never bent

[specs/principles.md](specs/principles.md) lists them with their sources. The short version:

- The audio thread never allocates, locks, blocks, does I/O, logs or calls Rust.
- Every edit to a project is a `dstudio_core::Command`: validated, invertible, serialisable.
- Old projects keep loading. Built-in device parameters are append-only.
- Original work only: no code, art, presets or text copied from other products.
- Internal names use `dstudio`, never bare `device` (it already names effects and instruments).
- The engine builds with warnings as errors on clang, MSVC and GCC.

## Folder map

Each crate has a README with its module map: [app](crates/dstudio-app/README.md),
[core](crates/dstudio-core/README.md), [engine wrapper](crates/dstudio-engine/README.md),
[stems](crates/dstudio-stems/README.md). The C++ engine has [engine/README.md](engine/README.md).

| Path | What |
|---|---|
| `crates/dstudio-app/src/main.rs` | Startup, the window, the render loop and the poll timer |
| `crates/dstudio-app/src/cli.rs` | Command-line options (`--help` prints this file's header comment) |
| `crates/dstudio-app/src/review_states.rs` | What each `--state` sets up for a screenshot |
| `crates/dstudio-app/src/controller.rs` | The `Controller`: document, engine, view state; `execute`, `update_ui` |
| `crates/dstudio-app/src/callbacks.rs` | Slint callbacks wired to `Controller` methods |
| `crates/dstudio-app/src/keys.rs` | Key events, the app's keymap and the actions keys run |
| `crates/dstudio-app/src/ui_helpers.rs` | Value mappings, text formats and `sync_model`; knows nothing of the `Controller` |
| `crates/dstudio-app/src/clip_editor/` | Clip editing, piano roll, step sequencer, warping, fades |
| `crates/dstudio-app/src/devices_ui/` | Device cards, custom views, modulation; expanded windows in `crates/dstudio-app/src/devices_ui/window/`, the Synth in `crates/dstudio-app/src/devices_ui/synth/` |
| `crates/dstudio-app/src/assistant/` | The assistant's panel, model provider, listening and voice input |
| `crates/dstudio-app/src/live/` | Ableton Live set import and export |
| `crates/dstudio-app/src/gpu/` | The wgpu renderer |
| `crates/dstudio-app/src/selftest/` | `--self-test`: one file per area, `SECTIONS` in `mod.rs` |
| `crates/dstudio-app/ui/` | Slint components; `app.slint` is the root, `studio.slint` the `Studio` global Rust talks to |
| `crates/dstudio-core/src/` | Model, `command.rs`, `history.rs`, `persist.rs`, `snapshot.rs` |
| `crates/dstudio-core/src/builtin/` | One definition per built-in device; the Synth is `crates/dstudio-core/src/builtin/synth_v2/` |
| `crates/dstudio-engine/src/` | `ffi.rs` (the hand-written ABI mirror) and the safe `Engine`, one module per area |
| `crates/dstudio-stems/src/` | The network that splits a mix into stems |
| `engine/src/` | Engine core, with DSP kernels in `engine/src/devices/`, OS code in `engine/src/platform/`, plugin hosting in `engine/src/plugins/` |
| `engine/tests/`, `engine/bench/` | Engine tests and benchmarks |
| `docs/` | Architecture, decisions (`docs/adr/`), built-in devices, build guide |
| `specs/` | Principles, the spec workflow, one folder per spec |
| `services/feedback/` | The service bug reports are posted to |
| `tools/` | CI scripts, benchmark gate, release packaging, artwork, the skills checker |

## Spec first for anything non-trivial

A feature, a behaviour change, anything that crosses layers (core, engine, app), performance work
or a hard bug starts with a spec, not with code. Specs live in `specs/<NNN>-<slug>/` and ship in the
same pull request as the change. The workflow, and when to skip it, is in
[specs/README.md](specs/README.md). The phases have skills:

1. `spec-write`: `spec.md`, what and why, with acceptance checks. Stop for agreement.
2. `spec-plan`: `plan.md` and `tasks.md`, how, layer by layer. Stop for agreement.
3. `spec-build`: work through `tasks.md` in order, ticking tasks off.
4. `spec-verify`: check every requirement and acceptance check against the code, collect the PR
   evidence, mark the spec Done.

Bugs go through `bug-fix` (reproduce, failing test, fix, verify). Typos, doc edits and small,
obvious fixes skip the spec and go straight to the change.

## Codebase skills

The skills in `.agents/skills/` encode how this codebase is changed. Prefer them to improvising.

| Skill | Use it when |
|---|---|
| `dstudio-command` | adding or changing an edit: a `Command`, its undo, coalescing, persistence, snapshot |
| `dstudio-engine-abi` | anything crossing the C ABI, or touching the audio thread |
| `dstudio-builtin-device` | adding or reworking a built-in effect or instrument |
| `dstudio-ui` | Slint panels, wgpu surfaces, review states, screenshots, the app self-test |
| `dstudio-bench` | measuring performance before and after a change |
| `dstudio-pr` | opening a pull request: evidence, docs, CI, review findings |

Skills are plain Markdown with a short front matter (`name`, `description`). After editing one, or
this file, run `python3 tools/agents/check_skills.py`: it checks the front matter and that every
repository path a skill or this file names still exists, so they don't silently rot as the code moves.

## Run, build, test, lint

Run everything from the repository root. [docs/building.md](docs/building.md) has the toolchains and
packages for each system.

```sh
cargo run --release -p dstudio-app -- --demo       # the app with a demo project; --help lists the options
cargo build --release -p dstudio-app --locked      # release builds only: debug builds abort at exit
cargo test --workspace                             # core, FFI, end-to-end and app unit tests
cargo test -p dstudio-core                         # one crate, the quick loop for core work
```

Before any pull request:

```sh
cargo +1.97.0 fmt --all -- --check
cargo +1.97.0 clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
(cd engine && cmake --preset default && cmake --build --preset default && ctest --preset default)
cargo run --release -p dstudio-app -- --self-test --no-audio
python3 tools/agents/check_skills.py               # if skills, this file or the paths they name changed
```

CI lints with that pinned toolchain (`RUST_LINT_TOOLCHAIN` in `.github/workflows/ci.yml`) and builds
and tests with stable. Plain `cargo fmt` fails where stable has no `rustfmt` or `clippy`, and another
version can disagree with CI. To get the pinned one:
`rustup toolchain install 1.97.0 --profile minimal --component rustfmt --component clippy`.

Then follow `dstudio-pr`. Keep [README.md](README.md) and `docs/` accurate in the same pull request
(README › Development › Keeping this README up to date).

## Keeping the codebase clean

- **Put code in the file that owns the area.** A new panel or feature is its own module with an
  `impl Controller` block, not more lines in `controller.rs` or `main.rs`. Split a file by area when
  it covers several.
- **Reuse before adding.** Look in `crates/dstudio-app/src/ui_helpers.rs`,
  `crates/dstudio-app/ui/widgets.slint`, the shared DSP headers in `engine/src/devices/` and
  `crates/dstudio-engine/tests/common/mod.rs` first. Add an abstraction when a second
  real use exists, not before.
- **One concern per commit.** A move or rename is its own commit, apart from any change in behaviour.
- **Comments say why**, in plain sentences, next to what they explain. A doc comment stays attached to
  its item: insert new items above it, not between the two.
- **Moving a file moves its mentions.** Search the old name across `crates/`, `engine/`, `docs/`,
  `tools/`, `.github/` and `.agents/`; comments name files by path.
- **Prove code is unused before deleting it.** Search by name and string, including Slint files,
  scripts, CI and tests. Saved-project fields, parameter ids, command names (the JSON `op`) and
  `se_*` functions are contracts, not dead code.
- **No silenced checks.** Fix a warning or failing test at its cause.
