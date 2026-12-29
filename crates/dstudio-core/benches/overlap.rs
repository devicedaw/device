//! What a dropped clip costs in a large song: `overlap::over` tries the edit on a copy of the
//! project to see what the clip covers. Runs once, when the mouse is let go. Prints medians; no
//! thresholds.
//!
//!   cargo bench -p dstudio-core --bench overlap

use dstudio_core::*;
use std::hint::black_box;
use std::time::Instant;

/// `tracks` instrument tracks of `clips` one-bar clips, back to back, of `notes` notes each.
fn song(tracks: u64, clips: u64, notes: u32) -> Project {
    let bar = 4 * PPQ;
    let mut p = Project::empty("Song");
    for t in 0..tracks {
        let mut track = Track::new(TrackId(1 + t), TrackKind::Instrument, "Keys", ColorIndex::FIRST);
        track.midi_clips = (0..clips)
            .map(|c| MidiClip {
                id: ClipId(1000 + t * clips + c),
                notes: (0..notes)
                    .map(|n| Note {
                        id: n + 1,
                        pitch: 48 + (n % 24) as u8,
                        start: n as Ticks * bar / notes as Ticks,
                        length: PPQ / 4,
                        velocity: 100,
                        muted: false,
                    })
                    .collect(),
                ..MidiClip::empty(c as Ticks * bar, bar)
            })
            .collect();
        p.tracks.push(track);
    }
    p
}

fn main() {
    println!("{:<44} {:>10} {:>12}", "overlap::over, one clip onto two others", "notes", "median us");
    for (tracks, clips, notes) in [(8, 32, 16), (32, 64, 32), (64, 128, 64)] {
        let p = song(tracks, clips, notes);
        let edit = Command::MoveMidiClip { clip: ClipId(1000), track: TrackId(1), start: 10 * PPQ };
        let mut times: Vec<f64> = (0..51)
            .map(|_| {
                let edit = edit.clone();
                let from = Instant::now();
                black_box(overlap::over(black_box(&p), edit));
                from.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        times.sort_by(f64::total_cmp);
        let name = format!("{tracks} tracks x {clips} clips x {notes} notes");
        println!("{name:<44} {:>10} {:>12.0}", tracks * clips * notes as u64, times[times.len() / 2]);
    }
}
