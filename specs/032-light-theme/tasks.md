# Tasks: Light theme

Plan: [plan.md](plan.md)

- [x] T1. `ui/tokens.slint`: `light`, `ink()`, `text-ink()`; wrap the tokens — verify: app builds,
  dark screenshots unchanged.
- [x] T2. Wrap colour literals in all Slint files and the colours Rust hands to Slint — verify:
  light screenshots of the review states.
- [x] T3. `src/theme.rs` reference mapping and unit tests; WGSL `ink`, `Globals.light`,
  `Renderer::set_light`, `RectInst::fixed()` for the piano keys — verify:
  `cargo test -p dstudio-app theme`, piano roll screenshot.
- [x] T4. Preference, Settings › General › Appearance › Theme, settings search, `--theme`, menu bar
  colour scheme — verify: `reference-settings-general` screenshots, settings search test.
- [x] T5. Fix what the screenshots show (clip bodies, automation veil, warning text, value text,
  status toast) — verify: screenshots.
- [x] T6. Benchmarks (`--render-bench`, main vs branch, dark and light), README and docs, full local
  gate (fmt, clippy, tests, self-test) — verify: all pass.
