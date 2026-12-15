//! Built-in "Synth" instrument panel (bottom panel, Devices tab, instrument
//! tracks): the synth-v2 device (dstudio_core::builtin::synth_v2) with its nine
//! pages, the modulation sources drawer, the modulation matrix, macros and the
//! four effect slots.
//!
//! Every control is a parameter of the track's Synth device, addressed by its
//! index in the definition (Studio.synth-params is indexed the same way).
//! Continuous drags send live values to the engine (se_builtin_set_param, no
//! model change) and commit ONE Command::SetDeviceParam on release (a
//! Batch of them when a gesture moves several parameters); switches, resets,
//! presets and route / mapping edits are single commands, so every gesture is
//! one undo step.
//!
//! The submodules lay the pages out (ui/synth.slint only draws element kinds) and
//! compute the pictures (oscillator waves, filter response, envelopes, LFOs,
//! glide, unison field, effect curves) as SVG paths from the current values.
//! They are drawing models of our own DSP (engine/src/devices/synth_v2.cpp),
//! not measurements.

mod edits;
mod effect_pictures;
mod layout;
mod modulation;
mod pictures;

pub use layout::act;
pub use modulation::{mappings, routes};
pub use pictures::displays;

use crate::controller::{BottomTab, Controller, card_color, sync_model};
use crate::{
    DeviceCard, MenuItem, Studio, SynthFaderItem, SynthKnobItem, SynthLabel, SynthLatchItem, SynthMapRow, SynthParam, SynthPillItem,
    SynthRouteRow, SynthScopeItem, SynthSegItem, SynthTextItem,
};
use dstudio_core::builtin::synth_v2::{self as sv, SYNTH_V2};
use dstudio_core::builtin::{DevicePreset, ParamDef};
use dstudio_core::{DeviceId, TrackId, TrackKind};
use layout::{Ctx, layout};
use modulation::{LiveMod, fx_types};
use slint::{Color, ModelRc, VecModel};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

/// Category list (left column), in order.
pub const PAGES: [&str; 9] = ["Oscillators", "Sub & Noise", "Filter", "Envelopes", "LFOs", "Modulation", "Macros", "Voice", "Effects"];

pub mod page {
    pub const OSC: usize = 0;
    pub const SUB_NOISE: usize = 1;
    pub const FILTER: usize = 2;
    pub const ENV: usize = 3;
    pub const LFO: usize = 4;
    pub const MODULATION: usize = 5;
    pub const MACROS: usize = 6;
    pub const VOICE: usize = 7;
    pub const EFFECTS: usize = 8;
}

/// Picture slots (Studio.synth-displays).
pub mod disp {
    pub const OSC1: usize = 0;
    pub const OSC2: usize = 1;
    pub const SUB: usize = 2;
    pub const NOISE: usize = 3;
    pub const FILTER: usize = 4;
    pub const FILTER_MOD: usize = 5;
    pub const AMP_ENV: usize = 6;
    pub const ENV2: usize = 7;
    pub const LFO1: usize = 8;
    pub const LFO2: usize = 9;
    pub const GLIDE: usize = 10;
    pub const UNISON: usize = 11;
    pub const FX_CURVE: usize = 12;
    pub const FX_WAVE: usize = 13;
    pub const COUNT: usize = 14;
}

/// Picture sizes in points (path viewbox = element size). The card is drawn
/// at a scale of 0.844.
pub const DISP_W: f32 = 245.0;
pub const WIDE_W: f32 = 295.5;
pub const DISP_H: f32 = 128.0;
pub const FX_CURVE_W: f32 = 136.0;
pub const FX_GAP: f32 = 4.0;
pub const FX_WAVE_W: f32 = 418.0;

/// Module origins, the separator and the rows of the two-module pages.
const M1: f32 = 117.5;
const M2: f32 = 434.5;
const SPLIT: f32 = 424.5;
const HEAD_Y: f32 = 32.0;
const PIC_Y: f32 = 57.5;
const KNOB_Y: f32 = 212.0;
const FADER_DX: f32 = 273.3;
const FADER_Y: f32 = 61.5;

/// Dial columns: four per module (75.5 pt apart) or five (60 pt apart).
fn col4(m: f32, i: usize) -> f32 {
    m + 35.0 + 75.5 * i as f32
}
fn col5(m: f32, i: usize) -> f32 {
    m + 27.5 + 60.0 * i as f32
}

/// Mod drawer colours by source index (None first).
pub const SOURCE_COLORS: [u32; 10] = [0x6f7075, 0xa271b3, 0xc9708f, 0xd9c96a, 0x5fb5a3, 0xd8875a, 0x9cbf63, 0x6b98d8, 0x7fb0d0, 0xc8c8cc];
/// Macro colour (knob values, mapping ranges, the selection ring).
pub const MACRO_COLOR: u32 = 0xe9799a;

pub const MENU_ROW: f32 = 20.5;
pub const MENU_PAD: f32 = 4.0;

/// Parameter index by id (the definition is static).
pub fn ix(id: &str) -> usize {
    static MAP: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    MAP.get_or_init(|| SYNTH_V2.params.iter().enumerate().map(|(i, p)| (p.id, i)).collect())
        .get(id)
        .copied()
        .unwrap_or_else(|| panic!("synth-v2 has no parameter {id}"))
}

fn pdef(i: usize) -> &'static ParamDef {
    &SYNTH_V2.params[i]
}

fn rgb(c: u32) -> Color {
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// What an open popup list edits.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuTarget {
    Presets,
    /// The choices of a parameter.
    Choice(usize),
    /// Env 2 / LFO n "Targets" (source index).
    Targets(usize),
    /// Free / Sync of a sync parameter.
    Timebase(usize),
    AddMapping,
    MacroName(usize),
    /// Right click on a control: macros and modulation for one parameter.
    Knob(usize),
    RouteSource(usize),
    RouteTarget(usize),
    AddRoute,
    FxType(usize),
}

#[derive(Debug, Clone)]
pub struct SynthMenu {
    pub target: MenuTarget,
    pub pos: (f32, f32),
    pub w: f32,
    /// (label, check / hint, action; None = group heading) rows.
    rows: Vec<(String, String, Option<MenuAction>)>,
}

#[derive(Debug, Clone, PartialEq)]
enum MenuAction {
    Preset(usize),
    Set(Vec<(usize, f32)>),
    Page(usize),
    /// Show (or create) the automation lane of this parameter.
    Automate(usize),
}

/// Values heard by the engine during a gesture, not yet a command:
/// (parameter, value before the gesture, current value).
#[derive(Debug, Clone)]
struct Live {
    device: DeviceId,
    vals: Vec<(usize, f32, f32)>,
}

/// A drag in a picture: the handle and the values it started from.
#[derive(Debug, Clone)]
struct ScopeDrag {
    slot: usize,
    handle: usize,
    start: (f32, f32),
    norms: Vec<(usize, f32)>,
}

/// A source chip pressed in the drawer: start point, pointer, dragging.
#[derive(Debug, Clone, Copy)]
struct RailDrag {
    src: usize,
    start: (f32, f32),
    pos: (f32, f32),
    dragging: bool,
}

/// First live-modulation readout of the synth (one per modulation target).
const RO_MOD: usize = 20;
/// Source value readouts follow the per-target ones: Env 2 through Random.
const SOURCES: usize = 9;

#[derive(Debug, Default)]
pub struct SynthUi {
    pub page: usize,
    pub menu: Option<SynthMenu>,
    /// Effects page tab (1..=4).
    pub fx_slot: usize,
    pub macro_sel: usize,
    /// Lit source (its targets get a ring), 0 = none.
    pub lit: usize,
    live: Option<Live>,
    scope: Option<ScopeDrag>,
    rail: Option<RailDrag>,
    /// Dial centres of the page last laid out (drop targets for the drawer).
    knob_pos: Vec<(usize, f32, f32)>,
    /// What the page models were last built from.
    pushed: Option<(Vec<f32>, [usize; 4], u32, Option<String>, u32)>,
    models: Option<Models>,
    /// Live modulation per target (engine readouts), empty at rest.
    mods: Vec<f32>,
    /// Each source's live value (engine readouts, Env 2 first), empty at rest.
    srcs: Vec<f32>,
    /// What the pictures were last drawn from (values with live modulation, page, slot, bpm).
    drawn: Option<(Vec<f32>, usize, usize, u32)>,
}

impl SynthUi {
    /// Forget a gesture in progress (undo, redo, track change).
    pub fn drop_gesture(&mut self) {
        self.live = None;
        self.scope = None;
        self.rail = None;
    }
}

/// Persistent row models (rows update in place, so a dragged element keeps its state).
struct Models {
    labels: Rc<VecModel<SynthLabel>>,
    knobs: Rc<VecModel<SynthKnobItem>>,
    faders: Rc<VecModel<SynthFaderItem>>,
    pills: Rc<VecModel<SynthPillItem>>,
    texts: Rc<VecModel<SynthTextItem>>,
    segs: Rc<VecModel<SynthSegItem>>,
    scopes: Rc<VecModel<SynthScopeItem>>,
    latches: Rc<VecModel<SynthLatchItem>>,
    routes: Rc<VecModel<SynthRouteRow>>,
    maps: Rc<VecModel<SynthMapRow>>,
}

impl std::fmt::Debug for Models {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Models")
    }
}

/// Row models of a window, handed to Slint once.
fn new_models(s: &Studio) -> Models {
    let m = Models {
        labels: Rc::new(VecModel::default()),
        knobs: Rc::new(VecModel::default()),
        faders: Rc::new(VecModel::default()),
        pills: Rc::new(VecModel::default()),
        texts: Rc::new(VecModel::default()),
        segs: Rc::new(VecModel::default()),
        scopes: Rc::new(VecModel::default()),
        latches: Rc::new(VecModel::default()),
        routes: Rc::new(VecModel::default()),
        maps: Rc::new(VecModel::default()),
    };
    s.set_synth_labels(ModelRc::from(m.labels.clone()));
    s.set_synth_knobs(ModelRc::from(m.knobs.clone()));
    s.set_synth_faders(ModelRc::from(m.faders.clone()));
    s.set_synth_pills(ModelRc::from(m.pills.clone()));
    s.set_synth_texts(ModelRc::from(m.texts.clone()));
    s.set_synth_segs(ModelRc::from(m.segs.clone()));
    s.set_synth_scopes(ModelRc::from(m.scopes.clone()));
    s.set_synth_latches(ModelRc::from(m.latches.clone()));
    s.set_synth_routes(ModelRc::from(m.routes.clone()));
    s.set_synth_map_rows(ModelRc::from(m.maps.clone()));
    m
}

impl Controller {
    /// The Synth device the Devices tab shows (selected instrument track).
    pub fn synth_device(&self) -> Option<DeviceId> {
        let t = self.selected_track.and_then(|t| self.project().track(t))?;
        if t.kind != TrackKind::Instrument || self.bottom_tab != BottomTab::Devices {
            return None;
        }
        let d = t.instrument_plugin.as_ref()?;
        (dstudio_core::builtin::def_of(d).is_some_and(|def| def.id == SYNTH_V2.id)).then_some(d.id)
    }

    /// The instrument track whose Synth the Devices tab shows.
    pub fn synth_track(&self) -> Option<TrackId> {
        self.synth_device().and(self.selected_track)
    }

    /// Current values (live gesture values included).
    pub fn synth_values(&self) -> Option<(DeviceId, Vec<f32>)> {
        let id = self.synth_device()?;
        let mut v = SYNTH_V2.values(self.project().device(id)?);
        if let Some(live) = self.synth.live.as_ref().filter(|l| l.device == id) {
            for &(i, _, x) in &live.vals {
                v[i] = x;
            }
        }
        Some((id, v))
    }

    /// Engine readouts -> live modulation of the synth's pictures (called with the panel meters).
    /// Readout order (engine/src/devices/synth_v2.cpp): 20 status values, then one per target.
    pub(crate) fn synth_poll(&mut self) {
        let Some(id) = self.synth_device() else {
            self.synth.mods.clear();
            self.synth.srcs.clear();
            return;
        };
        let mut out = Vec::new();
        let ro_src = RO_MOD + sv::MOD_TARGETS.len();
        let quantize = |r: &[f32]| -> Vec<f32> {
            let q: Vec<f32> = r.iter().map(|m| (m * 1000.0).round() / 1000.0).collect();
            if q.iter().all(|m| *m == 0.0) { Vec::new() } else { q }
        };
        let (mods, srcs) = match self.engine.builtin_readouts(id.0, &mut out) {
            Ok(()) if out.len() >= ro_src + SOURCES => (quantize(&out[RO_MOD..ro_src]), quantize(&out[ro_src..ro_src + SOURCES])),
            _ => (Vec::new(), Vec::new()),
        };
        if mods != self.synth.mods || srcs != self.synth.srcs {
            self.synth.mods = mods;
            self.synth.srcs = srcs;
            self.ui_dirty = true;
        }
    }

    /// The synth's parameter values with the live modulation the pictures draw
    /// (oscillator pitch, shape, level and cross FM), as the engine applies it.
    fn picture_values(&self, v: &[f32]) -> Vec<f32> {
        let mut pv = v.to_vec();
        let m = |t: &str| sv::MOD_TARGETS.iter().position(|x| *x == t).and_then(|i| self.synth.mods.get(i)).copied().unwrap_or(0.0);
        for (id, t) in [
            ("osc1_shape", "Osc 1 Shape"),
            ("osc2_shape", "Osc 2 Shape"),
            ("osc1_level", "Osc 1 Level"),
            ("osc2_level", "Osc 2 Level"),
            ("cross_fm", "Cross FM"),
        ] {
            pv[ix(id)] = (v[ix(id)] + m(t)).clamp(0.0, 1.0);
        }
        pv[ix("osc1_semi")] += m("Osc 1 Pitch");
        pv[ix("osc2_semi")] += m("Osc 2 Pitch");
        pv
    }

    /// Draw the page's pictures; returns their labels.
    fn synth_pictures(&mut self, v: &[f32], bpm: f32) -> Vec<SynthLabel> {
        let pv = self.picture_values(v);
        let (pictures, labels) = displays(&pv, bpm, self.synth.page, self.synth.fx_slot);
        sync_model(&self.synth_displays_model, pictures);
        self.synth.drawn = Some((pv, self.synth.page, self.synth.fx_slot, bpm.to_bits()));
        labels
    }

    /// Redraw only the pictures when the live modulation moved them.
    fn synth_pictures_changed(&mut self, v: &[f32], bpm: f32) -> Option<Vec<SynthLabel>> {
        let pv = self.picture_values(v);
        if self.synth.drawn.as_ref() == Some(&(pv, self.synth.page, self.synth.fx_slot, bpm.to_bits())) {
            return None;
        }
        Some(self.synth_pictures(v, bpm))
    }

    /// Synth device view models -> Slint.
    pub fn push_synth(&mut self, s: &Studio) {
        let vals = self.synth_values();
        s.set_synth_visible(vals.is_some());
        s.set_synth_page(self.synth.page as i32);
        let Some((device, v)) = vals else {
            s.set_synth_menu_open(false);
            s.set_synth_ghost_show(false);
            return;
        };
        self.synth.fx_slot = self.synth.fx_slot.clamp(1, 4);
        let Some(d) = self.project().device(device) else { return };
        let (enabled, preset) = (self.device_on_now(d), d.preset.clone());
        let accent = self.project().find_device(device).map_or(rgb(0x439b94), |(ti, _)| card_color(self.project().tracks[ti].color));
        let bpm = self.bpm_now() as f32;
        // The dials' rings follow the live modulation, so it is part of what the page is built from.
        let built_from: Vec<f32> = v
            .iter()
            .chain(&self.synth.mods)
            .chain(&self.synth.srcs)
            .copied()
            .chain([self.synth.mods.len() as f32, self.synth.srcs.len() as f32])
            .collect();
        let key = (
            built_from,
            [self.synth.page, self.synth.fx_slot, self.synth.macro_sel, self.synth.lit],
            accent.as_argb_encoded(),
            preset.clone(),
            bpm.to_bits(),
        );
        if self.synth.pushed.as_ref() != Some(&key) {
            let modified = preset.as_deref().and_then(|name| SYNTH_V2.factory.iter().find(|f| f.name == name)).is_some_and(|f| {
                let want = DevicePreset::factory(&SYNTH_V2, f).load_values(&SYNTH_V2);
                SYNTH_V2.params.iter().enumerate().any(|(i, p)| want.get(p.id).is_some_and(|w| (w - v[i]).abs() > 1e-4 * (1.0 + w.abs())))
            });
            s.set_synth_preset(match &preset {
                Some(n) if modified => format!("{n} (modified)").into(),
                Some(n) => n.clone().into(),
                None => "Init".into(),
            });
            let params: Vec<SynthParam> = SYNTH_V2
                .params
                .iter()
                .zip(&v)
                .map(|(p, &x)| SynthParam { norm: p.to_normalized(x), text: p.format(x).into(), bipolar: p.is_bipolar(), auto: false })
                .collect();
            sync_model(&self.synth_params_model, params);
            let live = LiveMod { mods: &self.synth.mods, srcs: &self.synth.srcs };
            let c = Ctx { v: &v, routes: routes(&v), maps: mappings(&v), fx: fx_types(&v), accent, lit: self.synth.lit, live };
            let g = layout(&c, self.synth.page, self.synth.fx_slot, self.synth.macro_sel);
            let labels = self.synth_pictures(&v, bpm);
            self.synth.knob_pos = g
                .knobs
                .iter()
                .map(|k| (k.idx as usize, k.x, k.y))
                .chain(g.faders.iter().map(|f| (f.idx as usize, f.x, f.y + 45.0)))
                .collect();
            s.set_synth_split(g.split);
            s.set_synth_add_y(g.add_y);
            s.set_synth_add_show(g.add_show);
            if self.synth.models.is_none() {
                self.synth.models = Some(new_models(s));
            }
            if let Some(m) = &self.synth.models {
                sync_model(&m.labels, labels);
                sync_model(&m.knobs, g.knobs);
                sync_model(&m.faders, g.faders);
                sync_model(&m.pills, g.pills);
                sync_model(&m.texts, g.texts);
                sync_model(&m.segs, g.segs);
                sync_model(&m.scopes, g.scopes);
                sync_model(&m.latches, g.latches);
                sync_model(&m.routes, g.routes);
                sync_model(&m.maps, g.maps);
            }
            self.synth.pushed = Some(key);
        } else if let Some(labels) = self.synth_pictures_changed(&v, bpm)
            && let Some(m) = &self.synth.models
        {
            sync_model(&m.labels, labels);
        }
        s.set_synth_enabled(enabled);
        // The shared card header (and the folded strip) read the Synth as a device card.
        let folded = self.project().device(device).is_some_and(|d| d.folded);
        s.set_synth_card(DeviceCard {
            id: device.0 as i32,
            name: "Synth".into(),
            builtin: true,
            instrument: true,
            swappable: true,
            enabled,
            folded,
            width: if folded { crate::devices_ui::modulation::FOLDED_W } else { crate::devices::SYNTH_W },
            accent,
            accent_light: crate::devices_ui::modulation::is_light(accent),
            accent_text: crate::devices_ui::modulation::accent_text(accent),
            preset: s.get_synth_preset(),
            ..Default::default()
        });
        s.set_synth_lit(self.synth.lit as i32);
        s.set_synth_lit_color(rgb(SOURCE_COLORS[self.synth.lit.min(9)]));
        s.set_synth_macro_sel(self.synth.macro_sel as i32);
        let ghost = self.synth.rail.filter(|r| r.dragging);
        s.set_synth_ghost_show(ghost.is_some());
        if let Some(r) = ghost {
            s.set_synth_ghost_x(r.pos.0);
            s.set_synth_ghost_y(r.pos.1);
            s.set_synth_ghost_src(r.src as i32);
        }
        s.set_synth_menu_open(self.synth.menu.is_some());
        if let Some(m) = &self.synth.menu {
            let grouped = m.rows.iter().any(|r| r.2.is_none());
            let rows: Vec<MenuItem> = m
                .rows
                .iter()
                .enumerate()
                .map(|(k, (label, hint, a))| MenuItem {
                    swatch: Default::default(),
                    label: label.clone().into(),
                    shortcut: hint.clone().into(),
                    enabled: a.is_some(),
                    separator: a.is_none() && k > 0,
                    submenu: grouped && a.is_some(),
                    y: MENU_PAD + k as f32 * MENU_ROW,
                })
                .collect();
            s.set_synth_menu_h(MENU_PAD * 2.0 + rows.len() as f32 * MENU_ROW);
            sync_model(&self.synth_menu_model, rows);
            s.set_synth_menu_x(m.pos.0);
            s.set_synth_menu_y(m.pos.1);
            s.set_synth_menu_w(m.w);
        }
    }
}

#[cfg(test)]
mod tests;
