# Plan: effects on the master, trim and pan

Spec: [spec.md](spec.md)

## Approach

The master becomes a `Track` of its own beside the track list (`Project::master`, `TrackKind::Master`, id
`TrackId::MASTER`), so commands, the device chain, automation and the panel's knobs work on it as they are. It stays out of
`Project::tracks`: almost everything that walks that list (rows, clips, exports, reordering) must not see it.
`Project::track` and `with_master` are the ways to it. In the file it keeps its `master_*` keys.

In the engine the master's part before the fader is one more bus: every track that played into the master plays into it,
and it plays its inserts, trim and pan into the master. It exists only when there is something on it, so other sessions
render as before. Trim and pan need the bus too, because they come before the fader.

The id for the engine is `MASTER_BUS`, apart from the master's meter id, because a track id of 0 means the master in the
app and no track in the engine.

## Changes by layer

- **Core (`crates/dstudio-core`):** `model.rs`, `command.rs`, `snapshot.rs`, `persist.rs` (project version 3, written only
  for projects that need it), `automation.rs` (`fits_master`).
- **Engine (`engine/`), C ABI:** route kind `SE_ROUTE_MASTER`; `render_graph.cpp`, `processor.cpp`.
- **Wrapper (`crates/dstudio-engine`):** `session.rs`, `offline.rs`.
- **App (`crates/dstudio-app`):** selection, `automation.rs` (`lane_key`), `devices.rs` drops, `ui/app.slint`
  (`Inspector`), `ui/mixer.slint`, `ui/track_header.slint`.

## Checks against the principles

- [Audio thread](../principles.md): the bus and its lines are allocated when the session is published.
- Undo: the commands are the tracks' own.
