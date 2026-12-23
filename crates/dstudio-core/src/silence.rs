//! Remove silence: an audio clip becomes the parts of it that can be heard.
//!
//! What counts as silent is read from the source file's peaks, before the clip's gain and fades:
//! audio that stays under [`THRESHOLD`] for at least [`MIN_SILENCE_S`]. Each part keeps a little
//! of the quiet before and after it, so attacks and tails aren't cut. The parts show different
//! stretches of the same file, so any of them can be dragged longer to get the silence back.

use crate::command::Command;
use crate::model::{Clip, ClipFades, ClipId, Project, Ticks};

/// Peak level (0..1) under which audio is silent: -50 dBFS.
pub const THRESHOLD: f32 = 0.003_162_3;
/// Quiet shorter than this stays in: the gaps inside a phrase or a drum groove.
pub const MIN_SILENCE_S: f64 = 0.2;
/// Kept before a part's first loud peak.
pub const LEAD_S: f64 = 0.01;
/// Kept after a part's last loud peak.
pub const TAIL_S: f64 = 0.05;

/// Why a clip can't have its silence removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The whole clip is below the threshold.
    AllSilent,
    /// Nothing in the clip is silent for long enough.
    NoSilence,
    /// A looping clip plays its audio more than once.
    Looping,
}

/// The stretches of `from..to` (source frames) that can be heard. `peaks` are the file's lowest
/// and highest samples for every `step` source frames from its start.
pub fn audible(peaks: &[[f32; 2]], step: f64, rate: f64, from: u64, to: u64) -> Vec<(u64, u64)> {
    let first = ((from as f64 / step) as usize).min(peaks.len());
    let last = ((to as f64 / step).ceil() as usize).min(peaks.len());
    let (lead, tail) = (LEAD_S * rate, TAIL_S * rate);
    let mut loud: Vec<(f64, f64)> = Vec::new();
    for (i, p) in peaks[first..last].iter().enumerate() {
        if -p[0] < THRESHOLD && p[1] < THRESHOLD {
            continue;
        }
        let start = (first + i) as f64 * step;
        match loud.last_mut() {
            Some(part) if start - part.1 < MIN_SILENCE_S * rate => part.1 = start + step,
            _ => loud.push((start, start + step)),
        }
    }
    let frame = |f: f64| (f.round().max(0.0) as u64).clamp(from, to);
    let mut parts: Vec<(u64, u64)> = loud.iter().map(|&(a, b)| (frame(a - lead), frame(b + tail))).filter(|p| p.1 > p.0).collect();
    // Quiet too short to be worth a cut at the clip's own ends stays too.
    let short = (MIN_SILENCE_S * rate) as u64;
    if let Some(p) = parts.first_mut().filter(|p| p.0 - from < short) {
        p.0 = from;
    }
    if let Some(p) = parts.last_mut().filter(|p| to - p.1 < short) {
        p.1 = to;
    }
    parts
}

/// The edit that leaves only the audible parts of `clip`: it becomes the first part and the
/// others are new clips. Returns the ids of all parts, in the order they play.
pub fn remove(p: &Project, clip: &Clip, peaks: &[[f32; 2]], step: f64) -> Result<(Command, Vec<ClipId>), Refusal> {
    if clip.clip_loop.is_some_and(|l| l.on) {
        return Err(Refusal::Looping);
    }
    let track = p.find_clip(clip.id).map(|(t, _)| p.tracks[t].id).ok_or(Refusal::AllSilent)?;
    let rate = p.asset(clip.asset).map_or(48_000.0, |a| a.sample_rate);
    let (from, to) = (clip.source_offset, clip.source_offset + clip.source_length);
    let mut parts = audible(peaks, step, rate, from, to);
    if parts.is_empty() {
        return Err(Refusal::AllSilent);
    }
    if parts == [(from, to)] {
        return Err(Refusal::NoSilence);
    }
    if clip.warp.reverse {
        parts.reverse();
    }
    let len = p.clip_length_ticks(clip);
    let fades = clip.fades.clamped(len);
    // Where a part starts: a reversed clip plays its source from the end.
    let starts = |&(a, b): &(u64, u64)| -> Ticks {
        let source = if clip.warp.reverse { from + (to - b) } else { a };
        clip.start + p.clip_ticks_at(clip, source as f64).round() as Ticks
    };
    let n = parts.len();
    let mut commands = Vec::with_capacity(n + 1);
    let mut ids = Vec::with_capacity(n);
    for (i, part) in parts.iter().enumerate() {
        let start = starts(part);
        let by = part.0 as i64 - from as i64;
        let piece = Clip {
            id: if i == 0 { clip.id } else { ClipId(p.next_id + i as u64 - 1) },
            start,
            source_offset: part.0,
            source_length: part.1 - part.0,
            fades: ClipFades {
                fade_in: if i == 0 && start == clip.start { fades.fade_in } else { 0 },
                fade_out: if i + 1 == n { fades.fade_out } else { 0 },
            },
            takes: clip.takes.iter().map(|t| t - by).collect(),
            ..clip.clone()
        };
        ids.push(piece.id);
        commands.push(Command::AddClip { track, clip: piece });
    }
    commands.insert(0, Command::RemoveClip { clip: clip.id });
    Ok((Command::Batch { label: "Remove Silence".into(), commands }, ids))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1 s at 1 kHz in steps of 10 frames, loud where the list says (in steps).
    fn peaks(loud: &[std::ops::Range<usize>]) -> Vec<[f32; 2]> {
        (0..100).map(|i| if loud.iter().any(|r| r.contains(&i)) { [-0.5, 0.1] } else { [-0.001, 0.001] }).collect()
    }

    #[test]
    fn long_quiet_splits_and_short_quiet_stays() {
        // Quiet for 0.2 s after the first part, 0.1 s inside the second.
        let p = peaks(&[0..10, 30..40, 50..60]);
        assert_eq!(audible(&p, 10.0, 1000.0, 0, 1000), [(0, 150), (290, 650)]);
        // Only the clip's own stretch of the file counts.
        assert_eq!(audible(&p, 10.0, 1000.0, 200, 450), [(200, 450)]);
        assert!(audible(&p, 10.0, 1000.0, 650, 1000).is_empty());
    }
}
