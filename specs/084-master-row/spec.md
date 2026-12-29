# The Master button

Status: Done · Spec: 084 · Extends: [002](../002-return-tracks-and-sends/spec.md)

## Problem

Beside Returns in the timeline's header is a Master button that was always lit and did nothing. The master's row could not be hidden,
which matters most when the timeline is short.

## Behaviour

- Click Master to hide the master's row at the bottom of the timeline, and again to bring it back. The button is blue while it shows.
- The tracks use the room. With automation shown, the master's lane goes with its row.
- Like the return rows, this is a view: it is kept for the next start, is no undo step and is not in the project. The master still
  sounds, and is still in the mixer.

## Requirements

- R1. With the row hidden nothing at the bottom of the timeline belongs to the master: no click, drop or automation point.

## Acceptance checks

- A1 (R1): app test `the_master_pill_hides_its_row`.
- A2: a settings file from before this shows the row (`prefs` test).

## Out of scope

- Hiding the master in the mixer.

## Open questions

None.
