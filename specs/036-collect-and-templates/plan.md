# Plan: Collect All and Save, project templates

Spec: [spec.md](spec.md)

## Approach

Collecting is saving, then copying what is still elsewhere on a worker thread, then pointing the
assets at the copies and saving again. The first save already brings in unsaved takes and renders
(`unsaved_media::adopt`), so collecting only has to deal with files the user owns. The asset paths
change through `Document::relocate_asset_file`, which also rewrites the undo history.

A template is an ordinary project folder whose files were all collected, so the browser, the loader
and the asset code need nothing new. Opening a folder under the templates folder drops the link to
it, and Save treats that folder like the unsaved media folder: its files are copied into the project.

## Changes by layer

- **Core, engine, C ABI:** none.
- **App (`crates/dstudio-app`):** new `src/collect.rs`; `Controller::open` and `save_to` know the
  templates folder; `files.rs` gets the Templates sub-tab; the File menu gets the two commands.
