# Clip automation, import choices and the Settings window

Status: Done · Spec: 037

## Problem

Copying, moving or deleting a clip leaves the automation under it where it was, so a fade drawn for
one verse stays behind when the verse moves. Importing several files always makes a track for each,
and clips can't be put into a folded group at all. The settings that would decide these things had
no place: General had grown past the height of the window.

## Behaviour

**Automation under clips.** After clips with automation under them are copied, pasted, duplicated or
moved, a question opens under the clip: "Include automation? This clip contains automation for
**volume**.", with **Don't include** and **Include**. After deleting such clips it is "Delete
automation too?", with **Keep automation** and **Delete**. The edit itself has already happened:
clicking elsewhere, Escape or the next edit closes the question and leaves the lanes as they are.
**Remember my choice** answers it from then on. Settings › General › Automation holds the three
choices (Always, Ask, Never).

**Importing several files** asks for **Separate tracks** or **One track**, where the files follow
each other. Settings › Files & projects › When importing multiple files keeps the answer; holding ⌘
(Ctrl) while dropping the files does the other of the two.

**Clips into a folded group.** Clips pasted with a folded group selected, dragged onto its row, or an
audio file dropped there go to the group's tracks of their kind or to new tracks in the group. When
adding clips to track groups keeps the answer.

**Automatically warp imported audio** (on): an imported file whose tempo Device finds plays at the
project's tempo. A file without a steady beat stays as it is.

**The Settings window** is smaller and sits in the middle of the window. A new page, **Files &
projects**, has the projects folder and the choices above; the plugin window switches are on the
Plugins page, and the assistant's voice input is on the Audio page. Playhead on stop and Theme are
drop-down lists.

## Requirements

- R1. The answer to a question must join the edit's own undo step.
- R2. A lane must keep its values outside the places the automation leaves and arrives at.
- R3. A clip that goes to another track must take only the channel's own controls (volume, pan, …)
  along; a device's automation stays with the device.
- R4. Nothing may be asked when the lanes would stay as they are.
- R5. Files imported on one track must keep their order, whichever finishes loading first, and be
  one undo step.
- R6. Finding a file's tempo must not block the interface.
- R7. Every setting must still be found by Search settings and have its one-sentence help.

## Acceptance checks

- A1 (R1, R4): `the_answer_joins_the_edits_undo_step_and_is_remembered`,
  `another_edit_closes_the_question`, `amend_adds_to_the_last_undo_step`.
- A2 (R2, R3): unit tests in `crates/dstudio-core/src/clip_automation.rs`.
- A3 (R5, R6): self-test section `ask_steps`.
- A4 (R7): tests in `settings_search.rs`; self-test sections `general_settings_steps`,
  `settings_search_steps`, `settings_help_steps`.
- A5: `a_folded_group_takes_clips_on_its_tracks_or_new_ones`.
- A6: review states `review-ask-automation`, `review-settings-general`, `review-settings-files`,
  dark and light.

## Out of scope

- Automation of a master effect under a clip: the master has no clips.

## Open questions

None.
