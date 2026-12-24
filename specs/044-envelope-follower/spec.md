# Envelope Follower and modulation on the dials

Status: Done · Spec: 044

## Problem

The LFO moves parameters in time with itself, but nothing moves them with the sound: a filter that opens on every hit or
a reverb that ducks under a voice needs a compressor and some luck. And a modulated dial says little about who moves it
and how far.

## Behaviour

**Envelope Follower** is a modulator like the LFO: it leaves the sound alone and moves other parameters.

- It measures the loudness of its own track, or of the track picked in **Audio from**. **Gain** raises or lowers the level
  first; **Attack** and **Release** say how fast it follows.
- Silence leaves a target where it was set. Full level moves it by the target's amount, up or down.
- The card shows the level as it scrolls by, with the sound behind the envelope, and lists the targets with their amounts.
- **Map** works as on the LFO: click it, then the control to move.

Modulated dials look the same everywhere:

- the reach of each source is an arc around the dial, and a dot rides at the live value;
- the menu of a control lists **New LFO**, **New Envelope Follower** and the track's modulators, each with its amount.

Both modulators have their own category, **Modulators**, in the browser and the Add device menu.

## Requirements

- R1. A target follows the level one audio block later, in steps of 32 frames.
- R2. Attack and release times hold at any sample rate and block size.
- R3. The audio thread must not allocate or lock.
- R4. Projects with LFO links open and sound as before.

## Acceptance checks

- A1 (R1, R2, R3): `engine/tests/devices/test_envelope_follower.cpp`, and the sanitizer jobs.
- A2 (R4): `crates/dstudio-core/tests/modulation.rs`.
- A3: self-test section `modulation`: add, map, amount, live value, undo.
- A4: review state `reference-envelope-follower`, dark and light.
- A5: the engine benchmark row "Envelope Follower".

## Out of scope

- Following a band of the sound. A filter before the follower on a bus track does that.

## Open questions

None.
