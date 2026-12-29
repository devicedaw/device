# Changelog

All notable changes to Device, by release. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/) with `0.x` while Device is pre-alpha: a minor bump (0.2.0) for new
features or anything that breaks older projects, a patch bump (0.1.1) for fixes only. Pre-releases are tagged
`-alpha.N`, `-beta.N` or `-rc.N`. How a release is made is in [docs/building.md](docs/building.md#versions-and-releases).

Add a line under **Unreleased** in the same pull request as any change a user would notice, under Added, Changed,
Fixed or Removed. Write it for people who use Device, not for developers.

## [Unreleased]

### Added

- The **Master** button above the timeline hides and shows the master's row.
- Rest the pointer on a button for a second to see what it does and its shortcut.
- One menu to choose an effect or an instrument, from the + between devices, a device's name, the mixer's effect pills and the
  instrument field. Type to find a device and press Return to take the first one. Categories open beside the menu, and Remove, Copy,
  Paste, Create chain and Add to favorites are in it too.
- **Reset track height** and **Reset all track heights** in a track's right-click menu, and **Insert empty MIDI clip** in an
  instrument track's.
- ⌘A selects every clip on the timeline.
- Tempo and chords above the tracks: the button beside **Add track** shows a Tempo row, where you draw tempo changes and
  ramps, and a Chords row for the song's chords. Type a chord ("Gbm7b5/B") or build it in the chord editor, or let
  **Write chords** read the chords from your MIDI clips.
- **Write chords** in an audio clip's menu hears the chords in a recording and writes them to the chord track or to a new
  MIDI track.
- **Transcribe to new track** in an audio clip's menu turns a recording into notes: a melody, a bass line or chords, with
  their timing and loudness, on a new instrument track.
- **Split into stems** in an audio clip's menu puts its drums, bass, vocals and the rest on tracks of their own. It works on
  your computer, with a model you download once in **Settings › Downloads**.
- Mark time right on the clips: drag over a clip's body, across tracks if you like, then delete, cut, copy, duplicate, split or
  loop what you marked. A click there puts the playhead at that spot.
- Drag along an empty stretch of a track to fill or record it, without switching Smart Fill on first. With Smart Fill on, one
  click on an empty bar is enough.
- Record from the Smart Fill box: press Record or Enter and it counts in, records the bars you marked and stops at their
  end. With Loop on it goes round them until you press Stop. An audio track's input is right there in the box too.
- **Controls** in the Smart Fill box: say how dense, long, high or wide the part should be before you create it.
- **Pads**, a new Type of pattern beside Chords, Bass, Lead and Arp.
- **Quick** in a clip's Patterns tab: one button makes the next patterns, with nothing to type.
- Take lanes: a clip recorded in a loop opens with a lane for each take, the newest on top, and the triangle in its
  title closes them. Drag over a lane to use that take there, click it to use it between the nearest boundaries, or
  click its name to use all of it. Crossfades at the boundaries are made for you.
- Takes for MIDI: record an instrument round a loop with **Replace** chosen, and every round is a take in a lane of its own.
  Edit the notes as usual: what you change stays with the take it was made in.
- Recording on a Drum Rack makes a step pattern: every hit lands on its step, as loud as you played it, ready for the step
  sequencer.
- In a clip's Patterns, ↑ and ↓ play the pattern above or below, and **Keep** on a pattern makes it the clip's own notes.
- The assistant can be stopped: press Stop, or send "stop" or "never mind". Messages sent while it works wait in a list
  above the message box, and × takes one out.
- The assistant's chat is saved with the project and is there when you open it again.
- Ask the assistant to play from a bar, stop, record, save, open the export window ("export the chorus as an MP3") or
  switch between Assist and Point. It knows the song's sections and can add, rename, resize and move them.
- Point walks you through its answer: it rings one control at a time and moves on when you have used it. It opens the panel or
  finds the track a control is in, and Back, Show me and Escape are there when you need them.
- Ask the assistant to teach you something with several parts, such as a beat with a bass line, and it plans a lesson. Each
  part plays in a loop once it is in place, and a lesson is kept with the project, where you left it.
- Four short lessons come with Device, after Getting started: use a sound, fill a range, write a MIDI part, open the devices.
- **Show me how** under an explanation shows the same thing in Point mode, and **Do it for me** under what Point showed
  has it done. In Point mode, "do it for me" does just that one thing.
- Rate an answer with the thumbs button under it.
- The assistant's message box names a selected section or effect, and says how many clips or tracks are selected.
- Fade curves: drag the diamond on a clip's fade to bend it into a smooth S; the waveform shrinks with it. Double-click a fade handle to remove the fade.
- Select several tracks: ⌘-click headers or mixer strips, or ⇧-click for all up to one. Group, duplicate, delete, fold,
  colour, mute, solo, arm and drag them together.
- ⌥-drag a clip below the last track to copy it to a new track with the same instrument and effects.
- **Loop** in a clip's menu loops the selected clips without opening the clip editor.
- Click an instrument track's icon, or choose **Open** with the instrument's name in the track's menu, to open its
  instrument.
- Right-click a device to replace, cut, copy, paste, duplicate or remove it. ⌘C, ⌘X, ⌘V and Delete work on the selected
  effects, on any track, and dragging a device onto another track copies it there.
- Export a marker's section or the bars you type, MP3 at 128 to 320 kbps, and stems of all selected tracks, a group or a
  return. Export asks before it replaces a file, and remembers your format and folder.
- Groups inside groups: ⌘G on a group, or on a track in one, puts a group around it there. Drag a track's header into a
  group or out of it; the line shows which group it lands in.
- **File › Collect All and Save** copies every audio file a project uses into the project folder, so you can move the
  project to another computer.
- Project templates: **File › Save as Template…** keeps a project's tracks, effects and clips, and Projects › Templates in
  the browser starts new projects from them.
- Automation follows clips: after you copy, move or delete a clip with automation under it, Device asks whether the
  automation should go along. Settings › General › Automation sets it to always or never.
- Importing several files asks whether they go on a track each or one after the other on one track, and clips can be
  pasted, dragged or dropped into a folded group. The new **Settings › Files & projects** page keeps your choices.
- Compare a shortcut across DAWs: hover it in Settings › Shortcuts and click ⇄ to see its keys in every preset and pick
  one. New shortcuts: O for the metronome, ←/→ to move the selected clips (⇧ a bar, ⌘ off the grid), ⌘⌥P for the
  instrument plugin's window, ⌘K for the assistant and S to solo the browser's preview.
- Mute notes in the piano roll with 0 or M. They turn grey and stay in the clip.
- The piano roll's pencil paints: drag to put a note on every grid step. The MIDI pen, which draws one long note, is in
  Settings › Shortcuts for you to give a key.
- Controllers in MIDI clips: click **Velocity** under the piano roll to draw the mod wheel, pitch bend, sustain, aftertouch
  or expression instead. Built-in instruments and plugins play them, and MIDI files carry them.
- Swing for MIDI clips: pick 1/8 or 1/16 and an amount in the piano roll's footer. The notes stay where you wrote them, so
  you can change or remove it at any time.
- **Remove silence** in an audio clip's menu cuts out the pauses and leaves the parts you can hear where they were.
- Fine tuning for audio clips: the editor's footer has Cents beside Semitones.
- Arpeggiator, the first MIDI effect: it stands before the instrument and plays the chords you hold, live or in clips, as a
  pattern. Thirteen patterns, up to 32 steps with their own velocity, octave, gate, chance, swing and ties, and modes that
  keep the notes in the song's key.
- Follow, a MIDI effect that keeps you in the song's chords: any key gives a chord, a melody note or a bass note that fits
  the Chords row, or what the other tracks play. Pick the part with switch keys or give each its own zone of the keyboard,
  and flatten the result into clips.
- Envelope Follower, a modulator that moves other controls with the loudness of its track, or of another one you pick:
  open a filter on every hit, or pull a reverb down under a voice.
- More on the effect cards: an **Output** level on Auto Filter, Auto-Panner, Tremolo, Delay, Reverb, Stereo Widener and
  Bit Crusher, **Mono** on the Stereo Widener, **Smooth** on the Bit Crusher, **Listen** on the De-Hummer and De-Noiser to
  hear what they take out, and a **Sidechain** on the Gate.
- Five new effects. **Ducker** turns a sound down along a curve you draw or pick, on the grid or whenever another track
  hits. **Carve** makes room for another track by dipping only the frequencies both share. **Depth EQ** can set each band in
  the middle or at the sides of the sound, and shows them on a stage. **Voice Shifter** changes a voice's pitch and character
  apart from each other, moves it into the key or holds it on one note. **Weave** plays back what it has just heard as
  loops, clouds, cuts or echoes, in twelve styles.
- **Granular**, a seventh Reverb mode: the tail breaks into short overlapping grains, detuned and, if you like, reversed.
- Grains has three more controls: **Swell** makes each grain rise towards its end, **Octaves** plays some of them an octave
  higher or lower, and **Follow** keeps them as loud as the sound coming in.
- Effects on the master: click the Master row or strip to select it, then add effects, plugins and chains as on any track.
  It also has a trim and a pan knob, and all of it can be automated.
- Record options beside the record button: the count-in, and whether notes recorded over a MIDI clip join it or replace the
  ones that were there. Until now they went into a second clip on top of the first.
- Imported audio with a steady beat plays at the project's tempo. Settings › Files & projects › Automatically warp
  imported audio turns it off.
- Multi-output instrument plugins (drum kits, samplers): play each extra output on its own audio track. Pick the output
  in an audio track's **In** menu, or choose **Create Tracks for Outputs** in the instrument menu to add a track for
  every output at once.
- Work on notes and sound together: the stack button in the bottom panel's header shows the clip editor above the devices
  instead of one or the other.
- Controls for patterns: click **Controls** in a MIDI clip's Patterns tab and set how dense, long, high, wide, off the beat,
  repeated, airy or lively the next ones are. Or describe them ("sparse lo-fi stabs"): Device reads the words by itself. With
  an API key the Assistant reads whole sentences and writes the part.
- The mixer's strips list their tracks' effects: switch one off, click its name to open its window, or add, copy, paste and
  remove effects without leaving the mixer.
- Type a level: double-click the number over a fader, or Trim, Width and Pan in the channel strip. Double-click a mixer
  strip's name to rename the track.

### Changed

- With several tracks selected, their right-click menu says how many it is for ("Delete 2 tracks") and leaves out what only one
  of them would do.
- With several tracks selected, the volume and the pan of one move the others by as much.
- The mixer's sends are knobs, two in view, so there is room for the effects above them.
- The mixer button opens a panel that is shut, and ⌘⌥M pressed with the mixer open shuts it.
- W, Z and H go back to the zoom you had when you press them again, and they fit a short clip to the whole width.
- ⌘L on a clip, marker or range that already loops turns the loop off. Moving the loop or turning it on or off no longer takes a
  place in the undo history.
- Escape lets go of the selected notes or clips. A click below the tracks lets go of the track too and puts the playhead there.
- B shows the automation when it turns the pencil on.
- A clip put over others on its track replaces what it covers instead of playing together with it: drag, copy, paste, import or
  lengthen it, and the others get shorter, are cut in two or go. Undo brings them back.
- Crossfades: drop an audio clip with a fade onto its neighbour and the two blend as far as the fade reaches.
- U folds the selected tracks to one line that still has the name, M, S and volume. The row height slider in the timeline
  header goes down to that line too. To hide a group's tracks, click the chevron beside its name.
- Undo and Redo select the tracks, clips and notes they bring back, and those they move or resize.
- Delete on a group deletes its tracks too. Ungroup (⌘⇧G) keeps them.
- A recorded clip is named after the time it was made, as in "MIDI Recording 3:34:36 PM", so you can tell takes of the same
  track apart. Clips with takes still say which take plays.
- Clips move by their title: a drag over the body marks time. A click on a title also takes the playhead to the clip's start.
- Only selected clips are drawn light. The others keep their track's colour, on the selected track too.
- Stereo clips show their left and right channels in the arrangement.
- The assistant panel stays open or closed, and in Assist or Point, from one launch to the next. New users start in Point.
- After a crash Device asks whether to restore the autosave or open the project as it was last saved. Quit without choosing
  and the autosave is kept for next time.
- Modulated dials show how far each source reaches as an arc around the dial, with a dot at the live value. LFO and Envelope
  Follower stand under Modulators in the browser and in Add device.
- All effect cards have the same layout: menus and switches in a row on top, the picture with its Output level, and the
  dials from edge to edge below it.
- Browser › Devices has the tabs Instruments, Effects, MIDI and Modulators. Effects stand in eight folders by what they do,
  each opens into its presets, and plugins are grouped by vendor. Click the heart on a row to like it, and **Liked** to see
  only those. A search lists what it finds with the place it is in.
- **Add device** is a list you click through inside its panel, with the same folders and a search of the open page. It stays
  where you were after adding a device. When the devices fill the panel it folds to a strip at the right edge.
- The effects' large windows are laid out anew: each is as large as its effect needs, with presets, modes and the sidechain
  in the header, one row of dials, and labels on the lines you can drag. The Echo draws its tape as a loop, the Shaper has
  its ready shapes in a row, and the Delay and the Reverb fit all their dials in one card.
- Steps of the Trance Gate that are on in a row now play as one long step instead of starting the gate again on each, so
  a pattern with neighbouring steps sounds smoother than before.
- The selected track is ready to play and record: with no track armed, select an instrument track and its keyboard sounds.
  Its R is tinted. Arm a track with R and only the tracks you armed record. With several tracks selected, R on the keyboard
  arms them all first.
- Automation lines, their values and names have the colour of their track. A lane without points is a dashed line, and its
  first point keeps the song before it as it was. Clip titles stay bright above the lanes.
- Return tracks stand beside the master in the mixer and stay there while you scroll.
- Settings › Shortcuts lists the key for voice input, **Talk**, with the assistant's keys.
- The Patterns tab has the field for the description and the round button that makes patterns at its foot, and Type and Genre
  in one row above the list.
- The Shape tab shows all its controls at once, two to a row, with the curve brushes under them.
- The Settings window is smaller and tidier. The plugin window switches moved to its Plugins page, and the assistant's
  voice input to its Audio page.
- Knobs turn a little faster, and all at the same pace: 136 pixels for the whole range.
- Saving is more than twice as fast on large projects, and so are the backups Device makes while you work.
- Exports say "Device" instead of the old name "DStudio": the default folder is now "Device Exports" in your Music
  folder. If you already have a "DStudio Exports" folder there, new exports keep going into it.

### Fixed

- Space plays after you turn a device's knob. Before, it opened the knob's text field, and Musical Typing went quiet.
- The shortcuts work right after you type a tempo, a project name or a device's value and press Return.
- The end of a long assistant answer is no longer left out of the chat.
- A new track scrolls into view. Before, one added at the end of a longer song stayed out of sight.
- Delete with an effect selected removes the effect. It used to delete the whole track.
- Warped, reversed and step pattern clips can be split, and cut by a selected range. Before, only plain clips could, though
  imported audio is warped.
- ⌘E, ⌘R, ⌘L and the clip menu's Remove silence, Transpose, Quantize and Humanize work on every selected clip, and
  Consolidate joins the selected clips.
- Remove silence keeps a looped recording's takes.
- Right-click a track's name, or its mixer strip, for the track menu, and drag a track by its name. Before, only the rest of
  the header did either.
- Settings › Audio › Sample rate changes the rate Device works at. Before, it stayed at 48 kHz, and an interface set to
  another rate could not be recorded from.
- Menus and tooltips show the keys you use, also with another shortcut preset or keys of your own.
- Thin lines in menus, tables and panels no longer go missing on ordinary (non-Retina) screens.
- The assistant's microphone opens the page where its speech model is downloaded, when there is none yet.
- Unsaved work is offered again after a crash even when the system gives Device the same process number as before, as in
  a Flatpak or after a restart. A backup that can't be opened is now kept instead of deleted.
- Holding Ctrl (⌘) and pressing Z several times undoes each time. Before, the second press zoomed to fit instead.
- Undo works after you change a sidechain whose source track was deleted, and puts a deleted automation lane back in
  its place. Redo works after you split a looping MIDI clip near its edge.
- Relinked media stay found when you undo or redo after renaming the project.
- Damaged projects with duplicate ids, broken markers or oversized notes open with their routing intact, and you can
  edit them and undo.
- Exporting all individual tracks follows group solo and mute: a soloed group exports its tracks, a muted one doesn't.
- Export asks you to stop recording first. Before, it cut the recording short.
- The minimap dims the tracks you don't hear when a group is muted or soloed.
- On Windows, exports go to your Music folder and projects to your Documents folder by default.
- Importing an Ableton Live set keeps long warped clips in time and refuses damaged or oversized files with a message.
- Exporting an Ableton Live set handles return tracks that share a name and tracks in a muted group, and its notes list
  what group tracks lose.
- The assistant and connected AI apps can write automation again. AI apps stay connected when Device restarts or a
  second window closes, and a request that is unclear or timed out no longer stops playback or changes the project later.

## [0.5.3] - 2026-12-18

### Added

- A Flatpak for Linux (`Device-<version>-linux-x86_64.flatpak`): install it from your software centre or with
  `flatpak install`. It finds your VST3 and CLAP plugins, including plugins packaged for Flathub.
- Turn a device knob with the mouse wheel: one step per notch (one semitone on Transpose), and a run of notches undoes
  as one step.

### Changed

- Dropping a sample on a Drum Rack or Pad Sampler pad that already has a sound now replaces the sound it shows. To add
  another alternating sound, step to the pad's empty layer with the arrows first. Remove a single sound with the ✕ on
  its waveform.

### Fixed

- Drum Rack, Pad Sampler and Sampler knobs (Transpose, Gain, Pan, fades) kept turning for only a step or two and then
  stopped while you dragged. They now follow the whole drag.
- The arrow keys now move Transpose (and other knobs with large steps) by one step; before, they could leave it
  where it was.
- Switching a track's instrument to another one and back no longer leaves an empty Drum Rack: the track brings back the
  rack it had, with its pads' sounds and settings (and the same for the Sampler and Pad Sampler).

## [0.5.2] - 2026-12-16

### Changed

- Dragging a device card along the chain, and updating the chain in general, takes less work, so it is smoother with
  many devices.

### Fixed

- With Settings › General › Let AI apps control Device turned on, an idle window no longer redraws all the time. That
  used about 31% CPU; it now uses about the same as with the setting off, between 1% and 2%.
- With that setting off, a status message now clears on time and track meters fall all the way while Device is idle.
  Before, they could stay on screen until you next did something.
- Smart Fill: choosing from the Type and Genre menus no longer sometimes does nothing when you press a row a little
  longer.

## [0.5.1] - 2026-12-11

### Added

- Drag the arrangement loop bar in the timeline ruler to move it, or drag its left or right edge to resize the loop
  region; double-click the bar to turn looping on or off.

### Changed

- Pressing Record with no track ready now spotlights the track's R arm button (or the inspector's In selector / Audio
  settings when an armed audio track still needs an input) with a clearer message, and clicking "No input device" in the
  In menu opens Settings › Audio directly.

### Fixed

- Linux: the in-window menu bar now uses a compact dark style so menu items stay readable on Hyprland/Wayland and
  light-theme desktops instead of drawing black text on a dark bar.
- Windows: selecting MIDI clips, changing tracks or undoing edits no longer flashes the whole window white when the
  native menu bar updates.
- Linux: VST3/CLAP plugin editor windows now complete XEmbed child mapping/activation, deliver an initial `onSize`
  after `attached`, drain buffered XCB/Xlib events, and expose `Linux::IRunLoop` on the VST3 host context so editors
  such as MT-PowerDrumKit draw instead of opening as a black screen.
- Track meters clear their red clip indicator once the track stops clipping.
- Hardened project loading, audio import, third-party plugin resolution (scanned catalogue only), plugin state
  retirement across project loads, undo recovery, NaN guards, audio device loss handling and MCP server bounds.
- Security and dependencies: upgraded `serde_json` to `1.0.157` (fixing RUSTSEC-2026-0649 and RUSTSEC-2026-0650) and
  updated the pinned CLAP (`1.2.11`) and `dr_libs` sources.

## [0.5.0] - 2026-11-27

### Added

- Edit warp markers in the clip editor. Markers sit as pins in the marker row under the waveform, with the clip's
  transients as ticks beside them. Double-click to add one, drag to move it, and double-click or right-click to
  remove it. A right-click on the waveform offers Insert Transient and Delete Transient.
- File › Relink Missing Media… opens the relink dialog again at any time.

### Fixed

- Quitting, closing the window, opening another project or starting a new one while recording (or just after
  stopping) now keeps the take and asks whether to save it. Before, the take could be lost without a prompt.
- Autosave now also backs up changes made only in a plugin's own window, and keeps modulated parameters at
  their set value. A crash right after saving no longer offers an older backup over the save, and on Windows a
  second copy of Device no longer takes over the backup of one that is still running.
- Takes and rendered clips made before a project's first save are kept in Device's own data folder instead of
  the system temp folder, so a restart no longer deletes them before you save. Ones nobody saved are removed
  after 30 days.
- Relinking missing media now finds samples that aren't at 48 kHz, which is most sample packs. Before, Locate…
  found the file but said nothing matched. Two missing files with the same name (a snare from two kits) are no
  longer both linked to the first one found, and File › Relink Missing Media… opens the dialog again after Skip.
- A note played from the piano roll's keyboard no longer keeps sounding when the window loses the mouse while the key
  is held (another window or a system dialog coming up, for example).

## [0.4.0] - 2026-11-25

### Added

- Talk to the assistant. Click the mic in the assistant panel, or press Control-Option (Ctrl-Alt on Windows and
  Linux), and speak: your words are turned into text on this computer and never sent anywhere for recognition. The
  speech model (82 MB) is downloaded once from Settings › Downloads.
- The assistant can listen. Turn on Settings › General › Let the assistant listen to audio and it measures the
  selected clip, track or the whole mix (loudness, peaks, tone, key and tempo) before it answers. Only those numbers
  are sent; the audio stays on your computer.
- A Getting started tour in the assistant panel walks you through making a first song in four steps.
- Autosave. While a project has unsaved changes, Device keeps a backup of it every 2 minutes. If Device or a plugin
  crashes, the next launch reopens your changes as unsaved: save to keep them. A take that was being recorded keeps
  everything recorded up to the crash.

### Changed

- Quitting, closing the window, File › Open, Open Recent and opening a project from the browser now ask whether to
  save unsaved changes first. A change made in a plugin's own window counts as an unsaved change.
- Recordings and renders made before a project's first save are moved into the project's media folder when you save
  it, instead of staying in a temporary folder the system may clear.

### Fixed

- File › Show Project in Finder did nothing on Windows and Linux. It now opens Explorer or the file manager, and the
  menus name the right one.
- Opening a project whose audio files moved now lists them in a Missing media dialog. Locate… finds them in a folder
  you pick (by name and length) and relinks them in one undo step.
- Voice input no longer risks crashing on older computers: the speech recogniser is built for a common processor
  baseline instead of the build machine's.
- Opening badly formed FLAC, MP3, WAV and Ogg files is safer (updated decoders).

## [0.3.1] - 2026-11-21

### Fixed

- AI apps connected to Device work more reliably. Asking for the built-in effects and instruments returns a short list
  first and the full settings only for the ones the app asks about, instead of one very large answer, and notes the
  app adds without a number are no longer refused as duplicates.

## [0.3.0] - 2026-11-21

### Added

- Tempo changes. A song can change tempo, in steps or smooth ramps: pick Song › Tempo in the master track's lane
  picker to draw them, the ruler marks each change, and the transport shows the tempo at the playhead. Tempo changes
  carry into MIDI file and Live set exports.
- Use your own AI app with Device. Turn on Settings › General › Let AI apps control Device and press Copy setup, and
  an AI app on this computer that supports MCP can read the open project and make edits, each one undoable. Device
  asks once per app before it may make changes.
- 85 ready-made chains (up from 27), ten or eleven in each folder. The FX folder is now called FX & Glitch.
- Timeline edit tools: the tool button in the timeline header switches between Selector, Marquee (select a time
  range across tracks) and Scissors (click to split). T toggles Scissors.
- Smart Fill: with the Smart Fill pill on, drag over empty space on a track to fill that range with a part from the
  pattern library, or record into it.
- Bounce Track in Place (clip menu › Bounce) renders a whole track through its effects into one audio clip.
- The Synth has 100 factory sounds in ten categories, including synth drums. Devices › Instruments opens the Synth
  into its categories, a click plays a sound in the preview bar, and dropping a sound adds the Synth with it.
- Effects in a chain have level meters between them and a + in front of each one to insert a device at that spot.
  Click an effect's header to select it (Shift or ⌘ for more): ⌘D duplicates, ⌘G groups into a new chain and ⌘⇧G
  unpacks a chain.
- Return tracks can send into later return tracks.
- Windows: ASIO drivers are listed in Settings › Audio, marked "(ASIO)", and play and record at the driver's own
  buffer sizes.
- Settings › Audio › Recording offset: nudge recordings from each input earlier or later, in milliseconds, if takes
  land slightly off the beat.
- Settings: search at the top of the sidebar finds any setting, every setting has an (i) with a one-line
  explanation, Settings › MIDI › Default instrument picks what new instrument tracks play, and Settings › Privacy
  has crash reports (on by default, nothing personal sent) and confirms that Device collects no usage data.
- Rename a project by clicking its name in the title bar; its folder and file are renamed to match.
- The assistant can keep your Anthropic API key in the system keychain, work with built-in effects and their
  settings, be asked about a clip from its menu or with ⌘K, and stretch to the full window height.
- The track header menu has Bounce, Automation, Copy and Paste effects and a grid of track colours; right-clicking an
  empty lane offers the track's actions.
- Exported Live sets can keep Compressor, Utility and Channel EQ as Live's own devices instead of rendering them
  (Export › Project › Effects › Convert to Live devices).
- **Report a bug** and **Share your feedback** (top right) now open a form that sends your report straight to the
  developer. Your email is optional and never shown publicly, and system info is only included if you leave it on.
- Device tells you when a new version is out. It checks once at launch and from Options › Check for Updates…, and a
  blue **Update available** pill at the top right shows the new version and what changed, with a link to download
  it. Only the app's version is sent; Settings › General › Check for updates at launch turns the check off.

### Changed

- The browser's empty Search and Library tabs are gone, and the toolbar button that shows it is now called Browser.
- Clicking a note in the piano roll plays it for its length (up to a second).
- Audio track headers have the input monitoring button, new tracks start on the default colours, and the piano
  roll's loop bar takes the clip's colour.
- Settings › Downloads says there is nothing to download yet instead of "Not available yet".

### Fixed

- Windows: the Buffer setting now works below 10 ms, so 64 to 256 samples give low latency instead of about 22 ms.
- Knobs in expanded device windows keep dragging instead of stopping after the first move.
- The timeline header's zoom sliders change the track height and zoom.
- The assistant no longer throws away good replies that name a colour or a setting in an unexpected way.

## [0.2.0] - 2026-11-18

### Added

- Linux: Device now plays and records without PipeWire. When no sound server runs, it goes straight through ALSA,
  which every Linux system has, and it starts even when PipeWire isn't installed. Settings › Audio also lists each
  sound card's ALSA devices, marked "(ALSA)", next to the PipeWire ones, for the lowest latency.
- Device chains can be saved and reused. The chain's name menu has Save, Save as…, Rename…, Unpack chain (keeps the
  effects, drops the chain) and Delete saved chain, and Chains › swaps the chain for another one.
- 27 ready-made chains in eight folders (Vocals, Drums, Bass, Guitar, Keys & Synths, Pads & Textures, FX and
  Mix & Master), each with its main controls on macros. Find them, and your saved chains, under Browser › Devices ›
  Chains and Add device › Chains.
- Markers (the labelled ranges on the ruler) have a full right-click menu: Cut, Copy, Paste, Color, and Insert ›
  Marker before / Marker after. ⌘X, ⌘C and ⌘V work on the selected marker. New markers are named "Marker 1",
  "Marker 2" and so on.
- Settings › General › Projects folder: choose where your projects are saved. Save starts there, and the browser
  lists the projects in it.
- Settings › General › Sections move clips: when on, moving a marker moves the clips and automation in it,
  resizing, inserting or deleting a marker moves everything after it, and duplicating or pasting a marker copies its
  clips too. Each edit is one undo step.

### Changed

- Projects has its own tab at the top of the browser, next to Devices and Files, with its own search. The Files tab
  now only shows your folders.

### Fixed

- Windows: Device now draws with Direct3D 12, and only falls back to Vulkan on a PC without it. This is aimed at a
  report of every label and the timeline showing blank on one PC, with only shapes and icons drawn.
- Importing MP3, FLAC and Ogg Vorbis files uses newer decoders with fixes for damaged or unusual files: a crash when
  seeking some FLAC files, MP3 tag-reading errors, and several overflow and memory fixes for Ogg Vorbis.
- Tempo-synced effects, instruments and plugins (LFO, Trance Gate, Echo, Delay, Grains and others) run at the song
  tempo in time signatures such as 6/8 and 2/2, and in exports and bounces, instead of the wrong speed.
- Exports (mixdown, stems and Live sets) line up with the timeline when a device adds latency, such as the Limiter,
  instead of starting late and cutting off the end.
- Consolidate and Bounce work while the master is muted, instead of replacing the clips with silence.
- Bounce keeps the source track's sends and group, and no longer fails because a file is missing on another track.
- Splitting a looping audio or MIDI clip keeps what it plays; splitting a very short clip no longer crashes.
- Undoing a track deletion brings the track back exactly as it was.
- No more crashes when folding a group with automation shown, or when dragging the edges of very short clips.
- Projects with damaged or hand-edited values (a time signature of 0, a missing number, an invalid note) open and play
  instead of crashing, staying silent or refusing to load. Media paths survive moving a project saved through a
  folder path with `..` or a symlink.
- Very long recordings are kept: a take that reaches the file size limit is saved up to that point, and takes over
  2 GB load again. The status line says when a take was cut short.
- A project file holding two copies of a track (for example after merging two versions) opens with each copy
  editable on its own.

## [0.1.0] - 2026-11-16

The first release of Device: a pre-alpha for trying it out and reporting what breaks. Packages for macOS (Apple
silicon and Intel), Windows and Linux are attached below. The macOS app is not notarised yet and the Windows packages
are not signed, so your system asks you to confirm the first launch.

### Added

- Timeline with audio and MIDI clips, fades, looping, a metronome, and tempo, time signature and key in the transport.
- Piano roll with a velocity lane, quantize, transpose and humanize.
- Audio recording with measured latency compensation, count-in and loop takes; MIDI keyboard input and recording.
- Mixer with sends, return tracks, group tracks, and a channel strip trim, width and mono switch.
- Built-in instruments (synth, sampler, drum rack, pad sampler) and 20 built-in effects, an LFO and Chains.
- AU, VST3 and CLAP plugin hosting with an out-of-process scanner and delay compensation.
- Automation for every device control and the channel strip.
- Export to WAV or MP3 (mix or stems, whole song or loop) and to an Ableton Live set with return tracks and sends.
- Undo and redo for every edit, and an optional assistant panel that uses your own Anthropic API key.
- The app icon on macOS, Windows and Linux.
- Browser drag and drop: while you drag a sample or MIDI clip over the arrangement, a clip preview shows where it
  will land, and it lands there (it used to land to the right of the pointer). Drop a sample on a track, below the tracks for a new audio track, or on a Sampler or
  Pad Sampler to load it. Drop an instrument on an instrument track to swap its instrument, or below the tracks
  for a new instrument track; double-clicking an instrument with no instrument track selected adds one.
- The window button shows on every built-in effect with an expanded window, the LFO included, and no longer on cards without one.
- Expanded windows for Auto Filter, Channel EQ and Character EQ, with a large display, a live analyser (Pre, Post or
  Off, and Hold view), In and Out meters and every control laid out in rows, including Character EQ's band Drive.
- Expanded windows for Tremolo, Auto-Panner, Chorus, Flanger, Phaser and Ring Mod: a large plot of the effect's
  motion or frequency response with a time or frequency axis, units and a legend, which you can drag to set its
  rate and depth (or feedback or bias), In and Out meters, and every control on one row.
- An expanded window for Character Mod: the circuit's motion in its own unit (delay, sweep, gain or pan) with the
  band it travels and a legend, the circuit and LFO controls on one card, and a rack card with Input, the circuit's
  artifacts, Depth-M and Depth-S, Seed (click for the next take), Mono and Output.
- Expanded windows for Compressor, Limiter, Gate and Glue Compressor: the last 1, 4 or 10 seconds of input, output and
  gain reduction (Hold view freezes it) under a threshold or ceiling line you can drag, a transfer curve with the live
  operating point beside the main controls, In and Out meters and every control laid out in rows.
- Expanded windows for Character Compressor (the model pills in the header, a main card that follows the model, and a
  rack card with Detector, Sidechain and Level sections) and Mastering Limiter (its style pills, a short-term loudness
  lane against a Streaming, Broadcast or Hot target with Loudness Reset, and ceiling and threshold lines you can drag).
  Mastering Limiter's ceiling reads in dBTP while True Peak is on.
- Expanded windows for Transient Shaper (a scope of the output with the gain it applied, and a picture of a model hit
  whose two handles set Attack, Sustain and their times) and Multiband Compressor (the three bands on a frequency axis
  with each band's level, gain, threshold and up threshold, crossovers you can drag, and a rack card for the selected
  band with its transfer curve).
- Expanded windows for Delay (its echo train or repeat EQ across the display, the Link, Sync, Hold view, View, Dry and
  Mode controls in the header, and a card whose band column edits the repeat-EQ band picked in its Band menu) and Reverb
  (a 1200 pt window with the tail picture across the display, a Filter range whose two handles set Low Cut and High Cut,
  and the shimmer controls lit in Shimmer mode).
- An expanded window for Echo: the machine's tape strip with its erase, record and playback heads (lit while they
  play), the tail across the display, a main card with the spacing, transport, width, mix and a Throw pill that sends
  while held, and a rack that shows the tail filters and ducking, or the machine's character behind the Character latch.
- Expanded windows for Distortion, Tape Saturation and Soft Clipper (the static transfer on a 48 dB square with the
  gain or clipping it applies lit against unity, two cycles of a full-scale sine through the device, and every control
  in one card) and Bit Crusher (one crushed cycle across the display under its held rate and number of levels).
- Expanded windows for Utility (its controls on three cards, the meters down the face) and Stereo Widener (the stereo
  field over frequency above a correlation lane that plots the input and output correlation of the last six seconds).
  The engine measures a built-in device's stereo correlation while its window is open (`se_builtin_correlation`).
- An expanded window for Tuner: the card's tuner at twice its size across the display, with its input meter.
- An expanded window for Spectrum with three views: 2D (the spectrum, its peak hold and the slope guide on a dB
  ladder), 3D (a waterfall of the last 32 to 256 frames) and Split (the spectrum over a spectrogram), with Hold view,
  Reset, History and Color in its top bar and every analyser setting in one card. Curve drawing in every expanded
  window is about three times cheaper (coordinates are written without the float formatter).
- An expanded window for Trance Gate: the step ring (step count, rate) and the pattern track on a panel down the
  left, the envelope with its draggable handles across the display, and a card with Attack, Decay, Sustain,
  Release, Swing and Mix. The ring and envelope are the card's, drawn and hit tested in the window's geometry.
- Expanded windows for the restoration devices: De-Clipper (its transfer held at the threshold on a 48 dB square
  beside two cycles of a sine through it, with the Reduction lit against unity) and De-Esser, De-Hummer and De-Noiser
  (the card's graph at full size with its handles, over a dB ladder and frequency axis, captioned and with a legend),
  each with one card of every control.
- Expanded windows for the pitch devices: Pitch Shifter (the interval field with the In and Out notes against an A4
  reference, the semitone axis, the formant strip and a legend), Grains (the buffer with Position and Spray readouts,
  a pitch axis and a time axis, Cloud / Rhythm and Freeze in the header, and two cards of controls that follow the
  mode) and Pitch Corrector (the correction trace over cent rules labelled from +100 to −100, with Follow, Key,
  Scale, Speed, Retune Speed, Humanize and Mix below).
- An expanded window for Shaper: the lane tabs over the display, the Shape, Band and Trigger strip on its caption row
  and the curve editor across the rest of it (points, bends and the lane's own pills edited in place), with the
  lane's Rate and Depth, the trigger's Threshold, Mix and Output below. The editor is the card's, drawn and hit
  tested in the window's geometry.
- An expanded window for LFO: two cycles of the wave across the window with phase quarters, the live position
  dotted and the same Rate / Depth drag as the card, captioned with the shape and the cycle length, over Shape,
  Timebase, Rate, Phase and Depth.
