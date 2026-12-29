# Fill and record from the Smart Fill box

Status: Done · Spec: 070 · Extends: [021](../021-smart-fill/spec.md), [053](../053-pattern-controls/spec.md), [069](../069-mark-time-on-clips/spec.md)

## Problem

The box that opens for empty bars goes away when you press Record. The recording then runs on past the bars you marked until you
find the stop button, and Loop changes the project's own loop. To shape what Create makes you have to go to the clip's sidebar
afterwards. There, "Library or Assistant" asks how patterns are made before you have said what you want.

## Behaviour

**How patterns are made.** The strip in the Patterns tab and the box's field share a menu:

- **Detailed** has the description. With an API key it goes to the Assistant; without one Device reads its words (spec 053).
  With nothing written the patterns come from the library.
- **Quick** has no description. In the Patterns tab a button in the track's colour makes the patterns.
- **Auto** (the box only, and what it starts with) makes a description of words Device knows at once, and sends any other to the
  Assistant.

**The box.**

- The chip is outlined in the track's colour. Create is a filled button.
- **Controls** beside Type and Genre opens the sliders of spec 053 for what Create makes. Without a Type there is no Motion.
- The Record tab of an audio track shows its input and opens the list of inputs.
- **Record**, or Enter, records the marked bars. The box shows "Counting in…", then "Recording take 1…", and a Stop button. The
  recording ends with the bars, and what was recorded is one clip over them, selected. With **Loop** on it goes round the bars,
  counting the takes, until you stop it. The project's own loop is not touched.
- When nothing came in, the box is back and says so.
- The box is under the bars, or above them where the timeline has no room below. It remembers its menu and Loop.

**Pads** is a new Type: held, swelling, breathing and open chords.

## Requirements

- R1. The box, its Controls and the loop it records in are view state. What is made or recorded is one undo step.
- R2. A recording from the box holds nothing outside the marked bars. A note held past their end stops there.
- R3. Pattern sets made before this come out the same.
- R4. The rest of the window stays in reach while the box records.
- R5. Without an API key nothing asks for one.

## Acceptance checks

- A1 (R1, R2): unit tests `record_stops_at_the_end_of_the_bars_and_leaves_one_clip_over_them` and
  `loop_goes_round_the_bars_without_touching_the_projects_loop`.
- A2 (R5): unit test `auto_makes_what_it_understands_and_quick_ignores_the_words`.
- A3 (R3): the core's tests of stored sets.
- A4: self-test: Smart Fill (Type, Genre, Controls, Create, Record) and the Patterns tab.
- A5: review states `review-smart-fill`, `-type`, `-controls`, `-way`, `-record`, `-recording`, `review-patterns-7` and
  `review-patterns-8`, dark and light.

## Out of scope

- Takes for MIDI: what is played on each round of the loop joins one clip, or replaces it, as Recording is set.

## Open questions

None.
