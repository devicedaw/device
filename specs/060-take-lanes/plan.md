# Plan: Build one performance from several takes

Spec: [spec.md](spec.md)

## Approach

The passes of a looped recording sit one after another in one file, and a clip's `takes` say where each starts. A comp is a list of
ranges of that file with a shift: from frame `start` to `end`, play what is `shift` further on. The ranges count in the frames the
clip would play without them, so trimming, splitting, moving, warping and looping need nothing new.

To play it the engine makes a copy of the asset with the parts put in place and crossfaded, and the clip plays the copy. That is how
reversed clips already work, so the audio thread does nothing new and every render hears the same. `Clip::copy_key` names the copy a
clip needs: comped, reversed or both.

Considered instead: a clip per part, which turns one clip into many for every edit; and parts resolved while rendering, which would
put a second source position next to warping, loops and reversal in the audio thread.

The waveform is drawn from the recording's own peaks, read at each part's take, so no peaks are computed after an edit.

## Changes by layer

- **Core (`crates/dstudio-core`):** `comp.rs` (new), `Clip::comp`, `Command::SetClipTakes`; `snapshot.rs` takes the copies by key.
- **Engine (`engine/`):** `se_asset_comp`.
- **App (`crates/dstudio-app`):** `takes.rs` (lanes, gestures, menu), `timeline.rs` (their room and drawing), `peaks.rs`,
  `clip_editor/warpedit.rs` (making and releasing copies).

## Checks against the principles

- [Real-time safety](../principles.md): the copy is made off the audio thread; the old one is released when no graph holds it.
- Projects keep loading: `comp` is left out when empty, and a list that makes no sense is dropped on opening.
- [Evidence](../principles.md): core tests for ranges, deleting, splitting and undo; an engine test of the parts and crossfades; a
  render of a comp both ways round; the self-test builds one with the mouse. Benchmark: `bench_warp` times the copy.
