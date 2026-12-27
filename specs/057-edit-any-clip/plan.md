# Plan: Split any clip, and edit every selected clip

Spec: [spec.md](spec.md)

## Approach

`Project::played_source_at` answers which source frame a clip plays at a point of its content, whichever way it runs. Splitting an
audio clip only needs that: each part is a window of the source, with the clip's warp map and direction unchanged.

A pattern's right part is the same pattern started at the cut (`StepPattern::started_at`). It is kept only when it plays the very
notes the clip played there; otherwise the part keeps those notes instead. Comparing the result covers swing, ties and early hits
without a rule for each.

## Changes by layer

- **Core (`crates/dstudio-core`):** `command.rs` (`SplitClip`), `range.rs` (`split_clips`), `render_plan.rs`
  (`consolidate_group`), `steps.rs`, `warp.rs`, `silence.rs`.
- **App (`crates/dstudio-app`):** `clip_editor/clipedit.rs`, `clip_render.rs`, `controller.rs`, `keys.rs`, `tools.rs`.

## Checks against the principles

- [Evidence](../principles.md): core tests compare what plays before and after a split, frame by frame and note by note.
