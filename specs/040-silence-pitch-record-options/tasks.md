# Tasks: remove silence, pitch in cents, record options

Plan: [plan.md](plan.md)

- [x] T1. Audible parts and the edit — verify: `cargo test -p dstudio-core silence`.
- [x] T2. Cents through playback and the editor — verify: `cargo test -p dstudio-core --test warp`.
- [x] T3. Overdub and Replace — verify: `cargo test -p dstudio-core midi_record`.
- [x] T4. Clip menu, footer and record options — verify: self-test, screenshots.
- [x] T5. README, changelog and the full local gate — verify: all pass.
