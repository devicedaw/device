//! Value mappings (sliders, faders, meters), dB, pan and width text, track colours and the row-wise
//! model update the panels share. Nothing here uses another app module; `controller` re-exports all of
//! it but `rgb`, which `timeline` does.

use dstudio_core::{ColorIndex, Project, db_to_gain, gain_to_db};
use slint::{Model, VecModel};

/// Track/header volume slider position (0..1) for a linear gain. 0 dB sits at
/// 0.85 of the travel, +6 dB at 1.
/// Track-header and header volume sliders: (dB, fraction of travel), piecewise linear between
/// the points.
const SLIDER_SCALE: [(f32, f32); 6] = [(-60.0, 0.0), (-48.0, 0.045), (-36.0, 0.11), (-24.0, 0.22), (-12.0, 0.4), (6.0, 1.0)];
pub fn slider_from_gain(g: f32) -> f32 {
    if g <= 0.0 {
        return 0.0;
    }
    let db = gain_to_db(g);
    if db >= 6.0 {
        return 1.0;
    }
    if db <= -60.0 {
        return 0.0;
    }
    let k = SLIDER_SCALE.iter().position(|&(d, _)| db <= d).unwrap_or(SLIDER_SCALE.len() - 1).max(1);
    let ((d0, p0), (d1, p1)) = (SLIDER_SCALE[k - 1], SLIDER_SCALE[k]);
    p0 + (p1 - p0) * (db - d0) / (d1 - d0)
}
pub fn gain_from_slider(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    if p <= 0.0 {
        return 0.0;
    }
    let k = SLIDER_SCALE.iter().position(|&(_, q)| p <= q).unwrap_or(SLIDER_SCALE.len() - 1).max(1);
    let ((d0, p0), (d1, p1)) = (SLIDER_SCALE[k - 1], SLIDER_SCALE[k]);
    db_to_gain(d0 + (d1 - d0) * (p - p0) / (p1 - p0))
}

/// Track-header meter length: linear in dB from -50 dB (empty) to 0 dB (full).
pub fn header_meter(g: f32) -> f32 {
    if g <= 0.0 { 0.0 } else { ((gain_to_db(g) + 50.0) / 50.0).clamp(0.0, 1.0) }
}

/// Fader/meter taper of the mixer strips and the track inspector: (dB, fraction of travel from
/// the top). Piecewise linear in dB between the breakpoints:
/// +6 dB at the top, 0 dB at 20 %, -12 dB at
/// 60 %, then -24 / -36 / -48 dB at 78 / 89 / 95.5 %, and -60 dB (shown as −∞) at the bottom.
const FADER_SCALE: [(f32, f32); 6] = [(6.0, 0.0), (-12.0, 0.6), (-24.0, 0.78), (-36.0, 0.89), (-48.0, 0.955), (-60.0, 1.0)];
pub fn fader_from_db(db: f32) -> f32 {
    if !db.is_finite() || db <= -60.0 {
        return 1.0;
    }
    if db >= 6.0 {
        return 0.0;
    }
    for w in FADER_SCALE.windows(2) {
        let ((d0, f0), (d1, f1)) = (w[0], w[1]);
        if db <= d0 && db >= d1 {
            return f0 + (f1 - f0) * (d0 - db) / (d0 - d1);
        }
    }
    1.0
}
pub fn db_from_fader(f: f32) -> f32 {
    let f = f.clamp(0.0, 1.0);
    if f >= 0.999 {
        return f32::NEG_INFINITY;
    }
    for w in FADER_SCALE.windows(2) {
        let ((d0, f0), (d1, f1)) = (w[0], w[1]);
        if f >= f0 && f <= f1 {
            return d0 + (d1 - d0) * (f - f0) / (f1 - f0);
        }
    }
    f32::NEG_INFINITY
}

pub fn fmt_db(db: f32) -> String {
    if !db.is_finite() || db < -99.0 { "−∞".into() } else { format!("{db:.2}").replace('-', "−") }
}

/// A typed level: "-6", "−6.5 dB", "+3", or "-inf" and "−∞" for silence.
pub fn parse_db_text(s: &str) -> Option<f32> {
    let t = s.trim().to_lowercase().replace('−', "-");
    match t.strip_suffix("db").unwrap_or(&t).trim_end() {
        "-∞" | "-inf" => Some(f32::NEG_INFINITY),
        n => n.parse::<f32>().ok().filter(|v| v.is_finite()),
    }
}

/// Track-header pan entry: "C", "<n>L", "<n>R" (n 0..100) or a number -100..100.
pub fn parse_pan_text(s: &str) -> Option<f32> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("c") {
        return Some(0.0);
    }
    let lower = t.to_ascii_lowercase();
    for (suffix, sign) in [("l", -1.0f32), ("r", 1.0)] {
        if let Some(n) = lower.strip_suffix(suffix).map(str::trim_end).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
            return n.parse::<f32>().ok().map(|v| sign * v.min(100.0) / 100.0);
        }
    }
    t.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| (v / 100.0).clamp(-1.0, 1.0))
}

/// Channel-strip trim: "0.0 dB", "+3.5 dB", "−6.0 dB".
pub(crate) fn fmt_trim(db: f32) -> String {
    let v = (db * 10.0).round() / 10.0;
    if v == 0.0 {
        "0.0 dB".into()
    } else if v < 0.0 {
        format!("−{:.1} dB", -v)
    } else {
        format!("+{v:.1} dB")
    }
}

/// Channel-strip width as a percentage: "100%".
pub(crate) fn fmt_width(w: f32) -> String {
    format!("{:.0}%", w * 100.0)
}

pub(crate) fn fmt_pan(p: f32) -> String {
    let v = (p * 100.0).round() as i32;
    match v {
        0 => "C".into(),
        v if v < 0 => format!("{}L", -v),
        v => format!("{v}R"),
    }
}

/// The 13 track colours as shown on screen: the palette after the track tint
/// (saturation ×1.64 about Rec. 709 luma, then 10 % toward white) in display-P3 values
///. Rotated so that index 0 and 1 are the
/// blue and purple of older projects; the order is the colour cycle.
/// Track colours by saved index. 0..=12 are the first 13 colours, unchanged so saved projects
/// keep their look; 13.. were added with the inline colour grid (roadmap G5).
const TRACK_PALETTE: [u32; 43] = [
    0x72b5d7, 0x8092eb, 0x9b88f6, 0xc770f7, 0xec5c9f, 0xde7e36, 0x56b5ab, 0xec6e45, 0xe3aa4b, 0xc3cc47, 0xa9de4d, 0x78ea8e, 0x67c9c0,
    0xead863, 0xf5f18f, 0xede3b9, 0xd7cdb9, 0xcab7ac, 0xdbab40, 0x8ef168, 0xc2f8a6, 0xddddc7, 0xbfc99e, 0x54a73e, 0x5cc146, 0x67d760,
    0x98fcbe, 0xc0f6e1, 0xd1ecec, 0xc4d6cc, 0x97c3a4, 0x4b9e94, 0xc2a5f2, 0xd0bdde, 0xaeb8ce, 0x9653f6, 0xdf9df2, 0xe9c3e3, 0xd1b5d5,
    0xef8f82, 0xf8d49f, 0xeedbd0, 0xd9bdc8,
];

/// The colour grid at the bottom of the track menu, in reading order (14 a row): palette indexes.
pub const TRACK_COLOR_GRID: [u8; 43] = [
    7, 8, 13, 14, 15, 16, 17, 5, 18, 9, 10, 19, 20, 21, //
    22, 23, 24, 25, 11, 26, 27, 28, 29, 30, 31, 6, 12, 0, //
    1, 2, 32, 33, 34, 35, 3, 36, 37, 38, 4, 39, 40, 41, //
    42,
];

/// Colours new tracks cycle through: the first 13, as before the grid.
pub(crate) const TRACK_CYCLE: usize = 13;

/// Number of track colours.
pub fn track_palette_len() -> usize {
    TRACK_PALETTE.len()
}

pub fn rgb(hex: u32) -> [f32; 3] {
    [((hex >> 16) & 0xff) as f32 / 255.0, ((hex >> 8) & 0xff) as f32 / 255.0, (hex & 0xff) as f32 / 255.0]
}

pub fn track_color(c: ColorIndex) -> [f32; 3] {
    if c == ColorIndex::MASTER {
        return [1.0; 3];
    }
    rgb(TRACK_PALETTE[c.0 as usize % TRACK_PALETTE.len()])
}

/// Colour for a new track: the first palette entry after the last track's colour that no track
/// uses yet, else the least-used one. The first track is teal.
pub fn next_track_color(p: &Project) -> ColorIndex {
    let n = TRACK_CYCLE;
    let Some(last) = p.tracks.last() else { return ColorIndex::FIRST };
    let start = last.color.0 as usize % n;
    let used = |c: usize| p.tracks.iter().filter(|t| t.color.0 as usize % n == c).count();
    (1..=n)
        .map(|k| (start + k) % n)
        .find(|&c| used(c) == 0)
        .map_or_else(|| ColorIndex((0..n).min_by_key(|&c| used(c)).unwrap_or(0) as u8), |c| ColorIndex(c as u8))
}

/// Card accent override for renders (`--card-accent RRGGBB`), e.g. white for effect cards
/// shown on the Master track.
pub static CARD_ACCENT: std::sync::OnceLock<[f32; 3]> = std::sync::OnceLock::new();

/// Accent of a device card on a track of colour `c`.
pub fn card_color(c: ColorIndex) -> slint::Color {
    slint_color(CARD_ACCENT.get().copied().unwrap_or_else(|| track_color(c)))
}

/// A clip while it is being recorded. Darker than `Tokens.record-red`: whole clips are drawn in it.
pub const RECORD_RED: [f32; 3] = [0xb6 as f32 / 255.0, 0x12 as f32 / 255.0, 0x01 as f32 / 255.0];

pub(crate) fn slint_color(c: [f32; 3]) -> slint::Color {
    slint::Color::from_rgb_f32(c[0], c[1], c[2])
}

/// Update a VecModel in place (row-wise) so Slint only re-renders changed rows.
pub(crate) fn sync_model<T: Clone + PartialEq + 'static>(m: &VecModel<T>, rows: Vec<T>) {
    if m.row_count() == rows.len() {
        for (i, r) in rows.into_iter().enumerate() {
            if m.row_data(i).as_ref() != Some(&r) {
                m.set_row_data(i, r);
            }
        }
    } else {
        m.set_vec(rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_levels() {
        for (text, db) in [("-6", -6.0), ("−6.50 dB", -6.5), ("+3 DB", 3.0), ("−∞", f32::NEG_INFINITY)] {
            assert_eq!(parse_db_text(text), Some(db), "{text}");
        }
        assert_eq!((parse_db_text("loud"), parse_db_text("")), (None, None));
    }

    #[test]
    fn slider_mapping_roundtrip() {
        for g in [0.0f32, 0.1, 0.5, 1.0, 1.5, 1.99] {
            let p = slider_from_gain(g);
            assert!((gain_from_slider(p) - g).abs() < 1e-3, "{g} -> {p}");
        }
        assert!((slider_from_gain(1.0) - 0.8).abs() < 1e-6);
    }

    #[test]
    fn pan_text_entry() {
        assert_eq!(parse_pan_text(" c "), Some(0.0));
        assert_eq!(parse_pan_text("30L"), Some(-0.3));
        assert_eq!(parse_pan_text("100 r"), Some(1.0));
        assert_eq!(parse_pan_text("250R"), Some(1.0));
        assert_eq!(parse_pan_text("-45"), Some(-0.45));
        assert_eq!(parse_pan_text("left"), None);
    }

    #[test]
    fn fader_mapping() {
        assert!((fader_from_db(0.0) - 0.2).abs() < 1e-4);
        assert!((fader_from_db(-24.0) - 0.78).abs() < 1e-4);
        assert!((db_from_fader(0.5) + 9.0).abs() < 1e-3);
        assert!((db_from_fader(fader_from_db(-30.0)) + 30.0).abs() < 1e-3);
        assert_eq!(fader_from_db(f32::NEG_INFINITY), 1.0);
        assert!(db_from_fader(1.0).is_infinite());
    }

    #[test]
    fn pan_text() {
        assert_eq!(fmt_pan(0.0), "C");
        assert_eq!(fmt_pan(-0.5), "50L");
        assert_eq!(fmt_pan(1.0), "100R");
    }
}
