# Tempo and chords rows

Status: Done · Spec: 035

## Problem

A song's tempo changes are only editable on the master row's automation lane, which people don't
find, and Device has no idea of the song's harmony: chords live in people's heads or in a marker's
name. Writing a part means working out the chords again from the notes.

## Behaviour

A button at the right of **Add track** shows two rows between the ruler and the first track.

**Tempo** draws the tempo map as a line with a point at every change; the header shows the row's
range in BPM. Double-click to add a point on the line; it ramps to its neighbours. Drag a point to
move it in time (on the grid) and in tempo; the point at bar 1 only changes tempo. Delete removes
the selected point. The right-click menu has **Set tempo…** (type a BPM), ramp or hold, **Delete**
and **Flatten tempo map…** (one tempo for the whole song).

**Chords** holds chord symbols. Double-click an empty place to add a chord there, two beats long;
double-click a chord to edit it. Drag chords to move them, drag an edge to change the length, ⇧-click
to select more. A chord dropped on others takes their place where they overlap. ⌘C, ⌘X, ⌘V, ⌘D, ⌘E
and Delete act on the selected chords, and the right-click menu has the same commands, **Edit
chord…**, **Write chords** and **Clear all chords**.

The **chord editor** shows the chord's notes on a small keyboard, the symbol to type over, flats or
sharps, a root and a chord to pick, and a chord builder with quality, modifier, extensions and slash
bass. The row shows the chord while it is edited; Escape or Cancel leaves it as it was.

**Write chords** reads the chords that the song's MIDI clips play into the empty stretch that was
clicked (or over the clicked chord). A MIDI clip's menu has **Write chords to Chord Track** for its
own chords. Chords are saved with the project and follow a key change of the song.

## Requirements

- R1. The rows must be hidden at first, and showing them must only shift the tracks down: clicks,
  drops, zoom-to-fit and pinned rows keep working at their new places.
- R2. The Tempo row must edit the same tempo map as the master row's Song › Tempo lane, with the
  same undo steps.
- R3. Chords must be stored in the project (`Project::chords`), sorted and never overlapping;
  projects without chords must save exactly as before.
- R4. Every chord edit must be one undo step with a name.
- R5. The symbol field must read the usual spellings (`Cm7`, `C-7`, `Cmaj7`, `CΔ`, `F#dim`, `G/B`,
  `Bb7(#9)`); text that is no chord must leave the last chord as it was.
- R6. Reading chords must need no notes on the grid, must merge equal neighbours, and must say so
  when it finds none.
- R7. The timeline must draw no slower with the rows hidden.

## Acceptance checks

- A1 (R1, R2, R4): self-test section `song_row_steps`.
- A2 (R3, R4): `chords_are_one_undo_step_and_survive_saving` and `tests/undo_exactness.rs`.
- A3 (R5, R6): unit tests in `crates/dstudio-core/src/chord.rs`.
- A4: review states `review-song-rows`, `review-chord-editor`, `review-chord-editor-builder`, dark
  and light.
- A5 (R7): `--render-bench` on `main` and the branch.

## Out of scope

- Reading chords from audio clips (added in [spec 052](../052-chords-from-audio/spec.md)).
- Devices that follow the chord track.

## Open questions

None.
