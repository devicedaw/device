# Undo selects what it brings back

Status: Done · Spec: 075 · Extends: [058](../058-groups-in-groups/spec.md), [059](../059-several-tracks/spec.md)

## Problem

After an undo you had to look for what it changed: a clip that came back on another track, or far from where you were working, was not
selected. And Delete on a group left its tracks behind, which is what Ungroup does.

## Behaviour

- Undo and Redo select the tracks and clips they bring back, and the clips they move or resize. So you see what changed, and the next
  key acts on it.
- A step that changes something else (a mute, a volume, notes) leaves the selection as it is.
- The bottom panel keeps its tab.
- Delete on a group deletes everything in it, in one undo step. The track below is selected then.

## Requirements

- R1. Delete with a group and some of its own tracks selected is the same as Delete on the group.
- R2. Ungroup keeps the group's tracks, as before.

## Acceptance checks

- A1: app test `undo_and_redo_select_the_clips_they_bring_back_or_move`.
- A2 (R1): app test `deleting_a_group_takes_its_tracks_and_undo_selects_them_again`.

## Out of scope

- Devices and automation points: undo does not select them. Notes came later ([078](../078-selection-keys/spec.md)).

## Open questions

None.
