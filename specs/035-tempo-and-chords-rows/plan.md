# Plan: Tempo and chords rows

Spec: [spec.md](spec.md)

## Approach

The rows belong to the timeline's own texture, like the ruler and the sections, so the line, points
and blocks scroll and zoom with the lanes in one draw. Slint draws only the texts, the tempo field
and the chord editor.

A chord is stored as its parts (root, quality, modifier, extension, bass, spelling), not as text,
so the editor's lists, the keyboard, key changes and later devices need no parsing. The whole chord
track is one list on the project and one command replaces it, as with the tempo map: edits are
small, and undo restores the exact list.

Chords are found by weighing the pitch classes that sound in a window (by duration, with the lowest
note as a hint for the root) against each chord shape. Windows start as whole bars and are looked at
in halves, down to a beat, where the halves name different chords or the whole names none.

*Alternative rejected:* chords as markers with text. Sections already move clips and colour the
ruler, and free text can't be transposed or played by a device.

## Changes by layer

- **Core (`crates/dstudio-core`):** new `chord.rs` (`Chord`, `ChordEvent`, `parse`, `symbol`,
  `detect`, `chords_in_clips`, `place`, `replace_range`); `Project::chords`; `Command::SetChords`;
  repair on load; key changes transpose the chords.
- **Engine, C ABI:** none. The tempo map already plays.
- **App (`crates/dstudio-app`):** `src/song_rows.rs` (state, pointer, menus, drawing),
  `src/chord_editor.rs`, `ui/chords.slint` (`SongUi` global). `timeline::View::tracks_top()`
  replaces `RULER_H` wherever code means "where the tracks start".

## Performance

With the rows hidden the timeline skips them, so a frame does the same work. Shown, they add a
fixed grid and one rectangle per visible chord; a ramp is drawn in steps of one pixel.
