# Transcribe audio to MIDI

Status: Done · Spec: 054

## Problem

A riff that was sung or played into an audio track could not be given to another instrument, or have a wrong note fixed,
without working the notes out by ear. **Write chords** (spec 052) hears harmony, a beat at a time, not notes.

## Behaviour

An audio clip's menu has **Transcribe to new track**. It adds an instrument track under the clip's track, with a MIDI clip of
the same length that plays the notes heard in the clip: their pitch, when they start and end, and how loud they are.

The clip is listened to as it plays in the song: warped, pitched and cut as it is, without its track's devices. Device says
that it is listening, and you can keep working. Drums and noise have no notes: when nothing else is there, Device says so and
changes nothing.

The notes stay where they were played. Quantize them in the piano roll to put them on the grid.

## Requirements

- R1. One undo step takes the track away again.
- R2. Melodies, repeated notes, and chords with a bass under them are heard note by note.
- R3. Listening must not hold up the interface or the audio, and nothing leaves the computer.
- R4. A result that arrives after the project was closed or the clip deleted is dropped.

## Out of scope

- Drum patterns from audio, and telling instruments in a full mix apart.
- Bends and vibrato as pitch bend.
