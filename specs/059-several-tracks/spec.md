# Select and edit several tracks at once

Status: Done · Spec: 059

## Problem

Only one track could be selected. Grouping four drum tracks took one ⌘G and three trips to the Out menu, and muting, colouring or
deleting several tracks was one step for each.

## Behaviour

- **⌘-click** a track header or a mixer strip to add it to the selection or take it out. **⇧-click** selects every track from the
  selected one up to it. A plain click selects one track again.
- One of the selected tracks is the one the bottom panel and the channel strip show: the last one clicked, or the first of a range.
- What is done to one of the selected tracks is done to all: group (⌘G), duplicate, delete, fold, colour, the M, S, R and I
  buttons and their keys, and dragging the header. Each is one undo step. The switches all go to the state the clicked one gets.
- Doing the same to a track that isn't selected changes that track only.
- Right-click on a selected header opens the menu for all of them; on another it selects that one first.

## Requirements

- R1. A track inside a selected group comes along with the group once, and stays in it.
- R2. With one track selected, everything works as before.

## Out of scope

- Sends and devices: these change the track they belong to. Volume and pan came with [079](../079-mixer-strips/spec.md).
