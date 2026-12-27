# Plan: Select and edit several tracks at once

Spec: [spec.md](spec.md)

## Approach

`Controller::selected_track` stays what it is, since nearly all of its uses ask for the one track to show. The others are kept
beside it together with the track they were selected with, so any code that selects another track drops them without knowing of
them. `tracks_with(id)` answers the one question an edit has: which tracks does this change?

## Changes by layer

- **Core (`crates/dstudio-core`):** `model.rs` (`track_copies` of several tracks).
- **App (`crates/dstudio-app`):** `track_select.rs` (new), `track_menu.rs`, `groups.rs`, `keys.rs`, `shortcuts.rs`,
  `ui/track_header.slint`, `ui/mixer.slint`.

## Checks against the principles

- [Evidence](../principles.md): unit tests for the clicks and for each edit as one step; the self-test groups two tracks with the
  mouse and the keyboard.
