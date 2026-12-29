# Takes for MIDI recordings

Status: Done · Spec: 074 · Extends: [060](../060-take-lanes/spec.md), [071](../071-take-folders/spec.md)

## Problem

Recording an audio track round a loop gives a take for every round. Recording an instrument round a loop put the notes of all rounds on
top of each other in one clip, also with **Replace** chosen, where each round is meant to stand on its own.

## Behaviour

- With MIDI recording set to **Replace**, each round of the loop in which something was played is a take. The new clip covers the loop,
  plays the last whole round and opens its take lanes; the title says which take plays.
- Take lanes work as they do for audio: drag over a lane to play that take there, click it to play it between the nearest boundaries,
  click its name to play it all through, right-click it to use or delete it. The clip's menu has **Takes** too.
- A note that rings on into another take's part stops there, and is whole again when its take plays on.
- The clip's notes are edited as ever. An edit belongs to the take that plays there and is kept when another one is chosen.
- Recording again over the same bars adds takes to the clip. A clip without takes becomes the first of them.
- While recording, the last whole round stays under the one going on, as for audio.
- With **Overdub** the rounds go into one clip on top of each other, as before.

## Requirements

- R1. `MidiClip::notes` stay what plays, so playback, export and editing know nothing of takes. Projects saved before open unchanged, and
  this version's projects open in earlier ones without their takes.
- R2. An event belongs to the round it was played in, also when it is read after the playhead has come round.
- R3. Splitting a clip cuts its takes with it. Changing the project's key moves the notes of every take. Joining clips keeps what plays.
- R4. Notes played before the loop on the way to it are a clip of their own.

## Acceptance checks

- A1 (R1, R3): core tests in `midi_takes`.
- A2 (R4): core test `replacing_round_a_loop_keeps_every_round_as_a_take`.
- A3 (R2): app test `events_near_the_wrap_go_to_the_round_they_were_played_in`.
- A4: self-test "midi takes"; review states `review-midi-takes` and `review-midi-takes-live`, dark and light.

## Out of scope

- Drum Racks: their recordings are step patterns, and every round goes on the same steps.
- Takes over a clip that does not start and end with the loop: the notes go into the clips there, as before.

## Open questions

None.
