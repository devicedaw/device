# Tasks: Tempo and chords rows

Plan: [plan.md](plan.md)

- [x] T1. `chord.rs`, `Project::chords`, `Command::SetChords`, repair and key change — verify:
  `cargo test -p dstudio-core chord`, `--test core`, `--test undo_exactness`.
- [x] T2. `View::tracks_top()` in hit tests, scrolling, drops, automation and fit — verify:
  existing self-test sections.
- [x] T3. The rows: drawing, pointer, menus, shortcuts, the button — verify: `song_row_steps`.
- [x] T4. The chord editor — verify: `song_row_steps`, review states.
- [x] T5. Write chords from the row and from a MIDI clip — verify: `song_row_steps`.
- [x] T6. README, changelog, benchmarks and the full local gate — verify: all pass.
