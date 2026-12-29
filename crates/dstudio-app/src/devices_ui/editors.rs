//! Custom device views (layout `View::Custom`): the Trance Gate's step ring and
//! envelope, the Shaper's lane tabs and curve editor, and the Arpeggiator (arp.rs).
//!
//! All are drawn on the shared custom-body canvas (PanelCanvas, painted by
//! DeviceCanvas in ui/device_panel.slint) with `interactive` set: Rust builds
//! paths and texts in canvas coordinates and the canvas sends every pointer
//! event back to [Controller::panel_editor], where hit testing, gestures and
//! menus live. Lengths are the 100%-zoom card
//! measurements (pt, card relative); [Z] scales them to the 85% UI.
//!
//! Gestures follow the generic panel: while a gesture runs its values go to
//! the engine live (se_builtin_set_param) and the release commits ONE undo
//! step (a batch when several parameters move); Escape or a cancelled pointer
//! restores the values from before the gesture. Single clicks (toggles, menu
//! picks) are single commands.

mod arp;
mod ducker;
mod voice;
pub(crate) use ducker::SHAPES_H as DUCK_SHAPES_H;
pub(crate) mod follow;

use crate::controller::Controller;
use crate::devices::{DevMenu, MenuPick};
use crate::devices_ui::panel::{DIAL_Y, KNOB_RATE, Z};
use crate::text_measure::value_width;
use crate::{DeviceCard, PanelCanvas, PanelKnob, PanelPath, PanelText};
use dstudio_core::builtin::DeviceDef;
use dstudio_core::builtin::ducker as dk;
use dstudio_core::builtin::shaper::{self as sh, Point};
use dstudio_core::builtin::trance_gate as tg;
use dstudio_core::{Command, Device, DeviceId, PPQ};
use slint::{Color, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

/// The field starts under the card header (px) and runs to the card bottom.
const FIELD_Y: f32 = 27.0;
const CARD_H: f32 = 265.0;
// PanelCanvas.cursor codes (shared with src/devices_ui/panel_graph.rs: 1 move, 2 ew-resize, 3 ns-resize).
const CURSOR_MOVE: i32 = 1;
const CURSOR_EW: i32 = 2;
const CURSOR_NS: i32 = 3;
const CURSOR_POINTER: i32 = 4;
const CURSOR_CROSSHAIR: i32 = 5;
const MINUS: char = '\u{2212}';

/// A pointer event on a field (ui/device_panel.slint FieldView).
#[derive(Debug, Clone, Copy, Default)]
pub struct CanvasEvent {
    pub kind: i32,
    pub x: f32,
    pub y: f32,
    pub wx: f32,
    pub wy: f32,
    pub shift: bool,
    pub alt: bool,
    pub wheel: f32,
}

impl CanvasEvent {
    /// Card-relative coordinates (pt at 100%).
    fn pt(&self) -> (f32, f32) {
        (self.x / Z, (self.y + tg_geo().origin_y) / Z)
    }
}

const DOWN: i32 = 0;
const MOVE: i32 = 1;
const UP: i32 = 2;
const CANCEL: i32 = 3;
const HOVER: i32 = 4;
const RIGHT: i32 = 5;
const DOUBLE: i32 = 6;
const WHEEL: i32 = 7;
const LEAVE: i32 = 8;

/// What the pointer is over.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Hit {
    #[default]
    None,
    // Trance Gate
    Step(usize),
    StepCount,
    StepMore,
    StepFewer,
    Rate,
    Pattern(usize),
    EnvA,
    EnvD,
    EnvR,
    Hole,
    // Shaper
    LaneOn(usize),
    Lane(usize),
    Shape,
    Band,
    Split,
    FilterType,
    Resonance,
    Bits,
    Decimate,
    CurvePoint(usize),
    Mid(usize),
    Plot,
    Trigger,
    /// A ready shape in the window's row.
    Ready(usize),
    FilterHigh,
    FilterLow,
    Arp(arp::ArpHit),
    Duck(ducker::DuckHit),
    Voice(voice::VoiceHit),
    Follow(follow::FollowHit),
}

/// The drawn curve a device edits: the shown lane of the Shaper, or the Ducker's only one.
#[derive(Debug, Clone, Copy, PartialEq)]
enum CurveOf {
    Lane(usize),
    Ducker,
}

impl CurveOf {
    fn points(self, values: &[f32]) -> Vec<Point> {
        match self {
            CurveOf::Lane(l) => sh::lane_points(values, l),
            CurveOf::Ducker => dk::points(values),
        }
    }

    fn writes(self, points: &[Point]) -> Vec<(&'static str, f32)> {
        match self {
            CurveOf::Lane(l) => sh::lane_writes(l, points),
            CurveOf::Ducker => dk::writes(points),
        }
    }

    /// The height the curve does nothing at.
    fn rest(self) -> f32 {
        if let CurveOf::Lane(l) = self { sh::REST[l] } else { 1.0 }
    }

    /// Steps a dragged point's height snaps to: semitones on the Pitch lane, else percent.
    fn steps(self) -> f32 {
        if self == CurveOf::Lane(6) { 24.0 } else { 100.0 }
    }
}

#[derive(Debug, Clone)]
enum Gesture {
    /// Trance Gate ring: every step crossed gets the state of the first one.
    Paint { device: DeviceId, on: bool, last: usize },
    /// A value cell / counter / pill dragged like a knob (Controller::panel_drag);
    /// a release without movement opens `menu` when it has one.
    Param { device: DeviceId, menu: Option<i32> },
    /// Trance Gate envelope handle; the time axis is fixed at press.
    Env { device: DeviceId, handle: Hit, span: f32, gate_ms: f32 },
    /// Point of a drawn curve (or bend handle when `mid`).
    Curve { device: DeviceId, curve: CurveOf, k: usize, mid: bool, pts: Vec<Point>, raw: (f32, f32), last: (f32, f32) },
    /// Arpeggiator steps, ties or range: what is dragged (its last step), the value a tie drag
    /// paints or the key a range drag started on, and the values from before.
    Arp { device: DeviceId, hit: arp::ArpHit, start: f32, from: Vec<f32> },
}

/// Custom view state (lives in the panel state).
#[derive(Debug, Default)]
pub struct ViewState {
    hover: Option<(DeviceId, Hit, (f32, f32))>,
    gesture: Option<Gesture>,
    /// Values a running gesture has sent to the engine but not committed.
    live: HashMap<(DeviceId, usize), f32>,
    /// Selected lane (Shaper, Arpeggiator) and the Shaper's grid divisions per device (UI state).
    lane: HashMap<DeviceId, usize>,
    grid: HashMap<DeviceId, u32>,
    /// Trance Gate pattern clipboard (mask, steps) and Shaper shape clipboard,
    /// shared by every device of the kind.
    pattern_clip: Option<(u32, u32)>,
    /// What each Follow makes of its track, worked out once per project change.
    strips: RefCell<HashMap<DeviceId, (u64, Rc<follow::Strip>)>>,
    /// Where the playhead was in Follow's strip when it was last drawn.
    strip_at: i64,
    shape_clip: Option<Vec<Point>>,
    /// Window position of the press that may open a menu on release.
    menu_at: (f32, f32),
}

// Menu action codes (MenuPick::View).
const TG_CLEAR: i32 = 10;
const TG_FILL: i32 = 11;
const TG_INVERT: i32 = 12;
const TG_ROT_LEFT: i32 = 13;
const TG_ROT_RIGHT: i32 = 14;
const TG_COPY: i32 = 15;
const TG_PASTE: i32 = 16;
const SH_FLIP: i32 = 1;
const SH_REVERSE: i32 = 2;
const SH_CLEAR: i32 = 3;
const SH_COPY: i32 = 4;
const SH_PASTE: i32 = 5;
const SH_SHAPE: i32 = 100; // + library index
const SH_GRID: i32 = 200; // + divisions
const SH_TRIGGER_SYNC: i32 = 300;
const SH_TRIGGER_SELF: i32 = 301;
const SH_TRIGGER_TRACK: i32 = 1000; // + project track index

// ---------------------------------------------------------------- drawing

/// Ground of a picture drawn inside a card (opaque, so that the light theme can turn it).
const WELL: Color = Color::from_rgb_u8(0x18, 0x19, 0x1d);

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_argb_u8((a.clamp(0.0, 1.0) * 255.0).round() as u8, r, g, b)
}
fn ink(a: f32) -> Color {
    rgba(255, 255, 255, a)
}
fn alpha(c: Color, a: f32) -> Color {
    Color::from_argb_u8((a.clamp(0.0, 1.0) * 255.0).round() as u8, c.red(), c.green(), c.blue())
}
fn none() -> Color {
    Color::from_argb_u8(0, 0, 0, 0)
}
/// Field x / y (px) of a card-relative coordinate (pt at 100%).
fn fx(x: f32) -> f32 {
    x * Z
}
fn fy(y: f32) -> f32 {
    y * Z - tg_geo().origin_y
}

/// SVG path data in field px from card coordinates (pt at 100%).
#[derive(Default)]
struct PathData(String);

impl PathData {
    fn m(mut self, x: f32, y: f32) -> Self {
        let _ = write!(self.0, "M{:.2} {:.2} ", fx(x), fy(y));
        self
    }
    fn l(mut self, x: f32, y: f32) -> Self {
        let _ = write!(self.0, "L{:.2} {:.2} ", fx(x), fy(y));
        self
    }
    /// Arc to (x, y) with radius r (card units); sweep = clockwise on screen.
    fn a(mut self, r: f32, large: bool, sweep: bool, x: f32, y: f32) -> Self {
        let _ = write!(self.0, "A{:.2} {:.2} 0 {} {} {:.2} {:.2} ", r * Z, r * Z, large as u8, sweep as u8, fx(x), fy(y));
        self
    }
    fn z(mut self) -> Self {
        self.0.push_str("Z ");
        self
    }
    fn poly(mut self, pts: &[(f32, f32)]) -> Self {
        for (i, (x, y)) in pts.iter().enumerate() {
            self = if i == 0 { self.m(*x, *y) } else { self.l(*x, *y) };
        }
        self
    }
    fn rrect(self, x: f32, y: f32, w: f32, h: f32, r: f32) -> Self {
        let r = r.min(w / 2.0).min(h / 2.0);
        self.m(x + r, y)
            .l(x + w - r, y)
            .a(r, false, true, x + w, y + r)
            .l(x + w, y + h - r)
            .a(r, false, true, x + w - r, y + h)
            .l(x + r, y + h)
            .a(r, false, true, x, y + h - r)
            .l(x, y + r)
            .a(r, false, true, x + r, y)
            .z()
    }
    fn circle(self, cx: f32, cy: f32, r: f32) -> Self {
        self.m(cx - r, cy).a(r, true, true, cx + r, cy).a(r, true, true, cx - r, cy).z()
    }
    fn empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Default)]
struct Canvas {
    paths: Vec<PanelPath>,
    texts: Vec<PanelText>,
    /// Its height (px) in a window; 0: a card's.
    h: f32,
}

impl Canvas {
    fn of_height(h: f32) -> Canvas {
        Canvas { h: h * Z, ..Default::default() }
    }
    fn path(&mut self, d: PathData, stroke: Color, width: f32, fill: Color) {
        if !d.empty() {
            self.paths.push(PanelPath { commands: d.0.into(), stroke, width: width * Z, fill, fill2: fill });
        }
    }
    fn fill(&mut self, d: PathData, c: Color) {
        self.path(d, none(), 0.0, c);
    }
    /// Fill that runs from the opacity `top.1` at the height `top.0` to `bottom.1` at `bottom.0`.
    fn shade(&mut self, d: PathData, c: Color, top: (f32, f32), bottom: (f32, f32)) {
        // A path's gradient spans the whole canvas.
        let h = if self.h > 0.0 { self.h } else { (CARD_H - FIELD_Y) * Z };
        let at = |y: f32| top.1 + (bottom.1 - top.1) * (y - fy(top.0)) / (fy(bottom.0) - fy(top.0));
        self.path(d, none(), 0.0, alpha(c, at(0.0)));
        if let Some(p) = self.paths.last_mut() {
            p.fill2 = alpha(c, at(h));
        }
    }
    fn stroke(&mut self, d: PathData, c: Color, w: f32) {
        self.path(d, c, w, none());
    }
    /// Text in a box (card units); align 0 left, 1 centre, 2 right.
    fn text(&mut self, x: f32, y: f32, w: f32, h: f32, text: impl Into<SharedString>, color: Color, size: f32, weight: i32, align: i32) {
        self.texts.push(PanelText { x: fx(x), y: fy(y), w: w * Z, h: h * Z, text: text.into(), color, size: size * Z, weight, align });
    }
    /// A rounded value pill: fill, optional label text, value text, chevron.
    fn pill(&mut self, x: f32, y: f32, w: f32, h: f32, hot: bool) {
        self.fill(
            PathData::default().rrect(x, y, w, h, h / 2.0),
            if hot { rgba(0x33, 0x34, 0x3a, 1.0) } else { rgba(0x2a, 0x2b, 0x30, 1.0) },
        );
    }
    /// A pill drawn as an outline, filled while the pointer is on it.
    fn outlined(&mut self, x: f32, y: f32, w: f32, h: f32, hot: bool) {
        self.path(
            PathData::default().rrect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, h / 2.0),
            rgba(0x38, 0x39, 0x3e, 1.0),
            1.0,
            if hot { rgba(0x33, 0x34, 0x3a, 1.0) } else { none() },
        );
    }
    fn chevron(&mut self, cx: f32, cy: f32, down: bool, c: Color) {
        let s = if down { 1.0 } else { -1.0 };
        self.stroke(PathData::default().m(cx - 3.5, cy - 1.75 * s).l(cx, cy + 1.75 * s).l(cx + 3.5, cy - 1.75 * s), c, 1.4);
    }
    fn into_canvas(self, w: f32, cursor: i32) -> PanelCanvas {
        PanelCanvas {
            visible: true,
            x: 0.0,
            y: FIELD_Y,
            w: w * Z,
            h: CARD_H - FIELD_Y,
            paths: ModelRc::from(Rc::new(VecModel::from(self.paths))),
            texts: ModelRc::from(Rc::new(VecModel::from(self.texts))),
            interactive: true,
            cursor,
            ..Default::default()
        }
    }
}

fn in_rect(p: (f32, f32), x: f32, y: f32, w: f32, h: f32) -> bool {
    p.0 >= x && p.0 <= x + w && p.1 >= y && p.1 <= y + h
}

fn knob(def: &DeviceDef, value: f32, index: usize, centre_x: f32) -> PanelKnob {
    let p = &def.params[index];
    PanelKnob {
        param: index as i32,
        x: (centre_x - 31.0) * Z,
        y: DIAL_Y * Z,
        label: p.label.into(),
        value: p.format(value).into(),
        norm: p.to_normalized(value),
        ..Default::default()
    }
}

fn fmt_num(v: f32) -> String {
    let s = if (v - v.round()).abs() < 0.05 { format!("{:.0}", v.round()) } else { format!("{v:.1}") };
    s.replace('-', &MINUS.to_string())
}

// ---------------------------------------------------------------- trance gate model

/// Envelope settings in ms (sustain 0..1).
#[derive(Debug, Clone, Copy)]
struct Adsr {
    a: f32,
    d: f32,
    s: f32,
    r: f32,
}

/// Linear envelope (the engine's model): attack to 1, decay to sustain, release to 0.
#[derive(Debug, Clone, Copy, Default)]
struct EnvSim {
    level: f32,
    stage: u8, // 0 idle, 1 attack, 2 decay, 3 sustain, 4 release
    rel_rate: f32,
}

impl EnvSim {
    /// A step starts: one that is on opens the gate, or leaves it open after another.
    fn gate(&mut self, on: bool, e: &Adsr) {
        if on {
            if matches!(self.stage, 0 | 4) {
                self.stage = 1;
            }
        } else if self.stage != 0 && self.stage != 4 {
            self.stage = 4;
            self.rel_rate = self.level / e.r.max(0.5);
        }
    }
    /// Advance by `ms` exactly: every stage is linear, so each one is consumed
    /// in one step (cost independent of the time span).
    fn advance(&mut self, mut ms: f32, e: &Adsr) {
        while ms > 0.0 {
            let (rate, end, next) = match self.stage {
                1 => (1.0 / e.a.max(0.5), 1.0, 2),
                2 => (-(1.0 - e.s) / e.d.max(1.0), e.s, 3),
                4 => (-self.rel_rate, 0.0, 0),
                3 => {
                    self.level = e.s;
                    return;
                }
                _ => {
                    self.level = 0.0;
                    return;
                }
            };
            let need = if rate == 0.0 { 0.0 } else { (end - self.level) / rate };
            if need > ms {
                self.level += rate * ms;
                return;
            }
            self.level = end;
            self.stage = next;
            ms -= need.max(0.0);
        }
    }
}

/// Step index at time t (in steps) with swing (0..1 of half a step on odd steps).
fn swung_step(u: f64, swing: f64) -> i64 {
    let k = u.floor();
    let ki = k as i64;
    if ki & 1 == 1 && u - k < swing * 0.5 { ki - 1 } else { ki }
}

/// Start of step i (in steps) with swing.
fn step_start(i: usize, swing: f32) -> f32 {
    i as f32 + if i % 2 == 1 { swing * 0.5 } else { 0.0 }
}

/// Gate level over one pattern cycle (480 samples), simulated three times
/// around so the first cycle's state is warmed up. Exact between step
/// boundaries: O(samples + steps) whatever the tempo and rate.
fn ring_levels(e: &Adsr, steps: u32, mask: u32, swing: f32, step_ms: f32) -> Vec<f32> {
    const N: usize = 480;
    let steps = steps.max(1) as usize;
    let total = steps as f32 * step_ms;
    let gates: Vec<(f32, bool)> = (0..steps).map(|i| (step_start(i, swing) * step_ms, mask >> i & 1 == 1)).collect();
    let mut sim = EnvSim::default();
    let mut out = vec![0.0; N];
    for pass in 0..3 {
        let (mut t, mut next) = (0.0f32, 0usize);
        let run_to = |sim: &mut EnvSim, until: f32, t: &mut f32, next: &mut usize| {
            while *next < gates.len() && gates[*next].0 <= until {
                sim.advance(gates[*next].0 - *t, e);
                *t = gates[*next].0;
                sim.gate(gates[*next].1, e);
                *next += 1;
            }
            sim.advance(until - *t, e);
            *t = until;
        };
        for (j, slot) in out.iter_mut().enumerate() {
            run_to(&mut sim, total * (j + 1) as f32 / N as f32, &mut t, &mut next);
            if pass == 2 {
                *slot = sim.level;
            }
        }
    }
    out
}

/// Time axis of the envelope view: (gate-open ms, span ms).
fn env_span(e: &Adsr, step_ms: f32) -> (f32, f32) {
    let gate = (2.0 * step_ms).max(e.a + e.d + step_ms / 2.0);
    let raw = 1.12 * (gate + e.r);
    let grid = if raw < 1000.0 { 50.0 } else { 100.0 };
    (gate, ((raw / grid).ceil() * grid).max(300.0))
}

// Trance Gate geometry (pt at 100%): the card's, card relative, and the expanded
// window's, relative to the top left of the window's canvas.
const TG_W: f32 = 528.0;
const TG_KNOB_X: f32 = 229.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct TgGeo {
    /// Ring centre and outer radius; the inner radius is 0.6 of it.
    cx: f32,
    cy: f32,
    r: f32,
    /// Scale of the ring's centre (step counter, chevrons, rate) and of small text.
    s: f32,
    ts: f32,
    /// Pattern track, and its caption (x, y, h).
    pat: (f32, f32, f32, f32),
    pat_label: (f32, f32, f32),
    /// Envelope well and its fill, its caption (x, y), and the plot: x0, y0 (level 1), x1, y1 (level 0).
    env: (f32, f32, f32, f32),
    env_label: (f32, f32),
    plot: (f32, f32, f32, f32),
    /// Field y (px) of y = 0: the card's canvas starts below its header.
    origin_y: f32,
    window: bool,
}

const TG_CARD: TgGeo = TgGeo {
    cx: 98.0,
    cy: 157.5,
    r: 83.0,
    s: 1.0,
    ts: 1.0,
    pat: (8.0, 285.0, 180.0, 18.0),
    pat_label: (8.0, 266.0, 19.0),
    env: (200.0, 85.0, 320.0, 104.0),
    env_label: (200.0, 66.0),
    plot: (210.0, 95.0, 510.0, 173.0),
    origin_y: FIELD_Y,
    window: false,
};

/// The window: the ring and pattern track on the left panel, the envelope across the display.
pub(crate) const TG_WIN: TgGeo = TgGeo {
    cx: 137.0,
    cy: 137.0,
    r: 127.5,
    s: 1.53,
    ts: 1.1,
    pat: (59.0, 277.0, 206.0, 28.0),
    pat_label: (10.0, 277.0, 28.0),
    env: (287.0, 0.0, 641.0, 203.0),
    env_label: (303.0, 3.0),
    plot: (303.0, 25.0, 912.0, 175.0),
    origin_y: 0.0,
    window: true,
};

#[cfg(test)]
impl TgGeo {
    pub(crate) fn ring_cx(&self) -> f32 {
        self.cx
    }
    pub(crate) fn ring_cy(&self) -> f32 {
        self.cy
    }
    pub(crate) fn ring_r(&self) -> f32 {
        self.r
    }
}

thread_local! {
    static TG_GEO: std::cell::Cell<TgGeo> = const { std::cell::Cell::new(TG_CARD) };
}

/// The Trance Gate geometry being drawn or hit tested.
fn tg_geo() -> TgGeo {
    TG_GEO.with(|g| g.get())
}

/// Draws and hit tests with `g` until dropped.
pub(crate) struct TgScope(TgGeo);

impl TgScope {
    pub(crate) fn new(g: TgGeo) -> Self {
        Self(TG_GEO.with(|c| c.replace(g)))
    }

    /// The current geometry with the canvas starting at its own top, as in a window.
    fn window_origin() -> Self {
        Self::new(TgGeo { origin_y: 0.0, ..tg_geo() })
    }
}

impl Drop for TgScope {
    fn drop(&mut self) {
        TG_GEO.with(|c| c.set(self.0));
    }
}

fn tg_cursor(hit: Hit) -> i32 {
    match hit {
        Hit::Step(_) | Hit::Pattern(_) | Hit::StepMore | Hit::StepFewer | Hit::Rate => CURSOR_POINTER,
        Hit::StepCount => CURSOR_NS,
        Hit::EnvA | Hit::EnvR => CURSOR_EW,
        Hit::EnvD => CURSOR_MOVE,
        _ => 0,
    }
}

fn step_angle(i: f32, steps: u32) -> f32 {
    std::f32::consts::TAU * i / steps.max(1) as f32
}
/// Bands of the ring pieces' fill over its even part, which brighten it towards the envelope.
const RING_BANDS: usize = 8;

fn polar(r: f32, a: f32) -> (f32, f32) {
    let g = tg_geo();
    (g.cx + r * a.sin(), g.cy - r * a.cos())
}
fn sector(r0: f32, r1: f32, a0: f32, a1: f32) -> PathData {
    let (o0, o1, i1, i0) = (polar(r1, a0), polar(r1, a1), polar(r0, a1), polar(r0, a0));
    let large = a1 - a0 > std::f32::consts::PI;
    PathData::default().m(o0.0, o0.1).a(r1, large, true, o1.0, o1.1).l(i1.0, i1.1).a(r0, large, false, i0.0, i0.1).z()
}

// ---------------------------------------------------------------- shaper model

// Shaper geometry (pt at 100%, card relative).
const SH_W: f32 = 501.0;
const SH_KNOBS: [f32; 5] = [39.0, 111.0, 315.0, 388.5, 461.5];

/// Where the Shaper's editor draws: the card's, or its window's (relative to the top left of
/// the window's canvas, which starts at the lane tabs above the display).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ShGeo {
    tabs_y: f32,
    tab_x: [f32; 7],
    /// Strip row: pill top, 19 tall.
    strip_y: f32,
    /// Curve well and its plot: x0, y top (1), x1, y bottom (0).
    well: (f32, f32, f32, f32),
    plot: (f32, f32, f32, f32),
    /// Trigger pill.
    trigger: (f32, f32, f32, f32),
    /// The window: the strip's and the Trigger's controls stand in its header and card, and the
    /// ready shapes in a row under the display.
    window: bool,
}

const SH_CARD: ShGeo = ShGeo {
    tabs_y: 50.0,
    tab_x: [16.0, 95.5, 161.0, 232.5, 291.5, 357.0, 428.0],
    strip_y: 71.5,
    well: (8.0, 100.0, 485.0, 116.0),
    plot: (48.0, 109.0, 483.0, 206.0),
    trigger: (153.5, 246.0, 119.0, 19.0),
    window: false,
};

/// The window: the tabs over the display, the curve across it.
pub(crate) const SH_WIN: ShGeo = ShGeo {
    tabs_y: 20.0,
    tab_x: [8.0, 95.0, 168.0, 246.5, 313.0, 386.0, 465.0],
    well: (0.0, 48.0, 782.0, 229.0),
    plot: (60.0, 60.0, 768.0, 265.0),
    window: true,
    ..SH_CARD
};
/// Room its row of ready shapes takes under the display.
pub(crate) const SHAPER_SHAPES_H: f32 = 40.0;
const SH_SHAPES: ShapeRow = ShapeRow { x: 62.0, y: 290.0, step: 78.0 };

/// A row of ready shapes drawn as pictures on a dark track: the first one's left edge, the row's
/// top, and the space from one to the next.
struct ShapeRow {
    x: f32,
    y: f32,
    step: f32,
}

impl ShapeRow {
    const H: f32 = 24.0;
    const PICTURE: (f32, f32) = (35.0, 13.0);

    fn draw(&self, c: &mut Canvas, shapes: &[sh::Shape], own: Option<usize>, hot: Option<usize>, accent: Color) {
        let w = self.step * shapes.len() as f32 + 2.0;
        c.fill(PathData::default().rrect(self.x - 2.0, self.y - 1.0, w, Self::H + 2.0, 8.0), ink(0.02));
        for (i, s) in shapes.iter().enumerate() {
            let left = self.x + self.step * i as f32 + (self.step - 2.0 - Self::PICTURE.0) / 2.0;
            let at = |p: (f32, f32)| (left + p.0 * Self::PICTURE.0, self.y + 5.5 + (1.0 - p.1) * Self::PICTURE.1);
            let line: Vec<(f32, f32)> = curve_line(&sh::shape_points(s), 40).into_iter().map(at).collect();
            let color = if own == Some(i) { accent } else { ink(if hot == Some(i) { 0.9 } else { 0.4 }) };
            c.stroke(PathData::default().poly(&line), color, 1.0);
        }
    }

    /// The shape at `p`, of `count`.
    fn hit(&self, p: (f32, f32), count: usize) -> Option<usize> {
        let inside = in_rect(p, self.x, self.y, self.step * count as f32 - 0.1, Self::H);
        inside.then(|| ((p.0 - self.x) / self.step) as usize)
    }
}

#[cfg(test)]
impl ShGeo {
    /// A point on lane `l`'s name in the tab row.
    pub(crate) fn tab_name(&self, l: usize) -> (f32, f32) {
        (self.tab_x[l] + 20.0, self.tabs_y)
    }
}

thread_local! {
    static SH_GEO: std::cell::Cell<ShGeo> = const { std::cell::Cell::new(SH_CARD) };
}

fn sh_geo() -> ShGeo {
    SH_GEO.with(|g| g.get())
}

/// Draws and hit tests the Shaper with `g` (and the window's origin) until dropped.
pub(crate) struct ShScope(ShGeo, Option<TgScope>);

impl ShScope {
    pub(crate) fn new(g: ShGeo) -> Self {
        Self(SH_GEO.with(|c| c.replace(g)), Some(TgScope::window_origin()))
    }

    /// The same on a card, whose canvas starts below the header.
    fn on_card(g: ShGeo) -> Self {
        Self(SH_GEO.with(|c| c.replace(g)), None)
    }
}

impl Drop for ShScope {
    fn drop(&mut self) {
        SH_GEO.with(|c| c.set(self.0));
        self.1.take();
    }
}

fn sh_px(x: f32) -> f32 {
    let p = sh_geo().plot;
    p.0 + x * (p.2 - p.0)
}
fn sh_py(y: f32) -> f32 {
    let p = sh_geo().plot;
    p.3 - y * (p.3 - p.1)
}
fn sh_x_of(px: f32) -> f32 {
    let p = sh_geo().plot;
    ((px - p.0) / (p.2 - p.0)).clamp(0.0, 1.0)
}
fn sh_y_of(py: f32) -> f32 {
    let p = sh_geo().plot;
    ((p.3 - py) / (p.3 - p.1)).clamp(0.0, 1.0)
}

/// Height of the strip row's pills.
const STRIP_H: f32 = 19.0;
/// Gap between them.
const STRIP_GAP: f32 = 16.0;

/// One pill of the strip row: its dim name, then the value. `w` spans both.
#[derive(Debug, Clone, Copy)]
struct StripPill {
    hit: Hit,
    x: f32,
    w: f32,
    name: &'static str,
    /// Value text's left edge.
    value_x: f32,
    menu: bool,
}

fn draw_pill(p: &StripPill, y: f32, value: &str, accent: Color, hot: bool, dim: f32, c: &mut Canvas) {
    c.outlined(p.x, y, p.w, STRIP_H, hot);
    c.text(p.x + 8.0, y, p.value_x - p.x, STRIP_H, p.name, ink(0.4 * dim), 10.0, 500, 0);
    // Menus read in white, dragged values in the accent, as on the other cards.
    let color = if p.menu { ink(0.75 * dim) } else { alpha(accent.brighter(if hot { 0.3 } else { 0.0 }), dim) };
    c.text(p.value_x, y, p.w, STRIP_H, value, color, 10.0, 600, 0);
    if p.menu {
        c.chevron(p.x + p.w - 10.5, y + STRIP_H / 2.0, true, ink(0.5 * dim));
    }
}

/// The strip row of `lane`, left to right: Shape and Band (with its Split once the band is not
/// the whole signal), then the Filter or Crush lane's own controls. Pills are sized to
/// their longest choice, so a pick never moves the ones after it.
fn strip_row(def: &DeviceDef, lane: usize, banded: bool) -> Vec<StripPill> {
    let mut row: Vec<StripPill> = Vec::with_capacity(5);
    let mut x = 8.0;
    let mut push = |hit: Hit, name: &'static str, longest: f32, menu: bool, joined: bool| {
        let value_x = if name.is_empty() { x + 8.0 } else { x + 13.0 + value_width(name) };
        let w = (value_x - x + longest + if menu { 22.0 } else { 8.0 }).ceil();
        row.push(StripPill { hit, x, w, name, value_x, menu });
        x += w + if joined { 0.0 } else { STRIP_GAP };
    };
    let longest = |texts: &mut dyn Iterator<Item = &str>| texts.map(value_width).fold(0.0, f32::max);
    push(Hit::Shape, "Shape", longest(&mut sh::SHAPES[lane].iter().map(|s| s.name)), true, false);
    push(Hit::Band, "Band", longest(&mut def.params[sh::lane_base(lane) + sh::BAND].choices.iter().copied()), true, banded);
    if banded {
        push(Hit::Split, "", value_width("8.88 kHz"), false, false);
    }
    match lane {
        4 => {
            push(Hit::FilterType, "Type", longest(&mut def.params[5].choices.iter().copied()), true, false);
            push(Hit::Resonance, "Q", value_width("88.8"), false, false);
        }
        5 => {
            push(Hit::Bits, "Bits", value_width("88 bits"), false, false);
            push(Hit::Decimate, "Decimate", value_width("88.8x"), false, false);
        }
        _ => {}
    }
    row
}

/// Lane value text at curve height y.
/// `max_beats`: the Time lane's longest repeat at the project tempo
/// ([sh::TIME_MAX_SECONDS]); a deeper point reads as that limit.
fn lane_text(lane: usize, y: f32, depth: f32, quarters: f64, max_beats: f64, low: f32, high: f32) -> String {
    match lane {
        0 => format!("{}%", (100.0 * (1.0 - depth * (1.0 - y))).round()),
        1 => {
            let want = (y * depth) as f64 * quarters;
            let b = (want.min(max_beats) * 100.0).round() / 100.0;
            let text = if b == 0.0 {
                "Now".to_string()
            } else if (b - 1.0).abs() < 1e-9 {
                "1 beat".into()
            } else {
                format!("{b} beats")
            };
            if want > max_beats + 1e-9 { format!("{text} (max)") } else { text }
        }
        2 => format!("{}%", (100.0 * (1.0 + depth * (2.0 * y - 1.0))).round()),
        3 => {
            let v = depth * (2.0 * y - 1.0);
            let n = (100.0 * v.abs()).round();
            if n == 0.0 {
                "C".into()
            } else if v < 0.0 {
                format!("{n}L")
            } else {
                format!("{n}R")
            }
        }
        4 => {
            let f = low * (high / low).powf(y);
            if f >= 1000.0 { format!("{:.1} kHz", f / 1000.0) } else { format!("{f:.0} Hz") }
        }
        5 => format!("{}%", (100.0 * depth * y).round()),
        _ => {
            let st = depth * (y - 0.5) * 24.0;
            if st.abs() < 0.05 { "0 st".into() } else { format!("{}{} st", if st > 0.0 { "+" } else { "" }, fmt_num(st)) }
        }
    }
}

/// Box (x, y, w, h) of the ruler label at curve height `y`: left of the plot.
fn ruler_box(y: f32) -> (f32, f32, f32, f32) {
    let g = sh_geo();
    (g.plot.0 - 35.0, sh_py(y) - 7.0, 32.0, 14.0)
}

/// The Filter lane's range labels sit in the ruler, against the plot's edge.
fn range_box(y: f32) -> (f32, f32, f32, f32) {
    let r = ruler_box(y);
    (r.0 - 5.0, r.1, r.2, r.3)
}

/// Short frequency text for the filter range labels ("12k", "150").
fn short_hz(f: f32) -> String {
    if f >= 1000.0 {
        let k = f / 1000.0;
        if k >= 10.0 || (k - k.round()).abs() < 0.05 { format!("{:.0}k", k) } else { format!("{k:.1}k") }
    } else {
        format!("{f:.0}")
    }
}

/// What of a drawn curve is at `p` (inside its plot's well): a point, a bend handle, or the plot.
fn curve_hit(p: (f32, f32), pts: &[Point]) -> Hit {
    let near = |x: f32, y: f32| ((p.0 - sh_px(x)).powi(2) + (p.1 - sh_py(y)).powi(2)).sqrt() <= 9.0;
    if let Some(k) = pts.iter().enumerate().rev().find(|(_, q)| near(q.x, q.y)).map(|(k, _)| k) {
        return Hit::CurvePoint(k);
    }
    for (k, w) in pts.windows(2).enumerate() {
        if (w[1].x - w[0].x).abs() < 1e-6 || (w[1].y - w[0].y).abs() < 1e-6 {
            continue;
        }
        let mx = 0.5 * (w[0].x + w[1].x);
        if near(mx, sh::eval(pts, mx)) {
            return Hit::Mid(k);
        }
    }
    Hit::Plot
}

/// A curve as a line of `n` steps across 0..1; two points at one x are drawn as a step.
fn curve_line(pts: &[Point], n: usize) -> Vec<(f32, f32)> {
    let mut line: Vec<(f32, f32)> = (0..=n).map(|i| i as f32 / n as f32).map(|x| (x, sh::eval(pts, x))).collect();
    for w in pts.windows(2).filter(|w| (w[1].x - w[0].x).abs() < 1e-6) {
        let at = line.iter().position(|(x, _)| *x >= w[0].x).unwrap_or(line.len());
        line.insert(at, (w[0].x, w[1].y));
        line.insert(at, (w[0].x, w[0].y));
    }
    line
}

/// Cursor over a drawn curve's parts.
fn curve_cursor(hit: Hit, pts: &[Point]) -> i32 {
    match hit {
        Hit::CurvePoint(k) if k > 0 && k + 1 < pts.len() => CURSOR_MOVE,
        Hit::CurvePoint(_) | Hit::Mid(_) => CURSOR_NS,
        Hit::Plot if pts.len() < sh::MAX_POINTS => CURSOR_CROSSHAIR,
        _ => 0,
    }
}

// ---------------------------------------------------------------- controller

impl Controller {
    /// Value of parameter `i` as shown: a running gesture's live value, else the panel value.
    fn fv(&self, d: &Device, def: &DeviceDef, i: usize) -> f32 {
        if let Some(v) = self.devices.panel.editors.live.get(&(d.id, i)) {
            return *v;
        }
        def.params.get(i).map_or(0.0, |p| self.panel_value(d, def, p))
    }

    fn values(&self, d: &Device, def: &DeviceDef) -> Vec<f32> {
        (0..def.params.len()).map(|i| self.fv(d, def, i)).collect()
    }

    /// Fill the card of a device whose layout has a custom view.
    pub(crate) fn custom_card(&self, name: &str, d: &Device, def: &'static DeviceDef, card: &mut DeviceCard) {
        match name {
            "trance-gate" => self.trance_gate_card(d, def, card),
            "shaper" => self.shaper_card(d, def, card),
            "ducker" => self.ducker_card(d, def, card),
            "voice-shifter" => self.voice_card(d, def, card),
            "arpeggiator" => self.arp_card(d, def, card),
            "follow" => self.follow_card(d, def, card),
            _ => {}
        }
    }

    fn hover_of(&self, id: DeviceId) -> (Hit, (f32, f32)) {
        match self.devices.panel.editors.hover {
            Some((d, h, p)) if d == id => (h, p),
            _ => (Hit::None, (-1.0, -1.0)),
        }
    }

    fn step_ms(&self, rate: usize) -> f32 {
        (60000.0 / self.bpm_now().max(1.0) * tg::RATE_QUARTERS[rate.min(tg::RATES.len() - 1)]) as f32
    }

    fn adsr(&self, d: &Device, def: &DeviceDef) -> Adsr {
        Adsr { a: self.fv(d, def, 2), d: self.fv(d, def, 3), s: self.fv(d, def, 4) / 100.0, r: self.fv(d, def, 5) }
    }

    /// (pattern index, steps, mask) of the active pattern.
    fn tg_pattern(&self, d: &Device, def: &DeviceDef) -> (usize, u32, u32) {
        let p = (self.fv(d, def, 0).round() as usize).min(tg::PATTERN_COUNT - 1);
        let base = 8 + 3 * p;
        let steps = (self.fv(d, def, base).round() as u32).clamp(1, tg::MAX_STEPS);
        (p, steps, tg::mask(self.fv(d, def, base + 1), self.fv(d, def, base + 2)))
    }

    fn trance_gate_card(&self, d: &Device, def: &'static DeviceDef, card: &mut DeviceCard) {
        let (hit, _) = self.hover_of(d.id);
        let mut c = Canvas::default();
        self.tg_draw(d, def, card.accent, &mut c);
        // Knobs: Attack, Decay, Sustain, Release, Swing, Mix (cells 50 wide, gap 4).
        let knobs: Vec<PanelKnob> = (2..8).map(|i| knob(def, self.fv(d, def, i), i, TG_KNOB_X + 54.0 * (i - 2) as f32)).collect();
        card.knobs = ModelRc::from(Rc::new(VecModel::from(knobs)));
        card.canvas = c.into_canvas(TG_W, tg_cursor(hit));
    }

    /// The Trance Gate's expanded window picture (src/devices_ui/window/ places it): the ring
    /// and pattern track on the left panel, the envelope across the display. `w` x `h` pt.
    pub(crate) fn trance_gate_window_canvas(&self, d: &Device, def: &'static DeviceDef, accent: Color, w: f32, h: f32) -> PanelCanvas {
        let _g = TgScope::new(TG_WIN);
        let (hit, _) = self.hover_of(d.id);
        let mut c = Canvas::of_height(h);
        self.tg_draw(d, def, accent, &mut c);
        PanelCanvas {
            visible: true,
            w: w * Z,
            h: h * Z,
            paths: ModelRc::from(Rc::new(VecModel::from(c.paths))),
            texts: ModelRc::from(Rc::new(VecModel::from(c.texts))),
            interactive: true,
            cursor: tg_cursor(hit),
            ..Default::default()
        }
    }

    /// The ring, pattern track and envelope in the current geometry ([`TgScope`]).
    fn tg_draw(&self, d: &Device, def: &'static DeviceDef, accent: Color, c: &mut Canvas) {
        let g = tg_geo();
        let (s, ri) = (g.s, 0.6 * g.r);
        let (hit, _) = self.hover_of(d.id);
        let (pattern, steps, mask) = self.tg_pattern(d, def);
        let rate = (self.fv(d, def, 1).round() as usize).min(tg::RATES.len() - 1);
        let swing = self.fv(d, def, 6) / 100.0;
        let env = self.adsr(d, def);
        let step_ms = self.step_ms(rate);

        // Ring: a piece for each off step and each run of on steps (swing-warped), then the
        // gate's level over them, which falls into the off step after a run.
        let gap = 1.1 / g.r;
        let count = steps as usize;
        let is_on = |i: usize| mask >> i & 1 == 1;
        let start = |i: usize| step_angle(if i == count { steps as f32 } else { step_start(i, swing) }, steps);
        let levels = ring_levels(&env, steps, mask, swing, step_ms);
        let n = levels.len();
        let r_of = |lv: f32| ri + (g.r - ri) * lv;
        let mut from = 0;
        while from < count {
            let on = is_on(from);
            let to = if on { (from..count).find(|&i| !is_on(i)).unwrap_or(count) } else { from + 1 };
            let (a0, a1) = (start(from) + gap, start(to) - gap);
            for i in from..to {
                if hit == Hit::Step(i) {
                    c.fill(sector(ri, g.r, start(i) + gap, start(i + 1) - gap), if on { alpha(accent, 0.08) } else { ink(0.055) });
                }
            }
            from = to;
            if a1 <= a0 {
                continue;
            }
            c.fill(sector(ri, g.r, a0, a1), if on { alpha(accent, 0.12) } else { ink(0.045) });
            let j0 = ((a0 / std::f32::consts::TAU) * n as f32).ceil() as usize;
            let j1 = (((a1 / std::f32::consts::TAU) * n as f32).floor() as usize).min(n - 1);
            let mut outer: Vec<(f32, f32)> = vec![polar(r_of(levels[j0.min(n - 1)]), a0)];
            let mut open = levels[j0.min(n - 1)] >= 0.004;
            for (j, lv) in levels.iter().enumerate().take(j1 + 1).skip(j0) {
                if !on && *lv < 0.004 {
                    break;
                }
                open |= *lv >= 0.004;
                outer.push(polar(r_of(*lv), std::f32::consts::TAU * j as f32 / n as f32));
            }
            if !open {
                continue;
            }
            if on {
                outer.push(polar(r_of(levels[j1]), a1));
            }
            // An even fill, then bands that each start further out.
            let strength = if on { 1.0 } else { 0.6 };
            for band in 0..=RING_BANDS {
                let k = band.saturating_sub(1) as f32 / RING_BANDS as f32;
                let mut shape = PathData::default().poly(&outer);
                for (x, y) in outer.iter().rev() {
                    let (dx, dy) = (x - g.cx, y - g.cy);
                    let r = (dx * dx + dy * dy).sqrt().max(ri);
                    let to = (ri + (r - ri) * k) / r;
                    shape = shape.l(g.cx + dx * to, g.cy + dy * to);
                }
                c.fill(shape.z(), alpha(accent, strength * if band == 0 { 0.2 } else { 0.045 }));
            }
            c.stroke(PathData::default().poly(&outer), accent, 1.5);
        }
        c.stroke(PathData::default().circle(g.cx, g.cy, ri - 4.2), ink(0.05), 1.0);
        // Playhead while the transport plays.
        if self.engine.transport().playing {
            let beats = self.playhead_ticks() as f64 / PPQ as f64;
            let pos = (beats / tg::RATE_QUARTERS[rate]).rem_euclid(steps as f64) as f32;
            if pos > 0.01 {
                let a1 = step_angle(pos, steps);
                let r = ri - 4.2;
                let (sx, sy) = polar(r, 0.0);
                let (ex, ey) = polar(r, a1);
                c.stroke(PathData::default().m(sx, sy).a(r, a1 > std::f32::consts::PI, true, ex, ey), alpha(accent, 0.7), 2.0);
            }
        }
        // Centre: step counter with chevrons, rate pill.
        let count_hot = matches!(hit, Hit::StepCount);
        c.text(
            g.cx - 32.0 * s,
            g.cy - 26.0 * s,
            48.0 * s,
            28.0 * s,
            steps.to_string(),
            ink(if count_hot { 1.0 } else { 0.92 }),
            28.0 * s,
            600,
            1,
        );
        for (k, h) in [(0, Hit::StepMore), (1, Hit::StepFewer)] {
            let enabled = if k == 0 { steps < tg::MAX_STEPS } else { steps > 1 };
            if g.window {
                let (cx, cy, s) = (g.cx + 28.7, g.cy + (-19.3 + 18.0 * k as f32), if k == 0 { 1.0 } else { -1.0 });
                let arrow = PathData::default().m(cx - 5.0, cy + 3.0 * s).l(cx, cy - 3.0 * s).l(cx + 5.0, cy + 3.0 * s).z();
                c.fill(
                    arrow,
                    ink(if !enabled {
                        0.15
                    } else if hit == h {
                        0.8
                    } else {
                        0.4
                    }),
                );
                continue;
            }
            let cy = g.cy + (-18.0 + 14.0 * k as f32) * s;
            c.chevron(
                g.cx + 19.0 * s,
                cy,
                k == 1,
                ink(if !enabled {
                    0.25
                } else if hit == h {
                    1.0
                } else {
                    0.7
                }),
            );
        }
        let rate_hot = hit == Hit::Rate;
        // The rate ends 9 pt left of its chevron; the window centres both under the count.
        let (end, cy) = if g.window { (g.cx + 5.7, g.cy + 23.0) } else { (g.cx + 18.0, g.cy + 14.0) };
        c.text(
            end - 44.0 * s,
            cy - 9.0 * s,
            44.0 * s,
            18.0 * s,
            tg::RATES[rate],
            if rate_hot { Color::from_rgb_u8(255, 255, 255) } else { accent.brighter(0.2) },
            13.0 * g.ts,
            600,
            2,
        );
        let chevron = if g.window { accent } else { rgba(0xa6, 0xa8, 0xad, 1.0) };
        c.chevron(if g.window { g.cx + 14.7 } else { g.cx + 23.0 }, cy, true, chevron);

        // Pattern choice track.
        c.text(g.pat_label.0, g.pat_label.1, 80.0, g.pat_label.2, "Pattern", ink(0.4), 12.0, 600, 0);
        if g.window {
            c.fill(PathData::default().rrect(g.pat.0, g.pat.1, g.pat.2, g.pat.3, g.pat.3 / 2.0), rgba(0, 0, 0, 0.45));
        } else {
            c.outlined(g.pat.0, g.pat.1, g.pat.2, g.pat.3, false);
        }
        let cell = g.pat.2 / tg::PATTERN_COUNT as f32;
        for i in 0..tg::PATTERN_COUNT {
            let x = g.pat.0 + cell * i as f32;
            let sel = i == pattern;
            if sel {
                c.fill(PathData::default().rrect(x + 2.0, g.pat.1 + 2.0, cell - 4.0, g.pat.3 - 4.0, (g.pat.3 - 4.0) / 2.0), accent);
            } else if hit == Hit::Pattern(i) {
                c.fill(PathData::default().rrect(x + 2.0, g.pat.1 + 2.0, cell - 4.0, g.pat.3 - 4.0, (g.pat.3 - 4.0) / 2.0), ink(0.04));
            }
            let col = if sel {
                rgba(0x17, 0x18, 0x1b, 1.0)
            } else if hit == Hit::Pattern(i) {
                ink(0.85)
            } else {
                ink(0.7)
            };
            c.text(x, g.pat.1, cell, g.pat.3, (i + 1).to_string(), col, 11.0 * g.ts, 600, 1);
        }

        // Envelope.
        c.text(g.env_label.0, g.env_label.1, 120.0, 19.0, "Envelope", ink(0.4), 12.0, 600, 0);
        if !g.window {
            c.fill(PathData::default().rrect(g.env.0, g.env.1, g.env.2, g.env.3, 6.0), rgba(0, 0, 0, 0.26));
        }
        let (gate_ms, span) = match &self.devices.panel.editors.gesture {
            Some(Gesture::Env { device, span, gate_ms, .. }) if *device == d.id => (*gate_ms, *span),
            _ => env_span(&env, step_ms),
        };
        let (x0, y0, x1, y1) = g.plot;
        let tx = |t: f32| x0 + (t / span).clamp(0.0, 1.0) * (x1 - x0);
        let ly = |l: f32| y1 - l.clamp(0.0, 1.0) * (y1 - y0);
        let mut grid = PathData::default();
        let mut t = step_ms;
        while t < span && step_ms > 1.0 {
            grid = grid.m(tx(t), y0).l(tx(t), y1);
            t += step_ms;
        }
        c.stroke(grid, ink(0.05), 1.0);
        c.stroke(PathData::default().m(x0, y1).l(x1, y1), ink(0.08), 1.0);
        c.fill(PathData::default().m(x0, y0).l(tx(gate_ms), y0).l(tx(gate_ms), y1).l(x0, y1).z(), alpha(accent, 0.07));
        let mut dash = PathData::default();
        let mut y = y0;
        while y < y1 {
            dash = dash.m(tx(gate_ms), y).l(tx(gate_ms), (y + 3.0).min(y1));
            y += 6.0;
        }
        c.stroke(dash, alpha(accent, 0.45), 1.0);
        // Gate level: open until gate_ms, then released.
        let mut sim = EnvSim::default();
        sim.gate(true, &env);
        let samples = 240;
        let mut pts = vec![(x0, ly(0.0))];
        let mut gated = true;
        let mut tt = 0.0f32;
        for k in 1..=samples {
            let target = span * k as f32 / samples as f32;
            if gated && target >= gate_ms {
                sim.advance(gate_ms - tt, &env);
                tt = gate_ms;
                sim.gate(false, &env);
                gated = false;
            }
            sim.advance(target - tt, &env);
            tt = target;
            pts.push((tx(target), ly(sim.level)));
        }
        let mut area = PathData::default().poly(&pts);
        area = area.l(x1, y1).l(x0, y1).z();
        c.shade(area, accent, (y0, 0.42), (y1, 0.12));
        c.stroke(PathData::default().poly(&pts), accent, 1.5);
        let handles = [(Hit::EnvA, env.a, 1.0), (Hit::EnvD, env.a + env.d, env.s), (Hit::EnvR, gate_ms + env.r, 0.0)];
        for (hh, t, l) in handles {
            let hot = hit == hh
                || matches!(&self.devices.panel.editors.gesture, Some(Gesture::Env { handle, device, .. }) if *handle == hh && *device == d.id);
            let r = if hot { 6.0 } else { 4.5 };
            c.path(
                PathData::default().circle(tx(t), ly(l), r),
                if hot { accent } else { ink(0.9) },
                1.5,
                if hot { accent.brighter(0.6) } else { rgba(0x17, 0x18, 0x1b, 1.0) },
            );
        }
        let ly = if g.window { y1 + 8.0 } else { y1 + 1.0 };
        c.text(x0, ly, 80.0, 15.0, "Gate", ink(if g.window { 0.4 } else { 0.55 }), 10.5, 600, 0);
        c.text(x1 - 100.0, ly, 100.0, 15.0, format!("{} ms", span.round()), ink(if g.window { 0.4 } else { 0.55 }), 10.5, 600, 2);
    }

    fn tg_hit(&self, d: &Device, def: &DeviceDef, p: (f32, f32)) -> Hit {
        let (_, steps, _) = self.tg_pattern(d, def);
        let swing = self.fv(d, def, 6) / 100.0;
        let g = tg_geo();
        let (s, ri) = (g.s, 0.6 * g.r);
        let (dx, dy) = (p.0 - g.cx, p.1 - g.cy);
        let dist = (dx * dx + dy * dy).sqrt();
        if in_rect(p, g.cx + 11.0 * s, g.cy - 25.0 * s, 16.0 * s, 13.0 * s) {
            return Hit::StepMore;
        }
        if in_rect(p, g.cx + 11.0 * s, g.cy - 11.0 * s, 16.0 * s, 13.0 * s) {
            return Hit::StepFewer;
        }
        if in_rect(p, g.cx - 32.0 * s, g.cy - 26.0 * s, 43.0 * s, 28.0 * s) {
            return Hit::StepCount;
        }
        if in_rect(p, g.cx - 26.0 * s, g.cy + 5.0 * s, 54.0 * s, 18.0 * s) {
            return Hit::Rate;
        }
        if (ri - 4.0..=g.r + 6.0).contains(&dist) {
            let a = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
            let u = a / std::f32::consts::TAU * steps as f32;
            let k = swung_step(u as f64, swing as f64).rem_euclid(steps as i64) as usize;
            return Hit::Step(k);
        }
        if dist < ri - 4.0 {
            return Hit::Hole;
        }
        if in_rect(p, g.pat.0, g.pat.1, g.pat.2, g.pat.3) {
            return Hit::Pattern((((p.0 - g.pat.0) / (g.pat.2 / 8.0)) as usize).min(7));
        }
        if in_rect(p, g.env.0, g.env.1, g.env.2, g.env.3) {
            let env = self.adsr(d, def);
            let rate = (self.fv(d, def, 1).round() as usize).min(tg::RATES.len() - 1);
            let (gate, span) = env_span(&env, self.step_ms(rate));
            let (x0, y0, x1, y1) = g.plot;
            let tx = |t: f32| x0 + (t / span).clamp(0.0, 1.0) * (x1 - x0);
            let ly = |l: f32| y1 - l * (y1 - y0);
            let mut best = (Hit::None, 12.0f32);
            for (h, t, l) in [(Hit::EnvA, env.a, 1.0), (Hit::EnvD, env.a + env.d, env.s), (Hit::EnvR, gate + env.r, 0.0)] {
                let dd = ((p.0 - tx(t)).powi(2) + (p.1 - ly(l)).powi(2)).sqrt();
                if dd <= best.1 {
                    best = (h, dd);
                }
            }
            return best.0;
        }
        Hit::None
    }

    /// The Time lane's longest repeat in quarter notes at the project tempo.
    fn time_max_beats(&self) -> f64 {
        sh::TIME_MAX_SECONDS * self.bpm_now() / 60.0
    }

    pub(crate) fn shaper_lane(&self, id: DeviceId) -> usize {
        self.devices.panel.editors.lane.get(&id).copied().unwrap_or(0).min(sh::LANE_COUNT - 1)
    }

    fn shaper_card(&self, d: &Device, def: &'static DeviceDef, card: &mut DeviceCard) {
        let mut c = Canvas::default();
        let cursor = self.sh_draw(d, def, card.accent, &mut c);
        // Knobs: the lane's Rate and Depth, then Threshold, Mix and Output.
        let values = self.values(d, def);
        let base = sh::lane_base(self.shaper_lane(d.id));
        let idx = [base + sh::RATE, base + sh::DEPTH, 1, 2, 3];
        let (lane_off, synced) = (values[base + sh::ON] < 0.5, values[0] < 0.5);
        let knobs: Vec<PanelKnob> = idx
            .iter()
            .zip(SH_KNOBS)
            .enumerate()
            .map(|(k, (&i, x))| PanelKnob { dim: (k < 2 && lane_off) || (k == 2 && synced), ..knob(def, values[i], i, x) })
            .collect();
        card.knobs = ModelRc::from(Rc::new(VecModel::from(knobs)));
        card.canvas = c.into_canvas(SH_W, cursor);
    }

    /// The Shaper's expanded window picture (src/devices_ui/window/ places it): the lane tabs
    /// over the display, the curve in it, the lane's ready shapes below. `w` x `h` pt.
    pub(crate) fn shaper_editor_window_canvas(&self, d: &Device, def: &'static DeviceDef, accent: Color, w: f32, h: f32) -> PanelCanvas {
        let _g = ShScope::new(SH_WIN);
        let mut c = Canvas::of_height(h);
        let cursor = self.sh_draw(d, def, accent, &mut c);
        let (shapes, (hit, _)) = (sh::SHAPES[self.shaper_lane(d.id)], self.hover_of(d.id));
        let hot = if let Hit::Ready(i) = hit { Some(i) } else { None };
        c.text(0.0, SH_SHAPES.y, 48.0, ShapeRow::H, "Shape", ink(0.4), 12.0, 600, 2);
        SH_SHAPES.draw(&mut c, shapes, None, hot, accent);
        PanelCanvas {
            visible: true,
            w: w * Z,
            h: h * Z,
            paths: ModelRc::from(Rc::new(VecModel::from(c.paths))),
            texts: ModelRc::from(Rc::new(VecModel::from(c.texts))),
            interactive: true,
            cursor,
            ..Default::default()
        }
    }

    /// The lane tabs, strip, curve and Trigger in the current geometry ([`ShScope`]); returns
    /// the cursor.
    fn sh_draw(&self, d: &Device, def: &'static DeviceDef, accent: Color, c: &mut Canvas) -> i32 {
        let g = sh_geo();
        let (hit, _) = self.hover_of(d.id);
        let lane = self.shaper_lane(d.id);
        let values = self.values(d, def);
        let base = sh::lane_base(lane);
        let lane_on = values[base + sh::ON] >= 0.5;
        let depth = values[base + sh::DEPTH] / 100.0;
        let rest_col = ink(0.45);

        // Lane tabs: ring switch + name.
        for (l, (_, name)) in sh::LANES.iter().enumerate() {
            let on = values[sh::lane_base(l) + sh::ON] >= 0.5;
            let x = g.tab_x[l];
            let sel = l == lane;
            let hot = matches!(hit, Hit::LaneOn(h) | Hit::Lane(h) if h == l);
            let ring_col = if on {
                accent
            } else if hot {
                ink(0.7)
            } else {
                rest_col
            };
            c.stroke(PathData::default().circle(x, g.tabs_y, 6.25 * 0.75), ring_col, 1.5);
            if on {
                c.fill(PathData::default().circle(x, g.tabs_y, 3.0 * 0.75), accent);
            }
            let col = if sel {
                ink(1.0)
            } else if hot {
                ink(0.7)
            } else {
                rest_col
            };
            c.text(x + 14.5, g.tabs_y - 10.0, 70.0, 20.0, *name, col, 12.5, 600, 0);
        }

        // Strip row: Shape, Band (+ Split), the lane's own controls.
        let dim = if lane_on { 1.0 } else { 0.55 };
        let pts = sh::lane_points(&values, lane);
        let shape_name = sh::matching_shape(lane, &pts).unwrap_or("Custom");
        let y = g.strip_y;
        let band = values[base + sh::BAND].round() as usize;
        for p in if g.window { Vec::new() } else { strip_row(def, lane, band != 0) } {
            let value = match p.hit {
                Hit::Shape => shape_name.to_string(),
                Hit::Band => def.params[base + sh::BAND].format(band as f32),
                Hit::Split => def.params[base + sh::SPLIT].format(values[base + sh::SPLIT]),
                Hit::FilterType => def.params[5].format(values[5]),
                Hit::Resonance => def.params[6].format(values[6]),
                Hit::Bits => def.params[9].format(values[9]),
                _ => def.params[10].format(values[10]),
            };
            draw_pill(&p, y, &value, accent, hit == p.hit, dim, c);
        }

        c.fill(PathData::default().rrect(g.well.0, g.well.1, g.well.2, g.well.3, 6.0), WELL);
        self.curve_grid(d.id, c);
        let quarters = sh::DIVISION_QUARTERS[(values[base + sh::RATE].round() as usize).min(sh::DIVISIONS.len() - 1)];
        let rulers: Vec<(f32, String)> = match lane {
            0 if g.window => [1.0, 0.5, 0.0].map(|y| (y, format!("{}%", fmt_num(100.0 * (1.0 - depth * (1.0 - y)))))).into(),
            0 => vec![(1.0, "100".into()), (0.5, fmt_num(100.0 * (1.0 - depth / 2.0))), (0.0, fmt_num(100.0 * (1.0 - depth)))],
            1 => vec![
                (
                    1.0,
                    match (depth as f64 * quarters > self.time_max_beats(), g.window) {
                        (true, _) => "Max".into(),
                        (false, true) if depth >= 1.0 => "1 cycle".into(),
                        (false, _) => "Cycle".into(),
                    },
                ),
                (0.0, "Now".into()),
            ],
            2 => vec![(1.0, "Wide".into()), (0.5, "As is".into()), (0.0, "Mono".into())],
            3 => vec![(1.0, "R".into()), (0.5, "C".into()), (0.0, "L".into())],
            4 if g.window => vec![(1.0, def.params[8].format(values[8])), (0.0, def.params[7].format(values[7]))],
            5 => vec![(1.0, "Full".into()), (0.0, "Clean".into())],
            6 if g.window => {
                let reach = fmt_num(12.0 * depth);
                vec![(1.0, format!("+{reach} st")), (0.5, "0 st".into()), (0.0, format!("{MINUS}{reach} st"))]
            }
            6 => vec![(1.0, format!("+{}", fmt_num(12.0 * depth))), (0.5, "0".into()), (0.0, format!("{MINUS}{}", fmt_num(12.0 * depth)))],
            _ => vec![],
        };
        if lane == 6 && depth > 0.0 {
            let spacing = (g.plot.3 - g.plot.1) / (24.0 * depth);
            if spacing >= 5.0 {
                let (mut semis, mut fifths) = (PathData::default(), PathData::default());
                for s in -12i32..=12 {
                    let yy = 0.5 + s as f32 / (24.0 * depth);
                    if !(0.0..=1.0).contains(&yy) || s == 0 {
                        continue;
                    }
                    let py = sh_py(yy);
                    if s.abs() == 7 {
                        fifths = fifths.m(g.plot.0, py).l(g.plot.2, py);
                    } else {
                        semis = semis.m(g.plot.0, py).l(g.plot.2, py);
                    }
                }
                c.stroke(semis, ink(0.05), 1.0);
                c.stroke(fifths, ink(0.1), 1.0);
            }
        }
        let rest = sh::REST[lane];
        for (ry, text) in &rulers {
            let py = sh_py(*ry);
            let r = ruler_box(*ry);
            if g.window {
                c.text(0.0, r.1, g.plot.0 - 12.5, r.3, text.as_str(), ink(0.5), 10.5, 600, 2);
            } else {
                c.text(r.0, r.1, r.2, r.3, text.as_str(), ink(0.5), 10.0, 600, 0);
            }
            if (*ry - rest).abs() > 1e-4 {
                c.stroke(PathData::default().m(g.plot.0, py).l(g.plot.2, py), ink(0.05), 1.0);
            }
        }
        self.curve_draw(d.id, CurveOf::Lane(lane), &pts, accent, lane_on, c);
        if let Some((x, y)) = self.curve_readout(d.id, &pts) {
            self.curve_bubble(x, y, lane_text(lane, y, depth, quarters, self.time_max_beats(), values[7], values[8]), c);
        }
        // The Filter lane's ruler is its range: drag High (top) or Low (bottom).
        if lane == 4 && !g.window {
            for (idx, h, r) in [(8usize, Hit::FilterHigh, range_box(1.0)), (7, Hit::FilterLow, range_box(0.0))] {
                let col = accent.brighter(if hit == h { 0.35 } else { 0.0 });
                c.text(r.0, r.1, r.2, r.3, short_hz(values[idx]), alpha(col, dim), 10.0, 600, 2);
            }
        }

        if !g.window {
            self.draw_trigger(d, def, c);
        }

        match hit {
            Hit::LaneOn(_) | Hit::Lane(_) | Hit::Ready(_) | Hit::Shape | Hit::Band | Hit::FilterType | Hit::Trigger => CURSOR_POINTER,
            Hit::Split | Hit::Resonance | Hit::Bits | Hit::Decimate | Hit::FilterHigh | Hit::FilterLow => CURSOR_NS,
            _ => curve_cursor(hit, &pts),
        }
    }

    /// Whether a sidechain source is picked and in use.
    fn keyed(&self, d: &Device, def: &DeviceDef) -> bool {
        def.index_of("sidechain").is_some_and(|i| self.fv(d, def, i) >= 0.5)
    }

    /// What starts the cycles, as the Trigger reads: Sync, or the key's name.
    pub(crate) fn trigger_source(&self, d: &Device, def: &DeviceDef) -> String {
        if self.fv(d, def, 0) < 0.5 {
            return "Sync".into();
        }
        match d.sidechain.filter(|_| self.keyed(d, def)) {
            Some(t) => self.project().track(t).map_or_else(|| "Removed".to_string(), |t| t.name.clone()),
            None => "This track".into(),
        }
    }

    /// The card's Trigger cell: [Sync / This track / source], named under it.
    fn draw_trigger(&self, d: &Device, def: &'static DeviceDef, c: &mut Canvas) {
        let (hit, _) = self.hover_of(d.id);
        let (x, y, w, h) = sh_geo().trigger;
        c.outlined(x, y, w, h, hit == Hit::Trigger);
        c.text(x + 8.0, y, w - 24.0, h, self.trigger_source(d, def), ink(0.95), 10.0, 600, 0);
        c.chevron(x + w - 11.0, y + h / 2.0, true, ink(0.65));
        c.text(x, 285.0, w, 20.0, "Trigger", ink(0.92), 12.0, 600, 1);
    }

    /// The grid lines of the curve plot in the current geometry.
    fn curve_grid(&self, id: DeviceId, c: &mut Canvas) {
        let g = sh_geo();
        let grid = *self.devices.panel.editors.grid.get(&id).unwrap_or(&16);
        let (mut strong, mut weak) = (PathData::default(), PathData::default());
        for k in 0..=grid {
            let gx = sh_px(k as f32 / grid as f32);
            if k % (grid / 4).max(1) == 0 {
                strong = strong.m(gx, g.plot.1).l(gx, g.plot.3);
            } else {
                weak = weak.m(gx, g.plot.1).l(gx, g.plot.3);
            }
        }
        c.stroke(weak, ink(0.05), 1.0);
        c.stroke(strong, ink(0.1), 1.0);
    }

    /// The curve over its resting line, with its points and, while the pointer is over the plot,
    /// the bend handles.
    fn curve_draw(&self, id: DeviceId, curve: CurveOf, pts: &[Point], accent: Color, on: bool, c: &mut Canvas) {
        let g = sh_geo();
        let (hit, hp) = self.hover_of(id);
        let rest = curve.rest();
        // A curve that rests in the middle fills to that line, the others to the floor.
        let centred = (rest - 0.5).abs() < 1e-4;
        if centred || !g.window {
            let mut dash = PathData::default();
            let mut xx = g.plot.0;
            while xx < g.plot.2 {
                dash = dash.m(xx, sh_py(rest)).l((xx + 3.0).min(g.plot.2), sh_py(rest));
                xx += 6.0;
            }
            c.stroke(dash, ink(0.22), 1.0);
        }

        let curve_alpha = if on { 1.0 } else { 0.4 };
        let line: Vec<(f32, f32)> = curve_line(pts, 240).into_iter().map(|(x, y)| (sh_px(x), sh_py(y))).collect();
        let floor = if centred { sh_py(rest) } else { g.plot.3 };
        let area = PathData::default().poly(&line).l(g.plot.2, floor).l(g.plot.0, floor).z();
        let foot = if centred { 0.3 } else { 0.04 };
        c.shade(area, accent, (g.plot.1, 0.26 * curve_alpha), (g.plot.3, foot * curve_alpha));
        c.stroke(PathData::default().poly(&line), alpha(accent, if on { 1.0 } else { 0.45 }), 2.0);
        let over_plot = in_rect(hp, g.well.0, g.well.1, g.well.2, g.well.3);
        let gesture = match &self.devices.panel.editors.gesture {
            Some(Gesture::Curve { device, k, mid, .. }) if *device == id => Some((*k, *mid)),
            _ => None,
        };
        if over_plot || gesture.is_some() {
            for (k, w) in pts.windows(2).enumerate() {
                if (w[1].x - w[0].x).abs() < 1e-6 || (w[1].y - w[0].y).abs() < 1e-6 {
                    continue;
                }
                let mx = 0.5 * (w[0].x + w[1].x);
                let hot = hit == Hit::Mid(k) || gesture == Some((k, true));
                let r = if hot { 4.5 } else { 3.5 };
                c.path(
                    PathData::default().circle(sh_px(mx), sh_py(sh::eval(pts, mx)), r),
                    if hot { accent } else { ink(0.6) },
                    1.2,
                    rgba(0x17, 0x18, 0x1b, 1.0),
                );
            }
        }
        for (k, p) in pts.iter().enumerate() {
            let hot = hit == Hit::CurvePoint(k) || gesture == Some((k, false));
            let r = if hot { 5.5 } else { 4.0 };
            c.path(
                PathData::default().circle(sh_px(p.x), sh_py(p.y), r),
                if hot { accent } else { ink(0.9 * curve_alpha) },
                1.5,
                if hot { Color::from_rgb_u8(255, 255, 255) } else { rgba(0x17, 0x18, 0x1b, 1.0) },
            );
        }
    }

    /// Where the readout bubble stands on the curve: the hot point or bend, or the curve under the
    /// pointer.
    fn curve_readout(&self, id: DeviceId, pts: &[Point]) -> Option<(f32, f32)> {
        let (hit, hp) = self.hover_of(id);
        let gesture = match &self.devices.panel.editors.gesture {
            Some(Gesture::Curve { device, k, mid, .. }) if *device == id => Some((*k, *mid)),
            _ => None,
        };
        match (hit, gesture) {
            (_, Some((k, false))) | (Hit::CurvePoint(k), None) => pts.get(k).map(|p| (p.x, p.y)),
            (_, Some((k, true))) | (Hit::Mid(k), None) => pts.get(k + 1).map(|b| {
                let mx = 0.5 * (pts[k].x + b.x);
                (mx, sh::eval(pts, mx))
            }),
            (Hit::Plot, None) => {
                let x = sh_x_of(hp.0);
                Some((x, sh::eval(pts, x)))
            }
            _ => None,
        }
    }

    fn curve_bubble(&self, x: f32, y: f32, text: String, c: &mut Canvas) {
        let g = sh_geo();
        let w = 10.0 + 6.2 * text.chars().count() as f32;
        let (px, py) = (sh_px(x), sh_py(y));
        let top = if py - 30.0 < g.well.1 { py + 10.0 } else { py - 28.0 };
        let left = (px - w / 2.0).clamp(g.well.0 + 2.0, g.well.0 + g.well.2 - w - 2.0);
        c.fill(PathData::default().rrect(left, top, w, 17.0, 8.5), rgba(0x2e, 0x2f, 0x35, 0.96));
        c.text(left, top, w, 17.0, text, ink(0.95), 10.5, 600, 1);
    }

    fn sh_hit(&self, d: &Device, def: &DeviceDef, p: (f32, f32)) -> Hit {
        let g = sh_geo();
        let lane = self.shaper_lane(d.id);
        let values = self.values(d, def);
        let base = sh::lane_base(lane);
        for l in 0..sh::LANE_COUNT {
            let x = g.tab_x[l];
            if in_rect(p, x - 8.0, g.tabs_y - 9.0, 16.0, 18.0) {
                return Hit::LaneOn(l);
            }
            let end = if l + 1 < sh::LANE_COUNT { g.tab_x[l + 1] - 12.0 } else { x + 70.0 };
            if in_rect(p, x + 8.0, g.tabs_y - 10.0, end - x - 8.0, 20.0) {
                return Hit::Lane(l);
            }
        }
        if g.window {
            if let Some(i) = SH_SHAPES.hit(p, sh::SHAPES[lane].len()) {
                return Hit::Ready(i);
            }
        } else {
            let banded = values[base + sh::BAND] >= 0.5;
            if let Some(pill) = strip_row(def, lane, banded).iter().find(|r| in_rect(p, r.x, g.strip_y, r.w, STRIP_H)) {
                return pill.hit;
            }
            let (x, y, w, h) = g.trigger;
            if in_rect(p, x, y, w, h) {
                return Hit::Trigger;
            }
        }
        if !in_rect(p, g.well.0, g.well.1, g.well.2, g.well.3) {
            return Hit::None;
        }
        if lane == 4 && !g.window {
            for (h, r) in [(Hit::FilterHigh, range_box(1.0)), (Hit::FilterLow, range_box(0.0))] {
                if in_rect(p, r.0, r.1, r.2, r.3) {
                    return h;
                }
            }
        }
        let pts = sh::lane_points(&values, lane);
        curve_hit(p, &pts)
    }

    // ---------------------------------------------------------------- live values

    fn live_set(&mut self, device: DeviceId, def: &DeviceDef, i: usize, v: f32) {
        let Some(p) = def.params.get(i) else { return };
        let v = p.snap(v);
        if self.devices.panel.editors.live.get(&(device, i)) == Some(&v) {
            return;
        }
        self.devices.panel.editors.live.insert((device, i), v);
        let _ = self.engine.builtin_set_param(device.0, i as u32, v);
        self.ui_dirty = true;
    }

    /// Commit a gesture's live values as one undo step.
    fn live_commit(&mut self, device: DeviceId, label: &str) {
        let live: Vec<(usize, f32)> =
            self.devices.panel.editors.live.iter().filter(|((d, _), _)| *d == device).map(|((_, i), v)| (*i, *v)).collect();
        self.devices.panel.editors.live.retain(|(d, _), _| *d != device);
        self.ui_dirty = true;
        let Some((d, def)) = self.panel_def(device) else { return };
        let mut changed: Vec<(usize, f32)> = live.into_iter().filter(|(i, v)| (def.value(d, &def.params[*i]) - v).abs() > 0.0).collect();
        changed.sort_by_key(|(i, _)| *i);
        let mut commands: Vec<Command> =
            changed.iter().map(|(i, v)| Command::SetDeviceParam { device, param: def.params[*i].id.to_string(), value: *v }).collect();
        match commands.len() {
            0 => {}
            1 => {
                self.panel_commit(commands.remove(0));
            }
            _ => {
                self.panel_commit(Command::Batch { label: label.to_string(), commands });
            }
        }
    }

    /// Restore the model values of a gesture's live parameters.
    fn live_cancel(&mut self, device: DeviceId) {
        let live: Vec<usize> = self.devices.panel.editors.live.keys().filter(|(d, _)| *d == device).map(|(_, i)| *i).collect();
        self.devices.panel.editors.live.retain(|(d, _), _| *d != device);
        if let Some((d, def)) = self.panel_def(device) {
            let restore: Vec<(usize, f32)> = live.into_iter().map(|i| (i, def.value(d, &def.params[i]))).collect();
            for (i, v) in restore {
                let _ = self.engine.builtin_set_param(device.0, i as u32, v);
            }
        }
        self.ui_dirty = true;
    }

    /// Several parameters as one command (one undo step).
    fn set_many(&mut self, device: DeviceId, label: &str, writes: Vec<(&'static str, f32)>) {
        let Some((d, def)) = self.panel_def(device) else { return };
        let commands: Vec<Command> = writes
            .into_iter()
            .filter(|(id, v)| def.param(id).is_some_and(|p| (def.value(d, p) - p.snap(*v)).abs() > 0.0))
            .map(|(id, value)| Command::SetDeviceParam { device, param: id.to_string(), value })
            .collect();
        match commands.len() {
            0 => {}
            1 => {
                self.panel_commit(commands.into_iter().next().unwrap());
            }
            _ => {
                self.panel_commit(Command::Batch { label: label.to_string(), commands });
            }
        }
    }

    /// Escape: cancel a running field gesture. True when one was running.
    pub(crate) fn editor_cancel(&mut self) -> bool {
        let Some(g) = self.devices.panel.editors.gesture.take() else { return false };
        match g {
            Gesture::Param { .. } => {
                self.panel_cancel_drag();
            }
            Gesture::Paint { device, .. } | Gesture::Env { device, .. } | Gesture::Curve { device, .. } | Gesture::Arp { device, .. } => {
                self.live_cancel(device)
            }
        }
        true
    }

    // ---------------------------------------------------------------- events

    pub fn panel_editor(&mut self, device: DeviceId, mut e: CanvasEvent) {
        // Kind + 16: the event comes from the device's expanded window, drawn in its geometry.
        let win = e.kind >= 16;
        e.kind %= 16;
        let Some((d, def)) = self.panel_def(device) else { return };
        let name = match def.layout.view {
            Some(dstudio_core::builtin::View::Custom(n)) => n,
            _ => return,
        };
        let _geo = match name {
            "trance-gate" if win => Some(TgScope::new(TG_WIN)),
            "voice-shifter" if win => Some(TgScope::window_origin()),
            _ => None,
        };
        let _sh = match name {
            "shaper" if win => Some(ShScope::new(SH_WIN)),
            "ducker" if win => Some(ShScope::new(ducker::WIN)),
            "ducker" => Some(ShScope::on_card(ducker::CARD)),
            _ => None,
        };
        let p = e.pt();
        let hit = match name {
            "trance-gate" => self.tg_hit(d, def, p),
            "shaper" => self.sh_hit(d, def, p),
            "ducker" => self.ducker_hit(d, def, p, win),
            "voice-shifter" => self.voice_hit(d, def, p, win),
            "arpeggiator" => self.arp_hit(d, def, p),
            "follow" => self.follow_hit(d, def, p),
            _ => Hit::None,
        };
        if e.kind == HOVER || e.kind == LEAVE {
            let new = if e.kind == LEAVE { None } else { Some((device, hit, p)) };
            let old = self.devices.panel.editors.hover;
            if old.map(|o| (o.0, o.1)) != new.map(|n| (n.0, n.1)) || (hit == Hit::Plot && new.is_some()) {
                self.devices.panel.editors.hover = new;
                self.ui_dirty = true;
            }
            return;
        }
        match e.kind {
            MOVE => self.editor_move(def, e, p),
            UP => self.editor_release(device, def),
            CANCEL => {
                self.editor_cancel();
            }
            _ => match name {
                "trance-gate" => self.tg_event(device, def, e, hit),
                "arpeggiator" => self.arp_event(device, def, e, hit),
                "follow" => self.follow_event(device, def, e, hit),
                "ducker" => self.ducker_event(device, def, e, hit),
                "voice-shifter" => self.voice_event(device, def, e, hit),
                _ => self.sh_event(device, def, e, hit),
            },
        }
    }

    fn editor_move(&mut self, def: &'static DeviceDef, e: CanvasEvent, p: (f32, f32)) {
        let Some(g) = self.devices.panel.editors.gesture.clone() else { return };
        match g {
            Gesture::Param { device, .. } => {
                let last = self.devices.panel.editors.hover.map(|h| h.2).unwrap_or(p);
                self.devices.panel.editors.hover = Some((device, self.devices.panel.editors.hover.map_or(Hit::None, |h| h.1), p));
                let index = self.panel_drag_index().unwrap_or(-1);
                self.panel_drag(device, index, 1, (last.1 - p.1) * Z, KNOB_RATE, e.shift);
            }
            Gesture::Paint { device, on, last } => {
                let Some((d, _)) = self.panel_def(device) else { return };
                let (Hit::Step(k), (_, steps, _)) = (self.tg_hit(d, def, p), self.tg_pattern(d, def)) else { return };
                if k == last {
                    return;
                }
                // Every step crossed since the last event, the short way round the ring.
                let n = steps as usize;
                let (fwd, back) = ((k + n - last) % n, (last + n - k) % n);
                let crossed: Vec<usize> = if fwd <= back {
                    (1..=fwd).map(|s| (last + s) % n).collect()
                } else {
                    (1..=back).map(|s| (last + n - s) % n).collect()
                };
                for s in crossed {
                    self.tg_paint(device, def, s, on);
                }
                self.devices.panel.editors.gesture = Some(Gesture::Paint { device, on, last: k });
            }
            Gesture::Env { device, handle, span, gate_ms } => {
                let (x0, y0, x1, y1) = tg_geo().plot;
                let t = ((p.0 - x0) / (x1 - x0)).clamp(0.0, 1.0) * span;
                let Some((d, _)) = self.panel_def(device) else { return };
                let attack = self.fv(d, def, 2);
                match handle {
                    Hit::EnvA => self.live_set(device, def, 2, t),
                    Hit::EnvD => {
                        self.live_set(device, def, 3, t - attack);
                        self.live_set(device, def, 4, ((y1 - p.1) / (y1 - y0)).clamp(0.0, 1.0) * 100.0);
                    }
                    _ => self.live_set(device, def, 5, t - gate_ms),
                }
            }
            Gesture::Curve { device, curve, k, mid, mut pts, raw, last } => {
                let factor = if e.shift { 0.25 } else { 1.0 };
                let free = e.shift || e.alt;
                let raw = (raw.0 + (p.0 - last.0) * factor, raw.1 + (p.1 - last.1) * factor);
                let grid = *self.devices.panel.editors.grid.get(&device).unwrap_or(&16) as f32;
                if mid {
                    if let (Some(a), Some(b)) = (pts.get(k).copied(), pts.get(k + 1).copied()) {
                        pts[k].tension = sh::tension_through(a, b, sh_y_of(raw.1));
                    }
                } else {
                    let n = pts.len();
                    let mut x = sh_x_of(raw.0);
                    let mut y = sh_y_of(raw.1);
                    if !free {
                        x = (x * grid).round() / grid;
                        y = (y * curve.steps()).round() / curve.steps();
                    }
                    if k == 0 || k + 1 == n {
                        x = if k == 0 { 0.0 } else { 1.0 };
                    } else {
                        x = x.clamp(pts[k - 1].x, pts[k + 1].x);
                    }
                    pts[k].x = x;
                    pts[k].y = y;
                }
                self.curve_write_live(device, def, curve, &pts);
                self.devices.panel.editors.gesture = Some(Gesture::Curve { device, curve, k, mid, pts, raw, last: p });
            }
            Gesture::Arp { device, .. } => self.arp_drag(device, def, p),
        }
    }

    fn editor_release(&mut self, device: DeviceId, def: &'static DeviceDef) {
        let Some(g) = self.devices.panel.editors.gesture.take() else { return };
        match g {
            Gesture::Param { menu, .. } => {
                let moved = self.panel_drag_active();
                let index = self.panel_drag_index().unwrap_or(-1);
                self.panel_drag(device, index, 2, 0.0, KNOB_RATE, false);
                if !moved && let Some(which) = menu {
                    let (x, y) = self.devices.panel.editors.menu_at;
                    self.editor_menu(device, def, which, x, y);
                }
            }
            Gesture::Paint { .. } => self.live_commit(device, "Edit Pattern"),
            Gesture::Env { .. } => self.live_commit(device, "Edit Envelope"),
            Gesture::Curve { .. } => self.live_commit(device, "Edit Shape"),
            Gesture::Arp { .. } => self.live_commit(device, "Edit Arpeggiator"),
        }
    }
}

// ---------------------------------------------------------------- clicks, menus

const MENU_PATTERN: i32 = 0;
const MENU_SHAPE: i32 = 1;
const MENU_CURVE: i32 = 2;
const MENU_TRIGGER: i32 = 3;
const MENU_FOLLOW: i32 = 4;
const MENU_FLATTEN: i32 = 5;
const MENU_ARP: i32 = 6;
const MENU_DUCK: i32 = 7;
/// Opens the choice menu of parameter (code - MENU_CHOICE).
const MENU_CHOICE: i32 = 1000;

impl Controller {
    fn begin_param(&mut self, device: DeviceId, index: usize, hit: Hit, p: (f32, f32), e: CanvasEvent, menu: Option<i32>) {
        self.devices.panel.editors.hover = Some((device, hit, p));
        self.devices.panel.editors.menu_at = (e.wx, e.wy);
        self.panel_drag(device, index as i32, 0, 0.0, KNOB_RATE, false);
        self.devices.panel.editors.gesture = Some(Gesture::Param { device, menu });
    }

    fn tg_event(&mut self, device: DeviceId, def: &'static DeviceDef, e: CanvasEvent, hit: Hit) {
        let Some((d, _)) = self.panel_def(device) else { return };
        let (pattern, steps, mask) = self.tg_pattern(d, def);
        let steps_idx = 8 + 3 * pattern;
        let p = e.pt();
        match (e.kind, hit) {
            (DOWN, Hit::Step(k)) => {
                let on = mask >> k & 1 == 0;
                self.tg_paint(device, def, k, on);
                self.devices.panel.editors.gesture = Some(Gesture::Paint { device, on, last: k });
            }
            (DOWN, Hit::StepMore) if steps < tg::MAX_STEPS => self.panel_step(device, steps_idx as i32, 1, false),
            (DOWN, Hit::StepFewer) if steps > 1 => self.panel_step(device, steps_idx as i32, -1, false),
            (DOWN, Hit::StepCount) => self.begin_param(device, steps_idx, hit, p, e, None),
            (DOWN, Hit::Rate) => self.begin_param(device, 1, hit, p, e, Some(MENU_CHOICE + 1)),
            (DOWN, Hit::Pattern(i)) => self.panel_choice(device, 0, i as i32),
            (DOWN, Hit::EnvA | Hit::EnvD | Hit::EnvR) => {
                let env = self.adsr(d, def);
                let rate = (self.fv(d, def, 1).round() as usize).min(tg::RATES.len() - 1);
                let (gate_ms, span) = env_span(&env, self.step_ms(rate));
                self.devices.panel.editors.gesture = Some(Gesture::Env { device, handle: hit, span, gate_ms });
                self.ui_dirty = true;
            }
            (RIGHT, Hit::Step(_) | Hit::Hole | Hit::StepCount | Hit::Pattern(_)) => self.editor_menu(device, def, MENU_PATTERN, e.wx, e.wy),
            (DOUBLE, Hit::StepCount) => self.panel_reset(device, steps_idx as i32),
            (DOUBLE, Hit::EnvA) => self.panel_reset(device, 2),
            (DOUBLE, Hit::EnvD) => {
                let writes = vec![("decay", def.params[3].default), ("sustain", def.params[4].default)];
                self.set_many(device, "Reset Decay", writes);
            }
            (DOUBLE, Hit::EnvR) => self.panel_reset(device, 5),
            (WHEEL, Hit::StepCount) => self.panel_step(device, steps_idx as i32, if e.wheel > 0.0 { 1 } else { -1 }, false),
            (WHEEL, Hit::Rate) => self.panel_step(device, 1, if e.wheel > 0.0 { -1 } else { 1 }, false),
            (WHEEL, Hit::Pattern(_)) => self.panel_step(device, 0, if e.wheel > 0.0 { -1 } else { 1 }, false),
            _ => {}
        }
    }

    /// Set step k of the active pattern (live; the release commits).
    fn tg_paint(&mut self, device: DeviceId, def: &'static DeviceDef, k: usize, on: bool) {
        let Some((d, _)) = self.panel_def(device) else { return };
        let (pattern, _, mask) = self.tg_pattern(d, def);
        let mask = if on { mask | 1 << k } else { mask & !(1 << k) };
        let (lo, hi) = tg::halves(mask);
        let base = 8 + 3 * pattern;
        self.live_set(device, def, base + 1, lo);
        self.live_set(device, def, base + 2, hi);
    }

    fn sh_event(&mut self, device: DeviceId, def: &'static DeviceDef, e: CanvasEvent, hit: Hit) {
        let Some((d, _)) = self.panel_def(device) else { return };
        let lane = self.shaper_lane(device);
        let base = sh::lane_base(lane);
        let values = self.values(d, def);
        let p = e.pt();
        let step = |w: f32| if w > 0.0 { 1 } else { -1 };
        match (e.kind, hit) {
            (DOWN, Hit::LaneOn(l)) => {
                let i = sh::lane_base(l) + sh::ON;
                let on = values[i] >= 0.5;
                self.devices.panel.editors.lane.insert(device, l);
                self.panel_choice(device, i as i32, if on { 0 } else { 1 });
                self.ui_dirty = true;
            }
            (DOWN, Hit::Lane(l)) => {
                self.devices.panel.editors.lane.insert(device, l);
                self.ui_dirty = true;
            }
            (DOWN, Hit::Shape) => self.editor_menu(device, def, MENU_SHAPE, e.wx, e.wy),
            (DOWN, Hit::Trigger) => self.editor_menu(device, def, MENU_TRIGGER, e.wx, e.wy),
            (DOWN, Hit::Band) => self.begin_param(device, base + sh::BAND, hit, p, e, Some(MENU_CHOICE + (base + sh::BAND) as i32)),
            (DOWN, Hit::FilterType) => self.begin_param(device, 5, hit, p, e, Some(MENU_CHOICE + 5)),
            (DOWN, Hit::Split) => self.begin_param(device, base + sh::SPLIT, hit, p, e, None),
            (DOWN, Hit::Resonance) => self.begin_param(device, 6, hit, p, e, None),
            (DOWN, Hit::Bits) => self.begin_param(device, 9, hit, p, e, None),
            (DOWN, Hit::Decimate) => self.begin_param(device, 10, hit, p, e, None),
            (DOWN, Hit::Ready(i)) => {
                if let Some(shape) = sh::SHAPES[lane].get(i) {
                    self.set_many(device, "Edit Shape", CurveOf::Lane(lane).writes(&sh::shape_points(shape)));
                }
            }
            (DOWN, Hit::FilterLow) => self.begin_param(device, 7, hit, p, e, None),
            (DOWN, Hit::FilterHigh) => self.begin_param(device, 8, hit, p, e, None),
            (DOUBLE, Hit::Split) => self.panel_reset(device, (base + sh::SPLIT) as i32),
            (DOUBLE, Hit::Resonance) => self.panel_reset(device, 6),
            (DOUBLE, Hit::Bits) => self.panel_reset(device, 9),
            (DOUBLE, Hit::Decimate) => self.panel_reset(device, 10),
            (DOUBLE, Hit::FilterLow) => self.panel_reset(device, 7),
            (DOUBLE, Hit::FilterHigh) => self.panel_reset(device, 8),
            (WHEEL, Hit::Split) => self.panel_step(device, (base + sh::SPLIT) as i32, step(e.wheel), e.shift),
            (WHEEL, Hit::Resonance) => self.panel_step(device, 6, step(e.wheel), e.shift),
            (WHEEL, Hit::Bits) => self.panel_step(device, 9, step(e.wheel), e.shift),
            (WHEEL, Hit::Decimate) => self.panel_step(device, 10, step(e.wheel), e.shift),
            (WHEEL, Hit::FilterLow) => self.panel_step(device, 7, step(e.wheel), e.shift),
            (WHEEL, Hit::FilterHigh) => self.panel_step(device, 8, step(e.wheel), e.shift),
            _ => self.curve_event(device, def, CurveOf::Lane(lane), e, hit),
        }
    }

    /// Clicks on a drawn curve: points and bends are dragged, the empty plot adds a point, a
    /// double or right click removes one or resets its bend.
    fn curve_event(&mut self, device: DeviceId, def: &'static DeviceDef, curve: CurveOf, e: CanvasEvent, hit: Hit) {
        let Some((d, _)) = self.panel_def(device) else { return };
        let pts = curve.points(&self.values(d, def));
        let p = e.pt();
        match (e.kind, hit) {
            (DOWN, Hit::CurvePoint(k)) => {
                let inner = k > 0 && k + 1 < pts.len();
                if e.alt && inner {
                    let mut next = pts.clone();
                    next.remove(k);
                    self.set_many(device, "Delete Point", curve.writes(&next));
                    return;
                }
                let q = pts[k];
                self.devices.panel.editors.gesture =
                    Some(Gesture::Curve { device, curve, k, mid: false, pts, raw: (sh_px(q.x), sh_py(q.y)), last: p });
                self.ui_dirty = true;
            }
            (DOWN, Hit::Mid(k)) => {
                self.devices.panel.editors.gesture = Some(Gesture::Curve { device, curve, k, mid: true, pts, raw: p, last: p });
                self.ui_dirty = true;
            }
            (DOWN, Hit::Plot) if pts.len() < sh::MAX_POINTS => {
                let grid = *self.devices.panel.editors.grid.get(&device).unwrap_or(&16) as f32;
                let (mut x, mut y) = (sh_x_of(p.0), sh_y_of(p.1));
                if !(e.shift || e.alt) {
                    x = (x * grid).round() / grid;
                    y = (y * curve.steps()).round() / curve.steps();
                }
                x = x.clamp(1e-3, 1.0 - 1e-3);
                let k = pts.iter().position(|q| q.x > x).unwrap_or(pts.len() - 1).max(1);
                let mut next = pts;
                next.insert(k, Point { x, y, tension: 0.0 });
                self.curve_write_live(device, def, curve, &next);
                self.devices.panel.editors.gesture =
                    Some(Gesture::Curve { device, curve, k, mid: false, pts: next, raw: (sh_px(x), sh_py(y)), last: p });
            }
            (RIGHT | DOUBLE, Hit::CurvePoint(k)) if k > 0 && k + 1 < pts.len() => {
                let mut next = pts;
                next.remove(k);
                self.set_many(device, "Delete Point", curve.writes(&next));
            }
            (DOUBLE, Hit::Mid(k)) => {
                let mut next = pts;
                next[k].tension = 0.0;
                self.set_many(device, "Reset Bend", curve.writes(&next));
            }
            (RIGHT, Hit::Plot | Hit::CurvePoint(_) | Hit::Mid(_)) => self.editor_menu(device, def, MENU_CURVE, e.wx, e.wy),
            _ => {}
        }
    }

    /// Write a curve's points as live values (the release commits them).
    fn curve_write_live(&mut self, device: DeviceId, def: &'static DeviceDef, curve: CurveOf, pts: &[Point]) {
        for (id, v) in curve.writes(pts) {
            if let Some(i) = def.index_of(id) {
                self.live_set(device, def, i, v);
            }
        }
    }

    /// The curve a device's editor shows.
    fn curve_of(&self, device: DeviceId, def: &DeviceDef) -> CurveOf {
        if def.id == "ducker" { CurveOf::Ducker } else { CurveOf::Lane(self.shaper_lane(device)) }
    }

    fn editor_menu(&mut self, device: DeviceId, def: &'static DeviceDef, which: i32, x: f32, y: f32) {
        let Some((d, _)) = self.panel_def(device) else { return };
        let check = |on: bool| if on { "\u{2713}".to_string() } else { String::new() };
        let pick = |code: i32| Some(MenuPick::View(device, code));
        let mut rows: Vec<(String, String, Option<MenuPick>, bool)> = Vec::new();
        let mut w = 180.0;
        match which {
            MENU_PATTERN => {
                let clip = self.devices.panel.editors.pattern_clip.is_some();
                for (label, code) in [
                    ("Clear", TG_CLEAR),
                    ("Fill", TG_FILL),
                    ("Invert", TG_INVERT),
                    ("Rotate Left", TG_ROT_LEFT),
                    ("Rotate Right", TG_ROT_RIGHT),
                ] {
                    rows.push((label.into(), String::new(), pick(code), false));
                }
                rows.push(("Copy Pattern".into(), String::new(), pick(TG_COPY), true));
                rows.push(("Paste Pattern".into(), String::new(), if clip { pick(TG_PASTE) } else { None }, false));
            }
            MENU_SHAPE => {
                let lane = self.shaper_lane(device);
                let cur = sh::matching_shape(lane, &sh::lane_points(&self.values(d, def), lane));
                for (i, s) in sh::SHAPES[lane].iter().enumerate() {
                    rows.push((s.name.into(), check(cur == Some(s.name)), pick(SH_SHAPE + i as i32), false));
                }
            }
            MENU_DUCK => rows = self.duck_shape_rows(d, def),
            MENU_CURVE => {
                let clip = self.devices.panel.editors.shape_clip.is_some();
                for (label, code) in [("Flip", SH_FLIP), ("Reverse", SH_REVERSE), ("Clear", SH_CLEAR)] {
                    rows.push((label.into(), String::new(), pick(code), false));
                }
                rows.push(("Copy Shape".into(), String::new(), pick(SH_COPY), true));
                rows.push(("Paste Shape".into(), String::new(), if clip { pick(SH_PASTE) } else { None }, false));
                let grid = *self.devices.panel.editors.grid.get(&device).unwrap_or(&16);
                for (i, g) in [4u32, 8, 16, 32].into_iter().enumerate() {
                    rows.push((format!("Grid {g}"), check(grid == g), pick(SH_GRID + g as i32), i == 0));
                }
            }
            MENU_TRIGGER => {
                let audio = self.fv(d, def, 0) >= 0.5;
                let side = d.sidechain.filter(|_| self.keyed(d, def));
                rows.push(("Sync".into(), check(!audio), pick(SH_TRIGGER_SYNC), false));
                rows.push(("This track".into(), check(audio && side.is_none()), pick(SH_TRIGGER_SELF), false));
                let own = self.project().find_device(device).map(|(t, _)| t.id);
                let mut first = true;
                for (ti, t) in self
                    .project()
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| Some(t.id) != own && (d.sidechain == Some(t.id) || !self.sidechain_feeds_back(device, t.id)))
                {
                    rows.push((
                        t.name.clone(),
                        check(audio && side == Some(t.id)),
                        pick(SH_TRIGGER_TRACK + ti as i32),
                        std::mem::take(&mut first),
                    ));
                }
                w = 200.0;
            }
            MENU_FOLLOW | MENU_FLATTEN | MENU_ARP => {
                rows = self.follow_menu(d, which);
                w = 200.0;
            }
            _ => {
                let Some(index) = usize::try_from(which - MENU_CHOICE).ok() else { return };
                let Some(p) = def.params.get(index) else { return };
                let cur = self.fv(d, def, index).round() as usize;
                for (i, c) in p.choices.iter().enumerate() {
                    rows.push(((*c).into(), check(i == cur), Some(MenuPick::Choice(device, index as i32, i as i32)), false));
                }
                w = 120.0;
            }
        }
        // The separator flag of the first row is meaningless; keep only later ones.
        if let Some(r) = rows.first_mut() {
            r.3 = false;
        }
        self.devices.menu = Some(DevMenu { pos: (x, y), w, rows });
        self.ui_dirty = true;
    }

    /// A custom-view menu row was picked.
    pub(crate) fn editor_pick(&mut self, device: DeviceId, code: i32) {
        let Some((d, def)) = self.panel_def(device) else { return };
        match def.id {
            "follow" => self.follow_pick(device, code),
            "trance-gate" => {
                let (pattern, steps, mask) = self.tg_pattern(d, def);
                let full = if steps >= 32 { u32::MAX } else { (1u32 << steps) - 1 };
                let rot = |m: u32, left: bool| {
                    let m = m & full;
                    if steps <= 1 {
                        return m;
                    }
                    if left { (m >> 1 | m << (steps - 1)) & full } else { (m << 1 | m >> (steps - 1)) & full }
                };
                let (next, n) = match code {
                    TG_CLEAR => (0, steps),
                    TG_FILL => (full, steps),
                    TG_INVERT => (!mask & full, steps),
                    TG_ROT_LEFT => (rot(mask, true), steps),
                    TG_ROT_RIGHT => (rot(mask, false), steps),
                    TG_COPY => {
                        self.devices.panel.editors.pattern_clip = Some((mask & full, steps));
                        return;
                    }
                    TG_PASTE => match self.devices.panel.editors.pattern_clip {
                        Some(c) => c,
                        None => return,
                    },
                    _ => return,
                };
                let (s_id, lo_id, hi_id) = tg::pattern_ids(pattern);
                let (lo, hi) = tg::halves(next);
                self.set_many(device, "Edit Pattern", vec![(s_id, n as f32), (lo_id, lo), (hi_id, hi)]);
            }
            "shaper" | "ducker" => {
                let curve = self.curve_of(device, def);
                let pts = curve.points(&self.values(d, def));
                let next: Vec<Point> = match code {
                    // A segment's bend is signed by its direction (sh::segment), so a
                    // vertical mirror negates it and a time reversal keeps it.
                    SH_FLIP => pts.iter().map(|p| Point { y: 1.0 - p.y, tension: -p.tension, ..*p }).collect(),
                    SH_REVERSE => {
                        let n = pts.len();
                        (0..n)
                            .map(|k| {
                                let p = pts[n - 1 - k];
                                // A segment's bend belongs to its left point.
                                let tension = if k + 1 < n { pts[n - 2 - k].tension } else { 0.0 };
                                Point { x: 1.0 - p.x, y: p.y, tension }
                            })
                            .collect()
                    }
                    SH_CLEAR => {
                        let r = curve.rest();
                        vec![Point { x: 0.0, y: r, tension: 0.0 }, Point { x: 1.0, y: r, tension: 0.0 }]
                    }
                    SH_COPY => {
                        self.devices.panel.editors.shape_clip = Some(pts);
                        return;
                    }
                    SH_PASTE => match self.devices.panel.editors.shape_clip.clone() {
                        Some(c) => c,
                        None => return,
                    },
                    c if (SH_GRID..SH_GRID + 100).contains(&c) => {
                        self.devices.panel.editors.grid.insert(device, (c - SH_GRID) as u32);
                        self.ui_dirty = true;
                        return;
                    }
                    SH_TRIGGER_SYNC => return self.set_many(device, "Trigger Change", vec![("trigger", 0.0)]),
                    SH_TRIGGER_SELF => {
                        let mut commands = vec![];
                        if d.sidechain.is_some() {
                            commands.push(Command::SetDeviceSidechain { device, source: None });
                        }
                        commands.push(Command::SetDeviceParam { device, param: "trigger".into(), value: 1.0 });
                        commands.push(Command::SetDeviceParam { device, param: "sidechain".into(), value: 0.0 });
                        self.panel_commit(Command::Batch { label: "Trigger Change".into(), commands });
                        return;
                    }
                    c if c >= SH_TRIGGER_TRACK => {
                        let Some(t) = self.project().tracks.get((c - SH_TRIGGER_TRACK) as usize).map(|t| t.id) else { return };
                        let commands = vec![
                            Command::SetDeviceSidechain { device, source: Some(t) },
                            Command::SetDeviceParam { device, param: "trigger".into(), value: 1.0 },
                            Command::SetDeviceParam { device, param: "sidechain".into(), value: 1.0 },
                        ];
                        self.panel_commit(Command::Batch { label: "Trigger Change".into(), commands });
                        return;
                    }
                    c if c >= SH_SHAPE => {
                        let i = (c - SH_SHAPE) as usize;
                        let shape = match curve {
                            CurveOf::Lane(l) => sh::SHAPES[l].get(i),
                            CurveOf::Ducker => dk::SHAPES.iter().flat_map(|bank| bank.iter()).nth(i),
                        };
                        match shape {
                            Some(s) => sh::shape_points(s),
                            None => return,
                        }
                    }
                    _ => return,
                };
                self.set_many(device, "Edit Shape", curve.writes(&next));
            }
            _ => {}
        }
    }
}
