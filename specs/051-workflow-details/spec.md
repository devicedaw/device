# Arming by selection, automation in the track's colour, returns beside the master

Status: Done · Spec: 051

## Problem

To play or record an instrument you had to press R on its track first, even with nothing else armed. Automation lanes were
coloured by parameter, so two tracks' volume lanes looked the same, and the shade over the clips hid their titles. In the
mixer, return strips scrolled away with the tracks.

## Behaviour

- **Arming by selection:** while no track is armed with R, the selected audio or instrument track is armed. Its R is tinted
  red (on an instrument track its I too). It plays the keyboard and records. Arming any track with R switches this off, so
  what you armed yourself stays the only thing that records. A recording keeps the track it started with.
- **Automation:** a lane's line, points, values and the parameter's name have the track's colour, a little lighter; the
  master's are white. A lane without points is a thin dashed line at the parameter's value, with no value beside it. The
  first point also puts one at bar 1, so the song before it stays as it was. Clips fade under the lanes, their titles stay
  bright.
- **Mixer:** return strips stand beside the master and stay there while the tracks scroll. **Add track** follows the last
  track.
- **Shortcuts:** Settings › Shortcuts shows the fixed talk key with the assistant's keys.

## Requirements

- Selecting a track is not an edit: arming by selection makes no undo step and is not saved.
- With nothing that can be recorded, Record still says what is missing.

## Out of scope

- A colour of one's own for a lane.
