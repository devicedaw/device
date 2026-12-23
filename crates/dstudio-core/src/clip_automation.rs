//! "Copying / Moving clips brings automation" and "Deleting clips deletes automation": the
//! automation under a clip as something the clip can take along. [`carry`] reads it,
//! [`bring`] writes it where the clip went and clears where it was.
//!
//! A clip's automation is what its track's lanes do between its start and its end. The lanes keep
//! their values outside the places written: a jump at an edge is two points one tick apart.

use crate::automation::{AutoPoint, AutomationLane, AutomationTarget};
use crate::{Command, Project, Ticks, TrackId};

/// The automation under one clip, times relative to its start, with a point at both ends.
#[derive(Debug, Clone, PartialEq)]
pub struct Carried {
    pub track: TrackId,
    pub start: Ticks,
    pub length: Ticks,
    pub lanes: Vec<(AutomationTarget, Vec<AutoPoint>)>,
}

/// Where a clip's automation goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub from: Carried,
    /// The clip's new track and start; None when it was deleted.
    pub to: Option<(TrackId, Ticks)>,
    /// Take the automation away from where the clip was (moved or deleted).
    pub clear: bool,
}

/// The automation under `start..start + length` on `track`: its lanes with a point in there.
pub fn carry(p: &Project, track: TrackId, start: Ticks, length: Ticks) -> Option<Carried> {
    let end = start + length;
    let cut = |l: &AutomationLane, at: Ticks| l.value_at(at).map(|value| AutoPoint { time: at - start, value, curve: 0.0 });
    let lanes: Vec<_> = p
        .track(track)?
        .automation
        .iter()
        .filter_map(|l| {
            let inside: Vec<AutoPoint> =
                l.points.iter().filter(|q| q.time >= start && q.time <= end).map(|q| AutoPoint { time: q.time - start, ..*q }).collect();
            let (first, last) = (inside.first()?.time, inside.last()?.time);
            let head = (first > 0).then(|| cut(l, start)).flatten();
            let tail = (last < length).then(|| cut(l, end)).flatten();
            Some((l.target.clone(), head.into_iter().chain(inside).chain(tail).collect()))
        })
        .collect();
    (!lanes.is_empty()).then_some(Carried { track, start, length, lanes })
}

/// A lane without what it does in `start..end`. The point at `start` stays, and so does one at
/// `end` when `keep_end` says it belongs to the next clip.
fn clear(points: &mut Vec<AutoPoint>, start: Ticks, end: Ticks, keep_end: bool) {
    points.retain(|q| q.time <= start || q.time > end || (keep_end && q.time == end));
}

/// Write `segment` at `at`, keeping what the lane does before and after it.
fn write(lane: &mut AutomationLane, at: Ticks, length: Ticks, segment: &[AutoPoint], unset: Option<f32>) {
    let end = at + length;
    let value = |t: Ticks| lane.value_at(t).or(unset);
    let (before, after) = (value((at - 1).max(0)), value(end + 1));
    let step = |time: Ticks, value: f32| AutoPoint { time, value, curve: 0.0 };
    let (first, last) = (segment[0].value, segment[segment.len() - 1].value);
    let mut points: Vec<AutoPoint> = lane.points.iter().filter(|q| q.time < at).copied().collect();
    if at > 0
        && let Some(v) = before.filter(|v| (v - first).abs() > 1e-6)
    {
        points.retain(|q| q.time < at - 1);
        points.push(step(at - 1, v));
    }
    points.extend(segment.iter().map(|q| AutoPoint { time: q.time + at, ..*q }));
    if let Some(v) = after.filter(|v| (v - last).abs() > 1e-6)
        && !lane.points.iter().any(|q| q.time == end + 1)
    {
        points.push(step(end + 1, v));
    }
    points.extend(lane.points.iter().filter(|q| q.time > end).copied());
    lane.points = points;
}

/// The lane edits for `places`: sources cleared first, then every clip's automation written at
/// its new place. `unset` is what a target without automation plays at. None: nothing changes.
pub fn bring(p: &Project, places: &[Place], unset: &dyn Fn(TrackId, &AutomationTarget) -> f32) -> Option<Command> {
    let mut lanes: Vec<(TrackId, AutomationLane)> = Vec::new();
    let mut lane = |track: TrackId, target: &AutomationTarget| -> Option<usize> {
        if let Some(i) = lanes_index(&lanes, track, target) {
            return Some(i);
        }
        let found = p.track(track)?.automation.iter().find(|l| l.target == *target).cloned();
        lanes.push((track, found.unwrap_or_else(|| AutomationLane::new(target.clone()))));
        Some(lanes.len() - 1)
    };
    let mut writes = Vec::new();
    for pl in places {
        for (target, _) in pl.from.lanes.iter().filter(|_| pl.clear) {
            writes.push((lane(pl.from.track, target), pl.from.start, pl.from.length, None));
        }
        let Some((track, at)) = pl.to else { continue };
        // Another track has its own devices: only the channel's own controls go along.
        for (target, segment) in pl.from.lanes.iter().filter(|(t, _)| track == pl.from.track || t.is_channel()) {
            writes.push((lane(track, target), at, pl.from.length, Some(segment)));
        }
    }
    writes.sort_by_key(|w| w.3.is_some());
    for (i, at, length, segment) in writes {
        let Some((track, l)) = i.map(|i| &mut lanes[i]) else { continue };
        match segment {
            Some(s) => {
                let unset = Some(unset(*track, &l.target));
                write(l, at, length, s, unset);
            }
            None => {
                let next = p
                    .track(*track)
                    .is_some_and(|t| t.clips.iter().any(|c| c.start == at + length) || t.midi_clips.iter().any(|c| c.start == at + length));
                clear(&mut l.points, at, at + length, next);
            }
        }
    }
    let commands: Vec<Command> = lanes
        .into_iter()
        .filter(|(track, l)| p.track(*track).and_then(|t| t.automation.iter().find(|x| x.target == l.target)) != Some(l))
        .map(|(track, l)| Command::SetAutomationLane { track: Some(track), target: l.target.clone(), lane: Some(l) })
        .collect();
    (!commands.is_empty()).then(|| Command::Batch { label: "Clip Automation".into(), commands })
}

fn lanes_index(lanes: &[(TrackId, AutomationLane)], track: TrackId, target: &AutomationTarget) -> Option<usize> {
    lanes.iter().position(|(t, l)| *t == track && l.target == *target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PPQ, TrackKind};

    const VOL: AutomationTarget = AutomationTarget::Volume;

    fn at(beat: i64, value: f32) -> AutoPoint {
        AutoPoint { time: beat * PPQ, value, curve: 0.0 }
    }

    fn project(points: &[AutoPoint]) -> (Project, TrackId) {
        let mut p = Project::default();
        let id = p.tracks.iter().find(|t| t.kind == TrackKind::Audio).map(|t| t.id).unwrap();
        let points = points.to_vec();
        p.track_mut(id).unwrap().automation = vec![AutomationLane { target: VOL, enabled: true, points }];
        (p, id)
    }

    fn after(p: &Project, places: &[Place]) -> Vec<AutoPoint> {
        let Some(Command::Batch { commands, .. }) = bring(p, places, &|_, _| 0.0) else { panic!("nothing to do") };
        let [Command::SetAutomationLane { lane: Some(l), .. }] = &commands[..] else { panic!("{commands:?}") };
        l.validate().unwrap();
        l.points.clone()
    }

    #[test]
    fn a_moved_clip_takes_its_curve_and_leaves_the_rest_as_it_was() {
        let (p, t) = project(&[at(0, 0.0), at(4, 0.0), at(8, -6.0), at(32, -12.0)]);
        assert_eq!(carry(&p, t, 9 * PPQ, 4 * PPQ), None, "no point under it");
        let from = carry(&p, t, 4 * PPQ, 4 * PPQ).unwrap();
        assert_eq!(from.lanes, [(VOL, vec![at(0, 0.0), at(4, -6.0)])]);
        let got = after(&p, &[Place { from, to: Some((t, 40 * PPQ)), clear: true }]);
        // The curve is at beat 40 now, -12 dB before and after it; its old place goes on from
        // the point at beat 4.
        let step = |time, value| AutoPoint { time, value, curve: 0.0 };
        let want = [at(0, 0.0), at(4, 0.0), at(32, -12.0), step(40 * PPQ - 1, -12.0), at(40, 0.0), at(44, -6.0), step(44 * PPQ + 1, -12.0)];
        assert_eq!(got, want);
    }

    #[test]
    fn a_ramp_is_cut_at_the_clips_edges_and_a_deleted_clip_clears_it() {
        let (p, t) = project(&[at(0, -8.0), at(6, -2.0), at(8, 0.0)]);
        let from = carry(&p, t, 4 * PPQ, 3 * PPQ).unwrap();
        assert_eq!(from.lanes[0].1, [at(0, -4.0), at(2, -2.0), at(3, -1.0)]);
        assert_eq!(after(&p, &[Place { from: from.clone(), to: None, clear: true }]), [at(0, -8.0), at(8, 0.0)]);
        // Onto another track only the channel's own controls go along.
        let mut from = from;
        from.lanes[0].0 = AutomationTarget::Synth { param: crate::automation::SynthParam::Osc1Level };
        assert_eq!(bring(&p, &[Place { from, to: Some((TrackId(999), 0)), clear: false }], &|_, _| 0.0), None);
    }
}
