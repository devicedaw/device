# Light theme

Status: Done · Spec: 034 · Issue: [#204](https://github.com/devicedaw/device/issues/204)

## Problem

Device only has a dark interface. Someone who works in a bright room, or simply prefers dark text
on light surfaces, has no choice, and on some Linux desktops the dark menu bar and top bar
controls are hard to see. A user asked for a light mode through the in-app feedback form.

## Behaviour

Settings › General has a new **Appearance** section with a **Theme** row: a two-way switch,
**Dark** and **Light**, styled like Playhead on stop. Picking Light redraws the whole window at
once in light colours: panels, browser, timeline, track headers, mixer, clip editor, piano roll,
device cards and windows, settings, dialogs, menus and the in-window menu bar on Windows and Linux.
Track colours, the accent blue, meters and waveforms keep their colours. The piano roll's keys stay
black and white. The choice is an app preference, saved at once and used at the next launch; it is
not part of any project and is not undoable. Searching settings for "theme", "light" or "dark"
finds the row.

## Requirements

- R1. Settings › General › Appearance › Theme must offer Dark and Light; Dark is the default.
- R2. The choice must be saved in the preferences file at once and applied at launch.
- R3. Switching must recolour everything drawn by Slint and by the wgpu timeline and piano roll
  without a restart.
- R4. In the light theme, neutral surfaces must be light and text dark, with text keeping clear
  contrast; track colours, the accent, meters and waveforms must keep their dark-theme colours.
- R5. The dark theme must look exactly as before.
- R6. There must be one colour mapping, applied the same way in Slint and wgpu, so a colour added
  later for the dark theme gets a light form without extra work.
- R7. Drawing cost must not grow measurably in the dark theme, and only by a constant per colour in
  the light theme.
- R8. `--theme dark|light` must pick the theme for a run (screenshots, tests) without saving it.

## Acceptance checks

- A1 (R1, R2): review state `reference-settings-general` shows the row; `prefs.rs` round-trips
  `light_theme`.
- A2 (R3, R4): light screenshots of the main review states (default, mixer, piano roll, device
  chain, analyzers, automation, settings, feedback dialog) read clearly.
- A3 (R4, R6): unit tests in `src/theme.rs`: surfaces turn light and text dark with a lightness gap
  over 0.6; bright colours and shadows stay; the WGSL maths match Slint's OKLCH conversion.
- A4 (R5): dark screenshots match `main` pixel for pixel.
- A5 (R7): `--render-bench` on `main` and the branch, dark and light.
- A6 (R8): `--theme light --screenshot` writes a light picture; the preferences file is untouched.

## Out of scope

- Following the system's light or dark setting automatically (a third "System" choice can come
  later; Wayland desktops such as Hyprland often do not report it).
- Hand-designed light palettes for individual panels beyond what the mapping gives.
- Third-party plugin windows, which draw themselves.

## Open questions

None.
