# Plan: Arming by selection, automation in the track's colour, returns beside the master

Spec: [spec.md](spec.md)

## Approach

`Controller::auto_armed` works out the track armed by selection; `is_armed` joins it with the project's own `arm`. The engine
hears of it in the published snapshot, which is sent again when the selection arms another track (`auto_arm_tick`), so the
project itself never changes.

A lane's colour comes from its track (`lane_color`), so the names of removed plugins no longer have to be kept for it. The
shade over whole lanes becomes one rectangle over each clip's body.

The mixer lays out return strips in the block that holds the master.

## Changes by layer

- **App (`crates/dstudio-app`):** `recording.rs`, `midi_in.rs` (arming), `automation.rs`, `timeline.rs` (lanes),
  `ui/mixer.slint`, `ui/track_header.slint`.

## Checks against the principles

- [Evidence](../principles.md): unit tests for the arming rule and for a lane's colour, dashes and first point; self-test steps
  play the keyboard on a selected track and record; the render benchmark covers the lanes.
