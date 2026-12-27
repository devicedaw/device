# Plan: The sample rate setting changes the rate Device works at

Spec: [spec.md](spec.md)

## Approach

An engine's rate is fixed for its life: decoded files, delay lines, plugins and warp renders are all made for it. Making each of
them change its rate would touch every device. Instead `sample_rate.rs` makes a new engine at the new rate and moves the open
project over to it, by the same path as opening a project: publish the document, load its files, start its plugins with the
state just read from the old ones. The document itself holds times in ticks and in frames of each file, so it needs no change.

The new engine's device is only opened after the old one's is closed, since some devices play for one engine only. If it doesn't
open, the old engine carries on.

A worker holds on to the engine it loads into, so the change waits until none is running.

## Changes by layer

- **App (`crates/dstudio-app`):** `sample_rate.rs` (new), `settings.rs`, `main.rs`.

## Checks against the principles

- [Evidence](../principles.md): a unit test moves a project with a clip from 48 to 44.1 kHz: same document, undo and playhead,
  and one second of audio still lasts one second.
