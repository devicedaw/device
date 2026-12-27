# Plan: Bend a clip's fades

Spec: [spec.md](spec.md)

## Approach

`ClipFades` gets a curve for each fade, -1 to 1, read from silence to full with `automation::shape`. The diamond sits at the curve's
height halfway along, so its drag is that function backwards (`curve_with_middle`).

The engine evaluates the curve at every 16th frame of the fade and goes straight in between. Per frame it would call `pow` for every
faded clip on every frame; every 16th is within a ten-thousandth of full level of the exact curve on fades of 0.1 s and longer.

## Changes by layer

- **Core (`crates/dstudio-core`):** `ClipFades`, `of_piece` for clips that are cut, the snapshot's `fade_curves`.
- **Engine (`engine/`):** `se_session_publish_v15`, `FadeCurve`.
- **App (`crates/dstudio-app`):** `clip_editor/fades.rs` (gestures), `timeline.rs` (the diamond and the line).

## Checks against the principles

- [Real-time safety](../principles.md): the ramp lives on the stack of the block being rendered.
- Projects keep loading: a straight fade is saved without a curve, and one out of range is brought back on opening.
