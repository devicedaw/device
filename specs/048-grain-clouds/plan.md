# Plan: Granular reverb and three new Grains controls

Spec: [spec.md](spec.md)

## Approach

The Granular mode is the Haze network with one step after it: the output goes into a stereo delay line, and grains read it
back with a sine-squared window. Reading after the feedback network leaves its decay law alone, so the tail still fades at
Decay. A grain that is raised in pitch starts far enough back never to overtake the write position. The gain is set
from the number of grains that overlap, so Density changes the texture and not the level.

In Grains, Swell warps the position at which a grain reads its window, Octaves adds twelve semitones after the scale, and
Follow is a level follower on the input that scales the grains before their reverb.

New parameters go at the end of both lists, because the engine takes them by position.

## Changes by layer

- **Engine (`engine/`):** `devices/reverb.cpp`, `devices/grains.cpp`, two rows in the device benchmark.
- **Core (`crates/dstudio-core`):** `builtin/reverb.rs`, `builtin/grains.rs`, two Reverb presets.
- **App (`crates/dstudio-app`):** the tail picture in `devices_ui/panel_fields.rs`, both windows in
  `devices_ui/window/fields.rs`.

## Checks against the principles

- [Evidence](../principles.md): engine tests for the decay time, the detune, the octaves, the swell and Follow; the device
  benchmark covers the new mode at its default and at its densest.
- [Original work](../principles.md): own DSP, picture and presets.
