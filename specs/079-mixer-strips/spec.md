# Mixer strips

Status: Done · Spec: 079 · Extends: [002](../002-return-tracks-and-sends/spec.md), [059](../059-several-tracks/spec.md)

## Problem

A mixer strip had an empty pill where its effects should be, so you left the mixer to see or switch one. The sends were thin sliders that
took the room above them. Levels could only be dragged, and with several tracks selected each fader moved alone. The mixer's key did
nothing while the panel was shut.

## Behaviour

- Every strip lists its track's effects, the master's too, a pill each in chain order. A chain is one pill. The pill's power button
  switches the effect on or off, a click on its name selects it and opens its window, and its arrow opens a menu: Remove, Copy, Paste,
  Create chain, then the effects used last and the categories to put one in its place. After a chain it adds one.
- The empty pill under them opens the same menu to paste or add an effect at the end of the chain.
- An effect picked in the mixer opens its window.
- The Sends section has room for two sends and leaves the rest of the strip to the effects. Each send is a pill with the return's letter,
  which opens its options, and a knob. A send that sends nothing is dim. Double-click a knob for 0 dB.
- Effects or sends that don't fit scroll with the wheel, and fade out at that edge.
- Double-click a level, in the mixer or the channel strip, to type one ("-6", "-inf"). Trim, Width and Pan in the channel strip take a
  typed value the same way. Enter or a click elsewhere takes it, Escape leaves it as it was.
- Double-click a strip's name to rename the track there.
- Drag the volume or the pan of one of several selected tracks, in the timeline, the mixer or the channel strip, and the others move as
  far. One drag is one undo step.
- The mixer button opens a panel that is shut. ⌘⌥M opens the mixer, and shuts the panel while the mixer shows. Clip and Devices over the
  mixer lead to that tab.

## Requirements

- R1. Tracks moved together keep the distance they had when the drag began, also when it goes past an end of the scale and back.
- R2. A silent track stays silent when a louder one is dragged with it.
- R3. A typed value goes to the track the field opened on, also when another one is selected while it is open.
- R4. Text that is no value changes nothing.
- R5. A track whose volume or pan is written as automation takes its part of the drag there.

## Acceptance checks

- A1: app test `pills_show_the_effects_and_their_menu_replaces_or_adds`.
- A2 (R1, R2): app test `faders_and_pans_of_selected_tracks_keep_their_distance`.
- A3 (R4): app test `typed_levels`.
- A4: self-test steps "master: the Compressor is off, its pill too", "master: it offers to paste and to add an effect", "master: its level
  is -6 dB", "the shortcut shut the panel with the mixer in it" and the mixer's send steps.

## Out of scope

- Moving effects by dragging their pills: that is on the Devices tab.
- Note effects and modulators on the strips. They are on the Devices tab too.

## Open questions

None.
