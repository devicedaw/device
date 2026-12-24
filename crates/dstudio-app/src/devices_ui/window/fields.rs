//! The field windows: the modulation effects' Field view, and the devices that draw a field of
//! their own (Delay, Echo, Reverb, Pitch Shifter, Grains, Weave).

use super::controls::{Head, knob, switch};
use super::dynamics::{TRACK_MENU_W, labels};
use super::{
    ACT_DELAY_BAND, ACT_SECTION, ACT_SEED, BOX_CARD, BOX_DISPLAY, Builder, CARD_GAP, CM_MODES, ECHO_TAPE_H, INSET, Item, Kit,
    MENU_DELAY_BAND, Menu, PILL_CHOICE, PILL_GHOST, REVERB_SIDE,
};
use crate::controller::Controller;
use crate::devices_ui::canvas::{DISPLAY_FILL, window_caption};
use crate::devices_ui::model;
use crate::devices_ui::panel::{Z, s};
use crate::{PanelCanvas, PanelText};
use dstudio_core::builtin::DeviceDef;
use dstudio_core::{Device, DeviceId};
use slint::Color;

impl Controller {
    /// The modulation effects: the device's own selector and the timebase in the header, one card
    /// with Rate and Depth (Ring Mod: its modulator), then its other dials.
    pub(super) fn field_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        if def.id == "character-mod" {
            return self.character_mod_window(d, def, b);
        }
        let synced = def.param("sync").is_some_and(|p| self.panel_value(d, def, p) >= 0.5);
        let motion = || vec![knob(if synced { "rate_sync" } else { "rate" }, "Rate"), knob("depth", "Depth")];
        let tail = || vec![knob("feedback", "Feedback"), knob("width", "Width"), knob("mix", "Mix"), knob("output_gain", "Output")];
        let (selector, clusters) = match def.id {
            "tremolo" => (
                Some(Head::Menu(self.menu(d, def, "shape"), "Shape", 0.0, false)),
                vec![motion(), vec![knob("stereo_phase", "Stereo Phase"), knob("mix", "Mix"), knob("output_gain", "Output")]],
            ),
            "autopanner" => (
                Some(Head::Menu(self.menu(d, def, "shape"), "Shape", 0.0, false)),
                vec![motion(), vec![knob("phase", "Phase"), knob("mix", "Mix"), knob("output_gain", "Output")]],
            ),
            "chorus" => (Some(Head::Choice("voices", "Voices")), vec![motion(), tail()]),
            "flanger" => (Some(Head::Choice("mode", "Mode")), vec![motion(), tail()]),
            "phaser" => (Some(Head::Choice("stages", "Stages")), vec![motion(), tail()]),
            _ => (
                None,
                vec![
                    vec![
                        Item::Picker(self.menu(d, def, "modulator"), "Modulator", false),
                        knob("frequency", "Frequency"),
                        knob("spread", "Spread"),
                    ],
                    vec![knob("bias", "Bias"), knob("rectify", "Rectify")],
                    vec![knob("mix", "Mix"), knob("output", "Output")],
                ],
            ),
        };
        if let Some(selector) = selector {
            self.win_header(d, def, b, vec![vec![selector], vec![Head::Choice("sync", "")]]);
        }
        self.win_card(d, def, b, 26.0, clusters);
    }

    /// Character Mod: the circuit, its Mode and the timebase in the header; the motion and the
    /// stereo picture, then the rack (Input, the circuit's artifacts, the mid / side depths, Seed
    /// and Mono, Output). What the circuit lacks leaves its row, and the gutters close up.
    fn character_mod_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let circuit = (val("model").round().max(0.0) as usize).min(CM_MODES.len() - 1);
        let mut character = vec![Head::Menu(self.menu(d, def, "model"), "Character", 0.0, false)];
        if let Some(mode) = CM_MODES[circuit] {
            character.push(Head::Menu(self.menu(d, def, mode), "Mode", 0.0, false));
        }
        self.win_header(d, def, b, vec![character, vec![Head::Choice("sync", "")]]);
        let rate = if val("sync") >= 0.5 { "note" } else { "rate" };
        let motion = vec![knob(rate, "Rate"), knob("depth", "Depth"), knob("mix", "Mix")];
        self.win_card(d, def, b, 26.0, vec![motion, vec![knob("width", "Width"), knob("drift", "Drift"), knob("voice", "Voice")]]);

        let artifacts: Vec<Item> = [("art_hiss", "Hiss"), ("art_drive", "Drive"), ("art_darken", "Darken"), ("art_wow", "Wow")]
            .into_iter()
            .filter(|(id, _)| def.is_shown(d, id))
            .map(|(id, name)| knob(id, name))
            .collect();
        let mut clusters = vec![vec![Item::Pills("input", labels(def, "input"), "Input", false)]];
        if !artifacts.is_empty() {
            clusters.push(artifacts);
        }
        clusters.push(vec![knob("depth_m", "Depth-M"), knob("depth_s", "Depth-S")]);
        let take = format!("Take {}", val("seed").round() as i32);
        clusters.push(vec![Item::Action(ACT_SEED, take, "Seed"), switch("mono_audition", "Mono")]);
        clusters.push(vec![knob("trim", "Output")]);
        self.win_card(d, def, b, 26.0, clusters);
    }

    /// The display of a field device (Delay, Echo, Reverb): its card's field drawn at the
    /// plot's size, with the view's caption in the band above it. Pointer events over it come
    /// back through the card's field handlers with the window's geometry.
    pub(super) fn field_window_display(&self, d: &Device, def: &'static DeviceDef, k: &Kit, accent: Color) -> PanelCanvas {
        let (_, _, dw, dh) = k.display;
        let (l, t, r, bt) = k.plot;
        let (w, h) = ((dw - l - r) * Z, (dh - t - bt) * Z);
        let mut c = self.field_canvas(d, def, w, h, true);
        c.well = false;
        let (caption, value, right) = self.field_window_caption(d, def);
        use slint::Model;
        let mut texts: Vec<PanelText> = c.texts.iter().collect();
        // Delay's plot starts lower and further in than its caption.
        let (x, y) = if def.id == "delay" { (-10.0 * Z, -20.5 * Z) } else { (0.0, -12.5 * Z) };
        texts.extend(window_caption(x, y, &caption, &value, accent));
        if !right.is_empty() {
            texts.push(crate::devices_ui::canvas::text(
                w - 240.0 * Z,
                y,
                240.0 * Z,
                right,
                Color::from_argb_u8(0xb3, 0xe5, 0xe5, 0xe8),
                11.0 * Z,
                2,
            ));
        }
        c.texts = model(texts);
        c.label = s(caption);
        c
    }

    /// Caption of a field window's display: (caption, its value, a right-aligned note).
    fn field_window_caption(&self, d: &Device, def: &'static DeviceDef) -> (String, String, String) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        match def.id {
            "echo" => ("Tail".into(), String::new(), String::new()),
            "grains" | "weave" => ("Buffer".into(), String::new(), String::new()),
            "pitch-shifter" => {
                ("Interval".into(), dstudio_core::builtin::pitch_shifter::interval_text(val("semitones"), val("cents")), String::new())
            }
            "delay" if self.card_view(d.id) == 1 => {
                let band = dstudio_core::builtin::delay::BANDS[self.delay_band(d.id)].0;
                let (l, r) = crate::devices_ui::panel_fields::delay_times(&val, self.bpm());
                let (l, r) = (l * 1000.0, r * 1000.0);
                ("Feedback Filter".into(), band.into(), if l == r { format!("{l:.0} ms") } else { format!("L {l:.0} ms   R {r:.0} ms") })
            }
            "delay" => ("Echoes".into(), String::new(), String::new()),
            _ => (String::new(), String::new(), String::new()),
        }
    }

    /// Delay: View, Link, Dry, Mode and the timebase in the header, the echo train or the
    /// repeat EQ in the display, and one card: the times, Feedback and Grit, the wobble and
    /// width, the selected repeat-EQ band, Mix and Output.
    pub(super) fn delay_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        use dstudio_core::builtin::delay::BANDS;
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let header = vec![
            vec![Head::Views],
            vec![Head::Switch("link", "Link")],
            vec![Head::Switch("dry", "Dry")],
            vec![Head::Choice("mode", "")],
            vec![Head::Choice("sync", "")],
        ];
        self.win_header(d, def, b, header);
        let (left, right, names) = if val("sync") >= 0.5 {
            ("timeDivision", "timeDivisionR", ["Note", "Note R"])
        } else {
            ("timeMs", "timeMsR", ["Time", "Time R"])
        };
        let band = self.delay_band(d.id);
        let [freq, gain, q, on] = crate::devices_ui::panel_fields::DELAY_BAND_IDS[band];
        let menu = Menu::of(MENU_DELAY_BAND, BANDS[band].0, &BANDS.map(|b| b.0));
        let clusters = vec![
            vec![knob(left, names[0]), Item::Knob(right, names[1], val("link") >= 0.5)],
            vec![knob("feedback", "Feedback"), knob("grit", "Grit")],
            vec![knob("modSpeed", "Rate"), knob("modDepth", "Depth"), knob("stereoWidth", "Width")],
            vec![Item::Picker(menu, "Band", false), switch(on, "On"), knob(freq, "Freq"), knob(gain, "Gain"), knob(q, "Q")],
            vec![knob("mix", "Mix"), knob("output_gain", "Output")],
        ];
        self.win_card(d, def, b, 14.0, clusters);
    }

    /// Reverb: View, Dry and Mode in the header, the tail picture (or the EQ wash) in the
    /// display, the mode's own dials beside it, and one card with the rest.
    pub(super) fn reverb_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        self.win_header(d, def, b, vec![vec![Head::Views], vec![Head::Switch("dry", "Dry")], vec![Head::Choice("mode2", "")]]);
        if let Some((title, rows)) = self.reverb_side(d, def) {
            let k = self.win_kit(d, def);
            let (x, y) = (k.display.0 + k.display.2 + CARD_GAP, k.display.1);
            let (left, right) = (b.left, b.right);
            (b.left, b.right) = (x, x + REVERB_SIDE);
            b.rect(BOX_CARD, x, y, REVERB_SIDE, k.display.3);
            b.name(x, REVERB_SIDE, y + 12.0, title, true);
            for (i, row) in rows.into_iter().enumerate() {
                self.win_row(d, def, b, y + 68.0 + 127.0 * i as f32, 26.0, vec![row]);
            }
            (b.left, b.right) = (left, right);
        }
        let clusters = vec![
            vec![knob("decay", "Decay"), knob("damping", "Damping"), knob("size", "Size")],
            vec![knob("diffusion", "Diffusion"), knob("moddepth", "Mod"), knob("modrate", "Rate")],
            vec![knob("predelay", "Pre-Delay"), knob("width", "Width")],
            vec![knob("lowcut2", "Low Cut"), knob("highcut2", "High Cut")],
            vec![knob("mix", "Mix"), knob("output_gain", "Output")],
        ];
        self.win_card(d, def, b, 26.0, clusters);
    }

    /// The dials a Reverb mode has to itself: the side card's title and its rows.
    pub(super) fn reverb_side(&self, d: &Device, def: &'static DeviceDef) -> Option<(&'static str, Vec<Vec<Item>>)> {
        use dstudio_core::builtin::reverb::{GRANULAR, SHIMMER};
        match def.param("mode2").map_or(0, |p| self.panel_value(d, def, p).round() as u32) {
            SHIMMER => {
                Some(("Shimmer", vec![vec![knob("shift1", "Shift 1"), knob("shift2", "Shift 2")], vec![knob("shimmer", "Shimmer")]]))
            }
            GRANULAR => Some((
                "Granular",
                vec![vec![knob("grain", "Grain"), knob("density", "Density")], vec![knob("detune", "Detune"), knob("reverse", "Reverse")]],
            )),
            _ => None,
        }
    }

    /// Pitch Shifter: Semitones and Cents, the Formant switch, Mix.
    pub(super) fn pitch_shifter_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let interval = vec![knob("semitones", "Semitones"), knob("cents", "Cents")];
        self.win_card(d, def, b, 26.0, vec![interval, vec![switch("formant_preserve", "Formant")], vec![knob("mix", "Mix")]]);
    }

    /// Weave: the families, the family's styles, Reverse and Hold in the header; two cards of what
    /// is read back and how it sounds.
    pub(super) fn weave_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        use dstudio_core::builtin::weave::{FAMILIES, STYLES};
        let style = def.param("style").map_or(0, |p| self.panel_value(d, def, p).round() as usize).min(STYLES.len() - 1);
        let index = def.index_of("style").map_or(-1, |i| i as i32);
        let per = STYLES.len() / FAMILIES.len();
        let family = style / per;
        // A family's pill picks its first style.
        let families = FAMILIES.iter().enumerate().map(|(i, name)| (name.to_string(), i == family, (i * per) as i32)).collect();
        let styles = (family * per..(family + 1) * per).map(|i| (STYLES[i].to_string(), i == style, i as i32)).collect();
        let header = vec![
            vec![Head::Pills(PILL_CHOICE, index, families, "", 2.0), Head::Pills(PILL_CHOICE, index, styles, "", 2.0)],
            vec![Head::Switch("reverse", "Reverse")],
            vec![Head::Switch("hold", "Hold")],
        ];
        self.win_header(d, def, b, header);
        let pick = |id, name| Item::Picker(self.menu(d, def, id), name, false);
        let read = vec![
            vec![knob("amount", "Amount"), knob("length", "Length")],
            vec![pick("time", "Time"), knob("smooth", "Smooth")],
            vec![pick("octaves", "Octaves"), pick("color", "Color")],
            vec![knob("wobble", "Wobble"), knob("wobble_rate", "Rate")],
        ];
        self.win_card(d, def, b, 26.0, read);
        let sound = vec![
            vec![knob("width", "Width"), knob("tone", "Tone")],
            vec![knob("space", "Space"), pick("space_mode", "Mode")],
            vec![knob("mix", "Mix"), switch("mix_lock", "Mix Lock")],
            vec![knob("output", "Output")],
        ];
        self.win_card(d, def, b, 26.0, sound);
    }

    /// Grains: Cloud / Rhythm and Freeze in the header; the grain card (where, how long and how
    /// often, pitch) over the sound card (texture, Character, Mix, Output). Rhythm swaps Position,
    /// Size and Density for its note, Gate and Rate.
    pub(super) fn grains_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        self.win_header(
            d,
            def,
            b,
            vec![vec![Head::Choice("mode", "")], vec![Head::Switch("freeze", "Freeze")], vec![Head::Switch("follow", "Follow")]],
        );
        let mode = def.param("mode").map_or(0, |p| self.panel_value(d, def, p).round() as u32);
        let rhythm = mode == dstudio_core::builtin::grains::RHYTHM;
        let pick = |id, name| Item::Picker(self.menu(d, def, id), name, false);
        let (position, length, rate) = if rhythm {
            (pick("position_note", "Position"), knob("gate", "Gate"), pick("rate", "Rate"))
        } else {
            (knob("position", "Position"), knob("size", "Size"), knob("density", "Density"))
        };
        let grain = vec![
            vec![position, knob("spray", "Spray"), knob("drift", "Drift")],
            vec![length, rate, knob("chance", "Chance"), knob("shape", "Shape")],
            vec![knob("pitch", "Pitch"), knob("spread", "Spread"), pick("scale", "Scale"), knob("reverse", "Reverse")],
        ];
        self.win_card(d, def, b, 26.0, grain);
        let sound = vec![
            vec![knob("swell", "Swell"), knob("octaves", "Octaves"), knob("width", "Width")],
            vec![knob("feedback", "Feedback"), knob("blur", "Blur"), knob("tone", "Tone"), knob("space", "Space")],
            vec![pick("character", "Character")],
            vec![knob("mix", "Mix"), switch("mix_lock", "Mix Lock")],
            vec![knob("output", "Output")],
        ];
        self.win_card(d, def, b, 26.0, sound);
    }

    /// Echo: the machine's Mode, the machine and the sidechain in the header, the tape with its
    /// heads, the tail in the display, a card of the transport and one of the tail filters and
    /// ducking. Character lays a card of the machine's wear over the display and the meters.
    pub(super) fn echo_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let pick = |id, name, inert| Item::Picker(self.menu(d, def, id), name, inert);
        let machine = (val("machine").round() as usize).min(2);
        let mode = ["mode_loop", "combo_drum", "mode_cartridge"][machine];
        let header = vec![
            vec![Head::Menu(self.menu(d, def, mode), "Mode", 0.0, false)],
            vec![Head::Choice("machine", "")],
            vec![Head::Menu(self.track_menu(d), "Sidechain", TRACK_MENU_W, d.sidechain.is_none())],
        ];
        self.win_header(d, def, b, header);

        let w = b.w - 2.0 * INSET;
        b.rect(BOX_DISPLAY, INSET, super::DISPLAY_Y, w, ECHO_TAPE_H);
        let character = self.echo_shows_character(d.id);
        let button = 77.0;
        b.pill(
            PILL_GHOST,
            ACT_SECTION,
            i32::from(!character),
            b.w - INSET - 8.0 - button,
            super::DISPLAY_Y + 6.0,
            button,
            "Character",
            character,
        );
        let mut tape = self.echo_tape_canvas(d, def, w, b.accent);
        tape.x = INSET * Z;
        tape.y = super::DISPLAY_Y * Z;
        b.square = tape;
        if character {
            self.echo_character_card(d, def, b);
        }

        let transport = vec![
            vec![pick("spacing", "Spacing", false), knob("spacing_morph", "Morph"), pick("heads", "Heads", false)],
            vec![knob("motor", "Motor"), knob("intensity", "Intensity"), knob("generations", "Generations"), knob("swell", "Smear")],
            vec![knob("width", "Width"), knob("mix", "Mix"), knob("trim", "Output")],
            vec![Item::Momentary("throw", "Throw")],
        ];
        self.win_card(d, def, b, 14.0, transport);
        let tail = val("tail_on") < 0.5;
        let filters = vec![
            vec![
                switch("tail_on", "Tail"),
                Item::Knob("tail_hp_l", "HP Left", tail),
                Item::Knob("tail_lp_l", "LP Left", tail),
                Item::Knob("tail_hp_r", "HP Right", tail),
                Item::Knob("tail_lp_r", "LP Right", tail),
            ],
            vec![
                switch("duck_on", "Duck"),
                knob("duck_amount", "Amount"),
                knob("duck_thresh", "Threshold"),
                knob("duck_attack", "Attack"),
                knob("duck_release", "Release"),
                pick("duck_key", "Key", false),
                switch("duck_fb_only", "FB Only"),
            ],
        ];
        self.win_card(d, def, b, 14.0, filters);
    }

    /// Whether Echo's window shows its Character card in place of the tail.
    pub(super) fn echo_shows_character(&self, device: DeviceId) -> bool {
        self.devices.wins.section.get(&device) == Some(&1)
    }

    /// Echo's Character card, two rows deep: the machine's drive, tone, wear and spring; its
    /// glide, the synced heads, the trims and the Throw level.
    fn echo_character_card(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let on = |id: &str| def.param(id).is_some_and(|p| self.panel_value(d, def, p) >= 0.5);
        let note = |id, name| Item::Picker(self.menu(d, def, id), name, !on("sync"));
        let y = b.y - CARD_GAP - ECHO_CHARACTER_H;
        b.rect(BOX_CARD, b.left, y, b.right - b.left, ECHO_CHARACTER_H);
        let wear = vec![
            vec![knob("input_drive", "Drive"), knob("rec_level", "Record")],
            vec![knob("tone_bass", "Bass"), knob("tone_treble", "Treble")],
            vec![
                knob("art_hiss", "Hiss"),
                knob("art_wf", "Wow"),
                knob("art_splice", "Splice"),
                knob("art_bias", "Bias"),
                knob("art_scrape", "Scrape"),
            ],
            vec![switch("spring_on", "Spring"), Item::Knob("spring", "Level", !on("spring_on"))],
        ];
        self.win_row(d, def, b, y, 14.0, wear);
        let setup = vec![
            vec![switch("motor_glide", "Glide"), knob("width_humanize", "Humanize")],
            vec![switch("sync", "Sync"), note("note_l", "Note Left"), note("note_r", "Note Right")],
            vec![knob("trim", "Trim"), switch("mix_lock", "Mix Lock"), switch("kill_dry", "Kill Dry")],
            vec![knob("throw_level", "Throw Level")],
        ];
        self.win_row(d, def, b, y + ECHO_CHARACTER_H / 2.0, 14.0, setup);
    }

    /// Echo's tape: the machine and its speed over a loop with the erase and record heads at its
    /// start and each playback head at its distance, ringed in the colour of its side while it
    /// plays, its delay above it.
    fn echo_tape_canvas(&self, d: &Device, def: &'static DeviceDef, w: f32, accent: Color) -> PanelCanvas {
        use crate::devices_ui::canvas::{fill, stroke, text, white};
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let machine = (val("machine").round() as usize).min(2);
        let spec = dstudio_core::builtin::echo::MACHINE_SPECS[machine];
        let pic = self.echo_picture(d, def);
        let name = dstudio_core::builtin::echo::MACHINES[machine];
        let speed = def.param("motor").map(|p| def.text(d, p, val("motor"))).unwrap_or_default();
        let mut paths = Vec::new();
        let mut texts = window_caption(16.0 * Z, 13.0 * Z, name, &speed, accent).to_vec();
        // The loop: along the top past the heads, back along the bottom.
        let (x0, x1, y, h, r) = (20.0, w - 16.0, 57.5, 28.5, 10.0);
        let p = |v: f32| format!("{:.1}", v * Z);
        paths.push(stroke(
            format!(
                "M{} {} H{} A{r} {r} 0 0 1 {} {} V{} A{r} {r} 0 0 1 {} {} H{} A{r} {r} 0 0 1 {} {} V{} A{r} {r} 0 0 1 {} {} Z",
                p(x0 + r),
                p(y),
                p(x1 - r),
                p(x1),
                p(y + r),
                p(y + h - r),
                p(x1 - r),
                p(y + h),
                p(x0 + r),
                p(x0),
                p(y + h - r),
                p(y + r),
                p(x0 + r),
                p(y),
                r = p(r)
            ),
            white(0.35),
            1.0,
        ));
        paths.push(stroke(format!("M{} {} H{}", p(x0 + r), p(y), p(x1 - r)), white(0.75), 1.0));
        let ring =
            |x: f32, r: f32| format!("M{} {} a{r} {r} 0 1 0 {} 0 a{r} {r} 0 1 0 {} 0 Z", p(x - r), p(y), p(2.0 * r), p(-2.0 * r), r = p(r));
        // The roller that turns the tape back, and where the loop is joined.
        paths.push(stroke(ring(x1 - 16.0, 7.0), white(0.35), 1.0));
        paths.push(stroke(format!("M{} {} V{}", p(ECHO_SPLICE_X), p(y + 3.5), p(y + 25.0)), white(0.6), 1.0));
        let slot = |x: f32| format!("M{} {} h{} v{} h{} Z", p(x - 2.5), p(y - 10.0), p(5.0), p(20.0), p(-5.0));
        paths.push(stroke(slot(38.0), white(0.6), 1.0));
        paths.push(fill(slot(ECHO_REC_X), white(1.0)));
        let label =
            |x: f32, y: f32, t: String, color: Color| PanelText { weight: 600, ..text(x * Z, y * Z, 60.0 * Z, t, color, 10.0 * Z, 1) };
        texts.push(PanelText {
            weight: 600,
            ..text((ECHO_SPLICE_X + 4.5) * Z, (y + 14.0) * Z, 60.0 * Z, "Splice", white(0.35), 10.0 * Z, 0)
        });
        texts.push(label(38.0, 38.5, "Erase".into(), white(0.45)));
        texts.push(label(ECHO_REC_X, 38.5, "Rec".into(), white(0.45)));
        // The farthest a head can stand fills the tape's length.
        let far = spec.heads_mm.iter().chain(pic.heads.iter().map(|h| &h.mm)).fold(100.0f32, |m, v| m.max(*v));
        for (i, head) in pic.heads.iter().enumerate() {
            let x = ECHO_REC_X + head.mm / far * (w - 28.0 - ECHO_REC_X);
            let color = if !head.on {
                white(0.35)
            } else if head.pan > 0.0 {
                white(1.0)
            } else {
                accent
            };
            paths.push(crate::PanelPath { fill: DISPLAY_FILL, ..stroke(ring(x, 10.0), color, 1.2) });
            texts.push(label(x, y, format!("{}", i + 1), if head.on { white(1.0) } else { color }));
            texts.push(label(x, 38.5, format!("{:.0} ms", head.ms), color));
        }
        PanelCanvas {
            visible: true,
            w: w * Z,
            h: ECHO_TAPE_H * Z,
            paths: model(paths),
            texts: model(texts),
            label: "Tape".into(),
            ..Default::default()
        }
    }

    /// Delay band picker menu rows (panel-menu code MENU_DELAY_BAND).
    pub(crate) fn win_delay_band_rows(&self, device: DeviceId) -> crate::devices_ui::modulation::MenuRows {
        let cur = self.delay_band(device);
        dstudio_core::builtin::delay::BANDS
            .iter()
            .enumerate()
            .map(|(i, (name, ..))| {
                let pick = Some(crate::devices::MenuPick::Window(device, ACT_DELAY_BAND, i as i32));
                (name.to_string(), if i == cur { "\u{2713}".to_string() } else { String::new() }, pick, false)
            })
            .collect()
    }
}

/// Height of Echo's Character card: two rows of controls.
const ECHO_CHARACTER_H: f32 = 200.0;
/// Where the record head stands on Echo's tape.
const ECHO_REC_X: f32 = 68.0;
/// Where the picture shows the join of the loop.
const ECHO_SPLICE_X: f32 = 127.0;
