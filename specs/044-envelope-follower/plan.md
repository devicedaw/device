# Plan: Envelope Follower and modulation on the dials

Spec: [spec.md](spec.md)

## Approach

The follower is a device of its own that uses what the LFO has: `Device::links` for its targets and one modulation output in
the engine. The only new rule is the direction: an LFO's link swings to both sides of the set value, a follower's only away
from it (`modulation::modulator_span`), so silence is always the value you set.

The other track arrives through `Device::sidechain`, the way a compressor gets its key.

The scrolling level is drawn from columns the engine writes, the ones the Transient Shaper already had. They move to
`scope_columns.hpp` so both use the same.

## Changes by layer

- **Engine (`engine/`):** `devices/envelope_follower.cpp`, `devices/scope_columns.hpp`, tests, a benchmark row.
- **Core (`crates/dstudio-core`):** `builtin/envelope_follower.rs`, `modulation.rs` (what counts as a modulator, spans), the
  category `MODULATOR_CATEGORY`.
- **App (`crates/dstudio-app`):** `devices_ui/modulation.rs` (cards, menu, arcs), `devices_ui/gain_scope.rs` (the scroll).

## Checks against the principles

- [Audio thread](../principles.md): fixed arrays only.
- Performance: arcs are part of the dial's model, so a dial nothing moves costs nothing.
