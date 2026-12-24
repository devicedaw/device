# Five new effects

Status: Done · Spec: 046

## Problem

Some everyday jobs have no device of their own. Pumping a pad under the kick takes a Shaper and a sidechain; clearing a
space for a voice takes an EQ that somebody moves by hand; making a voice deeper without making it slower, placing a boost
only in the middle of the stereo picture, or playing the last bar back in pieces isn't possible at all.

## Behaviour

**Ducker** turns the sound down along a drawn curve, on the grid (1/8 to a bar) or each time a key goes over the
**Threshold**. The curve is edited like a Shaper lane, or picked from two banks of ready shapes. **Shift** moves it in
time, **Mix** scales how far it goes down, **Band** ducks only the lows under **Split**, and **Key** listens only to the
lows or highs of the key. **Loop** repeats the curve while the key stays up.

**Carve** listens to another track and dips this one wherever both are loud, frequency by frequency. **Amount** times
**Range** is the deepest dip, **Focus** goes from broad dips to narrow ones around the other track's peaks, two limits
keep it out of the lows or highs, **Speed** is how fast the dips move, and **Listen** plays only what is taken out. The
graph shows both sounds and the dip; the Amount line and the limits can be dragged.

**Depth EQ** is an eight-band EQ whose bands have a **Depth**. At 0 % a band works on the whole sound. Towards 100 % a boost
moves into the middle and a cut into the sides, so a sound comes forward or falls back. Three views: **Front** (the
curve), **Stage** (the bands standing on a floor that runs away from you) and **Top** (frequency by depth). Dots can be
dragged in all of them, on the stage also the marks on the floor.

**Voice Shifter** moves a voice's pitch and formants apart from each other, up to two octaves and one octave. **Transpose**
moves everything by **Pitch**, **Key** puts each note on the nearest of the lit ones, **Robot** holds one note. **Air** adds
breath, and the display shows the sung note and how far off it is. The lit notes follow the project's key until you click
one.

**Weave** plays back what it has just heard in another order, in time with the song. Twelve styles in four families: Loops
(Stack, Shuffle, Bend), Clouds (Mist, Drone, Cascade), Cuts (Stutter, Swap, Ladder) and Taps (Echoes, Skip, Prism).
**Amount** and **Length** mean something else in each style, and say so. **Octaves**, **Reverse**, **Color**, **Wobble** and
**Space** change how the pieces sound, and **Hold** goes on with what is in the buffer.

All five have a card and a window, presets, automation, modulation and a place in the assistant's device list.

## Requirements

- R1. The audio thread must not allocate or lock, and the output must not depend on the block size.
- R2. Carve and Voice Shifter must report their latency, so that tracks stay in line.
- R3. At rest (0 dB bands, no key, Mix 0 %) the sound must pass unchanged.
- R4. What a panel says must be what the engine does: the core and the engine use the same laws.
- R5. Every drag must be one undo step; Escape restores what was there.

## Acceptance checks

- A1 (R1, R2, R3): `engine/tests/devices/test_{ducker,carve,depth_eq,voice_shifter,weave}.cpp`; the sanitizer jobs.
- A2 (R4): the unit tests in `crates/dstudio-core/src/builtin/`.
- A3 (R5): self-test section `new_effect_steps`.
- A4: review states `reference-<id>` and `window-<id>`, dark and light; bench rows in `dstudio_device_bench`.

## Out of scope

- A sidechain for Depth EQ, more than one voice in Voice Shifter.

## Open questions

None.
