# Take lanes that read as clips

Status: Done · Spec: 071 · Extends: [060](../060-take-lanes/spec.md)

## Problem

Take lanes were thin strips under the track, in dimmed colours, oldest first, and stayed shut until you found the chevron. While a
loop recorded, one red clip ran on past the loop's end over the bars after it, so you could not see the pass you were playing
against the one before.

## Behaviour

- A clip recorded round a loop opens its take lanes by itself. The triangle in its title closes and opens them, and beside it is the
  number of takes.
- The title says which take plays: "Take 3", or "Comp" when several do. A clip that was given a name keeps it in front.
- The lanes stand in the track's row, edge to edge, the newest first. Each is drawn like a clip: title, body in the track's colour,
  grid and waveform. Where the clip plays another take the lane is dark. The lane pressed last is light, as a selected clip is.
- The row grows with its lanes, header included. Other clips on the track stand over the whole row.
- Thin lines in the clip show where it changes from one take to the next.
- While a loop records, the last whole pass stays in the track's colour under its name, and the pass in progress grows over it in red
  from the loop's start.

## Requirements

- R1. Everything 060 says about choosing, dragging, clicking, deleting and saving takes still holds.
- R2. The height drag of a track, Zoom to fit and the automation rows work from the row without its lanes.
- R3. The waveform of a recording in progress keeps up for half an hour at the zoom the app opens with (it stopped after minutes).

## Acceptance checks

- A1. Self-test: a loop recording shows its last pass and the one in progress, then opens its folder; the lanes are newest first
  and make the row taller; the triangle closes it; drag, click, delete and the name click work as before.
- A2. Review state `review-take-lanes`, dark and light.

## Out of scope

- Take lanes for MIDI recordings.
- Remembering which folders are open with the project.

## Open questions

None.
