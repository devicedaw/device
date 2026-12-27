# Split any clip, and edit every selected clip

Status: Done · Spec: 057

## Problem

Imported audio is warped, and a warped clip could not be split: not with ⌘E, not with Scissors, not by deleting a range through
it. Nor could reversed clips and step patterns. So the first cut most people try, on a loop or on a beat, was refused.

With several clips selected, most of the clip menu changed one of them, and ⌘E, ⌘R and ⌘L did nothing.

## Behaviour

- **Split** works on every clip: warped, reversed, looping and any mix of these. Both parts play exactly what the clip played.
- A step pattern split on a step becomes two patterns: the right one starts its grid at the cut. Where a grid can't say what
  plays from there on (a cut between two steps, or through a held step), the right part becomes notes.
- **Several clips.** ⌘E cuts every selected clip the playhead is in. ⌘R, Remove silence, Quantize, Humanize and Transpose change
  every selected clip they apply to. ⌘L loops from the first clip's start to the last one's end. Consolidate joins the selected
  clips of the track, gaps included. Each is one undo step.
- ⌘R plays a step pattern's steps back to front.
- After Remove silence, a part of a looped recording still offers its takes.

## Requirements

- R1. Nothing that plays may change by splitting: to the frame for audio, to the tick for notes.
- R2. A range edit (delete, cut, copy, duplicate) cuts through every kind of clip.

## Out of scope

- Rendering several clips at once (Bounce, Resample, Export): these work on the clip that was clicked.
