# Recording on a Drum Rack

Status: Done · Spec: 065

## Problem

A beat played into a Drum Rack landed as loose notes a little before and after the beat, in a clip without the step sequencer. To
change one hit you had to convert the clip and then fix the offset of every step.

## Behaviour

- A recording on a Drum Rack makes a step pattern as long as the clip, in 1/16 steps, with every hit on its nearest step and as loud
  as it was played. The clip opens in the step sequencer.
- Recording over a pattern puts the hits on the steps of that pattern, at its rate and with its swing. In Replace mode the hits that
  were recorded over go.
- Other instruments keep the timing as it was played, and so does recording over a plain MIDI clip on a Drum Rack.

## Requirements

- R1. A hit closer to the end of the pattern than half a step is an early first hit, and goes on the first step.
- R2. A second hit on a step that has one sets how loud it is.
- R3. Notes that no pad answers stay as they were played.

## Acceptance checks

- A1 (R1, R2, R3): unit test `a_drum_rack_records_hits_on_steps`.

## Out of scope

- How long a pad was held: a hit fills its step.
- Another step rate for new recordings.

## Open questions

None.
