# Effect cards, second layout

Status: Done · Spec: 045

## Problem

The effect cards grew one at a time. Switches sit between the dials on some cards and in the row above on others, labels
stand beside their menus or inside them, some pictures have a heading and some don't, and only some effects let you set
their output level. Learning one card doesn't help with the next.

## Behaviour

Every effect card has the same four parts, from the top:

1. **Header**: power, name, presets, window, fold, remove.
2. **Control row**: menus with their label inside the pill, segmented choices, and On/Off switches as a label and a pill
   that reads *On* or *Off*. No switch stands between the dials.
3. **Picture**, with no heading. Values you can drag stand in it as pills, in the track's colour. At its right the
   **Output** slider, on every effect with an output level.
4. **Dials**, from edge to edge. Their value arc starts at the minimum. A dial whose middle is the neutral place (Balance,
   Rectify) has a mark there instead of an arc, and a dial with a few fixed positions shows them.

New controls:

- **Output** on Auto Filter, Auto-Panner, Tremolo, Delay, Reverb, Stereo Widener and Bit Crusher.
- **Mono** on the Stereo Widener takes the sides out.
- **Smooth** on the Bit Crusher joins its steps with straight lines.
- **Listen** on the De-Hummer and De-Noiser plays only what they take out.
- **Sidechain** on the Gate opens it with another track.

Redrawn: the Shaper has a **Threshold** dial for its audio trigger, the Trance Gate's wheel shows its envelope in every step,
the Stereo Widener draws the image with the lows inside it, Ring Mod picks its modulator by picture, and Utility has
its switches in two columns.

## Requirements

- R1. A project saved before this change sounds the same: every new parameter is neutral by default.
- R2. A card never changes its width while you use it.
- R3. Drawing the cards doesn't get slower.
- R4. Every control is reachable for assistive technology, with the picture's name on the picture.
- R5. Cards read well in both themes.

## Acceptance checks

- A1 (R1): `builtin_output_slider_trims_the_finished_signal` in `engine/tests/devices/test_builtin.cpp`; the tests of each device cover
  what the control does.
- A2 (R2): the width tests in `crates/dstudio-core/src/builtin/mod.rs`.
- A3 (R3): the render benchmark, and the rows "Auto Filter" to "Widener" of the engine benchmark.
- A4: review states `reference-<effect>`, dark and light.
- A5: self-test section `builtin_devices`.

## Out of scope

- The effects' windows. They keep their layout here and get a spec of their own.

## Open questions

None.
