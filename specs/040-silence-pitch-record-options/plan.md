# Plan: remove silence, pitch in cents, record options

Spec: [spec.md](spec.md)

## Approach

The app already keeps every file's lowest and highest samples for each 32 frames, for drawing. `silence::audible` reads
the loud stretches from them, so nothing has to be decoded again. A warped or reversed clip can't be split, so
`silence::remove` replaces the clip with copies of it that show a shorter window of the same file: a warp map is tied to
the file, not to the clip's start.

Cents are a second field beside `transpose`, so projects from before read and save the same. The engine takes a pitch
with decimals already.

A recording pass is kept as what each track played (`midi_record::Recorded`) and only becomes commands when it joins the
project (`land`), because the audio takes of the pass load first and clips can change meanwhile.

## Changes by layer

- **Core (`crates/dstudio-core`):** `silence.rs`; `ClipWarp::cents`; `midi_record::land` and `RecordMode`.
- **App (`crates/dstudio-app`):** clip menu, `clip_editor/warpedit.rs`, `count_in.rs`, `ui/transport.slint`.
- **Engine, C ABI:** none.
