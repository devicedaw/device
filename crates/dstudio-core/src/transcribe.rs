//! "Transcribe to new track": the notes a recording plays, worked out on the machine.
//!
//! [`notes`] looks at the pitches that sound every 20 ms or so ([`crate::listen`]) and follows each
//! one from where it sets in to where it dies away. A second, much shorter look finds the attacks:
//! they place the starts of the notes to a few milliseconds and tell a note that is struck again
//! from one that is held.

use crate::listen::{SAW, Timbre, Tones, power_spectra};

/// A note heard in a recording; the times are seconds from its start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeardNote {
    pub pitch: u8,
    pub start: f64,
    pub end: f64,
    /// How strongly it sounds next to the loudest note, 0..1.
    pub level: f64,
}

/// Lowest and highest pitch looked for (E1 to C7).
const LOW: u8 = 28;
const HIGH: u8 = 96;
const PITCHES: usize = (HIGH - LOW) as usize + 1;
/// Seconds between two looks at the pitches, and how long each look is (rounded to a power of two).
const STEP: f64 = 0.02;
const LOOK: f64 = 0.17;
/// The same for the attacks.
const ATTACK_STEP: f64 = 0.005;
const ATTACK_LOOK: f64 = 0.04;
/// A pitch sets in above this share of the loudest one, and is gone below this share of its own peak.
const SETS_IN: f64 = 0.08;
const GONE: f64 = 0.12;
/// Less of the sound than this in clear tones is a drum or noise.
const CLEAR: f64 = 0.15;
/// Shorter than this it is a click or a slide, not a note.
const SHORTEST: f64 = 0.06;

/// The notes played in `mono`, by start then pitch.
pub fn notes(mono: &[f64], rate: f64) -> Vec<HeardNote> {
    let sounding = Sounding::of(mono, rate);
    let top = sounding.top();
    if top <= 0.0 {
        return Vec::new();
    }
    let attacks = Attacks::of(mono, rate);
    let mut found: Vec<HeardNote> = Vec::new();
    for p in 0..PITCHES {
        follow(&sounding, &attacks, p, top, &mut found);
    }
    found.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    join_wobbles(&mut found, &attacks);
    drop_overtones(&mut found);
    found.retain(|n| n.end - n.start >= SHORTEST);
    found
}

/// How strongly every pitch sounds, look by look.
struct Sounding {
    looks: Vec<[f32; PITCHES]>,
    /// Seconds from one look to the next; the first is centred on the start of the recording.
    step: f64,
}

impl Sounding {
    fn of(mono: &[f64], rate: f64) -> Self {
        let n = ((LOOK * rate) as usize).next_power_of_two();
        let hop = (STEP * rate) as usize;
        // Silence on both sides, so the first note sets in like any other.
        let mut padded = vec![0.0; n / 2];
        padded.extend_from_slice(mono);
        padded.resize(mono.len() + n, 0.0);
        let bin_hz = rate / n as f64;
        let mut tones = Vec::with_capacity(mono.len() / hop + 1);
        power_spectra(&padded, n, hop, |power| {
            let look = Tones::of(power, bin_hz);
            tones.push(if look.clarity(power, bin_hz) < CLEAR { Tones::default() } else { look });
        });
        // The instrument is unknown. Every note of a first hearing says something about its overtones;
        // if going by the strongest ones alone leaves about half the notes or fewer, the others were
        // overtones themselves (a horn's are louder than its lowest tone).
        let first = hear(&tones, &SAW);
        let every = hear(&tones, &timbre(&tones, &first, usize::MAX));
        let strongest = hear(&tones, &timbre(&tones, &first, 1));
        let count = |looks: &[Vec<(u8, f64)>]| looks.iter().map(Vec::len).sum::<usize>();
        let heard = if (count(&strongest) as f64) < 0.55 * count(&every) as f64 { strongest } else { every };
        let looks = heard.into_iter().map(|heard| {
            let mut look = [0.0; PITCHES];
            for (pitch, strength) in heard {
                look[usize::from(pitch - LOW)] = strength as f32;
            }
            look
        });
        let looks = looks.collect();
        Self { looks, step: hop as f64 / rate }
    }

    fn at(&self, look: usize, p: usize) -> f64 {
        f64::from(self.looks[look][p])
    }

    /// How strongly the loudest pitch sounds.
    fn top(&self) -> f64 {
        self.looks.iter().flatten().fold(0.0f32, |a, &b| a.max(b)).into()
    }
}

/// The pitches of each look, taking overtones to be as loud as `timbre` has them.
fn hear(looks: &[Tones], timbre: &Timbre) -> Vec<Vec<(u8, f64)>> {
    looks.iter().map(|tones| tones.clone().pitches(LOW..=HIGH, timbre)).collect()
}

/// How loud the instrument's overtones are, from the `most` strongest notes of each look of a first
/// hearing, the strong ones counting most. Notes on top of each other can only make them seem
/// louder, so the lower part of what is heard is nearer to the truth.
fn timbre(looks: &[Tones], first: &[Vec<(u8, f64)>], most: usize) -> Timbre {
    let mut heard: Vec<(Timbre, f64)> = Vec::new();
    for (tones, found) in looks.iter().zip(first) {
        for &(pitch, strength) in found.iter().take(most) {
            let heights = tones.overtones(pitch);
            heard.push((heights.map(|h| h / heights[0]), strength));
        }
    }
    let low = 0.2 * heard.iter().map(|h| h.1).sum::<f64>();
    std::array::from_fn(|i| {
        heard.sort_by(|a, b| a.0[i].total_cmp(&b.0[i]));
        let mut below = 0.0;
        let share = heard.iter().find(|h| {
            below += h.1;
            below >= low
        });
        let share = share.map_or(SAW[i], |h| h.0[i]);
        if share < 0.4 * SAW[i] { share } else { share.max(SAW[i]) }
    })
}

/// Where something is struck, and how loud every pitch is around it.
struct Attacks {
    /// Seconds.
    at: Vec<f64>,
    /// The height of the spectrum at each pitch and at the overtones above it, look by look.
    bands: Vec<[f32; PITCHES + OVERTONES[2]]>,
    step: f64,
}

/// The first overtones, in semitones over the pitch.
const OVERTONES: [usize; 3] = [0, 12, 19];

impl Attacks {
    fn of(mono: &[f64], rate: f64) -> Self {
        let n = ((ATTACK_LOOK * rate) as usize).next_power_of_two();
        let hop = (ATTACK_STEP * rate) as usize;
        let step = hop as f64 / rate;
        let mut padded = vec![0.0; n / 2];
        padded.extend_from_slice(mono);
        padded.resize(mono.len() + n, 0.0);
        let bins: [usize; PITCHES + OVERTONES[2]] = std::array::from_fn(|i| {
            let hz = 440.0 * ((i as f64 + f64::from(LOW) - 69.0) / 12.0).exp2();
            ((hz * n as f64 / rate).round() as usize).clamp(1, n / 2 - 1)
        });
        // How much louder each pitch is than two looks ago, all taken together. Loudness counts by its
        // logarithm, so a soft note over a loud one shows too.
        let quiet = 0.01 * mono.iter().fold(0.0f64, |a, b| a.max(b.abs())) * n as f64 / 4.0;
        let mut bands: Vec<[f32; PITCHES + OVERTONES[2]]> = Vec::new();
        power_spectra(&padded, n, hop, |power| bands.push(std::array::from_fn(|i| power[bins[i]].sqrt() as f32)));
        let loud = |band: f32| (1.0 + f64::from(band) / quiet).ln();
        let rise: Vec<f64> = (0..bands.len())
            .map(|i| {
                bands[i].iter().zip(&bands[i.saturating_sub(2)]).map(|(b, a)| (loud(*b) - loud(*a)).max(0.0)).sum::<f64>()
                    / bins.len() as f64
            })
            .collect();
        Self { at: peaks(&rise).into_iter().map(|i| (i as f64 - 1.0).max(0.0) * step).collect(), bands, step }
    }

    /// The attack nearest to `at`, no further than `within` seconds from it.
    fn near(&self, at: f64, within: f64) -> Option<f64> {
        let i = self.at.partition_point(|&a| a < at);
        let around = self.at[i.saturating_sub(1)..(i + 1).min(self.at.len())].iter().copied();
        around.filter(|a| (a - at).abs() <= within).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
    }

    /// Whether the pitch is struck again at `at`: it and its overtones all get louder there.
    fn strikes(&self, p: usize, at: f64) -> bool {
        let look = |t: f64| ((t / self.step).round().max(0.0) as usize).min(self.bands.len());
        let (from, mid, to) = (look(at - 0.035), look(at), look(at + 0.06));
        let height = |band: usize, looks: std::ops::Range<usize>| self.bands[looks].iter().map(move |b| f64::from(b[band]));
        let before = OVERTONES.map(|o| height(p + o, from..mid + 1).fold(f64::MAX, f64::min));
        let after = OVERTONES.map(|o| height(p + o, mid..to).fold(0.0, f64::max));
        let loudest = after.iter().fold(0.0f64, |a, &b| a.max(b));
        loudest > 0.0 && before.iter().zip(&after).all(|(b, a)| *a < 0.1 * loudest || *a > 1.4 * b)
    }
}

/// The looks where `rise` peaks well above what is around it.
fn peaks(rise: &[f64]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for i in 0..rise.len() {
        let around = |r: usize| &rise[i.saturating_sub(r)..(i + r + 1).min(rise.len())];
        if around(6).iter().any(|&v| v > rise[i]) || out.last().is_some_and(|&l| i - l < 7) {
            continue;
        }
        let wide = around(40);
        let mean = wide.iter().sum::<f64>() / wide.len() as f64;
        if rise[i] > 1.6 * mean + 0.01 {
            out.push(i);
        }
    }
    out
}

/// The notes of one pitch: from where it sets in to where it is gone, cut where it is struck again.
fn follow(sounding: &Sounding, attacks: &Attacks, p: usize, top: f64, found: &mut Vec<HeardNote>) {
    let on = SETS_IN * top;
    let looks = sounding.looks.len();
    let mut i = 0;
    while i + 1 < looks {
        if sounding.at(i, p) < on || sounding.at(i + 1, p) < on {
            i += 1;
            continue;
        }
        // One look without the pitch is a gap in the hearing, not in the note.
        let (from, mut peak, mut to) = (i, 0.0f64, i);
        while i < looks && i <= to + 2 {
            let s = sounding.at(i, p);
            peak = peak.max(s);
            if s > (GONE * peak).max(0.5 * on) {
                to = i;
            }
            i += 1;
        }
        // Each look sees a note a little before it starts and after it ends: by half its height the
        // middle of the look is there.
        let crossing = |a: usize, b: usize, half: f64| {
            let (sa, sb) = (sounding.at(a, p), sounding.at(b, p));
            sounding.step * if sa == sb { a as f64 } else { a as f64 + (half - sa) / (sb - sa) * (b as f64 - a as f64) }
        };
        let early = (from..(from + 8).min(to + 1)).map(|k| sounding.at(k, p)).fold(0.0, f64::max);
        let rise = (from..=to).find(|&k| sounding.at(k, p) >= 0.5 * early).unwrap_or(from);
        let start = if rise == 0 { 0.0 } else { crossing(rise - 1, rise, 0.5 * early) };
        let start = attacks.near(start, 0.05).unwrap_or(start);
        let late = (to.saturating_sub(5).max(from)..=to).map(|k| sounding.at(k, p)).fold(0.0, f64::max);
        let fall = (from..=to).rev().find(|&k| sounding.at(k, p) >= 0.5 * late).unwrap_or(to);
        let end = if fall + 1 < looks { crossing(fall, fall + 1, 0.5 * late) } else { fall as f64 * sounding.step };
        let mut cuts = vec![start];
        cuts.extend(attacks.at.iter().copied().filter(|&a| a > start + SHORTEST && a < end - SHORTEST && attacks.strikes(p, a)));
        cuts.push(end);
        for w in cuts.windows(2) {
            let look = |t: f64| ((t / sounding.step) as usize).min(looks - 1);
            let level = (look(w[0])..=look((w[0] + 0.2).min(w[1]))).map(|k| sounding.at(k, p)).fold(0.0, f64::max);
            found.push(HeardNote { pitch: LOW + p as u8, start: w[0], end: w[1], level: level / top });
        }
    }
}

/// A voice or a bent string wavers over the edge between two semitones: a scrap of the neighbour
/// belongs to the note it touches, unless it was struck for itself.
fn join_wobbles(found: &mut Vec<HeardNote>, attacks: &Attacks) {
    let mut i = 0;
    while i < found.len() {
        let n = found[i];
        let touches = |m: &HeardNote| m.pitch.abs_diff(n.pitch) == 1 && m.start < n.end + 0.03 && m.end > n.start - 0.03;
        let host = found.iter().position(|m| touches(m) && m.end - m.start > n.end - n.start);
        match host {
            Some(host) if scrap(&n) && (n.level < 0.5 * found[host].level || attacks.near(n.start, 0.02).is_none()) => {
                found[host].end = found[host].end.max(n.end);
                found.remove(i);
            }
            _ => i += 1,
        }
    }
}

fn scrap(n: &HeardNote) -> bool {
    n.end - n.start < 0.12
}

/// What sounds together with a much stronger note and sits on one of its overtones is that
/// overtone; so is a scrap where the note itself is lost for a moment, as when it is struck again.
fn drop_overtones(found: &mut Vec<HeardNote>) {
    let all = found.clone();
    found.retain(|n| {
        !all.iter().any(|m| {
            matches!(n.pitch.saturating_sub(m.pitch), 12 | 19 | 24 | 28 | 31 | 34 | 36)
                && n.start > m.start - 0.03
                && (n.start < m.end && n.level < 0.35 * m.level || scrap(n) && n.start < m.end + 0.03 && n.level < 0.7 * m.level)
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const RATE: f64 = 44100.0;

    /// Plucked notes: (start, end, pitch, loudness), each overtone dying faster than the one below.
    fn plucked(notes: &[(f64, f64, u8, f64)]) -> Vec<f64> {
        let mut mono = vec![0.0; (4.5 * RATE) as usize];
        for &(start, end, pitch, loud) in notes {
            let hz = 440.0 * ((f64::from(pitch) - 69.0) / 12.0).exp2();
            let from = (start * RATE) as usize;
            for (i, out) in mono[from..(((end + 0.1) * RATE) as usize)].iter_mut().enumerate() {
                let t = i as f64 / RATE;
                let gate = (t / 0.004).min(1.0) * (-(t - (end - start)).max(0.0) * 40.0).exp();
                let tone = |h: i32| (TAU * hz * f64::from(h) * t).sin() * (-t * (1.5 + 0.8 * f64::from(h))).exp() / f64::from(h).powf(1.4);
                *out += 0.1 * loud * gate * (1..=12).map(tone).sum::<f64>();
            }
        }
        mono
    }

    fn assert_heard(played: &[(f64, f64, u8, f64)]) {
        let heard = notes(&plucked(played), RATE);
        let mut played = played.to_vec();
        played.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        assert_eq!(heard.iter().map(|n| n.pitch).collect::<Vec<_>>(), played.iter().map(|n| n.2).collect::<Vec<_>>(), "{heard:?}");
        for (h, p) in heard.iter().zip(&played) {
            assert!((h.start - p.0).abs() < 0.03 && (h.end - p.1).abs() < 0.15, "{h:?} for {p:?}");
        }
    }

    #[test]
    fn a_melody_with_a_repeated_note_is_heard_note_by_note() {
        let pitches = [60, 62, 64, 67, 67, 67, 72, 48, 55, 43];
        let played: Vec<_> = pitches.iter().enumerate().map(|(i, &p)| (0.1 + 0.4 * i as f64, 0.45 + 0.4 * i as f64, p, 0.8)).collect();
        assert_heard(&played);
    }

    #[test]
    fn chords_over_a_bass_are_heard_whole() {
        let mut played = Vec::new();
        for (bar, chord) in [[48, 64, 67, 71], [45, 60, 64, 67], [41, 57, 60, 64], [43, 59, 62, 65]].iter().enumerate() {
            played.extend(chord.iter().map(|&p| (0.1 + bar as f64, 1.0 + bar as f64, p, 0.8)));
        }
        assert_heard(&played);
    }

    #[test]
    fn silence_and_noise_have_no_notes() {
        assert!(notes(&vec![0.0; RATE as usize], RATE).is_empty());
        assert!(notes(&[], RATE).is_empty());
        let mut seed = 1u32;
        let snare = |i: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (f64::from(seed) / f64::from(u32::MAX) - 0.5) * (-(i as f64 / RATE % 0.5) * 12.0).exp()
        };
        assert!(notes(&(0..2 * RATE as usize).map(snare).collect::<Vec<_>>(), RATE).is_empty());
    }
}
