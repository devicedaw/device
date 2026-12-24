//! Tests of the device windows.

use super::*;
use dstudio_core::Command;

#[test]
fn gutter_row_matches_the_window_kit() {
    // Auto Filter's control card: four clusters, 38 pt gutters, half at either end.
    let (xs, rules) = gutter(16.0, 928.0, &[194.0, 210.0, 320.0, 52.0]);
    assert!((xs[0] - 35.0).abs() < 0.5 && (xs[1] - 267.0).abs() < 0.5, "{xs:?}");
    assert!((rules[0] - 248.0).abs() < 1.0, "{rules:?}");
    // Character EQ's Tame section: 22 pt gutters.
    let (xs, _) = gutter(16.0, 928.0, &[324.0, 126.0, 412.0]);
    assert!((xs[0] - 27.0).abs() < 0.5 && (xs[2] - 521.0).abs() < 0.5, "{xs:?}");
}

#[test]
fn meter_ballistics_rise_hold_and_fall() {
    let mut m = Meters::new();
    m.push([1.0, 0.5, 0.0, 0.0], 0.05);
    assert!(m.level[0] > 0.9, "fast attack: {}", m.level[0]);
    assert_eq!(m.hold[0], 1.0);
    // Silence: the bar falls, the hold stays for 1.5 s, then decays.
    for _ in 0..10 {
        m.push([0.0; 4], 0.05);
    }
    assert!(m.level[0] < 0.05, "release: {}", m.level[0]);
    assert_eq!(m.hold[0], 1.0);
    for _ in 0..40 {
        m.push([0.0; 4], 0.05);
    }
    assert!(m.hold[0] < 1.0);
    // Overs light the clip strip briefly.
    m.push([0.0, 0.0, 1.2, 0.0], 0.01);
    assert!(m.since_clip[1] < Meters::CLIP_HOLD);
    assert!(m.since_clip[0] > Meters::CLIP_HOLD);
}

#[test]
fn meter_readouts() {
    assert_eq!(meter_text(0.0), "\u{2212}\u{221e} dB");
    assert_eq!(meter_text(1.0), "0.0 dB");
    assert_eq!(meter_text(0.5), "\u{2212}6.0 dB");
    assert!((meter_norm(1.0) - 1.0).abs() < 1e-6);
    assert_eq!(meter_norm(0.0), 0.0);
}

fn controller_with(id: &str) -> (Controller, DeviceId, &'static DeviceDef) {
    let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
    let mut c = Controller::new(engine, dstudio_core::Project::default());
    let def = dstudio_core::builtin::find(id).unwrap();
    let track = c.project().tracks[0].id;
    assert!(c.execute(Command::AddDevice { track, index: None, device: def.instantiate() }), "{id}");
    let did = c.project().tracks[0].devices.last().unwrap().id;
    (c, did, def)
}

fn view(c: &Controller, id: DeviceId, def: &'static DeviceDef) -> WinView {
    let d = c.project().device(id).unwrap().clone();
    c.window_view(&d, def, Color::from_rgb_u8(201, 214, 74)).unwrap()
}

fn knob_names(v: &WinView) -> Vec<String> {
    use slint::Model;
    v.knobs.iter().map(|k| k.label.to_string()).collect()
}

/// Every built-in audio effect opens an expanded window; instruments (Synth, Sampler, Drum
/// Rack, Pad Sampler), MIDI effects, the Envelope Follower and the Rack keep everything in
/// their card and have no window button.
#[test]
fn every_effect_has_a_window_and_no_instrument_does() {
    use dstudio_core::device::PluginKind;
    for def in dstudio_core::builtin::all() {
        match def.kind {
            PluginKind::Effect if def.id == "device-rack" || def.id == "envelope-follower" || def.is_note_effect() => {
                assert!(!has_window(def))
            }
            PluginKind::Effect => assert!(has_window(def), "{} has no window", def.id),
            PluginKind::Instrument => assert!(!has_window(def), "{} should have no window", def.id),
        }
    }
}

/// The three windowed devices lay every control inside the window, one control per
/// parameter, with the display and both meters.
#[test]
fn windows_place_every_control_inside_the_face() {
    use slint::Model;
    for id in ["auto-filter", "channeleq", "character-eq"] {
        let (c, did, def) = controller_with(id);
        assert!(has_window(def), "{id}");
        let v = view(&c, did, def);
        assert!(v.visible && v.w > 0.0 && v.h > 0.0, "{id}");
        assert_eq!(v.meters.row_count(), 2, "{id}: In and Out");
        let mut params = std::collections::HashSet::new();
        for k in v.knobs.iter() {
            assert!(k.x >= 0.0 && k.x <= v.w, "{id}: {} at {}", k.label, k.x);
            assert!(k.y > 0.0 && k.y < v.h, "{id}: {} at {}", k.label, k.y);
            assert!(params.insert(k.param), "{id}: {} shown twice", k.label);
        }
        assert!(v.knobs.row_count() >= 4, "{id}");
    }
    let (c, did, def) = controller_with("auto-filter");
    let names = knob_names(&view(&c, did, def));
    assert_eq!(names, ["Freq", "Reso", "Drive", "Env", "Attack", "Release", "LFO", "Rate", "Stereo", "Mix"]);
}

/// The modulation family: a plotted display with a drag zone, both meters, and one
/// control per parameter on a single card row.
#[test]
fn field_windows_show_the_plot_and_every_control() {
    use slint::Model;
    for id in ["tremolo", "autopanner", "chorus", "flanger", "phaser", "ring-mod", "character-mod"] {
        let (c, did, def) = controller_with(id);
        assert!(has_window(def), "{id}");
        let v = view(&c, did, def);
        assert!(v.visible && v.w > 0.0 && v.h > 0.0, "{id}");
        assert_eq!(v.meters.row_count(), 2, "{id}: In and Out");
        let mut params = std::collections::HashSet::new();
        for k in v.knobs.iter() {
            assert!(k.x >= 0.0 && k.x <= v.w && k.y > 0.0 && k.y < v.h, "{id}: {} outside", k.label);
            assert!(params.insert(k.param), "{id}: {} shown twice", k.label);
        }
    }
    let (c, did, def) = controller_with("flanger");
    assert_eq!(knob_names(&view(&c, did, def)), ["Rate", "Depth", "Feedback", "Width", "Mix", "Output"]);
    let (c, did, def) = controller_with("ring-mod");
    assert_eq!(knob_names(&view(&c, did, def)), ["Frequency", "Spread", "Bias", "Rectify", "Mix", "Output"]);
}

/// Pitch Shifter: the interval caption, the note readouts against A4, the axis, the
/// formant strip and legend over a card of every control; the Formant switch says Shift
/// or Keep.
#[test]
fn pitch_shifter_window_shows_the_interval_and_every_control() {
    use slint::Model;
    let (mut c, did, def) = controller_with("pitch-shifter");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(knob_names(&v), ["Semitones", "Cents", "Mix"]);
    let texts: Vec<String> = v.display.texts.iter().map(|t| t.text.to_string()).collect();
    for t in ["Interval", "Unison", "A4", "+24 st", "Formant", "Follows the shift", "Interval"] {
        assert!(texts.iter().any(|x| x == t), "missing {t}: {texts:?}");
    }
    assert!(v.pills.iter().any(|p| p.label == "Shift" && !p.active));
    c.execute(Command::SetDeviceParam { device: did, param: "semitones".into(), value: 7.0 });
    c.execute(Command::SetDeviceParam { device: did, param: "formant_preserve".into(), value: 1.0 });
    let v = view(&c, did, def);
    let texts: Vec<String> = v.display.texts.iter().map(|t| t.text.to_string()).collect();
    for t in ["Fifth up", "E5", "Out  659.3 Hz", "Held in place"] {
        assert!(texts.iter().any(|x| x == t), "missing {t}: {texts:?}");
    }
    assert!(v.pills.iter().any(|p| p.label == "Keep" && p.active));
}

/// Pitch Corrector: the cent rules labelled in the gutter over a card of every control.
#[test]
fn pitch_corrector_window_shows_the_trace_rules_and_every_control() {
    use slint::Model;
    let (c, did, def) = controller_with("pitch-corrector");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(knob_names(&v), ["Speed", "Retune Speed", "Humanize", "Mix"]);
    let texts: Vec<String> = v.display.texts.iter().map(|t| t.text.to_string()).collect();
    for t in ["+100", "+50", "0", "\u{2212}50", "\u{2212}100", "ct"] {
        assert!(texts.iter().any(|x| x == t), "missing {t}: {texts:?}");
    }
    for l in ["Manual", "Project", "Chromatic", "Major", "Minor"] {
        assert!(v.pills.iter().any(|p| p.label == l), "pill {l}");
    }
    assert!(v.display.visible && v.display.paths.row_count() >= 3);
}

/// Grains: the buffer with both readouts and its two axes; Cloud and Rhythm swap the
/// grain card's timing controls; Freeze and the mode sit in the header.
#[test]
fn grains_window_shows_the_buffer_and_both_cards() {
    use slint::Model;
    let (mut c, did, def) = controller_with("grains");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(
        knob_names(&v),
        [
            "Position", "Spray", "Drift", "Size", "Density", "Shape", "Pitch", "Spread", "Reverse", "Width", "Feedback", "Blur", "Tone",
            "Space", "Mix", "Output"
        ]
    );
    let grips: Vec<String> = v.display.grips.iter().map(|g| g.label.to_string()).collect();
    assert_eq!(grips, ["Position", "Spray"]);
    let texts: Vec<String> = v.display.texts.iter().map(|t| t.text.to_string()).collect();
    for t in ["Buffer", "+24", "\u{2212}24", "s", "st"] {
        assert!(texts.iter().any(|x| x == t), "missing {t}: {texts:?}");
    }
    for l in ["Cloud", "Rhythm", "Freeze"] {
        assert!(v.pills.iter().any(|p| p.label == l), "header {l}");
    }
    c.execute(Command::SetDeviceParam { device: did, param: "mode".into(), value: 1.0 });
    let v = view(&c, did, def);
    assert_eq!(
        knob_names(&v),
        [
            "Spray", "Drift", "Gate", "Chance", "Shape", "Pitch", "Spread", "Reverse", "Width", "Feedback", "Blur", "Tone", "Space", "Mix",
            "Output"
        ]
    );
    assert!(v.knobs.iter().any(|k| k.label == "Spread" && k.inert));
    for k in v.knobs.iter() {
        assert!(k.y > 0.0 && k.y < v.h, "{} outside", k.label);
    }
}

/// Cost of rebuilding a field window against its card, per device
/// (`cargo test -p dstudio-app --release bench_field_windows -- --ignored --nocapture`).
#[test]
#[ignore]
fn bench_field_windows() {
    let n = 500;
    for id in ["tremolo", "autopanner", "chorus", "flanger", "phaser", "ring-mod", "character-mod"] {
        let (c, did, def) = controller_with(id);
        let d = c.project().device(did).unwrap().clone();
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(c.builtin_card(&d, def));
        }
        let card = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(view(&c, did, def));
        }
        let win = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
        println!("{id:<11} card {card:7.1} us   window {win:7.1} us");
    }
}

/// The dynamics windows: the level display with its threshold grip, a transfer square,
/// every control once inside the face, and span pills that pick the history window.
#[test]
fn dynamics_windows_show_levels_and_every_control() {
    use slint::Model;
    for id in ["compressor", "limiter", "gate", "glue-compressor", "character-compressor"] {
        let (mut c, did, def) = controller_with(id);
        assert!(has_window(def), "{id}");
        let v = view(&c, did, def);
        assert!(v.display.visible && v.display.zones.row_count() == 1, "{id}: threshold drag");
        assert!(v.square.visible && v.square.paths.row_count() > 0, "{id}: transfer square");
        let mut params = std::collections::HashSet::new();
        for k in v.knobs.iter() {
            assert!(k.x >= 0.0 && k.x <= v.w && k.y > 0.0 && k.y < v.h, "{id}: {} outside", k.label);
            assert!(params.insert(k.param), "{id}: {} shown twice", k.label);
        }
        let lit = |c: &Controller| {
            view(c, did, def).pills.iter().filter(|p| p.param == ACT_SPAN && p.active).map(|p| p.label.to_string()).collect::<Vec<_>>()
        };
        c.win_action(did, ACT_SPAN, 0);
        assert_eq!(lit(&c), ["1s"], "{id}");
        c.win_action(did, ACT_SPAN, 2);
        assert_eq!(lit(&c), ["10s"], "{id}");
    }
}

/// Character Compressor: each model lays out its own main card (Opto's Comp / Limit
/// pills, Drive and Oversampling for the coloured models), and the Section pills switch
/// the rack card; every control sits once inside the face.
#[test]
fn character_compressor_window_follows_model_and_section() {
    use slint::Model;
    let (mut c, did, def) = controller_with("character-compressor");
    let model = def.index_of("model").unwrap() as i32;
    let check = |c: &Controller, what: &str| {
        let v = view(c, did, def);
        assert!((v.h / Z - 640.0).abs() < 0.5, "{what}: {}", v.h / Z);
        let mut params = std::collections::HashSet::new();
        for k in v.knobs.iter() {
            assert!(k.x >= 0.0 && k.x + 40.0 * Z <= v.w && k.y > 0.0 && k.y < v.h, "{what}: {} outside", k.label);
            assert!(params.insert(k.param), "{what}: {} shown twice", k.label);
        }
        for p in v.pills.iter() {
            assert!(p.x >= 0.0 && p.x + p.w <= v.w, "{what}: pill {} outside", p.label);
        }
        knob_names(&v)
    };
    assert_eq!(
        check(&c, "Clean"),
        ["Threshold", "Ratio", "Knee", "Attack", "Release", "Mix", "Makeup", "Hold", "Range", "Lookahead", "Stereo Link"]
    );
    c.win_choice(did, model, 1);
    assert!(check(&c, "Vari-Mu").contains(&"Drive".to_string()));
    c.win_choice(did, model, 4);
    let opto = check(&c, "Opto");
    assert!(!opto.contains(&"Ratio".to_string()) && !opto.contains(&"Hold".to_string()), "{opto:?}");
    assert!(view(&c, did, def).pills.iter().any(|p| p.label == "Limit"));
    c.win_action(did, ACT_SECTION, 1);
    assert!(check(&c, "Sidechain").contains(&"Bell Q".to_string()));
    c.win_action(did, ACT_SECTION, 2);
    let level = check(&c, "Level");
    assert!(level.contains(&"Weight".to_string()) && level.contains(&"Tilt".to_string()), "{level:?}");
    c.win_action(did, ACT_TAME_BAND, 3);
    check(&c, "Level band 4");
}

/// Mastering Limiter: the target picker moves the loudness lane's ladder, the caption
/// reads the short-term level of the output, and Reset starts the measurement again.
#[test]
fn mastering_limiter_measures_loudness_against_the_target() {
    use slint::Model;
    let (mut c, did, def) = controller_with("mastering-limiter");
    let texts = |c: &Controller| view(c, did, def).display.texts.iter().map(|t| t.text.to_string()).collect::<Vec<_>>();
    assert!(texts(&c).contains(&"\u{2212}14".to_string()), "{:?}", texts(&c));
    c.win_action(did, ACT_TARGET, 1);
    assert!(texts(&c).contains(&"\u{2212}23".to_string()));
    assert!(view(&c, did, def).pills.iter().any(|p| p.param == MENU_TARGET && p.label == "Broadcast"));
    // Four seconds at -14 dB out read as -14.0 short-term.
    let h: std::collections::VecDeque<_> = (0..240).map(|i| (i as f64 / 60.0, -10.0, -14.0, -2.0)).collect();
    c.devices.wins.history.insert(did, h);
    c.devices.wins.epoch = Some(Instant::now() - std::time::Duration::from_secs(4));
    assert!(texts(&c).iter().any(|t| t == "\u{2212}14.0 LUFS"), "{:?}", texts(&c));
    c.win_action(did, ACT_LOUD_RESET, 0);
    assert!(!texts(&c).iter().any(|t| t.ends_with("LUFS")));
    let ceiling = view(&c, did, def).display.grips.iter().next().unwrap();
    assert_eq!((ceiling.label.as_str(), ceiling.value.as_str()), ("Ceiling", "\u{2212}1.0 dBTP"));
}

/// Transient Shaper: the scope fills the display, one card holds every control but the
/// two times, which are the shape picture's handles (drag zones).
#[test]
fn transient_shaper_window_sets_times_from_the_picture() {
    use slint::Model;
    let (mut c, did, def) = controller_with("transient-shaper");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.h / Z - 440.0).abs() < 0.5 && (v.w / Z - 880.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(knob_names(&v), ["Attack", "Sustain", "Sense", "Mix", "Output"]);
    assert!(v.display.visible && v.display.paths.row_count() > 3);
    let zones: Vec<_> = v.square.zones.iter().collect();
    let idx = |id: &str| def.index_of(id).unwrap() as i32;
    assert_eq!(zones.len(), 2);
    assert_eq!((zones[0].param_x, zones[0].param_y), (idx("attack_time"), idx("attack")));
    assert_eq!((zones[1].param_x, zones[1].param_y), (idx("sustain_time"), idx("sustain")));
    for z in &zones {
        assert!(z.x + z.w / 2.0 >= 0.0 && z.x + z.w / 2.0 <= v.square.w && z.y + z.h / 2.0 <= v.square.h);
    }
    // Raising Attack lifts its handle.
    let y0 = zones[0].y;
    c.execute(Command::SetDeviceParam { device: did, param: "attack".into(), value: 80.0 });
    assert!(view(&c, did, def).square.zones.iter().next().unwrap().y < y0);
    c.win_action(did, ACT_HOLD, 0);
    assert!(view(&c, did, def).pills.iter().any(|p| p.param == ACT_HOLD && p.active));
}

/// Multiband Compressor: the band field's handles edit the selected band's thresholds
/// and the crossovers; the band picker switches the rack card to another band.
#[test]
fn multiband_window_edits_the_selected_band() {
    use slint::Model;
    let (mut c, did, def) = controller_with("multiband-compressor");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.h / Z - 640.0).abs() < 0.5 && (v.w / Z - WIN_W).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(
        knob_names(&v),
        [
            "Input",
            "Low Crossover",
            "High Crossover",
            "Depth",
            "Time",
            "Upward",
            "Downward",
            "Mix",
            "Output",
            "Band Input",
            "Threshold",
            "Ratio",
            "Up Threshold",
            "Up Ratio",
            "Attack",
            "Release",
            "Makeup"
        ]
    );
    let idx = |id: &str| def.index_of(id).unwrap() as i32;
    let zones: Vec<_> = v.display.zones.iter().collect();
    // Two threshold lines per band, then the two crossovers.
    assert_eq!(zones.len(), 8);
    assert_eq!(zones[0].param_y, idx("low_threshold"));
    assert_eq!(zones[5].param_y, idx("high_up_threshold"));
    assert_eq!((zones[6].param_x, zones[7].param_x), (idx("low_crossover"), idx("high_crossover")));
    assert!(v.square.visible && v.square.paths.row_count() > 0);
    assert!(v.knobs.iter().any(|k| k.param == idx("low_threshold")));
    // Picking Mid moves the rack to the mid band's parameters and lights its pills.
    c.win_action(did, ACT_MB_BAND, 1);
    let v = view(&c, did, def);
    assert!(v.pills.iter().any(|p| p.param == MENU_MB_BAND && p.label == "Mid"));
    assert!(v.knobs.iter().any(|k| k.param == idx("mid_up_ratio")) && !v.knobs.iter().any(|k| k.param == idx("low_threshold")));
    assert_eq!(v.display.grips.iter().filter(|g| g.hot).count(), 2);
    assert_eq!(c.win_mb_band_rows(did)[1].1, "\u{2713}");
    // A narrow low band (crossover at its floor) drops its handles.
    c.execute(Command::SetDeviceParam { device: did, param: "low_crossover".into(), value: 20.0 });
    assert_eq!(view(&c, did, def).display.zones.iter().count(), 6);
}

/// Delay: the field fills the display with a caption above it, the header carries the
/// latches, views and mode, and the rack follows the selected repeat-EQ band.
#[test]
fn delay_window_shows_the_field_and_the_selected_band() {
    use slint::Model;
    let (mut c, did, def) = controller_with("delay");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - WIN_W).abs() < 0.5 && (v.h / Z - 640.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert!(v.display.visible && v.display.pointer && v.display.paths.row_count() > 3);
    assert!(v.display.texts.iter().any(|t| t.text == "Echoes"));
    let idx = |id: &str| def.index_of(id).unwrap() as i32;
    for id in ["link", "sync", "dry", "mode"] {
        assert!(v.pills.iter().any(|p| p.param == idx(id)), "{id} in the header");
    }
    assert!(v.knobs.iter().any(|k| k.param == idx("eq2Freq")));
    // Picking the High Shelf band moves the rack and names it on the picker.
    c.win_action(did, ACT_DELAY_BAND, 4);
    let v = view(&c, did, def);
    assert!(v.knobs.iter().any(|k| k.param == idx("eq4Gain")) && !v.knobs.iter().any(|k| k.param == idx("eq2Gain")));
    assert!(v.pills.iter().any(|p| p.param == MENU_DELAY_BAND && p.label == "High Shelf"));
    assert_eq!(c.win_delay_band_rows(did)[4].1, "\u{2713}");
    // The EQ view retitles the display.
    c.win_action(did, ACT_VIEW, 1);
    let v = view(&c, did, def);
    assert!(v.display.texts.iter().any(|t| t.text == "Feedback Filter"));
    assert!(v.pills.iter().any(|p| p.param == ACT_VIEW && p.index == 1 && p.active));
    // Pointer events from the window hit-test the window's plot, not the card's well.
    let card = c.field_size(def);
    c.devices.panel.canvas.window = true;
    assert_eq!(c.field_size(def), plot_size(def).unwrap());
    assert!(c.field_size(def).0 > card.0);
}

/// Reverb: a 1200 pt window; the Filter range drags Low Cut and High Cut, and the shimmer
/// controls light only in Shimmer mode.
#[test]
fn reverb_window_drags_the_filter_range() {
    use slint::Model;
    let (mut c, did, def) = controller_with("reverb");
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(knob_names(&v), ["Decay", "Damping", "Size", "Pre-Delay", "Width", "Diffusion", "Mod", "Rate", "Shimmer", "Mix"]);
    let idx = |id: &str| def.index_of(id).unwrap() as i32;
    let zones: Vec<_> = v.square.zones.iter().collect();
    assert_eq!((zones[0].param_x, zones[1].param_x), (idx("lowcut2"), idx("highcut2")));
    assert!(zones[0].x < zones[1].x && !v.square.well);
    assert!(v.pills.iter().filter(|p| p.param == idx("shift1") || p.param == idx("shift2")).all(|p| p.inert));
    c.execute(Command::SetDeviceParam { device: did, param: "mode2".into(), value: dstudio_core::builtin::reverb::SHIMMER as f32 });
    let v = view(&c, did, def);
    assert!(v.pills.iter().filter(|p| p.param == idx("shift1")).all(|p| !p.inert));
    // Raising Low Cut moves its handle right.
    let x0 = zones[0].x;
    c.execute(Command::SetDeviceParam { device: did, param: "lowcut2".into(), value: 400.0 });
    assert!(view(&c, did, def).square.zones.iter().next().unwrap().x > x0);
}

/// Echo: the tape strip marks every playback head, Throw is a momentary pill, and the
/// Character latch swaps the rack between the tail filters and ducking and the character.
#[test]
fn echo_window_shows_the_tape_and_swaps_the_rack() {
    use slint::Model;
    let (mut c, did, def) = controller_with("echo");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - WIN_W).abs() < 0.5 && (v.h / Z - 760.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    let d = c.project().device(did).unwrap().clone();
    let heads = c.echo_picture(&d, def).heads.len();
    assert!(v.square.texts.iter().filter(|t| t.text.parse::<usize>().is_ok()).count() == heads && heads > 0);
    let idx = |id: &str| def.index_of(id).unwrap() as i32;
    assert!(v.pills.iter().any(|p| p.kind == PILL_MOMENTARY && p.param == idx("throw")));
    assert!(v.knobs.iter().any(|k| k.param == idx("tail_hp_l")) && !v.knobs.iter().any(|k| k.param == idx("art_hiss")));
    c.win_action(did, ACT_SECTION, 1);
    let v = view(&c, did, def);
    assert!(v.knobs.iter().any(|k| k.param == idx("art_hiss")) && !v.knobs.iter().any(|k| k.param == idx("tail_hp_l")));
    assert!(v.pills.iter().any(|p| p.param == ACT_SECTION && p.active && p.index == 0));
    // Throw is on only while held.
    c.panel_latch(did, idx("throw"), 1);
    assert!(view(&c, did, def).pills.iter().any(|p| p.kind == PILL_MOMENTARY && p.active));
    c.panel_latch(did, idx("throw"), 2);
    assert!(!view(&c, did, def).pills.iter().any(|p| p.kind == PILL_MOMENTARY && p.active));
}

/// The waveshaper windows read their transfer and every card control; the caption
/// follows the output gain.
#[test]
fn wave_windows_show_the_transfer_and_every_control() {
    use slint::Model;
    for (id, knobs, pills) in [
        ("distortion", &["drive", "bias", "tone", "output", "mix", "output_gain"][..], "mode"),
        ("tapesaturation", &["drive", "compression", "warmth", "noise", "mix", "output_gain"][..], "mode"),
        ("soft-clipper", &["input", "ceiling", "softness", "mix", "output_gain"][..], "shape"),
    ] {
        let (mut c, did, def) = controller_with(id);
        assert!(has_window(def), "{id}");
        let v = view(&c, did, def);
        assert!((v.w / Z - WAVE_W).abs() < 0.5 && (v.h / Z - 640.0).abs() < 0.5, "{id} {} x {}", v.w / Z, v.h / Z);
        let idx = |p: &str| def.index_of(p).unwrap() as i32;
        for k in knobs {
            assert!(v.knobs.iter().any(|n| n.param == idx(k)), "{id} {k}");
        }
        let n = def.param(pills).unwrap().choices.len();
        assert_eq!(v.pills.iter().filter(|p| p.param == idx(pills)).count(), n, "{id}");
        assert!(v.display.texts.iter().any(|t| t.text == "Wave"), "{id}");
        let db = |c: &Controller| {
            let d = c.project().device(did).unwrap().clone();
            let (caption, value) = c.wave_caption(&d, def);
            (caption, value.trim_end_matches(" dB").replace('\u{2212}', "-").parse::<f32>().unwrap())
        };
        let (caption, before) = db(&c);
        assert_eq!(caption, if id == "soft-clipper" { "Clipping" } else { "Transfer" }, "{id}");
        c.execute(Command::SetDeviceParam { device: did, param: "output_gain".into(), value: -12.0 });
        let after = db(&c).1;
        if id != "soft-clipper" {
            assert!((after - before + 12.0).abs() < 0.2, "{id} {before} -> {after}");
        }
    }
}

/// The Bit Crusher's window: the crushed cycle under its rate caption, the card under
/// the display only, every control on it.
#[test]
fn bitcrusher_window_reads_rate_and_levels() {
    use slint::Model;
    let (mut c, did, def) = controller_with("bitcrusher");
    assert!(has_window(def));
    c.execute(Command::SetDeviceParam { device: did, param: "downsample".into(), value: 2.0 });
    c.execute(Command::SetDeviceParam { device: did, param: "bitdepth".into(), value: 8.0 });
    let v = view(&c, did, def);
    assert!(v.display.texts.iter().any(|t| t.text == "24.0 kHz"));
    assert!(v.display.texts.iter().any(|t| t.text == "and 256 levels"));
    let idx = |p: &str| def.index_of(p).unwrap() as i32;
    for k in ["bitdepth", "dither", "downsample", "jitter", "mix"] {
        assert!(v.knobs.iter().any(|n| n.param == idx(k)), "{k}");
    }
    let card = v.boxes.iter().find(|b| b.kind == BOX_CARD).unwrap();
    let (dx, _, dw, _) = kit(def).display;
    assert!(((card.x + card.w) / Z - (dx + dw)).abs() < 0.5, "{}", (card.x + card.w) / Z);
}

/// Utility: no display, three cards with every control, the meters down the face.
#[test]
fn utility_window_shows_three_cards_and_every_control() {
    use slint::Model;
    let (mut c, did, def) = controller_with("utility");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert!(!v.boxes.iter().any(|b| b.kind == BOX_DISPLAY));
    assert_eq!(v.boxes.iter().filter(|b| b.kind == BOX_CARD).count(), 3);
    let idx = |p: &str| def.index_of(p).unwrap() as i32;
    for k in ["width", "bass_mono_freq", "gain", "balance"] {
        assert!(v.knobs.iter().any(|n| n.param == idx(k)), "{k}");
    }
    for t in ["channel_mode", "phase_l", "phase_r", "mono", "bass_mono", "bass_mono_audition", "mute", "dc_filter"] {
        assert!(v.pills.iter().any(|p| p.param == idx(t)), "{t}");
    }
    // The bass-mono controls are inert until Bass Mono is on.
    assert!(v.pills.iter().any(|p| p.param == idx("bass_mono_audition") && p.inert));
    c.execute(Command::SetDeviceParam { device: did, param: "bass_mono".into(), value: 1.0 });
    let v = view(&c, did, def);
    assert!(v.pills.iter().any(|p| p.param == idx("bass_mono_audition") && !p.inert && p.label == "Listen"));
    assert!(v.meters.iter().all(|m| m.h / Z > 500.0));
}

/// Stereo Widener: the field caption reads the width at the top of the axis, and the
/// correlation lane draws its two series once there is history.
#[test]
fn widener_window_draws_the_field_and_the_correlation_lane() {
    use slint::Model;
    let (mut c, did, def) = controller_with("widener");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert!(v.display.texts.iter().any(|t| t.text == "Stereo Field"));
    assert!(v.display.texts.iter().any(|t| t.text == "Correlation"));
    let before = v.display.paths.row_count();
    let h = c.devices.wins.corr.entry(did).or_default();
    for i in 0..360 {
        crate::devices_ui::window_widener::push_corr(h, (i as f64 / 60.0, 0.8, 0.2));
    }
    let after = view(&c, did, def).display.paths.row_count();
    assert_eq!(after, before + 2);
    let idx = |p: &str| def.index_of(p).unwrap() as i32;
    for k in ["width2", "lowcut", "midgain", "sidegain", "mix"] {
        assert!(v.knobs.iter().any(|n| n.param == idx(k)), "{k}");
    }
    assert!(v.display.zones.iter().any(|z| z.param_y == idx("width2")));
}

/// Tuner: the bar across the display, one In meter, a short card with every control.
#[test]
fn tuner_window_shows_the_bar_and_one_meter() {
    use slint::Model;
    let (c, did, def) = controller_with("tuner");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(v.meters.row_count(), 1);
    assert_eq!(v.meters.row_data(0).unwrap().label, "In");
    assert!(v.display.visible && v.display.paths.row_count() > 0);
    let idx = |p: &str| def.index_of(p).unwrap() as i32;
    for p in ["tuning", "reference", "mute_output"] {
        assert!(v.pills.iter().any(|q| q.param == idx(p)), "{p}");
    }
}

/// De-Esser, De-Hummer, De-Noiser: the graph at window size with its caption, ladder and
/// legend, one card with every control, and a drag in the window moves the De-Noiser's
/// threshold line where the window draws it.
#[test]
fn repair_windows_draw_the_graph_and_every_control() {
    use slint::Model;
    for (id, caption, legend) in [("deesser", "Band", "Removing"), ("dehummer", "Hum", "Notches"), ("denoiser", "Noise gate", "Gate")] {
        let (c, did, def) = controller_with(id);
        assert!(has_window(def), "{id}");
        let v = view(&c, did, def);
        assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 696.0).abs() < 0.5, "{id} {} x {}", v.w / Z, v.h / Z);
        for p in def.params {
            let i = def.index_of(p.id).unwrap() as i32;
            assert!(v.knobs.iter().any(|k| k.param == i) || v.pills.iter().any(|q| q.param == i), "{id} {}", p.id);
        }
        for t in [caption, legend, "0 dB", "Hz"] {
            assert!(v.display.texts.iter().any(|x| x.text == t), "{id} {t}");
        }
        assert!(v.display.pointer && !v.display.well, "{id}");
    }
    let (mut c, did, def) = controller_with("denoiser");
    let t0 = c.panel_value(c.project().device(did).unwrap(), def, def.param("threshold").unwrap());
    let (w, h) = crate::devices_ui::panel_graph::WIN_PLOT;
    let y = (-t0 / 80.0) * h * Z;
    c.panel_graph(did, 16, 0.5 * w * Z, y, false, false);
    c.panel_graph(did, 17, 0.5 * w * Z, y - 40.0, false, false);
    c.panel_graph(did, 18, 0.5 * w * Z, y - 40.0, false, false);
    let t1 = c.panel_value(c.project().device(did).unwrap(), def, def.param("threshold").unwrap());
    assert!(t1 > t0 + 3.0, "{t0} -> {t1}");
}

/// De-Clipper: the transfer held at the threshold beside the wave, captioned with the
/// transfer at 0 dBFS, and one card with every control.
#[test]
fn declipper_window_shows_the_transfer_and_every_control() {
    use slint::Model;
    let (mut c, did, def) = controller_with("declipper");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 696.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    let idx = |p: &str| def.index_of(p).unwrap() as i32;
    for k in ["threshold", "ceiling", "mix"] {
        assert!(v.knobs.iter().any(|n| n.param == idx(k)), "{k}");
    }
    assert_eq!(v.pills.iter().filter(|p| p.param == idx("oversampling")).count(), 3);
    assert_eq!(v.meters.row_count(), 2);
    for t in ["Wave", "Reduction"] {
        assert!(v.display.texts.iter().any(|x| x.text == t), "{t}");
    }
    c.execute(Command::SetDeviceParam { device: did, param: "threshold".into(), value: -6.0 });
    c.execute(Command::SetDeviceParam { device: did, param: "mix".into(), value: 0.0 });
    let v = view(&c, did, def);
    assert!(v.display.texts.iter().any(|x| x.text.contains("6.0 dB")), "caption reads the threshold");
}

/// Trance Gate: the ring panel and envelope share one interactive canvas, no meters, and
/// a press on the window's ring toggles the step under it (window geometry, not the card's).
#[test]
fn trance_gate_window_toggles_steps_on_its_own_ring() {
    use slint::Model;
    let (mut c, did, def) = controller_with("trance-gate");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(v.meters.row_count(), 0);
    assert!(v.display.interactive && v.display.paths.row_count() > 10);
    assert_eq!(knob_names(&v), ["Attack", "Decay", "Sustain", "Release", "Swing", "Mix"]);
    assert!(v.display.texts.iter().any(|t| t.text == "Envelope"));
    let bits = |c: &Controller| {
        let d = c.project().device(did).unwrap();
        c.panel_value(d, def, def.param("p1_lo").unwrap()).round() as u32
    };
    let before = bits(&c);
    // The middle of step 1 on the window's ring (16 steps), in canvas px.
    let g = crate::devices_ui::editors::TG_WIN;
    let (r, a) = (0.8 * g.ring_r(), std::f32::consts::TAU * 0.5 / 16.0);
    let (x, y) = (g.ring_cx() + r * a.sin(), g.ring_cy() - r * a.cos());
    let ev =
        |kind| crate::devices_ui::editors::CanvasEvent { kind, x: x * Z, y: y * Z, wx: 0.0, wy: 0.0, shift: false, alt: false, wheel: 0.0 };
    c.panel_editor(did, ev(16));
    c.panel_editor(did, ev(18));
    assert_eq!(bits(&c) ^ before, 1, "step 1 toggled");
    // The same point on the card misses the ring (its ring is smaller and higher).
    c.panel_editor(did, ev(0));
    c.panel_editor(did, ev(2));
    assert_eq!(bits(&c) ^ before, 1, "the card's geometry did not take the window's point");
}

/// Shaper: the editor's tabs, strip and curve over the display, Trigger on the caption
/// row; a lane tab picked in the window's geometry (the card's tabs sit lower).
#[test]
fn shaper_window_draws_the_editor_and_picks_lanes_in_its_geometry() {
    use slint::Model;
    let (mut c, did, def) = controller_with("shaper");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert!(v.display.interactive && v.display.paths.row_count() > 10);
    assert_eq!(knob_names(&v), ["Depth", "Threshold", "Mix", "Output"]);
    assert!(v.knobs.iter().any(|k| k.label == "Threshold" && k.inert), "Threshold inert while synced");
    let texts: Vec<String> = v.display.texts.iter().map(|t| t.text.to_string()).collect();
    for t in ["Volume", "Pitch", "Shape", "Trigger", "Sync"] {
        assert!(texts.iter().any(|x| x == t), "missing {t}: {texts:?}");
    }
    let at = |(x, y): (f32, f32), kind| crate::devices_ui::editors::CanvasEvent {
        kind,
        x: x * Z,
        y: y * Z,
        wx: 0.0,
        wy: 0.0,
        shift: false,
        alt: false,
        wheel: 0.0,
    };
    let points = |c: &Controller| {
        let d = c.project().device(did).unwrap();
        c.panel_value(d, def, def.param("vol_points").unwrap()).round() as i32
    };
    let before = points(&c);
    // A point low on the window's curve: below the card's whole editor, so the card's
    // geometry takes nothing there; the window's adds a point.
    let low = (300.0, 420.0);
    c.panel_editor(did, at(low, 0));
    c.panel_editor(did, at(low, 2));
    assert_eq!(points(&c), before, "the card's geometry missed");
    c.panel_editor(did, at(low, 16));
    c.panel_editor(did, at(low, 18));
    assert_eq!(points(&c), before + 1, "a point added on the window's curve");
    let tab = crate::devices_ui::editors::SH_WIN.tab_name(2);
    c.panel_editor(did, at(tab, 16));
    c.panel_editor(did, at(tab, 18));
    assert_eq!(c.shaper_lane(did), 2, "Width picked in the window");
    let v = view(&c, did, def);
    assert!(v.pills.iter().any(|p| p.label == "1/4" || p.kind == PILL_PICKER), "the lane's Rate picker");
}

/// LFO: the wave across the display (a Rate / Depth drag zone), captioned with the shape
/// and the cycle; Timebase swaps the Rate knob.
#[test]
fn lfo_window_draws_the_wave_and_every_control() {
    use slint::Model;
    let (mut c, did, def) = controller_with("lfo");
    assert!(has_window(def));
    let v = view(&c, did, def);
    assert!((v.w / Z - 960.0).abs() < 0.5, "{}", v.w / Z);
    assert_eq!(v.meters.row_count(), 0);
    assert!(v.square.visible && v.square.paths.row_count() == 5);
    let zones: Vec<_> = v.square.zones.iter().collect();
    assert_eq!((zones[0].param_x, zones[0].param_y), (def.index_of("rateSync").unwrap() as i32, def.index_of("depth").unwrap() as i32));
    let texts: Vec<String> = v.square.texts.iter().map(|t| t.text.to_string()).collect();
    for t in ["Shape", "Sine", "1/4 per cycle", "1 cycle"] {
        assert!(texts.iter().any(|x| x == t), "missing {t}: {texts:?}");
    }
    assert_eq!(knob_names(&v), ["Rate", "Phase", "Depth"]);
    c.execute(Command::SetDeviceParam { device: did, param: "sync".into(), value: 0.0 });
    let v = view(&c, did, def);
    let rate = v.knobs.iter().find(|k| k.label == "Rate").unwrap();
    assert_eq!(rate.param, def.index_of("rate").unwrap() as i32);
}

/// Spectrum: three views from one history; Reset clears it, Hold view stops taking
/// frames, the History picker is inert in 2D.
#[test]
fn spectrum_window_draws_each_view_from_its_history() {
    use slint::Model;
    let (mut c, did, def) = controller_with("spectrum");
    assert!(has_window(def));
    let idx = |p: &str| def.index_of(p).unwrap() as i32;
    let v = view(&c, did, def);
    assert!((v.w / Z - 1200.0).abs() < 0.5 && (v.h / Z - 700.0).abs() < 0.5, "{} x {}", v.w / Z, v.h / Z);
    assert_eq!(v.meters.row_count(), 1);
    assert_eq!(v.meters.row_data(0).unwrap().label, "Level");
    for p in ["fft_size", "window", "channel_mode", "peak_hold", "color_scheme", "history_depth"] {
        assert!(v.pills.iter().any(|q| q.param == idx(p)), "{p}");
    }
    assert_eq!(v.pills.iter().filter(|q| q.param == idx("display_mode")).count(), 3);
    let empty_3d = v.display.paths.row_count();
    let h = c.devices.wins.spec.entry(did).or_default();
    for i in 1..=200u64 {
        let f: Vec<f32> =
            (0..crate::devices_ui::analyzer_views::SPECTRUM_BANDS).map(|b| -30.0 - (b as f32 * 0.2) - (i % 7) as f32).collect();
        h.take(i, &f, 128);
    }
    assert_eq!(h.frames.len(), 128);
    let full_3d = view(&c, did, def).display.paths.row_count();
    assert!(full_3d >= empty_3d + 2 * 32, "{empty_3d} -> {full_3d}");
    c.execute(Command::SetDeviceParam { device: did, param: "display_mode".into(), value: 2.0 });
    let split = view(&c, did, def);
    let well = split.boxes.iter().find(|b| b.kind == BOX_DISPLAY).unwrap();
    assert!(well.h / Z < 300.0, "{}", well.h / Z);
    assert!(split.display.paths.row_count() > 4);
    c.execute(Command::SetDeviceParam { device: did, param: "display_mode".into(), value: 0.0 });
    let flat = view(&c, did, def);
    assert!(flat.pills.iter().any(|q| q.param == idx("history_depth") && q.inert));
    assert!(flat.display.texts.iter().any(|t| t.text.starts_with("Tilt")));
    c.win_action(did, ACT_SPEC_RESET, 0);
    assert!(c.win_spec_history(did).is_none());
}

/// A full ten-second history draws as one line per series, however many samples it holds.
#[test]
fn dynamics_history_draws_once_per_series() {
    use slint::Model;
    let (mut c, did, def) = controller_with("compressor");
    let empty = view(&c, did, def).display.paths.row_count();
    let h: std::collections::VecDeque<_> = (0..600).map(|i| (i as f64 / 60.0, -12.0, -18.0, -6.0)).collect();
    c.devices.wins.history.insert(did, h);
    c.devices.wins.epoch = Some(Instant::now() - std::time::Duration::from_secs(10));
    let full = view(&c, did, def).display.paths.row_count();
    assert!(full > empty && full < empty + 12, "{empty} -> {full}");
}

/// The five effects of spec 046: the size of their windows and the dials in them.
#[test]
fn new_effect_windows_have_their_controls() {
    let windows: [(&str, f32, f32, &[&str]); 5] = [
        ("ducker", 960.0, 484.0, &["Mix", "Shift", "Split", "Threshold", "Output"]),
        ("carve", 864.0, 534.0, &["Amount", "Range", "Focus", "Low Limit", "High Limit", "Output"]),
        ("depth-eq", 1048.0, 640.0, &["Freq", "Gain", "Q", "Depth", "Output"]),
        ("voice-shifter", 640.0, 414.0, &["Pitch", "Formant", "Air", "Mix"]),
        ("weave", 960.0, 554.0, &["Amount", "Length", "Smooth", "Wobble", "Rate", "Width", "Tone", "Space", "Mix", "Output"]),
    ];
    for (id, w, h, knobs) in windows {
        let (c, did, def) = controller_with(id);
        let v = view(&c, did, def);
        assert!((v.w / Z - w).abs() < 0.5 && (v.h / Z - h).abs() < 0.5, "{id}: {} x {}", v.w / Z, v.h / Z);
        assert_eq!(knob_names(&v), knobs, "{id}");
    }
}

/// Weave's header: a family pill goes to its first style, and the styles beside it are the family's.
#[test]
fn weave_families_show_their_styles() {
    use dstudio_core::builtin::weave::{PRISM, SKIP, STYLES};
    use slint::Model;
    let (mut c, did, def) = controller_with("weave");
    let style = def.index_of("style").unwrap() as i32;
    let pills = |c: &Controller| -> Vec<(String, i32, bool)> {
        view(c, did, def).pills.iter().filter(|p| p.param == style).map(|p| (p.label.to_string(), p.index, p.active)).collect()
    };
    let (_, first, _) = pills(&c).into_iter().find(|p| p.0 == "Taps").expect("the family");
    c.panel_choice(did, style, first);
    let shown = pills(&c);
    let lit: Vec<&str> = shown.iter().filter(|p| p.2).map(|p| p.0.as_str()).collect();
    assert_eq!((shown.len(), lit), (7, vec!["Echoes", "Taps"]));
    assert!(shown.contains(&(STYLES[SKIP].into(), SKIP as i32, false)) && shown.contains(&(STYLES[PRISM].into(), PRISM as i32, false)));
}

/// Cost of rebuilding a dynamics window with a full history, against its card
/// (`cargo test -p dstudio-app --release bench_dynamics_windows -- --ignored --nocapture`).
#[test]
#[ignore]
fn bench_dynamics_windows() {
    let n = 500;
    for id in [
        "compressor",
        "limiter",
        "gate",
        "glue-compressor",
        "character-compressor",
        "mastering-limiter",
        "transient-shaper",
        "multiband-compressor",
        "delay",
        "reverb",
        "echo",
        "distortion",
        "tapesaturation",
        "soft-clipper",
        "bitcrusher",
        "utility",
        "widener",
        "tuner",
        "spectrum",
        "trance-gate",
        "declipper",
        "deesser",
        "dehummer",
        "denoiser",
        "pitch-shifter",
        "grains",
        "pitch-corrector",
        "shaper",
        "lfo",
        "ducker",
        "carve",
        "depth-eq",
        "voice-shifter",
        "weave",
    ] {
        let (mut c, did, def) = controller_with(id);
        let h: std::collections::VecDeque<_> =
            (0..630).map(|i| (i as f64 / 60.0, -12.0 + (i as f32 * 0.1).sin() * 6.0, -18.0, -6.0)).collect();
        c.devices.wins.history.insert(did, h);
        c.devices.wins.epoch = Some(Instant::now() - std::time::Duration::from_millis(10_500));
        if id == "spectrum" {
            let h = c.devices.wins.spec.entry(did).or_default();
            for i in 1..=128u64 {
                let f: Vec<f32> =
                    (0..crate::devices_ui::analyzer_views::SPECTRUM_BANDS).map(|b| -20.0 - b as f32 * 0.25 - (i % 9) as f32).collect();
                h.take(i, &f, 128);
            }
        }
        let d = c.project().device(did).unwrap().clone();
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(c.builtin_card(&d, def));
        }
        let card = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(view(&c, did, def));
        }
        let win = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
        println!("{id:<15} card {card:7.1} us   window {win:7.1} us");
    }
}

/// Character Mod: two cards; the rack drops the artifacts a circuit lacks, and the
/// Seed pill plays the next take, wrapping at the end.
#[test]
fn character_mod_window_rows_follow_the_circuit() {
    use slint::Model;
    let (mut c, did, def) = controller_with("character-mod");
    let v = view(&c, did, def);
    assert!((v.h / Z - 520.0).abs() < 0.5, "{}", v.h / Z);
    assert_eq!(
        knob_names(&v),
        ["Rate", "Depth", "Mix", "Width", "Drift", "Voice", "Hiss", "Drive", "Darken", "Depth-M", "Depth-S", "Output"]
    );
    let take = |c: &Controller| view(c, did, def).pills.iter().find(|p| p.param == ACT_SEED).map(|p| p.label.to_string());
    assert_eq!(take(&c).as_deref(), Some("Take 1"));
    c.win_action(did, ACT_SEED, 1);
    assert_eq!(take(&c).as_deref(), Some("Take 2"));
    c.win_action(did, ACT_SEED, -1);
    c.win_action(did, ACT_SEED, -1);
    assert_eq!(take(&c).as_deref(), Some("Take 9999"));
    // Panner has no artifacts but Wow-free circuits keep the rest; Ensemble has no Mode.
    let model = def.index_of("model").unwrap() as i32;
    c.win_choice(did, model, 10);
    let names = knob_names(&view(&c, did, def));
    assert!(!names.iter().any(|n| n == "Hiss" || n == "Drive" || n == "Darken"), "{names:?}");
    c.win_choice(did, model, 3);
    let modes = view(&c, did, def).texts.iter().filter(|t| t.text == "Mode").count();
    assert_eq!(modes, 0, "Ensemble has no Mode picker");
}

/// Character EQ's lower card shows one section at a time.
#[test]
fn character_eq_sections_switch_the_lower_card() {
    let (mut c, did, def) = controller_with("character-eq");
    let mut seen = Vec::new();
    for section in 0..5 {
        c.win_action(did, ACT_SECTION, section);
        let names = knob_names(&view(&c, did, def));
        assert!(!seen.contains(&names), "section {section} repeats another: {names:?}");
        seen.push(names);
    }
    assert!(seen[1].iter().any(|n| n == "Threshold"), "{:?}", seen[1]);
    assert!(seen[4].iter().any(|n| n == "Amount"), "{:?}", seen[4]);
    // A device without a window keeps its card.
    let (c, did, def) = controller_with("device-rack");
    assert!(!has_window(def));
    let d = c.project().device(did).unwrap().clone();
    assert!(c.window_view(&d, def, Color::from_rgb_u8(0, 0, 0)).is_none());
}

#[test]
fn analyzer_frame_follows_holds_and_drains() {
    let mut sp = Spectrum::default();
    let frame = vec![-20.0f32; 128];
    for _ in 0..20 {
        sp.advance(Some(&frame), 0.03, false);
    }
    assert!((sp.shown[0] + 20.0).abs() < 1.0, "attack reaches the frame: {}", sp.shown[0]);
    assert!(sp.on_screen());
    // Held: a new, quieter frame does not move it.
    let quiet = vec![-60.0f32; 128];
    assert!(!sp.advance(Some(&quiet), 0.03, true));
    assert!((sp.shown[0] + 20.0).abs() < 1.0);
    // Released, it follows; with no frames it drains to the floor at 42 dB/s.
    sp.advance(Some(&quiet), 0.03, false);
    assert!(sp.shown[0] < -20.0);
    for _ in 0..100 {
        sp.advance(None, 0.03, false);
    }
    assert!(!sp.on_screen(), "drained: {}", sp.shown[0]);
}

/// Drive pills write the selected band's drive steps; the analyser's view and Hold view
/// are window state, offered on Channel EQ's top bar and Character EQ's picker.
#[test]
fn character_eq_drive_and_analyzer_controls() {
    use slint::Model;
    let (mut c, did, def) = controller_with("character-eq");
    c.win_action(did, ACT_DRIVE, 2);
    assert_eq!(c.project().device(did).map(|d| def.value(d, def.param("band1_drive").unwrap())), Some(50.0));
    let v = view(&c, did, def);
    let lit: Vec<String> = v.pills.iter().filter(|p| p.param == ACT_DRIVE && p.active).map(|p| p.label.to_string()).collect();
    assert_eq!(lit, ["Medium"]);
    assert_eq!(drive_step(20.0), usize::MAX, "between steps: no pill lit");
    // Analyzer picker: Post by default, then Off.
    assert!(v.pills.iter().any(|p| p.param == MENU_ANALYZER && p.label == "Post"));
    let rows = c.win_analyzer_rows(did);
    assert_eq!(rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Post", "Pre", "Off"]);
    c.win_action(did, ACT_ANALYZER, 2);
    assert!(view(&c, did, def).pills.iter().any(|p| p.param == MENU_ANALYZER && p.label == "Off"));
    assert!(c.window_spectrum(did).is_none());

    let (mut c, did, def) = controller_with("channeleq");
    let ghosts = |c: &Controller| -> Vec<(String, bool)> {
        view(c, did, def).pills.iter().filter(|p| p.kind >= PILL_GHOST).map(|p| (p.label.to_string(), p.active)).collect()
    };
    assert_eq!(ghosts(&c), [("Hold view".into(), false), ("Pre".into(), false), ("Post".into(), true), ("Off".into(), false)]);
    c.win_action(did, ACT_ANALYZER, 0);
    c.win_action(did, ACT_HOLD, 0);
    assert_eq!(ghosts(&c), [("Hold view".into(), true), ("Pre".into(), true), ("Post".into(), false), ("Off".into(), false)]);
}

/// The window is rebuilt every frame while open: its rows must land in the models the
/// window already shows, or the knob under the pointer is recreated and its drag ends
/// after the first move (a long drag moved the value by a hair).
#[test]
fn window_knob_drag_survives_frame_rebuilds() {
    use slint::Model;
    let (mut c, did, def) = controller_with("auto-filter");
    let card = |v: WinView| crate::DeviceCard { id: did.0 as i32, builtin: true, win: v, ..Default::default() };
    let mut shown = card(view(&c, did, def));
    let k = shown.win.knobs.row_data(0).unwrap();
    let start = k.value.clone();
    c.panel_drag(did, k.param, 0, 0.0, 1.0 / 160.0, false);
    for _ in 0..16 {
        c.panel_drag(did, k.param, 1, -5.0, 1.0 / 160.0, false);
        let mut next = card(view(&c, did, def));
        crate::devices_ui::panel::reuse_card_models(&shown, &mut next);
        assert!(next.win.knobs == shown.win.knobs, "knob rows rebuilt");
        assert!(next.win.pills == shown.win.pills && next.win.display.zones == shown.win.display.zones);
        shown = next;
    }
    let fresh = view(&c, did, def).knobs.row_data(0).unwrap();
    assert_eq!(shown.win.knobs.row_data(0).unwrap(), fresh, "kept rows show the new value");
    assert_ne!(fresh.value, start, "80 px of drag down moves the knob");
    c.panel_drag(did, k.param, 2, 0.0, 1.0 / 160.0, false);
}
