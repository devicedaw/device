# Plan: Effect windows that fit their effect

Spec: [spec.md](spec.md)

## Approach

A window is a header, a display, its meters and one or two control cards. `kit(def)` in `devices_ui/window/mod.rs` holds the
size of each window and where its display and meters go, and the `Builder` lays out the rest from lists of controls:

- the header from right to left, with rules between its groups;
- a control card from groups of columns. Each column is as wide as its dial, switch or menu needs, and the groups share
  what is left as equal gutters.

So a window's file only names its controls, and no window places a dial by hand. The pictures get the display's size from
the kit, and the editors that a window shares with its card (Shaper, Ducker, Trance Gate) take their geometry the same way,
which keeps what is drawn and what a click hits in one place.

## Changes by layer

- **Engine (`engine/`):** the Shaper reports the level of its key, for the meter.
- **Core (`crates/dstudio-core`):** the Shaper's readout for it.
- **App (`crates/dstudio-app`):** `devices_ui/window/`, `devices_ui/window_*.rs`, `devices_ui/editors.rs`,
  `ui/device_window.slint`.

## Checks against the principles

- [Evidence](../principles.md): the render benchmark covers the busiest windows, before and after. A window's rows keep
  their models between frames, so a drag never loses its dial.
- [Original work](../principles.md): own pictures and shapes.
