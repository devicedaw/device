//! Expanded device windows: the large view a built-in effect opens from the
//! arrow in its card header (ui/device_window.slint).
//!
//! A window is the same device as its card, laid out at window size: a top
//! bar (power and name, preset, header pill groups), a large display with the
//! device's own picture, In / Out meters beside it, and raised control cards
//! below. Everything is placed here in window-content points (the window kit's
//! 1x geometry, scaled by the panel zoom Z) and handed to Slint as flat lists
//! of boxes, pills, knobs and texts, so one Slint component draws every
//! device's window.
//!
//! Control cards follow the kit's gutter row: clusters of fixed width share
//! the card's free width as equal gutters (half a gutter at either end), with
//! a hairline rule in the middle of every inner gutter.

mod actions;
mod auto_filter;
mod controls;
mod dynamics;
mod effects;
mod eq;
mod fields;

use crate::controller::Controller;
use crate::devices_ui::model;
use crate::devices_ui::panel::{Z, s};
use crate::{PanelCanvas, PanelKnob, PanelText, PanelTick, WinBox, WinMeter, WinPill, WinView};
use dstudio_core::builtin::{DeviceDef, View};
use dstudio_core::{Device, DeviceId};
use slint::Color;
use std::collections::HashMap;
use std::time::Instant;

/// Window content width (pt).
pub(crate) const WIN_W: f32 = 960.0;
/// Content inset of the display row and the control cards.
const INSET: f32 = 16.0;
/// Width the Ducker's Key meter adds before In and Out.
const KEY_METER_W: f32 = 60.0;
/// Width of the meter strip right of the display (and the gap before it).
const METERS_W: f32 = 136.0;
const METERS_GAP: f32 = 12.0;
/// Display plot margins (left ruler, right clearance, meter label block, axis + legend).
pub(crate) const PLOT_L: f32 = 48.0;
const PLOT_R: f32 = 16.0;
pub(crate) const PLOT_T: f32 = 22.0;
pub(crate) const PLOT_B: f32 = 40.0;
/// Meter scale: +12 dB at the top of the column, -50 dB at its foot, 0 dB between.
const METER_TOP_DB: f32 = 12.0;
const METER_MIN_DB: f32 = -50.0;
const METER_TICKS: [f32; 7] = [12.0, 6.0, 0.0, -12.0, -24.0, -36.0, -48.0];

const TEXT: Color = Color::from_rgb_u8(0xe5, 0xe5, 0xe8);

/// Pill kinds (ui/device_window.slint WinPillView).
const PILL_CHOICE: i32 = 0;
const PILL_BAND: i32 = 1;
const PILL_TOGGLE: i32 = 2;
const PILL_PICKER: i32 = 3;
const PILL_ACTION: i32 = 5;

/// Box kinds.
const BOX_CARD: i32 = 0;
const BOX_RULE: i32 = 1;
const BOX_TRACK: i32 = 2;
const BOX_HEADER_RULE: i32 = 3;
const BOX_DISPLAY: i32 = 4;
/// Left edge of the Trance Gate's envelope display and card (its ring panel is left of it).
const TG_DISPLAY_X: f32 = 304.0;

/// Window actions (Studio.win-action, MenuPick::Window).
pub(crate) const ACT_SECTION: i32 = 1;
pub(crate) const ACT_TAME_BAND: i32 = 2;
pub(crate) const ACT_BAND_ON: i32 = 3;
pub(crate) const ACT_LISTEN: i32 = 4;
pub(crate) const ACT_SELECT_BAND: i32 = 5;
/// Character EQ: the selected band's drive step (Off, Low, Medium, High).
pub(crate) const ACT_DRIVE: i32 = 6;
/// Band drive steps, in percent.
const DRIVE_STEPS: [f32; 4] = [0.0, 25.0, 50.0, 75.0];
/// The analyser's view (value: index into Pre, Post, Off).
pub(crate) const ACT_ANALYZER: i32 = 7;
/// The analyser's Hold view latch.
pub(crate) const ACT_HOLD: i32 = 8;
/// Character Mod: play the next take (seed).
pub(crate) const ACT_SEED: i32 = 9;
/// Dynamics windows: the history's length (value: index into 1 s, 4 s, 10 s).
pub(crate) const ACT_SPAN: i32 = 10;
/// Mastering Limiter: the loudness target (value: index into window_dynamics::TARGETS).
pub(crate) const ACT_TARGET: i32 = 11;
/// Mastering Limiter: restart the loudness measurement.
pub(crate) const ACT_LOUD_RESET: i32 = 12;
/// Multiband Compressor: the band the rack card edits (value: 0 Low, 1 Mid, 2 High).
pub(crate) const ACT_MB_BAND: i32 = 13;
/// Field devices (Delay, Echo, Reverb): the display's view (value: index into the card's views).
pub(crate) const ACT_VIEW: i32 = 14;
/// Delay: the repeat-EQ band the rack edits (value: 0..6).
pub(crate) const ACT_DELAY_BAND: i32 = 15;
/// Spectrum: clear the window's history.
pub(crate) const ACT_SPEC_RESET: i32 = 16;
const PILL_GHOST: i32 = 6;
/// Character Mod's Mode parameter of each circuit (Ensemble has none).
const CM_MODES: [Option<&str>; 11] = dstudio_core::builtin::character_mod::MODE_PARAMS;
const PILL_GHOST_LATCH: i32 = 7;
/// A momentary latch: on while held (Echo's Throw).
const PILL_MOMENTARY: i32 = 8;
/// panel-menu code of the band picker (a menu of the EQ's bands).
pub(crate) const MENU_BANDS: i32 = -3;
/// Panel-menu code of the analyser view picker (Character EQ).
pub(crate) const MENU_ANALYZER: i32 = -4;
/// Panel-menu code of the loudness target picker (Mastering Limiter).
pub(crate) const MENU_TARGET: i32 = -5;
/// Panel-menu code of the Multiband Compressor's band picker.
pub(crate) const MENU_MB_BAND: i32 = -6;
/// The Multiband Compressor's bands, as its band picker names them.
const MB_BANDS: [&str; 3] = ["Low", "Mid", "High"];
/// Height (units at twice the card's scale) of the Tuner window's picture: it puts the bar
/// across the middle of the display.
const TUNER_WIN_H: f32 = 194.0;
/// Width of the waveshaper and Bit Crusher windows.
const WAVE_W: f32 = 960.0;
/// Panel-menu code of the Delay's repeat-EQ band picker.
pub(crate) const MENU_DELAY_BAND: i32 = -7;
/// Panel-menu code of the Ducker's Trigger.
pub(crate) const MENU_TRIGGER: i32 = -8;

/// Character Compressor models (its `model` choices).
const CC_CLEAN: i32 = 0;
const CC_OPTO: i32 = 4;
const CC_RMS_VCA: i32 = 5;

/// Devices with an expanded window.
pub(crate) fn has_window(def: &DeviceDef) -> bool {
    matches!(
        def.id,
        "auto-filter"
            | "channeleq"
            | "character-eq"
            | "depth-eq"
            | "transient-shaper"
            | "multiband-compressor"
            | "delay"
            | "reverb"
            | "echo"
    ) || is_wave_window(def)
        || matches!(
            def.id,
            "utility"
                | "widener"
                | "tuner"
                | "spectrum"
                | "trance-gate"
                | "pitch-shifter"
                | "grains"
                | "weave"
                | "pitch-corrector"
                | "shaper"
                | "ducker"
                | "voice-shifter"
                | "lfo"
        )
        || is_repair_window(def)
        || def.id == "bitcrusher"
        || is_field_window(def)
        || is_dynamics_window(def)
}

/// The restoration graphs drawn at window size (src/devices_ui/panel_graph.rs).
fn is_repair_window(def: &DeviceDef) -> bool {
    matches!(def.id, "deesser" | "dehummer" | "denoiser" | "carve")
}

/// Windows of the level-history family (src/devices_ui/window_dynamics.rs).
fn is_dynamics_window(def: &DeviceDef) -> bool {
    crate::devices_ui::window_dynamics::spec(def.id).is_some()
}

/// Windows of the waveshaper family (src/devices_ui/window_wave.rs).
fn is_wave_window(def: &DeviceDef) -> bool {
    matches!(def.id, "distortion" | "tapesaturation" | "soft-clipper" | "declipper")
}

/// Height of the Shaper's lane tabs between the top bar and its display.
const SH_TABS_H: f32 = 48.0;

/// Windows of the plotted-field family (motion and response pictures).
fn is_field_window(def: &DeviceDef) -> bool {
    matches!(def.id, "tremolo" | "autopanner" | "chorus" | "flanger" | "phaser" | "ring-mod" | "character-mod")
}

/// The frame of a device's window: content width, display box (x, y, w, h), the
/// display's plot insets (left, top, right, bottom) and its meter strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Kit {
    pub w: f32,
    pub display: (f32, f32, f32, f32),
    pub plot: (f32, f32, f32, f32),
    /// The narrow strip (114 wide, columns of 54) of the field windows; else the EQs' 136.
    narrow: bool,
    /// Height of the meter strip when it runs past the display (0: the display's).
    meters_h: f32,
}

/// Field windows: a display 152 narrower than the window, a 12 pt gap to the control card.
fn field_kit(w: f32, display_h: f32, left: f32, bottom: f32) -> Kit {
    Kit { w, display: (INSET, 52.0, w - 152.0, display_h), plot: (left, 25.0, 8.0, bottom), narrow: true, meters_h: 0.0 }
}

impl Kit {
    fn with_plot_top(mut self, t: f32) -> Kit {
        self.plot.1 = t;
        self
    }
    fn with_plot_right(mut self, r: f32) -> Kit {
        self.plot.2 = r;
        self
    }
}

pub(crate) fn kit(def: &DeviceDef) -> Kit {
    let eq = |y: f32, h: f32| Kit {
        w: WIN_W,
        display: (INSET, y, WIN_W - 2.0 * INSET - METERS_W - METERS_GAP, h),
        plot: (PLOT_L, PLOT_T, PLOT_R, PLOT_B),
        narrow: false,
        meters_h: 0.0,
    };
    match def.id {
        "character-eq" => eq(52.0, 346.0),
        // Depth EQ: the stage over its Hz axis, the dB ladder left of it, the legend below.
        "depth-eq" => Kit { w: 1048.0, display: (INSET, 56.0, 868.0, 456.0), plot: (48.0, 23.0, 16.0, 40.0), ..eq(56.0, 456.0) },
        // Delay: the field fills the display under its caption band.
        "delay" => Kit { plot: (8.0, 25.0, 8.0, 8.0), ..eq(56.0, 450.0) },
        // Echo: the tape strip above a display of the tail.
        "echo" => Kit { plot: (8.0, 25.0, 8.0, 8.0), ..eq(160.0, 354.0) },
        // Reverb: a 1200 pt window; the tail picture fills the display.
        "reverb" => Kit { w: 1200.0, display: (INSET, 56.0, 1020.0, 510.0), plot: (8.0, 8.0, 8.0, 8.0), narrow: false, meters_h: 0.0 },
        // Transient Shaper: the scope fills the display; its legend sits on the caption row.
        "transient-shaper" => field_kit(880.0, 228.0, 8.0, 8.0),
        // Multiband: the band field over the dB ladder, its Hz axis and legend below.
        "multiband-compressor" => field_kit(WIN_W, 336.0, 52.0, 43.0),
        // Pitch Shifter: the semitone field over its axis, the formant strip and legend.
        "pitch-shifter" => field_kit(1200.0, 514.0, 12.0, 8.0),
        // Shaper: the lane tabs above the display (its canvas starts at the tabs, y 52).
        "shaper" => Kit { w: 1200.0, display: (INSET, 100.0, 1048.0, 466.0), plot: (0.0, 0.0, 0.0, 0.0), narrow: true, meters_h: 0.0 },
        // Ducker: the curve fills the display, the ready shapes in a row below it.
        "ducker" => Kit { w: 960.0, display: (INSET, 56.0, 742.0, 253.0), plot: (0.0, 0.0, 0.0, 0.0), narrow: true, meters_h: 0.0 },
        // Voice Shifter: the sung note over the keys; the meters run down past the dials' card.
        "voice-shifter" => {
            Kit { w: 640.0, display: (INSET, 52.0, 482.0, 234.0), plot: (0.0, 0.0, 0.0, 0.0), narrow: true, meters_h: 346.0 }
        }
        // LFO: two cycles of the wave across the whole width (it has no meters).
        "lfo" => Kit {
            w: 960.0,
            display: (INSET, 52.0, 960.0 - 2.0 * INSET, 360.0),
            plot: (12.0, 25.0, 12.0, 25.0),
            narrow: true,
            meters_h: 0.0,
        },
        // Pitch Corrector: the trace fills the display.
        "pitch-corrector" => field_kit(1200.0, 514.0, 12.0, 8.0).with_plot_top(8.0),
        // Grains: the buffer over its time axis, the pitch axis down its right edge.
        "grains" => field_kit(1200.0, 402.0, 16.0, 24.0).with_plot_right(70.0),
        // Weave: its buffer over the time axis, the pitch axis at the right.
        "weave" => Kit { w: 960.0, display: (INSET, 52.0, 780.0, 262.0), plot: (16.0, 25.0, 40.0, 25.0), narrow: true, meters_h: 0.0 },
        // Waveshapers: the transfer square and the wave over a dB axis and legend.
        "distortion" | "tapesaturation" | "soft-clipper" => field_kit(WAVE_W, 454.0, 60.0, 44.0),
        // De-Esser, De-Hummer, De-Noiser: the graph over its ladder, the axis and legend below
        // (its plot is crate::devices_ui::panel_graph::WIN_PLOT).
        "deesser" | "dehummer" | "denoiser" => field_kit(1200.0, 510.0, 46.0, 44.0),
        // Carve: its scale left of the plot, the axis and legend below.
        "carve" => Kit { w: 864.0, display: (INSET, 56.0, 684.0, 344.0), plot: (48.0, 22.0, 16.0, 40.0), narrow: true, meters_h: 0.0 },
        // De-Clipper: the same picture on the wider face.
        "declipper" => field_kit(1200.0, 510.0, 60.0, 44.0),
        // Utility: three cards and no display; the meters run the window's height.
        "utility" => Kit { w: 1200.0, display: (INSET, 52.0, 1042.0, 630.0), plot: (0.0, 0.0, 0.0, 0.0), narrow: true, meters_h: 0.0 },
        // Stereo Widener: the field over the correlation lane.
        // Spectrum: the analyser across the display, one Level meter beside it.
        "spectrum" => Kit { w: 1200.0, display: (INSET, 52.0, 1108.0, 514.0), plot: (36.0, 32.0, 42.0, 34.0), narrow: true, meters_h: 0.0 },
        // Trance Gate: the envelope across the display right of the ring panel; no meters.
        "trance-gate" => {
            Kit { w: 1200.0, display: (TG_DISPLAY_X, 56.0, 880.0, 516.0), plot: (0.0, 0.0, 0.0, 0.0), narrow: true, meters_h: 0.0 }
        }
        // Tuner: the bar across a tall display, one In meter beside it.
        "tuner" => Kit { w: 1200.0, display: (INSET, 52.0, 1108.0, 550.0), plot: (0.0, 0.0, 0.0, 0.0), narrow: true, meters_h: 0.0 },
        // Its meters run down past the card, as the Bit Crusher's.
        "widener" => Kit { w: 1200.0, display: (INSET, 52.0, 1042.0, 514.0), plot: (36.0, 25.0, 12.0, 8.0), narrow: true, meters_h: 630.0 },
        // Bit Crusher: one crushed cycle fills the display.
        "bitcrusher" => Kit { meters_h: 575.0, ..field_kit(WAVE_W, 454.0, 8.0, 8.0) },
        "tremolo" => field_kit(WIN_W, 234.0, 60.0, 44.0),
        "autopanner" => field_kit(WIN_W, 234.0, 40.0, 44.0),
        "chorus" | "flanger" => field_kit(WIN_W, 354.0, 56.0, 44.0),
        "phaser" => field_kit(WIN_W, 374.0, 56.0, 44.0),
        "ring-mod" => field_kit(860.0, 254.0, 40.0, 29.0),
        "character-mod" => field_kit(WIN_W, 222.0, 60.0, 44.0),
        // The level-history family: the plot's ladder in a 52 pt column, the caption band above.
        "compressor" | "limiter" | "gate" => field_kit(WIN_W, 394.0, 52.0, 6.0),
        "glue-compressor" => field_kit(WIN_W, 282.0, 52.0, 6.0),
        "character-compressor" | "mastering-limiter" => field_kit(WIN_W, 342.0, 52.0, 6.0),
        _ => eq(56.0, 394.0),
    }
}

/// Size of the display plot of a device's window (px at the panel zoom).
pub(crate) fn plot_size(def: &DeviceDef) -> Option<(f32, f32)> {
    has_window(def).then(|| {
        let k = kit(def);
        let (_, _, w, h) = k.display;
        ((w - k.plot.0 - k.plot.2) * Z, (h - k.plot.1 - k.plot.3) * Z)
    })
}

/// Window UI state that is not part of the device (not saved).
#[derive(Debug, Default)]
pub(crate) struct WinUi {
    /// Character EQ: section of the lower card (0 Band, 1 Dynamics, 2 Warmth, 3 Valve, 4 Tame).
    section: HashMap<DeviceId, usize>,
    /// Character EQ: tamer band shown in the Tame section.
    tame_band: HashMap<DeviceId, usize>,
    /// In / Out meters of open windows.
    meters: HashMap<DeviceId, Meters>,
    /// Analyser view per window (absent = Post).
    analyzer: HashMap<DeviceId, Analyzer>,
    /// Windows whose analyser frame is held (Hold view).
    held: std::collections::HashSet<DeviceId>,
    /// Analyser frames of open windows.
    spectra: HashMap<DeviceId, Spectrum>,
    clock: Option<Instant>,
    /// Level histories of the open dynamics windows, and the window each shows (s).
    history: HashMap<DeviceId, std::collections::VecDeque<crate::devices_ui::window_dynamics::Sample>>,
    span: HashMap<DeviceId, f32>,
    /// Mastering Limiter: loudness target per window, and where its measurement restarts (s).
    target: HashMap<DeviceId, usize>,
    loud_from: HashMap<DeviceId, f64>,
    /// Start of the histories' clock.
    epoch: Option<Instant>,
    /// The Ducker's key level in its open windows.
    key: HashMap<DeviceId, Meters>,
    /// Stereo Widener: input and output correlation of the open windows.
    pub(crate) corr: HashMap<DeviceId, std::collections::VecDeque<crate::devices_ui::window_widener::CorrSample>>,
    /// Spectrum: the frames each open window keeps for its 3D and Split views.
    pub(crate) spec: HashMap<DeviceId, crate::devices_ui::window_spectrum::SpecHistory>,
}

/// Which signal a window's analyser shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Analyzer {
    Pre,
    #[default]
    Post,
    Off,
}

impl Analyzer {
    const ALL: [Analyzer; 3] = [Analyzer::Pre, Analyzer::Post, Analyzer::Off];

    fn label(self) -> &'static str {
        match self {
            Analyzer::Pre => "Pre",
            Analyzer::Post => "Post",
            Analyzer::Off => "Off",
        }
    }

    /// The engine's analyser mode (0 off, 1 input, 2 output).
    fn engine_mode(self) -> u8 {
        match self {
            Analyzer::Pre => 1,
            Analyzer::Post => 2,
            Analyzer::Off => 0,
        }
    }
}

/// The level of an analyser bin with nothing in it (dBFS).
pub(crate) const SPECTRUM_FLOOR_DB: f32 = -90.0;

/// The frame a window's analyser draws: follows the engine's newest frame with an attack
/// and release, falls to the floor at a fixed rate once frames stop, stands still while held.
#[derive(Debug, Clone, Default)]
struct Spectrum {
    shown: Vec<f32>,
    target: Vec<f32>,
    seq: u64,
    /// Seconds since the last new frame.
    since_frame: f32,
}

impl Spectrum {
    const ATTACK: f32 = 0.045;
    const RELEASE: f32 = 0.190;
    const DECAY_DB: f32 = 42.0;
    /// Frames arrive every ~20 ms while audio runs; longer than this without one is silence.
    const STALE: f32 = 0.15;

    /// One poll: `frame` is a new engine frame (if any), `dt` seconds since the last poll.
    /// Returns whether the shown frame moved.
    fn advance(&mut self, frame: Option<&[f32]>, dt: f32, held: bool) -> bool {
        if let Some(f) = frame {
            self.target.clear();
            self.target.extend(f.iter().map(|v| if v.is_finite() { v.max(SPECTRUM_FLOOR_DB) } else { SPECTRUM_FLOOR_DB }));
            if self.shown.len() != self.target.len() {
                self.shown = vec![SPECTRUM_FLOOR_DB; self.target.len()];
            }
            self.since_frame = 0.0;
        } else {
            self.since_frame += dt;
        }
        if held {
            return false;
        }
        let mut moved = false;
        if self.since_frame < Self::STALE {
            let (ka, kr) = (1.0 - (-dt / Self::ATTACK).exp(), 1.0 - (-dt / Self::RELEASE).exp());
            for (s, t) in self.shown.iter_mut().zip(&self.target) {
                let next = *s + (t - *s) * if *t > *s { ka } else { kr };
                moved |= (next - *s).abs() > 0.01;
                *s = next;
            }
        } else {
            let step = Self::DECAY_DB * dt;
            for s in &mut self.shown {
                if *s > SPECTRUM_FLOOR_DB {
                    *s = (*s - step).max(SPECTRUM_FLOOR_DB);
                    moved = true;
                }
            }
        }
        moved
    }

    /// Whether anything is above the floor (the wash, its legend entry and the held badge
    /// show only then).
    fn on_screen(&self) -> bool {
        self.shown.iter().any(|v| *v > SPECTRUM_FLOOR_DB)
    }
}

/// Ballistics of one window's In / Out meters (linear amplitude), per channel.
#[derive(Debug, Clone)]
struct Meters {
    /// [in L, in R, out L, out R]
    level: [f32; 4],
    hold: [f32; 4],
    /// Seconds since each hold last rose.
    held_for: [f32; 4],
    /// Seconds since a channel of the pair last went over full scale (in, out).
    since_clip: [f32; 2],
}

impl Meters {
    const ATTACK: f32 = 0.005;
    const RELEASE: f32 = 0.120;
    const HOLD: f32 = 1.5;
    const DECAY_DB: f32 = 20.0;
    const CLIP_HOLD: f32 = 0.25;

    fn new() -> Self {
        Meters { level: [0.0; 4], hold: [0.0; 4], held_for: [0.0; 4], since_clip: [f32::INFINITY; 2] }
    }

    /// One poll: raw peaks since the last one, `dt` seconds later.
    fn push(&mut self, raw: [f32; 4], dt: f32) {
        let dt = if dt.is_finite() && dt > 0.0 { dt.min(0.1) } else { 0.0 };
        let (att, rel) = (1.0 - (-dt / Self::ATTACK).exp(), 1.0 - (-dt / Self::RELEASE).exp());
        for (i, &raw) in raw.iter().enumerate() {
            let r = if raw.is_finite() { raw.max(0.0) } else { 0.0 };
            let c = if r > self.level[i] { att } else { rel };
            self.level[i] += (r - self.level[i]) * c;
            if self.level[i] < 1e-4 {
                self.level[i] = 0.0;
            }
            if r >= self.hold[i] {
                self.hold[i] = r;
                self.held_for[i] = 0.0;
            } else {
                self.held_for[i] += dt;
                if self.held_for[i] > Self::HOLD && self.hold[i] > 0.0 {
                    let db = 20.0 * self.hold[i].log10() - Self::DECAY_DB * dt;
                    self.hold[i] = if db <= METER_MIN_DB { 0.0 } else { 10f32.powf(db / 20.0) };
                }
            }
        }
        for (k, since) in self.since_clip.iter_mut().enumerate() {
            if raw[2 * k] > 1.0 || raw[2 * k + 1] > 1.0 {
                *since = 0.0;
            } else {
                *since += dt;
            }
        }
    }
}

/// The drive step a band's drive (percent) sits on: 0 Off, 1 Low, 2 Medium, 3 High;
/// `usize::MAX` (no pill lit) for a value between steps, as a preset can hold.
fn drive_step(pct: f32) -> usize {
    DRIVE_STEPS.iter().position(|s| (s - pct).abs() < 0.01).unwrap_or(usize::MAX)
}

/// Position of a level on the meter's -50..0 dB column (0 = foot, 1 = 0 dB).
fn meter_norm(lin: f32) -> f32 {
    if lin <= 0.0 {
        return 0.0;
    }
    ((20.0 * lin.log10() - METER_MIN_DB) / -METER_MIN_DB).clamp(0.0, 1.0)
}

/// Readout under a meter: the held peak of the louder channel.
fn meter_text(lin: f32) -> String {
    if lin <= 10f32.powf(METER_MIN_DB / 20.0) {
        return "\u{2212}\u{221e} dB".into();
    }
    let db = 20.0 * lin.log10();
    let t = format!("{:.1} dB", db.abs());
    if db < -0.05 {
        format!("\u{2212}{t}")
    } else if db > 0.05 {
        format!("+{t}")
    } else {
        "0.0 dB".into()
    }
}

/// Places clusters of the given widths in a card [x, x + w] with equal gutters.
/// Returns each cluster's left edge and the x of every inner rule.
fn gutter(x: f32, w: f32, widths: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let n = widths.len().max(1) as f32;
    let gap = ((w - widths.iter().sum::<f32>()) / n).max(0.0);
    let mut at = x + gap / 2.0;
    let mut xs = Vec::new();
    let mut rules = Vec::new();
    for (i, cw) in widths.iter().enumerate() {
        if i > 0 {
            rules.push(at - gap / 2.0);
        }
        xs.push(at);
        at += cw + gap;
    }
    (xs, rules)
}

/// Width of a pill holding `label` (12 pt medium text plus 12 on either side). The
/// window kit's own labels are measured; anything else is estimated from the
/// card's value face.
fn pill_w(label: &str) -> f32 {
    match label {
        "12 dB/oct" => 76.5,
        "24 dB/oct" => 79.2,
        "6 dB/oct" => 71.8,
        "LP" => 38.3,
        "HP" => 40.4,
        "BP" => 39.3,
        "Notch" => 57.8,
        "DJ" => 39.3,
        "Free" => 48.8,
        "Sync" => 52.3,
        "1" => 28.9,
        "2" | "5" => 31.3,
        "3" | "8" => 31.4,
        "4" => 31.8,
        "6" | "9" => 31.5,
        "7" => 30.8,
        "10" => 36.5,
        "11" => 33.7,
        "12" => 36.1,
        "Band" => 52.9,
        "Dynamics" => 79.7,
        "Warmth" => 68.3,
        "Valve" => 54.9,
        "Tame" => 55.0,
        "Off" | "On" => 41.5,
        "2x" => 37.8,
        "Lo" => 37.8,
        "Hi" => 35.7,
        "4x" => 38.3,
        _ => (crate::text_measure::value_width(label) * 1.2 + 24.0).ceil(),
    }
}

/// A window being built: everything in content points until `finish` scales it.
struct Builder {
    accent: Color,
    /// Window content width.
    w: f32,
    /// Left edge of the control cards (INSET; the Trance Gate's start right of its ring panel).
    left: f32,
    boxes: Vec<WinBox>,
    pills: Vec<WinPill>,
    knobs: Vec<PanelKnob>,
    texts: Vec<PanelText>,
    square: PanelCanvas,
}

fn accent_of(b: &Builder) -> Color {
    b.accent
}

impl Builder {
    fn new(accent: Color, w: f32) -> Self {
        Builder {
            accent,
            w,
            left: INSET,
            boxes: Vec::new(),
            pills: Vec::new(),
            knobs: Vec::new(),
            texts: Vec::new(),
            square: PanelCanvas::default(),
        }
    }

    fn rect(&mut self, kind: i32, x: f32, y: f32, w: f32, h: f32) {
        self.boxes.push(WinBox { kind, x: x * Z, y: y * Z, w: w * Z, h: h * Z });
    }

    /// Caption centred under a control column (the knob name line).
    fn name(&mut self, x: f32, w: f32, y: f32, text: &str, dim: bool) {
        self.texts.push(PanelText {
            x: (x - 8.0) * Z,
            y: y * Z,
            w: (w + 16.0) * Z,
            h: 16.0 * Z,
            text: s(text),
            color: if dim { Color::from_argb_u8(0x8c, 0xe5, 0xe5, 0xe8) } else { TEXT },
            size: 12.0 * Z,
            weight: 600,
            align: 1,
        });
    }

    fn pill(&mut self, kind: i32, param: i32, index: i32, x: f32, y: f32, w: f32, label: &str, active: bool) -> &mut WinPill {
        self.pills.push(WinPill { kind, param, index, x: x * Z, y: y * Z, w: w * Z, label: s(label), active, ..Default::default() });
        self.pills.last_mut().expect("just pushed")
    }

    /// A pill row on its track: `items` are (label, active, index); returns the row width.
    /// gap: space between pills (the header's groups use 8, card rows 2).
    fn pill_row(&mut self, kind: i32, param: i32, x: f32, y: f32, items: &[(String, bool, i32)], gap: f32, track: bool) -> f32 {
        let w: f32 = items.iter().map(|(l, _, _)| pill_w(l)).sum::<f32>() + gap * (items.len().saturating_sub(1)) as f32 + 4.0;
        if track {
            self.rect(BOX_TRACK, x, y, w, 28.0);
        }
        let mut at = x + 2.0;
        for (label, active, index) in items {
            let pw = pill_w(label);
            self.pill(kind, param, *index, at, y + 2.0, pw, label, *active);
            at += pw + gap;
        }
        w
    }

    /// Width of a pill row without placing it.
    fn row_w(labels: &[&str], gap: f32) -> f32 {
        labels.iter().map(|l| pill_w(l)).sum::<f32>() + gap * (labels.len().saturating_sub(1)) as f32 + 4.0
    }
}

/// Vertical metrics of a control card row: card height, dial centre, value line and the
/// pill line of a control column (all from the cluster top).
#[derive(Clone, Copy)]
struct Row {
    y: f32,
    h: f32,
    dial: f32,
    value: f32,
    pill: f32,
    /// Picker of a two-line picker field (pill row above it at `pill - 16`).
    picker: f32,
}

impl Row {
    /// The main card: 106 high, dials centred 28 below the cluster top.
    fn main(y: f32) -> Row {
        Row { y, h: 106.0, dial: 28.0, value: 54.0, pill: 30.0, picker: 46.0 }
    }
    /// A tall card (Transient Shaper's, around its 104 pt picture): 132 high.
    fn tall(y: f32) -> Row {
        Row { y, h: 132.0, dial: 54.0, value: 80.0, pill: 56.0, picker: 72.0 }
    }
    /// The rack card (Character EQ's sections): 100 high.
    fn rack(y: f32) -> Row {
        Row { y, h: 100.0, dial: 22.0, value: 48.0, pill: 22.0, picker: 40.0 }
    }
    fn top(&self) -> f32 {
        self.y + 10.0
    }
    fn name_y(&self) -> f32 {
        self.top() + self.value + 16.0
    }
}

/// One placed item of a cluster.
enum Item {
    /// Knob: parameter, name, size (1 sm, 2 md), cell width, inert.
    Knob(&'static str, &'static str, i32, f32, bool),
    /// On / off toggle column (56 wide): parameter, name, inert.
    Toggle(&'static str, &'static str, bool),
    /// On / off toggle column of a given width: parameter, name, width.
    ToggleW(&'static str, &'static str, f32),
    /// One lit pill that runs a window action: action, label, name, width.
    Action(i32, String, &'static str, f32),
    /// Picker column: parameter (or a menu code), label, name, width, inert.
    Picker(i32, String, &'static str, f32, bool),
    /// Pill row column: parameter, labels with their values, name, width.
    Pills(&'static str, Vec<(&'static str, f32)>, &'static str, f32),
    /// The same, inert while the flag is set.
    PillsDim(&'static str, Vec<(&'static str, f32)>, &'static str, f32, bool),
    /// Pill row of window actions: action, labels, selected index, name, width, inert.
    ActionPills(i32, Vec<&'static str>, usize, &'static str, f32, bool),
    /// One unlit pill that runs a window action: action, label, name, width.
    Button(i32, &'static str, &'static str, f32),
    /// A latch over a menu picker (Delay's band column): latch parameter, its label and
    /// state, the menu code, the picker's label, name, width.
    LatchPicker(i32, String, bool, i32, String, &'static str, f32),
    /// Momentary latch column (on while held): parameter, label, name, width.
    Momentary(&'static str, &'static str, &'static str, f32),
    /// Two choice pickers stacked in one column: (parameter, label) of each, name, width, inert.
    Pickers2([(i32, String); 2], &'static str, f32, bool),
    /// A latch pill with a fixed label (lit while on): parameter, label, name, width, inert.
    Latch(&'static str, &'static str, &'static str, f32, bool),
    /// Fixed blank (keeps a column's width).
    Blank(f32),
}

impl Item {
    fn width(&self) -> f32 {
        match self {
            Item::Knob(_, _, _, w, _) => *w,
            Item::Toggle(..) => 56.0,
            Item::ToggleW(.., w) => *w,
            Item::Action(.., w) => *w,
            Item::Button(.., w) => *w,
            Item::Picker(_, _, _, w, _) => *w,
            Item::Pills(.., w) | Item::PillsDim(.., w, _) => *w,
            Item::ActionPills(_, _, _, _, w, _) => *w,
            Item::LatchPicker(.., w) => *w,
            Item::Pickers2(_, _, w, _) => *w,
            Item::Momentary(.., w) => *w,
            Item::Latch(.., w, _) => *w,
            Item::Blank(w) => *w,
        }
    }
}

impl Controller {
    /// The expanded window of a built-in device (None when the device has none).
    pub(crate) fn window_view(&self, d: &Device, def: &'static DeviceDef, accent: Color) -> Option<WinView> {
        if !has_window(def) {
            return None;
        }
        let k = kit(def);
        let mut b = Builder::new(accent, k.w);
        let (dx, dy, dw, dh) = k.display;
        if def.id != "utility" {
            b.rect(BOX_DISPLAY, dx, dy, dw, dh);
        }
        let mut display = match def.layout.view {
            Some(View::Eq(v)) => self.eq_window_field(d, def, v, accent),
            Some(View::Custom("auto-filter")) => self.auto_filter_window_field(d, def, accent),
            Some(View::Field(f)) => self.field_window_canvas(d, def, f, &k, accent),
            _ if is_dynamics_window(def) => self.dynamics_window_canvas(d, def, &k, accent),
            _ if def.id == "transient-shaper" => self.shaper_window_canvas(d, def, &k, accent),
            _ if def.id == "multiband-compressor" => self.multiband_window_canvas(d, def, &k, accent),
            _ if is_wave_window(def) => self.wave_window_canvas(d, def, &k, accent),
            _ if def.id == "bitcrusher" => self.crush_window_canvas(d, def, &k, accent),
            _ if def.id == "widener" => self.widener_window_canvas(d, def, &k, accent),
            _ if def.id == "spectrum" => self.spectrum_window_canvas(d, def, &k, accent),
            _ if def.id == "shaper" => self.shaper_editor_window_canvas(d, def, accent, dw, dh + SH_TABS_H),
            _ if def.id == "ducker" => self.ducker_window_canvas(d, def, accent, dw, dh + crate::devices_ui::editors::DUCK_SHAPES_H),
            _ if def.id == "voice-shifter" => self.voice_window_canvas(d, def, accent, dw, dh),
            _ if def.id == "pitch-corrector" => {
                let (w, h) = plot_size(def).unwrap_or_default();
                self.trace_window_canvas(d, def, w, h, accent)
            }
            _ if is_repair_window(def) => self.graph_window(d, def, accent),
            // The ring panel and the envelope display share one canvas from the panel's corner.
            _ if def.id == "trance-gate" => self.trance_gate_window_canvas(d, def, accent, dx + dw - INSET, dh),
            // The card's tuner at twice its scale, its bar across the middle of the display.
            _ if def.id == "tuner" => {
                PanelCanvas { well: false, ..self.tuner_canvas_at(d, def, k.display.2 / 2.0, TUNER_WIN_H, 2.0 * Z, accent) }
            }
            Some(View::Custom(_)) if crate::devices_ui::panel_fields::field_name(def).is_some() => self.field_window_display(d, def, &k),
            _ => PanelCanvas::default(),
        };
        display.x = (dx + k.plot.0) * Z;
        display.y = (dy + k.plot.1) * Z;
        if def.id == "trance-gate" {
            display.x = INSET * Z;
        }
        if def.id == "shaper" {
            display.y = (dy - SH_TABS_H) * Z;
        }
        let height = match def.id {
            "auto-filter" => self.auto_filter_window(d, def, &mut b),
            "channeleq" => self.channel_eq_window(d, def, &mut b),
            "character-eq" => self.character_eq_window(d, def, &mut b),
            "depth-eq" => self.depth_eq_window(d, def, &mut b, dy + dh + 12.0),
            _ if is_dynamics_window(def) => self.dynamics_window(d, def, &mut b, dy + dh + 12.0),
            "transient-shaper" => self.shaper_window(d, def, &mut b, dy + dh + 12.0),
            "multiband-compressor" => self.multiband_window(d, def, &mut b, dy + dh + 12.0),
            "delay" => self.delay_window(d, def, &mut b, dy + dh + 12.0),
            "reverb" => self.reverb_window(d, def, &mut b, dy + dh + 12.0),
            "echo" => self.echo_window(d, def, &mut b, dy + dh + 12.0),
            "pitch-shifter" => self.pitch_shifter_window(d, def, &mut b, dy + dh + 12.0),
            "pitch-corrector" => self.pitch_corrector_window(d, def, &mut b, dy + dh + 12.0),
            "shaper" => self.shaper_lanes_window(d, def, &mut b, dy + dh + 12.0),
            "ducker" => self.ducker_window(d, def, &mut b, dy + dh + crate::devices_ui::editors::DUCK_SHAPES_H + 12.0),
            "voice-shifter" => self.voice_shifter_window(d, def, &mut b, dy + dh + 12.0),
            "lfo" => self.lfo_window(d, def, &mut b, &k, dy + dh + 12.0),
            "grains" => self.grains_window(d, def, &mut b, dy + dh + 12.0),
            "weave" => self.weave_window(d, def, &mut b, dy + dh + 12.0),
            "carve" => self.carve_window(d, def, &mut b, dy + dh + 12.0),
            _ if is_wave_window(def) || def.id == "bitcrusher" => self.wave_window(d, def, &mut b, dy + dh + 12.0),
            "utility" => self.utility_window(d, def, &mut b),
            "widener" => self.widener_window(d, def, &mut b, dy + dh + 12.0),
            "tuner" => self.tuner_window(d, def, &mut b, dy + dh + 14.0),
            "spectrum" => self.spectrum_window(d, def, &mut b, dy + dh + 12.0),
            "trance-gate" => self.trance_gate_window(d, def, &mut b, dy + dh + 12.0),
            _ if is_repair_window(def) => self.repair_window(d, def, &mut b, dy + dh + 12.0),
            _ => self.field_window(d, def, &mut b, dy + dh + 12.0),
        };
        let (mut meters, mut ticks, mut ticks_x) = self.window_meters(d.id, &k);
        if def.id == "trance-gate" || def.id == "lfo" {
            meters.clear();
            ticks.clear();
        }
        if def.id == "ducker" {
            self.add_key_meter(d, def, &mut meters);
            ticks_x += KEY_METER_W;
        }
        // The Tuner meters its input only; the Spectrum its level.
        if matches!(def.id, "tuner" | "spectrum") {
            meters.truncate(1);
            ticks_x = meters[0].x / Z + 38.0;
            if def.id == "spectrum" {
                meters[0].label = s("Level");
            }
        }
        Some(WinView {
            visible: true,
            w: k.w * Z,
            h: height * Z,
            title: s(d.display_name()),
            display,
            square: b.square,
            boxes: model(b.boxes),
            pills: model(b.pills),
            knobs: model(b.knobs),
            texts: model(b.texts),
            meters: model(meters),
            ticks: model(ticks),
            ticks_x: ticks_x * Z,
        })
    }

    /// The Ducker's Key meter: a column before In and Out, dim while the curve follows the song,
    /// with the level that starts it.
    fn add_key_meter(&self, d: &Device, def: &'static DeviceDef, meters: &mut Vec<WinMeter>) {
        use dstudio_core::builtin::ducker as dk;
        let m = self.devices.wins.key.get(&d.id).cloned().unwrap_or_else(Meters::new);
        let first = meters[0].clone();
        for m in meters.iter_mut() {
            m.x += KEY_METER_W * Z;
            m.label_x += KEY_METER_W * Z;
        }
        let threshold = self.panel_value(d, def, &def.params[dk::THRESHOLD]);
        // Levels below the column's foot keep the mark at the foot.
        let mark = first.h * ((METER_TOP_DB - threshold) / (METER_TOP_DB - METER_MIN_DB)).min(1.0);
        let synced = self.panel_value(d, def, &def.params[dk::TRIGGER]) < 0.5;
        let level = |l: f32| if synced { 0.0 } else { meter_norm(l) };
        meters.insert(
            0,
            WinMeter {
                l: level(m.level[0]),
                r: level(m.level[1]),
                hold_l: level(m.hold[0]),
                hold_r: level(m.hold[1]),
                clip: false,
                label: s("Key"),
                value: s(meter_text(if synced { 0.0 } else { m.hold[0] })),
                dim: synced,
                mark,
                ..first
            },
        );
    }

    /// In / Out meter columns in the strip right of the display, and the x of the ruler's
    /// numerals (content points). The EQs' strip is 136 wide with each bar under its label;
    /// the field windows' is 114, two 54 pt columns with the bar at the left of each.
    fn window_meters(&self, id: DeviceId, k: &Kit) -> (Vec<WinMeter>, Vec<PanelTick>, f32) {
        let m = self.devices.wins.meters.get(&id).cloned().unwrap_or_else(Meters::new);
        let (dx, y, dw, dh) = k.display;
        let h = if k.meters_h > 0.0 { k.meters_h } else { dh };
        let (top, bar_h) = if k.narrow { (y + 26.2, h - 48.2) } else { (y + 22.0, h - 44.0) };
        let x = dx + dw + if k.narrow { 6.0 } else { METERS_GAP };
        // (bar x, label centre) of each column.
        let cols = if k.narrow { [(x + 8.0, x + 27.0), (x + 68.0, x + 87.0)] } else { [(x + 19.0, x + 27.0), (x + 85.0, x + 93.0)] };
        let ticks_x = if k.narrow { x + 93.0 } else { x + 126.0 };
        let span = METER_TOP_DB - METER_MIN_DB;
        let zero_h = bar_h * METER_TOP_DB / span;
        let meters = [("In", 0usize, cols[0]), ("Out", 1, cols[1])]
            .into_iter()
            .map(|(label, k, (mx, lx))| WinMeter {
                label_x: lx * Z,
                x: mx * Z,
                y: top * Z,
                w: 16.0 * Z,
                h: bar_h * Z,
                zero_h: zero_h * Z,
                l: meter_norm(m.level[2 * k]),
                r: meter_norm(m.level[2 * k + 1]),
                hold_l: meter_norm(m.hold[2 * k]),
                hold_r: meter_norm(m.hold[2 * k + 1]),
                clip: m.since_clip[k] < Meters::CLIP_HOLD,
                label: s(label),
                value: s(meter_text(m.hold[2 * k].max(m.hold[2 * k + 1]))),
                dim: false,
                mark: 0.0,
            })
            .collect();
        let ticks = METER_TICKS
            .iter()
            .map(|db| PanelTick {
                y: bar_h * (METER_TOP_DB - db) / span * Z,
                text: s(if *db > 0.0 {
                    format!("+{db}")
                } else if *db < 0.0 {
                    format!("\u{2212}{}", -db)
                } else {
                    "0".into()
                }),
                rule: true,
            })
            .collect();
        (meters, ticks, ticks_x)
    }

    /// Engine peaks -> meter ballistics of every open window (each poll tick).
    /// The analyser frame a window draws (dBFS, log spaced 20 Hz .. 20 kHz) and whether it is
    /// held; None while the analyser is off or has nothing above its floor.
    pub(crate) fn window_spectrum(&self, id: DeviceId) -> Option<(&[f32], bool)> {
        if self.devices.wins.analyzer.get(&id).copied().unwrap_or_default() == Analyzer::Off {
            return None;
        }
        let sp = self.devices.wins.spectra.get(&id)?;
        sp.on_screen().then(|| (sp.shown.as_slice(), self.devices.wins.held.contains(&id)))
    }

    pub(crate) fn poll_window_meters(&mut self) {
        self.poll_window_meters_at(Instant::now());
    }

    /// One meter and analyser poll at `now` (reviews step a clock of their own).
    pub(crate) fn poll_window_meters_at(&mut self, now: Instant) {
        let dt = self.devices.wins.clock.map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32());
        self.devices.wins.clock = Some(now);
        let open: Vec<DeviceId> = self
            .devices
            .windows
            .iter()
            .copied()
            .filter(|id| self.project().device(*id).and_then(dstudio_core::builtin::def_of).is_some_and(has_window))
            .collect();
        self.devices.wins.meters.retain(|id, _| open.contains(id));
        self.devices.wins.history.retain(|id, _| open.contains(id));
        self.devices.wins.key.retain(|id, _| open.contains(id));
        self.devices.wins.corr.retain(|id, _| open.contains(id));
        self.devices.wins.spec.retain(|id, _| open.contains(id));
        for &id in &open {
            let Some(d) = self.project().device(id) else { continue };
            let Some(def) = dstudio_core::builtin::def_of(d).filter(|def| def.id == "spectrum") else { continue };
            if self.devices.wins.held.contains(&id) {
                continue;
            }
            let depth = def.param("history_depth").map_or(3, |p| self.panel_value(d, def, p).round() as usize);
            let depth = crate::devices_ui::window_spectrum::DEPTHS[depth.min(crate::devices_ui::window_spectrum::DEPTHS.len() - 1)];
            let Some((seq, shown, _)) = self.spectrum_frame(id) else { continue };
            let shown = shown.to_vec();
            if self.devices.wins.spec.entry(id).or_default().take(seq, &shown, depth) {
                self.ui_dirty = true;
            }
        }
        let epoch = *self.devices.wins.epoch.get_or_insert(now);
        let t = now.duration_since(epoch).as_secs_f64();
        let mut out = Vec::new();
        for &id in &open {
            let Some(sp) = self
                .project()
                .device(id)
                .and_then(dstudio_core::builtin::def_of)
                .and_then(|def| crate::devices_ui::window_dynamics::spec(def.id))
            else {
                continue;
            };
            if self.devices.wins.held.contains(&id) {
                continue;
            }
            let (i, o, g) = match self.engine.builtin_readouts(id.0, &mut out) {
                Ok(()) if out.len() >= 3 => (out[0], out[1], out[2].min(0.0)),
                _ => (-120.0, -120.0, 0.0),
            };
            let h = self.devices.wins.history.entry(id).or_default();
            if crate::devices_ui::window_dynamics::push(h, (t, i, o, g), sp.bottom) {
                self.ui_dirty = true;
            }
        }
        self.devices.wins.spectra.retain(|id, _| open.contains(id));
        let mut frame = Vec::new();
        for &id in &open {
            let view = self.devices.wins.analyzer.get(&id).copied().unwrap_or_default();
            // Set every tick: a rebuilt instance starts with its analyser off.
            let _ = self.engine.builtin_set_spectrum(id.0, view.engine_mode());
            let held = self.devices.wins.held.contains(&id);
            let sp = self.devices.wins.spectra.entry(id).or_default();
            let fresh = match self.engine.builtin_spectrum(id.0, &mut frame) {
                Ok(seq) if seq != 0 && seq != sp.seq && !frame.is_empty() && view != Analyzer::Off => {
                    sp.seq = seq;
                    Some(frame.as_slice())
                }
                _ => None,
            };
            if sp.advance(fresh, dt, held) {
                self.ui_dirty = true;
            }
        }
        for id in open {
            // Set every tick: a rebuilt instance starts with metering off.
            let _ = self.engine.builtin_set_metering(id.0, true);
            let mut raw = [0.0f32; 4];
            if self.engine.builtin_levels(id.0, &mut raw).is_err() {
                raw = [0.0; 4];
            }
            if self.project().device(id).and_then(dstudio_core::builtin::def_of).is_some_and(|def| def.id == "widener")
                && !self.devices.wins.held.contains(&id)
            {
                let mut c = [2.0f32; 2];
                if self.engine.builtin_correlation(id.0, &mut c).is_err() {
                    c = [2.0; 2];
                }
                // Both sides empty: no block ran since the last poll, or silence; the lane
                // breaks across the gap.
                if c[0] <= 1.0 || c[1] <= 1.0 {
                    crate::devices_ui::window_widener::push_corr(self.devices.wins.corr.entry(id).or_default(), (t, c[0], c[1]));
                    self.ui_dirty = true;
                }
            }
            if self.project().device(id).is_some_and(|d| d.plugin.id == dstudio_core::builtin::ducker::DUCKER.id) {
                let db = self
                    .devices
                    .panel
                    .canvas
                    .readouts
                    .get(&id)
                    .and_then(|r| r.get(dstudio_core::builtin::ducker::READ_KEY))
                    .copied()
                    .unwrap_or(f32::NEG_INFINITY);
                let key = 10f32.powf(db / 20.0);
                self.devices.wins.key.entry(id).or_insert_with(Meters::new).push([key, key, 0.0, 0.0], dt);
            }
            let m = self.devices.wins.meters.entry(id).or_insert_with(Meters::new);
            let before = (m.level, m.hold, m.since_clip[0] < Meters::CLIP_HOLD, m.since_clip[1] < Meters::CLIP_HOLD);
            m.push(raw, dt);
            let after = (m.level, m.hold, m.since_clip[0] < Meters::CLIP_HOLD, m.since_clip[1] < Meters::CLIP_HOLD);
            if before != after {
                self.ui_dirty = true;
            }
        }
    }
}

#[cfg(test)]
mod tests;
