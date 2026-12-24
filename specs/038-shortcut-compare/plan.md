# Plan: compare shortcuts, nudge clips, mute and paint notes

Spec: [spec.md](spec.md)

## Approach

A note gets a `muted` flag that is only written when set. `MidiClip::playing_notes` leaves muted notes
out, and everything that plays or reads a clip already goes through it or through the snapshot.

The compare list is one more Settings dropdown (`Field::CompareKeys`) that opens at its row's button
and shows a second, right-aligned text. The action it is for is kept beside the recording state.

Painting is a third kind of piano roll drag beside moving and drawing. It counts grid steps from the
first note, so the pitch of a step can still follow the pointer and going back never doubles a note.

## Changes by layer

- **Core (`crates/dstudio-core`):** `Note::muted`; snapshots; `clip.mute` in the default keymap.
- **App (`crates/dstudio-app`):** `keys.rs`, `shortcuts.rs`, `shortcut_presets.rs`, `selection.rs`
  (clip nudges), `clip_editor/pianoroll.rs` (muting, painting, how notes look), `live/` (deactivated
  notes), `ui/settings.slint`.
- **Engine, C ABI:** none.
