# Plan: Flatpak package for Linux

Spec: [spec.md](spec.md)

## Approach

A Flatpak manifest in `tools/flatpak/` builds Device from the checkout with the Freedesktop
runtime and its stable Rust extension, the way Flathub builds apps: offline, with every download
declared as a source. Two kinds of downloads exist:

- **Crates.** `tools/flatpak/build.sh` runs flatpak-builder-tools' `flatpak-cargo-generator.py`
  (pinned by commit and hash) over `Cargo.lock` into `tools/flatpak/generated/cargo-sources.json`
  before each build. Generating it instead of committing it means it can never fall behind
  `Cargo.lock`. A Flathub submission commits its own copy next to its manifest, as Flathub expects.
- **The engine's third-party code**, which CMake normally fetches (`engine/CMakeLists.txt`). The
  manifest declares each as a git source at the pinned commit (the VST 3 SDK without submodules,
  plus the two submodules the engine uses), and `crates/dstudio-engine/build.rs` passes every
  `FETCHCONTENT_SOURCE_DIR_DSTUDIO_*` variable to CMake (it passed only two). `build.sh` fails when
  a commit in the manifest is not the one `engine/CMakeLists.txt` pins, so a pin update cannot
  leave the Flatpak behind silently.

Alternatives: repackaging the `.tar.gz` binaries into a Flatpak is quicker but cannot go to Flathub
and links against the build machine's libraries instead of the runtime's. Building with network
access inside flatpak-builder is also refused by Flathub.

The app learns it runs in a Flatpak from `FLATPAK_ID`, which Flatpak sets for every app process
(the scanner child included). A small `flatpak` module holds that check and what changes:

- plugin folders (`devices::linux_scan_dirs`, and the same list in
  `engine/scanner/scanner_main.cpp`);
- the update check (`updates::url_for`), off unless `DSTUDIO_UPDATE_URL` asks for one;
- the AI apps snippet (`mcp::snippet_for`).

Sandbox permissions (`finish-args`) follow what other DAWs on Flathub use: PipeWire's socket and
PulseAudio for audio, `--device=all` for ALSA and MIDI, X11 next to Wayland because plugin editors
are X11 windows, `--filesystem=home` and the removable-drive folders for projects and samples,
`host-os:ro` for the computer's plugin folders, and the network. The
`org.freedesktop.LinuxAudio.Plugins` extension point lets Flathub-packaged plugins load.

The metainfo's `<releases>` are filled from `CHANGELOG.md` by `tools/flatpak/metainfo.sh` during
the build, so a release needs no extra step.

CI: a `Flatpak` workflow builds the bundle on pull requests that touch the Flatpak files, the
engine pins, `build.rs` or `Cargo.lock`, and on manual runs; the Release workflow calls it and the
draft release picks the bundle up with the other packages.

## Changes by layer

- **Engine** (`engine/scanner/scanner_main.cpp`): the Linux folder list gains the Flatpak
  variant. Not on the audio thread.
- **Engine wrapper** (`crates/dstudio-engine/build.rs`): forwards all six FetchContent source
  overrides.
- **App** (`crates/dstudio-app`): `flatpak.rs` (new); `devices.rs` plugin folders; `updates.rs`
  URL and message; `mcp.rs` snippet; `main.rs` sets the XDG app id on Linux.
- **Packaging**: `tools/flatpak/` (manifest, desktop entry, metainfo template, `metainfo.sh`,
  `build.sh`); `.github/workflows/flatpak.yml`; `release.yml` calls it.
- **Docs**: README (Get Device), `docs/building.md` (Flatpak, pins), CHANGELOG, PROGRESS.md.

## Principles check

- Real-time safety: nothing on the audio thread changes.
- Cross-platform: Linux-only behaviour sits behind `FLATPAK_ID` and `cfg(target_os = "linux")`;
  macOS and Windows are unchanged.
- Projects keep loading: no file-format change.
- Original work: the manifest and metadata are written for Device; the generator is
  downloaded, not copied in.
- Evidence: CI screenshot from the installed Flatpak; unit tests for the three behaviours.

## Tests and evidence

- Tests: the three unit tests named in the spec's acceptance checks.
- Benchmarks: no performance impact (packaging and start-up paths only).
- Screenshots: `reference-default` rendered by the installed Flatpak in CI.

## Risks

- flatpak-builder needing user namespaces on the CI runner: the workflow uses Ubuntu 24.04's
  packaged flatpak-builder, the same as the local build used to write this plan.
- System plugins built against a newer glibc than the runtime's may fail to load; the scanner runs
  them out of process and blocklists failures, as for any broken plugin.
