# Keys that select, loop and zoom

Status: Done · Spec: 078 · Extends: [025](../025-song-ready-roadmap/spec.md)

## Problem

There was no key to select every clip, and none to let go of the selected ones. W and H filled the view, and the zoom you had
before was gone. ⌘L turned a loop on that only the transport bar turned off, and every loop you tried took a place in the undo history,
between the edits you wanted to undo.

## Behaviour

- ⌘A selects every clip of the song. In the piano roll it still selects the clip's notes.
- Escape lets go of the notes selected in the piano roll, and pressed on the timeline of the selected clips. Their track stays
  selected.
- Undo and Redo select the notes they bring back or change in the clip shown in the piano roll.
- A click in the empty space below the tracks lets go of the clips and the track, and puts the playhead there.
- W (or Z) fits the selected clips, or the song, to the width of the lanes, with some room around them. Pressed again it goes back to
  the zoom and place before. H does the same for the row heights.
- ⌘L on clips, a marker or a marked range loops them. Pressed again it turns the loop off.
- Moving the loop or turning it on or off is not an undo step, like the playhead.
- B turns the automation pencil on and shows the automation it draws on.

## Requirements

- R1. W and H go back only while the view is still the one they made. After another zoom or scroll they fit again.
- R2. A loop the assistant sets as part of an edit stays in that edit's undo step.
- R3. The loop is saved with the project.

## Acceptance checks

- A1: app test `select_all_loop_and_a_click_below_the_tracks`.
- A2 (R1): app test `w_and_h_pressed_again_go_back`.
- A3: app test `undo_and_redo_select_the_clips_they_bring_back_or_move`, its notes part.
- A4: self-test steps "loop enabled in project + UI, not an undo step" and "loop end extended by 4 beats, not an undo step".

## Out of scope

- The loop inside a clip: it changes what the song plays, so it is an edit and an undo step.

## Open questions

None.
