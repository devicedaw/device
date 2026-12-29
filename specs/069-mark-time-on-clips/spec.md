# Mark time on clips and empty lanes

Status: Done · Spec: 069 · Extends: [012](../012-timeline-tools/spec.md), [021](../021-smart-fill/spec.md)

## Problem

A clip can be grabbed anywhere, so a small slip while pointing at a bar moves it, and marking time across clips
needs another tool. Smart Fill's box needs its mode switched on first, so most people never see it. And the clips
of the selected track are all drawn light, which makes it hard to see which of them is selected.

## Behaviour

With the Selector:

- **A clip's title** moves the clip, as before (⌥ copies, ⇧-click adds to the selection). A click on it selects the
  clip and, while the song is stopped, takes the playhead to the clip's start.
- **A clip's body**, below the title, marks time. Dragging over it marks a range on the grid, also across tracks,
  and the edit keys act on that range as they do with the Marquee tool. The range is a plain grey over the lanes and
  the bodies of the clips, under their notes and waveforms; titles stay in their colour. A click puts the playhead
  there, selects the track and shows the clip in the editor without selecting it, so Delete leaves it alone.
- **An empty lane**: a drag along one audio or instrument track outlines the bars it covers and opens the Smart Fill
  box for them, with the mode on or off. The outline grows to whole bars, or to the lines of the grid that is picked.
  A drag that touches a clip or another track is a selection box, as before.
- **With Smart Fill on**, the empty bar under the pointer has a dashed outline and a click opens the box for it.
- ⌥-drag still copies a clip from anywhere on it, and the edges still trim, loop and stretch.

A clip that isn't selected is drawn in the track's colour, whether its track is selected or not. A selected one has a
light body.

## Requirements

- R1. The range, the box and which clip is shown are view state: none of it is saved or undoable.
- R2. The edit keys never act on a clip that is only shown.
- R3. Marking time never moves a clip, and moving one drops the range.
- R4. Snapping off (or ⌘ held) marks exactly what was dragged.

## Acceptance checks

- A1 (R2, R3): unit tests `a_clip_moves_by_its_title_and_its_body_marks_time` and
  `a_click_on_a_body_shows_the_clip_without_selecting_it`.
- A2: unit test `a_drag_along_an_empty_lane_opens_the_box_for_whole_bars`.
- A3: self-test: dragging clips by their titles, the Marquee range, Smart Fill.
- A4: review states `review-marquee-range`, `review-clip-selection` and `review-smart-fill`.

## Out of scope

- The Smart Fill box itself.

## Open questions

None.
