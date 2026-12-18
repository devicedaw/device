# Flatpak package for Linux

Status: Building · Spec: 032 · Issue: [#196](https://github.com/devicedaw/device/issues/196)

## Problem

Linux users get Device as a `.tar.gz` with an install script. That works on any distribution but
does not appear in the software centre, does not update itself, and leaves people to find the
packages it needs. A user asked for a Flatpak "so anyone can install it on Linux" (#196). A Flatpak
runs in a sandbox, so the things a DAW reaches outside itself have to be thought through: the
audio server (PipeWire) and sound cards (ALSA), MIDI devices, plugins installed on the computer,
plugin editor windows (X11), and the user's projects and samples.

## Behaviour

- A release carries `Device-<version>-linux-x86_64.flatpak` next to the `.tar.gz`. Opening it in a
  software centre, or `flatpak install --user Device-<version>-linux-x86_64.flatpak`, installs
  **Device** (app id `io.github.devicedaw.Device`), with its icon and menu entry. The bundle
  points at Flathub for the runtime, so the runtime is installed with it.
- Device behaves as in the `.tar.gz`: it plays through PipeWire when its server runs and through
  ALSA otherwise, sees MIDI keyboards, opens and saves projects anywhere in the home folder and on
  other drives (`/media`, `/run/media`, `/mnt`), and the file dialogs are the desktop's own.
- Plugins are found in `~/.vst3` and `~/.clap`, in the computer's system folders
  (`/usr/lib/vst3`, `/usr/local/lib/vst3`, and the same for CLAP, which the sandbox sees under
  `/run/host/usr`), and in plugins packaged for Flathub (`org.freedesktop.LinuxAudio.Plugins.*`,
  mounted at `/app/extensions/Plugins`). Settings › Plugins lists those folders. Plugin editors
  open as X11 windows, under XWayland on a Wayland desktop.
- Updates come from the software centre or `flatpak update`, so Device does not check GitHub for
  a newer release: Options › Check for Updates… says it was installed as a Flatpak and is updated
  there, and the title bar shows no "Update available" pill.
- Settings › General › Let AI apps control Device gives a setup snippet that starts the relay with
  `flatpak run --command=device-studio io.github.devicedaw.Device mcp`, since the app's own path
  exists only inside the sandbox.

## Requirements

- R1. The repository builds a Flatpak of Device from source, offline (crates and the engine's
  third-party code as declared sources), as Flathub requires.
- R2. The engine's third-party code in the Flatpak is at the commits `engine/CMakeLists.txt` pins;
  the build fails when they differ.
- R3. The Flatpak gets audio through PipeWire and ALSA, MIDI input, a GPU, Wayland and X11
  (plugin editors), the home folder and removable drives, read-only access to the computer's
  system plugin folders, and the network (assistant, bug reports, AI apps link).
- R4. Inside the Flatpak the plugin scanner and Settings › Plugins search `~/.vst3`, `~/.clap`,
  `/app/extensions/Plugins/{vst3,clap}` and `/run/host/usr{,/local}/lib/{vst3,clap}`. Outside a
  Flatpak the folders are unchanged.
- R5. Inside the Flatpak there is no update check; the menu explains why. A `DSTUDIO_UPDATE_URL`
  still overrides it.
- R6. Inside the Flatpak the AI apps setup snippet runs the relay through `flatpak run`.
- R7. The window's desktop id matches its desktop entry on Linux (`io.github.devicedaw.Device` in
  the Flatpak, `device-studio` from the `.tar.gz`), so the desktop shows Device's icon.
- R8. The AppStream metadata validates, and its release list follows `CHANGELOG.md` without a
  second place to edit.
- R9. A tagged release attaches the x86_64 `.flatpak` (and its stable-name copy); a pull request
  that changes the Flatpak files builds it and checks that it starts.

## Acceptance checks

- A1 (R1, R2, R8): `tools/flatpak/build.sh` builds the bundle in CI with no network during the
  build; it refuses a manifest whose engine commits differ from `engine/CMakeLists.txt`; the
  exported metainfo passes `appstreamcli validate`.
- A2 (R3, R7, R9): CI installs the bundle and runs
  `flatpak run io.github.devicedaw.Device --state reference-default --screenshot` under Xvfb; the
  screenshot is written and shows the app.
- A3 (R4): a unit test pins the Linux plugin folders inside and outside a Flatpak
  (`devices::tests::a_flatpak_searches_the_plugin_extensions_and_the_computers_folders`).
- A4 (R5): a unit test pins the update URL inside and outside a Flatpak
  (`updates::tests::a_flatpak_leaves_updates_to_the_software_centre`).
- A5 (R6): `mcp::tests::the_setup_snippet_starts_the_relay` checks both snippets.

## Out of scope

- Publishing on Flathub. Submitting `io.github.devicedaw.Device` to Flathub is a pull request to
  `flathub/flathub` by the maintainer, with a copy of the manifest that builds a release tag
  instead of the checkout; this spec makes the manifest ready for it.
- An aarch64 bundle (the manifest builds on aarch64; CI builds x86_64 only for now).
- LV2, LADSPA and VST2 plugins, which Device does not host anywhere.
- Real-time scheduling beyond what the sandbox allows (the PipeWire backend gets it from
  PipeWire; ALSA falls back to normal priority when SCHED_FIFO is refused, as today).

## Open questions

None.
