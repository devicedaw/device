# Plan: Split a clip into stems

Spec: [spec.md](spec.md)

## Approach

The network is [Hybrid Transformer Demucs](https://github.com/facebookresearch/demucs) (Rouard, Massa and Défossez, 2022; code and
weights MIT), the four-stem version, with its weights in 16-bit floats in one GGUF file.

**Running it.** A general runtime such as ONNX Runtime or PyTorch would add a prebuilt library of tens of megabytes per system to
every package, for one network. It has few kinds of layers, so `crates/dstudio-stems` runs it by itself in about a thousand
lines: matrix products come from the `matrixmultiply` crate and `rayon` spreads the work over all cores but one, which stays free
for playback. The network hears 7.8 s at once; stretches overlap by a quarter and are faded into each other.

**In the app.** It is one more clip render (`clip_render.rs`), as Consolidate and Bounce are: a worker renders the clip at the
network's 44.1 kHz, splits it, then writes and loads four files, and one batch of commands adds the tracks.

**The download.** Speech recognition had the only one. `downloads.rs` now holds what both need: address, hash, progress, cancel,
remove, and a row on the page.

## Changes by layer

- **Stems (`crates/dstudio-stems`, new):** `gguf.rs` reads the weights, `spectrum.rs` makes the spectrogram and the way back,
  `ops.rs` has the layers and `net.rs` the network.
- **App (`crates/dstudio-app`):** `clip_render.rs`, `downloads.rs` (out of `voice.rs`), `clip_editor/clipedit.rs` (menu),
  `settings.slint`.

## Checks against the principles

- [Evidence](../principles.md): against the original in PyTorch on the same mix, the difference is between 81 and 120 dB below
  each stem. A test takes a bass line and clicks apart with the downloaded model, on all three systems in CI; a test in the app splits
  a clip and undoes it. `cargo bench -p dstudio-stems` measures it.
- Original work: the network's design is published and its weights are MIT licensed; the code is written for Device.
