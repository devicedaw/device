# Plan: Effect cards, second layout

Spec: [spec.md](spec.md)

## Approach

The layout is data (`builtin::Layout`), so most of the change is what each definition says and what the generic card does
with it. The control vocabulary gets smaller: one `Toggle` replaces the three ways a switch could look, and the drawings
inside dials go. The static curve they showed stays as `Layout::curve`, for the windows.

Cards with their own body (Shaper, Trance Gate, Utility, Stereo Widener) are laid out by hand in `editors.rs` and `views.rs`
to the same grid.

The Output control is one helper in the engine, `dsp::OutputGain`. At 0 dB it doesn't touch the block, which is what keeps
old projects identical to the bit.

## Changes by layer

- **Engine (`engine/`):** `devices/dsp.hpp` (`OutputGain`), the parameters of ten devices, tests and benchmark rows.
- **Core (`crates/dstudio-core`):** `builtin/mod.rs` (`Control`, `Curve`, `Layout`), every effect definition.
- **App (`crates/dstudio-app`):** `devices_ui/panel.rs`, `views.rs`, `editors.rs`, `canvas.rs`, `analyzer_views.rs`,
  `panel_fields.rs`, `ui/device_panel.slint`.

## Checks against the principles

- [Audio thread](../principles.md): gains are ramped inside the block, nothing is allocated.
- Performance: fewer layers per card (no headings, no pictures inside dials).
