# Tasks: Flatpak package for Linux

Plan: [plan.md](plan.md)

- [x] T1. `build.rs` forwards every `FETCHCONTENT_SOURCE_DIR_DSTUDIO_*` — verify: the Flatpak build configures the engine offline
- [x] T2. `flatpak` module; plugin folders in the app and the scanner — verify: `cargo test -p dstudio-app a_flatpak_searches`
- [x] T3. No update check in a Flatpak — verify: `cargo test -p dstudio-app a_flatpak_leaves_updates`
- [x] T4. AI apps snippet through `flatpak run` — verify: `cargo test -p dstudio-app the_setup_snippet`
- [x] T5. XDG app id on Linux — verify: the desktop entry's icon shows for the running window
- [x] T6. Manifest, desktop entry, metainfo and `build.sh` — verify: `tools/flatpak/build.sh` builds, `appstreamcli validate` passes
- [x] T7. Flatpak workflow and release attachment — verify: the PR's Flatpak run builds, installs and screenshots the app
- [x] T8. Docs: README, docs/building.md, CHANGELOG, PROGRESS.md — verify: read them against the change
- [x] T9. Evidence: the CI screenshot for the pull request — verify: `spec-verify`
