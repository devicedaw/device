# Split a clip into stems

Status: Done · Spec: 055

## Problem

To take the vocals out of a loop, or to play along with its bass, a finished mix has to come apart into its instruments. Device
could only filter it, which takes a slice of everything.

## Behaviour

An audio clip's menu has **Split into stems**. It adds four audio tracks under the clip's track, **Drums**, **Bass**, **Melodic**
(everything else that plays) and **Vocals**, each with a clip of the same length that plays only that part. Together they sound
like the clip, which is disabled. The new tracks take the clip's track's fader, pan, sends and output, not its effects.

The clip is split as it plays in the song: warped, pitched and cut as it is. A line at the bottom right shows how far it is, with
Cancel, and you can keep working and playing.

The splitting is done by a trained network that Device downloads once (84 MB), from **Settings › Downloads**. Without it the menu
entry opens that page.

## Requirements

- R1. One undo step takes the four tracks away and enables the clip again.
- R2. It works on this computer: no audio is sent anywhere, and nothing else needs to be installed.
- R3. Splitting must not hold up the interface or the audio.
- R4. Cancelling, closing the project, or changing the clip meanwhile leaves no tracks and no files.
- R5. The download comes from a pinned address, and is only kept if its size and SHA-256 are the expected ones.

## Out of scope

- More stems (guitar, piano), and stems of a MIDI clip or of several clips at once.
- Splitting on the graphics card.
