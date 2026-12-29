# Both channels of a stereo clip on the timeline

Status: Done · Spec: 073 · Extends: [069](../069-mark-time-on-clips/spec.md)

## Problem

The timeline drew a stereo clip as one waveform, the mix of its channels, so a sound on one side looked the same as one in the middle.
Only the clip editor showed the two channels, and it worked them out on the UI thread when the clip was opened.

## Behaviour

- A stereo clip shows two waveforms in the arrangement, the left channel above the right. Its take lanes do too.
- A mono clip keeps its single waveform.

## Requirements

- R1. An asset's peaks are worked out once, on the worker that loads it: a pyramid per channel for a stereo asset, one otherwise.
- R2. What works on one waveform (slicing, removing silence, a pad's picture) takes the larger of the two channels.
- R3. The longest audio the peak texture holds does not shrink.

## Acceptance checks

- A1 (R1, R2): unit test `a_stereo_asset_keeps_its_channels_apart`.
- A2: self-test "a stereo clip draws a waveform per channel in the editor and the timeline".
- A3 (R1): `dstudio_warp_bench` prints what the peaks of a minute of stereo cost, as a mix and per channel.

## Out of scope

- The waveform of a recording in progress, which is of the mix until the take is loaded.

## Open questions

None.
