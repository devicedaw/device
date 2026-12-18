# Multi-output instrument plugins

Status: Building · Spec: 032 · Issue: [#190](https://github.com/devicedaw/device/issues/190)

## Problem

Drum instruments and samplers (multi-out drum kits, multi-timbral samplers) can send each sound to
its own output bus, so the kick, snare and hats can be mixed on separate channels with their own
effects. Device hosts AU, VST3 and CLAP instruments but only plays their main output; every other
output bus is ignored, so the only way to treat drums separately is to load one plugin per drum.
`docs/adr/0003-plugins.md` lists multi-out instruments as "not in v1". A user asked for it on the
launch thread.

## Behaviour

1. Load an instrument plugin with more than one output on an instrument track. Its main output
   plays on the instrument track as today.
2. Select an audio track. The inspector's **In** popup lists, after the audio device's inputs, one
   entry per extra output of every instrument plugin in the project, named
   "<track name> › <output name>" (for example "Drums › Kick", "Drums › Out 3"). Picking one
   makes the audio track play that output live: it runs through the audio track's devices,
   channel strip, fader, sends and output like any other audio. The **In** field shows the same
   name. "None" stops it. One undo step, "Input Change".
3. Click the instrument card's name to open the instrument menu and choose **Create Tracks for
   Outputs**: one audio track per extra output is added right after the instrument track (after
   the tracks already taking its outputs), named after the output, coloured like the instrument
   track, already playing that output. One undo step, "Create Tracks for Outputs". Outputs that
   already feed a track are skipped; the row shows how many are left and is disabled at 0. An
   instrument without extra outputs does not show it.
4. The instrument track keeps playing its main output. The extra outputs are heard only through
   the audio tracks that take them, so muting or soloing those tracks works per drum.
5. The routing is saved with the project. Opening the project with the plugin missing (or a
   plugin with fewer outputs) plays silence on those tracks, and the **In** field still names
   the output it is waiting for.
6. Deleting the instrument track resets the **In** of the tracks that took its outputs to "None"
   (undoing the delete puts the routing back).

## Requirements

- R1. The engine must give AU, VST3 and CLAP instrument plugins buffers for every output bus
  after the main one (at most 31 extra), mono or stereo (a mono bus plays on both sides; channels
  beyond two are dropped), and keep each bus's latest block available to tracks that read it.
- R2. The engine must report the extra outputs of a live instrument plugin (count and names) on
  the main thread.
- R3. A session must be able to route an extra output of a track's instrument plugin into an
  audio track, which then plays it as a source summed with its clips and monitored input, before
  its insert chain. A missing source track, plugin or output reads silence. The source is
  rendered before the reader in every block.
- R4. Delay compensation must treat the reader as if the instrument plugin were on its own
  track: its source latency includes the instrument plugin's latency, and its clips are delayed
  to match.
- R5. The audio thread must not allocate, lock or block for any of this; a session without
  plugin outputs must render exactly as before (bit for bit) and at the same speed.
- R6. The project model must store the routing on the audio track (`plugin_input`), validated:
  only audio tracks, the source must be an instrument track other than itself, outputs counted
  from 1 (the first extra output), and a track takes either a device input or a plugin output.
  Old projects load unchanged; projects without plugin outputs save byte for byte as before.
- R7. Removing the source track must clear the routing on its readers in the same undo step.
- R8. The app must offer the plugin outputs in the **In** popup and **Create Tracks for
  Outputs** in the instrument menu, each one undo step.

## Acceptance checks

- A1 (R1, R2): engine test with a new multi-out test CLAP (stereo main, a stereo and a mono
  extra output): the engine reports two outputs with their names, and each output carries the
  notes the plugin sends there.
- A2 (R3): engine test: an audio track reading output 1 renders the kick notes, output 2 the
  snare notes on both sides, the instrument track only its main notes; a reader of a missing
  output or track renders silence; reader listed before its source in the track list still
  hears the same block.
- A3 (R4): engine test: with a latency plugin on the source, the reader's clips stay aligned
  with the plugin output (PDC plan includes the source latency).
- A4 (R5): RT-safety test covers a session with plugin outputs (no allocation on the audio
  thread); `dstudio_engine_bench` gets a plugin-outputs case and the existing cases show no
  regression.
- A5 (R6, R7): core tests: validation errors, undo/redo of `SetTrackPluginInput`, removing the
  source track and undoing it, save/load round trip, old projects load.
- A6 (R8): self-test steps for the **In** popup entry and **Create Tracks for Outputs**, and a
  review-state screenshot of the popup.

## Out of scope

- Recording a plugin output to a clip (the reader plays it live; Resample/Bounce cover printing).
- Extra MIDI outputs, and audio inputs (sidechains) of plugins.
- Built-in instruments with separate outputs (the Drum Rack can grow its own later).
- Ableton Live set import and export of the routing (exports play the main output only).
- Choosing which buses the plugin activates: every extra bus is active while the plugin is loaded.

## Open questions

None.
