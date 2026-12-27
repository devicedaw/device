# Point walks you through it

Status: Draft · Spec: 068

## Problem

An answer in Point mode rings every control it names at once, for three seconds. With more than one step nobody can follow that, the
rings are gone before the first one is done, and a control in a closed panel is never shown at all. Something with several parts, a
beat with a bass line, say, can't be taught.

## Behaviour

- **One step at a time.** An answer in Point mode rings one control and says beside it what to do. When you have done it, the next step
  shows. **Next** goes on without doing it, and the last one has **Done**.
- **Getting there.** A step in a closed panel, or about another track's effects, first rings what opens the panel or selects the track.
  When the control is out of sight there are **Show me**, which brings it into view, and **Skip**.
- **Back** looks at earlier steps again and undoes nothing. × or Escape closes the walkthrough. The first step has **Do it for me**.
- **In the chat** the steps are a numbered list.
- **Lessons.** Asked for something with several parts, the assistant plans a lesson. A card above the message box has its title, the
  number of parts and a progress bar. **Start lesson** walks through the first part. When a part is in place it plays in a loop, and
  **Continue** goes on to the next. Closing the walkthrough or sending a message pauses the lesson; **Resume** picks it up. × ends it.
  A lesson is kept with the project, where it was.
- **Lessons that come with Device.** Once the Getting started tour is over, an empty chat has a card with four: use a sound, fill
  a range, write a MIDI part, open the devices. **Start** runs those that are left, a click on one runs just that one, and they need
  no API key.

## Requirements

- R1. One guide at a time: starting a walkthrough closes the tour's tip, and the other way round.
- R2. A step counts as done from the state of the project or the window, not from a click near the control. A value that is being
  dragged counts once it rests.
- R3. Nothing here edits the project except the loop a finished part plays in, which is one undo step.

## Acceptance checks

- A1 (R2): unit tests: a step is done when its control's state changes and not before; a dragged value waits; a step looked at again
  does not move on by itself.
- A2: unit test: the step before a hidden control rings what opens its panel.
- A3: self-test walks through two steps, one in a closed panel, and closes it with Escape.
- A4: unit test: a lesson goes from part to part, pauses, and comes back with the project.
- A5: self-test runs one of the built-in lessons.

## Out of scope

None.

## Open questions

None.
