# Plan: Devices by category, liked devices and an Add device list

Spec: [spec.md](spec.md)

## Approach

`devices_ui/browser_tree.rs` builds the browser's rows, either as a tree or flat. Each row that can be added has one key
wherever it is listed (`b/<device>`, `b/<device>/<preset>`, `p/<format>/<plugin>`, `c/<folder>/<chain>`): open folders, the
selection and the likes are sets of those keys. `Item::Preset` is a built-in with a factory preset, and `Item::device` makes
the device of any item, which the add, insert, swap and chain paths share.

`devices_ui/add_panel.rs` holds the Add device panel: the open page and folder, the search and the rows it gives the UI. The
strip replaces the panel whenever its place after the last card reaches past the view.

The categories in `dstudio_core::builtin` become the eight folders, in the order of `EFFECT_CATEGORIES`.

## Changes by layer

- **Core (`crates/dstudio-core`):** `EFFECT_CATEGORIES`; the category of each effect.
- **App (`crates/dstudio-app`):** the two modules above, `devices.rs`, `prefs.rs` (`liked_devices`), `ui/app.slint`,
  `ui/devices.slint`.

## Checks against the principles

- [Evidence](../principles.md): unit tests for the tree, the search, the likes and the panel's pages; the self-test adds
  devices through both; the render benchmark covers the panel.
- [Original work](../principles.md): own icons and texts.
