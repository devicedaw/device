# Build one performance from several takes

Status: Done · Spec: 060

## Problem

A looped recording keeps every pass as a take of one clip, but only the clip menu's list showed them, by number. To hear another
take you opened the menu again, and to combine takes you split the clip by hand, chose a take for each part and faded the cuts.

## Behaviour

- A clip with several takes has a chevron in its title. It opens the clip's take lanes: one per take under the track's row, as wide
  as the clip, with the take's name and waveform. The chevron closes them again. Tracks below move down.
- Where the clip plays a take, that part of its lane is lit in the track's colour. The rest is dimmed.
- **Drag** across the body of a lane: the clip plays that take over the range, on the grid (⌘ off it). Escape gives up the drag.
- **Click** a lane: the clip plays that take between the nearest boundaries, or all through when there are none yet.
- **Click a lane's name**: the clip plays that take all through, and the boundaries go.
- **Right-click** a lane: Use Take N, Delete Take N. Where a deleted take played, the clip's own take plays.
- Each boundary is a crossfade of 10 ms.
- The clip shows the audio it plays and is named "… · Comp". The clip menu's Takes still picks a whole take; none is ticked while the
  clip plays several.
- Each choice is one undo step ("Comp Takes", "Choose Take", "Delete Take N"). Takes and boundaries are saved with the project; which
  folders are open is not.

## Requirements

- R1. A clip put together from takes is still one clip: it moves, trims, splits, warps, reverses, loops, fades and copies as any other,
  and each part keeps its take.
- R2. Playback, exports, Consolidate, Bounce, stems and the waveform all have the same audio.
- R3. Projects from before open unchanged, and a clip that plays one take is saved as before.

## Out of scope

- Moving a boundary by its edge, and setting the crossfade's length.
- Take lanes for MIDI recordings, whose loop passes join in one clip or replace each other.
- Send to Sampler of a clip that plays several takes: it plays the recorded file itself, so Consolidate comes first.
