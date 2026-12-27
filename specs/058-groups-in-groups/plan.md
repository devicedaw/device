# Plan: Groups in groups, and dragging tracks into a group

Spec: [spec.md](spec.md)

## Approach

A group is already a bus that its tracks name as their `output`. Letting a group name another one is all the model needs: no new
field, and older projects are unchanged. `Project::groups_around` walks from a track outwards, and every question about depth,
muting, folding and contents is asked through it.

The engine orders its buses by what feeds them. It followed sends between returns; now it follows outputs between buses the same
way, for the order, for the delay compensation and for who is heard when a bus is soloed.

Where a dragged header lands is one pure function, `drop_spot`, of the rows and the pointer, so the line on screen and the move
always agree.

## Changes by layer

- **Engine (`engine`):** `render_graph.cpp` (`apply_routing`).
- **Core (`crates/dstudio-core`):** `model.rs` (`groups_around`, `group_contents`, `group_end`, `heard`, `track_copies`, loading),
  `command.rs` (`validate_routing`, `RemoveTrack`).
- **App (`crates/dstudio-app`):** `groups.rs`, `track_menu.rs`, `routing.rs`, `controller.rs`, `ui/track_header.slint`,
  `ui/mixer.slint`.

## Checks against the principles

- [Evidence](../principles.md): engine tests render a group in a group with latent effects; the stems test compares what the core
  calls heard with what the engine plays, nested groups included.
