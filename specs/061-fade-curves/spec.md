# Bend a clip's fades

Status: Done · Spec: 061

## Problem

A clip's fades were straight lines. A straight fade-out sounds as if it stays and then drops, and a straight crossfade dips in the
middle; there was no way to change either. Removing a fade meant dragging its handle all the way back.

## Behaviour

- A fade shows a diamond on its line, halfway along, while the clip is hovered or selected. Fades too short on screen for one don't.
- **Drag the diamond** up or down: the fade bends through it. Up is loud sooner, down stays quiet for longer.
- **Double-click a fade's handle**: the fade goes, with its bend. **Double-click the diamond**: the fade is a straight line again.
- Dragging a handle keeps the fade's bend. Splitting a clip leaves the fade-in on the first part and the fade-out on the last.
- Each change is one undo step, "Clip Fade Change".

## Requirements

- R1. The curve is that of an automation segment, so the same bend looks and sounds the same in both. (Since
  [072](../072-fade-shapes/spec.md) it is an S.)
- R2. Playback, exports and everything rendered from a clip follow the curve that is drawn.
- R3. Straight fades cost and sound exactly what they did; projects without curves are saved as before.

## Acceptance checks

- A1 (R1, R3): core tests in `tests/clip_fades.rs` (saving, splitting, limits) and `curve_shapes` (the diamond's height and back).
- A2 (R2): engine test `clip_fade_curves_bend_the_ramps`; `dstudio_clip_fade_bench` has a row for curved fades.
- A3: self-test "fades": the diamond dragged with the mouse, then a double-click on the handle.

## Out of scope

- S-shaped fades: [072](../072-fade-shapes/spec.md).

## Open questions

None.
