# Plan: The clip editor over the devices

Spec: [spec.md](spec.md)

## Approach

`Controller::panels_stacked` (a preference) decides what the bottom panel shows. Everything that asked which tab is open now
asks `clip_panel_shown` or `device_panel_shown`, which are both true while stacked. `stack_h` is the height of the clip
editor over the header row, 0 for the tabs, so the devices' part starts at `bottom_y + stack_h` in both cases. The one
`layout_at` gives that geometry to the drops, the guide and the assistant's highlights.

The clip editors lay themselves out from the height they are given. Without a header row over them they start one row higher.

## Changes by layer

- **App (`crates/dstudio-app`):** `splitters.rs` (state, heights, layout), `highlight.rs` (`Layout`), `prefs.rs`
  (`panels_stacked`), `ui/app.slint` (`BottomPanel`), `ui/pianoroll.slint` (the clip column and the empty note).

## Checks against the principles

- [Evidence](../principles.md): a unit test for the heights; a self-test section draws a note and turns a switch in the
  stacked panel, drags the splitter and goes back; the render benchmark compares the stacked panel with a tab.
