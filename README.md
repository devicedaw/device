<!-- Keep this README current: see "Keeping this README up to date" under Development. -->

<div align="center">

<h1><img alt="Device DAW. Your studio. No subscription. Record, write, arrange and mix whole songs in one focused workspace, for macOS, Windows and Linux, hosting AU, VST3 and CLAP, with 52 built-in devices." src="docs/assets/art/hero.png" width="100%"></h1>

<p>
  <a href="https://github.com/devicedaw/device/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/devicedaw/device/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/devicedaw/device/actions/workflows/perf.yml"><img alt="Performance" src="https://github.com/devicedaw/device/actions/workflows/perf.yml/badge.svg?branch=main"></a>
  <img alt="Status: pre-alpha" src="https://img.shields.io/badge/status-pre--alpha-e0a84b?style=flat-square">
  <img alt="Platforms: macOS, Windows, Linux" src="https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-4b8be0?style=flat-square">
  <img alt="Engine: C++23" src="https://img.shields.io/badge/engine-C%2B%2B23-6e6e6e?style=flat-square">
  <img alt="App: Rust 2024" src="https://img.shields.io/badge/app-Rust%202024-b7410e?style=flat-square">
  <a href="LICENSE"><img alt="License: AGPL-3.0-or-later" src="https://img.shields.io/badge/license-AGPL--3.0--or--later-4b8be0?style=flat-square"></a>
</p>

<p>
  <a href="https://devicedaw.github.io/"><b>Website</b></a> ·
  <a href="#build-from-source"><b>Build</b></a> ·
  <a href="docs/architecture.md"><b>Architecture</b></a> ·
  <a href="docs/devices.md"><b>Devices</b></a> ·
  <a href="PROGRESS.md"><b>Progress</b></a>
</p>

</div>

---

## What is Device DAW?

Device DAW is a free, open-source digital audio workstation for macOS, Windows and Linux. You record or import audio,
write parts in the piano roll, warp samples, shape sounds with 51 built-in instruments and effects or your own AU, VST3
and CLAP plugins, automate anything, and mix in the mixer. Listen to a short demo track rendered directly in Device DAW
on the [website](https://devicedaw.github.io/#listen).

### Why Device DAW?

- **Focused single-window workflow.** Everything stays in one layout — timeline, piano roll, device chain and mixer —
  without nested dialogs or clutter getting between an idea and a finished track.
- **Complete from the first launch.** Ships with 51 built-in instruments and effects, 100 Synth presets and 85
  ready-made effect chains, alongside crash-isolated AU, VST3 and CLAP plugin hosting and automatic delay compensation.
- **Fast arrangement and optional assistance.** Fill gaps with Smart Fill, use built-in Teach/Assist guidance or connect
  your own AI app over MCP (all optional, with zero account or telemetry).
- **Open source and never locked in.** Licensed under AGPL-3.0-or-later with no subscription or paid tier; export
  WAV/MP3 mixes and stems, MIDI, or a complete Ableton Live set with returns, sends and converted devices.

Device DAW is a spiritual successor to Splice Create. Its layout and workflow are heavily inspired by it. Device DAW is
an independent project and isn't affiliated with or endorsed by Splice.

Under the hood, the audio engine is written in C++23 and never allocates or locks on the audio thread; the interface is
written in Rust with Slint, and the timeline, waveforms, piano roll and meters are drawn on the GPU with wgpu.

> [!WARNING]
> **Device DAW is pre-alpha.** The latest release, [0.5.3](https://github.com/devicedaw/device/releases/latest), is out to try, but features are missing and the project format may still
> change. macOS is the platform it's developed and tested on every day. Windows audio has been checked on one PC's
> built-in sound card; Linux audio has never run on a physical sound card (it runs real PipeWire and ALSA streams in CI). Keep copies of anything you care about.

## Features

- **Timeline.** Double-click an empty spot on an instrument track to make a MIDI clip there (or right-click it, or
  use Create › MIDI Clip), import audio, move and trim clips, loop a range, and play against a metronome.
  Drag along an empty stretch of a track to fill it with a part from the pattern library (or describe one for the
  assistant to write), or to record those bars, once or round and round. With Smart Fill on, a click on an empty bar does the same.
  A clip moves by its title. Drag over its body, across tracks if you like, to mark a stretch of time, then delete, cut,
  copy, paste, duplicate, split or loop it with the usual keys. A click there puts the playhead at that spot.
  A clip put over others replaces what it covers of them; an audio clip with a fade crosses over with its neighbour instead.
  ⌘-click or ⇧-click track headers to select several and edit them together.
  Right-click a track header to rename, recolour, delete, group, bounce in place or duplicate the track (with or without
  its clips), show its automation, or add an audio, instrument, Sampler, Drum or return track right below it; the same
  rows end the menu of an empty lane, which starts with Open <instrument> and Insert empty MIDI clip. Drag headers up
  and down to reorder the tracks. Shift-click clips, or drag a box from empty lane space over them, to select
  several and move, duplicate, copy, paste, disable or delete them together. Drag the square handles at an audio
  clip's top corners to fade it in and out, and the diamond on a fade to bend it; double-click a handle to remove its fade. Set the tempo in the
  transport bar by dragging, typing or tapping it, and pick the time signature and the project's key there too.
  For a song that changes tempo, pick Song › Tempo on the master row's lane: click the line to add a tempo change,
  drag it, and right-click a point to ramp smoothly to the next one. The ruler marks every change, and the transport
  bar shows and edits the tempo at the playhead. Exports, MIDI files and Live sets carry the tempo changes.
  The button beside **Add track** shows a Tempo row and a Chords row above the tracks: double-click the tempo line to
  add a change, double-click the Chords row to write a chord by its symbol or in the chord editor, and right-click it to
  read the chords from your MIDI clips. The chords follow a change of key. An audio clip's menu reads chords too, and
  **Transcribe to new track** there writes down every note it hears in a recording, for another instrument to play.
  A new key for a project with MIDI clips offers to transpose them with it.
  Markers label the parts of a song on the ruler; right-click one to cut, copy, paste, colour or rename it, or to insert
  a marker before or after it. Turn on Settings › General › Sections move clips and moving, resizing, copying or
  deleting a marker takes its clips and automation with it.
  Copy, move or delete a clip with automation under it and Device asks whether the automation goes along; Settings ›
  General › Automation makes it always or never.
  Press W to fit the song (or the selected clips) to the width of the timeline, and H to fit every track into its height
  (again to go back);
  the two zoom sliders in the timeline header set the zoom and the track height directly (double-click resets them).
  The tool button in the timeline header picks the Selector, the Marquee tool (marks time anywhere, also from a title or an
  empty lane) or Scissors (T toggles them; click a clip to cut it at the pointer).
  Waveforms, clips and the playhead are drawn on the GPU, so the timeline stays at 60 fps with thousands of clips.
  Shortcuts cover the common moves: ⇧⌘T adds an instrument track, ⌘R reverses the selected clips, ⌘A selects every clip, ⌘L loops the selected
  clips or marker (again to stop looping), ⌘D duplicates the selected clips or marker. Click an effect's header to select it (⇧ or ⌘ for more);
  ⌘C, ⌘X, ⌘V, ⌘D and Delete work on the selected effects, ⌘G puts them in a new chain and ⌘⇧G unpacks a selected chain.
  Rest the pointer on a button to see what it does and its key. Settings › Shortcuts lists them all by section; click
  one's keys to record new ones, search by name or key, and reset to the defaults at any time. Its Preset menu swaps in
  the keys of Ableton Live, Logic Pro, GarageBand, FL Studio, Fender Studio Pro, Bitwig, Pro Tools or BandLab. ↑/↓ select the track above
  or below, ⇧↑/⇧↓ (⌘⇧ for an octave) transpose the selected MIDI clips, U folds the selected tracks to one line (their right-click
  menu has Reset track height), A shows automation, I
  monitors the selected track's input and ⌘⌥M shows the mixer (again to shut the panel). In the piano roll, ⌘↑/⌘↓ (⌥ for 10) change the
  selected notes' velocity. ←/→ move the selected notes or clips a grid step, ⇧ a bar and ⌘ a hair off the grid; 0 or
  M mutes them (M a selected track). With the mixer open ←/→ step through its strips, ⇧Tab switches between the clip
  editor and the devices, O is the metronome, ⌘⌥P opens the instrument plugin's window and ⌘=/⌘-/⌘0 zoom the interface.
  To mix DAWs, hover a shortcut and click ⇄: it lists that shortcut in every preset, and picking one takes its keys.
  Moving clips to the track above or below and gluing notes have no key until you record one.
  The mouse works with modifiers too: ⌥-drag copies clips (below the last track onto a new track with the same
  instrument and effects), ⇧-drag on a clip's right edge time-stretches it, the
  top-right corner loops it, ⌥ + scroll sizes the track rows, a double-click deletes a note, and on knobs ⇧-drag
  fine-tunes and ⌥-click resets. Settings › Shortcuts lists them under Mouse & modifiers. Search settings, at the
  top of the Settings sidebar, finds any setting by name or by what it's for (⌘F), and hovering the (i) after a
  setting's name says in one sentence what it does. Settings › Downloads has what is optional: speech
  recognition and the stem splitter.
  Settings › General › Appearance switches between the dark and the light theme; track colours, meters and
  waveforms look the same in both.
- **Piano roll.** Draw, move and resize notes, then quantize, transpose or humanize them. Clicking, drawing or dragging a
  note, or clicking a key, plays it through the track's instrument for its length (up to a second). The lane under the
  notes edits velocities, or the mod wheel, pitch bend, sustain, aftertouch or expression the clip plays: pick one by its
  name. Swing in the footer plays every second step late without moving the notes you wrote.
- **Patterns.** Fill a MIDI clip with chords, a bassline, a lead or an arp from the clip's Patterns tab. Pick a type and genre, bend
  the result with eight controls (density, range, offbeat and more), or describe it in a few words. The Shape tab then
  changes the chosen pattern without touching your notes. ↑ and ↓ play one after another, and Keep makes one the clip's own.
- **Warping audio.** Turn Warp on in the audio clip editor and the clip follows the song's tempo; pick its speed,
  original tempo and stretch mode in the toolbar, and its pitch in semitones and cents in the footer. Warp markers sit
  under the clip's handles, one at each end to start with: double-click the marker row to add one (it lands on a transient under the pointer), drag one to stretch
  the audio either side (⇧ slides the audio under it instead), press a transient tick and drag to pin it, and
  double-click or right-click a marker to remove it. A transient detected in the wrong place can be dragged to the
  right one in the waveform, and double-clicking there adds or removes one. Hovering a transient shows a grey
  ghost marker, and right-clicking the waveform or the marker row offers Insert Transient and Delete Transient.
- **Remove silence.** In an audio clip's menu: cuts out the pauses and leaves the parts you can hear where they play.
- **Printing clips.** Consolidate joins clips into one, Bounce to new track (⌘B, or Resample in the clip menu and the
  audio clip editor) renders a clip through its track's devices onto a new track, Bounce track in place prints a whole
  track to one audio clip and turns it into an audio track (its devices kept, switched off), and Export audio saves one clip as a
  WAV. Renders run in the background while you keep working, and each is one undo step. Export MIDI saves a MIDI clip as
  a standard MIDI file, and Send to Sampler puts an audio clip on a new track, played by a Sampler.
- **Stems.** Split into stems in an audio clip's menu takes a mix apart into drums, bass, vocals and everything else, each on
  a track of its own. It runs on your computer; download the stem splitter once in Settings › Downloads (84 MB).
- **Recording.** Arm tracks (with several selected, R arms them all), pick inputs, monitor, and record takes that land where you played them: latency
  compensation is measured with an acoustic loopback test, not guessed, and an interface that reports its latency
  wrongly gets a recording offset of its own in Settings › Audio, which also sets the sample rate. The chevron beside the record button sets a one- or
  two-bar count-in: the click plays from that far back and the take starts where you pressed record. Record with the
  loop on and every pass becomes a take of one clip, with a lane for each under it: drag over a
  lane to use that take there and build one performance, with crossfades made for you.
- **MIDI input.** Plug in a MIDI keyboard and select an instrument track to play it, arm (R) or monitor (I) several, and record
  what you play into MIDI clips, looped passes included. Notes played over a clip join it, or replace what was there:
  then every round of a loop is a take in a lane of its own, as for audio.
  A beat played on a Drum Rack becomes a step pattern.
  Core MIDI, Windows MIDI and the ALSA sequencer. An Arpeggiator in front of the instrument turns the chords you hold or
  write into patterns, in the song's key if you like. Follow turns any keys into chords, melodies and bass lines that fit
  the chords of the song, and writes them into clips when you want to edit them.
- **Mixer.** Faders, pan, mute, solo and stereo meters with peak hold, and every track's effects on its strip, where you
  switch, open, add and copy them. Select several tracks and their faders and pans move together; double-click a level to
  type one. The master has its own effects, trim, pan and mute: select it like a track. Each track's channel strip adds
  a trim (±24 dB), a stereo width knob (0 to 200 %) and a mono switch. Return
  tracks share one effect between many tracks: every track has a send knob for each return, pre- or post-fader, and
  delay compensation keeps the direct and the returned signal aligned. Group tracks (⌘G) play their tracks, and other
  groups, through one set of effects and one fader, and fold away to a single row that sums up their clips. Drag track
  headers into a group or out of it. Their tracks sit indented under the group, and the mixer marks them with the
  group's colour. A group sends into return tracks like any other track, and a return sends into the returns after it,
  so a delay can echo into a reverb.
- **Instruments.** A subtractive/FM synth, a sampler, a drum rack and a pad sampler, all built in.
  Settings › MIDI › Default instrument picks what a new instrument track (⇧⌘T) plays: any of them, or an
  instrument plugin.
- **Effects.** 44 built-in effects, from compression and saturation to modulation and audio restoration.
- **Device chain.** A level meter after every device shows what it puts out, and the + between two devices
  inserts another one right there. Its menu, which a device's name and the mixer's effect pills open too, finds any effect
  as you type, and has your recent effects and every category. Right-click a device to replace, copy or remove it, and
  drag it onto another track to put a copy there.
- **Modulation and chains.** An LFO and an Envelope Follower that move any device parameter, and Chains that group effects under eight
  macros. Save a chain to reuse it in any project, or start from one of 85 ready-made chains for vocals, drums, bass,
  guitar, keys and synths, pads and textures, FX and glitch, and mix and master.
- **Plugins.** Hosts AU (macOS), VST3 and CLAP plugins. Plugins are scanned in a separate process, so a crashing plugin
  is blocklisted instead of taking the app down, and their editors open in their own windows. Besides the standard
  plugin folders, Settings › Plugins scans any folders you add. Multi-output instruments (drum kits, samplers) can send
  each output to its own audio track: pick it in the track's **In** menu, or choose **Create Tracks for Outputs** in
  the instrument menu.
- **Delay compensation.** Plugin latency is compensated across every track, the metronome, recording and export, and
  can be switched off.
- **Automation.** Right-click any device control, the channel's volume, pan, mute, trim, width or mono, or a device's
  power switch and choose Automate. Draw lanes with points, curves or freehand, or record your moves with
  touch-write. Lanes read in the parameter's own units (Hz, dB, ms, choice names, On/Off), and mute, mono and device
  on/off lanes switch exactly on their points. Expand a track to show more lanes under it: + adds one for the next
  parameter, × closes one (its automation stays), and right-clicking a lane deletes its automation.
- **Export.** Mix down the arrangement, or export stems of each track, the selected ones, a group or a return, as 16- or 24-bit
  WAV or as MP3 from 128 to 320 kbps, at 44.1 or 48 kHz. Pick the whole project, a marker's section, some bars or the loop region
  (an exact-length file that loops seamlessly). Or export the project as an Ableton Live set that keeps its return tracks and
  sends. With Effects set to Convert to Live devices, a track's Compressor, Utility and Channel EQ become Live devices with the
  same settings.
- **Undo for everything.** Every edit is a validated, invertible command, so undo and redo cover the whole project.
- **Assistant.** An optional side panel that can show you how things are done (Point) or make edits for you (Assist), each
  turn as one undo step. It knows each track's devices, sends and lanes and the song's sections, and can add built-in
  effects and instruments, set their parameters, load samples into the Sampler and Drum Rack, and place audio clips. It
  also plays, records, saves and opens the export window when you ask. An answer that explains something has a Show me
  how button, and one that shows something has Do it for me. Point leads you through its steps one control at a time, and
  can teach something with several parts as a lesson; four short lessons come with Device. Stop it at any time; messages sent while it works wait
  their turn, and the chat is kept with the project. Ask in a clip's menu (or ⌘K with a
  clip selected) opens it about that clip, and its header button stretches it to the full window height, beside a
  narrower bottom panel. It uses your own Anthropic API key, pasted into the panel once and kept in the system keychain.
  A Getting started card at the top of the panel walks a new user through four steps (find a sound, drag it in, draw
  notes on an instrument track, play and export), each with a tip pointing at the right part of the window.
  With Settings › General › Let the assistant listen to audio on, each message also says what the selection sounds like
  (loudness, peak, tone by band, a key and tempo guess), measured on your computer; the audio itself is never sent.
  You can also talk to it: download Speech recognition once in Settings › Downloads (82 MB), then click the mic or
  press Control-Option (Ctrl-Alt on Windows and Linux) and speak. Your speech becomes text on your computer, in about
  100 languages, and goes into the message box (or straight to the assistant with Auto-send).
- **Use your own AI app.** Turn on Settings › General › Let AI apps control Device and press Copy setup, and an AI app
  that supports MCP on this computer (Claude Desktop, Claude Code, Cursor and others) can read the open project and edit
  it: tracks, MIDI clips and notes, built-in effects and instruments and their settings, tempo, undo and play. Device
  asks once before each app may make changes, and each request is one undo step (AI App Edit). No API key is needed.

### A closer look

<p align="center"><img alt="Timeline: arrange, record and automate. Clips, waveforms and automation lanes are drawn on the GPU, so the timeline stays at 60 fps with thousands of clips. Shown: automation lanes for track volume, pan and a synth's cutoff over an audio track, an instrument track and the master." src="docs/assets/art/feature-timeline.png" width="100%"></p>

<p align="center"><img alt="Instruments: four instruments, built in. A synth, a sampler, a drum rack and a pad sampler, each one declarative definition that automation, presets, undo and saving all derive from. Shown: the Synth's two oscillators with their waveform displays." src="docs/assets/art/feature-instruments.png" width="100%"></p>

<p align="center"><img alt="Effects: from compression to restoration. Dynamics, EQ, saturation, modulation, delay, reverb, pitch and repair tools, plus your own AU, VST3 and CLAP plugins. Shown: Pitch Corrector, Tuner and Spectrum side by side in a track's device chain." src="docs/assets/art/feature-effects.png" width="100%"></p>

<p align="center"><img alt="Modulation: make anything move. An LFO that drives any device parameter, Chains that put a group of effects under eight macros, and automation for the rest. Shown: an LFO in sync mode driving a Compressor parameter." src="docs/assets/art/feature-modulation.png" width="100%"></p>

<sub>The app's views are rendered by the app itself (<code>device-studio --screenshot</code>) on Linux with a software GPU, then
framed by <code>tools/art/render.mjs</code>.</sub>

### Built-in devices

Device comes with 52 devices of its own. Each one is a single declarative definition (parameters, panel layout and
factory presets) that the model, undo, saving, automation, engine and panel all derive from, with a C++ DSP kernel
behind it. Every effect also opens in a large window: its picture at full size with live levels and an axis, modes and the
sidechain in the header, and every control on one or two cards below. Dynamics windows scroll the last 1, 4 or 10 seconds
of input, output and gain reduction, the EQs show a live analyser, Echo its tape as a loop, Spectrum a 3D waterfall. The
instruments and the Rack keep everything in their card. The Synth comes with
100 factory sounds in ten categories (bass, keys, plucks, leads, pads, brass, motion, textures, effects and drums);
Devices › Instruments opens the Synth into those categories; clicking a sound plays a note with it in the preview
bar, and dropping it adds the Synth with that sound.
[docs/devices.md](docs/devices.md) explains how they work and how to add one.

| Kind | Devices |
|---|---|
| Instruments | Synth, Sampler, Drum Rack, Pad Sampler |
| MIDI effects | Arpeggiator, Follow |
| Dynamics and utility | Compressor, Character Compressor, Multiband Compressor, Glue Compressor, Limiter, Mastering Limiter, Gate, Ducker, Carve, Transient Shaper, Utility, Stereo Widener |
| EQ and filter | Channel EQ, Character EQ, Depth EQ, Auto Filter |
| Saturation | Distortion, Tape Saturation, Soft Clipper, Bit Crusher |
| Modulation | Chorus, Flanger, Phaser, Tremolo, Auto-Panner, Ring Mod, Character Mod, Trance Gate, Shaper |
| Time and space | Delay, Echo, Reverb, Grains, Weave |
| Restoration | De-Noiser, De-Hummer, De-Clipper, De-Esser |
| Pitch and analysis | Pitch Shifter, Voice Shifter, Pitch Corrector, Tuner, Spectrum |
| Modulators and containers | LFO, Envelope Follower, Chain |

### Project files

A project is a `Name.dsproj/` folder holding a versioned JSON document, so it diffs cleanly and is easy to keep in
version control. Plugin state is saved inside it. Audio files stay where they are: the project references each one by a
path relative to the project (when both are on the same drive) and by its absolute path. To move a project, move its
media with it and keep the same layout around the project folder, or leave the media at its original absolute path
(always the case for media on another Windows drive). If files are missing when a project opens, the Missing media
dialog lists them: Locate… searches a folder you pick, and the folders inside it, for files with the same name and length,
and relinks them in one undo step. File › Collect All and Save copies every audio file the project uses into the
project folder, so the folder alone is a complete backup and opens on any computer. The format is versioned, but it isn't frozen until the first release.
A project with tempo changes is saved in a newer version of the format, which 0.2.x builds refuse to open rather than
play at one tempo; projects without them stay readable by 0.2.x.
Settings › Files & projects picks the projects folder and what happens when you import several files (a track each, or one
after the other on one track), add clips to a folded group, or import a loop (it follows the project's tempo).
File › Save as Template… keeps a project, with its audio, as a template. Projects › Templates in the browser starts new
projects from it.

Click the project name in the title bar to rename it: a saved project's folder is renamed on disk; an unsaved one
keeps the name for its first save.

While a project has unsaved changes, Device writes a backup of it every 2 minutes to an `Autosave` folder beside its
preferences (never into the project folder). If Device or a plugin crashes, the next launch asks whether to restore the
backup, as unsaved changes to the same project, or to open the project as it was last saved. Quit without answering and it
asks again. A backup that can't be opened stays in that folder. A take that was being recorded
when it crashed keeps everything that reached the disk, and the status line says where it is.

## Under the hood

<p align="center"><img alt="The Rust app sends validated commands to the Rust core, which hands the C++23 engine an immutable snapshot over a C ABI. 128 audio tracks render a 256-frame block in about 12 microseconds, 0.2% of the 5.3 ms deadline." src="docs/assets/art/architecture.png" width="100%"></p>

<details>
<summary>The same layers as text</summary>

```
 Rust app (Slint shell + wgpu surfaces)      crates/dstudio-app
        │  validated commands       ▲ change notifications
        ▼                           │
 Rust core (model, undo, save)               crates/dstudio-core
        │  immutable session snapshot over a C ABI
        ▼
 C++23 real-time engine                      engine/
   Core Audio · WASAPI · PipeWire · ALSA     AU · VST3 · CLAP hosting
```

</details>

- **The UI holds no state of its own.** It renders from the document and the engine's readouts, and every change goes
  through a command, which is what makes undo, saving and the assistant all work the same way.
- **The audio thread never waits.** The engine gets a new immutable snapshot for each edit and swaps it in without
  locks, and old graphs are freed off the audio thread.
- **It's measured.** On an Apple silicon Mac, 128 audio tracks with 4 clips each render a 256-frame block in about
  12 µs, around 0.2% of the 5.3 ms deadline. The benchmark section of the [engine README](engine/README.md)
  has the full numbers, including MIDI, plugins and delay compensation.

Read [docs/architecture.md](docs/architecture.md) for the full specification and [docs/adr/](docs/adr/) for the
decisions behind rendering, recording, plugins, delay compensation and automation.

## Status

✅ works · 🚧 partly works · ⏳ not started

| Area | Status | Still missing |
|---|:---:|---|
| Timeline and audio clips | ✅ | |
| Piano roll and MIDI | ✅ | |
| Built-in instruments | ✅ | |
| Built-in effects | ✅ | More devices are planned |
| Plugin hosting | ✅ | Linux editor windows use X11 (XWayland on Wayland desktops) |
| Recording | ✅ | |
| Mixer | ✅ | |
| Automation | ✅ | |
| Delay compensation | ✅ | |
| Export | ✅ | |
| Tempo changes | ✅ | |
| Chord track | ✅ | Reads chords from MIDI and audio clips |
| Audio to MIDI | ✅ | Transcribe to new track; pitched sounds, not drums |
| Stem splitting | ✅ | Drums, bass, melodic and vocals; on the processor, not the graphics card |
| Assistant | ✅ | Passes a live test against the Anthropic API (tracks, MIDI, built-in effects and their settings, tempo and volume, Point mode); needs your own Anthropic API key |
| AI apps (MCP) | ✅ | Claude Code on macOS wrote a bassline, added a Reverb and set the tempo through it in one undo step; not yet tried in Claude Desktop or Cursor. ChatGPT can't connect (it only supports MCP servers on the internet) |
| Windows and Linux audio | 🚧 | Windows: playback, recording, buffer sizes down to 128 samples and switching outputs checked on one PC's built-in sound card (WASAPI shared mode); ASIO drivers play and record, checked with FlexASIO only (no hardware ASIO driver yet); no exclusive mode. Linux plays through PipeWire or straight through ALSA in CI on a headless PipeWire server, but has not run on a physical sound card |
| Releases and branding | 🚧 | 0.5.3 is released ([CHANGELOG.md](CHANGELOG.md)); the macOS app is signed and notarised, the Windows packages are not signed yet |

[PROGRESS.md](PROGRESS.md) has the dated, round-by-round log. Everything still to build, in priority order, is in the
[song-ready roadmap](specs/025-song-ready-roadmap/spec.md) (the earlier
[parity roadmap](specs/010-parity-roadmap/spec.md) is done apart from G27).

## Get Device

| System | You need | Audio | Plugins |
|---|---|---|---|
| macOS | Apple silicon | Core Audio | AU, VST3, CLAP |
| Windows | Windows x64 | WASAPI (shared mode), ASIO | VST3, CLAP |
| Linux | x64, X11 or Wayland | PipeWire or ALSA (no sound server needed) | VST3, CLAP |

Every change is built and tested on all three systems in CI, on hosted runners without audio hardware. The Linux
job runs a headless PipeWire server, so playback and recording go through real PipeWire streams there, and
through ALSA PCMs routed into it. Real audio
hardware is tested by hand on a Mac and on a Windows PC.

### Download

Download the latest release from the [releases page](https://github.com/devicedaw/device/releases/latest):

| System | Package |
|---|---|
| macOS (Apple silicon and Intel) | `Device-<version>-macos-universal.dmg` |
| Windows x64 | `Device-<version>-windows-x64-setup.exe` (installer) or `-windows-x64.zip` (portable) |
| Linux x86_64 / aarch64 | `Device-<version>-linux-x86_64.tar.gz` / `-linux-aarch64.tar.gz` |
| Linux x86_64 (Flatpak) | `Device-<version>-linux-x86_64.flatpak` |

The macOS app is signed and notarised (from 0.3.0), so it opens like any other app. The Windows packages are not signed yet, so SmartScreen asks you to confirm
the first run (More info › Run anyway). `SHA256SUMS.txt` on the release lists every package's checksum; see
[Release packages](docs/building.md#release-packages) for how the packages are made.

On Linux, the Flatpak installs from your software centre (open the file) or with
`flatpak install --user Device-<version>-linux-x86_64.flatpak`, and brings the Freedesktop runtime it needs from
Flathub. It finds plugins in `~/.vst3` and `~/.clap`, in the system's `/usr/lib/vst3` and `/usr/lib/clap`, and
plugins packaged for Flathub. It is updated by your software centre, so it doesn't check for updates itself.

Device looks for a newer release once at launch and from Options › Check for Updates…. When there is one, a blue
**Update available** pill appears at the top right; it shows what changed and opens the release page to download it.
The check sends only the app's version, and Settings › General › Check for updates at launch turns it off.

### Build from source

You need [Rust](https://rustup.rs/) 1.90 or newer, CMake 3.25 or newer, Ninja, and a C++23 compiler (Apple clang,
Visual Studio 2022 or GCC 13). The first build downloads the CLAP headers and the VST3 SDK.
On Linux, install the packages listed in the [build guide](docs/building.md#linux) first.

```sh
git clone https://github.com/devicedaw/device.git
cd device
cargo run --release -p dstudio-app -- --demo
```

`cargo` builds the engine too, so that's all it takes. `--demo` opens the app with a small demo project; leave it out
to start empty. Use release builds: debug builds abort at exit.

[docs/building.md](docs/building.md) has the packages for each system, the Windows and PipeWire notes, the engine's own
CMake build and tests, and how CI runs.

### Useful options

```sh
cargo run --release -p dstudio-app -- --help                     # every option
cargo run --release -p dstudio-app -- --open My.dsproj        # open a project
cargo run --release -p dstudio-app -- --no-audio                 # run without an audio device
cargo run --release -p dstudio-app -- --self-test --no-audio     # drive the app through its own checks
```

## Development

| Path | What |
|---|---|
| `engine/` | C++23 real-time audio engine, C ABI in `engine/include/dstudio_engine.h` |
| `crates/dstudio-core` | Model, commands, undo/redo, persistence, snapshots, built-in device definitions |
| `crates/dstudio-engine` | Safe Rust wrapper over the engine, end-to-end tests |
| `crates/dstudio-stems` | Splits a mix into stems |
| `crates/dstudio-app` | Desktop app (binary `device-studio`) |
| `docs/` | Architecture, ADRs, built-in devices, build guide, [pull request media](docs/pr-media.md) |
| `specs/` | Specs for non-trivial work, their templates and the project's principles |
| `.agents/skills/`, `AGENTS.md` | Skills and a guide for coding agents working on this codebase |
| `tools/` | Release packaging and the macOS app bundle script, the CI and benchmark helpers, the artwork renderer and the skills checker |

Internal names use `dstudio` (`dstudio-*` crates, the `dstudio::` namespace, `DSTUDIO_*` build options and
environment variables), never `device`, which already names effects and instruments throughout the code.

```sh
cargo test --workspace                     # core, FFI and end-to-end tests
cd engine && cmake --preset default && cmake --build --preset default && ctest --preset default
```

The engine has its own tests (run under ASan and UBSan too) and a benchmark. The app's `--self-test` drives the real
interface end to end, from importing audio to checking that notes drawn in the piano roll sound on the instrument.
Pull requests with visual changes include before and after screenshots, and anything that could affect performance
comes with benchmark results.

Four GitHub Actions workflows check every change: **CI** builds and tests the engine, the workspace and the app on
macOS, Windows and Linux; **Performance** builds the benchmarks at the base commit and with the change and fails a
pull request when any benchmark row needs more than 1 % more CPU instructions. Native timing runs on relevant main
pushes and on demand. **Security** reviews new dependencies and checks `Cargo.lock` against the RustSec advisories every
week; **Release** builds the installable packages, attests their build provenance and drafts a GitHub release for a
`vX.Y.Z` tag. See
[Continuous integration](docs/building.md#continuous-integration) for the details and how to run the performance
comparison locally.

Start with [PROGRESS.md](PROGRESS.md), then [docs/architecture.md](docs/architecture.md).

Non-trivial work is spec-driven: a feature, a behaviour change or a hard bug starts with a short spec in `specs/`
(what and why, then the plan and tasks), agreed before the code is written, and the spec ships with the change.
[specs/README.md](specs/README.md) explains the workflow and when to skip it, and
[specs/principles.md](specs/principles.md) lists the rules every change follows. If you work with a coding agent,
[AGENTS.md](AGENTS.md) points it at the skills in `.agents/skills/`, which describe how each part of the codebase is
changed; after editing a skill, run `python3 tools/agents/check_skills.py`.

### Keeping this README up to date

This README is the project's front page, so it has to keep up with development. When a change adds, removes or
finishes something it describes, the same pull request updates it:

- **Features** and **Built-in devices** when a feature or device lands or is removed (the device count too).
- **Status** when an area moves between 🚧 and ✅, or a "still missing" item is done.
- **Get Device** and **Build from source** when platform support, requirements or build steps change, along
  with [docs/building.md](docs/building.md).
- **Under the hood** when the benchmark numbers in [engine/README.md](engine/README.md) change noticeably.
- **Artwork** in `docs/assets/art/` (the banner, the close-ups, the architecture panel and the social preview) when
  the screenshots, the device count or the benchmark numbers it shows change. The sources are the HTML pages in
  [docs/art/](docs/art/); edit one and run `node tools/art/render.mjs` (it needs Playwright: `npm install --no-save
  playwright && npx playwright install chromium`). The social preview is uploaded by hand in the repository's Settings,
  General, Social preview.

## Contributing

Found a bug or have an idea? Use **Report a bug** or **Share your feedback** at the top right of the app. Reports go
privately to the maintainer ([services/feedback](services/feedback/)); system info is only sent if you leave it on.
After a crash, the next launch sends a short crash report the same way (the app version, the OS and what failed, with
nothing personal) unless you turn off Settings › Privacy › Send crash reports. Device collects no usage data.

Device is not accepting outside contributions yet: issues, pull requests and comments are limited to the
maintainer for now. You are welcome to read, build and fork the code. [CONTRIBUTING.md](CONTRIBUTING.md) describes how
contributions will work once they open. Security problems can be reported privately at any time as described in
[SECURITY.md](SECURITY.md).

## License

Device is free software: you can redistribute it and/or modify it under the terms of the
[GNU Affero General Public License](LICENSE), version 3 or (at your option) any later version. It comes with no
warranty. In short, you may use, study, change and share it. If you distribute it, modified or not (including as a
binary), you must offer its complete source under the same licence; if you modify it and let people use it over a
network, you must offer them the modified source too.

Third-party code keeps its own license. The engine's dependencies, the VST3 SDK, CLAP headers and Signalsmith libraries
(MIT), dr_libs (public domain or MIT-0) and stb_vorbis (public domain or MIT), are fetched at build time and listed in
[engine/third_party_licenses.md](engine/third_party_licenses.md). MP3 export uses the LAME encoder (LGPL), built from
source by the `mp3lame-sys` crate and listed there too. The app uses Slint under its
[GPL-3.0 licence](https://github.com/slint-ui/slint/blob/master/LICENSE.md) (compatible with the AGPL), and the bundled
Inter font is under the SIL Open Font License. The models in Settings › Downloads, Whisper and Demucs, are under the MIT
licence.
