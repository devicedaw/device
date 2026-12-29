# The track menu for several tracks

Status: Done · Spec: 081 · Extends: [059](../059-several-tracks/spec.md), [076](../076-slim-tracks/spec.md)

## Problem

With several tracks selected, the menu still read "Delete track" while it deletes them all, and it offered things that only the
clicked one would do, such as Copy effects. There was no way back to the usual height for one row, only for all of them at once,
with a double-click on a slider few people try.

## Behaviour

- For several tracks the menu names their number: "Duplicate 2 tracks", "Duplicate 2 tracks with clips", "Group 2 tracks",
  "Delete 2 tracks". It leaves out what acts on one track: Open, Insert empty MIDI clip, Bounce track in place, Copy effects and
  Paste effects.
- **Reset track height**, or "Reset 2 track heights", gives the menu's tracks the usual row height. **Reset all track heights** does
  so for every track. Tracks folded to one line open again.
- **Insert empty MIDI clip** is in an instrument track's header menu too. It goes in at the playhead and opens, as with ⌘⇧M.

## Requirements

- R1. Row heights are no undo step, as before.
- R2. Return rows keep their height, so their menu has only "Reset all track heights".

## Acceptance checks

- A1 (R1): app test `the_menu_counts_several_tracks_and_resets_their_heights`.
- A2: self-test step "track menu: Rename… to Delete track and the five add-track rows, in order; track 1 selected".

## Out of scope

- The clip menu. Its labels fit any number of clips.

## Open questions

None.
