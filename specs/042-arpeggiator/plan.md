# Plan: Arpeggiator and note effects

Spec: [spec.md](spec.md)

## Approach

A note effect is a built-in device like any other, in the same list on the track, with the same presets, power switch and
undo. What differs is where it stands: its definition is in the MIDI category, and the core keeps every such device in front
of the others, so no order that the engine could not play can be stored.

In the engine a track gathers its notes first, from clips and from the keyboard, then runs the leading note effects over
that list in order, and hands the result to the instrument, built in or plugin. `NoteGate` keeps the count of notes the
effects have started, and ends them when the effects change or stop.

The Arpeggiator works out the grid from the song's position in each block instead of counting time, so jumps and tempo
changes need no special case. Which notes belong to the key is worked out in the core and sent as one parameter, because
the key is the project's and the engine does not know about keys.

## Changes by layer

- **Engine (`engine/`):** `note_effect` in the device descriptor, `NoteGate`, `devices/arpeggiator.cpp`.
- **Core (`crates/dstudio-core`):** `builtin/arpeggiator.rs`, `builtin/mod.rs` (category, place in the chain),
  `snapshot.rs`.
- **App (`crates/dstudio-app`):** `devices_ui/editors/arp.rs`, chain layout (`chain_gaps.rs`, `devminimap.rs`), browser
  and menus.

## Checks against the principles

- [Audio thread](../principles.md): the note lists are sized when the session is published; a full list drops notes
  instead of growing.
- One undo step per drag: the lanes write through the panel's live edit.
