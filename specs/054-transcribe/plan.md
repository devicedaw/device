# Plan: Transcribe audio to MIDI

Spec: [spec.md](spec.md)

## Approach

`dstudio_core::transcribe::notes` listens in three steps:

1. **Pitches.** Every 20 ms, the tones of a 170 ms look are sorted into notes the way `listen::pitches` does it: the pitch
   whose overtones explain the most, then the next one from what is left. How loud overtones are depends on the instrument,
   so a first hearing measures them and a second one uses what it found. Looks without clear tones are drums or noise.
2. **Notes.** Each pitch is followed from where it sets in to where it dies away.
3. **Attacks.** A much shorter look every 5 ms finds where something is struck. It places the starts, and cuts a held pitch
   where it is struck again.

At the end, slides between semitones join the note they belong to, and faint notes on another note's overtones go.

A trained model would hear more in a full mix, but would add a runtime and a download, as speech input has.

The app renders the clip and listens on a worker, for chords and notes alike (`hear.rs`).

## Changes by layer

- **Core (`crates/dstudio-core`):** `transcribe.rs`; `listen.rs` splits the spectrum's tones (`Tones`) from the search.
- **App (`crates/dstudio-app`):** `hear.rs` (worker, new track), `clip_editor/clipedit.rs` (menu).

## Checks against the principles

- [Evidence](../principles.md): unit tests hear a melody with a repeated note, chords over a bass, and nothing in noise; a
  self-test step transcribes a clip from its menu; `cargo bench -p dstudio-core --bench listen` measures it.
