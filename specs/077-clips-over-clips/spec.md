# A clip put over others replaces them

Status: Done · Spec: 077 · Extends: [025](../025-song-ready-roadmap/spec.md) (S1.7, the crossfade part)

## Problem

A clip dropped onto another one played together with it, hidden under it or on top of it. You heard two basslines at once and saw one.
To put a fill over the end of a loop you first had to cut the loop by hand.

## Behaviour

- A clip you move, copy, paste, import or make longer is heard whole. What it covers of the other clips on its track goes: a clip it covers
  at one end gets shorter, a longer one is cut in two around it, and one it covers completely is deleted.
- It is one undo step with the edit, under the edit's name. Undo brings the other clips back as they were.
- Audio clips blend over a fade. Drop a clip with a fade-in onto the end of another and the two cross over as far as the fade reaches: the
  other one fades out while it fades in. A fade-out does the same with the clip after it.
- Move two crossfaded clips apart and the crossfade goes: both edges are plain again.
- A clip that gets shorter keeps the fade it had there.
- Duplicating a marked range (⌘D) and pasting one replace what is at the new place too.

## Requirements

- R1. Clips moved, copied or pasted together don't cut each other.
- R2. Clips that overlap in a saved project stay as they are until something is put over them.
- R3. A clip that can't be cut at an edge stays whole.

## Acceptance checks

- A1: core test `a_clip_put_over_others_cuts_them_in_one_undo_step`.
- A2 (R1): core test `clips_put_down_together_and_clips_elsewhere_stay_whole`.
- A3: core test `a_faded_edge_blends_with_the_clip_it_reaches`.
- A4: core test `duplicate_copies_the_inside_after_the_range`.
- A5: app tests `a_clip_dropped_on_another_replaces_what_it_covers` and `undo_and_redo_select_the_clips_they_bring_back_or_move`.

## Out of scope

- Recording over clips: that makes takes ([060](../060-take-lanes/spec.md), [074](../074-midi-takes/spec.md)).
- Moving markers with their clips.

## Open questions

None.
