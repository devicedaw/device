# Moving devices around

Status: Done · Spec: 063

## Problem

A device could be dragged along its own chain and duplicated there, but not taken to another track. Copying one effect meant copying a
whole track's effects. With an effect selected, Delete removed the track it was on.

## Behaviour

- **Right-click a device** (its header, or a folded one) for Replace, Open window, Cut, Copy, Paste, Duplicate and Remove. An
  instrument has Replace and Open window, and Remove when it is a plugin.
- **⌘C, ⌘X, ⌘V and Delete** act on the selected effects. A copy goes after the selected effect, or at the end of the selected
  track's chain, and is selected. ⌘V pastes whatever was copied last: clips, a range, chords, markers or effects.
- **Drag a device onto another track**, on its header or its lane, or onto the master, to put a copy at the end of that track's
  chain. The track lights up under the pointer, as for an effect from the browser.
- **Right-click the space between two devices** for the menu of its + button.

## Requirements

- R1. A chain moves with the devices in it, their macros and their modulation. A link to a device that isn't among the copies goes.
- R2. A chain pasted at a device inside a chain goes after that chain, since chains don't go in chains.
- R3. MIDI effects go on instrument tracks only.
- R4. Each of these is one undo step.
- R5. Delete with an effect selected never touches the track or its clips.

## Acceptance checks

- A1 (R1, R2, R3): unit test `copies_of_effects_can_go_on_any_track` in `effect_edit.rs`.
- A2 (R4, R5): self-test steps `effects:` cut, paste and delete with the keys, and drag a card onto another track.

## Out of scope

- Dragging an instrument onto another track.
- Moving a device to another track by dragging (it copies; cut and paste moves it).

## Open questions

None.
