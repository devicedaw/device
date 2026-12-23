//! Controller lanes of a MIDI clip (spec 039): the mod wheel, pitch bend, sustain pedal,
//! aftertouch and expression points edited under the piano roll. A point sets its controller to
//! a value that holds until the next point; the instrument gets it as a MIDI message.

use crate::command::MAX_TICKS;
use crate::midi::MidiClip;
use crate::model::Ticks;
use serde::{Deserialize, Serialize};

/// The controllers a clip can hold a lane for, in the order the lane menu lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Controller {
    ModWheel,
    PitchBend,
    Sustain,
    Aftertouch,
    Expression,
}

impl Controller {
    pub const ALL: [Controller; 5] =
        [Controller::ModWheel, Controller::PitchBend, Controller::Sustain, Controller::Aftertouch, Controller::Expression];

    /// Largest value: 14 bits for the pitch bend, 7 for the others.
    pub const fn max(self) -> u16 {
        match self {
            Controller::PitchBend => 16_383,
            _ => 127,
        }
    }

    /// The value an instrument is at when nothing moves the controller.
    pub const fn rest(self) -> u16 {
        match self {
            Controller::PitchBend => 8_192,
            Controller::Expression => 127,
            _ => 0,
        }
    }

    /// The MIDI message (status on channel 1, data 1, data 2) that sets the controller to `value`.
    pub const fn message(self, value: u16) -> [u8; 3] {
        let v = if value > self.max() { self.max() } else { value };
        match self {
            Controller::ModWheel => [0xB0, 1, v as u8],
            Controller::Expression => [0xB0, 11, v as u8],
            Controller::Sustain => [0xB0, 64, v as u8],
            Controller::Aftertouch => [0xD0, v as u8, 0],
            Controller::PitchBend => [0xE0, (v & 0x7F) as u8, (v >> 7) as u8],
        }
    }
}

/// A controller's value from `at` (ticks from the clip start) on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControllerPoint {
    pub at: Ticks,
    /// 0..=[Controller::max].
    pub value: u16,
}

/// One controller's points in a clip, sorted by time, at most one at a time. Clips keep only
/// lanes that hold points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControllerLane {
    pub controller: Controller,
    pub points: Vec<ControllerPoint>,
}

/// Points sorted by time; of several at one time the last given stays.
pub fn sort_points(points: &mut Vec<ControllerPoint>) {
    points.sort_by_key(|p| p.at);
    points.dedup_by(|b, a| {
        let same = a.at == b.at;
        if same {
            a.value = b.value;
        }
        same
    });
}

pub fn validate_points(controller: Controller, points: &[ControllerPoint]) -> Result<(), String> {
    for p in points {
        if !(0..=MAX_TICKS).contains(&p.at) {
            return Err(format!("{controller:?} point at {} is outside 0..={MAX_TICKS}", p.at));
        }
        if p.value > controller.max() {
            return Err(format!("{controller:?} value {} > {}", p.value, controller.max()));
        }
    }
    Ok(())
}

pub fn validate_lanes(lanes: &[ControllerLane]) -> Result<(), String> {
    for (i, l) in lanes.iter().enumerate() {
        if lanes[..i].iter().any(|o| o.controller == l.controller) {
            return Err(format!("two {:?} lanes", l.controller));
        }
        if l.points.windows(2).any(|w| w[0].at >= w[1].at) {
            return Err(format!("{:?} points out of order", l.controller));
        }
        validate_points(l.controller, &l.points)?;
    }
    Ok(())
}

/// Cap on points materialized by repeating a clip loop.
pub const MAX_UNROLLED_POINTS: usize = 200_000;

impl MidiClip {
    pub fn controller_points(&self, controller: Controller) -> &[ControllerPoint] {
        self.controllers.iter().find(|l| l.controller == controller).map_or(&[], |l| &l.points)
    }

    /// Replaces a controller's points (none: the clip has no lane for it), returning the old ones.
    pub fn set_controller_points(&mut self, controller: Controller, mut points: Vec<ControllerPoint>) -> Vec<ControllerPoint> {
        sort_points(&mut points);
        let old = match self.controllers.iter().position(|l| l.controller == controller) {
            Some(i) => self.controllers.remove(i).points,
            None => Vec::new(),
        };
        if !points.is_empty() {
            let i = self.controllers.partition_point(|l| l.controller < controller);
            self.controllers.insert(i, ControllerLane { controller, points });
        }
        old
    }

    /// A lane's points as they play over the clip: cut at its end, and with looping on (or in a
    /// pattern clip) repeated. A repeat starts from the value the lane had where the repeated part
    /// starts, so every pass sounds the same. Ends with the controller back at rest at the clip's
    /// end, so the next clip starts clean.
    pub fn playing_points(&self, controller: Controller) -> Vec<ControllerPoint> {
        let points = self.controller_points(controller);
        if points.is_empty() {
            return Vec::new();
        }
        let value_at = |t: Ticks| match points.partition_point(|p| p.at <= t) {
            0 => controller.rest(),
            i => points[i - 1].value,
        };
        let (from, to) = match (&self.pattern, self.clip_loop.filter(|l| l.on)) {
            (Some(p), _) => (0, p.length()),
            (None, Some(l)) => (l.start, l.end),
            (None, None) => (0, self.length),
        };
        let first = to.min(self.length);
        let mut out: Vec<ControllerPoint> = points.iter().filter(|p| p.at < first).copied().collect();
        let period = to - from;
        if period > 0 {
            let part = &points[points.partition_point(|p| p.at <= from)..points.partition_point(|p| p.at < to)];
            let head = value_at(from);
            let mut at = to;
            while at < self.length && out.len() + part.len() < MAX_UNROLLED_POINTS {
                out.push(ControllerPoint { at, value: head });
                out.extend(part.iter().map(|p| ControllerPoint { at: at + p.at - from, ..*p }).filter(|p| p.at < self.length));
                at += period;
            }
        }
        if out.last().is_some_and(|p| p.value != controller.rest()) {
            out.push(ControllerPoint { at: self.length, value: controller.rest() });
        }
        out
    }
}

/// A lane's points moved `by` ticks earlier (later when negative), as when a clip's start is
/// dragged over them: the last point before the new start stays, at it.
pub fn shift_points(points: &[ControllerPoint], by: Ticks) -> Vec<ControllerPoint> {
    let mut out: Vec<ControllerPoint> = points.iter().map(|p| ControllerPoint { at: (p.at - by).max(0), ..*p }).collect();
    sort_points(&mut out);
    out
}

/// A lane's points over `length` ticks, and the same again after them. The second pass starts
/// from the value the first one started with.
pub fn double_points(controller: Controller, points: &[ControllerPoint], length: Ticks) -> Vec<ControllerPoint> {
    let first = points.iter().filter(|p| p.at < length).copied();
    let head = points.first().is_some_and(|p| p.at > 0).then_some(ControllerPoint { at: length, value: controller.rest() });
    first.clone().chain(head).chain(first.map(|p| ControllerPoint { at: p.at + length, ..p })).collect()
}

/// Every lane of `lanes` through [shift_points].
pub fn shift_lanes(lanes: &[ControllerLane], by: Ticks) -> Vec<ControllerLane> {
    lanes.iter().map(|l| ControllerLane { controller: l.controller, points: shift_points(&l.points, by) }).collect()
}

/// The lanes of the two parts of a clip cut `at` ticks from its start. The right part starts with
/// the value its lane had at the cut.
pub fn split_lanes(lanes: &[ControllerLane], at: Ticks) -> (Vec<ControllerLane>, Vec<ControllerLane>) {
    let left = lanes
        .iter()
        .map(|l| ControllerLane { controller: l.controller, points: l.points.iter().filter(|p| p.at < at).copied().collect() })
        .filter(|l| !l.points.is_empty())
        .collect();
    (left, shift_lanes(lanes, at))
}
