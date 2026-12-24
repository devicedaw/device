# Effect windows that fit their effect

Status: Done · Spec: 047

## Problem

The effects' expanded windows came in two or three fixed sizes. A small effect such as the Tuner sat in a window as large
as an EQ's, its few dials far apart, while the Delay needed two cards of controls to show everything. Presets, the
sidechain and the way an effect works were in a different place in each window, and the lines you can drag in a picture
didn't say so.

## Behaviour

- Every window is as large as its effect needs, from the De-Esser at 520 points wide to the Delay and the Reverb at 1120.
- The **header** has the same order everywhere: power, name, presets with arrows to the previous and next one, then the
  choices that change what the window shows or how the effect works, such as **Time**, **Mode**, **Sidechain** and **Sync**.
- **Control cards** are one row high. Each dial shows its value and its name underneath, a switch has its name below it,
  and thin rules divide the groups. Dials that do nothing at the moment are dimmed.
- **Pictures** have a caption with the number that matters, a legend, and labels on their lines. A line that can be
  dragged has a label with a grip, such as "Threshold −40.0 dB". Moving over a dynamics effect's history reads the input,
  the output and the reduction at that moment.
- The **Delay** and the **Reverb** have one card, with the selected band's dials in it. The **Reverb**'s Shimmer dials are
  in a card beside the picture and only while the mode is Shimmer.
- The **Echo** draws its tape as a loop with the heads on it. **Character** swaps the tail picture for the tape's dials.
- The **Shaper** has its lanes above the picture, the ready shapes in a row below it, a meter for the key with the
  threshold on it, and shows the selected lane's extra dials.
- The **Utility** and the **Tuner** need no control card, so their windows are only as tall as their switches.

## Requirements

- No window hides a control that it showed before, or that the effect's card has.
- Every control works as it does on the card: drag, wheel, double-click, typing, automation, modulation.
- The meters stay beside the picture, or run the window's whole height where the control card is only as wide as the picture.
- Both themes.

## Out of scope

- Resizing a window by hand.
- Windows for instruments and note effects, which show everything on their card.

## Acceptance

- [x] Unit tests hold every window's size and check that each control is inside its window, once.
- [x] Self-test steps drag, pick and switch in the windows.
- [x] The windows are no slower to draw than before (`--render-bench`).
