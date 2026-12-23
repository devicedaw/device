# Tasks: controller lanes, clip swing and a compact Shape rack

Plan: [plan.md](plan.md)

- [x] T1. Points in clips through every clip edit — verify: `cargo test -p dstudio-core --test controllers`.
- [x] T2. Playback in the engine — verify: `ctest --preset default -R controllers`.
- [x] T3. Lane header, drawing and tools — verify: `cargo test -p dstudio-app lanes`, `piano_roll_steps`.
- [x] T4. Swing — verify: `cargo test -p dstudio-core --test swing`.
- [x] T5. Two-column Shape rack — verify: the Shape steps of the patterns self-test, screenshots.
- [x] T6. README, changelog and the full local gate — verify: all pass.
