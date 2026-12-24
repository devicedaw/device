# Plan: Follow

Spec: [spec.md](spec.md)

## Approach

The core knows the song, the engine knows the moment. So the core turns the chords into two numbers, one with the root, bass
and scale and one with the chord's notes, and sends them as stepped automation lanes of the device. The engine already
plays lanes to the sample through loops and jumps, so Follow needs no other way in.

`play` in the core does what the device does, for clips only. The card's strip and Flatten use it, so neither has to run the
engine. A test on each side plays the same notes.

Arpeggiated chords go through the Arpeggiator of spec 042: the engine device has one inside, and the core plays its pattern
order and step rules in `Run::play`.

Switch keys change the part, octave and hold of the running device, not the project: playing must not fill the undo list.
The card reads the state back from the device. A press on the card writes the parameters, with `touch` counted on so that
the device takes them even if they are what the project already said.

## Changes by layer

- **Engine (`engine/`):** `devices/follow.cpp`, its tests, a benchmark row.
- **Core (`crates/dstudio-core`):** `builtin/follow.rs`, `snapshot.rs` (the lanes), `chord.rs` (chords read in one pass),
  `builtin/arpeggiator.rs` (`Run::play`).
- **App (`crates/dstudio-app`):** `devices_ui/editors/follow.rs`, its menus, the self-test section.

## Checks against the principles

- [Audio thread](../principles.md): fixed arrays only.
- Performance: the strip is worked out once per project change, and drawn again only when the playhead has moved a pixel or
  so in it.
