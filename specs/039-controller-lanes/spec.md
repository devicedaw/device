# Controller lanes, clip swing and a compact Shape rack

Status: Done · Spec: 039

## Problem

The strip under the piano roll only edits velocity. Pitch bends, mod wheel moves, sustain and expression
can't be written into a clip at all, so a part played with them has to be bounced or automated plugin by
plugin. Swing can only be had by moving notes off the grid for good. And the Shape tab's thirteen controls
are one long column that scrolls out of view in a panel of normal height.

## Behaviour

**Lanes.** The lane under the notes has a header. Click its name to pick what the lane shows: Velocity,
Modwheel, Pitchbend, Sustain, Aftertouch or Expression. Drag the lane's top edge to make it taller. An axis
at the left names the ends of the range (Pitchbend: +1, 0, -1).

A controller lane holds points: a stem with a dot in the clip's colour. A point's value holds until the next
one.

| Tool | Click or drag | Result |
|---|---|---|
| Select | double-click | adds a point |
| Select | drag a point | changes its value, and that of the other selected ones |
| Select | drag on empty space | selects the points in the box |
| Draw | click | adds one point, on the grid |
| Draw | drag | a point on every grid step it crosses |

Delete removes the selected points. In the velocity lane an empty drag selects the notes in the box; with the
pencil on it paints velocities across the notes it crosses.

**Playback.** The clip's instrument, built in or a plugin, gets the points as MIDI controllers in time with
the notes. When playback starts in the middle, the value in effect there applies. When it stops, or the clip
ends, every controller returns to its rest position.

**Swing.** The footer's Swing group has a grid (1/8 or 1/16) and an Amount. Every second grid step plays
later, by up to half a step. The notes stay where they were written, so Amount can be turned back to 0 at any
time, and notes drawn later swing too. Piano roll and timeline show the notes where they play.

**Shape rack.** Two controls to a row, so all of them are in view. A slider shows its value in the place of its
name while the pointer is on it. The Shape switch, its three brushes and Reset sit under the rack instead of in
the toolbar.

## Requirements

- R1. A point must reach the instrument at its exact frame, before the notes that start there, live and in
  exports.
- R2. Controllers must never stay moved: not after stopping, a jump, a loop, or a clip's end.
- R3. Copying, splitting, trimming, looping and doubling a clip must keep what its points and its swing play.
- R4. MIDI files must carry the points and the swung notes. Projects without either must save as before.
- R5. Each gesture must be one undo step.
- R6. Swing must only move notes that sit on an odd grid step.

## Acceptance checks

- A1 (R1, R2): engine tests `controllers_follow_playback_and_return_to_rest`,
  `clip_controllers_bend_and_fade_a_built_in_instrument`.
- A2 (R3): `a_loop_repeats_its_points_from_the_value_it_started_with`, `a_split_keeps_the_value_at_the_cut`,
  `the_next_clip_wins_where_two_clips_meet`, `the_parts_of_a_split_play_what_the_clip_played`.
- A3 (R4, R5): `points_are_one_undo_step_and_stay_in_order`.
- A4 (R6): `every_second_step_plays_late`.
- A5 (R5): self-test sections `piano_roll_steps` ("lanes:", "swing:") and the Shape steps of the patterns.
- A6: review states `review-pr-lane`, `review-pr-lane-menu` and `review-patterns-3`, dark and light.

## Out of scope

- Recording controllers from a MIDI keyboard into a clip.
- Controllers on separate MIDI channels.

## Open questions

None.
