# Groups in groups, and dragging tracks into a group

Status: Done · Spec: 058

## Problem

A group could hold tracks but not other groups, so "Drums" could not have its own "Percussion" inside. And the obvious way to
put a track into a group, dragging it there, only moved its row: it sat between the group's tracks and still played past the
group. Joining or leaving one took the Out menu.

## Behaviour

- **Groups nest.** ⌘G on a group, or on a track inside one, makes a group in the same place, inside the one around it. A group
  plays its tracks and groups through its effects and fader into the group around it, or into the master.
- Each level is indented once more, with a rail in each surrounding group's colour, and has its own bar across the mixer strips.
  Folding a group hides everything inside it, and its lane sums up all their clips.
- Muting a group silences all that is inside it; soloing one plays all of it, and nothing else.
- **Dragging a track header** shows where the track lands: the line is indented when that is inside a group. Over a row's upper
  half the track goes above it, over the lower half below it, in the group that row is in. The lower half of a group's own row is
  the first place inside it, or the last while it is folded. A group takes along what is inside it. One undo step.
- The **Out** menu of a group lists the other groups.
- Ungroup leaves the tracks where they are, in the group around it if there is one.
- Duplicate on a group copies its tracks with it.

## Requirements

- R1. A group can't end up inside itself: by a drag, the Out menu, an edit from outside or a damaged file.
- R2. Delay compensation holds through any number of groups.
- R3. A project without nested groups sounds exactly as before.

## Out of scope

- Selecting several tracks at once.
