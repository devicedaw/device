# Arpeggiator and note effects

Status: Done · Spec: 042

## Problem

Every effect in Device works on sound. There is nothing that works on the notes before they reach the instrument, so
holding a chord and hearing it as a pattern means drawing every note by hand, and it can't be played live at all.

## Behaviour

**Note effects** are devices that stand *before* the instrument. They get the notes of the clips and of the keyboard,
and the instrument gets what they make of them. The browser and the Add device card list them under **MIDI**. Wherever
one is dropped on an instrument track it lands in front of the instrument, and audio effects land behind it. Other
tracks refuse them with a message.

**Arpeggiator** plays the held notes one after the other:

- **Pattern** (thirteen orders: up, down, both ways, from the outside in, random, around the lowest or highest note, all
  at once, as played), **Rate** from 1/32 to a bar with triplets and dotted values, **Octaves** (1 to 4) and **Repeats**
  (1 to 8).
- **Latch** keeps the chord playing after the keys are released, until the next chord or a stop. **Retrigger** starts the
  pattern over with each new chord.
- A lane of up to 32 steps, one kind at a time: **Velocity**, **Octave**, **Gate**, **Chance** and **Swing**. Drag to
  draw. Below it a **Tie** row holds a step into the next.
- The **Gate**, **Swing** and **Chance** dials scale their whole lane. Drawing a step above the dial raises the dial and
  leaves the other steps as they sound.
- **Mode**: *Held* plays the held notes; *Snap* moves them to the nearest note of the key; *Climb* walks up the key from
  the lowest held note. **Sync** follows the project's key, or pick one.
- The bar over the keyboard is the range the notes stay in: drag its ends or the whole bar. Notes outside it move by
  octaves. The keyboard shows the notes the pattern runs over, and the lane the step that plays.

Steps sit on the song's grid while it plays, so a looped or moved clip always sounds the same. With the song stopped the
pattern starts with the first key.

## Requirements

- R1. Timing must be exact to the sample at any block size, and follow tempo changes, loops and jumps.
- R2. No note may hang: not after a stop, a loop, a bypass, a removed device or a moved range.
- R3. The audio thread must not allocate or lock. A track without note effects must cost what it did.
- R4. A drag over steps, ties or the range must be one undo step; Escape restores what was there.
- R5. Built-in instruments, plugins and exports must all get the same notes.

## Acceptance checks

- A1 (R1, R2, R5): `engine/tests/devices/test_arpeggiator.cpp`.
- A2 (R3): the sanitizer jobs; benchmark table "Controllers in clips and note effects".
- A3 (R4): self-test section `note_effect_steps`; `a_step_drawn_above_its_dial_raises_it_and_leaves_the_others`.
- A4: `note_effects_stay_in_front_of_the_instrument` in `crates/dstudio-core/tests/core.rs`.
- A5: review state `reference-arpeggiator`, dark and light.

## Out of scope

- Note effects inside chains, and plugins that turn MIDI into MIDI.

## Open questions

None.
