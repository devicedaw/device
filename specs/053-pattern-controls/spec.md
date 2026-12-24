# Pattern controls

Status: Done · Spec: 053

## Problem

The clip sidebar's **Patterns** tab makes six patterns from a Type and a Genre. When they are too busy, too high or too
straight, all you can do is make six more and hope.

## Behaviour

The foot of the tab has a description field with a round button that makes the patterns, and over it a strip:

- **Controls** opens a drawer with eight sliders: Density, Length, Octave, Range, Offbeat, Repeat, Space and Motion. In the
  middle a pattern is as its style writes it. A drum clip has the four that mean something on a grid: Density, Offbeat,
  Repeat and Space. Double-click a slider to centre it.
- The **description** is optional. From the library, Device looks for words it knows: a genre's name, a style ("walking",
  "stabs") and how it should feel ("busy", "sparse", "syncopated", "high", "less busy"). They add to the Controls. If it finds
  none, it says so and makes the patterns from Type, Genre and Controls.
- The strip's menu switches between **Library** and **Assistant**. The Assistant gets the description as a sentence, with the
  clip, Type, Genre and Controls, and writes the part itself.

Type and Genre are pills with their name inside; Genre alone means any genre.

## Requirements

- R1. The Controls are saved with the clip. A drag is one undo step and leaves the made patterns alone.
- R2. A made set is the same when the project is opened again, and sets made before this are unchanged.
- R3. Steered notes stay in the clip, in the MIDI range and, for a line, in the key.
- R4. Nothing goes over the network unless the Assistant is picked.

## Out of scope

- Understanding whole sentences without the Assistant.
