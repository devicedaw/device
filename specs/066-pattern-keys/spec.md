# Choosing a pattern

Status: Done · Spec: 066

## Problem

Comparing the patterns in a clip's sidebar took a click for each. The one you liked stayed a candidate: the clip went on offering its
old notes, and the next set could take the pattern's place.

## Behaviour

- After a click in the pattern list, or on the button that makes patterns, **↑** and **↓** play the pattern above or below in place of
  the clip. A press anywhere else gives the arrows back to the tracks and notes.
- The pattern that plays has a **Keep** pill. It makes the pattern, with its Shape, the clip's own notes: the list stays, nothing in it
  is lit, and the Original pill goes.

## Requirements

- R1. Each step and Keep are one undo step.
- R2. The row that the arrows reach is in view.

## Acceptance checks

- A1 (R1): unit test `arrows_step_through_the_patterns_and_keep_makes_one_the_clips_own`, and the self-test presses ↑ in the list.

## Out of scope

None.

## Open questions

None.
