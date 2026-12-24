//! The stage of an EQ whose bands stand at a depth (Depth EQ): its curves over a floor that runs
//! back from the front edge (depth 0) to the wall (100 %), seen from the front, in perspective or
//! from above. The camera moves between the three when the view changes.
//!
//! Every point is given as (frequency 0 .. 1, dB, depth 0 .. 1) and placed by [`Camera::at`], for
//! the card and the window alike; pointer positions go back the same way.

use crate::controller::Controller;
use crate::devices_ui::canvas::{
    AXIS, Hit, Legend, Node, Plot, dashed, db_label, fill, path, rgba, stroke, text, white, win_analyzer, win_legend, win_ticks,
    wing_octaves,
};
use crate::devices_ui::panel::Z;
use crate::{PanelDot, PanelPath, PanelText};
use dstudio_core::builtin::DeviceDef;
use dstudio_core::builtin::eq::{self, EqView};
use dstudio_core::{Device, DeviceId};
use slint::Color;
use std::time::{Duration, Instant};

/// Order of the views on the card and in the window.
const FRONT: f32 = 0.0;
const STAGE: f32 = 1.0;
const TOP: f32 = 2.0;
/// How long the camera takes from one view to the next.
const MOVE: Duration = Duration::from_millis(350);
/// A band shows as a hump where it moves the sound by more than this (dB).
const SHOWN_DB: f64 = 0.5;

/// A perspective view of the stage, in parts of the plot's half width and height. With
/// `s = 1 / (near - rise_db * dB + rise_z * depth)`, how large things are there, a point stands at
/// `x = 1 + (2 * frequency - 1) * s` and `y = eye - (lift + lift_db * dB + lift_z * depth) * s`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Camera {
    eye: f32,
    lift: f32,
    lift_db: f32,
    lift_z: f32,
    near: f32,
    rise_db: f32,
    rise_z: f32,
}

/// The three views of a card's stage and of a window's, and the dB the floor and the top of the
/// wall stand at in each.
struct Set {
    views: [Camera; 3],
    floor: f32,
    wall: f32,
}

/// Seen straight on, 30 dB at the top and -48 dB at the bottom.
const fn front(eye: f32) -> Camera {
    Camera { eye, lift: eye - 30.0 / 78.0, lift_db: 1.0 / 78.0, lift_z: 0.0, near: 1.0, rise_db: 0.0, rise_z: 0.0 }
}

const CARD: Set = Set {
    views: [
        front(0.2404),
        Camera { eye: 0.2404, lift: -0.6034, lift_db: 0.01054, lift_z: 0.4285, near: 1.0821, rise_db: 0.00336, rise_z: 0.4249 },
        Camera { eye: 0.2404, lift: -0.7256, lift_db: 0.0, lift_z: 0.932, near: 1.0, rise_db: 0.0, rise_z: 0.0 },
    ],
    floor: -22.8,
    wall: 22.8,
};

const WINDOW: Set = Set {
    views: [
        front(0.2214),
        Camera { eye: 0.2214, lift: -0.3488, lift_db: 0.012786, lift_z: 0.1481, near: 1.0939, rise_db: 0.003015, rise_z: 0.7783 },
        Camera { eye: 0.2214, lift: -0.7786, lift_db: 0.0, lift_z: 1.0, near: 1.0, rise_db: 0.0, rise_z: 0.0 },
    ],
    floor: -48.0,
    wall: 30.0,
};

impl Camera {
    fn between(a: Camera, b: Camera, t: f32) -> Camera {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Camera {
            eye: mix(a.eye, b.eye),
            lift: mix(a.lift, b.lift),
            lift_db: mix(a.lift_db, b.lift_db),
            lift_z: mix(a.lift_z, b.lift_z),
            near: mix(a.near, b.near),
            rise_db: mix(a.rise_db, b.rise_db),
            rise_z: mix(a.rise_z, b.rise_z),
        }
    }

    fn size(&self, db: f32, z: f32) -> f32 {
        1.0 / (self.near - self.rise_db * db + self.rise_z * z)
    }

    fn at(&self, u: f32, db: f32, z: f32) -> (f32, f32) {
        let s = self.size(db, z);
        (0.5 + (u - 0.5) * s, self.eye - (self.lift + self.lift_db * db + self.lift_z * z) * s)
    }

    /// The dB at height `y` for something at depth `z`; None seen from above.
    fn db(&self, y: f32, z: f32) -> Option<f32> {
        let t = self.eye - y;
        let slope = self.lift_db + t * self.rise_db;
        (slope > 1e-3).then(|| (t * (self.near + self.rise_z * z) - self.lift - self.lift_z * z) / slope)
    }

    /// The depth at height `y` of something at `db`; None seen from the front.
    fn depth(&self, y: f32, db: f32) -> Option<f32> {
        let t = self.eye - y;
        let slope = self.lift_z - t * self.rise_z;
        (slope > 1e-3).then(|| (t * (self.near - self.rise_db * db) - self.lift - self.lift_db * db) / slope)
    }

    /// The frequency (0 .. 1) at `x` of something at `db` and depth `z`.
    fn u(&self, x: f32, db: f32, z: f32) -> f32 {
        (0.5 + (x - 0.5) / self.size(db, z)).clamp(0.0, 1.0)
    }
}

/// The stage as it is drawn now: its plot (px), camera and how far the view is on its way.
pub(crate) struct Stage {
    p: Plot,
    cam: Camera,
    floor: f32,
    wall: f32,
    /// How much of the front view and of the view from above shows (0 .. 1).
    front: f32,
    top: f32,
    win: bool,
}

/// One band on the stage (px).
struct Mark {
    band: usize,
    on: bool,
    selected: bool,
    /// Moves the sound: drawn as a hump, not only as a dot.
    moves: bool,
    b: eq::Band,
    u: f32,
    db: f32,
    z: f32,
    dot: (f32, f32),
    r: f32,
    foot: (f32, f32),
}

impl Stage {
    fn at(&self, u: f32, db: f32, z: f32) -> (f32, f32) {
        let (x, y) = self.cam.at(u, db, z);
        (x * self.p.w, y * self.p.h)
    }

    fn u_of(&self, f: f64) -> f32 {
        self.p.x(f) / self.p.w
    }

    /// Whether a band's own curve, its Q edges and its dB can be read (and dragged) here.
    pub(crate) fn is_front(&self) -> bool {
        self.front > 0.5
    }

    fn quad(&self, corners: [(f32, f32, f32); 4]) -> String {
        format!("{} Z", path(&corners.map(|(u, db, z)| self.at(u, db, z))))
    }

    fn line(&self, a: (f32, f32, f32), b: (f32, f32, f32)) -> String {
        path(&[self.at(a.0, a.1, a.2), self.at(b.0, b.1, b.2)])
    }
}

fn ellipse(c: (f32, f32), rx: f32, ry: f32) -> String {
    let (x0, x1, y) = (c.0 - rx, c.0 + rx, c.1);
    format!("M{x0:.1} {y:.1} A{rx:.2} {ry:.2} 0 1 1 {x1:.1} {y:.1} A{rx:.2} {ry:.2} 0 1 1 {x0:.1} {y:.1} Z")
}

/// The drawing of an EQ field: what stands in its plot.
#[derive(Default)]
pub(crate) struct StageArt {
    pub paths: Vec<PanelPath>,
    pub texts: Vec<PanelText>,
    pub dots: Vec<PanelDot>,
}

impl Controller {
    /// Where the camera is between the views (0 front, 1 stage, 2 top).
    fn stage_view(&self, device: DeviceId) -> f32 {
        let to = self.card_view(device) as f32;
        match self.devices.panel.canvas.stage_moves.get(&device) {
            Some((from, since)) => {
                let t = (since.elapsed().as_secs_f32() / MOVE.as_secs_f32()).min(1.0);
                from + (to - from) * t * t * (3.0 - 2.0 * t)
            }
            None => to,
        }
    }

    /// Starts the camera's way from where it is to the view about to be picked.
    pub(crate) fn stage_leave(&mut self, device: DeviceId) {
        let from = self.stage_view(device);
        self.devices.panel.canvas.stage_moves.insert(device, (from, Instant::now()));
    }

    /// Redraws while a camera is on its way.
    pub(crate) fn poll_stage_moves(&mut self) {
        let moves = &mut self.devices.panel.canvas.stage_moves;
        if !moves.is_empty() {
            moves.retain(|_, (_, since)| since.elapsed() < MOVE);
            self.ui_dirty = true;
        }
    }

    pub(crate) fn stage(&self, device: DeviceId, p: Plot, win: bool) -> Stage {
        let view = self.stage_view(device).clamp(FRONT, TOP);
        let set = if win { &WINDOW } else { &CARD };
        let cam = if view <= STAGE {
            Camera::between(set.views[0], set.views[1], view)
        } else {
            Camera::between(set.views[1], set.views[2], view - STAGE)
        };
        Stage { p, cam, floor: set.floor, wall: set.wall, front: (STAGE - view).max(0.0), top: (view - STAGE).max(0.0), win }
    }

    pub(super) fn stage_nodes(&self, d: &Device, def: &DeviceDef, v: &EqView, st: &Stage) -> Vec<Node> {
        let node = |m: Mark| Node { band: m.band, x: m.dot.0, y: m.dot.1, r: m.r, on: m.on };
        self.stage_marks(d, def, v, st).into_iter().map(node).collect()
    }

    fn stage_marks(&self, d: &Device, def: &DeviceDef, v: &EqView, st: &Stage) -> Vec<Mark> {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let selected = self.eq_selected(d, v);
        (0..v.bands.len())
            .map(|i| {
                let on = v.band_on(i, &val);
                let b = v.band(def, i, &val, false);
                let u = st.u_of(b.freq as f64);
                let db = if b.shape.has_gain() { b.gain_db } else { 0.0 };
                let z = v.band_depth(i, &val);
                let s = st.cam.size(db, z);
                let reach = if b.shape.has_gain() { db.abs() / 12.0 } else { 0.0 };
                // A switched-off band waits at the bottom of the front view.
                let dot = if on { st.at(u, db, z) } else { (st.p.x(b.freq as f64), st.p.h - st.p.park) };
                Mark {
                    band: i,
                    on,
                    selected: i == selected,
                    moves: on && (!b.shape.has_gain() || db.abs() as f64 > SHOWN_DB),
                    b,
                    u,
                    db,
                    z,
                    dot: (dot.0.clamp(6.0 * Z, st.p.w - 6.0 * Z), dot.1),
                    r: (3.5 + 3.0 * reach.min(1.0)) * s * Z,
                    foot: st.at(u, st.floor, z),
                }
            })
            .collect()
    }

    /// The stage of `d` in its plot.
    pub(crate) fn stage_art(&self, d: &Device, def: &'static DeviceDef, v: &'static EqView, accent: Color, st: &Stage) -> StageArt {
        let mut art = StageArt::default();
        let fs = self.rate;
        let marks = self.stage_marks(d, def, v, st);
        self.stage_room(d.id, v, accent, st, &mut art);

        // The bands from the back to the front.
        let mut order: Vec<&Mark> = marks.iter().filter(|m| m.on).collect();
        order.sort_by(|a, b| b.z.total_cmp(&a.z));
        let floor_alpha = 1.0 - st.front;
        for m in order {
            let ink = |a: f32| rgba(accent, a);
            let s = st.cam.size(st.floor, m.z);
            let flat = 0.62 - 0.25 * m.z;
            let (rx, ry) = (if st.win { 9.0 } else { 6.5 } * s * Z, flat + (1.0 - flat) * st.top);
            if floor_alpha > 0.0 {
                for (grow, a) in [(9.0, 0.05), (6.0, 0.07), (3.0, 0.09)] {
                    let a = a * floor_alpha * if m.moves { 1.0 } else { 0.5 };
                    art.paths.push(fill(ellipse(m.foot, rx * grow, rx * ry * (1.0 + grow / 9.0)), ink(a)));
                }
            }
            if m.moves {
                self.stage_hump(m, st, accent, fs, &mut art);
            }
            if floor_alpha > 0.0 {
                let stem = dashed(&[m.dot, m.foot], 3.0 * Z, 3.0 * Z);
                art.paths.push(stroke(stem, if m.moves { ink(0.4 * floor_alpha) } else { white(0.16 * floor_alpha) }, 1.0));
                if m.selected && m.z > 0.0 {
                    art.paths.push(stroke(st.line((m.u, st.floor, m.z), (m.u, st.floor, 0.0)), ink(0.5 * floor_alpha), 1.0));
                }
                let (body, rim) = if m.moves || m.selected { (0.45, 0.8) } else { (0.3, 0.55) };
                let ring = ellipse(m.foot, rx, rx * ry);
                art.paths.push(PanelPath {
                    fill: ink(body * floor_alpha),
                    fill2: ink(body * floor_alpha),
                    ..stroke(ring, ink(rim * floor_alpha), 1.0)
                });
            }
        }

        // What the middle and the sides hear, along the front edge.
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let offset = val(v.output) as f64;
        let curve = |side: bool| -> Vec<(f32, f32)> {
            let bands = v.split_bands(def, &val, side, fs);
            eq::log_freqs(180)
                .map(|f| {
                    let db = (eq::split_db(&bands, f, fs) + offset) as f32;
                    let (x, y) = st.at(st.u_of(f), db.clamp(-60.0, 40.0), 0.0);
                    (x, y.clamp(-2.0, st.p.h + 2.0))
                })
                .collect()
        };
        let mid = curve(false);
        if !st.win && st.front > 0.0 {
            let base = st.at(0.0, 0.0, 0.0).1;
            let area = format!("{} L{:.1} {base:.1} L0.0 {base:.1} Z", path(&mid), st.p.w);
            art.paths.push(fill(area, rgba(accent, 0.26 * st.front)));
        }
        if marks.iter().any(|m| m.moves && m.z > 0.0) {
            art.paths.push(stroke(dashed(&curve(true), 4.0 * Z, 3.0 * Z), rgba(accent, 0.75), 1.25 * Z));
        }
        art.paths.push(stroke(path(&mid), accent, 1.75 * Z));

        for m in marks.iter().filter(|m| m.on || st.is_front()) {
            let bright = m.on && (m.moves || m.selected);
            let ink = if bright { accent } else { rgba(accent, 0.55) };
            if m.selected {
                art.dots.push(PanelDot { x: m.dot.0, y: m.dot.1, r: m.r + 3.5 * Z, fill: white(0.12), ring: 1.25 * Z, ring_color: ink });
            }
            art.dots.push(PanelDot { x: m.dot.0, y: m.dot.1, r: m.r, fill: ink, ring: 0.0, ring_color: ink });
        }
        art
    }

    /// A band that moves the sound: its own curve standing at its depth over the ground it covers,
    /// and seen from the front its curve as dots and the width its Q gives it.
    fn stage_hump(&self, m: &Mark, st: &Stage, accent: Color, fs: f64, art: &mut StageArt) {
        let sections = eq::sections(&m.b, fs);
        let line: Vec<(f32, f32)> = eq::log_freqs(140).map(|f| (st.u_of(f), eq::sections_db(&sections, f, fs) as f32)).collect();
        if st.front > 0.0 {
            if m.selected {
                let half = wing_octaves(m.b.q) as f64;
                let edge = |side: f64| st.u_of(m.b.freq as f64 * 2f64.powf(side * half)).clamp(0.0, 1.0);
                let (a, b) = (edge(-1.0), edge(1.0));
                let (top, bottom) = (st.p.db(0.0), st.p.db(st.p.h));
                art.paths
                    .push(fill(st.quad([(a, top, 0.0), (b, top, 0.0), (b, bottom, 0.0), (a, bottom, 0.0)]), rgba(accent, 0.07 * st.front)));
                for u in [a, b] {
                    if u > 0.0 && u < 1.0 {
                        art.paths.push(stroke(st.line((u, top, 0.0), (u, bottom, 0.0)), rgba(accent, 0.3 * st.front), 1.0));
                    }
                }
            }
            let dots: Vec<(f32, f32)> =
                line.iter().map(|&(u, db)| st.at(u, db.max(-60.0), m.z)).map(|(x, y)| (x, y.min(st.p.h + 2.0))).collect();
            art.paths.push(stroke(dashed(&dots, 1.5 * Z, 3.0 * Z), white(0.4 * st.front), 1.25 * Z));
        }
        let seen = 1.0 - st.front;
        if seen <= 0.0 {
            return;
        }
        let moved = |p: &&(f32, f32)| p.1.abs() as f64 > SHOWN_DB;
        let (Some(a), Some(b)) = (line.iter().find(moved).map(|p| p.0), line.iter().rfind(moved).map(|p| p.0)) else { return };
        let strong = if m.selected { 1.0 } else { 0.62 };
        if m.z > 0.0 {
            let ground = st.quad([(a, 0.0, m.z), (b, 0.0, m.z), (b, 0.0, 0.0), (a, 0.0, 0.0)]);
            let far = 0.24 * strong * seen;
            art.paths.push(PanelPath { fill2: rgba(accent, 0.3 * far * st.top), ..fill(ground, rgba(accent, far)) });
        }
        // A pass filter falls away for ever: its hump ends at the floor.
        let hump: Vec<(f32, f32)> = line.iter().filter(|p| p.0 >= a && p.0 <= b).map(|&(u, db)| st.at(u, db.max(st.floor), m.z)).collect();
        let body = format!("{} L{} Z", path(&hump), &path(&[st.at(b, 0.0, m.z), st.at(a, 0.0, m.z)])[1..]);
        art.paths.push(fill(body, rgba(accent, 0.5 * strong * seen)));
        art.paths.push(stroke(path(&hump), rgba(accent, strong * seen), 1.25 * Z));
    }

    /// The room: floor, wall, rulers and in a window the analyser, the transport word and the legend.
    fn stage_room(&self, device: DeviceId, v: &EqView, accent: Color, st: &Stage, art: &mut StageArt) {
        let (paths, texts) = (&mut art.paths, &mut art.texts);
        let floor_alpha = 1.0 - st.front;
        if floor_alpha > 0.0 {
            let wall = [(0.0, st.wall, 1.0), (1.0, st.wall, 1.0), (1.0, st.floor, 1.0), (0.0, st.floor, 1.0)];
            paths.push(fill(st.quad(wall), white(0.025 * floor_alpha * (1.0 - st.top))));
            let floor = [(0.0, st.floor, 1.0), (1.0, st.floor, 1.0), (1.0, st.floor, 0.0), (0.0, st.floor, 0.0)];
            paths.push(PanelPath { fill2: white(0.06 * floor_alpha), ..fill(st.quad(floor), white(0.025 * floor_alpha)) });
        }
        // Frequencies: down the front view's plot, back across the floor.
        let marks: &[(f64, &str)] = if st.win {
            &[(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1e3, "1k"), (2e3, "2k"), (5e3, "5k"), (1e4, "10k")]
        } else {
            &[(100.0, "100"), (1e3, "1k"), (1e4, "10k")]
        };
        let (axis_y, axis_ink) = if st.win { (st.p.h + 11.0 * Z, white(0.3)) } else { (st.p.h - 8.0 * Z, AXIS) };
        let labelled = if st.win { 1.0 } else { st.front.max(st.top) };
        let faded = |c: Color, a: f32| rgba(c, c.alpha() as f32 / 255.0 * a);
        for &(f, label) in marks {
            let u = st.u_of(f);
            if st.front > 0.0 {
                paths.push(stroke(st.line((u, st.p.db(0.0), 0.0), (u, st.p.db(st.p.h), 0.0)), white(0.05 * st.front), 1.0));
            }
            if floor_alpha > 0.0 {
                paths.push(stroke(st.line((u, st.floor, 0.0), (u, st.floor, 1.0)), white(0.05 * floor_alpha), 1.0));
            }
            if labelled > 0.0 {
                texts.push(text(st.at(u, st.floor, 0.0).0, axis_y, 40.0 * Z, label, faded(axis_ink, labelled), 10.0 * Z, 1));
            }
        }
        // Decibels: across the front.
        let ticks = if st.win { win_ticks(v.top_db, v.bottom_db) } else { vec![24.0, 12.0, 0.0, -12.0, -24.0, -36.0] };
        let ruled = if st.win { 1.0 - st.top } else { st.front };
        for db in ticks.into_iter().filter(|_| ruled > 0.0) {
            let ink = if db == 0.0 { 0.15 } else { 0.05 };
            let (left, right) = (if st.win { 0.0 } else { 28.0 * Z / st.p.w }, 1.0);
            paths.push(stroke(st.line((left, db, 0.0), (right, db, 0.0)), white(ink * ruled), 1.0));
            let (x, y) = st.at(0.0, db, 0.0);
            texts.push(if st.win {
                text(x - 6.0 * Z, y, 40.0 * Z, db_label(db), white(if db == 0.0 { 0.55 } else { 0.3 } * ruled), 11.0 * Z, 2)
            } else {
                text(3.0 * Z, y - 5.5 * Z, 30.0 * Z, db_label(db), faded(AXIS, ruled), 10.0 * Z, 0)
            });
        }
        // Depths: across the floor.
        for (z, label) in [(0.25, "25%"), (0.5, "50%"), (0.75, "75%"), (1.0, "100%")] {
            if floor_alpha <= 0.0 {
                break;
            }
            let ink = if z == 1.0 { 0.13 } else { 0.05 };
            paths.push(stroke(st.line((0.0, st.floor, z), (1.0, st.floor, z)), white(ink * floor_alpha), 1.0));
            let (x, y) = st.at(1.0, st.floor, z);
            if st.win {
                let ink = white(if z == 1.0 { 0.55 } else { 0.3 } * floor_alpha);
                texts.push(text(x - 6.0 * Z, y - 9.0 * Z, 40.0 * Z, label, ink, 10.0 * Z, 2));
            } else if label.ends_with("0%") {
                // Right of the line on the stage, inside the plot from above.
                let w = crate::text_measure::value_width(label) * Z;
                let x = x + 6.0 * Z - (w + 10.0 * Z) * st.top;
                let y = y + if z == 1.0 { 6.0 } else { -6.0 } * Z * st.top;
                texts.push(text(x, y, w + 4.0 * Z, label, faded(AXIS, floor_alpha), 10.0 * Z, 0));
            }
        }
        if !st.win {
            if st.front > 0.0 {
                texts.push(text(3.0 * Z, axis_y, 20.0 * Z, "Hz", faded(AXIS, st.front), 10.0 * Z, 0));
            }
            return;
        }
        let left = st.at(0.0, st.floor, 0.0).0;
        texts.push(text(left, axis_y, 30.0 * Z, "Hz", white(0.3), 10.0 * Z, 0));
        if st.top < 1.0 {
            texts.push(text(left - 6.0 * Z, axis_y, 30.0 * Z, "dB", white(0.3 * (1.0 - st.top)), 10.0 * Z, 2));
        }
        if !self.engine.transport().playing {
            texts.push(text(st.p.w, axis_y, 60.0 * Z, "stopped", white(0.55), 10.0 * Z, 2));
        }
        let analyser = self.window_spectrum(device);
        if let Some((bins, held)) = analyser {
            win_analyzer(&st.p, bins, held, accent, paths, texts);
        }
        let legend = [
            (Legend::Analyzer(analyser.is_some()), "Analyzer"),
            (Legend::Band(true), "Band"),
            (Legend::Response, "Mid"),
            (Legend::Side, "Side"),
        ];
        win_legend(&st.p, &legend, accent, paths, texts);
    }

    /// What is under the pointer: a band's dot, its foot on the floor, or from the front an edge of
    /// the selected band's Q.
    pub(crate) fn stage_hit(&self, d: &Device, def: &DeviceDef, v: &EqView, st: &Stage, x: f32, y: f32) -> Hit {
        let marks = self.stage_marks(d, def, v, st);
        let near = |p: (f32, f32)| (p.0 - x).hypot(p.1 - y);
        let dots = marks.iter().filter(|m| m.on || st.is_front()).map(|m| (near(m.dot), Hit::Node(m.band)));
        let feet = marks.iter().filter(|m| m.on && !st.is_front()).map(|m| (near(m.foot), Hit::Foot(m.band)));
        // From above the two meet, and what moves there is the depth.
        let hits: Vec<(f32, Hit)> = if st.top > 0.5 { feet.collect() } else { dots.chain(feet).collect() };
        if let Some((_, hit)) = hits.into_iter().filter(|h| h.0 <= 11.0 * Z).min_by(|a, b| a.0.total_cmp(&b.0)) {
            return hit;
        }
        if let Some(m) = marks.iter().find(|m| m.selected && m.moves).filter(|_| st.is_front()) {
            let half = wing_octaves(m.b.q) as f64;
            let edge = |side: f64| st.p.x(m.b.freq as f64 * 2f64.powf(side * half));
            if [-1.0, 1.0].into_iter().any(|side| (edge(side) - x).abs() <= 4.0 * Z) {
                return Hit::Wing(m.band);
            }
        }
        Hit::Empty
    }

    /// Where band `i`'s dot (or foot) stands, the point a drag holds it by.
    pub(crate) fn stage_point(&self, d: &Device, def: &DeviceDef, v: &EqView, st: &Stage, i: usize, foot: bool) -> (f32, f32) {
        let m = &self.stage_marks(d, def, v, st)[i];
        if foot { m.foot } else { m.dot }
    }

    /// The frequency (Hz) and gain (dB) of band `i` dragged to a point, at its depth.
    pub(crate) fn stage_gain_at(&self, d: &Device, def: &DeviceDef, v: &EqView, st: &Stage, i: usize, p: (f32, f32)) -> (f32, Option<f32>) {
        let m = &self.stage_marks(d, def, v, st)[i];
        let db = m.b.shape.has_gain().then(|| st.cam.db(p.1 / st.p.h, m.z)).flatten();
        let u = st.cam.u(p.0 / st.p.w, db.unwrap_or(m.db), m.z);
        (st.p.f(u * st.p.w) as f32, db)
    }

    /// The frequency (Hz) and depth (%) of a band whose foot is dragged to a point.
    pub(crate) fn stage_depth_at(&self, st: &Stage, p: (f32, f32)) -> (f32, Option<f32>) {
        let z = st.cam.depth(p.1 / st.p.h, st.floor).map(|z| z.clamp(0.0, 1.0));
        let u = st.cam.u(p.0 / st.p.w, st.floor, z.unwrap_or(0.0));
        (st.p.f(u * st.p.w) as f32, z.map(|z| 100.0 * z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_point_comes_back_from_where_it_was_drawn() {
        for set in [&CARD, &WINDOW] {
            for (i, cam) in set.views.iter().enumerate() {
                for (u, db, z) in [(0.1, -20.0, 0.0), (0.5, 0.0, 0.5), (0.9, 18.0, 1.0)] {
                    let (x, y) = cam.at(u, db, z);
                    if i < 2 {
                        assert!((cam.db(y, z).unwrap() - db).abs() < 0.01, "view {i}: {db} dB at {z}");
                    } else {
                        assert_eq!(cam.db(y, z), None, "no height from above");
                    }
                    assert!((cam.u(x, db, z) - u).abs() < 1e-4);
                    let (_, y) = cam.at(u, set.floor, z);
                    match cam.depth(y, set.floor) {
                        Some(got) => assert!((got - z).abs() < 1e-3, "view {i}: depth {z} came back as {got}"),
                        None => assert_eq!(i, 0, "only the front view hides the depth"),
                    }
                }
            }
        }
    }
}
