# Chords from audio clips

Status: Done · Spec: 052

## Problem

**Write chords** (spec 035) reads chords from MIDI clips only. A song that starts from a recorded guitar or a sampled loop had
to have its chords worked out by ear.

## Behaviour

An audio clip's menu has **Write chords** with two choices:

- **To Chord Track** writes the chords the clip plays to the Chords row, over the clip's length, and shows the row.
- **To new MIDI track** adds an instrument track under the clip's track, with a clip that plays the chords as notes.

The clip is listened to as it plays in the song: warped, pitched and cut as it is, without its track's devices. Device says
that it is listening, and you can keep working. When it hears no chords, it says so and changes nothing.

## Requirements

- R1. Each choice is one undo step.
- R2. Listening must not hold up the interface or the audio.
- R3. A bass under the chords and drums over them must not change what is read.
- R4. A result that arrives after the project was closed or the clip deleted is dropped.

## Out of scope

- Chords finer than a beat, and melodies: this is not a transcription.
- Following an audio track live (spec 043).
