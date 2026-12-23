# Effects on the master, trim and pan

Status: Done · Spec: 041

## Problem

The master is only a fader, a mute and a volume lane. To put a limiter or a compressor on the whole song you have to
play every track into a group first, and nothing can be automated on the master but its volume.

## Behaviour

Click the **Master** row under the tracks, or the Master strip in the mixer, to select the master like a track. The
bottom panel then shows its strip (trim, pan, fader, mute) and its devices, and only the Devices tab, since the master
holds no clips.

**Effects.** Everything that can go on an audio track can go on the master: built-in effects, plugins and chains, from
the Add device card, a double-click in the browser, or a drop on the row or the chain. The effects come after all tracks,
returns and groups and before the master's pan, fader and mute, so fading out the song also fades what they add.

**Trim** (±24 dB) sets the level going into the effects. **Pan** works like a track's and leaves the middle as loud as
before.

**Automation.** The master row's lane picker lists pan, trim and every device's parameters after Song › Tempo and the
volume. A right-click on a control of the strip or a device shows its lane.

Up and down (and left and right in the mixer) reach the master after the last track. Delete does nothing to it.

## Requirements

- R1. A project that uses none of this must save and play exactly as before. An older version of Device must refuse a
  project that does, rather than drop the effects.
- R2. The master must refuse what it doesn't have: a name or colour of its own, solo, width, mono, input, arm, sends,
  an output, clips, instruments.
- R3. Delay from effects on the master must not shift tracks against each other, and exports of the mix must include the
  effects. Stems must not.
- R4. Each change must be one undo step, and knob drags one step per drag.
- R5. The audio thread must not allocate or lock for the master's effects.

## Acceptance checks

- A1 (R1, R2, R4): `cargo test -p dstudio-core --test master --test undo_exactness`.
- A2 (R3, R5): `routing_master_inserts_*` in `engine/tests/test_routing.cpp`; benchmark table "Returns", row "the master's
  inserts".
- A3: self-test section `master_steps`; review states `review-master` and `review-master-mixer`, dark and light.

## Out of scope

- Sends from the master and a second output pair.

## Open questions

None.
