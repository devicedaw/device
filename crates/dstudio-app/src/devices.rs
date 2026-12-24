//! Plugin devices (docs/adr/0003-plugins.md): the scanned plugin catalogue,
//! the browser's Devices tab tree, the bottom-panel device chain (plugin
//! cards + "Add device"), the instrument selector, drag and drop from the
//! browser, plugin windows and Settings › Plugins.
//!
//! Every edit is a `dstudio_core::Command` (`AddDevice`, `RemoveDevice`,
//! `MoveDevice`, `SetDeviceEnabled`, `SetInstrumentPlugin`), one undo step
//! each. The engine owns plugin instances; this module only asks it for
//! load errors, latency and editor windows (main thread).
//!
//! Scanning (`dstudio_engine::scan_plugins`) runs on a worker thread at startup
//! (cache only) and from Settings › Plugins (cache or forced rescan). Its
//! progress goes to the status line; the UI never waits for it.
//!
//! TEST seam: `--plugin-fixture <file.json>` replaces the scan with a fixed
//! report (no engine call). It exists to exercise the UI flows while the
//! engine's scanner is unavailable; it is not a feature.

use crate::controller::{BottomTab, Controller, JobResult, sync_model};
use crate::highlight::Layout;
use crate::{DeviceCard, MenuItem, PluginRow, Studio, TreeRow};
use dstudio_core::builtin::DeviceDef;
use dstudio_core::{Command, Device, DeviceId, ModParam, PluginFormat, PluginKind, PluginRef, TrackId, TrackKind};
use dstudio_engine::{PluginInfo, ScanReport};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ geometry (window / bottom-panel points)

/// Plugin card width.
pub const CARD_W: f32 = 220.0;
/// Gap between cards: the Synth card ends at 1040 and "Add device" starts at 1056.
pub const CARD_GAP: f32 = 16.0;
/// First card, bottom-panel relative (Synth card at window 268.5).
pub const CHAIN_X0: f32 = 263.5;
pub const SYNTH_W: f32 = 776.5;
/// "Add device" alone (audio track, no devices): at window 270.
pub const ADD_X_ALONE: f32 = 265.0;
pub const ADD_W: f32 = 182.5;
/// The modulators' row among the device categories.
const MODULATORS_ROW: usize = 5;
/// Bottom panel x (window) and its device area start (after the inspector).
pub(crate) const PANEL_X: f32 = 5.0;
pub(crate) const CHAIN_AREA_X: f32 = 255.0;
/// Browser tree: area top (window) and row pitch.
pub const TREE_Y: f32 = 78.0 + 81.0;
pub const TREE_TOP: f32 = 4.0;
pub const TREE_ROW: f32 = 22.0;
/// Device popup list rows.
pub const MENU_ROW: f32 = 22.0;
pub const MENU_PAD: f32 = 4.0;
/// Drag threshold (points) before a press becomes a drag.
const DRAG_SLOP: f32 = 4.0;

// ------------------------------------------------------------------ catalogue

/// Something the browser / Add device card can add.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Our built-in Synth, plain or with one of its factory sounds (index into
    /// `SYNTH_V2.factory`; the browser's Synth folder).
    BuiltinSynth(Option<u16>),
    /// A built-in device (dstudio_core::builtin), added as an insert.
    Builtin(&'static DeviceDef),
    Plugin(PluginRef),
    /// A saved or factory device chain (src/devices_ui/chain_presets.rs), added as a whole.
    Chain(crate::devices_ui::chain_presets::ChainRef),
}

impl Item {
    pub fn name(&self) -> &str {
        match self {
            Item::BuiltinSynth(_) => "Synth",
            Item::Builtin(d) => d.name,
            Item::Plugin(p) => &p.name,
            Item::Chain(c) => &c.name,
        }
    }
    pub fn kind(&self) -> PluginKind {
        match self {
            Item::BuiltinSynth(_) => PluginKind::Instrument,
            Item::Builtin(d) => d.kind,
            Item::Plugin(p) => p.kind,
            Item::Chain(_) => PluginKind::Effect,
        }
    }
    /// A built-in that changes the notes on their way to the instrument.
    pub fn is_note_effect(&self) -> bool {
        matches!(self, Item::Builtin(d) if d.is_note_effect())
    }
    /// A built-in that only moves other parameters.
    pub fn is_modulator(&self) -> bool {
        matches!(self, Item::Builtin(d) if d.is_modulator())
    }
    /// Heading of its group in the device menus.
    fn group(&self) -> &'static str {
        match self.kind() {
            PluginKind::Instrument => "Instruments",
            _ if self.is_note_effect() => "MIDI effects",
            _ if self.is_modulator() => dstudio_core::builtin::MODULATOR_CATEGORY,
            _ => "Audio effects",
        }
    }
}

/// A new Synth device, with factory sound `preset` loaded when given.
pub fn synth_with(preset: Option<u16>) -> Device {
    let def = &dstudio_core::builtin::synth_v2::SYNTH_V2;
    let mut d = def.instantiate();
    if let Some(f) = preset.and_then(|i| def.factory.get(i as usize)) {
        d.params = def.factory_values(f);
        d.preset = Some(f.name.into());
    }
    d
}

/// The built-in Synth (synth-v2): an instrument device with its own card (src/devices_ui/synth/).
pub fn is_builtin_synth(d: &Device) -> bool {
    dstudio_core::builtin::def_of(d).is_some_and(|def| def.id == dstudio_core::builtin::synth_v2::SYNTH_V2.id)
}

pub fn format_badge(f: PluginFormat) -> &'static str {
    match f {
        PluginFormat::AudioUnit => "AU",
        PluginFormat::Vst3 => "VST3",
        PluginFormat::Clap => "CLAP",
        PluginFormat::Builtin => "Built-in",
    }
}

fn format_order(f: PluginFormat) -> u8 {
    match f {
        PluginFormat::AudioUnit => 0,
        PluginFormat::Vst3 => 1,
        PluginFormat::Clap => 2,
        PluginFormat::Builtin => 3,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum ScanState {
    #[default]
    Idle,
    Scanning,
    Done,
    Failed(String),
}

#[derive(Debug, Default)]
pub struct Catalog {
    pub plugins: Vec<PluginInfo>,
    pub failed: Vec<(String, String)>,
    pub from_cache: bool,
    pub state: ScanState,
    /// Latest progress line from the scanner thread.
    pub progress: Arc<Mutex<String>>,
    shown_progress: String,
    pub cache_path: Option<PathBuf>,
    /// TEST seam (`--plugin-fixture`): used instead of `scan_plugins`.
    pub fixture: Option<ScanReport>,
    /// SCREENSHOT-ONLY (`--state` runs): keep only Apple's system Audio Units, which every
    /// Mac has, so committed captures never list the user's installed third-party plugins
    /// (same policy as `recording::screenshot_fake_devices`).
    pub screenshot_apple_only: bool,
    /// Scans started so far and the `rescan` flag of the last one.
    pub scans: usize,
    pub last_rescan: bool,
    /// The custom plugin folders changed while a scan ran: check again when it ends.
    pub check_again: bool,
    /// Synthetic test/review plugins explicitly trusted by self-tests and review states.
    pub(crate) test_plugins: Vec<PluginInfo>,
}

impl Catalog {
    /// Plugins of one kind, sorted by format, vendor, name.
    pub fn of_kind(&self, kind: PluginKind) -> Vec<&PluginInfo> {
        let mut v: Vec<&PluginInfo> = self.plugins.iter().filter(|p| p.plugin.kind == kind).collect();
        v.sort_by(|a, b| {
            (format_order(a.plugin.format), a.plugin.vendor.to_lowercase(), a.plugin.name.to_lowercase()).cmp(&(
                format_order(b.plugin.format),
                b.plugin.vendor.to_lowercase(),
                b.plugin.name.to_lowercase(),
            ))
        });
        v
    }

    pub fn find(&self, p: &PluginRef) -> Option<&PluginInfo> {
        self.plugins.iter().find(|i| i.plugin.format == p.format && i.plugin.id == p.id)
    }
}

/// TEST seam file format for `--plugin-fixture`.
#[derive(Debug, Deserialize)]
struct FixtureFile {
    plugins: Vec<FixturePlugin>,
    #[serde(default)]
    failed: Vec<(String, String)>,
}
#[derive(Debug, Deserialize)]
struct FixturePlugin {
    plugin: PluginRef,
    #[serde(default = "yes")]
    has_editor: bool,
}
fn yes() -> bool {
    true
}

pub fn load_fixture(path: &Path) -> Result<ScanReport, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("--plugin-fixture {}: {e}", path.display()))?;
    let f: FixtureFile = serde_json::from_str(&text).map_err(|e| format!("--plugin-fixture {}: {e}", path.display()))?;
    Ok(ScanReport {
        plugins: f
            .plugins
            .into_iter()
            .map(|p| {
                let outs = 2;
                let ins = if p.plugin.kind == PluginKind::Effect { 2 } else { 0 };
                PluginInfo { plugin: p.plugin, has_editor: p.has_editor, audio_inputs: ins, audio_outputs: outs }
            })
            .collect(),
        failed: f.failed,
        from_cache: false,
    })
}

/// Standard plugin locations shown in Settings › Plugins: the folders the
/// out-of-process scanner searches (engine/scanner/scanner_main.cpp), per
/// platform. macOS: Apple's system Audio Units are found through the Audio
/// Component registry; the Components folders are listed for reference.
pub fn scan_dirs() -> Vec<PathBuf> {
    let home = crate::prefs::home_dir();
    let mut v: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        v.extend(["Components", "VST3", "CLAP"].iter().map(|d| PathBuf::from("/Library/Audio/Plug-Ins").join(d)));
        if let Some(home) = &home {
            v.extend(["Components", "VST3", "CLAP"].iter().map(|d| home.join("Library/Audio/Plug-Ins").join(d)));
        }
    } else if cfg!(windows) {
        for d in ["VST3", "CLAP"] {
            if let Some(common) = std::env::var_os("COMMONPROGRAMFILES") {
                v.push(PathBuf::from(common).join(d));
            }
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                v.push(PathBuf::from(local).join("Programs").join("Common").join(d));
            }
        }
    } else {
        v = linux_scan_dirs(home.as_deref(), crate::flatpak::app_id().is_some());
    }
    v
}

/// The Linux folders, VST3 then CLAP: the user's `~/.vst3`, then the system's `/usr/lib/vst3` and
/// `/usr/local/lib/vst3`. In a Flatpak (spec 032) the system folders are the computer's, which the
/// sandbox sees read-only under `/run/host`, and the Flathub plugin extensions
/// (`/app/extensions/Plugins/<format>`) come before them. engine/scanner/scanner_main.cpp searches
/// the same list.
fn linux_scan_dirs(home: Option<&Path>, flatpak: bool) -> Vec<PathBuf> {
    let system = if flatpak { "/run/host/usr" } else { "/usr" };
    let mut v = Vec::new();
    for format in ["vst3", "clap"] {
        if let Some(home) = home {
            v.push(home.join(format!(".{format}")));
        }
        if flatpak {
            v.push(PathBuf::from(crate::flatpak::PLUGIN_EXTENSIONS).join(format));
        }
        v.push(PathBuf::from(format!("{system}/lib/{format}")));
        v.push(PathBuf::from(format!("{system}/local/lib/{format}")));
    }
    v
}

/// Whether the engine can host plugin editor windows here: macOS (Cocoa),
/// Windows (Win32) and Linux (X11, which also runs under XWayland). An engine
/// built without libX11 says so when a window is opened. The scanned
/// `has_editor` capability is kept as is.
pub const EDITORS_SUPPORTED: bool = true;

/// Settings › General › Keep plugin windows on top. The engine opens plugin editors as plain
/// NSWindows; the main window and the file panels are subclasses, so only editors float.
#[cfg(target_os = "macos")]
pub fn set_plugin_windows_on_top(on: bool) {
    use objc2::msg_send;
    const NORMAL: isize = 0;
    const FLOATING: isize = 3;
    for w in plugin_windows() {
        let _: () = unsafe { msg_send![w, setLevel: if on { FLOATING } else { NORMAL }] };
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_plugin_windows_on_top(_: bool) {}

/// Window levels of the open plugin editor windows (self-test).
#[cfg(target_os = "macos")]
pub fn plugin_window_levels() -> Vec<isize> {
    plugin_windows().into_iter().map(|w| unsafe { objc2::msg_send![w, level] }).collect()
}

#[cfg(not(target_os = "macos"))]
pub fn plugin_window_levels() -> Vec<isize> {
    Vec::new()
}

#[cfg(target_os = "macos")]
fn plugin_windows() -> Vec<*mut objc2::runtime::AnyObject> {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let windows: *mut AnyObject = msg_send![app, windows];
        let n: usize = msg_send![windows, count];
        (0..n)
            .map(|i| -> *mut AnyObject { msg_send![windows, objectAtIndex: i] })
            .filter(|w| {
                let plain: bool = msg_send![*w, isMemberOfClass: class!(NSWindow)];
                let visible: bool = msg_send![*w, isVisible];
                plain && visible
            })
            .collect()
    }
}

/// Extra folders the scanner searches from the environment, with the variable
/// that set them: `CLAP_PATH` (Windows, Linux) and `DSTUDIO_PLUGIN_PATH`.
pub fn configured_scan_dirs() -> Vec<(PathBuf, &'static str)> {
    let vars: &[&'static str] = if cfg!(target_os = "macos") { &["DSTUDIO_PLUGIN_PATH"] } else { &["CLAP_PATH", "DSTUDIO_PLUGIN_PATH"] };
    let mut v = Vec::new();
    for &var in vars {
        if let Some(list) = std::env::var_os(var) {
            v.extend(std::env::split_paths(&list).filter(|p| !p.as_os_str().is_empty()).map(|p| (p, var)));
        }
    }
    v
}

/// Badge of a custom plugin folder row in Settings › Plugins (the rows that can be removed).
pub const CUSTOM_BADGE: &str = "Custom";

/// Adds `dir` to the custom plugin folders. Refused when the scanner already searches it (a
/// standard, environment or custom folder) or when its path cannot be passed to the scanner (a
/// ':' on macOS and Linux, a '"' on Windows).
pub fn add_plugin_folder(folders: &mut Vec<String>, dir: &Path) -> Result<(), String> {
    if std::env::join_paths([dir]).is_err() {
        return Err(format!("A plugin folder's path can't contain '{}'", if cfg!(windows) { '"' } else { ':' }));
    }
    let known = scan_dirs().into_iter().chain(configured_scan_dirs().into_iter().map(|(d, _)| d)).chain(folders.iter().map(PathBuf::from));
    if known.into_iter().any(|d| d == dir) {
        return Err("That folder is already scanned".into());
    }
    folders.push(dir.to_string_lossy().into_owned());
    Ok(())
}

// ------------------------------------------------------------------ UI state

/// One built browser row, parallel to the `TreeRow` model.
#[derive(Debug, Clone)]
pub struct TreeEntry {
    pub key: String,
    pub item: Option<Item>,
    pub folder: bool,
}

#[derive(Debug, Clone)]
pub struct DevMenu {
    pub pos: (f32, f32),
    pub w: f32,
    /// (label, right-hand text, action; None = header / note row, separator above)
    pub rows: Vec<(String, String, Option<MenuPick>, bool)>,
}

/// What a device popup row does.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuPick {
    /// Add to the selected track (Add device submenus, instrument selector).
    Add(Item),
    /// Built-in device panel: sidechain source (None = off).
    Sidechain(DeviceId, Option<TrackId>),
    /// Instrument menu: an audio track for each extra output of the track's plugin (spec 033).
    OutputTracks(TrackId),
    /// Chains: the folder list (Some = replace that chain head instead of adding).
    ChainFolders(Option<DeviceId>),
    /// Chains: one folder's chains.
    ChainFolder(Option<DeviceId>, String),
    /// Chain card: replace the chain with another.
    ChainReplace(DeviceId, crate::devices_ui::chain_presets::ChainRef),
    ChainSave(DeviceId),
    ChainSaveAs(DeviceId),
    ChainRename(DeviceId),
    ChainUnpack(DeviceId),
    ChainDelete(DeviceId),
    /// "+" between cards: insert at that slot.
    Insert(crate::devices_ui::chain_gaps::InsertAt, Item),
    /// "+" menu: a category (0 Built-in, 1 Audio Units, 2 VST3, 3 CLAP, 4 Chains) for that slot.
    InsertCategory(crate::devices_ui::chain_gaps::InsertAt, usize),
    /// "+" menu › Chains: one folder for that slot.
    InsertChainFolder(crate::devices_ui::chain_gaps::InsertAt, String),
    /// Built-in device panel: load factory preset `n`.
    Preset(DeviceId, usize),
    /// Built-in device panel: choice `n` of parameter index `i` (menu pill).
    Choice(DeviceId, i32, i32),
    /// Built-in device interactive view (src/devices_ui/editors.rs): action code.
    View(DeviceId, i32),
    /// Built-in device panel: parameter (index) set to a choice.
    Param(DeviceId, usize, f32),
    /// Built-in device panel: the mode entry of a type menu (type index, mode index).
    Mode(DeviceId, usize, usize),
    /// Control menu (src/devices_ui/modulation.rs): show the parameter's automation lane.
    Automate(DeviceId, ModParam),
    /// Power switch menu: show the device's on/off automation lane.
    AutomateOn(DeviceId),
    /// Channel control menu (volume, pan, mute): show that lane of the track (None = master).
    AutomateTrack(TrackId, dstudio_core::AutomationTarget),
    /// Control menu: a new modulator aimed at the parameter.
    NewModulator(&'static DeviceDef, DeviceId, ModParam),
    /// Aim source output (source, slot) at (device, parameter).
    Link(DeviceId, u8, DeviceId, ModParam),
    /// Remove link `index` of a source.
    Unlink(DeviceId, usize),
    /// Card name menu: swap the device for another effect.
    Swap(DeviceId, Item),
    /// A new modulator without targets on the device's track.
    AddModulator(&'static DeviceDef, DeviceId),
    /// Empty chain: add an effect into the chain headed by the device.
    AddToChain(DeviceId, Item),
    /// Plugin card: show / hide a parameter.
    CardParam(DeviceId, u32),
    /// Device window action (src/devices_ui/window/mod.rs ACT_*): device, action, value.
    Window(DeviceId, i32, i32),
}

#[derive(Debug, Clone)]
pub struct Dnd {
    pub item: Item,
    pub start: (f32, f32),
    pub pos: (f32, f32),
    pub active: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct CardDrag {
    pub id: DeviceId,
    pub start_x: f32,
    pub cur_x: f32,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DropTarget {
    Track(TrackId),
    /// Below the last track: an instrument dropped there gets a new instrument track.
    NewTrack,
    /// Insert position in the selected track's chain (None: instrument slot / end).
    Chain {
        track: TrackId,
        index: Option<usize>,
    },
}

#[derive(Debug)]
pub struct DevicesUi {
    pub catalog: Catalog,
    /// Browser Devices sub-tab: 0 Instruments, 1 Effects, 2 Chains.
    pub tab: usize,
    /// Saved and factory chains (src/devices_ui/chain_presets.rs).
    pub chains: crate::devices_ui::chain_presets::ChainLib,
    /// Chain card whose name field is open (Rename…, Save as…).
    pub renaming: Option<DeviceId>,
    pub expanded: HashSet<String>,
    pub search: String,
    pub selected: Option<String>,
    pub tree_scroll: f32,
    pub entries: Vec<TreeEntry>,
    pub add_search: String,
    pub add_results: Vec<Item>,
    pub menu: Option<DevMenu>,
    pub dnd: Option<Dnd>,
    pub card_drag: Option<CardDrag>,
    /// Selected effects (src/devices_ui/effect_select.rs); only the selected track's count.
    pub fx_sel: Vec<DeviceId>,
    pub chain_scroll: f32,
    /// Instruments replaced through the instrument menus this session, by track and plugin id:
    /// picking that instrument again on the track brings this one back (its samples and
    /// settings) instead of a fresh one.
    pub swapped: HashMap<(TrackId, String), Device>,
    /// Last `plugin_load_errors()`, editors we opened that are still open, latencies.
    pub load_errors: Vec<(DeviceId, String)>,
    pub editors: HashSet<DeviceId>,
    /// Built-in devices shown in a floating device window.
    pub windows: HashSet<DeviceId>,
    /// Drag offset of each device window, kept while its device exists.
    pub window_at: HashMap<DeviceId, (f32, f32)>,
    /// Expanded device windows: section switches and In / Out meters (src/devices_ui/window/).
    pub(crate) wins: crate::devices_ui::window::WinUi,
    pub latency: HashMap<DeviceId, u32>,
    last_poll: Option<Instant>,
    /// After opening a project: report load errors that show up in this window.
    report_until: Option<Instant>,
    /// Window size and browser visibility, refreshed by `update_ui` (drop hit tests).
    pub win: (f32, f32),
    pub sounds: bool,
    /// Built-in device panels: live gesture and meter history (src/devices_ui/panel.rs).
    pub panel: crate::devices_ui::panel::PanelState,
    /// Modulation, chains and plugin cards (src/devices_ui/modulation.rs).
    pub modu: crate::devices_ui::modulation::ModUi,
    /// (id, folded, kind) of the cards last pushed: a change refocuses the window.
    pub card_layout: Vec<(i32, bool, i32)>,
    /// Gaps between the chain's cards as last pushed (meters and "+", src/devices_ui/chain_gaps.rs).
    pub(crate) gaps: Vec<crate::devices_ui::chain_gaps::Gap>,
    pub(crate) gap_meters: crate::devices_ui::chain_gaps::GapMeters,
}

impl Default for DevicesUi {
    fn default() -> Self {
        let expanded =
            ["i/builtin", "i/au", "i/vst3", "i/clap", "e/builtin", "e/au", "e/vst3", "e/clap"].iter().map(|s| s.to_string()).collect();
        DevicesUi {
            catalog: Catalog::default(),
            tab: 0,
            chains: Default::default(),
            renaming: None,
            expanded,
            search: String::new(),
            selected: None,
            tree_scroll: 0.0,
            entries: Vec::new(),
            add_search: String::new(),
            add_results: Vec::new(),
            menu: None,
            dnd: None,
            card_drag: None,
            fx_sel: Vec::new(),
            chain_scroll: 0.0,
            swapped: HashMap::new(),
            load_errors: Vec::new(),
            editors: HashSet::new(),
            windows: HashSet::new(),
            window_at: HashMap::new(),
            wins: Default::default(),
            latency: HashMap::new(),
            last_poll: None,
            report_until: None,
            win: (1440.0, 820.0),
            sounds: true,
            panel: Default::default(),
            modu: Default::default(),
            card_layout: Vec::new(),
            gaps: Vec::new(),
            gap_meters: Default::default(),
        }
    }
}

fn matches(q: &str, p: &PluginRef) -> bool {
    q.is_empty() || p.name.to_lowercase().contains(q) || p.vendor.to_lowercase().contains(q)
}

fn count_text(n: usize) -> String {
    n.to_string()
}

fn row(depth: i32, label: &str, count: String, icon: i32, expander: i32, leaf: bool) -> TreeRow {
    TreeRow { depth, label: label.into(), count: count.into(), icon, expander, selected: false, leaf }
}

/// Browser tree rows for a tab: (entries, rows). Pure, for tests.
pub fn build_tree(
    cat: &Catalog,
    chains: &crate::devices_ui::chain_presets::ChainLib,
    tab: usize,
    search: &str,
    expanded: &HashSet<String>,
) -> (Vec<TreeEntry>, Vec<TreeRow>) {
    let q = search.trim().to_lowercase();
    let mut entries = Vec::new();
    let mut rows = Vec::new();
    let mut push = |e: TreeEntry, r: TreeRow| {
        entries.push(e);
        rows.push(r);
    };
    if tab == 2 {
        // Saved chains first ("My chains"), then the factory folders. A search opens every
        // folder and keeps the chains whose name (or folder) matches.
        for folder in chains.folders() {
            let fit = |r: &crate::devices_ui::chain_presets::ChainRef| {
                q.is_empty() || r.name.to_lowercase().contains(&q) || folder.to_lowercase().contains(&q)
            };
            let list: Vec<_> = chains.in_folder(folder).into_iter().filter(fit).collect();
            if list.is_empty() {
                continue;
            }
            let key = format!("c/{folder}");
            let o = !q.is_empty() || expanded.contains(&key);
            push(
                TreeEntry { key: key.clone(), item: None, folder: true },
                row(0, folder, count_text(list.len()), 0, if o { 2 } else { 1 }, false),
            );
            if o {
                for r in list {
                    let label = r.name.clone();
                    push(
                        TreeEntry { key: format!("c/{folder}/{}", r.name), item: Some(Item::Chain(r)), folder: false },
                        row(1, &label, String::new(), 2, 0, true),
                    );
                }
            }
        }
        return (entries, rows);
    }
    let kind = if tab == 0 { PluginKind::Instrument } else { PluginKind::Effect };
    let tp = if tab == 0 { "i" } else { "e" };
    let open = |key: &str| !q.is_empty() || expanded.contains(key);
    let leaf_icon = if kind == PluginKind::Instrument { 1 } else { 2 };
    // Built-in: our devices of this kind (dstudio_core::builtin) and, for instruments, the Synth
    // (its own row, Item::BuiltinSynth).
    let all: Vec<&'static DeviceDef> = dstudio_core::builtin::all()
        .iter()
        .copied()
        .filter(|d| {
            d.kind == kind
                && dstudio_core::builtin::listed(d)
                && d.id != dstudio_core::builtin::synth_v2::SYNTH_V2.id
                && (q.is_empty() || d.name.to_lowercase().contains(&q) || d.category.to_lowercase().contains(&q))
        })
        .collect();
    type Defs = Vec<&'static dstudio_core::builtin::DeviceDef>;
    let (midi, rest): (Defs, Defs) = all.into_iter().partition(|d| d.is_note_effect());
    let (modulators, builtins): (Defs, Defs) = rest.into_iter().partition(|d| d.is_modulator());
    for (key, name, list) in [
        ("builtin", "Built-in", &builtins),
        ("midi", "MIDI", &midi),
        ("modulators", dstudio_core::builtin::MODULATOR_CATEGORY, &modulators),
    ] {
        if kind != PluginKind::Effect || list.is_empty() {
            continue;
        }
        let key = format!("{tp}/{key}");
        let o = open(&key);
        push(
            TreeEntry { key: key.clone(), item: None, folder: true },
            row(0, name, count_text(list.len()), 0, if o { 2 } else { 1 }, false),
        );
        if o {
            for d in list {
                push(
                    TreeEntry { key: format!("{tp}/b/{}", d.id), item: Some(Item::Builtin(d)), folder: false },
                    row(1, d.name, String::new(), leaf_icon, 0, true),
                );
            }
        }
    }
    // A search lists the Synth's sounds whose name matches (and the Synth for its own name).
    let sound = |name: &str| q.is_empty() || name.to_lowercase().contains(&q);
    let sounds = dstudio_core::builtin::synth_v2::SYNTH_V2.factory.iter().any(|f| !q.is_empty() && sound(f.name));
    let synth = q.is_empty() || "synth".contains(&q) || "built-in".contains(&q) || sounds;
    if kind == PluginKind::Instrument && (synth || !builtins.is_empty()) {
        let key = format!("{tp}/builtin");
        let o = open(&key);
        push(
            TreeEntry { key: key.clone(), item: None, folder: true },
            row(0, "Built-in", count_text(usize::from(synth) + builtins.len()), 0, if o { 2 } else { 1 }, false),
        );
        if o && synth {
            // The Synth opens into its sound categories, each into its factory sounds; the row
            // itself still adds the plain Synth when dragged.
            let def = &dstudio_core::builtin::synth_v2::SYNTH_V2;
            let skey = format!("{tp}/b/synth");
            let so = if q.is_empty() { expanded.contains(&skey) } else { sounds };
            push(
                TreeEntry { key: skey.clone(), item: Some(Item::BuiltinSynth(None)), folder: true },
                row(1, "Synth", count_text(def.factory.len()), 1, if so { 2 } else { 1 }, true),
            );
            if so {
                for (cat, names) in dstudio_core::builtin::synth_v2::CATEGORIES {
                    let names: Vec<&str> = names.iter().copied().filter(|n| sound(n)).collect();
                    if names.is_empty() {
                        continue;
                    }
                    let ckey = format!("{skey}/{cat}");
                    let co = open(&ckey);
                    push(
                        TreeEntry { key: ckey.clone(), item: None, folder: true },
                        row(2, cat, count_text(names.len()), 0, if co { 2 } else { 1 }, false),
                    );
                    if co {
                        for name in names {
                            let Some(i) = def.factory.iter().position(|f| f.name == name) else { continue };
                            push(
                                TreeEntry { key: format!("{ckey}/{name}"), item: Some(Item::BuiltinSynth(Some(i as u16))), folder: false },
                                row(3, name, String::new(), 3, 0, true),
                            );
                        }
                    }
                }
            }
        }
        if o {
            for d in &builtins {
                push(
                    TreeEntry { key: format!("{tp}/b/{}", d.id), item: Some(Item::Builtin(d)), folder: false },
                    row(1, d.name, String::new(), leaf_icon, 0, true),
                );
            }
        }
    }
    let all = cat.of_kind(kind);
    for (fmt, fkey, label) in
        [(PluginFormat::AudioUnit, "au", "Audio Units"), (PluginFormat::Vst3, "vst3", "VST3"), (PluginFormat::Clap, "clap", "CLAP")]
    {
        let ps: Vec<&&PluginInfo> = all.iter().filter(|p| p.plugin.format == fmt && matches(&q, &p.plugin)).collect();
        if ps.is_empty() && !q.is_empty() {
            continue;
        }
        let key = format!("{tp}/{fkey}");
        let o = open(&key) && !ps.is_empty();
        push(
            TreeEntry { key: key.clone(), item: None, folder: true },
            row(
                0,
                label,
                count_text(ps.len()),
                0,
                if ps.is_empty() {
                    0
                } else if o {
                    2
                } else {
                    1
                },
                false,
            ),
        );
        if !o {
            continue;
        }
        let leaf = |p: &PluginInfo, depth: i32| {
            (
                TreeEntry { key: format!("{tp}/p/{fkey}/{}", p.plugin.id), item: Some(Item::Plugin(p.plugin.clone())), folder: false },
                row(depth, &p.plugin.name, String::new(), leaf_icon, 0, true),
            )
        };
        if fmt == PluginFormat::AudioUnit {
            // Vendor subfolders.
            let mut i = 0;
            while i < ps.len() {
                let vendor = ps[i].plugin.vendor.clone();
                let j = ps[i..].iter().position(|p| p.plugin.vendor != vendor).map(|n| i + n).unwrap_or(ps.len());
                let vkey = format!("{key}/{vendor}");
                let vo = open(&vkey);
                let vlabel = if vendor.is_empty() { "Unknown vendor" } else { vendor.as_str() };
                push(
                    TreeEntry { key: vkey, item: None, folder: true },
                    row(1, vlabel, count_text(j - i), 0, if vo { 2 } else { 1 }, false),
                );
                if vo {
                    for p in &ps[i..j] {
                        let (e, r) = leaf(p, 2);
                        push(e, r);
                    }
                }
                i = j;
            }
        } else {
            for p in &ps {
                let (e, r) = leaf(p, 1);
                push(e, r);
            }
        }
    }
    (entries, rows)
}

fn fmt_latency(frames: u32, rate: f64) -> String {
    if frames == 0 {
        return String::new();
    }
    format!("Latency {frames} samples ({:.1} ms)", frames as f64 * 1000.0 / rate.max(1.0))
}

// ------------------------------------------------------------------ controller glue

impl Controller {
    fn sync_engine_catalog(&self) {
        if self.devices.catalog.test_plugins.is_empty() {
            self.engine.set_plugin_catalog(&self.devices.catalog.plugins);
        } else {
            let mut all = self.devices.catalog.plugins.clone();
            all.extend(self.devices.catalog.test_plugins.iter().cloned());
            self.engine.set_plugin_catalog(&all);
        }
    }

    /// Explicitly trust a synthetic test or review-state plugin without running a scan.
    pub(crate) fn trust_test_plugin(&mut self, plugin: PluginRef) {
        if plugin.format != PluginFormat::Builtin
            && !self.devices.catalog.test_plugins.iter().any(|p| p.plugin.format == plugin.format && p.plugin.id == plugin.id)
        {
            self.devices.catalog.test_plugins.push(PluginInfo { plugin, has_editor: false, audio_inputs: 2, audio_outputs: 2 });
        }
        self.sync_engine_catalog();
    }

    fn has_external_plugins(&self) -> bool {
        self.project()
            .tracks
            .iter()
            .any(|t| t.devices.iter().chain(t.instrument_plugin.iter()).any(|d| d.plugin.format != PluginFormat::Builtin))
    }

    fn plugin_failed_scan(&self, p: &PluginRef) -> bool {
        self.devices.catalog.failed.iter().any(|(target, _)| target == &p.id || p.path.as_deref() == Some(target.as_str()))
    }

    // ---------------------------------------------------------------- scanning

    /// Start a catalogue scan on a worker thread (`rescan`: ignore the cache).
    pub fn start_plugin_scan(&mut self, rescan: bool) {
        if self.devices.catalog.state == ScanState::Scanning {
            self.set_status("A plugin scan is already running", 3);
            return;
        }
        self.devices.catalog.state = ScanState::Scanning;
        self.devices.catalog.scans += 1;
        self.devices.catalog.last_rescan = rescan;
        *self.devices.catalog.progress.lock().unwrap() = String::new();
        self.devices.catalog.shown_progress.clear();
        self.pending_jobs += 1;
        let tx = self.jobs_tx.clone();
        if let Some(report) = self.devices.catalog.fixture.clone() {
            let _ = tx.send(JobResult::PluginScan(Ok(report)));
        } else if let Some(cache) = self.devices.catalog.cache_path.clone() {
            let progress = self.devices.catalog.progress.clone();
            let folders: Vec<PathBuf> = self.settings.prefs.plugin_folders.iter().map(PathBuf::from).collect();
            std::thread::Builder::new()
                .name("plugin-scan".into())
                .spawn(move || {
                    let r = dstudio_engine::scan_plugins_in(&cache, rescan, &folders, &mut |s: &str| {
                        if let Ok(mut p) = progress.lock() {
                            *p = s.to_string();
                        }
                    });
                    let _ = tx.send(JobResult::PluginScan(r.map_err(|e| e.to_string())));
                })
                .expect("spawn plugin scan thread");
        } else {
            let _ = tx.send(JobResult::PluginScan(Err("no app support directory for the plugin cache".into())));
        }
        self.set_background_status(if rescan { "Rescanning plugins…" } else { "Scanning plugins…" }, 600);
    }

    /// Settings › Plugins › Add folder (the folder picked in the dialog): keeps it in the
    /// preferences and checks for new plugins, so what it holds shows up.
    pub fn plugins_add_folder(&mut self, dir: &Path) {
        match add_plugin_folder(&mut self.settings.prefs.plugin_folders, dir) {
            Ok(()) => {
                self.save_prefs();
                self.ui_dirty = true;
                self.check_plugins_again();
            }
            Err(e) => self.set_status(&e, 4),
        }
    }

    /// The remove button of a custom folder row: forgets it and checks again, which drops the
    /// plugins only it held.
    pub fn plugins_remove_folder(&mut self, dir: &str) {
        let before = self.settings.prefs.plugin_folders.len();
        self.settings.prefs.plugin_folders.retain(|f| f != dir);
        if self.settings.prefs.plugin_folders.len() != before {
            self.save_prefs();
            self.ui_dirty = true;
            self.check_plugins_again();
        }
    }

    /// "Check for new plugins" after the folder list changed; after the running scan, if any.
    fn check_plugins_again(&mut self) {
        if self.devices.catalog.state == ScanState::Scanning {
            self.devices.catalog.check_again = true;
        } else {
            self.start_plugin_scan(false);
        }
    }

    pub(crate) fn finish_plugin_scan(&mut self, r: Result<ScanReport, String>) {
        match r {
            Ok(mut rep) => {
                if self.devices.catalog.screenshot_apple_only {
                    rep.plugins.retain(|p| p.plugin.format == PluginFormat::AudioUnit && p.plugin.vendor == "Apple");
                    rep.failed.clear();
                }
                let n = rep.plugins.len();
                let nf = rep.failed.len();
                self.devices.catalog.plugins = rep.plugins;
                self.devices.catalog.failed = rep.failed;
                self.devices.catalog.from_cache = rep.from_cache;
                self.devices.catalog.state = ScanState::Done;
                self.sync_engine_catalog();
                let src = if self.devices.catalog.fixture.is_some() { " (TEST fixture)" } else { "" };
                self.set_background_status(
                    format!(
                        "Plugins: {n} found{}{src}",
                        if nf > 0 { format!(", {nf} failed (see Settings › Plugins)") } else { String::new() }
                    ),
                    4,
                );
            }
            Err(e) => {
                self.set_status(format!("Plugin scan failed: {e}"), 8);
                self.devices.catalog.state = ScanState::Failed(e);
                self.sync_engine_catalog();
            }
        }
        if self.has_external_plugins() {
            self.publish();
            self.devices_after_open();
        }
        self.ui_dirty = true;
        if std::mem::take(&mut self.devices.catalog.check_again) {
            self.start_plugin_scan(false);
        }
    }

    /// Cheap periodic work (UI timer): scan progress, engine load errors,
    /// editor windows closed by the user, latency.
    pub fn device_poll(&mut self) {
        let now = Instant::now();
        self.panel_poll_meters();
        self.panel_poll_views();
        self.panel_poll_fields();
        self.mod_poll();
        self.panel_poll_graphs();
        // Main-thread plugin housekeeping (retired instances, CLAP main-thread callbacks),
        // which also attaches finished background warp renders.
        if !self.devices.editors.is_empty()
            || self
                .project()
                .tracks
                .iter()
                .any(|t| !t.devices.is_empty() || t.instrument_plugin.is_some() || t.clips.iter().any(|c| c.warp.enabled))
        {
            self.engine.plugin_idle();
        }
        if self.devices.last_poll.is_some_and(|t| now - t < Duration::from_millis(250)) {
            return;
        }
        self.devices.last_poll = Some(now);
        if self.devices.catalog.state == ScanState::Scanning {
            let p = self.devices.catalog.progress.lock().map(|p| p.clone()).unwrap_or_default();
            if p != self.devices.catalog.shown_progress {
                self.devices.catalog.shown_progress = p.clone();
                self.set_background_status(format!("Scanning plugins… {p}"), 600);
            }
        }
        let has_devices = self.project().with_master().any(|t| t.all_devices().next().is_some());
        if !has_devices && self.devices.editors.is_empty() && self.devices.load_errors.is_empty() {
            return;
        }
        let errors = self.engine.plugin_load_errors();
        if errors != self.devices.load_errors {
            if self.devices.catalog.state != ScanState::Scanning && self.devices.report_until.is_some_and(|t| now < t) && !errors.is_empty()
            {
                self.report_load_errors(&errors);
            }
            self.devices.load_errors = errors;
            self.ui_dirty = true;
        }
        let closed: Vec<DeviceId> = self.devices.editors.iter().copied().filter(|id| !self.engine.plugin_editor_is_open(*id)).collect();
        if !closed.is_empty() {
            for id in closed {
                self.devices.editors.remove(&id);
            }
            self.ui_dirty = true;
        }
        let ids: Vec<DeviceId> = self.project().with_master().flat_map(|t| t.all_devices()).map(|d| d.id).collect();
        for id in ids {
            let l = self.engine.plugin_latency(id);
            if self.devices.latency.get(&id).copied().unwrap_or(0) != l {
                self.devices.latency.insert(id, l);
                self.ui_dirty = true;
            }
        }
    }

    fn report_load_errors(&mut self, errors: &[(DeviceId, String)]) {
        let p = self.project();
        let parts: Vec<String> =
            errors.iter().map(|(id, why)| format!("{} ({why})", p.device(*id).map(|d| d.plugin.name.as_str()).unwrap_or("?"))).collect();
        let msg = format!("{} plugin(s) could not be loaded: {}", errors.len(), parts.join(", "));
        self.set_status(msg, 10);
    }

    /// After a project was opened and published: list plugin load errors.
    pub(crate) fn devices_after_open(&mut self) {
        self.devices.chain_scroll = 0.0;
        self.devices.latency.clear();
        let errors = self.engine.plugin_load_errors();
        if !errors.is_empty() && self.devices.catalog.state != ScanState::Scanning {
            self.report_load_errors(&errors);
        }
        self.devices.load_errors = errors;
        // The engine may instantiate asynchronously: keep reporting for a moment.
        self.devices.report_until = Some(Instant::now() + Duration::from_secs(3));
    }

    /// Close every plugin window (before replacing the project).
    /// Project replaced: close plugin editors and forget device windows and their offsets
    /// (a new project can reuse device ids).
    pub(crate) fn close_all_editors(&mut self) {
        for id in std::mem::take(&mut self.devices.editors) {
            self.engine.close_plugin_editor(id);
        }
        self.devices.windows.clear();
        self.devices.window_at.clear();
    }

    /// After any document change: close windows of devices that no longer exist
    /// (undo of an add, removal by another path) and drop stale gesture state.
    pub(crate) fn devices_after_change(&mut self) {
        self.mod_after_change();
        let gone: Vec<DeviceId> = self.devices.editors.iter().copied().filter(|id| self.project().device(*id).is_none()).collect();
        for id in gone {
            self.engine.close_plugin_editor(id);
            self.devices.editors.remove(&id);
        }
        if self.devices.card_drag.is_some_and(|d| self.project().device(d.id).is_none()) {
            self.devices.card_drag = None;
        }
        self.clamp_chain_scroll();
    }

    // ---------------------------------------------------------------- adding

    /// Add `item` to `track`: an effect becomes an insert (`AddDevice`, at
    /// `index` or the end); an instrument replaces the track's instrument
    /// (`SetInstrumentPlugin`; the built-in Synth sets None). One undo step.
    /// A new instrument track playing `item`, added below the others in one undo step and
    /// named after the instrument.
    pub fn add_item_as_new_track(&mut self, item: &Item) -> bool {
        let device = match item {
            Item::BuiltinSynth(preset) => synth_with(*preset),
            Item::Plugin(p) if p.kind == PluginKind::Instrument => Device::new(p.clone()),
            Item::Builtin(d) if d.kind == PluginKind::Instrument => d.instantiate(),
            _ => return false,
        };
        let p = self.project();
        let id = TrackId(p.next_id);
        let track = dstudio_core::Track::new(id, TrackKind::Instrument, item.name(), crate::controller::next_track_color(p));
        let commands = vec![Command::AddTrack { index: None, track }, Command::SetInstrumentPlugin { track: id, device: Some(device) }];
        if !self.execute(Command::Batch { label: "Add Instrument Track".into(), commands }) {
            return false;
        }
        self.select_track(id);
        self.select_clip(None);
        self.set_bottom_tab(BottomTab::Devices);
        self.reveal_last_change(id, item);
        true
    }

    pub fn add_item_to_track(&mut self, item: &Item, track: TrackId, index: Option<usize>) -> bool {
        let Some(t) = self.project().track(track) else { return false };
        let (kind, has_synth) = (t.kind, t.instrument_plugin.as_ref().is_some_and(is_builtin_synth));
        let ok = match (item.kind(), item) {
            (PluginKind::Effect, Item::Builtin(d)) if d.is_note_effect() && kind != TrackKind::Instrument => {
                self.set_status(format!("{} works on notes: choose an instrument track", d.name), 4);
                false
            }
            (PluginKind::Effect, Item::Chain(r)) => self.add_chain(r, track, index),
            (PluginKind::Effect, Item::Plugin(p)) => self.execute(Command::AddDevice { track, index, device: Device::new(p.clone()) }),
            (PluginKind::Effect, Item::Builtin(d)) => {
                let mut device = d.instantiate();
                if d.is_modulator() {
                    // Named apart, so the menus tell two of a kind.
                    device.label = Some(dstudio_core::modulation::next_name(t, d.name)).filter(|n| n != d.name);
                }
                self.execute(Command::AddDevice { track, index, device })
            }
            (PluginKind::Instrument, _) if kind != TrackKind::Instrument => {
                self.set_status(format!("{} is an instrument: choose an instrument track", item.name()), 4);
                false
            }
            (PluginKind::Instrument, Item::BuiltinSynth(Some(i))) if has_synth => {
                // A factory sound on a track that plays the Synth: load it there.
                let def = &dstudio_core::builtin::synth_v2::SYNTH_V2;
                let device = self.project().track(track).and_then(|t| t.instrument_plugin.as_ref()).map(|d| d.id);
                match (device, def.factory.get(*i as usize)) {
                    (Some(device), Some(f)) => {
                        self.execute(Command::SetDeviceParams { device, params: def.factory_values(f), preset: Some(f.name.into()) })
                    }
                    _ => false,
                }
            }
            (PluginKind::Instrument, Item::BuiltinSynth(preset)) => {
                if has_synth {
                    self.set_status("The built-in Synth is already this track's instrument", 3);
                    false
                } else {
                    self.close_instrument_editor(track);
                    self.execute(Command::SetInstrumentPlugin { track, device: Some(synth_with(*preset)) })
                }
            }
            (PluginKind::Instrument, Item::Plugin(p)) => {
                self.close_instrument_editor(track);
                self.swap_instrument(track, &p.id, || Device::new(p.clone()))
            }
            (PluginKind::Instrument, Item::Builtin(d)) => {
                self.close_instrument_editor(track);
                self.swap_instrument(track, d.id, || d.instantiate())
            }
            (PluginKind::Effect, Item::BuiltinSynth(_)) | (PluginKind::Instrument, Item::Chain(_)) => false,
        };
        if ok {
            self.added_to_chain(item, track, index);
        }
        ok
    }

    /// Make `fresh()` (plugin `id`) the instrument of `track`, or the `id` instrument this track
    /// had before it was swapped out this session, so trying another instrument and coming
    /// back keeps a filled Drum Rack or Sampler. The replaced instrument is kept the same way.
    fn swap_instrument(&mut self, track: TrackId, id: &str, fresh: impl FnOnce() -> Device) -> bool {
        let old = self.project().track(track).and_then(|t| t.instrument_plugin.clone());
        let stashed = self.devices.swapped.remove(&(track, id.to_string()));
        let p = self.project();
        let kept = stashed.filter(|d| {
            // Undo may have put it back already, and every sample must still have its audio.
            p.device(d.id).is_none() && d.samples.iter().all(|s| p.asset(s.asset).is_some())
        });
        let restored = kept.is_some();
        let device = kept.unwrap_or_else(fresh);
        let ok = self.execute(Command::SetInstrumentPlugin { track, device: Some(device) });
        if ok && let Some(old) = old.filter(|o| o.plugin.id != id) {
            self.devices.swapped.insert((track, old.plugin.id.clone()), old);
        }
        if ok && restored {
            self.set_status("Brought back this track's earlier instrument with its sounds and settings", 3);
        }
        ok
    }

    /// After a device was added to `track`: select it and its chain, reveal it, open its
    /// window when that setting is on, and note an effect in the insert menu's Recent rows.
    fn added_to_chain(&mut self, item: &Item, track: TrackId, index: Option<usize>) {
        self.select_track(track);
        self.select_clip(None);
        self.set_bottom_tab(BottomTab::Devices);
        self.reveal_last_change(track, item);
        self.auto_show_window(item, track, index);
        self.note_recent_device(item);
    }

    /// Recent rows of the insert menu: effects only, newest first, kept in the preferences.
    fn note_recent_device(&mut self, item: &Item) {
        let r = match item {
            Item::Builtin(d) if d.kind == PluginKind::Effect && dstudio_core::builtin::listed(d) => d.plugin_ref(),
            Item::Plugin(p) if p.kind == PluginKind::Effect => p.clone(),
            _ => return,
        };
        let recent = &mut self.settings.prefs.recent_devices;
        recent.retain(|x| !(x.format == r.format && x.id == r.id));
        recent.insert(0, r);
        recent.truncate(crate::devices_ui::chain_gaps::RECENT_MAX);
        self.save_prefs();
    }

    /// Recent effects that can still be added (built-ins by id, plugins as saved).
    pub(crate) fn recent_items(&self) -> Vec<Item> {
        self.settings
            .prefs
            .recent_devices
            .iter()
            .filter_map(|r| {
                if r.format == PluginFormat::Builtin {
                    dstudio_core::builtin::find(&r.id).filter(|d| d.kind == PluginKind::Effect).map(Item::Builtin)
                } else {
                    Some(Item::Plugin(r.clone()))
                }
            })
            .collect()
    }

    /// "+" between two cards (gap `gap` of the last push): Recent effects, then the
    /// device categories, each inserting at that slot.
    pub fn chain_insert_menu(&mut self, gap: usize, x: f32, y: f32) {
        let Some(at) = self.devices.gaps.get(gap).and_then(|g| g.plus) else { return };
        let mut rows: Vec<(String, String, Option<MenuPick>, bool)> = Vec::new();
        // In front of a note effect only another one fits.
        let notes = self.project().track(at.track).map_or(0, |t| dstudio_core::builtin::note_effects(&t.devices));
        if at.index < notes {
            for d in dstudio_core::builtin::all().iter().filter(|d| d.is_note_effect()) {
                rows.push((d.name.to_string(), String::new(), Some(MenuPick::Insert(at, Item::Builtin(d))), false));
            }
            self.devices.menu = Some(DevMenu { pos: (x, y), w: 200.0, rows });
            self.ui_dirty = true;
            return;
        }
        let recent: Vec<Item> = self.recent_items().into_iter().filter(|i| !i.is_note_effect()).collect();
        if !recent.is_empty() {
            rows.push(("Recent".to_string(), String::new(), None, false));
            for it in recent {
                let right = match &it {
                    Item::Plugin(p) => format_badge(p.format).to_string(),
                    _ => String::new(),
                };
                rows.push((it.name().to_string(), right, Some(MenuPick::Insert(at, it)), false));
            }
        }
        for (i, name) in ["Built-in", "Audio Units", "VST3", "CLAP", "Chains", "Modulators"].iter().enumerate() {
            rows.push((name.to_string(), "›".to_string(), Some(MenuPick::InsertCategory(at, i)), i == 0 && !rows.is_empty()));
        }
        self.devices.menu = Some(DevMenu { pos: (x, y), w: 200.0, rows });
        self.ui_dirty = true;
    }

    /// "+" menu › category: its effects (or the chain folders), inserting at `at`.
    fn insert_category_menu(&mut self, at: crate::devices_ui::chain_gaps::InsertAt, row: usize, x: f32, y: f32) {
        let mut rows: Vec<(String, String, Option<MenuPick>, bool)> = Vec::new();
        if row == 4 {
            rows.push((
                "Empty chain".to_string(),
                "Chain".to_string(),
                Some(MenuPick::Insert(at, Item::Builtin(&dstudio_core::builtin::rack::RACK))),
                false,
            ));
            for (i, f) in self.devices.chains.folders().into_iter().enumerate() {
                rows.push((f.to_string(), "›".to_string(), Some(MenuPick::InsertChainFolder(at, f.to_string())), i == 0));
            }
        } else {
            let fmt = match row {
                0 | MODULATORS_ROW => None,
                1 => Some(PluginFormat::AudioUnit),
                2 => Some(PluginFormat::Vst3),
                _ => Some(PluginFormat::Clap),
            };
            for it in self
                .offered(fmt, "")
                .into_iter()
                .filter(|i| i.kind() == PluginKind::Effect && !i.is_note_effect() && i.is_modulator() == (row == MODULATORS_ROW))
            {
                let right = match &it {
                    Item::Builtin(d) => d.category.to_string(),
                    Item::Plugin(p) => p.vendor.clone(),
                    _ => String::new(),
                };
                let keep = match (&it, fmt) {
                    (Item::Builtin(_), None) => true,
                    (Item::Plugin(p), Some(f)) => p.format == f,
                    _ => false,
                };
                if keep {
                    rows.push((it.name().to_string(), right, Some(MenuPick::Insert(at, it)), false));
                }
            }
            if rows.is_empty() {
                let note = match &self.devices.catalog.state {
                    ScanState::Scanning => "Scanning plugins…".to_string(),
                    ScanState::Failed(_) => "Plugin scan unavailable".to_string(),
                    _ => "No effects found".to_string(),
                };
                rows.push((note, String::new(), None, false));
            }
        }
        self.devices.menu = Some(DevMenu { pos: (x, y), w: 220.0, rows });
        self.ui_dirty = true;
    }

    /// "+" menu › Chains › folder: its chains, inserting at `at`.
    fn insert_chain_folder_menu(&mut self, at: crate::devices_ui::chain_gaps::InsertAt, folder: &str, x: f32, y: f32) {
        let mut rows = vec![("‹ Chains".to_string(), String::new(), Some(MenuPick::InsertCategory(at, 4)), false)];
        rows.push((folder.to_string(), String::new(), None, true));
        rows.extend(crate::devices_ui::chain_presets::chain_rows(&self.devices.chains, folder, |r| MenuPick::Insert(at, Item::Chain(r))));
        self.devices.menu = Some(DevMenu { pos: (x, y), w: 220.0, rows });
        self.ui_dirty = true;
    }

    /// Insert an effect (or chain) at slot `at`: before the device the "+" stood in front of,
    /// inside its chain when that device is a chain member. One undo step.
    pub(crate) fn insert_item(&mut self, at: crate::devices_ui::chain_gaps::InsertAt, item: Item) -> bool {
        if item.kind() != PluginKind::Effect {
            return false;
        }
        let Some(t) = self.project().track(at.track) else { return false };
        let index = at.index.min(t.devices.len());
        // The chain still holds that slot (the project may have changed under the open menu).
        let chain = at.chain.filter(|h| {
            t.devices.iter().position(|d| d.id == *h).is_some_and(|hi| {
                let run = dstudio_core::modulation::members(&t.devices, hi);
                index > hi && index <= run.end.max(hi + 1)
            })
        });
        // Chains hold no modulators: one goes in front of the chain.
        let head = chain.filter(|_| item.is_modulator()).and_then(|h| t.devices.iter().position(|d| d.id == h));
        let (index, chain) = head.map_or((index, chain), |h| (h, None));
        let device = match (&item, chain) {
            (Item::Builtin(d), Some(_)) if d.id != dstudio_core::modulation::RACK_ID => Some(d.instantiate()),
            (Item::Plugin(p), Some(_)) => Some(Device::new(p.clone())),
            _ => None,
        };
        let Some(mut device) = device else {
            // Not inside a chain (or a chain itself): the normal add path.
            return self.add_item_to_track(&item, at.track, Some(index));
        };
        device.chain = chain;
        let ok = self.execute(Command::AddDevice { track: at.track, index: Some(index), device });
        if ok {
            self.added_to_chain(&item, at.track, Some(index));
        }
        ok
    }

    /// Settings › General › Plugin windows: open a new effect's window (third-party: its
    /// own editor; built-in: its floating device window) when that switch is on.
    fn auto_show_window(&mut self, item: &Item, track: TrackId, index: Option<usize>) {
        let g = &self.settings.prefs.general;
        let show = match item {
            Item::Plugin(_) => g.show_plugin_windows && EDITORS_SUPPORTED && !self.settings.headless,
            Item::Builtin(_) => g.show_builtin_windows,
            Item::BuiltinSynth(_) | Item::Chain(_) => false,
        };
        if !show || item.kind() != PluginKind::Effect {
            return;
        }
        let Some(t) = self.project().track(track) else { return };
        let Some(id) = index.and_then(|i| t.devices.get(i)).or(t.devices.last()).map(|d| d.id) else { return };
        match item {
            Item::Plugin(_) if !self.engine.plugin_editor_is_open(id) => self.device_edit(id),
            Item::Builtin(_) => {
                self.devices.windows.insert(id);
            }
            _ => {}
        }
    }

    /// Scroll the chain so a newly added card is visible.
    fn reveal_last_change(&mut self, _track: TrackId, item: &Item) {
        if item.kind() != PluginKind::Effect {
            self.devices.chain_scroll = 0.0;
            return;
        }
        let (cards, add_x, _) = self.chain_layout_unscrolled();
        if let Some((x, c)) = cards.iter().rev().find(|(_, c)| c.name.as_str() == item.name()) {
            let view_w = self.chain_view_w();
            if *x + c.width > CHAIN_AREA_X + view_w + self.devices.chain_scroll {
                self.devices.chain_scroll = *x + c.width + CARD_GAP + ADD_W + 8.0 - CHAIN_AREA_X - view_w;
            }
        }
        self.clamp_chain_scroll_to(add_x);
    }

    fn close_instrument_editor(&mut self, track: TrackId) {
        if let Some(id) = self.project().track(track).and_then(|t| t.instrument_plugin.as_ref()).map(|d| d.id) {
            self.engine.close_plugin_editor(id);
            self.devices.editors.remove(&id);
        }
    }

    // ---------------------------------------------------------------- browser tree

    pub fn browser_tab(&mut self, i: usize) {
        self.browser_visit(crate::files::Loc { section: crate::files::SECTION_DEVICES, tab: i.min(2) });
    }

    /// The search field filters the open section.
    pub fn browser_search(&mut self, text: &str) {
        if self.files.section == crate::files::SECTION_FILES {
            self.files.search = text.to_string();
            self.files.scroll = 0.0;
        } else {
            self.devices.search = text.to_string();
            self.devices.tree_scroll = 0.0;
        }
        self.ui_dirty = true;
    }

    pub fn tree_click(&mut self, i: usize) {
        let Some(e) = self.devices.entries.get(i).cloned() else { return };
        if e.folder && self.devices.search.trim().is_empty() && !self.devices.expanded.remove(&e.key) {
            self.devices.expanded.insert(e.key.clone());
        }
        if let Some(Item::BuiltinSynth(Some(i))) = e.item {
            self.preview_sound(i as usize);
        }
        self.devices.selected = Some(e.key);
        self.ui_dirty = true;
    }

    /// Double-click: add the device to the selected track. An instrument replaces the selected
    /// instrument track's instrument; with no instrument track selected it gets a new track.
    pub fn tree_activate(&mut self, i: usize) {
        // A folder row (the Synth's) opens and closes on its clicks; dragging it adds it.
        let Some(item) = self.devices.entries.get(i).filter(|e| !e.folder).and_then(|e| e.item.clone()) else { return };
        let selected = self.selected_track.filter(|t| self.project().track(*t).is_some());
        if item.kind() == PluginKind::Instrument
            && !selected.and_then(|t| self.project().track(t)).is_some_and(|t| t.kind == TrackKind::Instrument)
        {
            self.add_item_as_new_track(&item);
            return;
        }
        let Some(t) = selected else {
            self.set_status("Select a track first", 3);
            return;
        };
        self.add_item_to_track(&item, t, None);
    }

    pub fn tree_scroll_by(&mut self, dy: f32) {
        let rows = self.devices.entries.len() as f32;
        let view = self.devices.win.1 - 88.0 - self.bottom_h() - 81.0 - 36.0;
        let max = (TREE_TOP + rows * TREE_ROW + 8.0 - view).max(0.0);
        self.devices.tree_scroll = (self.devices.tree_scroll - dy).clamp(0.0, max);
        self.ui_dirty = true;
    }

    pub fn layout(&self) -> Layout {
        let (w, h) = self.devices.win;
        Layout {
            w,
            h,
            sounds: self.devices.sounds,
            mixer: self.mixer_open,
            assistant: self.assistant_open,
            chat_w: self.chat_w_at(w, self.devices.sounds),
            clip_tab: self.bottom_tab == BottomTab::Clip,
            scroll_y: self.view.scroll_y as f32,
            bottom: self.bottom_h(),
        }
    }

    /// Browser row drag: phase 0 press, 1 move, 2 release (window coordinates).
    pub fn tree_drag(&mut self, i: usize, phase: i32, x: f32, y: f32) {
        match phase {
            0 => {
                self.devices.dnd = self.devices.entries.get(i).and_then(|e| e.item.clone()).map(|item| Dnd {
                    item,
                    start: (x, y),
                    pos: (x, y),
                    active: false,
                });
            }
            1 => {
                if let Some(d) = self.devices.dnd.as_mut() {
                    d.pos = (x, y);
                    if !d.active && ((x - d.start.0).abs() > DRAG_SLOP || (y - d.start.1).abs() > DRAG_SLOP) {
                        d.active = true;
                    }
                    if d.active {
                        self.ui_dirty = true;
                    }
                }
            }
            _ => {
                let Some(d) = self.devices.dnd.take() else { return };
                self.ui_dirty = true;
                if !d.active {
                    return;
                }
                match self.drop_target(x, y, &d.item) {
                    Some(DropTarget::Track(t)) => {
                        self.add_item_to_track(&d.item, t, None);
                    }
                    Some(DropTarget::NewTrack) => {
                        self.add_item_as_new_track(&d.item);
                    }
                    Some(DropTarget::Chain { track, index }) => {
                        let index = index.map(|i| self.chain_device_index(i, None));
                        self.add_item_to_track(&d.item, track, index);
                    }
                    None => {}
                }
            }
        }
    }

    /// Where a browser item dropped at window (x, y) goes.
    pub fn drop_target(&self, x: f32, y: f32, item: &Item) -> Option<DropTarget> {
        let l = self.layout();
        let (tx, tw) = (l.timeline_x(), l.timeline_w());
        let (mx, my, mw, mh) = self.master_rect();
        if item.kind() == PluginKind::Effect && !item.is_note_effect() && x >= mx && x < mx + mw && y >= my && y < my + mh {
            return Some(DropTarget::Track(TrackId::MASTER));
        }
        let (top, bottom) = (78.0 + 66.5, my);
        if x >= tx && x < tx + tw && y >= top && y < bottom {
            return match self.view.track_at(y - top + self.view.tracks_top()).and_then(|i| self.project().tracks.get(i)) {
                Some(t) => Some(DropTarget::Track(t.id)),
                None if item.kind() == PluginKind::Instrument && y >= self.lanes_end_y() => Some(DropTarget::NewTrack),
                None => None,
            };
        }
        if !l.mixer && !l.clip_tab {
            let by = l.bottom_y();
            if x >= PANEL_X + CHAIN_AREA_X && x < l.w - 5.0 && y >= by + 27.0 && y < by + l.bottom_h() {
                let track = self.selected_track?;
                let index = if item.kind() == PluginKind::Effect {
                    Some(self.chain_insert_index(&self.chain_layout_unscrolled().0, x - PANEL_X, None))
                } else {
                    None
                };
                return Some(DropTarget::Chain { track, index });
            }
        }
        None
    }

    /// Window y where the tracks end (the top of the empty area below them).
    pub(crate) fn lanes_end_y(&self) -> f32 {
        let l = self.layout();
        let n = self.project().tracks.len();
        let end = if n == 0 { 0.0 } else { self.view.track_offset(n - 1) + self.view.pitch(n - 1) };
        78.0 + 66.5 + end - l.scroll_y
    }

    /// The empty area below the tracks, where a drop adds a new track.
    pub(crate) fn new_track_rect(&self) -> Option<(f32, f32, f32, f32)> {
        let l = self.layout();
        let (top, bottom) = (78.0 + 66.5, 78.0 + l.top_h() - crate::timeline::MASTER_H);
        let y0 = self.lanes_end_y().max(top);
        (bottom - y0 > 2.0).then_some((l.timeline_x(), y0, l.timeline_w(), bottom - y0))
    }

    /// The master's row at the bottom of the timeline.
    fn master_rect(&self) -> (f32, f32, f32, f32) {
        let l = self.layout();
        let h = self.view.master_h;
        (l.timeline_x(), 78.0 + l.top_h() - h, l.timeline_w(), h)
    }

    pub(crate) fn track_rect(&self, t: TrackId) -> Option<(f32, f32, f32, f32)> {
        if t == TrackId::MASTER {
            return Some(self.master_rect());
        }
        let l = self.layout();
        let i = self.project().track_index(t)?;
        let y = 78.0 + 66.5 + self.view.track_offset(i) - l.scroll_y;
        let (top, bottom) = (78.0 + 66.5, 78.0 + l.top_h() - crate::timeline::MASTER_H);
        let (y0, y1) = (y.max(top), (y + self.view.pitch(i) - 0.5).min(bottom));
        (y1 > y0).then_some((l.timeline_x(), y0, l.timeline_w(), y1 - y0))
    }

    // ---------------------------------------------------------------- chain

    pub(crate) fn chain_view_w(&self) -> f32 {
        (self.devices.win.0 - 2.0 * PANEL_X - CHAIN_AREA_X).max(100.0)
    }

    /// Cards of the selected track WITHOUT scroll or drag offsets:
    /// ((x, card), add_x, x of the built-in Synth's card). x is bottom-panel relative. Note
    /// effects stand before the instrument they play, audio effects after it.
    pub(crate) fn chain_layout_unscrolled(&self) -> (Vec<(f32, DeviceCard)>, f32, Option<f32>) {
        let mut out = Vec::new();
        let Some(t) = self.selected_track.and_then(|t| self.project().track(t)) else { return (out, ADD_X_ALONE, None) };
        let synth = self.synth_track().is_some();
        let synth_folded = synth && t.instrument_plugin.as_ref().is_some_and(|d| d.folded);
        // The built-in Synth is drawn by its own card (src/devices_ui/synth/).
        let inst = if t.kind == TrackKind::Instrument { t.instrument_plugin.as_ref().filter(|d| !is_builtin_synth(d)) } else { None };
        let notes = dstudio_core::builtin::note_effects(&t.devices);
        // A chain that starts with an effect leaves room for the "+" in front of it.
        let starts_with_effect = notes > 0 || (!synth && inst.is_none());
        let mut x = CHAIN_X0 + if starts_with_effect { crate::devices_ui::chain_gaps::FIRST_FX_SHIFT } else { 0.0 };
        for d in &t.devices[..notes] {
            let card = self.card_for(d, false);
            let w = card.width;
            out.push((x, card));
            x += w + CARD_GAP;
        }
        let synth_x = synth.then_some(x);
        if synth {
            x += if synth_folded { crate::devices_ui::modulation::FOLDED_W } else { SYNTH_W } + CARD_GAP;
        }
        let inserts = t.devices.iter().enumerate().skip(notes).map(|(i, d)| (Some(i), d, false));
        for (i, d, instrument) in inst.into_iter().map(|d| (None, d, true)).chain(inserts) {
            // A collapsed chain hides its members; an empty one leaves room for "Add effect".
            if i.and_then(|i| dstudio_core::modulation::head_of(&t.devices, i))
                .is_some_and(|h| t.devices[h].collapsed || t.devices[h].folded)
            {
                continue;
            }
            let card = self.card_for(d, instrument);
            x += card.width + CARD_GAP;
            out.push((x - card.width - CARD_GAP, card));
            if let Some(i) = i
                && dstudio_core::modulation::is_rack(d)
                && !d.collapsed
                && !d.folded
                && dstudio_core::modulation::members(&t.devices, i).is_empty()
            {
                x += crate::devices_ui::modulation::EMPTY_CHAIN_W + CARD_GAP;
            }
        }
        let add_x = if out.is_empty() && !synth { ADD_X_ALONE } else { x };
        (out, add_x, synth_x)
    }

    /// The view model of one device card in the chain: name, format, kind,
    /// load error, latency and editor state (`editor_supported` is false where
    /// the engine cannot open plugin windows).
    fn card_for(&self, d: &Device, instrument: bool) -> DeviceCard {
        let mut card = self.card_body(d, instrument);
        self.card_common(d, &mut card);
        if card.builtin {
            card.editor_open = self.devices.windows.contains(&d.id);
            // Built-ins: only devices with an expanded window show the window button.
            card.has_editor = dstudio_core::builtin::def_of(d).is_some_and(crate::devices_ui::window::has_window);
        }
        card.note_effect = dstudio_core::builtin::is_note_effect(d);
        card.accent_light = crate::devices_ui::modulation::is_light(card.accent);
        card.accent_text = crate::devices_ui::modulation::accent_text(card.accent);
        card
    }

    /// Card of a device window: the card, with the expanded view when the device has one.
    fn window_card(&self, d: &Device) -> DeviceCard {
        let mut card = self.card_for(d, false);
        if let Some(def) = dstudio_core::builtin::def_of(d)
            && let Some(win) = self.window_view(d, def, card.accent)
        {
            card.win = win;
        }
        card
    }

    fn card_body(&self, d: &Device, instrument: bool) -> DeviceCard {
        if let Some(def) = dstudio_core::builtin::def_of(d) {
            return self.builtin_card(d, def);
        }
        let info = self.devices.catalog.find(&d.plugin);
        let raw_error = self.devices.load_errors.iter().find(|(id, _)| *id == d.id).map(|(_, e)| e.as_str()).unwrap_or("");
        let error = if info.is_none() && !raw_error.is_empty() && self.devices.catalog.state == ScanState::Scanning {
            "Scanning plugins…".to_string()
        } else if !raw_error.is_empty() && info.is_none() && self.plugin_failed_scan(&d.plugin) {
            "Plugin failed scanning (see Settings › Plugins)".to_string()
        } else {
            raw_error.to_string()
        };
        let mut card = DeviceCard {
            id: d.id.0 as i32,
            x: 0.0,
            name: d.plugin.name.clone().into(),
            vendor: if d.plugin.vendor.is_empty() { "Unknown vendor".into() } else { d.plugin.vendor.clone().into() },
            format: format_badge(d.plugin.format).into(),
            kind: if instrument { "Instrument".into() } else { "Audio effect".into() },
            enabled: self.device_on_now(d),
            instrument,
            error: error.into(),
            latency: fmt_latency(self.devices.latency.get(&d.id).copied().unwrap_or(0), self.rate).into(),
            has_editor: info.map(|i| i.has_editor).unwrap_or(true),
            editor_supported: EDITORS_SUPPORTED,
            editor_open: self.devices.editors.contains(&d.id),
            dragging: false,
            width: CARD_W,
            ..Default::default()
        };
        self.plugin_body(d, &mut card);
        card
    }

    /// Insert index in the selected track's chain for a card centre at bottom-panel x
    /// (`moving`: the card being dragged, left out of the count). `cards` is the unscrolled layout.
    fn chain_insert_index(&self, cards: &[(f32, DeviceCard)], centre: f32, moving: Option<DeviceId>) -> usize {
        let cx = centre + self.devices.chain_scroll;
        cards.iter().filter(|(_, c)| !c.instrument && Some(DeviceId(c.id as u64)) != moving).filter(|(x, c)| x + c.width / 2.0 < cx).count()
    }

    /// Device position (in the chain without `moving`) of insert index
    /// `visible`: before the card the marker stands at, so the hidden members
    /// of a collapsed or folded chain stay with their head.
    fn chain_device_index(&self, visible: usize, moving: Option<DeviceId>) -> usize {
        let (cards, _, _) = self.chain_layout_unscrolled();
        let Some(t) = self.selected_track.and_then(|t| self.project().track(t)) else { return visible };
        let order: Vec<DeviceId> = t.devices.iter().map(|d| d.id).filter(|id| Some(*id) != moving).collect();
        let anchor = cards
            .iter()
            .map(|(_, c)| c)
            .filter(|c| !c.instrument && Some(DeviceId(c.id as u64)) != moving)
            .nth(visible)
            .map(|c| DeviceId(c.id as u64));
        anchor.and_then(|a| order.iter().position(|x| *x == a)).unwrap_or(order.len())
    }

    /// Marker x (bottom-panel relative, scrolled) for an insert index of a note effect (`note`) or
    /// an audio effect, each of which stays on its side of the instrument. `cards`, `add_x` and
    /// `synth` are the unscrolled layout.
    fn chain_marker_x(
        &self,
        (cards, add_x, synth): (&[(f32, DeviceCard)], f32, Option<f32>),
        note: bool,
        index: usize,
        moving: Option<DeviceId>,
    ) -> f32 {
        let notes = cards.iter().filter(|(_, c)| c.note_effect && Some(DeviceId(c.id as u64)) != moving).count();
        if note && index >= notes {
            let instrument = synth.or(cards.iter().find(|(_, c)| c.instrument).map(|(x, _)| *x));
            return instrument.unwrap_or(add_x) - CARD_GAP / 2.0 - self.devices.chain_scroll;
        }
        let index = if note { index } else { index.max(notes) };
        let inserts: Vec<(f32, f32)> =
            cards.iter().filter(|(_, c)| !c.instrument && Some(DeviceId(c.id as u64)) != moving).map(|(x, c)| (*x, c.width)).collect();
        let first = cards.iter().find(|(_, c)| !c.instrument && !c.note_effect).map(|(x, _)| *x).unwrap_or(add_x);
        let x = match inserts.get(index) {
            Some((x, _)) => x - CARD_GAP / 2.0,
            None => inserts[notes..].last().map(|(x, w)| x + w + CARD_GAP / 2.0).unwrap_or(if synth.is_some() || !cards.is_empty() {
                first - CARD_GAP / 2.0
            } else {
                first - 4.0
            }),
        };
        x - self.devices.chain_scroll
    }

    pub fn chain_scroll_by(&mut self, d: f32) {
        self.devices.chain_scroll -= d;
        self.clamp_chain_scroll();
        self.ui_dirty = true;
    }

    pub(crate) fn clamp_chain_scroll(&mut self) {
        let (_, add_x, _) = self.chain_layout_unscrolled();
        self.clamp_chain_scroll_to(add_x);
    }

    /// `clamp_chain_scroll` for a caller that already has the layout, which builds every card.
    fn clamp_chain_scroll_to(&mut self, add_x: f32) {
        let content = add_x + ADD_W + 8.0 - CHAIN_AREA_X;
        let max = (content - self.chain_view_w()).max(0.0);
        self.devices.chain_scroll = self.devices.chain_scroll.clamp(0.0, max);
    }

    pub fn device_power(&mut self, id: DeviceId) {
        if let Some(d) = self.project().device(id) {
            let enabled = !d.enabled;
            if let Some((t, target)) = self.device_on_target(id)
                && self.auto_switch(Some(t), target, d.enabled)
            {
                return;
            }
            self.execute(Command::SetDeviceEnabled { device: id, enabled });
        }
    }

    /// Whether any plugin window is open.
    #[cfg(target_os = "linux")]
    pub fn has_open_editors(&self) -> bool {
        !self.devices.editors.is_empty()
    }

    /// Open or close the plugin's own window (main thread).
    pub fn device_edit(&mut self, id: DeviceId) {
        if self.project().device(id).is_none() {
            return;
        }
        if self.engine.plugin_editor_is_open(id) {
            self.engine.close_plugin_editor(id);
            self.devices.editors.remove(&id);
        } else {
            match self.engine.open_plugin_editor(id) {
                Ok(()) => {
                    self.devices.editors.insert(id);
                    set_plugin_windows_on_top(self.settings.prefs.general.plugin_windows_on_top);
                }
                Err(e) => self.set_status(format!("Plugin window: {e}"), 5),
            }
        }
        self.ui_dirty = true;
    }

    /// Remove a device (its window is closed first).
    pub fn device_remove(&mut self, id: DeviceId) {
        if self.project().device(id).is_none() {
            return;
        }
        if self.remove_with_members(id) {
            return;
        }
        self.engine.close_plugin_editor(id);
        self.devices.editors.remove(&id);
        self.devices.windows.remove(&id);
        self.execute(Command::RemoveDevice { device: id });
    }

    /// Instrument card "Use built-in Synth".
    pub fn device_use_synth(&mut self) {
        let Some(t) = self.selected_track else { return };
        if self.project().track(t).is_some_and(|t| !t.instrument_plugin.as_ref().is_some_and(is_builtin_synth)) {
            self.add_item_to_track(&Item::BuiltinSynth(None), t, None);
        }
    }

    /// Card header drag: phase 0 press, 1 move, 2 release; window x.
    pub fn device_drag(&mut self, id: DeviceId, phase: i32, x: f32) {
        let is_insert = self.project().find_device(id).is_some_and(|(_, s)| matches!(s, dstudio_core::model::DeviceSlot::Insert(_)));
        match phase {
            0 => self.devices.card_drag = is_insert.then_some(CardDrag { id, start_x: x, cur_x: x, active: false }),
            1 => {
                if let Some(d) = self.devices.card_drag.as_mut() {
                    d.cur_x = x;
                    if (x - d.start_x).abs() > DRAG_SLOP {
                        d.active = true;
                    }
                    self.ui_dirty = true;
                }
            }
            _ => {
                let Some(d) = self.devices.card_drag.take() else { return };
                self.ui_dirty = true;
                if !d.active {
                    return;
                }
                let Some((t, dstudio_core::model::DeviceSlot::Insert(from))) = self.project().find_device(d.id) else { return };
                let track = t.id;
                let (cards, _, _) = self.chain_layout_unscrolled();
                let Some((x0, c)) = cards.iter().find(|(_, c)| c.id as u64 == d.id.0) else { return };
                let centre = x0 - self.devices.chain_scroll + (d.cur_x - d.start_x) + c.width / 2.0;
                let index = self.chain_device_index(self.chain_insert_index(&cards, centre, Some(d.id)), Some(d.id));
                self.move_in_chain(d.id, track, from, index);
            }
        }
    }

    // ---------------------------------------------------------------- Add device card + menus

    /// Items offered for the selected track: effects always, instruments on
    /// instrument tracks.
    fn offered(&self, fmt: Option<PluginFormat>, q: &str) -> Vec<Item> {
        let inst_track = self.selected_track.and_then(|t| self.project().track(t)).is_some_and(|t| t.kind == TrackKind::Instrument);
        let q = q.trim().to_lowercase();
        let mut v = Vec::new();
        if inst_track && fmt.is_none() && (q.is_empty() || "synth".contains(&q) || "built-in".contains(&q)) {
            v.push(Item::BuiltinSynth(None));
        }
        let kinds: &[PluginKind] = if inst_track { &[PluginKind::Instrument, PluginKind::Effect] } else { &[PluginKind::Effect] };
        if fmt.is_none() {
            for d in dstudio_core::builtin::all()
                .iter()
                .filter(|d| dstudio_core::builtin::listed(d) && d.id != dstudio_core::builtin::synth_v2::SYNTH_V2.id)
            {
                if kinds.contains(&d.kind)
                    && (inst_track || !d.is_note_effect())
                    && (q.is_empty()
                        || d.name.to_lowercase().contains(&q)
                        || d.category.to_lowercase().contains(&q)
                        || "built-in".contains(&q))
                {
                    v.push(Item::Builtin(d));
                }
            }
        }
        for k in kinds {
            for p in self.devices.catalog.of_kind(*k) {
                if fmt.is_none_or(|f| f == p.plugin.format) && matches(&q, &p.plugin) {
                    v.push(Item::Plugin(p.plugin.clone()));
                }
            }
        }
        v
    }

    /// "Add device" row: 0 Built-in, 1 Audio Units, 2 VST3, 3 CLAP, 4 Chains, 5 Modulators, 6 MIDI effects.
    pub fn add_category(&mut self, row: usize, x: f32, y: f32) {
        if self.selected_track.is_none() {
            self.set_status("Select a track first", 3);
            return;
        }
        let (label, items): (&str, Vec<Item>) = match row {
            0 => (
                "built-in devices",
                self.offered(None, "")
                    .into_iter()
                    .filter(|i| matches!(i, Item::BuiltinSynth(_) | Item::Builtin(_)) && !i.is_modulator() && !i.is_note_effect())
                    .collect(),
            ),
            MODULATORS_ROW => ("modulators", self.offered(None, "").into_iter().filter(Item::is_modulator).collect()),
            6 => ("MIDI effects on audio tracks", self.offered(None, "").into_iter().filter(Item::is_note_effect).collect()),
            1 => ("Audio Units", self.offered(Some(PluginFormat::AudioUnit), "")),
            2 => ("VST3 plugins", self.offered(Some(PluginFormat::Vst3), "")),
            3 => ("CLAP plugins", self.offered(Some(PluginFormat::Clap), "")),
            _ => return self.chain_folders_menu(None, x, y),
        };
        let mut rows = Vec::new();
        let mut group = None;
        let groups = items.iter().any(|i| i.group() != items[0].group());
        for it in items {
            if groups && group != Some(it.group()) {
                group = Some(it.group());
                rows.push((it.group().to_string(), String::new(), None, !rows.is_empty()));
            }
            let right = match &it {
                Item::BuiltinSynth(_) => "Built-in".to_string(),
                Item::Builtin(d) => d.category.to_string(),
                Item::Plugin(p) => p.vendor.clone(),
                Item::Chain(_) => "Chain".to_string(),
            };
            rows.push((it.name().to_string(), right, Some(MenuPick::Add(it)), false));
        }
        if rows.is_empty() {
            let note = match &self.devices.catalog.state {
                ScanState::Scanning => "Scanning plugins…".to_string(),
                ScanState::Failed(_) => "Plugin scan unavailable".to_string(),
                _ if row == 0 => "No built-in effects yet".to_string(),
                _ => format!("No {label} found"),
            };
            rows.push((note, String::new(), None, false));
        }
        self.devices.menu = Some(DevMenu { pos: (x, y), w: 220.0, rows });
        self.ui_dirty = true;
    }

    /// Instrument selector (inspector "Inst", Synth header ▾): Synth + instrument plugins.
    pub fn open_inst_menu(&mut self, x: f32, y: f32) {
        let Some(t) = self.selected_track.and_then(|t| self.project().track(t)).filter(|t| t.kind == TrackKind::Instrument) else { return };
        let cur = t.instrument_plugin.as_ref().filter(|d| !is_builtin_synth(d)).map(|d| (d.plugin.format, d.plugin.id.clone()));
        let check = |on: bool, s: &str| if on { "✓".to_string() } else { s.to_string() };
        let mut rows = vec![("Synth".to_string(), check(cur.is_none(), "Built-in"), Some(MenuPick::Add(Item::BuiltinSynth(None))), false)];
        for d in dstudio_core::builtin::all()
            .iter()
            .filter(|d| d.kind == PluginKind::Instrument && d.id != dstudio_core::builtin::synth_v2::SYNTH_V2.id)
        {
            let on = cur.as_ref().is_some_and(|(f, id)| *f == PluginFormat::Builtin && id == d.id);
            rows.push((d.name.to_string(), check(on, "Built-in"), Some(MenuPick::Add(Item::Builtin(d))), false));
        }
        let plugins = self.devices.catalog.of_kind(PluginKind::Instrument);
        if !plugins.is_empty() {
            rows.push(("Instrument plugins".to_string(), String::new(), None, true));
        }
        for p in plugins {
            let on = cur.as_ref().is_some_and(|(f, id)| *f == p.plugin.format && *id == p.plugin.id);
            rows.push((
                p.plugin.name.clone(),
                check(on, format_badge(p.plugin.format)),
                Some(MenuPick::Add(Item::Plugin(p.plugin.clone()))),
                false,
            ));
        }
        if self.devices.catalog.state == ScanState::Scanning {
            rows.push(("Scanning plugins…".to_string(), String::new(), None, true));
        }
        // A plugin with extra outputs (spec 033): an audio track for each one not played yet.
        let track = t.id;
        if cur.is_some() && !self.plugin_output_names(track).is_empty() {
            let left = self.unrouted_outputs(track).len();
            let pick = (left > 0).then_some(MenuPick::OutputTracks(track));
            rows.push(("Create Tracks for Outputs".to_string(), left.to_string(), pick, true));
        }
        self.devices.menu = Some(DevMenu { pos: (x, y), w: 220.0, rows });
        self.ui_dirty = true;
    }

    pub fn devmenu_pick(&mut self, i: usize) {
        let Some(m) = self.devices.menu.take() else { return };
        self.ui_dirty = true;
        let item = match m.rows.get(i).and_then(|r| r.2.clone()) {
            Some(MenuPick::Add(item)) => item,
            Some(MenuPick::Sidechain(device, source)) => return self.panel_set_sidechain(device, source),
            Some(MenuPick::OutputTracks(track)) => {
                self.create_output_tracks(track);
                return;
            }
            Some(MenuPick::Preset(device, n)) => return self.panel_load_preset(device, n),
            Some(MenuPick::Choice(device, index, choice)) => return self.panel_choice(device, index, choice),
            Some(MenuPick::View(device, code)) => return self.editor_pick(device, code),
            Some(MenuPick::Window(device, action, value)) => return self.win_action(device, action, value),
            Some(MenuPick::Param(device, param, v)) => return self.panel_pick_param(device, param, v),
            Some(MenuPick::Mode(device, _, mode)) => return self.panel_pick_mode(device, mode),
            Some(MenuPick::Automate(device, p)) => return self.mod_automate(device, p),
            Some(MenuPick::AutomateOn(device)) => return self.mod_automate_on(device),
            Some(MenuPick::AutomateTrack(track, target)) => return self.auto_choose(Some(track), target),
            Some(MenuPick::NewModulator(def, device, p)) => return self.mod_new(def, device, p),
            Some(MenuPick::Link(source, slot, device, p)) => {
                self.mod_link(source, slot, device, p);
                return;
            }
            Some(MenuPick::Unlink(source, i)) => return self.mod_remove(source, i),
            Some(MenuPick::Swap(device, item)) => return self.device_swap(device, item),
            Some(MenuPick::AddModulator(def, device)) => return self.add_modulator_near(def, device),
            Some(MenuPick::AddToChain(head, item)) => return self.add_to_chain(head, item),
            Some(MenuPick::Insert(at, item)) => {
                self.insert_item(at, item);
                return;
            }
            Some(MenuPick::InsertCategory(at, row)) => return self.insert_category_menu(at, row, m.pos.0, m.pos.1),
            Some(MenuPick::InsertChainFolder(at, folder)) => return self.insert_chain_folder_menu(at, &folder, m.pos.0, m.pos.1),
            Some(MenuPick::CardParam(device, id)) => return self.card_toggle_param(device, id),
            Some(
                p @ (MenuPick::ChainFolders(_)
                | MenuPick::ChainFolder(..)
                | MenuPick::ChainReplace(..)
                | MenuPick::ChainSave(_)
                | MenuPick::ChainSaveAs(_)
                | MenuPick::ChainRename(_)
                | MenuPick::ChainUnpack(_)
                | MenuPick::ChainDelete(_)),
            ) => return self.chain_pick(p, m.pos),
            None => return,
        };
        let Some(t) = self.selected_track else { return };
        // Picking the current instrument again is a no-op (no undo step).
        let cur_inst =
            self.project().track(t).and_then(|t| t.instrument_plugin.as_ref()).filter(|d| !is_builtin_synth(d)).map(|d| d.plugin.clone());
        let same = match (&item, &cur_inst) {
            (Item::BuiltinSynth(_), None) => {
                item.kind() == PluginKind::Instrument && self.project().track(t).is_some_and(|t| t.kind == TrackKind::Instrument)
            }
            (Item::Plugin(p), Some(c)) => p.kind == PluginKind::Instrument && p.format == c.format && p.id == c.id,
            (Item::Builtin(d), Some(c)) => d.kind == PluginKind::Instrument && c.format == PluginFormat::Builtin && c.id == d.id,
            _ => false,
        };
        if !same {
            self.add_item_to_track(&item, t, None);
        }
    }

    pub fn devmenu_dismiss(&mut self) {
        self.devices.menu = None;
        self.ui_dirty = true;
    }

    pub fn add_search(&mut self, text: &str) {
        self.devices.add_search = text.to_string();
        self.ui_dirty = true;
    }

    pub fn add_result_pick(&mut self, i: usize) {
        let Some(item) = self.devices.add_results.get(i).cloned() else { return };
        let Some(t) = self.selected_track else { return };
        self.add_item_to_track(&item, t, None);
    }

    // ---------------------------------------------------------------- view models

    /// Pushes the device browser, the drag-and-drop ghost, the device chain
    /// and Settings › Plugins (scan status, the default and configured scan
    /// folders, the found plugins) to the UI.
    pub(crate) fn push_devices(&mut self, s: &Studio) {
        // ---- browser tree ----
        let (entries, mut rows) =
            build_tree(&self.devices.catalog, &self.devices.chains, self.devices.tab, &self.devices.search, &self.devices.expanded);
        for (e, r) in entries.iter().zip(rows.iter_mut()) {
            r.selected = self.devices.selected.as_deref() == Some(e.key.as_str());
        }
        let empty = if !rows.is_empty() {
            String::new()
        } else if !self.devices.search.trim().is_empty() {
            format!("No devices match “{}”", self.devices.search.trim())
        } else {
            String::new()
        };
        self.devices.entries = entries;
        sync_model(&self.tree_model, rows);
        s.set_browser_tab(self.devices.tab as i32);
        if self.files.section == crate::files::SECTION_DEVICES && s.get_browser_search().as_str() != self.devices.search {
            s.set_browser_search(self.devices.search.clone().into());
        }
        s.set_tree_scroll(self.devices.tree_scroll);
        s.set_tree_empty(empty.into());

        // Building the layout builds every card, so one layout serves the drop markers and the chain.
        let (cards, add_x, synth) = self.chain_layout_unscrolled();

        // ---- drag and drop ghost + target ----
        match self.devices.dnd.clone().filter(|d| d.active) {
            Some(d) => {
                s.set_dnd_active(true);
                s.set_dnd_clip_visible(false);
                s.set_dnd_x(d.pos.0);
                s.set_dnd_y(d.pos.1);
                let target = self.drop_target(d.pos.0, d.pos.1, &d.item);
                let ok_kind = |t: TrackId| {
                    (d.item.kind() == PluginKind::Effect && !d.item.is_note_effect())
                        || self.project().track(t).is_some_and(|t| t.kind == TrackKind::Instrument)
                };
                let (ok, rect, marker) = match target {
                    Some(DropTarget::Track(t)) => (ok_kind(t), self.track_rect(t), None),
                    Some(DropTarget::NewTrack) => (true, self.new_track_rect(), None),
                    Some(DropTarget::Chain { track, index }) => {
                        let l = self.layout();
                        let r = (PANEL_X + CHAIN_AREA_X, l.bottom_y() + 27.0, l.w - 2.0 * PANEL_X - CHAIN_AREA_X, l.bottom_h() - 27.0);
                        (
                            ok_kind(track),
                            if index.is_none() { Some(r) } else { None },
                            index.map(|i| self.chain_marker_x((&cards, add_x, synth), d.item.is_note_effect(), i, None)),
                        )
                    }
                    None => (false, None, None),
                };
                s.set_dnd_ok(ok);
                s.set_dnd_label(d.item.name().into());
                s.set_dnd_target_visible(rect.is_some() && ok);
                if let Some((x, y, w, h)) = rect {
                    s.set_dnd_tx(x);
                    s.set_dnd_ty(y);
                    s.set_dnd_tw(w);
                    s.set_dnd_th(h);
                }
                s.set_chain_marker_visible(marker.is_some() && ok);
                if let Some(x) = marker {
                    s.set_chain_marker_x(x);
                }
            }
            None => {
                s.set_dnd_active(false);
                s.set_dnd_target_visible(false);
                s.set_dnd_clip_visible(false);
                s.set_chain_marker_visible(false);
            }
        }

        // ---- device chain ----
        self.clamp_chain_scroll_to(add_x);
        let scroll = self.devices.chain_scroll;
        self.devmm_sync_chain(&cards, add_x, synth);
        self.devices.gaps = self.chain_gaps(&cards, synth);
        let frames: Vec<crate::ChainFrame> = self
            .chain_frames(&cards)
            .into_iter()
            .map(|mut f| {
                f.x -= scroll;
                f.empty_x -= scroll;
                f
            })
            .collect();
        sync_model(&self.chain_frames_model, frames);
        let layout: Vec<(i32, bool, i32)> = cards.iter().map(|(_, c)| (c.id, c.folded, c.modv.kind)).collect();
        if layout != self.devices.card_layout {
            self.devices.card_layout = layout;
            s.set_cards_epoch(s.get_cards_epoch().wrapping_add(1));
        }
        let drag = self.devices.card_drag.filter(|d| d.active);
        if let Some(d) = drag
            && let Some((x0, c)) = cards.iter().find(|(_, c)| c.id as u64 == d.id.0)
        {
            let centre = x0 - scroll + (d.cur_x - d.start_x) + c.width / 2.0;
            let idx = self.chain_insert_index(&cards, centre, Some(d.id));
            s.set_chain_marker_visible(true);
            s.set_chain_marker_x(self.chain_marker_x((&cards, add_x, synth), c.note_effect, idx, Some(d.id)));
        }
        let cards: Vec<DeviceCard> = cards
            .into_iter()
            .map(|(x, mut c)| {
                c.x = x - scroll;
                if let Some(d) = drag
                    && d.id.0 == c.id as u64
                {
                    c.x += d.cur_x - d.start_x;
                    c.dragging = true;
                }
                c
            })
            .collect();
        // Draw the dragged card last (on top).
        let mut cards = cards;
        cards.sort_by_key(|c| c.dragging);
        for (i, c) in cards.iter_mut().enumerate() {
            if let Some(old) = slint::Model::row_data(&*self.cards_model, i) {
                crate::devices_ui::panel::reuse_card_models(&old, c);
            }
        }
        sync_model(&self.cards_model, cards);
        sync_model(&self.chain_gaps_model, self.chain_gap_rows(scroll));
        {
            let fields = &self.devices.panel.fields;
            let mut washes = fields.washes.borrow_mut();
            let n = washes.len();
            washes.retain(|(id, window), _| self.project().device(*id).is_some() && (!*window || self.devices.windows.contains(id)));
            if fields.washes_dirty.replace(false) || washes.len() != n {
                let rows: Vec<crate::PanelWash> = washes
                    .iter()
                    .map(|((id, window), w)| crate::PanelWash {
                        device: id.0 as i32,
                        window: *window,
                        img: w.img.clone(),
                        x: w.rect[0],
                        y: w.rect[1],
                        w: w.rect[2],
                        h: w.rect[3],
                    })
                    .collect();
                s.set_field_washes(slint::ModelRc::from(std::rc::Rc::new(slint::VecModel::from(rows))));
            }
        }
        // Device windows: built-in cards opened from their header stay up across track changes
        // (as plugin windows do) and close with their device.
        let gone: Vec<DeviceId> = self.devices.windows.iter().copied().filter(|id| self.project().device(*id).is_none()).collect();
        for id in gone {
            self.devices.windows.remove(&id);
            self.devices.window_at.remove(&id);
        }
        let mut ids: Vec<DeviceId> = self.devices.windows.iter().copied().collect();
        ids.sort_by_key(|id| id.0);
        let mut wins: Vec<DeviceCard> =
            ids.iter().filter_map(|id| self.project().device(*id).cloned()).map(|d| self.window_card(&d)).collect();
        for (i, c) in wins.iter_mut().enumerate() {
            (c.win_dx, c.win_dy) = self.devices.window_at.get(&DeviceId(c.id as u64)).copied().unwrap_or_default();
            if let Some(old) = slint::Model::row_data(&*self.window_cards_model, i) {
                crate::devices_ui::panel::reuse_card_models(&old, c);
            }
        }
        sync_model(&self.window_cards_model, wins);
        s.set_synth_x(synth.unwrap_or(CHAIN_X0) - scroll);
        s.set_add_device_x(add_x - scroll);
        // Inspector instrument name.
        let sel = self.selected_track.and_then(|t| self.project().track(t));
        let inst = sel
            .and_then(|t| t.instrument_plugin.as_ref())
            .filter(|d| !is_builtin_synth(d))
            .map(|d| d.plugin.name.clone())
            .unwrap_or_else(|| "Synth".into());
        s.set_sel_inst_text(inst.into());

        // ---- Add device search ----
        if s.get_add_search().as_str() != self.devices.add_search {
            s.set_add_search(self.devices.add_search.clone().into());
        }
        self.devices.add_results =
            if self.devices.add_search.trim().is_empty() { Vec::new() } else { self.offered(None, &self.devices.add_search.clone()) };
        let mut results: Vec<MenuItem> = self
            .devices
            .add_results
            .iter()
            .take(9)
            .enumerate()
            .map(|(i, it)| MenuItem {
                swatch: Default::default(),
                label: it.name().into(),
                shortcut: match it {
                    Item::BuiltinSynth(_) | Item::Builtin(_) => "Built-in".into(),
                    Item::Plugin(p) => format_badge(p.format).into(),
                    Item::Chain(_) => "Chain".into(),
                },
                enabled: true,
                separator: false,
                submenu: false,
                y: i as f32 * 22.0,
            })
            .collect();
        if results.is_empty() && !self.devices.add_search.trim().is_empty() {
            results.push(MenuItem {
                swatch: Default::default(),
                label: "No matches".into(),
                shortcut: "".into(),
                enabled: false,
                separator: false,
                submenu: false,
                y: 0.0,
            });
        }
        sync_model(&self.add_results_model, results);

        // ---- popup ----
        match &self.devices.menu {
            Some(m) => {
                let items: Vec<MenuItem> = m
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, (label, right, item, sep))| MenuItem {
                        swatch: Default::default(),
                        label: label.clone().into(),
                        shortcut: right.clone().into(),
                        enabled: item.is_some(),
                        separator: *sep,
                        submenu: false,
                        y: MENU_PAD + i as f32 * MENU_ROW,
                    })
                    .collect();
                let content = MENU_PAD * 2.0 + items.len() as f32 * MENU_ROW;
                s.set_devmenu_content_h(content);
                s.set_devmenu_h(content.min(self.devices.win.1 - 10.0));
                s.set_devmenu_w(m.w);
                s.set_devmenu_x(m.pos.0);
                s.set_devmenu_y(m.pos.1);
                sync_model(&self.devmenu_model, items);
                s.set_devmenu_open(true);
            }
            None => s.set_devmenu_open(false),
        }
        s.set_renaming_device(self.devices.renaming.map_or(-1, |d| d.0 as i32));

        // ---- Settings › Plugins (only while that page is shown) ----
        if !(self.settings.open && self.settings.page == crate::settings::PLUGINS_PAGE) {
            return;
        }
        let cat = &self.devices.catalog;
        let status = match &cat.state {
            ScanState::Idle => "Not scanned yet".to_string(),
            ScanState::Scanning => {
                let p = cat.progress.lock().map(|p| p.clone()).unwrap_or_default();
                if p.is_empty() { "Scanning…".to_string() } else { format!("Scanning… {p}") }
            }
            ScanState::Done => format!(
                "{} plugins found{}{}",
                cat.plugins.len(),
                if cat.from_cache { " (from the scan cache)" } else { "" },
                if cat.fixture.is_some() { " (TEST fixture)" } else { "" }
            ),
            ScanState::Failed(e) => format!("Scan failed: {e}"),
        };
        s.set_plugins_status(status.into());
        s.set_plugins_scanning(cat.state == ScanState::Scanning);
        let home = crate::prefs::home_dir().map(|h| h.display().to_string()).unwrap_or_default();
        let tilde = |d: &Path| {
            let s = d.display().to_string();
            match s.strip_prefix(&home) {
                Some(rest) if !home.is_empty() => format!("~{rest}"),
                _ => s,
            }
        };
        let dirs: Vec<PluginRow> = scan_dirs()
            .into_iter()
            .map(|d| (d, "Default"))
            .chain(configured_scan_dirs())
            // A configured path may be a folder or a single bundle.
            .map(|(d, badge)| PluginRow {
                name: tilde(&d).into(),
                detail: "".into(),
                badge: badge.into(),
                warn: !d.exists() || (badge == "Default" && !d.is_dir()),
            })
            // Custom folders last; `detail` carries the path the remove button names.
            .chain(self.settings.prefs.plugin_folders.iter().map(|f| {
                let d = Path::new(f);
                PluginRow { name: tilde(d).into(), detail: f.into(), badge: CUSTOM_BADGE.into(), warn: !d.is_dir() }
            }))
            .collect();
        sync_model(&self.scan_dirs_model, dirs);
        let mut found: Vec<&PluginInfo> = cat.plugins.iter().collect();
        found.sort_by_key(|p| (format_order(p.plugin.format), p.plugin.vendor.to_lowercase(), p.plugin.name.to_lowercase()));
        let rows: Vec<PluginRow> = found
            .iter()
            .map(|p| PluginRow {
                name: p.plugin.name.clone().into(),
                detail: format!(
                    "{} · {}{}",
                    if p.plugin.vendor.is_empty() { "Unknown vendor" } else { &p.plugin.vendor },
                    if p.plugin.kind == PluginKind::Instrument { "Instrument" } else { "Audio effect" },
                    if p.plugin.version.is_empty() { String::new() } else { format!(" · {}", p.plugin.version) }
                )
                .into(),
                badge: format_badge(p.plugin.format).into(),
                warn: false,
            })
            .collect();
        sync_model(&self.plugin_rows_model, rows);
        let failed: Vec<PluginRow> = cat
            .failed
            .iter()
            .map(|(what, why)| PluginRow { name: what.clone().into(), detail: why.clone().into(), badge: "".into(), warn: true })
            .collect();
        sync_model(&self.plugin_failed_model, failed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Built-in cards show the window button exactly when the device has an expanded window:
    /// effects (the LFO included) do, the Rack does not.
    #[test]
    #[cfg(unix)] // Linux paths; Windows would join them with '\\'
    fn a_flatpak_searches_the_plugin_extensions_and_the_computers_folders() {
        let home = Path::new("/home/u");
        let s = |v: Vec<PathBuf>| v.iter().map(|p| p.display().to_string()).collect::<Vec<_>>();
        assert_eq!(
            s(linux_scan_dirs(Some(home), false)),
            ["/home/u/.vst3", "/usr/lib/vst3", "/usr/local/lib/vst3", "/home/u/.clap", "/usr/lib/clap", "/usr/local/lib/clap"]
        );
        assert_eq!(
            s(linux_scan_dirs(Some(home), true)),
            [
                "/home/u/.vst3",
                "/app/extensions/Plugins/vst3",
                "/run/host/usr/lib/vst3",
                "/run/host/usr/local/lib/vst3",
                "/home/u/.clap",
                "/app/extensions/Plugins/clap",
                "/run/host/usr/lib/clap",
                "/run/host/usr/local/lib/clap",
            ]
        );
    }

    #[test]
    fn builtin_cards_offer_the_window_only_when_there_is_one() {
        for (id, want) in [("delay", true), ("lfo", true), ("trance-gate", true), ("device-rack", false)] {
            let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
            let mut c = Controller::new(engine, dstudio_core::Project::default());
            let def = dstudio_core::builtin::find(id).unwrap();
            let track = c.project().tracks[0].id;
            assert!(c.execute(Command::AddDevice { track, index: None, device: def.instantiate() }), "{id}");
            let d = c.project().tracks[0].devices.last().unwrap().clone();
            let card = c.card_for(&d, false);
            assert!(card.builtin, "{id}");
            assert_eq!(card.has_editor, want, "{id}");
        }
    }

    /// Cost of `push_devices` on a scrolled chain of effects that includes a chain head with members
    /// (`cargo test -p dstudio-app --release bench_push_devices -- --ignored --nocapture`). "push" is the
    /// call alone; "with rows" adds a pointer move, for which Slint rebuilds the rows of replaced models.
    /// Needs a GPU adapter for the window's renderer, but opens no window.
    #[test]
    #[ignore]
    fn bench_push_devices() {
        use slint::platform::femtovg_renderer::FemtoVGWGPURenderer;
        use slint::platform::{Platform, PlatformError, Renderer, WindowAdapter, WindowEvent};
        use slint::{ComponentHandle, Model};
        use std::rc::Rc;

        struct Headless {
            window: slint::Window,
            renderer: FemtoVGWGPURenderer,
        }
        impl WindowAdapter for Headless {
            fn window(&self) -> &slint::Window {
                &self.window
            }
            fn size(&self) -> slint::PhysicalSize {
                slint::PhysicalSize::new(1440, 820)
            }
            fn renderer(&self) -> &dyn Renderer {
                &self.renderer
            }
        }
        struct HeadlessPlatform;
        impl Platform for HeadlessPlatform {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
                let (cfg, _) = crate::gpu::make_wgpu_config()?;
                let slint::wgpu_30::WGPUConfiguration::Manual { instance, device, queue, .. } = cfg else {
                    return Err("expected a manual wgpu configuration".into());
                };
                let renderer = FemtoVGWGPURenderer::new(instance, device, queue)?;
                Ok(Rc::new_cyclic(|w: &std::rc::Weak<Headless>| Headless { window: slint::Window::new(w.clone()), renderer }))
            }
        }
        // Another headless benchmark on this thread may have set its platform already.
        let _ = slint::platform::set_platform(Box::new(HeadlessPlatform));
        let app = crate::AppWindow::new().unwrap();
        let size = slint::LogicalSize::new(1440.0, 820.0);
        app.window().dispatch_event(WindowEvent::Resized { size });

        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        let item = |id: &str| Item::Builtin(dstudio_core::builtin::find(id).unwrap());
        let t = c.project().tracks.iter().find(|t| t.kind == TrackKind::Audio).unwrap().id;
        c.select_track(t);
        c.set_bottom_tab(BottomTab::Devices);
        for id in ["channeleq", "compressor", "delay", "reverb", "device-rack"] {
            c.add_item_to_track(&item(id), t, None);
        }
        let head = c.project().track(t).unwrap().devices.last().unwrap().id;
        for id in ["auto-filter", "chorus", "limiter"] {
            c.add_to_chain(head, item(id));
        }
        c.bind_models(&app);
        c.update_ui(&app);
        app.show().unwrap();

        let s = app.global::<Studio>();
        assert_eq!(s.get_device_cards().row_count(), 8);
        assert_eq!(s.get_chain_frames().row_count(), 1);
        let n = 500;
        // The dragged card's drop marker follows the pointer along the chain.
        let dragged = c.project().track(t).unwrap().devices[2].id;
        for (case, step, drag_step) in [("unchanged", 0.0, None), ("scrolling", 1.0, None), ("dragging a card", 0.0, Some(10.0))] {
            let (mut push, mut rows) = (Vec::with_capacity(n), Vec::with_capacity(n));
            for i in 0..n + 20 {
                c.devices.chain_scroll = 600.0 + step * (i % 40) as f32;
                c.devices.card_drag =
                    drag_step.map(|step| CardDrag { id: dragged, start_x: 0.0, cur_x: step * (i % 40) as f32, active: true });
                let t0 = Instant::now();
                c.push_devices(&s);
                let pushed = t0.elapsed();
                let position = slint::LogicalPosition::new(700.0 + (i % 2) as f32, 700.0);
                app.window().dispatch_event(WindowEvent::PointerMoved { position });
                if i >= 20 {
                    push.push(pushed.as_secs_f64() * 1e6);
                    rows.push(t0.elapsed().as_secs_f64() * 1e6);
                }
            }
            push.sort_by(f64::total_cmp);
            rows.sort_by(f64::total_cmp);
            println!("push_devices, 8 cards, {case}: push {:.1} us, with rows {:.1} us (medians)", push[n / 2], rows[n / 2]);
        }
    }

    #[test]
    fn custom_plugin_folders_are_added_once_and_never_shadow_a_standard_one() {
        let mut v = Vec::new();
        let dir = std::env::temp_dir().join("dstudio-custom-plugins");
        add_plugin_folder(&mut v, &dir).unwrap();
        assert!(add_plugin_folder(&mut v, &dir).is_err(), "added twice");
        assert!(add_plugin_folder(&mut v, &scan_dirs()[0]).is_err(), "a standard folder is already scanned");
        let bad = if cfg!(windows) { "a\"b" } else { "a:b" };
        assert!(add_plugin_folder(&mut v, &std::env::temp_dir().join(bad)).is_err(), "the scanner could not split it");
        assert_eq!(v, [dir.to_string_lossy().into_owned()]);
    }

    fn info(name: &str, vendor: &str, fmt: PluginFormat, kind: PluginKind) -> PluginInfo {
        PluginInfo {
            plugin: PluginRef {
                format: fmt,
                id: format!("id-{name}"),
                path: None,
                name: name.into(),
                vendor: vendor.into(),
                version: String::new(),
                kind,
            },
            has_editor: true,
            audio_inputs: 2,
            audio_outputs: 2,
        }
    }

    fn catalog() -> Catalog {
        Catalog {
            plugins: vec![
                info("AULowpass", "Apple", PluginFormat::AudioUnit, PluginKind::Effect),
                info("AUDelay", "Apple", PluginFormat::AudioUnit, PluginKind::Effect),
                info("Crusher", "Acme", PluginFormat::AudioUnit, PluginKind::Effect),
                info("DLSMusicDevice", "Apple", PluginFormat::AudioUnit, PluginKind::Instrument),
                info("Gain", "DStudio Test", PluginFormat::Vst3, PluginKind::Effect),
                info("Sine", "DStudio Test", PluginFormat::Clap, PluginKind::Instrument),
            ],
            state: ScanState::Done,
            ..Default::default()
        }
    }

    fn labels(rows: &[TreeRow]) -> Vec<(i32, String, String)> {
        rows.iter().map(|r| (r.depth, r.label.to_string(), r.count.to_string())).collect()
    }

    #[test]
    fn effects_tree_groups_by_format_and_au_vendor() {
        let c = catalog();
        let mut open: HashSet<String> = ["e/au", "e/vst3", "e/clap"].iter().map(|s| s.to_string()).collect();
        let (_, rows) = build_tree(&c, &Default::default(), 1, "", &open);
        let l = |d: i32, s: &str, n: &str| (d, s.to_string(), n.to_string());
        // Every built-in effect is listed under Built-in (more arrive with each device family).
        let effects = || dstudio_core::builtin::all().iter().filter(|d| d.kind == PluginKind::Effect && dstudio_core::builtin::listed(d));
        let count = |of: fn(&DeviceDef) -> bool| effects().filter(|d| of(d)).count().to_string();
        let (midi, modulators) = (count(DeviceDef::is_note_effect), count(DeviceDef::is_modulator));
        let built_in = count(|d| !d.is_note_effect() && !d.is_modulator());
        assert_eq!(
            labels(&rows),
            vec![
                l(0, "Built-in", &built_in),
                l(0, "MIDI", &midi),
                l(0, "Modulators", &modulators),
                l(0, "Audio Units", "3"),
                l(1, "Acme", "1"),
                l(1, "Apple", "2"),
                l(0, "VST3", "1"),
                l(1, "Gain", ""),
                l(0, "CLAP", "0")
            ]
        );
        assert_eq!(rows[8].expander, 0, "empty folder has no expander");
        open.insert("e/au/Apple".into());
        open.insert("e/builtin".into());
        let (entries, rows) = build_tree(&c, &Default::default(), 1, "", &open);
        assert!(matches!(&entries[1].item, Some(Item::Builtin(d)) if d.id == "compressor"));
        // One row per built-in effect under the open Built-in folder.
        let n: usize = built_in.parse().unwrap();
        assert_eq!(rows[6 + n].label, "AUDelay");
        assert_eq!(rows[7 + n].label, "AULowpass");
        assert!(rows[7 + n].leaf && rows[7 + n].icon == 2);
        assert!(matches!(&entries[7 + n].item, Some(Item::Plugin(p)) if p.name == "AULowpass"));
    }

    #[test]
    fn instruments_tree_has_builtin_synth_first() {
        let c = catalog();
        let open: HashSet<String> = ["i/builtin", "i/au", "i/au/Apple"].iter().map(|s| s.to_string()).collect();
        let (entries, rows) = build_tree(&c, &Default::default(), 0, "", &open);
        assert_eq!(rows[0].label, "Built-in");
        assert_eq!(entries[1].item, Some(Item::BuiltinSynth(None)));
        assert_eq!(rows[0].count, "4");
        assert_eq!((rows[1].label.as_str(), rows[1].count.as_str(), rows[1].expander), ("Synth", "100", 1));
        assert_eq!([rows[2].label.as_str(), rows[3].label.as_str(), rows[4].label.as_str()], ["Sampler", "Drum Rack", "Pad Sampler"]);
        assert!(matches!(&entries[3].item, Some(Item::Builtin(d)) if d.id == "drum-rack"));
        assert_eq!(rows[5].label, "Audio Units");
        assert_eq!(rows[7].label, "DLSMusicDevice");
    }

    #[test]
    fn synth_folder_opens_into_categories_and_sounds() {
        let c = catalog();
        let open: HashSet<String> = ["i/builtin", "i/b/synth", "i/b/synth/Bass"].iter().map(|s| s.to_string()).collect();
        let (entries, rows) = build_tree(&c, &Default::default(), 0, "", &open);
        assert_eq!((rows[2].label.as_str(), rows[2].count.as_str(), rows[2].depth), ("Bass", "17", 2));
        assert!(matches!(entries[3].item, Some(Item::BuiltinSynth(Some(_)))) && rows[3].depth == 3);
        assert_eq!(rows[20].label, "Keys", "Bass holds 17 sounds");
        // A search finds sounds by name inside their category.
        let (entries, rows) = build_tree(&c, &Default::default(), 0, "analog kick", &HashSet::new());
        assert_eq!(labels(&rows).iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["Built-in", "Synth", "Drums", "Analog Kick"]);
        assert!(matches!(entries[3].item, Some(Item::BuiltinSynth(Some(_)))));
    }

    #[test]
    fn search_filters_and_expands() {
        let c = catalog();
        let (entries, rows) = build_tree(&c, &Default::default(), 1, "lowp", &HashSet::new());
        assert_eq!(labels(&rows).iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["Audio Units", "Apple", "AULowpass"]);
        assert_eq!(rows[0].count, "1");
        assert!(entries[2].item.is_some());
        let (_, rows) = build_tree(&c, &Default::default(), 1, "nothing-matches", &HashSet::new());
        assert!(rows.is_empty());
        // Vendor matches too.
        let (_, rows) = build_tree(&c, &Default::default(), 1, "acme", &HashSet::new());
        assert_eq!(rows.last().unwrap().label, "Crusher");
    }

    #[test]
    fn chains_tab_lists_folders_and_opens_them() {
        let lib = crate::devices_ui::chain_presets::ChainLib::default();
        let (entries, rows) = build_tree(&catalog(), &lib, 2, "", &HashSet::new());
        assert_eq!(rows.len(), dstudio_core::chains::FOLDERS.len(), "closed folders only");
        assert!(entries.iter().all(|e| e.folder));
        let open: HashSet<String> = ["c/Drums".to_string()].into();
        let (entries, _) = build_tree(&catalog(), &lib, 2, "", &open);
        assert!(entries.iter().any(|e| matches!(&e.item, Some(Item::Chain(r)) if r.name == "Punchy Kit")));
        // A search opens every folder and keeps only matching chains.
        let (entries, _) = build_tree(&catalog(), &lib, 2, "glue", &HashSet::new());
        let names: Vec<_> = entries.iter().filter_map(|e| e.item.as_ref().map(|i| i.name().to_string())).collect();
        assert_eq!(names, vec!["Bus Glue".to_string()]);
    }

    #[test]
    fn latency_text() {
        assert_eq!(fmt_latency(0, 48_000.0), "");
        assert_eq!(fmt_latency(480, 48_000.0), "Latency 480 samples (10.0 ms)");
    }

    #[test]
    fn opening_a_project_while_scanning_waits_for_the_scan_then_loads_from_catalogue() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.devices.catalog.state = ScanState::Scanning;

        let track = c.project().tracks[0].id;
        let real_path = dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap").to_string_lossy().into_owned();
        let foreign = PluginRef {
            format: PluginFormat::Clap,
            id: "studio.dstudio.test.gain".into(),
            path: Some("/nonexistent/other-machine/DStudioTestGain.clap".into()),
            name: "DStudio Test Gain".into(),
            vendor: "DStudio".into(),
            version: "1.0.0".into(),
            kind: PluginKind::Effect,
        };
        assert!(c.execute(Command::AddDevice { track, index: None, device: Device::new(foreign) }));
        c.devices_after_open();
        let dev = c.project().tracks[0].devices[0].clone();

        // While the scan is running: not loaded, card shows "Scanning plugins…", no error toast.
        assert!(!c.devices.load_errors.is_empty());
        assert!(c.engine.plugin_params(dev.id).is_empty());
        assert!(!c.status_message().unwrap_or("").contains("could not be loaded"), "{:?}", c.status_message());
        assert_eq!(c.card_for(&dev, false).error, "Scanning plugins…");

        // Scan completes with the local plugin path: republishes and instantiates from catalogue.
        let scanned = PluginRef { path: Some(real_path), ..dev.plugin.clone() };
        c.finish_plugin_scan(Ok(ScanReport {
            plugins: vec![PluginInfo { plugin: scanned, has_editor: false, audio_inputs: 2, audio_outputs: 2 }],
            failed: Vec::new(),
            from_cache: false,
        }));
        assert!(c.devices.load_errors.is_empty(), "{:?}", c.devices.load_errors);
        assert!(c.engine.plugin_load_errors().is_empty());
        assert!(!c.engine.plugin_params(dev.id).is_empty());
        assert_eq!(c.card_for(&dev, false).error, "");
    }

    #[test]
    fn assistant_edit_with_untrusted_plugin_path_cannot_load_library() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        let track = c.project().tracks[0].id;
        let real_path = dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap").to_string_lossy().into_owned();
        let turn_json = serde_json::json!({
            "actions": [{
                "type": "edit",
                "command": {
                    "op": "add_device",
                    "track": track.0,
                    "index": null,
                    "device": {
                        "id": 0,
                        "plugin": {
                            "format": "clap",
                            "id": "studio.dstudio.test.gain",
                            "path": real_path,
                            "name": "DStudio Test Gain",
                            "vendor": "DStudio",
                            "version": "1.0.0",
                            "kind": "effect"
                        },
                        "enabled": true,
                        "state": null,
                        "params": {}
                    }
                }
            }]
        })
        .to_string();
        let turn = dstudio_core::assistant::parse_turn(&turn_json).unwrap();
        let plan = dstudio_core::assistant::plan(&c.doc, dstudio_core::assistant::Mode::Assist, &turn).unwrap();
        dstudio_core::assistant::commit(&mut c.doc, &plan).unwrap();
        c.after_change();

        let dev = c.project().tracks[0].devices.last().unwrap().id;
        assert!(c.engine.plugin_params(dev).is_empty(), "arbitrary plugin path from assistant edit must not load");
        assert!(c.engine.plugin_load_errors().iter().any(|(id, _)| *id == dev));
    }
}
