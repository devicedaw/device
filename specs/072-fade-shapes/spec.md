# Fades that bend into an S

Status: Done · Spec: 072 · Extends: [061](../061-fade-curves/spec.md)

## Problem

A bent fade had the curve of an automation segment: it left one end abruptly and only eased into the other, so a long fade-in still
came in with a corner. The waveform under a fade was drawn at full size, the lines stayed on every selected clip, and the area above
them was dark enough to hide the grid.

## Behaviour

- Dragging a fade's diamond bends the fade into an S through that height: flat where it starts, flat where it ends. It goes from a
  quarter to three quarters of the way up; the further from the middle, the flatter the ends.
- The waveform shrinks with the fade, as it sounds.
- The area above a fade is always a little darker. Its line, handle and diamond show while the pointer is on the clip.
- Double-clicking the diamond makes the fade a straight line again, as before.

## Requirements

- R1. With `c` the bend (-1 to 1), the gain at `t` from the silent end is `t^p / (t^p + w (1 - t)^p)`, `p = 1 + 1.7 |c|`,
  `w = (2 + c) / (2 - c)`. The core, the engine and the shader use the same.
- R2. A straight fade sounds, costs and is saved exactly as before.
- R3. Automation keeps its own curves.

## Acceptance checks

- A1 (R1): core test `a_bent_fade_is_an_s_through_the_height_it_was_dragged_to`; engine test `clip_fade_curves_bend_the_ramps`.
- A2 (R2): the engine's other fade tests pass unchanged; `dstudio_clip_fade_bench` compares straight and bent fades.
- A3: review state `review-clip-fades`, dark and light; self-test "fades".

## Out of scope

- Setting a crossfade's shape for both clips at once.

## Open questions

None.
