# Fewer steps for common moves

Status: Done · Spec: 062

## Problem

Four things took several steps, or a trip to another panel: trying a part on a track of its own with the same sound, arming several
tracks for one take, looping a clip without opening the clip editor, and getting from a track to its instrument.

## Behaviour

- **⌥-drag a clip below the last track**: a new track with the instrument, effects and mix settings of the clip's own track appears
  there and holds the copy. While dragging, the new track shows as an outline with its name. Clips from several tracks get a new
  track each, in the same order.
- **Record** (R) with several tracks selected and none armed arms the audio and instrument tracks among them. Record again starts
  the take. With one track selected Record starts at once, as before.
- **Loop** and **Stop looping** in a clip's menu do what the Loop switch of the clip editor does, for every selected clip that can
  loop. Step patterns repeat by their own length and have neither.
- **The icon of an instrument track**, and **Open** with the instrument's name in the track menu, open the instrument: the window of
  a plugin, or the card of a built-in one in the Devices view.

## Requirements

- R1. The new track doesn't take the clip track's place in a group, its clips, or its solo and arm switches.
- R2. Each of these is one undo step.
- R3. Looping a clip from its menu gives the range and length that the switch in the editor gives.

## Acceptance checks

- A1 (R1, R2): unit test `copies_below_the_last_track_get_tracks_like_their_own` and the self-test's drag with the mouse.
- A2 (R2): unit test `record_arms_the_selected_tracks_first`.
- A3 (R3): unit test `the_clip_menu_loops_every_selected_clip`.
- A4: self-test: the icon of an instrument track opens the Devices view.

## Out of scope

- Moving (without ⌥) a clip below the last track.

## Open questions

None.
