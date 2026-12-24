//! Expanded device windows: the large view a built-in effect opens from the
//! arrow in its card header (ui/device_window.slint).
//!
//! A window is the same device as its card, laid out at window size: a top
//! bar (power and name, preset, header pill groups), a large display with the
//! device's own picture, In / Out meters beside it, and raised control cards
//! below. Everything is placed here in window-content points (scaled by the
//! panel zoom Z) and handed to Slint as flat lists of boxes, pills, knobs and
//! texts, so one Slint component draws every device's window.
//!
//! A device's file says which controls stand in its header and cards; their
//! places follow from that. Columns are as wide as their control or name, and
//! the clusters of a card share its free width as equal gutters (half a gutter
//! at either end), with a hairline rule in the middle of every inner gutter.

mod actions;
mod auto_filter;
mod controls;
mod dynamics;
mod effects;
mod eq;
mod fields;

use crate::controller::Controller;
use crate::devices_ui::analyzer_views::TunerAt;
use crate::devices_ui::model;
use crate::devices_ui::panel::{Z, s};
use crate::devices_ui::window_dynamics::SPAN_NAMES;
use crate::{PanelCanvas, PanelKnob, PanelText, PanelTick, WinBox, WinMeter, WinPill, WinView};
use dstudio_core::builtin::{DeviceDef, View};
use dstudio_core::{Device, DeviceId};
use slint::Color;
use std::collections::HashMap;
use std::time::Instant;

/// Content inset of the display row and the control cards.
const INSET: f32 = 16.0;
/// Width the Ducker's Key meter adds before In and Out.
const KEY_METER_W: f32 = 60.0;
/// Width of the meter strip right of the display (and the gap before it).
const METERS_W: f32 = 136.0;
const METERS_GAP: f32 = 12.0;
/// Room for the readouts under the bars, and the height below which their ruler thins out.
const METERS_FOOT: f32 = 22.0;
const SHORT_METER: f32 = 150.0;
/// Display plot margins (left ruler, right clearance, meter label block, axis + legend).
pub(crate) const PLOT_L: f32 = 48.0;
const PLOT_R: f32 = 16.0;
pub(crate) const PLOT_T: f32 = 22.0;
pub(crate) const PLOT_B: f32 = 40.0;
/// Meter scale: +12 dB at the top of the column, -50 dB at its foot, 0 dB between.
const METER_TOP_DB: f32 = 12.0;
const METER_MIN_DB: f32 = -50.0;
const METER_TICKS: [f32; 7] = [12.0, 6.0, 0.0, -12.0, -24.0, -36.0, -48.0];

/// A control card's height, the space between cards, and the space below the last one.
const CARD_H: f32 = 100.0;
const CARD_GAP: f32 = 12.0;
const FOOT: f32 = 16.0;

const TEXT: Color = Color::from_rgb_u8(0xe5, 0xe5, 0xe8);
/// Names before header controls, captions.
const TEXT_DIM: Color = Color::from_argb_u8(0x8c, 0xe5, 0xe5, 0xe8);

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
const TG_DISPLAY_X: f32 = 303.0;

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
/// Multiband Compressor: the band the rack card edits (value: 0 Low, 1 Mid, 2 High).
pub(crate) const ACT_MB_BAND: i32 = 13;
/// Field devices (Delay, Echo, Reverb): the display's view (value: index into the card's views).
pub(crate) const ACT_VIEW: i32 = 14;
/// Delay: the repeat-EQ band the rack edits (value: 0..6).
pub(crate) const ACT_DELAY_BAND: i32 = 15;
/// Spectrum: clear the window's history.
pub(crate) const ACT_SPEC_RESET: i32 = 16;
/// Pointer over a picture that says what is under it: its x (px), or -1 as it leaves.
pub(crate) const ACT_PROBE: i32 = 17;
const PILL_GHOST: i32 = 6;
/// Character Mod's Mode parameter of each circuit (Ensemble has none).
const CM_MODES: [Option<&str>; 11] = dstudio_core::builtin::character_mod::MODE_PARAMS;
/// A momentary latch: on while held (Echo's Throw).
const PILL_MOMENTARY: i32 = 8;
/// Panel-menu code of the analyser view picker (Character EQ).
pub(crate) const MENU_ANALYZER: i32 = -4;
/// The Multiband Compressor's bands, as its band picker names them.
const MB_BANDS: [&str; 3] = ["Low", "Mid", "High"];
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

/// Height of Echo's tape above its display.
const ECHO_TAPE_H: f32 = 96.0;
/// Width of the side card of the Reverb modes that have dials to themselves.
const REVERB_SIDE: f32 = 180.0;
/// Height of the Shaper's lane tabs between the top bar and its display.
const SH_TABS_H: f32 = 48.0;

/// Windows of the plotted-field family (motion and response pictures).
fn is_field_window(def: &DeviceDef) -> bool {
    matches!(def.id, "tremolo" | "autopanner" | "chorus" | "flanger" | "phaser" | "ring-mod" | "character-mod")
}

/// The frame of a device's window: content size, display box (x, y, w, h), the display's
/// plot insets (left, top, right, bottom) and its meter strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Kit {
    pub w: f32,
    pub h: f32,
    pub display: (f32, f32, f32, f32),
    pub plot: (f32, f32, f32, f32),
    /// The narrow meter strip (columns of 54); else the wider one of the response graphs.
    narrow: bool,
    /// Top and height of the meter strip when they are not the display's (else zero).
    meters: (f32, f32),
    /// Where the bars start below the top of that strip.
    bars: f32,
    /// What the display gives up to a card between it and the meters.
    aside: f32,
}

/// Where a window's display starts below its top bar, and how it makes room for the meters.
const DISPLAY_Y: f32 = 52.0;

/// A window `w` x `h` (its content, below the title bar) with `cards` control cards: the
/// display fills what they and the meters leave.
fn frame(w: f32, h: f32, cards: usize, plot: (f32, f32, f32, f32)) -> Kit {
    let below = FOOT + cards as f32 * (CARD_H + CARD_GAP);
    Kit {
        w,
        h,
        display: (INSET, DISPLAY_Y, w - 152.0, h - DISPLAY_Y - below),
        plot,
        narrow: true,
        meters: (0.0, 0.0),
        bars: 26.0,
        aside: 0.0,
    }
}

impl Kit {
    /// Size of the display's plot (px at the panel zoom).
    pub(crate) fn plot_size(&self) -> (f32, f32) {
        let ((_, _, w, h), (l, t, r, b)) = (self.display, self.plot);
        ((w - l - r) * Z, (h - t - b) * Z)
    }
    /// The wider meter strip with its ruler at the window's edge.
    fn wide(mut self) -> Kit {
        self.narrow = false;
        self.bars = 22.0;
        self.display.2 = self.w - 2.0 * INSET - METERS_W - METERS_GAP;
        self
    }
    /// A display that starts `dy` lower.
    fn lower(mut self, dy: f32) -> Kit {
        self.display.1 += dy;
        self.display.3 -= dy;
        self
    }
    /// A display (and cards) `w` wide, with meters down the whole window beside them.
    fn beside_meters(mut self, w: f32) -> Kit {
        self.display.2 = w;
        self.meters = (self.display.1, self.h - self.display.1 - FOOT);
        self
    }
    /// Meter bars that start `y` below the top of the display.
    fn bars(mut self, y: f32) -> Kit {
        self.bars = y;
        self
    }
    /// A display with room for one more meter (Key) before In and Out.
    fn key_meter(mut self) -> Kit {
        self.display.2 -= KEY_METER_W + 6.0;
        self
    }
}

pub(crate) fn kit(def: &DeviceDef) -> Kit {
    // Response graphs: the dB ladder left, the Hz axis and the legend below.
    let eq = (PLOT_L, PLOT_T, PLOT_R, PLOT_B);
    // Level histories: the ladder in a 52 pt column, the caption band above.
    let history = (52.0, 25.0, 8.0, 6.0);
    match def.id {
        "compressor" => frame(1088.0, 574.0, 1, history),
        "gate" => frame(960.0, 574.0, 1, history),
        "limiter" => frame(760.0, 574.0, 1, history),
        "glue-compressor" => frame(992.0, 574.0, 2, history),
        "mastering-limiter" => frame(960.0, 574.0, 2, history),
        "character-compressor" => frame(960.0, 634.0, 2, history),
        "multiband-compressor" => frame(960.0, 628.0, 2, (52.0, 7.0, 8.0, 43.0)).bars(24.0),
        // The scope fills the display; its legend sits on the caption row.
        "transient-shaper" => frame(880.0, 408.0, 1, (8.0, 25.0, 8.0, 8.0)),
        "auto-filter" => frame(1000.0, 574.0, 1, eq).wide().lower(4.0),
        "channeleq" => frame(960.0, 574.0, 1, eq).wide().lower(4.0),
        "character-eq" => frame(1040.0, 634.0, 2, eq).wide(),
        // Depth EQ: the stage over its Hz axis, the dB ladder left of it, the legend below.
        "depth-eq" => Kit { display: (INSET, 56.0, 868.0, 456.0), ..frame(1048.0, 640.0, 1, (48.0, 23.0, 16.0, 40.0)) },
        "bitcrusher" => frame(720.0, 394.0, 1, (8.0, 25.0, 8.0, 8.0)).beside_meters(562.0),
        // The transfer square and the wave over a dB axis and legend.
        "soft-clipper" => frame(696.0, 454.0, 1, (60.0, 25.0, 8.0, 44.0)),
        "tapesaturation" | "distortion" => frame(680.0, 454.0, 1, (60.0, 25.0, 8.0, 44.0)),
        "declipper" => frame(600.0, 374.0, 1, (60.0, 25.0, 8.0, 44.0)),
        // The graph over its ladder, the axis and legend below.
        "deesser" => frame(520.0, 374.0, 1, (46.0, 25.0, 8.0, 44.0)),
        "dehummer" => frame(592.0, 374.0, 1, (46.0, 25.0, 8.0, 44.0)),
        "denoiser" => frame(600.0, 374.0, 1, (46.0, 25.0, 8.0, 44.0)),
        // Carve: its scale left of the plot, the axis and legend below.
        "carve" => Kit { display: (INSET, 56.0, 684.0, 350.0), ..frame(864.0, 534.0, 1, (48.0, 22.0, 16.0, 40.0)) },
        "delay" => frame(1120.0, 514.0, 1, (18.0, 33.0, 8.0, 17.0)).wide().lower(4.0).bars(26.0),
        // Echo: the tape above a display of the tail.
        "echo" => frame(1064.0, 600.0, 2, (44.0, 24.0, 16.0, 25.0)).wide().lower(ECHO_TAPE_H + CARD_GAP).bars(38.0),
        "reverb" => {
            let k = frame(1120.0, 520.0, 1, (27.0, 8.0, 8.0, 16.0)).wide().lower(4.0);
            Kit { display: (INSET, k.display.1, k.display.2 - 12.0, k.display.3), ..k }
        }
        // Its buffer over the time axis, the pitch axis down its right edge.
        "grains" => frame(960.0, 554.0, 2, (16.0, 25.0, 40.0, 25.0)).wide().bars(30.0),
        "weave" => frame(960.0, 554.0, 2, (16.0, 25.0, 40.0, 25.0)).wide().bars(30.0),
        "tremolo" => frame(600.0, 414.0, 1, (60.0, 25.0, 8.0, 44.0)),
        "autopanner" => frame(600.0, 414.0, 1, (40.0, 25.0, 8.0, 44.0)),
        "chorus" => frame(640.0, 454.0, 1, (56.0, 25.0, 8.0, 44.0)),
        "flanger" => frame(656.0, 454.0, 1, (56.0, 25.0, 8.0, 44.0)),
        "phaser" => frame(640.0, 454.0, 1, (56.0, 25.0, 8.0, 44.0)),
        "ring-mod" => frame(860.0, 434.0, 1, (40.0, 25.0, 8.0, 29.0)),
        "character-mod" => frame(960.0, 514.0, 2, (60.0, 25.0, 8.0, 44.0)),
        // Shaper: the lane tabs above the display, the row of shapes below it.
        "shaper" => Kit {
            plot: (0.0, 0.0, 0.0, 0.0),
            display: (INSET, DISPLAY_Y + SH_TABS_H, 782.0, 229.0),
            bars: 22.0,
            ..frame(1000.0, 497.0, 1, (0.0, 0.0, 0.0, 0.0))
        },
        // Ducker: the curve fills the display, the ready shapes in a row below it.
        "ducker" => Kit { display: (INSET, 56.0, 742.0, 253.0), ..frame(960.0, 481.0, 1, (0.0, 0.0, 0.0, 0.0)).key_meter() },
        // LFO: two cycles of the wave across the whole width (it has no meters).
        "lfo" => Kit { display: (INSET, DISPLAY_Y, 928.0, 360.0), ..frame(960.0, 540.0, 1, (12.0, 25.0, 12.0, 25.0)) },
        // The ring panel, with the envelope and its card right of it; no meters.
        "trance-gate" => Kit { display: (TG_DISPLAY_X, 56.0, 641.0, 203.0), ..frame(960.0, 387.0, 1, (0.0, 0.0, 0.0, 0.0)) },
        "pitch-corrector" => frame(760.0, 474.0, 1, (8.0, 8.0, 8.0, 8.0)).bars(28.0),
        // The semitone field over its axis, the formant strip and legend.
        "pitch-shifter" => frame(640.0, 394.0, 1, (12.5, 25.0, 12.0, 8.0)),
        // The sung note over the keys.
        "voice-shifter" => frame(640.0, 414.0, 1, (0.0, 0.0, 0.0, 0.0)).beside_meters(482.0),
        // One Level meter beside the analyser.
        "spectrum" => {
            let k = frame(960.0, 514.0, 1, (34.0, 32.0, 42.0, 32.0));
            Kit { display: (INSET, DISPLAY_Y, 868.0, k.display.3), bars: 28.0, ..k }
        }
        // The field over the correlation lane.
        "widener" => frame(720.0, 474.0, 1, (36.0, 25.0, 12.0, 8.0)).beside_meters(562.0),
        // The bar across the display, one In meter beside it.
        "tuner" => {
            let k = frame(640.0, 320.0, 0, (0.0, 0.0, 0.0, 0.0));
            Kit { display: (INSET, DISPLAY_Y, 548.0, k.display.3), bars: 30.0, ..k }
        }
        // Three cards and no display.
        _ => {
            let k = frame(640.0, 420.0, 0, (0.0, 0.0, 0.0, 0.0));
            Kit { display: (INSET, 60.0, 482.0, 344.0), meters: (60.0, 344.0), bars: 22.0, ..k }
        }
    }
}

/// The Key meter of the devices whose curve a key can start: the parameters of its threshold and
/// of the trigger (0: the curve follows the song), and the engine readout of the key's level (dB).
struct KeyMeter {
    threshold: usize,
    trigger: usize,
    readout: usize,
}

fn key_meter(def: &DeviceDef) -> Option<KeyMeter> {
    use dstudio_core::builtin::{ducker as dk, shaper as sh};
    match def.id {
        "ducker" => Some(KeyMeter { threshold: dk::THRESHOLD, trigger: dk::TRIGGER, readout: dk::READ_KEY }),
        "shaper" => Some(KeyMeter { threshold: sh::THRESHOLD, trigger: sh::TRIGGER, readout: sh::READ_KEY }),
        _ => None,
    }
}

/// Size of the display plot of a device's window (px at the panel zoom).
pub(crate) fn plot_size(def: &DeviceDef) -> Option<(f32, f32)> {
    has_window(def).then(|| kit(def).plot_size())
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
    /// Where the pointer is in the picture of one window (px from its left edge).
    probe: Option<(DeviceId, f32)>,
    /// Analyser frames of open windows.
    spectra: HashMap<DeviceId, Spectrum>,
    clock: Option<Instant>,
    /// Level histories of the open dynamics windows, and the window each shows (s).
    history: HashMap<DeviceId, std::collections::VecDeque<crate::devices_ui::window_dynamics::Sample>>,
    span: HashMap<DeviceId, f32>,
    /// Start of the histories' clock.
    epoch: Option<Instant>,
    /// The key level in the open windows that show it.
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

/// Width of a name or a value at the window's text size.
fn text_w(text: &str) -> f32 {
    crate::text_measure::value_width(text) * 1.2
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

/// A menu pill's code (a parameter's index or a panel-menu code), its label, and the width of
/// its longest entry, so that the pill keeps its size when another one is picked.
pub(super) struct Menu {
    code: i32,
    label: String,
    widest: f32,
}

impl Menu {
    fn new(code: i32, label: String) -> Menu {
        let widest = text_w(&label);
        Menu { code, label, widest }
    }

    /// A menu of window entries.
    fn of(code: i32, label: &str, entries: &[&str]) -> Menu {
        Menu { widest: entries.iter().map(|e| text_w(e)).fold(0.0, f32::max), ..Menu::new(code, label.to_string()) }
    }

    /// The menu, as wide as its entry or `entry` needs.
    fn at_least(self, entry: &str) -> Menu {
        Menu { widest: text_w(&self.label).max(text_w(entry)), ..self }
    }

    /// The pill: the entry, the chevron and their margins.
    fn width(&self) -> f32 {
        (self.widest + 37.0).ceil()
    }
}

/// A window being built: everything in content points, scaled as it is added.
struct Builder {
    accent: Color,
    pills_like: PillWidths,
    /// Window content width.
    w: f32,
    /// The control cards' left and right edge, and where the next one starts.
    left: f32,
    right: f32,
    y: f32,
    boxes: Vec<WinBox>,
    pills: Vec<WinPill>,
    knobs: Vec<PanelKnob>,
    texts: Vec<PanelText>,
    square: PanelCanvas,
}

/// How wide the pills of a row are.
#[derive(Clone, Copy)]
enum PillWidths {
    /// As wide as their label needs.
    Fit,
    /// Numbers side by side: all the same.
    Same(f32),
    /// Tighter than usual by this much, where a card is short of room.
    Tight(f32),
}

impl PillWidths {
    fn of(def: &DeviceDef) -> Self {
        match def.id {
            "glue-compressor" => PillWidths::Same(39.0),
            "shaper" => PillWidths::Tight(8.0),
            _ => PillWidths::Fit,
        }
    }
    fn pill_w(self, label: &str) -> f32 {
        match self {
            // The time window's pills are the ones every dynamics window has.
            PillWidths::Same(w) if !SPAN_NAMES.contains(&label) => w,
            PillWidths::Tight(by) => pill_w(label) - by,
            _ => pill_w(label),
        }
    }
    /// Width of a pill row on its track.
    fn row_w(self, items: &[(String, bool, i32)], gap: f32) -> f32 {
        items.iter().map(|(l, ..)| self.pill_w(l)).sum::<f32>() + gap * items.len().saturating_sub(1) as f32 + 4.0
    }
}

impl Builder {
    /// Cards as wide as the window, or as the display where the meters run down beside them.
    fn new(accent: Color, k: &Kit, pills_like: PillWidths) -> Self {
        let (x, y, w, h) = k.display;
        Builder {
            accent,
            pills_like,
            w: k.w,
            left: x,
            right: if k.meters.1 > 0.0 { x + w } else { k.w - INSET },
            y: y + h + CARD_GAP,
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

    fn pill(&mut self, kind: i32, param: i32, index: i32, x: f32, y: f32, w: f32, label: &str, active: bool) -> &mut WinPill {
        self.pills.push(WinPill { kind, param, index, x: x * Z, y: y * Z, w: w * Z, label: s(label), active, ..Default::default() });
        self.pills.last_mut().expect("just pushed")
    }

    /// Pills on a track, `gap` apart: `items` are (label, lit, index).
    fn pill_row(&mut self, kind: i32, param: i32, x: f32, y: f32, items: &[(String, bool, i32)], gap: f32) {
        self.rect(BOX_TRACK, x, y, self.pills_like.row_w(items, gap), 28.0);
        let mut at = x + 2.0;
        for (label, active, index) in items {
            let pw = self.pills_like.pill_w(label);
            self.pill(kind, param, *index, at, y + 2.0, pw, label, *active);
            at += pw + gap;
        }
    }
}

/// Space a pill leaves in its column.
const PILL_ROOM: f32 = 10.0;

/// One control of a card.
pub(super) enum Item {
    /// Dial: parameter, name, inert.
    Knob(&'static str, &'static str, bool),
    /// On / off parameter: parameter, name, inert.
    Switch(&'static str, &'static str, bool),
    /// On / off window action: action, whether it is on, name.
    ActSwitch(i32, bool, &'static str),
    /// One lit pill that runs a window action: action, label, name.
    Action(i32, String, &'static str),
    /// Menu: name, inert.
    Picker(Menu, &'static str, bool),
    /// Pills of a parameter's choices: parameter, labels with their values, name, inert.
    Pills(&'static str, Vec<(&'static str, f32)>, &'static str, bool),
    /// Pills of window actions: action, labels, selected index, name, inert.
    ActionPills(i32, Vec<&'static str>, usize, &'static str, bool),
    /// On while held: parameter, name.
    Momentary(&'static str, &'static str),
    /// Room for a picture of this width (`Controller::win_picture`).
    Picture(f32),
}

impl Item {
    /// The column's width: the control's or its name's, whichever is wider.
    fn width(&self, like: PillWidths) -> f32 {
        let pills = |labels: &mut dyn Iterator<Item = &&'static str>| {
            let items: Vec<(String, bool, i32)> = labels.map(|l| (l.to_string(), false, 0)).collect();
            like.row_w(&items, 2.0) + PILL_ROOM
        };
        let (control, name) = match self {
            Item::Knob(_, name, _) => (50.0, name),
            Item::Switch(_, name, _) | Item::ActSwitch(_, _, name) | Item::Momentary(_, name) => (56.0, name),
            Item::Action(_, label, name) => (pill_w(label) + 4.0 + PILL_ROOM, name),
            Item::Picker(menu, name, _) => (menu.width() + PILL_ROOM, name),
            Item::Pills(_, labels, name, _) => (pills(&mut labels.iter().map(|(l, _)| l)), name),
            Item::ActionPills(_, labels, _, name, _) => (pills(&mut labels.iter()), name),
            Item::Picture(w) => return *w,
        };
        control.max(text_w(name))
    }
}

impl Controller {
    /// The frame of a device's window as its settings leave it: a Reverb mode with dials to itself
    /// gives part of the display to their card.
    pub(crate) fn win_kit(&self, d: &Device, def: &'static DeviceDef) -> Kit {
        let mut k = kit(def);
        if def.id == "reverb" && self.reverb_side(d, def).is_some() {
            k.aside = REVERB_SIDE + CARD_GAP;
            k.display.2 -= k.aside;
        }
        k
    }

    /// The expanded window of a built-in device (None when the device has none).
    pub(crate) fn window_view(&self, d: &Device, def: &'static DeviceDef, accent: Color) -> Option<WinView> {
        if !has_window(def) {
            return None;
        }
        let k = self.win_kit(d, def);
        let mut b = Builder::new(accent, &k, PillWidths::of(def));
        let (dx, dy, dw, dh) = k.display;
        // Echo's Character card stands in for the display and the meters.
        let covered = def.id == "echo" && self.echo_shows_character(d.id);
        if def.id != "utility" && !covered {
            b.rect(BOX_DISPLAY, dx, dy, dw, dh);
        }
        let mut display = match def.layout.view {
            _ if covered => PanelCanvas::default(),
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
            _ if def.id == "shaper" => {
                self.shaper_editor_window_canvas(d, def, accent, dw, SH_TABS_H + dh + crate::devices_ui::editors::SHAPER_SHAPES_H)
            }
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
                let at = TunerAt {
                    w: k.display.2 / 2.0,
                    h: k.display.3 / 2.0,
                    z: 2.0 * Z,
                    bar: (22.0, 58.5, 28.0),
                    zone: 20.0,
                    sign: 14.5,
                    dash: (11.0, 2.5),
                    window: true,
                };
                PanelCanvas { well: false, ..self.tuner_canvas_at(d, def, at, accent) }
            }
            Some(View::Custom(_)) if crate::devices_ui::panel_fields::field_name(def).is_some() => {
                self.field_window_display(d, def, &k, accent)
            }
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
        match def.id {
            "auto-filter" => self.auto_filter_window(d, def, &mut b),
            "channeleq" => self.channel_eq_window(d, def, &mut b),
            "character-eq" => self.character_eq_window(d, def, &mut b),
            "depth-eq" => self.depth_eq_window(d, def, &mut b),
            _ if is_dynamics_window(def) => self.dynamics_window(d, def, &mut b),
            "transient-shaper" => self.shaper_window(d, def, &mut b),
            "multiband-compressor" => self.multiband_window(d, def, &mut b),
            "delay" => self.delay_window(d, def, &mut b),
            "reverb" => self.reverb_window(d, def, &mut b),
            "echo" => self.echo_window(d, def, &mut b),
            "pitch-shifter" => self.pitch_shifter_window(d, def, &mut b),
            "pitch-corrector" => self.pitch_corrector_window(d, def, &mut b),
            "shaper" => self.shaper_lanes_window(d, def, &mut b),
            "ducker" => self.ducker_window(d, def, &mut b),
            "voice-shifter" => self.voice_shifter_window(d, def, &mut b),
            "lfo" => self.lfo_window(d, def, &mut b, &k),
            "grains" => self.grains_window(d, def, &mut b),
            "weave" => self.weave_window(d, def, &mut b),
            "carve" => self.carve_window(d, def, &mut b),
            _ if is_wave_window(def) || def.id == "bitcrusher" => self.wave_window(d, def, &mut b),
            "utility" => self.utility_window(d, def, &mut b),
            "widener" => self.widener_window(d, def, &mut b),
            "tuner" => self.tuner_window(d, def, &mut b),
            "spectrum" => self.spectrum_window(d, def, &mut b),
            "trance-gate" => self.trance_gate_window(d, def, &mut b),
            _ if is_repair_window(def) => self.repair_window(d, def, &mut b),
            _ => self.field_window(d, def, &mut b),
        }
        let (mut meters, mut ticks, ticks_x) = self.window_meters(d.id, &k);
        if def.id == "trance-gate" || def.id == "lfo" || covered {
            meters.clear();
            ticks.clear();
        }
        if let Some(key) = key_meter(def) {
            self.add_key_meter(d, def, &key, &mut meters);
        }
        // The Tuner meters its input only; the Spectrum its level.
        if matches!(def.id, "tuner" | "spectrum") {
            meters.remove(0);
            meters[0].label = s(if def.id == "tuner" { "In" } else { "Level" });
        }
        Some(WinView {
            visible: true,
            w: k.w * Z,
            h: k.h * Z,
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

    /// The Key meter: a column before In and Out, dim while the curve follows the song, with the
    /// level that starts it.
    fn add_key_meter(&self, d: &Device, def: &'static DeviceDef, key: &KeyMeter, meters: &mut Vec<WinMeter>) {
        let m = self.devices.wins.key.get(&d.id).cloned().unwrap_or_else(Meters::new);
        let first = meters[0].clone();
        let threshold = self.panel_value(d, def, &def.params[key.threshold]);
        // Levels below the column's foot keep the mark at the foot.
        let mark = first.h * ((METER_TOP_DB - threshold) / (METER_TOP_DB - METER_MIN_DB)).min(1.0);
        let synced = self.panel_value(d, def, &def.params[key.trigger]) < 0.5;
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
                x: first.x - KEY_METER_W * Z,
                label_x: first.label_x - KEY_METER_W * Z,
                ..first
            },
        );
    }

    /// In / Out meter columns in the strip right of the display, and the x of the ruler's
    /// numerals (content points). The EQs' strip is 136 wide with each bar under its label;
    /// the field windows' is 114, two 54 pt columns with the bar at the left of each.
    fn window_meters(&self, id: DeviceId, k: &Kit) -> (Vec<WinMeter>, Vec<PanelTick>, f32) {
        let m = self.devices.wins.meters.get(&id).cloned().unwrap_or_else(Meters::new);
        let (dx, dy, dw, dh) = k.display;
        let (y, h) = if k.meters.1 > 0.0 { k.meters } else { (dy, dh) };
        let (top, bar_h) = (y + k.bars, h - k.bars - METERS_FOOT);
        let x = if k.narrow { k.w - 130.0 } else { dx + dw + k.aside + METERS_GAP };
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
        // A short bar has room for every other number, and a number stays beside the bar.
        let hidden = |db: f32| bar_h < SHORT_METER && (db == 6.0 || db == -48.0);
        let ticks = METER_TICKS
            .iter()
            .map(|db| PanelTick {
                y: bar_h * (METER_TOP_DB - db) / span * Z,
                text: s(if hidden(*db) {
                    String::new()
                } else if *db > 0.0 {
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

    /// The analyser frame a window draws (dBFS, log spaced 20 Hz .. 20 kHz) and whether it is
    /// held; None while the analyser is off or has nothing above its floor.
    pub(crate) fn window_spectrum(&self, id: DeviceId) -> Option<(&[f32], bool)> {
        if self.devices.wins.analyzer.get(&id).copied().unwrap_or_default() == Analyzer::Off {
            return None;
        }
        let sp = self.devices.wins.spectra.get(&id)?;
        sp.on_screen().then(|| (sp.shown.as_slice(), self.devices.wins.held.contains(&id)))
    }

    /// Engine peaks -> meter ballistics of every open window (each poll tick).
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
            if let Some(key) = self.project().device(id).and_then(dstudio_core::builtin::def_of).and_then(key_meter) {
                let db = self.devices.panel.canvas.readouts.get(&id).and_then(|r| r.get(key.readout)).copied().unwrap_or(f32::NEG_INFINITY);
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
