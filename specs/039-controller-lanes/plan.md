# Plan: controller lanes, clip swing and a compact Shape rack

Spec: [spec.md](spec.md)

## Approach

A clip keeps its points per controller beside its notes, and `playing_points` unrolls them over the clip and
its loop as `tiled_notes` does for notes. The snapshot joins the clips of a track into one list and puts each
controller back to rest where a clip ends. The engine gets that list in frames (`se_session_publish_v14`), and a
feeder per track turns it into MIDI messages: what changed inside the block, or, after a jump, the values in
effect.

Swing is a setting of the clip. `swung_notes` applies it, and everything that plays, draws or exports notes
reads them through it. An edit that would change which steps are odd (a split or a trim off the swing's grid)
first writes the swing into the notes.

The lane is drawn into the same texture as the notes, so it scrolls and zooms with them.

## Changes by layer

- **Core (`crates/dstudio-core`):** `controllers.rs`, `midi::ClipSwing`, `Command::SetControllerPoints` and
  `SetClipSwing`, snapshot, MIDI file export.
- **Engine, C ABI:** `se_session_publish_v14`, `ControllerFeeder` in the render graph; the built-in synth and
  sampler and all plugin formats already understand the messages.
- **App (`crates/dstudio-app`):** `clip_editor/lanes.rs`, `pianoroll.rs`, `ui/pianoroll.slint` (lane header,
  footer, Shape rack).

## Performance

- `dstudio_engine_bench`, "Controllers in clips".
- `cargo bench -p dstudio-core --bench steps`, "swing, controllers".
