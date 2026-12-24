# Devices by category, liked devices and an Add device list

Status: Done · Spec: 049

## Problem

All the built-in effects stood in one long "Built-in" folder, sorted as the code lists them, and an effect's presets could
only be reached from its card. MIDI effects and modulators were folders among the effects. "Add device" opened a menu over the
window for each category, one long list again, and a chain wider than the panel pushed it out of view.

## Behaviour

- **Browser › Devices** has the tabs **Instruments**, **Effects**, **MIDI** and **Modulators**.
  - Effects stand in eight folders: EQ & Filter, Dynamics, Distortion, Modulation, Reverb & Delay, Pitch, Restoration and
    Utility. Then come **Chains** and **Plugins**, which opens into formats and vendors.
  - The arrow of a device opens its presets. Double-click or drag a preset to add the device with it loaded; on a track that
    plays that instrument already, it loads there.
  - The number of devices stands above the list, beside **Liked**. The heart on a row likes it; Liked shows only those.
  - A search lists what it finds flat, with the place at the right ("Synth · Bass", "VST3 · Vendor").
- **Add device** is a list inside its panel. A row opens a page (Built-in, Audio Units, VST3, CLAP, Chains, Modulators, and
  MIDI Effects on an instrument track), a page has folders, one open at a time, and its title goes back.
  - The panel stays on its page and folder after an add, so several effects can be added in a row.
  - Its search covers the open page, or everything at the top. Names that begin with the text come first.
  - **+** on the Chains page adds an empty chain.
- While the chain is wider than the panel, Add device stands as a narrow strip at the right edge. A click opens the
  panel over the cards, and a click beside it folds it again. At the end of the chain the panel is in line.

## Requirements

- Likes are kept in the settings by device id, preset name or plugin id, so they last across scans and updates.
- Instruments stay reachable from the instrument menu and the browser; the Add device pages list effects.

## Out of scope

- Saving the settings of a single built-in effect as a preset of one's own.
- Folders for the presets of an effect: the lists are short.
