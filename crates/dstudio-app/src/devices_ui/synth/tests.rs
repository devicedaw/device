//! Tests of the Synth panel.

use super::edits::{idle_fx_param, map_add, map_clear, route_add};
use super::pictures::{FILTER_MOD_FREQS, dashed, filter_db, filter_mod_display, label_w, lfo_value, osc_sample};
use super::*;

fn defaults() -> Vec<f32> {
    SYNTH_V2.params.iter().map(|p| p.default).collect()
}

fn ctx(v: &[f32]) -> Ctx<'_> {
    Ctx { v, routes: routes(v), maps: mappings(v), fx: fx_types(v), accent: rgb(0x439b94), lit: 0, live: LiveMod::default() }
}

#[test]
fn every_page_lays_out_inside_the_card() {
    let mut v = defaults();
    for ty in 0..sv::FX_TYPES.len() {
        v[ix("fx1_type")] = ty as f32;
        for p in 0..PAGES.len() {
            let g = layout(&ctx(&v), p, 1, 0);
            for k in &g.knobs {
                assert!(k.x > 107.0 && k.x < 740.0 && k.y > 30.0 && k.y < 250.0, "page {p} type {ty}: knob {} at {} {}", k.idx, k.x, k.y);
            }
            for pl in &g.pills {
                assert!(pl.x + pl.w < 742.0, "page {p} type {ty}: pill {} ends at {}", pl.value, pl.x + pl.w);
            }
            for s in &g.segs {
                assert!(s.x + s.w < 742.0, "page {p}: switch ends at {}", s.x + s.w);
            }
            if p != page::MODULATION && p != page::MACROS {
                assert!(!g.knobs.is_empty() && !g.scopes.is_empty(), "page {p} type {ty} is empty");
            }
        }
    }
}

#[test]
fn pictures_are_finite_for_every_choice() {
    let mut v = defaults();
    for ty in 0..sv::FX_TYPES.len() {
        for slot in 1..=4 {
            v[ix(&sv::fx_param(slot, "type"))] = ty as f32;
            v[ix(&sv::fx_param(slot, "on"))] = 1.0;
        }
        for (i, p) in SYNTH_V2.params.iter().enumerate() {
            if p.is_discrete() && !p.id.starts_with("map") && !p.id.starts_with("mod") {
                v[i] = p.max;
            }
        }
        for p in 0..PAGES.len() {
            let (d, labels) = displays(&v, 120.0, p, 1);
            for (k, x) in d.iter().enumerate() {
                for s in [&x.line, &x.fill, &x.ghost, &x.dots, &x.grid] {
                    assert!(!s.contains("NaN") && !s.contains("inf"), "slot {k} type {ty}: {}", &s[..s.len().min(80)]);
                }
            }
            assert!(labels.iter().all(|l| l.x.is_finite() && l.y.is_finite()));
        }
    }
}

/// Filter envelope picture settings that used to crowd its labels: fast and slow attacks,
/// low and high cutoffs, positive and negative envelope amounts.
fn filter_mod_cases() -> Vec<Vec<f32>> {
    let mut out = Vec::new();
    for cutoff in [20.0, 150.0, 1000.0, 6000.0, 20_000.0] {
        for amt in [-1.0, 0.25, 1.0] {
            for attack in [pdef(ix("env2_attack")).min, 0.3] {
                for kt in [0.0, defaults()[ix("key_track")]] {
                    let mut v = defaults();
                    v[ix("cutoff")] = cutoff;
                    v[ix("filter_env")] = amt;
                    v[ix("env2_attack")] = attack;
                    v[ix("key_track")] = kt;
                    out.push(v);
                }
            }
        }
    }
    out
}

#[test]
fn filter_envelope_frequency_labels_stay_clear() {
    let bx = |l: &SynthLabel| (l.x, l.y, l.x + label_w(&l.text), l.y + 13.0);
    let is_freq = |l: &SynthLabel| FILTER_MOD_FREQS.iter().any(|&(_, t)| t == l.text.as_str());
    for v in filter_mod_cases() {
        let mut labels = Vec::new();
        filter_mod_display(&v, &mut labels);
        let hz: Vec<_> = labels.iter().filter(|l| is_freq(l)).collect();
        assert!(hz.len() >= 3, "cutoff {}: only {} frequency labels", v[ix("cutoff")], hz.len());
        for h in &hz {
            let (hx0, hy0, hx1, hy1) = bx(h);
            assert!(hy0 >= 0.0 && hy1 <= DISP_H - 14.0, "{} sits outside the plot at {hx0} {hy0}", h.text);
            for o in labels.iter().filter(|o| o.text != h.text) {
                let (ox0, oy0, ox1, oy1) = bx(o);
                let overlap = hx0 < ox1 && ox0 < hx1 && hy0 < oy1 && oy0 < hy1;
                assert!(!overlap, "cutoff {} amount {}: {} overlaps {}", v[ix("cutoff")], v[ix("filter_env")], h.text, o.text);
            }
        }
    }
}

#[test]
fn filter_envelope_note_labels_stay_in_the_plot() {
    let mut cases = filter_mod_cases();
    // Flat curves at the very top: both labels would clamp onto the same spot.
    let mut flat = defaults();
    flat[ix("cutoff")] = 20_000.0;
    flat[ix("filter_env")] = 0.0;
    flat[ix("key_track")] = 0.0;
    cases.push(flat);
    for v in cases {
        let mut labels = Vec::new();
        filter_mod_display(&v, &mut labels);
        let case = format!("cutoff {} amount {} key track {}", v[ix("cutoff")], v[ix("filter_env")], v[ix("key_track")]);
        let at = |t: &str| labels.iter().find(|l| l.text == t).unwrap().y;
        for n in ["C6", "C2"] {
            assert!(at(n) >= 0.0 && at(n) + 13.0 <= DISP_H - 14.0, "{case}: {n} at y {}", at(n));
        }
        assert!(at("C2") >= at("C6") + 13.0, "{case}: C2 at {} overlaps C6 at {}", at("C2"), at("C6"));
    }
}

/// Top and bottom y of a path's points.
fn y_range(d: &str) -> (f32, f32) {
    let nums: Vec<f32> = d.split(|c: char| c.is_ascii_alphabetic() || c == ' ').filter_map(|n| n.parse().ok()).collect();
    nums.chunks(2).map(|p| p[1]).fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)))
}

#[test]
fn filter_envelope_band_runs_from_cutoff_to_peak() {
    for v in filter_mod_cases() {
        let mut labels = Vec::new();
        let d = filter_mod_display(&v, &mut labels);
        let (band_top, band_bot) = y_range(&d.fill);
        let (cut, _) = y_range(&d.marks);
        // The dot's path starts at its left edge, level with its centre.
        let peak: f32 = d.dots.trim_start_matches('M').split(' ').nth(1).unwrap().parse().unwrap();
        let (hi, lo) = (cut.min(peak), cut.max(peak));
        assert!((band_top - hi).abs() < 0.05 && (band_bot - lo).abs() < 0.05, "band {band_top}..{band_bot}, cutoff {cut}, peak {peak}");
    }
}

#[test]
fn filter_envelope_outer_notes_are_dashed() {
    let d = filter_mod_display(&defaults(), &mut Vec::new());
    // Two solid 201-point curves plus many short dashes.
    assert!(d.ghost.matches('M').count() > 40, "expected dashed C2 / C6 curves");
    assert_eq!(dashed(&[(0.0, 0.0), (11.0, 0.0)], 3.0, 2.5), "M0.00 0.00 L3.00 0.00 M5.50 0.00 L8.50 0.00 ");
}

#[test]
fn filter_envelope_time_axis_reads_in_seconds() {
    let mut labels = Vec::new();
    filter_mod_display(&defaults(), &mut labels);
    let ticks: Vec<_> = labels.iter().filter(|l| l.y > DISP_H - 20.0).map(|l| l.text.to_string()).collect();
    assert_eq!(ticks, ["0", "0.5 s", "1 s", "1.5 s"]);
}

#[test]
fn filter_envelope_time_axis_matches_the_curve() {
    for v in filter_mod_cases() {
        let mut labels = Vec::new();
        let d = filter_mod_display(&v, &mut labels);
        let first_x: f32 = d.line.trim_start_matches('M').split(' ').next().unwrap().parse().unwrap();
        let zero = labels.iter().find(|l| l.text == "0").expect("a 0 s tick");
        assert!((zero.x - first_x).abs() < 0.01, "0 s tick at {} but the curve starts at {first_x}", zero.x);
    }
}

#[test]
fn default_routes_and_limits() {
    let v = defaults();
    let rs = routes(&v);
    assert_eq!(rs.len(), 3, "three default routes");
    assert_eq!((rs[0].1, rs[0].2), (sv::source::LFO1, 4));
    // LFO 1 already moves Osc 1 Shape.
    assert!(route_add(&v, sv::source::LFO1, 4).is_err());
    let mut w = v.clone();
    for (i, x) in route_add(&w, sv::source::ENV2, 4).unwrap() {
        w[i] = x;
    }
    for (i, x) in route_add(&w, sv::source::KEY, 4).unwrap() {
        w[i] = x;
    }
    assert_eq!(route_add(&w, sv::source::RANDOM, 4), Err("A Synth knob takes at most 3 modulation sources"));
    let cut = ix("cutoff");
    let mut m = v.clone();
    for (i, x) in map_add(&m, 2, cut).unwrap() {
        m[i] = x;
    }
    let maps = mappings(&m);
    assert_eq!(maps.len(), 1);
    assert_eq!((maps[0].1, maps[0].2), (2, cut));
    assert!((maps[0].4 - maps[0].3 - 0.25).abs() < 1e-6 || (maps[0].3 - maps[0].4 - 0.25).abs() < 1e-6);
    assert!(map_add(&m, 3, cut).is_err(), "one macro per knob");
    for (i, x) in map_clear(maps[0].0) {
        m[i] = x;
    }
    assert!(mappings(&m).is_empty());
    let sub = ix("sub_shape");
    for (i, x) in map_add(&m, 1, sub).unwrap() {
        m[i] = x;
    }
    assert_eq!(mappings(&m)[0].2, sub, "late parameters map through the late list");
}

#[test]
fn modulated_knobs_get_rings_and_dots() {
    let v = defaults();
    let g = layout(&ctx(&v), page::OSC, 1, 0);
    let shape = g.knobs.iter().find(|k| k.idx as usize == ix("osc1_shape")).unwrap();
    assert_eq!(slint::Model::row_count(&shape.dots), 1);
    let fine = g.knobs.iter().find(|k| k.idx as usize == ix("osc1_fine")).unwrap();
    assert_eq!(slint::Model::row_count(&fine.arcs), 0);
}

/// cargo test -p dstudio-app --release bench_synth_panel -- --ignored --nocapture
#[test]
#[ignore]
fn bench_synth_panel() {
    let v = defaults();
    let n = 300;
    for (p, page) in PAGES.iter().enumerate() {
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(displays(&v, 120.0, p, 1));
        }
        let pics = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(layout(&ctx(&v), p, 1, 0));
        }
        println!("{:<12} pictures {pics:8.1} us  layout {:6.1} us", page, t0.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
}

#[test]
fn idle_effect_settings() {
    assert!(idle_fx_param("fx1_chorus_rate", [0, 3, 7, 8]));
    assert!(!idle_fx_param("fx2_chorus_rate", [0, 3, 7, 8]));
    assert!(!idle_fx_param("fx1_mix", [0, 3, 7, 8]));
    assert!(!idle_fx_param("cutoff", [0; 4]));
}

#[test]
fn filter_response_shape() {
    let lp = |f| filter_db(1, 1000.0, 0.0, 10.0, f);
    assert!(lp(50.0).abs() < 0.5 && lp(10_000.0) < -35.0);
    let hp = |f| filter_db(3, 1000.0, 0.0, 10.0, f);
    assert!(hp(50.0) < -45.0 && hp(10_000.0).abs() < 0.5);
    assert!(filter_db(0, 1000.0, 0.9, 10.0, 1000.0) > 6.0, "ladder resonance peak");
    assert!(filter_db(0, 1000.0, 0.0, 10.0, 10_000.0) < -70.0, "24 dB per octave");
}

#[test]
fn oscillator_shapes_stay_in_range() {
    for w in 0..6 {
        for s in [0.0, 0.5, 1.0] {
            for i in 0..200 {
                let x = osc_sample(w, s, i as f32 / 200.0, 0.0);
                // A full-shape Square keeps its DC offset removed, so it reaches 1.9; the
                // picture clips at 1.2.
                assert!((-1.95..=1.95).contains(&x), "wave {w} shape {s}: {x}");
            }
        }
    }
    for shape in 0..7 {
        for i in 0..100 {
            assert!(lfo_value(shape, i as f32 / 25.0).abs() <= 1.0001);
        }
    }
}
