# dstudio-stems

Takes a mix apart into drums, bass, vocals and the rest, on the processor. Behind **Split into stems** in Device; it knows
nothing of projects or tracks.

```rust
let stems = Splitter::open(model)?.split(&mix, |done| { show(done); true })?;
```

| Module | What |
|---|---|
| `lib.rs` | `Splitter`: a mix of any length, stretch by stretch, with progress and cancelling |
| `net.rs` | The network: steps down, a transformer, steps up, for the wave and its spectrogram |
| `ops.rs` | Convolutions, attention and the smaller layers, on plain slices |
| `spectrum.rs` | The spectrogram and the way back |
| `gguf.rs` | Reads the weights |

The model is `htdemucs` by Meta (MIT), 84 MB; Device downloads it (`crates/dstudio-app/src/downloads.rs`). The test and the
benchmark need it too:

```sh
export DSTUDIO_STEM_MODEL=/path/to/htdemucs-f16.gguf
cargo test -p dstudio-stems --release
cargo bench -p dstudio-stems
```
