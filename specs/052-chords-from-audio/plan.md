# Plan: Chords from audio clips

Spec: [spec.md](spec.md)

## Approach

`listen::pitches` finds the notes in a stretch of audio. It takes the spectrum's peaks and picks the pitch whose overtones
explain the most of them, takes that pitch's share away and looks again. A pitch needs a tone of its own, so the common root
below a chord isn't taken for a note, and noise has no overtones in line.

`chord::chords_in_audio` runs it on every beat and hands the result to the reading that MIDI clips already use: a bar that
makes one chord gets it, others are looked at in halves down to a beat, and equal neighbours join.

`Controller::write_audio_chords` renders the clip with the offline renderer that Consolidate uses (`RenderMode::Material`) and
reads it, both on a worker thread. The result comes back as a job.

## Changes by layer

- **Core (`crates/dstudio-core`):** `listen.rs` (`pitches`), `chord.rs` (`chords_in_audio`).
- **App (`crates/dstudio-app`):** `song_rows.rs` (worker, chord track, new track), `clip_editor/clipedit.rs` (menu).

## Checks against the principles

- [Evidence](../principles.md): a unit test reads four chords with a bass and noise bursts over them; self-test steps write a
  clip's chords to both places from its menu; `cargo bench -p dstudio-core --bench listen` measures the reading.
