# The clip editor over the devices

Status: Done · Spec: 050

## Problem

The bottom panel shows either the clip editor or the devices. Working on notes and on the sound that plays them meant
switching tabs back and forth.

## Behaviour

- A button in the header of the bottom panel, left of Collapse, puts the clip editor over the devices. A click on it again
  brings the two tabs back.
- Stacked, the header row with the track's name stands between the two. **Clip** and **Devices** are dim, since both show.
- The devices keep the height they have as a tab. The clip editor takes the rest, up to the least height of the timeline.
  In a window too short for both, two rows of notes stay in view first.
  Dragging the panel's top edge changes the clip editor alone.
- With no clip selected, the upper part says so, and the devices stay in use.
- The mixer still takes the whole panel. After it closes, the two stand as before.

## Requirements

- Everything in both parts works as in its tab: drops on the devices, menus, the synth, meters, the note and audio editors
  and the step sequencer.
- The stack is remembered in the settings; its height is saved with the project, apart from the height of the tabs.

## Out of scope

- A height of one's own for the devices: their cards have one size.
