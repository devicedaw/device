# Plan: Pattern controls

Spec: [spec.md](spec.md)

## Approach

`steer.rs` changes the notes a style has written, so the styles know nothing of the Controls and new ones get them for free.
Which notes a control takes comes from the pattern's seed: a set stores its Controls and the style its description named, and
`library::patterns_of` writes it again from them. Both are left out of the file when they are neutral.

The description becomes Controls too (`steer::read_wish`), so there is one way to bend a pattern, not two.

## Changes by layer

- **Core (`crates/dstudio-core`):** `steer.rs`, `library.rs` (`MadeSet` and `Composer` carry the Controls), `command.rs`
  (`ComposerEdit::Controls`).
- **App (`crates/dstudio-app`):** `composer.rs` (the foot, asking the Assistant), `ui/pianoroll.slint` (`PatternField`,
  `PatternComposer`).

## Checks against the principles

- [Evidence](../principles.md): unit tests check that each control moves its own quality on every part, that all of them give
  valid patterns and that the words are read; self-test steps drag a slider, describe a part and undo; `cargo bench -p
  dstudio-core --bench library` measures a steered set.
