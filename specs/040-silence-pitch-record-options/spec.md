# Remove silence, pitch in cents, record options

Status: Done · Spec: 040

## Problem

Cleaning up a vocal or a long recording means splitting it by hand at every pause. An audio clip's pitch only
moves in whole semitones, so a sample that is slightly off can't be tuned to the song. And playing more notes
over a MIDI clip puts a second clip on top of the first instead of adding to it, with no way to choose.

## Behaviour

**Remove silence** (clip menu, and an action in Settings › Shortcuts without keys) turns an audio clip into the
parts of it that can be heard. The parts stay where they played and are selected. A little of the quiet before and
after each part stays, so attacks and tails aren't cut, and pauses shorter than a fifth of a second stay in. Each
part still knows the whole file: drag its edge to get the silence back. When nothing in the clip can be heard, or
nothing is silent, a message says so and the clip stays as it is.

**Pitch.** The audio clip editor's footer has Semitones and Cents. Both drag, and take a typed value after a
double-click. Cents run from -50 to +50 and carry over into semitones.

**Record options.** The chevron beside the record button (or a right-click on it) opens a small panel:

- *Count-in*: Off, 1 bar or 2 bars, which was a menu before.
- *MIDI recording*: with **Overdub**, notes played over a clip join it. **Replace** also takes out the clip's own notes
  in the time that was recorded. Notes played where there is no clip make a new one, up to the next clip.

## Requirements

- R1. Every part must keep its place, its gain, pitch and warping, also in warped and reversed clips.
- R2. The parts and the clip they came from must be one undo step.
- R3. Projects without cents must save as before. Cents must reach playback, exports and the drawn length.
- R4. Recording over a looping clip or a step pattern must write into the part that repeats.
- R5. A recording pass must stay one undo step, audio takes and MIDI together.

## Acceptance checks

- A1 (R1, R2): `removing_silence_keeps_every_part_where_it_played`, `long_quiet_splits_and_short_quiet_stays`,
  self-test step "silence:".
- A2 (R3): `transpose_with_warp_off_varispeeds_the_clip`, self-test step "cents:".
- A3 (R4, R5): `notes_over_a_clip_join_it_or_replace_its_own`,
  `one_clip_per_armed_instrument_track_in_one_undo_step`.
- A4: self-test steps "count-in:"; review states `review-count-in-menu` and `review-warp`, dark and light.

## Out of scope

- Settings for what counts as silence.
- Fades at the edges of the parts.

## Open questions

None.
