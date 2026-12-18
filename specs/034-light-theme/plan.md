# Plan: Light theme

Spec: [spec.md](spec.md)

## Approach

Every colour in the app was written for the dark theme, and there are over a thousand of them
across the Slint files and the wgpu draw lists. Rather than a second hand-made palette that would
drift from the first, the light theme is one colour mapping applied where colours are drawn:

- A colour that is neutral (OKLCH chroma under 0.015) or a dark tint (lightness under 0.4) has its
  OKLCH lightness turned over: `L' = clamp(0.97 - (L - 0.17))`, so the window background (L 0.17)
  becomes 0.97 and primary text (L 0.92) 0.22. Hue, chroma and alpha stay.
- Bright colourful colours (track colours, the accent, meters, pale clip bodies) stay as they are.
- Translucent near-black colours (shadows, scrims: alpha under 0.9 and L under 0.12) stay, so
  shadows still darken. A translucent dark grey is a dimming veil and becomes a light veil.
- Bright colourful *text* (value read-outs in a card's accent tint, the automation parameter name)
  would be too pale on light surfaces, so those few sites use `Tokens.text-ink()`, which takes
  colourful text above L 0.6 down to 0.5.

The dark theme returns colours untouched, so it is exactly as before.

*Alternative rejected:* a second set of design tokens. Most colours are literals in the Slint files
and Rust, not tokens, so a token switch would have covered a fraction of the UI and needed every
future colour to be added twice.

## Changes by layer

- **Core, engine, C ABI:** none.
- **App (`crates/dstudio-app`):**
  - `ui/tokens.slint`: `Tokens.light` and the pure functions `ink()` and `text-ink()`; the
    tokens themselves go through `ink()`, except `on-accent` and `raised-rim-accent`, which sit on
    the accent.
  - Every colour literal in `ui/*.slint` is wrapped in `Tokens.ink()` (mechanically, outside strings
    and comments), and so is every colour Rust hands to Slint for drawing (device panel paths,
    texts and dots, minimap bars, device tiles, section labels, Synth arcs and dots). Exceptions:
    `Studio.clip-ink` (text on clip colours) and the piano keys' labels.
  - `ui/app.slint`: the in-window menu bar (a standard widget in the `cupertino-dark` style) follows
    through `Palette.color-scheme`.
  - `ui/settings.slint`: Appearance section and Theme switch on the General page; the rows below
    move down 60 pt. `src/settings_search.rs` indexes it.
  - `src/gpu/shaders.wgsl`, `src/gpu/mod.rs`: `Globals.light`; the rect and wave vertex shaders map
    instance colours through `ink` (per vertex, so per instance, not per pixel);
    `Renderer::set_light`; the clear colour goes through `theme::ink_rgb`; `RectInst::fixed()`
    (params.w = 1) keeps a colour in both themes, used for the piano keys.
  - `src/theme.rs`: the reference mapping, the Controller's `light_theme`, `set_light_theme` and
    `push_theme`, and tests.
  - `src/prefs.rs`: `GeneralPrefs.light_theme` (skipped when false, so old files are unchanged).
  - `src/cli.rs`, `src/main.rs`: `--theme`, and the theme handed to both renderers each frame.

## Principles check

- Audio thread: untouched.
- Commands and undo: the theme is an app preference, not project state, so no `Command`.
- Old projects and preference files load unchanged (`light_theme` defaults to false).
- Original work only: the mapping and the light colours come from the app's own palette.

## Risks

- A colour whose meaning depends on its background (white text on the accent) maps wrongly. The
  accent's own text uses `Tokens.on-accent`, which is not mapped; others are fixed as found in
  screenshots.
- Slint evaluates `ink()` once per binding; switching theme re-evaluates every colour binding once.
