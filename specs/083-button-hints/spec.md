# Hints for the buttons

Status: Done · Spec: 083

## Problem

Most buttons are an icon and nothing else, and resting the pointer on one said nothing. What it does and which key does the same was
only in the manual and the shortcut list. The step sequencer's tabs were the one place with hints.

## Behaviour

- Rest the pointer on a button for a second and a small box under it says what it does, with its shortcut if it has one:
  "Toggle loop (⌘L)". The shortcut is the one set in Settings › Shortcuts.
- While one hint is up, or just was, the next button's comes at once.
- A press or a key takes the hint away, and it stays away until the pointer comes back.
- The box lines up with the button's left edge. It stands over the button where there is no room below, and never leaves the window.
- A button that switches something says what the click will do: "Hide automation", then "Show automation".
- In the device overview the hint is the name of the device under the pointer.

These have one: the transport and its options, the panel buttons at the top right, Browser, Returns, Smart Fill, the tempo and chords
button, automation, draw mode and the tool in the timeline's header, Back and Forward and the preview bar in the browser, M S R I in
the channel strip and the mixer, the header of every device card, the tools over the piano roll and the step sequencer, and the
assistant's buttons.

## Requirements

- R1. One hint at a time, drawn over everything else, and it never takes a click.
- R2. Nothing is drawn or timed while the pointer rests on no button.

## Acceptance checks

- A1: self-test steps "hint: it says what the button does, with its key" and "hint: a key takes it away".
- A2: review state `review-step-sequencer-6` shows the hint of a sequencer tab.

## Out of scope

- Knobs, faders and fields, which have their name beside them, and M S R I in the track headers.

## Open questions

None.
