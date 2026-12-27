# What an export covers and how it is written

Status: Done · Spec: 064

## Problem

An export covered the whole song or the loop region, so sending someone just the chorus meant moving the loop first. MP3 came at two
bitrates. A group or a return had no stem. The dialog started from the same defaults every time, and exporting again under the same
name quietly wrote a second file.

## Behaviour

- **Range**: Full project, Loop region, each marker by its name with its bars, or Custom bars with the first and last bar to type.
  Everything but the loop region runs 2 seconds past its end, for tails.
- **MP3** at 128, 160, 192, 256 or 320 kbps.
- **Tracks** for stems: all individual tracks, the selected tracks, or one track, group or return. The selected tracks are all of the
  selected headers, groups and returns among them.
- The file, or a stems folder with files in it, is there already: the dialog asks. **Replace** writes over it, **Keep both** adds a
  number, **Cancel** goes back to the dialog.
- The format, bit depth, bitrate, sample rate and folder of the last export come back in the next one. The first time it is a 24-bit
  WAV at 44.1 kHz.

## Requirements

- R1. A marker that was deleted, or a loop region that is gone, falls back to the full project.
- R2. Custom bars work in either order while they are typed.
- R3. A stem leaves out the master's effects, which the mix it goes back into has already. A group's stem is its tracks through its
  own effects.
- R4. The old file stays until the new one is written, and when the export fails. Replacing a folder writes over stems of the same name
  and leaves other files there alone.
- R5. A Live set never replaces one that is there: work done on it in Live would be lost.

## Acceptance checks

- A1 (R1, R2): unit tests `a_marker_or_typed_bars_can_be_exported` and `the_loop_range_renders_the_loop_exactly_and_falls_back_without_one`.
- A2 (R3): unit test `a_stem_leaves_out_the_master_and_a_group_can_be_one`.
- A3 (R4): unit test `an_existing_file_is_replaced_only_when_told_to_and_the_choices_are_kept`, and the self-test's export over a file.

## Out of scope

- A sample rate above 48 kHz in the dialog.

## Open questions

None.
