# Compare shortcuts across presets, nudge clips, mute and paint notes

Status: Done · Spec: 038

## Problem

Someone coming from another DAW picks its keys as a preset, but can't mix: to take one key from
Logic Pro and one from Live they must know both by heart and record them. Several everyday moves
have no key at all: the metronome, nudging a clip, muting a note, the instrument's own window. The
pencil draws one note at a time, so a row of hi-hats is sixteen clicks.

## Behaviour

**Compare a shortcut.** Hover a row in Settings › Shortcuts and click ⇄: a list shows the keys every
preset has for that action, with the ones in use highlighted. Pick one and the action takes them.
The name of the section being read stays at the top of the list while it scrolls. The presets have
the keys those DAWs use for the new actions too.

**New actions**, listed with the others:

| Action | Keys |
|---|---|
| Metronome on / off | O |
| Move clips a grid step / a bar / off the grid | ←/→, with ⇧, with ⌘ |
| Mute clip, mute track | 0 or M with clips selected, M with a track |
| Show / hide instrument window | ⌘⌥P |
| Nudge notes off the grid | ⌘←/⌘→ |
| Mute or unmute notes | 0 or M in the piano roll |
| MIDI pen (one note, as long as the drag) | none |
| Ask about track, open or close the assistant | ⌘K |
| Switch between Assist and Point | ⇧Tab in the message box |
| Solo the preview | S, after clicking in the browser |

**Muted notes** turn grey and stay in the clip, but don't play. They are left out of MIDI files and
chord reading, and go to and from Live sets as deactivated notes.

**The pencil paints**: a drag puts a note on every grid step it crosses, at the pitch under the
pointer. Notes are a light tint of the track's colour, near white while selected, with a line along
them as long as their velocity.

## Requirements

- R1. Taking a preset's key must take it off any other action that works in the same place.
- R2. Each nudge must be one undo step, move every selected clip by the same amount, and never move
  one before the start of the song. Automation under the clips must follow as for a drag (spec 037).
- R3. With the mixer open the arrow keys must still select strips.
- R4. A project without muted notes must save exactly as before.
- R5. A painted row must be one undo step and never put two notes in the same place.
- R6. ⇧ shortcuts on digits must work on macOS, Windows and Linux.

## Acceptance checks

- A1 (R1): `a_row_takes_another_presets_keys`,
  `every_preset_parses_names_known_actions_and_has_no_conflicts`.
- A2 (R2): self-test section `more_key_steps`.
- A3 (R3, R6): `piano_roll_keys_win_over_the_selected_clips`,
  `option_characters_map_back_to_their_keys`.
- A4 (R4): `muted_notes_stay_in_the_clip_but_do_not_play`.
- A5 (R5): self-test section `piano_roll_steps`.
- A6: review states `review-shortcuts-compare` and `reference-pianoroll`, dark and light.

## Out of scope

- Presets for the keys of other programs than the ones listed.

## Open questions

None.
