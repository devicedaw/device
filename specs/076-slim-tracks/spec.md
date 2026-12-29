# Tracks on one line

Status: Done · Spec: 076 · Extends: [010](../010-parity-roadmap/spec.md) (G2, the zoom sliders)

## Problem

In a song with many tracks you want the ones you are done with out of the way without losing sight of them. The row height slider
stopped at three quarters of a normal row, and U only worked on groups. A row made very low by hand lost its M, S and volume.

## Behaviour

- U folds the rows of the selected tracks to one line, and opens them again. A folded row shows the track's number, icon, name, M, S and
  volume, and its clips as their titles.
- U on a group folds the group's own row. The chevron beside its name still hides the tracks in it.
- Drag the lower edge of a folded row to open it to the height you drag it to.
- The row height slider goes from one line to five times the normal height, in even steps. It leaves folded rows folded.
- H fits the open rows into the height the folded ones leave.
- While automation is shown every row is tall enough for its lane, the folded ones too. They fold again when automation is hidden.
- None of this is an undo step. Which rows are folded is saved with the project, like their heights.

## Requirements

- R1. A folded row keeps the height it opens to.
- R2. A folded row shows no take lanes. They come back when it opens.
- R3. The return rows at the bottom keep their height.
- R4. A row as low as one line looks the same whether U, the slider or a drag made it so.

## Acceptance checks

- A1: app test `u_folds_the_selected_tracks_to_one_line_and_a_drag_opens_one`.
- A2: core tests `track_and_panel_heights_are_view_changes_not_undo_steps` and `track_and_panel_heights_persist_and_default_when_absent`.
- A3: self-test steps "keys: U folded the group's row to one line, its track still shows" and "zoom sliders".
- A4 (R4): review state `review-track-heights`, whose first row is one line.

## Out of scope

- Folding the return rows or the master row.

## Open questions

None.
