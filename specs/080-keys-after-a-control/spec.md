# The keys keep working after a knob or a field

Status: Done · Spec: 080 · Extends: [038](../038-shortcut-compare/spec.md)

## Problem

Turn a knob on a device, press Space to hear it, and a text field opened instead: a knob you had touched kept Space, Return and the
arrow keys, and Musical Typing went quiet. After typing a tempo, a project name or a device's value and pressing Return, no shortcut
did anything until the next click. And a device's knobs needed a longer drag than those of the apps people come from.

## Behaviour

- After you press or drag a control of a device, every key does what it does elsewhere: Space plays, the arrows change tracks,
  Musical Typing plays notes.
- Return and Escape in the tempo, the project name, a device's value, a modulation amount, a device's name and a macro's name close
  the field and give the keys back.
- A knob goes through its whole range in 136 pixels, everywhere: devices and their windows, the Synth, modulation amounts, the
  channel strip, the mixer and the track headers.

## Requirements

- R1. Reached with Tab, a device's control still takes the arrows (a step), Return and Space (type a value).
- R2. A click elsewhere takes the typed value, as before, and leaves the keys to what was clicked.
- R3. The handles of an EQ or filter curve follow the same rule: the arrows, Return and Space reach them only with Tab. Delete still
  takes the selected band of a Character EQ away.
- R4. Sliders, lines and handles stay under the mouse.

## Acceptance checks

- A1: self-test steps "builtin: Space plays, and opens no value field" and "builtin: the typed value is in, and Space plays again".
- A2: self-test step "transport: 97.5 BPM shown with its decimal, and Space plays".
- A3: self-test step "builtin: Threshold −24 → −9 dB (34 of the 136 px for all of it), ONE undo step for the drag".

## Out of scope

- What Delete does after a press on a knob: it goes to the timeline, as before.

## Open questions

None.
