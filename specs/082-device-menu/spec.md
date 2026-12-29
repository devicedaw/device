# One menu to choose a device

Status: Done · Spec: 082 · Extends: [049](../049-device-browser/spec.md), [079](../079-mixer-strips/spec.md)

## Problem

The "+" between two cards, a card's name, the mixer's pills and the instrument field each opened a list of their own. None could be
searched. A card's name listed every effect and plugin in one long column, and the "+" swapped its list for the next one at each
step, so a wrong turn meant starting over.

## Behaviour

- They all open the same menu, titled "Add effect" or "Add instrument", with the cursor in a search field.
- Under the field stands what can be done with the device that is there: Remove, Copy, Paste, Create chain, and Add to favorites,
  which is the heart in the browser. Without a device there is Copy, Paste and Create chain, with Paste for that slot.
- Then come the effects used last, and the folders: Built-in, Audio Units, VST3, CLAP, Chains and Modulators. A folder opens beside
  the menu when the pointer is over it, and so does a folder in it (VST3 and CLAP plugins by vendor, chains by theirs). Nothing is
  lost on the way: another row opens another folder.
- Typing lists what is found in the place of the recent effects and the folders, with where it is from. The first one is lit, Return
  picks it, and the up and down arrows move the light. × clears the field, Escape closes the menu.
- A device picked from an existing one takes its place, and a check marks the one that is there now. A modulator goes to the others at
  the start of the chain, and a chain goes in after the effect.
- In front of a MIDI effect the menu lists the MIDI effects, as nothing else fits there.

## Requirements

- R1. When the menu closes, the keyboard is back with the timeline.
- R2. Folders open to the left where there is no room to the right, and stay inside the window.

## Acceptance checks

- A1: app tests `return_puts_the_first_effect_found_in_the_place_of_the_card`, `folders_open_beside_the_menu_one_at_a_time`,
  `paste_goes_in_at_the_slot` and `the_instrument_menu_lists_instruments`.
- A2: self-test steps "swap: the menu has the keyboard and its Modulators open beside it", "swap: it is found first, with a check, and
  lit for Return" and "sampler: the menu offers Sampler, Drum Rack and Pad Sampler".
- A3 (R1): the self-test's shortcuts keep working after "chain: Add effect › Compressor", which ends with Return in the field.

## Out of scope

- A chain card's name menu, which saves, renames and unpacks the chain.
- The arrow keys inside an open folder. Typing finds what is in it.

## Open questions

None.
