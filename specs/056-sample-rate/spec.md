# The sample rate setting changes the rate Device works at

Status: Done · Spec: 056

## Problem

Device worked at 48 kHz whatever Settings › Audio › Sample rate said. An interface set to 44.1 kHz played back converted, and could
not be recorded from at all: the settings asked for a device at 48 kHz.

## Behaviour

Choosing another sample rate makes Device work at that rate. The open project stays open, with its undo history and the playhead
where it was. Playback pauses, its audio files are loaded again, and its plugins start again with their settings; plugin windows
close. The chosen rate is used from the start at the next launch.

If the device can't run at the rate, Device says why and goes on as before. While something is still loading or rendering, or
during a recording, it asks to try again later.

Until a rate is chosen, Device works at 48 kHz.

## Requirements

- R1. A project sounds the same at every rate: clips keep their place, length and pitch.
- R2. Nothing in the project changes, so there is nothing to undo or save.
- R3. Recording works at every rate the interface has.

## Out of scope

- A sample rate per project.
- Following the interface when its rate is changed in another app.
