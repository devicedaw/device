//! Auto Filter's window.

use super::controls::Head;
use super::{Builder, Item, PILL_CHOICE};
use crate::controller::Controller;
use dstudio_core::Device;
use dstudio_core::builtin::DeviceDef;

impl Controller {
    /// The response, the slope and the LFO in the header; the filter, its envelope, its LFO, then
    /// Mix and Output below.
    pub(super) fn auto_filter_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let dj = val("mode") >= 0.5;
        let kind = val("filter_type").round() as i32;
        let types = ["LP", "HP", "BP", "Notch", "DJ"]
            .iter()
            .enumerate()
            .map(|(i, l)| (l.to_string(), if i == 4 { dj } else { !dj && kind == i as i32 }, i as i32))
            .collect();
        let filter = def.index_of("filter_type").map_or(-1, |i| i as i32);
        let slope = def.index_of("slope").map_or(-1, |i| i as i32);
        let steep = val("slope") >= 0.5;
        let slopes = vec![("12 dB/oct".to_string(), !steep, 0), ("24 dB/oct".to_string(), steep, 1)];
        self.win_header(
            d,
            def,
            b,
            vec![
                vec![Head::Pills(PILL_CHOICE, filter, types, "", 8.0)],
                vec![Head::Pills(PILL_CHOICE, slope, slopes, "", 8.0)],
                vec![Head::Menu(self.menu(d, def, "lfo_shape"), "LFO", 0.0, dj), Head::Choice("lfo_sync", "")],
            ],
        );
        let corner = if dj { "dj_position" } else { "frequency" };
        let rate = if val("lfo_sync") >= 0.5 { "lfo_rate_sync" } else { "lfo_rate_free" };
        let clusters = vec![
            vec![Item::Knob(corner, "Freq", false), Item::Knob("resonance", "Reso", false), Item::Knob("drive", "Drive", false)],
            vec![Item::Knob("env_amount", "Env", dj), Item::Knob("env_attack", "Attack", dj), Item::Knob("env_release", "Release", dj)],
            vec![Item::Knob("lfo_amount", "LFO", dj), Item::Knob(rate, "Rate", dj), Item::Knob("lfo_stereo", "Stereo", dj)],
            vec![Item::Knob("mix", "Mix", false), Item::Knob("output_gain", "Output", false)],
        ];
        self.win_card(d, def, b, 26.0, clusters);
    }
}
