//! Device cards and their windows: panels, custom views, analyzers, modulation, chains, and the Synth and sampler cards.

pub(crate) mod add_panel;
pub(crate) mod analyzer_views;
pub(crate) mod browser_tree;
pub(crate) mod canvas;
pub(crate) mod chain_gaps;
pub(crate) mod chain_presets;
pub(crate) mod device_menu;
pub(crate) mod devminimap;
pub(crate) mod editors;
pub(crate) mod effect_select;
pub(crate) mod fields;
pub(crate) mod gain_scope;
pub(crate) mod modulation;
pub(crate) mod panel;
pub(crate) mod panel_fields;
pub(crate) mod panel_graph;
pub(crate) mod panel_multiband;
pub(crate) mod sampler_panel;
pub(crate) mod shape_rack;
pub(crate) mod stage;
pub(crate) mod synth;
pub(crate) mod views;
pub(crate) mod window;
pub(crate) mod window_dynamics;
pub(crate) mod window_fields;
pub(crate) mod window_multiband;
pub(crate) mod window_shaper;
pub(crate) mod window_spectrum;
pub(crate) mod window_wave;
pub(crate) mod window_widener;

use slint::{ModelRc, VecModel};
use std::rc::Rc;

/// A Slint list model over `v`, for handing a freshly built list to a property.
pub(crate) fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(v)))
}
