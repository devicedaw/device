//! The EQ windows: Channel EQ, Character EQ and Depth EQ.

use super::controls::Head;
use super::{
    ACT_BAND_ON, ACT_DRIVE, ACT_HOLD, ACT_LISTEN, ACT_SECTION, ACT_TAME_BAND, Builder, Item, MENU_ANALYZER, Menu, PILL_BAND, drive_step,
    text_w,
};
use crate::controller::Controller;
use crate::devices_ui::panel::Z;
use crate::devices_ui::window_dynamics::SQUARE;
use dstudio_core::Device;
use dstudio_core::builtin::eq::{EqView, Shape};
use dstudio_core::builtin::{DeviceDef, View};

/// Width of Character EQ's bank menu.
const BANK_W: f32 = 160.0;

impl Controller {
    /// The band pills of an EQ header, the selected one lit, with that band's switch.
    fn eq_bands(&self, d: &Device, def: &'static DeviceDef, v: &EqView) -> Vec<Head> {
        let sel = self.eq_selected(d, v);
        let bands = (0..v.bands.len()).map(|i| ((i + 1).to_string(), i == sel, i as i32)).collect();
        let on = v.band_on(sel, &|id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p)));
        vec![Head::Pills(PILL_BAND, -1, bands, "Band", 2.0), Head::ActSwitch(ACT_BAND_ON, on, "")]
    }

    /// Whether the selected band plays alone.
    fn eq_listens(&self, d: &Device, def: &'static DeviceDef, v: &EqView) -> bool {
        def.param("listen").is_some_and(|p| self.panel_value(d, def, p).round() as usize == self.eq_selected(d, v) + 1)
    }

    /// Lays out an EQ's header and dims the pills of bands that are off.
    fn eq_header(&self, d: &Device, def: &'static DeviceDef, v: &EqView, b: &mut Builder, groups: Vec<Vec<Head>>) {
        self.win_header(d, def, b, groups);
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        for p in b.pills.iter_mut().filter(|p| p.kind == PILL_BAND) {
            p.dim = !v.band_on(p.index as usize, &val);
        }
    }

    /// The analyser's view menu.
    fn analyzer_menu(&self, d: &Device) -> Item {
        let view = self.devices.wins.analyzer.get(&d.id).copied().unwrap_or_default();
        Item::Picker(Menu::of(MENU_ANALYZER, view.label(), &["Pre", "Post", "Off"]), "Analyzer", false)
    }

    /// Type / Slope pickers and the band knobs of an EQ's selected band.
    fn eq_band_items(&self, d: &Device, def: &'static DeviceDef, v: &EqView) -> (Vec<Item>, Vec<Item>) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let sel = self.eq_selected(d, v);
        let band = &v.bands[sel];
        let shape = v.shape(val(band.kind));
        let gain_off = !shape.has_gain();
        // Dual Low: the gain is the low boost and the Q knob's place holds the cut.
        let knobs = match (shape, band.low_atten) {
            (Shape::DualLow, Some(cut)) => {
                vec![Item::Knob(band.freq, "Freq", false), Item::Knob(band.gain, "Boost", false), Item::Knob(cut, "Cut", false)]
            }
            _ => vec![Item::Knob(band.freq, "Freq", false), Item::Knob(band.gain, "Gain", gain_off), Item::Knob(band.q, "Q", false)],
        };
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let slope = v.slope_param(sel, shape).filter(|_| matches!(shape, Shape::HighPass | Shape::LowPass));
        let slope_text = slope
            .and_then(|sp| def.param(sp).map(|p| format!("{} dB/oct", p.format(val(sp)).trim_end_matches(" dB/oct"))))
            .unwrap_or_else(|| "None".into());
        let slope_name = match shape {
            Shape::HighPass if v.staged() => "HP Slope",
            Shape::LowPass if v.staged() => "LP Slope",
            _ => "Slope",
        };
        let mut kind = Menu::of(idx(band.kind), shape.name(), &[]);
        kind.widest = def.param(band.kind).map_or(0.0, |p| p.choices.iter().map(|c| text_w(c)).fold(kind.widest, f32::max));
        let slope_menu = Menu::of(slope.map_or(-1, idx), &slope_text, &[&slope_text, "48 dB/oct"]);
        (knobs, vec![Item::Picker(kind, "Type", false), Item::Picker(slope_menu, slope_name, slope.is_none())])
    }

    /// Channel EQ: the held picture, the bands and Listen in the header; the selected band, its
    /// own shape beside its Type and Slope, then the output below.
    pub(super) fn channel_eq_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let Some(View::Eq(v)) = def.layout.view else { return };
        let header = vec![
            vec![Head::ActSwitch(ACT_HOLD, self.win_held(d.id), "Hold view")],
            self.eq_bands(d, def, v),
            vec![Head::ActSwitch(ACT_LISTEN, self.eq_listens(d, def, v), "Listen")],
        ];
        self.eq_header(d, def, v, b, header);
        let (knobs, mut second) = self.eq_band_items(d, def, v);
        second.insert(0, Item::Picture(SQUARE));
        let y = b.y;
        let at = self.win_card(d, def, b, 26.0, vec![knobs, second, vec![Item::Knob(v.output, "Output", false), self.analyzer_menu(d)]]);
        Self::win_picture(b, self.eq_shape_card(d, def, v, b.accent, SQUARE * Z), at[0], y);
    }

    /// Depth EQ: the view, the bands, the selected band's switch and Listen in the header; its
    /// knobs, its Depth, its Type and Slope and the Output below the stage.
    pub(super) fn depth_eq_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let Some(View::Eq(v)) = def.layout.view else { return };
        let listen = Head::ActSwitch(ACT_LISTEN, self.eq_listens(d, def, v), "Listen");
        self.eq_header(d, def, v, b, vec![vec![Head::Views], self.eq_bands(d, def, v), vec![listen]]);
        let (knobs, pickers) = self.eq_band_items(d, def, v);
        let depth = Item::Knob(v.bands[self.eq_selected(d, v)].depth.unwrap_or_default(), "Depth", false);
        self.win_card(d, def, b, 26.0, vec![knobs, vec![depth], pickers, vec![Item::Knob(v.output, "Output", false)]]);
    }

    /// Character EQ: the bank and the bands in the header; the selected band, its Type and Slope
    /// and the output, then one of five sections.
    pub(super) fn character_eq_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let Some(View::Eq(v)) = def.layout.view else { return };
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let bank = Head::Menu(self.menu(d, def, v.bank.unwrap_or_default()), "Bank", BANK_W, false);
        self.eq_header(d, def, v, b, vec![vec![bank], self.eq_bands(d, def, v)]);
        let (mut knobs, pickers) = self.eq_band_items(d, def, v);
        knobs.insert(0, Item::ActSwitch(ACT_LISTEN, self.eq_listens(d, def, v), "Listen"));
        let auto = Item::Switch(v.auto_gain.unwrap_or("auto_gain"), "Auto Gain", false);
        let out = vec![Item::Knob(v.output, "Output", false), auto, self.analyzer_menu(d)];
        self.win_card(d, def, b, 14.0, vec![knobs, pickers, out]);

        // The section switch and the selected section's controls.
        let section = self.devices.wins.section.get(&d.id).copied().unwrap_or(0);
        let sel = self.eq_selected(d, v);
        let band = &v.bands[sel];
        let sections = vec![Item::ActionPills(ACT_SECTION, vec!["Band", "Dynamics", "Warmth", "Valve", "Tame"], section, "Section", false)];
        let n = sel + 1;
        // Parameter ids are static strings of the definition: find the selected band's.
        let pid = |suffix: &str| -> &'static str {
            let want = format!("band{n}_{suffix}");
            def.params.iter().find(|p| p.id == want).map_or("", |p| p.id)
        };
        let clusters: Vec<Vec<Item>> = match section {
            1 => {
                let dyn_on = band.dyn_on.is_some_and(|p| val(p) >= 0.5);
                let auto_on = val(pid("dyn_auto")) >= 0.5;
                vec![
                    sections,
                    vec![
                        Item::Switch(band.dyn_on.unwrap_or(""), "Dynamic", false),
                        Item::Knob(band.dyn_range.unwrap_or(""), "Range", !dyn_on),
                    ],
                    vec![
                        Item::Switch(pid("dyn_auto"), "Auto", !dyn_on),
                        Item::Knob(pid("dyn_thresh"), "Threshold", !dyn_on || auto_on),
                        Item::Knob(pid("dyn_attack"), "Attack", !dyn_on),
                        Item::Knob(pid("dyn_release"), "Release", !dyn_on),
                    ],
                ]
            }
            2 => vec![
                sections,
                vec![
                    Item::Knob("warmth_amount", "Warmth", false),
                    Item::Pills("warmth_slope", vec![("6 dB/oct", 0.0), ("12 dB/oct", 1.0)], "Slope", false),
                    Item::Knob("warmth_tail", "Tail", false),
                ],
            ],
            3 => vec![
                sections,
                vec![
                    Item::Switch("valve_enabled", "Valve", false),
                    Item::Knob("valve_trim", "Trim", false),
                    Item::Knob("valve_mix", "Mix", false),
                ],
                vec![Item::Pills("oversampling", vec![("2x", 0.0), ("4x", 1.0)], "Oversampling", false)],
            ],
            4 => {
                let t = self.devices.wins.tame_band.get(&d.id).copied().unwrap_or(0).min(3);
                let tid = |suffix: &str| -> &'static str {
                    let want = format!("tame{}_{suffix}", t + 1);
                    def.params.iter().find(|p| p.id == want).map_or("", |p| p.id)
                };
                let t_on = val(tid("enabled")) >= 0.5;
                vec![
                    sections,
                    vec![Item::Switch("tame_enabled", "Tame", false), Item::Knob("tame_amount", "Amount", false)],
                    vec![
                        Item::ActionPills(ACT_TAME_BAND, vec!["1", "2", "3", "4"], t, "Weighting", false),
                        Item::Switch(tid("enabled"), "On", false),
                        Item::Knob(tid("freq"), "Freq", !t_on),
                        Item::Knob(tid("q"), "Width", !t_on),
                        Item::Knob(tid("weight"), "Weight", !t_on),
                    ],
                ]
            }
            _ => {
                let shape = v.shape(val(band.kind));
                let bell = shape == Shape::Bell;
                // Overshoot shapes the corner of shelves and passes only.
                let corner = matches!(shape, Shape::LowShelf | Shape::HighShelf | Shape::HighPass | Shape::LowPass);
                vec![
                    sections,
                    vec![
                        Item::Knob(band.overshoot.unwrap_or(""), "Overshoot", !corner),
                        Item::Switch(band.prop_q.unwrap_or(""), "Prop Q", !bell),
                    ],
                    // Band drive saturates bells and shelves only.
                    vec![Item::ActionPills(
                        ACT_DRIVE,
                        vec!["Off", "Low", "Medium", "High"],
                        drive_step(val(pid("drive"))),
                        "Drive",
                        !matches!(shape, Shape::Bell | Shape::LowShelf | Shape::HighShelf),
                    )],
                ]
            }
        };
        self.win_card(d, def, b, 14.0, clusters);
    }
}
