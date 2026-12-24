# Plan: Five new effects

Spec: [spec.md](spec.md)

## Approach

Each device is a definition in the core, a processor in the engine and a picture in the app, and takes as much as it can
from what is there:

- **Ducker** is one lane of the Shaper: the same curve maths and the same editor, with its own pills and shapes.
- **Carve** shares the De-Noiser's short-time transform (`dsp::StereoStft`), which now can carry a second signal, and is
  drawn by `panel_graph.rs` like the other restoration graphs.
- **Depth EQ** is the EQ's bands split into a middle and a side part each (`split_bands`). `devices_ui/stage.rs` places the
  same curves on the stage with one camera whose numbers move between the three views.
- **Voice Shifter** finds the pitch the way the Pitch Corrector does and lays grains one period apart.
- **Weave** has one ring buffer and a pool of voices; a style only decides what the voices play at each step. Its reverb is
  the Reverb's.

## Changes by layer

- **Engine (`engine/`):** `devices/{ducker,carve,depth_eq,voice_shifter,weave}.cpp`, `spectral.hpp`, tests and bench rows.
- **Core (`crates/dstudio-core`):** `builtin/{ducker,carve,depth_eq,voice_shifter,weave}.rs`, `eq.rs`.
- **App (`crates/dstudio-app`):** `devices_ui/editors/{ducker,voice}.rs`, `panel_graph.rs`, `stage.rs`,
  `panel_fields/weave.rs`, `window/`.

## Checks against the principles

- [Audio thread](../principles.md): every buffer is sized when the device is made; silent parts cost next to nothing.
- [Original work](../principles.md): own algorithms, shapes, names and presets.
