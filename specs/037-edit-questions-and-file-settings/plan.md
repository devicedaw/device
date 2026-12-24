# Plan: clip automation, import choices and the Settings window

Spec: [spec.md](spec.md)

## Approach

The automation under a clip is read before the edit (`clip_automation::carry`) and written where the
clip went after it (`clip_automation::bring`), so every way to copy, move or delete clips stays as it
is and calls one of three functions afterwards. `Document::amend` joins the answer's command into the
last undo step. A question remembers the revision its edit made; any other revision closes it.

Files for one track are loaded on one worker thread in their order and arrive as one job, so the
clips can be placed end to end in a single command. The import worker also finds the tempo, with the
code the clip editor's warp already uses.

## Changes by layer

- **Core (`crates/dstudio-core`):** new `src/clip_automation.rs`; `Document::amend`.
- **App (`crates/dstudio-app`):** new `src/ask.rs` (questions, folded groups) and its popup in
  `ui/dialogs.slint`; `controller.rs` imports a list of files; `settings.rs`, `settings_search.rs`
  and `ui/settings.slint` for the pages; preferences in `prefs.rs`.
- **Engine, C ABI:** none.
