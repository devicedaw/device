# Follow

Status: Done · Spec: 043

## Problem

The Chords row (spec 035) says what a song's harmony is, but nothing plays to it. Someone who doesn't know which notes
fit has to work them out key by key, and changing a chord later means rewriting every part.

## Behaviour

**Follow** is a note effect (spec 042) in front of the instrument. Whatever keys are played, the instrument gets notes that
fit the chord of the moment.

- **Follow** picks where the chords come from: *Auto* takes the Chords row, or, while that is empty, what the other MIDI
  tracks play; *Chord Track* only the row; or one track.
- **Layout: Keyswitch.** The first octave from **Starts at** holds switches: C, D and E pick **Chord**, **Melody** or
  **Bass**, F toggles **Hold**, G and A move the output an octave down or up. The keys above play the picked part.
- **Layout: Zones.** Above the switches, bass, chords and melody each have their own keys, so one keyboard plays all three.
- *Chord* and *Bass* count from the chord's root: every C plays the chord itself, the D above it the next step of the
  scale, and so on. *Melody* plays the key itself, moved up to the next note of the scale.
- The scale is the project's key if the chord belongs to it, or else the usual one for that kind of chord.
- Held notes move when the chord changes.
- **Chord: Hold** sounds the chord as played, **Arp** plays it as a pattern with its own Pattern, Rate, octaves, retrigger and
  range.
- The card shows the chords of the four bars around the playhead, the notes the clips become there, and the keyboard: what
  each part of it does, the keys in the scale and the ones that are down.
- **Flatten** writes what Follow plays into clips: *to new track* makes a track below without Follow and turns the original
  clips off; *in place* rewrites the clips and turns Follow off.

## Requirements

- R1. Chord changes are exact to the sample, at any block size, after loops and jumps.
- R2. No note may hang when a chord, part, octave or layout changes under held keys.
- R3. The card's strip, Flatten and the sound must agree.
- R4. The audio thread must not allocate or lock.
- R5. Flatten is one undo step.

## Acceptance checks

- A1 (R1, R2, R4): `engine/tests/devices/test_follow.cpp`, and the sanitizer jobs.
- A2 (R3): `follow_takes_the_chords_row_to_the_engine_and_into_clips` in `crates/dstudio-core/tests/core.rs`, and the unit
  tests in `builtin/follow.rs`.
- A3 (R5): self-test section `follow_steps`.
- A4: review state `reference-follow`, dark and light.
- A5: benchmark rows "Follow" (core `steps`, engine "Controllers in clips and note effects").

## Out of scope

- Reading chords from audio tracks.

## Open questions

None.
