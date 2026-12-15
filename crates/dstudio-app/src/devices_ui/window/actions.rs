//! What a window's pills and menus do.

use super::{
    ACT_ANALYZER, ACT_BAND_ON, ACT_DELAY_BAND, ACT_DRIVE, ACT_HOLD, ACT_LISTEN, ACT_LOUD_RESET, ACT_MB_BAND, ACT_SECTION, ACT_SEED,
    ACT_SELECT_BAND, ACT_SPAN, ACT_SPEC_RESET, ACT_TAME_BAND, ACT_TARGET, ACT_VIEW, Analyzer, DRIVE_STEPS,
};
use crate::controller::Controller;
use crate::devices_ui::window_dynamics::TARGETS;
use dstudio_core::builtin::View;
use dstudio_core::{Command, DeviceId};

impl Controller {
    /// Choice pill of a window: a type pill that shares a mode switch picks through it
    /// (Auto Filter: LP..Notch leave DJ mode, DJ enters it); the rest set the choice.
    pub fn win_choice(&mut self, device: DeviceId, index: i32, choice: i32) {
        let Some((_, def)) = self.panel_def(device) else { return };
        let Some(p) = usize::try_from(index).ok().and_then(|i| def.params.get(i)) else { return };
        let mode = def.layout.picker.iter().find_map(|c| match c {
            dstudio_core::builtin::Control::ModeDropdown { param: q, mode } if *q == p.id => def.index_of(mode),
            _ => None,
        });
        match mode {
            Some(m) if choice as usize >= p.choices.len() => self.panel_pick_mode(device, m),
            Some(_) => self.panel_pick_param(device, index as usize, choice as f32),
            None => self.panel_choice(device, index, choice),
        }
    }

    /// Window-only actions (sections, band latches, band menu picks).
    pub fn win_action(&mut self, device: DeviceId, action: i32, value: i32) {
        let Some((d, def)) = self.panel_def(device) else { return };
        let eqv = match def.layout.view {
            Some(View::Eq(v)) => Some(v),
            _ => None,
        };
        match (action, eqv) {
            (ACT_SECTION, _) => {
                self.devices.wins.section.insert(device, value.clamp(0, 4) as usize);
            }
            (ACT_TAME_BAND, _) => {
                self.devices.wins.tame_band.insert(device, value.clamp(0, 3) as usize);
            }
            (ACT_DRIVE, Some(v)) => {
                let sel = self.eq_selected(d, v);
                let want = format!("band{}_drive", sel + 1);
                let Some(p) = def.params.iter().find(|p| p.id == want) else { return };
                let value = DRIVE_STEPS[value.clamp(0, 3) as usize];
                self.panel_commit(Command::SetDeviceParam { device, param: p.id.into(), value });
            }
            (ACT_ANALYZER, _) => {
                let view = Analyzer::ALL[value.clamp(0, 2) as usize];
                self.devices.wins.analyzer.insert(device, view);
                let _ = self.engine.builtin_set_spectrum(device.0, view.engine_mode());
            }
            (ACT_SEED, _) => {
                let Some(p) = def.param("seed") else { return };
                let span = (p.max - p.min + 1.0).round() as i32;
                let cur = def.value(d, p).round() as i32 - p.min as i32;
                let step = if value < 0 { -1 } else { 1 };
                let next = p.min + (cur + step).rem_euclid(span) as f32;
                self.panel_commit(Command::SetDeviceParam { device, param: p.id.into(), value: next });
            }
            (ACT_TARGET, _) => {
                self.devices.wins.target.insert(device, value.clamp(0, TARGETS.len() as i32 - 1) as usize);
            }
            (ACT_VIEW, _) => self.card_view_select(device, value),
            (ACT_DELAY_BAND, _) => self.set_delay_band(device, value.clamp(0, 5) as usize),
            (ACT_MB_BAND, _) => {
                self.devices.panel.views.entry(device).or_default().band = value.clamp(0, 2) as usize;
            }
            (ACT_LOUD_RESET, _) => {
                let now = self.win_now();
                self.devices.wins.loud_from.insert(device, now);
            }
            (ACT_SPAN, _) => {
                let span = crate::devices_ui::window_dynamics::SPANS[value.clamp(0, 2) as usize];
                self.devices.wins.span.insert(device, span);
            }
            (ACT_SPEC_RESET, _) => {
                self.devices.wins.spec.remove(&device);
            }
            (ACT_HOLD, _) => {
                if !self.devices.wins.held.remove(&device) {
                    self.devices.wins.held.insert(device);
                }
            }
            (ACT_BAND_ON, Some(_)) => self.panel_eq(device, 1, 0),
            (ACT_SELECT_BAND, Some(_)) => self.panel_eq(device, 0, value),
            (ACT_LISTEN, Some(v)) => {
                let sel = self.eq_selected(d, v);
                let Some(p) = def.param("listen") else { return };
                let cur = def.value(d, p).round() as usize;
                let next = if cur == sel + 1 { 0.0 } else { (sel + 1) as f32 };
                self.panel_commit(Command::SetDeviceParam { device, param: p.id.into(), value: next });
            }
            _ => return,
        }
        self.ui_dirty = true;
    }

    /// Analyser view menu rows (panel-menu code MENU_ANALYZER): Post, Pre, Off.
    pub(crate) fn win_analyzer_rows(&self, device: DeviceId) -> crate::devices_ui::modulation::MenuRows {
        let view = self.devices.wins.analyzer.get(&device).copied().unwrap_or_default();
        [Analyzer::Post, Analyzer::Pre, Analyzer::Off]
            .into_iter()
            .map(|a| {
                let i = Analyzer::ALL.iter().position(|x| *x == a).unwrap_or(1) as i32;
                (
                    a.label().to_string(),
                    if a == view { "\u{2713}".to_string() } else { String::new() },
                    Some(crate::devices::MenuPick::Window(device, ACT_ANALYZER, i)),
                    false,
                )
            })
            .collect()
    }

    /// Band picker menu rows (panel-menu code MENU_BANDS).
    pub(crate) fn win_band_rows(&self, device: DeviceId) -> Option<crate::devices_ui::modulation::MenuRows> {
        let (d, def) = self.panel_def(device)?;
        let Some(View::Eq(v)) = def.layout.view else { return None };
        let sel = self.eq_selected(d, v);
        Some(
            (0..v.bands.len())
                .map(|i| {
                    (
                        format!("Band {}", i + 1),
                        if i == sel { "\u{2713}".to_string() } else { String::new() },
                        Some(crate::devices::MenuPick::Window(device, ACT_SELECT_BAND, i as i32)),
                        false,
                    )
                })
                .collect(),
        )
    }
}
