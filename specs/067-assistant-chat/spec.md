# The assistant's chat

Status: Done · Spec: 067

## Problem

The assistant takes one message at a time and can't be stopped: while it works, Return does nothing. Its chat is gone when the project
is opened again. It edits tracks, clips and devices, but "save this", "play from the chorus", "record the verse" or "export the chorus
as an MP3" get an apology. It doesn't know the song's sections. Assist and Point each leave you alone with their answer: nothing leads
from a how-to in words to being shown, or from being shown to having it done.

## Behaviour

- **Stop.** While the assistant works, the send button is Stop. "Stop", "cancel that" or "never mind" as a message do the same. The
  answer it was working on is dropped; changes it had already made stay until they are undone.
- **Queue.** A message sent while the assistant works waits in a list above the message box and is sent when its turn comes, for what
  was selected when it was written. × on a waiting message takes it out.
- **Kept with the project.** The chat is saved with the project and is there when the project is opened again.
- **More to ask for.** Play (from a bar), stop, record (on a track, from a bar), save, open the export window with the format and range
  filled in, and switch between Assist and Point. It sees and edits sections, and knows which bar the playhead is on.
- **From words to being shown.** A how-to answer in Assist has a **Show me how** button: it switches to Point and asks the same there.
- **From being shown to having it done.** An answer in Point has a **Do it for me** button: it switches to Assist and makes the change.
  "Do it for me" as a message in Point makes just that change; the message has an Assist tag and Point stays on.
- **Rating.** A finished answer has a thumbs button with Good response and Bad response. The card that opens takes a reason and
  details. Submit sends them where feedback goes; nothing is sent before that, and the conversation never is.
- **Pill.** With several clips or tracks selected it says "3 selected"; a selected section and a selected effect are named too.
- The mode and whether the panel was open are remembered. A new user starts in Point.

## Requirements

- R1. Stopping never waits for the network, and a stopped answer changes nothing when it arrives.
- R2. The chat is a file of its own in the project's folder. A project without one, or with a damaged one, opens with an empty chat.
- R3. What the assistant does to the app itself (play, record, save, export) is checked before anything runs, like its edits, and is
  not offered to other apps that control Device.
- R4. Export only opens the window: the file is written when Export is pressed.

## Acceptance checks

- A1 (R1): self-test sends a message, stops it, and the late answer changes nothing.
- A2: self-test sends two messages; the second waits, runs after the first, and one taken out never runs.
- A3 (R2): unit test saves and opens a project and compares the chat; a damaged file gives an empty one.
- A4 (R3, R4): unit tests for the plan of each app action and its refusals; self-test asks for an MP3 of a section and finds the export
  window open with both picked.
- A5: unit test for the Show me how and Do it for me modes and tags.

## Out of scope

Steps that wait for each other in Point, and lessons: spec 068.

## Open questions

None.
