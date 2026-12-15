//! Edits: the gestures, pills and menus of the panel, each ending in one command.

use super::layout::{act, short_name};
use super::modulation::{
    NAME_GROUPS, TARGET_GROUPS, default_amount, fx_types, group_of, mappings, page_of, routes, target_for, target_index,
};
use super::pictures::{env_span, freq_x};
use super::{DISP_H, DISP_W, Live, MenuAction, MenuTarget, PAGES, RailDrag, ScopeDrag, SynthMenu, WIDE_W, disp, ix, page, pdef};
use crate::controller::Controller;
use dstudio_core::builtin::synth_v2::{self as sv, SYNTH_V2};
use dstudio_core::{AutomationTarget, Command, DeviceId};
use std::collections::BTreeMap;

/// Changes that clear modulation slot n.
fn route_clear(n: usize) -> Vec<(usize, f32)> {
    let b = ix("mod1_source") + 4 * (n - 1);
    vec![(b, 0.0), (b + 1, 0.0), (b + 2, 0.0), (b + 3, 1.0)]
}

/// Changes that clear macro mapping n.
pub(super) fn map_clear(n: usize) -> Vec<(usize, f32)> {
    let b = ix("map1_macro") + 4 * (n - 1);
    vec![(b, 0.0), (b + 1, 0.0), (b + 2, 0.0), (b + 3, 1.0), (ix("map1_late_param") + n - 1, 0.0)]
}

/// Modulators (routes + macro) on a parameter.
fn sources_on(v: &[f32], i: usize) -> usize {
    let fx = fx_types(v);
    routes(v).iter().filter(|r| r.1 != 0 && target_index(r.2, fx) == Some(i)).count() + mappings(v).iter().filter(|m| m.2 == i).count()
}

/// A new route source -> target in the first free slot.
pub(super) fn route_add(v: &[f32], src: usize, t: usize) -> Result<Vec<(usize, f32)>, &'static str> {
    let rs = routes(v);
    if rs.iter().any(|r| r.1 == src && r.2 == t) {
        return Err("That source already modulates this target");
    }
    if let Some(i) = target_index(t, fx_types(v))
        && sources_on(v, i) >= sv::MAX_SOURCES_PER_TARGET
    {
        return Err("A Synth knob takes at most 3 modulation sources");
    }
    let n = (1..=sv::MOD_SLOTS).find(|n| !rs.iter().any(|r| r.0 == *n)).ok_or("Slots: Full")?;
    let b = ix("mod1_source") + 4 * (n - 1);
    Ok(vec![(b, src as f32), (b + 1, t as f32), (b + 2, default_amount(t)), (b + 3, 1.0)])
}

/// A new mapping of macro m (1..=8) onto parameter i: from the current value
/// to a quarter of the range away.
pub(super) fn map_add(v: &[f32], m: usize, i: usize) -> Result<Vec<(usize, f32)>, &'static str> {
    let maps = mappings(v);
    if maps.iter().any(|x| x.2 == i) {
        return Err("A Synth knob takes one macro");
    }
    if sources_on(v, i) >= sv::MAX_SOURCES_PER_TARGET {
        return Err("A Synth knob takes at most 3 modulation sources");
    }
    let (pc, late) = sv::map_choices_for(i).ok_or("That control can't be mapped")?;
    let n = (1..=sv::MAP_SLOTS).find(|n| !maps.iter().any(|x| x.0 == *n)).ok_or("Mappings: Full")?;
    let b = ix("map1_macro") + 4 * (n - 1);
    let cur = pdef(i).to_normalized(v[i]);
    let to = if cur + 0.25 <= 1.0 { cur + 0.25 } else { cur - 0.25 };
    Ok(vec![(b, m as f32), (b + 1, pc as f32), (b + 2, cur), (b + 3, to), (ix("map1_late_param") + n - 1, late as f32)])
}

/// Effect settings that belong to another type than the slot's.
pub(super) fn idle_fx_param(id: &str, fx: [usize; 4]) -> bool {
    let Some(rest) = id.strip_prefix("fx") else { return false };
    let Some(slot) = rest.get(..1).and_then(|s| s.parse::<usize>().ok()) else { return false };
    let name = rest.get(2..).unwrap_or("");
    let ty = sv::FX_TYPES[fx[(slot - 1).min(3)].min(10)].to_lowercase();
    !(name == "mix" || name.starts_with(&ty))
}

type Row = (String, String, Option<MenuAction>);

fn heading(t: impl Into<String>) -> Row {
    (t.into(), String::new(), None)
}

fn check(b: bool) -> String {
    if b { "\u{2713}".into() } else { String::new() }
}

impl Controller {
    /// One undo step: SetDeviceParam for one change, a Batch of them for
    /// several (the preset name stays). Returns false when nothing changed.
    fn synth_commit(&mut self, device: DeviceId, changes: Vec<(usize, f32)>) -> bool {
        let Some(d) = self.project().device(device) else { return false };
        let cur = SYNTH_V2.values(d);
        let mut params = BTreeMap::new();
        for (i, x) in changes {
            let x = pdef(i).snap(x);
            if x != cur[i] {
                params.insert(pdef(i).id.to_string(), x);
            } else {
                params.remove(pdef(i).id);
            }
        }
        if params.is_empty() {
            return false;
        }
        let mut commands: Vec<Command> =
            params.into_iter().map(|(param, value)| Command::SetDeviceParam { device, param, value }).collect();
        let cmd =
            if commands.len() == 1 { commands.remove(0) } else { Command::Batch { label: "Device Parameters Change".into(), commands } };
        self.doc.seal_coalescing();
        let ok = self.execute(cmd);
        self.doc.seal_coalescing();
        self.ui_dirty = true;
        ok
    }

    /// A value heard during a gesture (no model change yet).
    fn synth_live(&mut self, device: DeviceId, i: usize, x: f32) {
        let x = pdef(i).snap(x);
        // Automation: armed + playing records the move; an active lane blocks it (the knob follows the lane).
        if let Some(t) = self.synth_track()
            && self.auto_intercept(
                Some(t),
                AutomationTarget::Builtin { device, device_type: SYNTH_V2.id.into(), param: pdef(i).id.into() },
                x,
            )
        {
            return;
        }
        let start = self.project().device(device).map(|d| SYNTH_V2.value(d, pdef(i))).unwrap_or(x);
        let live = self.synth.live.get_or_insert_with(|| Live { device, vals: Vec::new() });
        if live.device != device {
            *live = Live { device, vals: Vec::new() };
        }
        match live.vals.iter_mut().find(|e| e.0 == i) {
            Some(e) if e.2 == x => return,
            Some(e) => e.2 = x,
            None => live.vals.push((i, start, x)),
        }
        let _ = self.engine.builtin_set_param(device.0, i as u32, x);
        self.ui_dirty = true;
    }

    /// Gesture end: the heard values become one command. False when no gesture was live.
    fn synth_live_end(&mut self) -> bool {
        let wrote =
            self.auto_write_end(|w| matches!(&w.target, AutomationTarget::Builtin { device_type, .. } if device_type == SYNTH_V2.id));
        if wrote {
            self.ui_dirty = true;
        }
        let Some(live) = self.synth.live.take() else { return wrote };
        let changes: Vec<(usize, f32)> = live.vals.iter().filter(|e| e.1 != e.2).map(|e| (e.0, e.2)).collect();
        if !self.synth_commit(live.device, changes) {
            for (i, start, _) in live.vals {
                let _ = self.engine.builtin_set_param(live.device.0, i as u32, start);
            }
        }
        self.ui_dirty = true;
        true
    }

    /// Escape: drop a drawer drag, a picture drag or the lit source.
    pub fn synth_cancel(&mut self) -> bool {
        if self.synth.rail.take().is_some_and(|r| r.dragging) || self.synth.scope.take().is_some() {
            if let Some(live) = self.synth.live.take() {
                for (i, start, _) in live.vals {
                    let _ = self.engine.builtin_set_param(live.device.0, i as u32, start);
                }
            }
            self.ui_dirty = true;
            return true;
        }
        if self.synth.lit != 0 {
            self.synth.lit = 0;
            self.ui_dirty = true;
            return true;
        }
        false
    }

    pub fn synth_page(&mut self, page: usize) {
        self.synth.page = page.min(PAGES.len() - 1);
        self.synth.menu = None;
        self.ui_dirty = true;
    }

    pub fn synth_macro_select(&mut self, m: usize) {
        self.synth.macro_sel = m.min(sv::MACROS - 1);
        self.ui_dirty = true;
    }

    /// Dial / fader / bar drag (control position 0..1): heard only.
    pub fn synth_param(&mut self, i: usize, norm: f32) {
        let Some(device) = self.synth_device() else { return };
        let Some(p) = SYNTH_V2.params.get(i) else { return };
        if let Some(m) = i.checked_sub(ix("macro1")).filter(|m| *m < sv::MACROS) {
            self.synth.macro_sel = m;
        }
        self.synth_live(device, i, p.from_normalized(norm.clamp(0.0, 1.0)));
    }

    /// Gesture end. A press on a lit control that didn't move detaches the lit source.
    pub fn synth_param_end(&mut self, i: usize, moved: bool) {
        if self.synth_live_end() {
            return;
        }
        if let Some(m) = i.checked_sub(ix("macro1")).filter(|m| *m < sv::MACROS) {
            self.synth.macro_sel = m;
            self.ui_dirty = true;
        }
        let (lit, Some((device, v))) = (self.synth.lit, self.synth_values()) else { return };
        if moved || lit == 0 {
            return;
        }
        let fx = fx_types(&v);
        if let Some(r) = routes(&v).into_iter().find(|r| r.1 == lit && target_index(r.2, fx) == Some(i)) {
            self.synth_commit(device, route_clear(r.0));
        }
    }

    /// Double-click: the definition's default (one step).
    pub fn synth_param_reset(&mut self, i: usize) {
        self.synth.live = None;
        let Some(device) = self.synth_device() else { return };
        if let Some(p) = SYNTH_V2.params.get(i) {
            self.synth_commit(device, vec![(i, p.default)]);
        }
    }

    pub fn synth_set(&mut self, i: usize, x: f32) {
        let Some(device) = self.synth_device() else { return };
        if i < SYNTH_V2.params.len() {
            self.synth_commit(device, vec![(i, x)]);
        }
    }

    /// On/off switches. Turning the delay's Link off copies the left time to the right first.
    pub fn synth_toggle(&mut self, i: usize) {
        let Some((device, v)) = self.synth_values() else { return };
        let Some(p) = SYNTH_V2.params.get(i) else { return };
        let on = v[i] < 0.5;
        let mut changes = vec![(i, if on { 1.0 } else { 0.0 })];
        if let Some(pre) = p.id.strip_suffix("_delay_link")
            && !on
        {
            for k in ["time", "note"] {
                changes.push((ix(&format!("{pre}_delay_{k}_r")), v[ix(&format!("{pre}_delay_{k}_l"))]));
            }
        }
        self.synth_commit(device, changes);
    }

    /// Remove button of a route (0) or a mapping (1).
    pub fn synth_remove(&mut self, kind: i32, slot: usize) {
        let Some(device) = self.synth_device() else { return };
        let changes = match kind {
            0 if (1..=sv::MOD_SLOTS).contains(&slot) => route_clear(slot),
            1 if (1..=sv::MAP_SLOTS).contains(&slot) => map_clear(slot),
            _ => return,
        };
        self.synth_commit(device, changes);
    }

    pub fn synth_bypass(&mut self) {
        let Some(d) = self.synth_device().and_then(|id| self.project().device(id)) else { return };
        let (device, enabled) = (d.id, !d.enabled);
        if let Some((t, target)) = self.device_on_target(device)
            && self.auto_switch(Some(t), target, d.enabled)
        {
            self.ui_dirty = true;
            return;
        }
        self.doc.seal_coalescing();
        self.execute(Command::SetDeviceEnabled { device, enabled });
        self.ui_dirty = true;
    }

    pub fn synth_preset_step(&mut self, dir: i32) {
        if let Some(d) = self.synth_device() {
            self.synth.live = None;
            self.panel_preset_step(d, dir);
        }
    }

    fn synth_open(&mut self, target: MenuTarget, x: f32, y: f32, w: f32, rows: Vec<Row>) {
        self.synth.menu = (!rows.is_empty()).then(|| SynthMenu { target, pos: (x, y), w: w.max(110.0), rows });
        self.ui_dirty = true;
    }

    /// A pill or link: open its menu (or act directly).
    pub fn synth_pill(&mut self, action: i32, arg: usize, x: f32, y: f32, w: f32) {
        let Some((device, v)) = self.synth_values() else { return };
        let fx = fx_types(&v);
        let rs = routes(&v);
        let (target, rows): (MenuTarget, Vec<Row>) = match action {
            act::CHOICE => {
                let Some(p) = SYNTH_V2.params.get(arg) else { return };
                let rows = p
                    .choices
                    .iter()
                    .enumerate()
                    .map(|(k, c)| {
                        (c.to_string(), check((v[arg] - p.min).round() as usize == k), Some(MenuAction::Set(vec![(arg, p.min + k as f32)])))
                    })
                    .collect();
                (MenuTarget::Choice(arg), rows)
            }
            act::PRESETS => {
                let cur = self.project().device(device).and_then(|d| d.preset.clone());
                // The 100 factory sounds under their categories (sv::CATEGORIES).
                let mut rows = Vec::new();
                for (cat, names) in sv::CATEGORIES {
                    rows.push(heading(*cat));
                    rows.extend(names.iter().filter_map(|name| {
                        let k = SYNTH_V2.factory.iter().position(|f| f.name == *name)?;
                        Some((name.to_string(), check(cur.as_deref() == Some(*name)), Some(MenuAction::Preset(k))))
                    }));
                }
                (MenuTarget::Presets, rows)
            }
            act::TARGETS => {
                let src = arg;
                let mut rows: Vec<Row> = rs
                    .iter()
                    .filter(|r| r.1 == src && r.2 != 0)
                    .map(|r| {
                        (
                            sv::MOD_TARGETS[r.2.min(29)].to_string(),
                            "Show".to_string(),
                            Some(MenuAction::Page(target_index(r.2, fx).map_or(page::MODULATION, |i| page_of(pdef(i).id)))),
                        )
                    })
                    .collect();
                for (g, ts) in TARGET_GROUPS {
                    let add: Vec<Row> = ts
                        .iter()
                        .filter(|t| !rs.iter().any(|r| r.1 == src && r.2 == **t))
                        .map(|&t| match route_add(&v, src, t) {
                            Ok(ch) => (sv::MOD_TARGETS[t].to_string(), String::new(), Some(MenuAction::Set(ch))),
                            Err(e) => (format!("{}: {e}", sv::MOD_TARGETS[t]), String::new(), None),
                        })
                        .collect();
                    if !add.is_empty() {
                        rows.push(heading(format!("Add target: {g}")));
                        rows.extend(add);
                    }
                }
                (MenuTarget::Targets(src), rows)
            }
            act::TIMEBASE => {
                let on = v.get(arg).is_some_and(|x| *x >= 0.5);
                (
                    MenuTarget::Timebase(arg),
                    vec![
                        ("Free".into(), check(!on), Some(MenuAction::Set(vec![(arg, 0.0)]))),
                        ("Sync".into(), check(on), Some(MenuAction::Set(vec![(arg, 1.0)]))),
                    ],
                )
            }
            act::MACRO_NAME => {
                let m = arg.min(sv::MACROS - 1);
                let i = ix("macro1_name") + m;
                let p = pdef(i);
                let cur = v[i].round() as usize;
                let mut rows = vec![(p.choices[0].to_string(), check(cur == 0), Some(MenuAction::Set(vec![(i, 0.0)])))];
                for (g, names) in NAME_GROUPS {
                    rows.push(heading(g));
                    for n in names {
                        if let Some(k) = p.choices.iter().position(|c| c == n) {
                            rows.push((n.to_string(), check(cur == k), Some(MenuAction::Set(vec![(i, k as f32)]))));
                        }
                    }
                }
                (MenuTarget::MacroName(m), rows)
            }
            act::ADD_MAPPING => {
                let m = self.synth.macro_sel + 1;
                let mapped: Vec<usize> = mappings(&v).iter().map(|x| x.2).collect();
                let mut cands: Vec<usize> = (0..SYNTH_V2.params.len())
                    .filter(|&i| {
                        sv::macro_mappable(i)
                            && !mapped.contains(&i)
                            && !idle_fx_param(pdef(i).id, fx)
                            && page_of(pdef(i).id) != page::MODULATION
                    })
                    .collect();
                cands.sort_by_key(|&i| (page_of(pdef(i).id), group_of(pdef(i).id), i));
                let mut rows = Vec::new();
                let mut last = String::new();
                for i in cands {
                    let g = group_of(pdef(i).id);
                    if g != last {
                        rows.push(heading(g.clone()));
                        last = g;
                    }
                    rows.push(match map_add(&v, m, i) {
                        Ok(ch) => (short_name(pdef(i)), String::new(), Some(MenuAction::Set(ch))),
                        Err(_) => (short_name(pdef(i)), String::new(), None),
                    });
                }
                (MenuTarget::AddMapping, rows)
            }
            act::ROUTE_SOURCE | act::ROUTE_TARGET => {
                let n = arg.clamp(1, sv::MOD_SLOTS);
                let b = ix("mod1_source") + 4 * (n - 1);
                let (s, t) = (v[b].round() as usize, v[b + 1].round() as usize);
                if action == act::ROUTE_SOURCE {
                    let mut rows: Vec<Row> = (1..sv::MOD_SOURCES.len())
                        .map(|k| (sv::MOD_SOURCES[k].to_string(), check(s == k), Some(MenuAction::Set(vec![(b, k as f32)]))))
                        .collect();
                    rows.push(("Remove".into(), String::new(), Some(MenuAction::Set(route_clear(n)))));
                    (MenuTarget::RouteSource(n), rows)
                } else {
                    let mut rows = Vec::new();
                    let mut without = v.to_vec();
                    for (i, x) in route_clear(n) {
                        without[i] = x;
                    }
                    let fx = fx_types(&without);
                    for (g, ts) in TARGET_GROUPS {
                        rows.push(heading(g));
                        for &k in ts {
                            let mut ch = vec![(b + 1, k as f32)];
                            if t == 0 {
                                ch.push((b + 2, default_amount(k)));
                            }
                            let full = k != t && target_index(k, fx).is_some_and(|i| sources_on(&without, i) >= sv::MAX_SOURCES_PER_TARGET);
                            rows.push((sv::MOD_TARGETS[k].to_string(), check(t == k), (!full).then_some(MenuAction::Set(ch))));
                        }
                    }
                    (MenuTarget::RouteTarget(n), rows)
                }
            }
            act::ADD_ROUTE => {
                let Some(n) = (1..=sv::MOD_SLOTS).find(|n| !rs.iter().any(|r| r.0 == *n)) else {
                    self.set_status("Slots: Full".to_string(), 3);
                    return;
                };
                let b = ix("mod1_source") + 4 * (n - 1);
                let rows = (1..sv::MOD_SOURCES.len())
                    .map(|k| {
                        (
                            sv::MOD_SOURCES[k].to_string(),
                            String::new(),
                            Some(MenuAction::Set(vec![(b, k as f32), (b + 2, 0.3), (b + 3, 1.0)])),
                        )
                    })
                    .collect();
                (MenuTarget::AddRoute, rows)
            }
            act::FX_TAB => {
                let j = arg.clamp(1, 4);
                if self.synth.fx_slot != j {
                    self.synth.fx_slot = j;
                    self.synth.menu = None;
                    self.ui_dirty = true;
                    return;
                }
                let (ti, oi) = (ix(&sv::fx_param(j, "type")), ix(&sv::fx_param(j, "on")));
                let on = v[oi] >= 0.5;
                let mut rows = vec![("None".to_string(), check(!on), Some(MenuAction::Set(vec![(oi, 0.0)])))];
                rows.extend(
                    sv::FX_TYPES
                        .iter()
                        .enumerate()
                        .map(|(k, n)| (n.to_string(), check(on && fx[j - 1] == k), Some(MenuAction::Set(vec![(ti, k as f32), (oi, 1.0)])))),
                );
                (MenuTarget::FxType(j), rows)
            }
            act::TOGGLE => {
                self.synth_toggle(arg);
                return;
            }
            _ => return,
        };
        self.synth_open(target, x, y, w, rows);
    }

    /// Right press on a pill: the menu of the parameter it shows (choices, switches,
    /// effect types, route sources and targets); pills without one do nothing.
    pub fn synth_pill_menu(&mut self, action: i32, arg: usize, x: f32, y: f32) {
        let param = match action {
            act::CHOICE | act::TOGGLE | act::TIMEBASE => Some(arg),
            act::FX_TAB => (1..=4).contains(&arg).then(|| ix(&sv::fx_param(arg, "type"))),
            act::ROUTE_SOURCE | act::ROUTE_TARGET if (1..=sv::MOD_SLOTS).contains(&arg) => {
                Some(ix("mod1_source") + 4 * (arg - 1) + usize::from(action == act::ROUTE_TARGET))
            }
            _ => None,
        };
        if let Some(i) = param {
            self.synth_knob_menu(i, x, y);
        }
    }

    /// Right click on a control: Automate, reset, macro mappings and modulation sources.
    pub fn synth_knob_menu(&mut self, i: usize, x: f32, y: f32) {
        let Some((_, v)) = self.synth_values() else { return };
        let Some(p) = SYNTH_V2.params.get(i) else { return };
        let fx = fx_types(&v);
        let mut rows: Vec<Row> = Vec::new();
        if p.automatable {
            rows.push((format!("Automate {}", p.name), String::new(), Some(MenuAction::Automate(i))));
        }
        rows.push(("Reset to default".into(), p.format(p.default), Some(MenuAction::Set(vec![(i, p.default)]))));
        if sv::macro_mappable(i) {
            rows.push(heading("Macros"));
            let mapped = mappings(&v).into_iter().find(|m| m.2 == i);
            for m in 1..=sv::MACROS {
                let ni = ix("macro1_name") + m - 1;
                let name = pdef(ni).format(v[ni]);
                rows.push(match mapped {
                    Some(x) if x.1 == m => (format!("Remove from {name}"), check(true), Some(MenuAction::Set(map_clear(x.0)))),
                    Some(_) => (format!("Map to {name}"), String::new(), None),
                    None => match map_add(&v, m, i) {
                        Ok(ch) => (format!("Map to {name}"), String::new(), Some(MenuAction::Set(ch))),
                        Err(_) => (format!("Map to {name}"), String::new(), None),
                    },
                });
            }
            rows.push(("Open Macros page".into(), String::new(), Some(MenuAction::Page(page::MACROS))));
        }
        if let Some(t) = target_for(i, fx) {
            rows.push(heading("Mods"));
            let rs = routes(&v);
            for s in 1..sv::MOD_SOURCES.len() {
                let name = sv::MOD_SOURCES[s];
                rows.push(match rs.iter().find(|r| r.1 == s && r.2 == t) {
                    Some(r) => (format!("Remove {name}"), check(true), Some(MenuAction::Set(route_clear(r.0)))),
                    None => match route_add(&v, s, t) {
                        Ok(ch) => (format!("Add {name}"), String::new(), Some(MenuAction::Set(ch))),
                        Err(_) => (format!("Add {name}"), String::new(), None),
                    },
                });
            }
        }
        self.synth_open(MenuTarget::Knob(i), x, y, 190.0, rows);
    }

    pub fn synth_menu_pick(&mut self, k: usize) {
        let Some(m) = self.synth.menu.take() else { return };
        self.ui_dirty = true;
        let Some(device) = self.synth_device() else { return };
        match m.rows.get(k).and_then(|r| r.2.clone()) {
            Some(MenuAction::Preset(n)) if m.target == MenuTarget::Presets => {
                self.synth.live = None;
                self.panel_load_preset(device, n);
            }
            Some(MenuAction::Set(changes)) => {
                self.synth_commit(device, changes);
            }
            Some(MenuAction::Page(p)) => self.synth_page(p),
            Some(MenuAction::Automate(i)) => {
                if let Some(p) = SYNTH_V2.params.get(i) {
                    self.mod_automate(device, dstudio_core::ModParam::Builtin(p.id.to_string()));
                }
            }
            _ => {}
        }
    }

    pub fn synth_menu_dismiss(&mut self) {
        self.synth.menu = None;
        self.ui_dirty = true;
    }

    /// Modulation sources drawer: a click lights the source (and shows its page),
    /// a drag onto a control adds a route.
    pub fn synth_rail(&mut self, src: usize, phase: i32, x: f32, y: f32) {
        if !(1..sv::MOD_SOURCES.len()).contains(&src) {
            return;
        }
        match phase {
            0 => self.synth.rail = Some(RailDrag { src, start: (x, y), pos: (x, y), dragging: false }),
            1 => {
                if let Some(r) = self.synth.rail.as_mut() {
                    r.pos = (x, y);
                    if !r.dragging && (x - r.start.0).hypot(y - r.start.1) > 4.0 {
                        r.dragging = true;
                    }
                    self.ui_dirty = true;
                }
            }
            _ => {
                let Some(r) = self.synth.rail.take() else { return };
                self.ui_dirty = true;
                if !r.dragging {
                    self.synth.lit = if self.synth.lit == src { 0 } else { src };
                    if self.synth.lit != 0 {
                        self.synth_page(match src {
                            sv::source::ENV2 | sv::source::AMP_ENV => page::ENV,
                            sv::source::LFO1 | sv::source::LFO2 => page::LFO,
                            _ => page::MODULATION,
                        });
                    }
                    return;
                }
                let d2 = |k: &(usize, f32, f32)| (k.1 - x).hypot(k.2 - y);
                let Some(i) = self.synth.knob_pos.iter().filter(|k| d2(k) <= 24.0).min_by(|a, b| d2(a).total_cmp(&d2(b))).map(|k| k.0)
                else {
                    return;
                };
                let Some((device, v)) = self.synth_values() else { return };
                let Some(t) = target_for(i, fx_types(&v)) else {
                    self.set_status(format!("{} can't be modulated", pdef(i).name), 3);
                    return;
                };
                match route_add(&v, src, t) {
                    Ok(ch) => {
                        self.synth_commit(device, ch);
                    }
                    Err(e) => self.set_status(e.to_string(), 3),
                }
            }
        }
    }

    /// Drags in the pictures: filter corner / high-pass, filter envelope
    /// amount, envelope handles, LFO rate and depth, glide, unison spread.
    pub fn synth_scope_drag(&mut self, slot: usize, phase: i32, x: f32, y: f32) {
        let Some((device, v)) = self.synth_values() else { return };
        let n = |id: &str| (ix(id), pdef(ix(id)).to_normalized(v[ix(id)]));
        let env_pre = |slot: usize| if slot == disp::AMP_ENV { "amp_" } else { "env2_" };
        match phase {
            0 => {
                let (handle, norms) = match slot {
                    disp::FILTER => {
                        let hp = v[ix("high_pass")];
                        if hp > 10.5 && (x - freq_x(hp, WIDE_W)).abs() < 10.0 && y > DISP_H - 22.0 {
                            (1, vec![n("high_pass")])
                        } else {
                            (0, vec![n("cutoff"), n("resonance")])
                        }
                    }
                    disp::FILTER_MOD => (0, vec![n("filter_env")]),
                    disp::AMP_ENV | disp::ENV2 => {
                        let pre = env_pre(slot);
                        let g = |k: &str| v[ix(&format!("{pre}{k}"))];
                        let (a, d, r) = (g("attack"), g("decay"), g("release"));
                        let w = if slot == disp::AMP_ENV { DISP_W } else { WIDE_W };
                        let span = env_span(a + d + r);
                        let off = a + d + 0.15 * span;
                        let px = |t: f32| 8.0 + t / span * (w - 16.0);
                        let hs = [px(a), px(a + d), px((off + r).min(span))];
                        let h = (0..3).min_by(|p, q| (hs[*p] - x).abs().total_cmp(&(hs[*q] - x).abs())).unwrap_or(0);
                        (h, ["attack", "decay", "sustain", "release"].iter().map(|k| n(&format!("{pre}{k}"))).collect())
                    }
                    disp::LFO1 | disp::LFO2 => {
                        let k = if slot == disp::LFO1 { 1 } else { 2 };
                        let synced = v[ix(&format!("lfo{k}_sync"))] >= 0.5;
                        (0, vec![n(&format!("lfo{k}_{}", if synced { "note" } else { "rate" })), n(&format!("lfo{k}_depth"))])
                    }
                    disp::GLIDE => (0, vec![n("glide")]),
                    disp::UNISON => (0, vec![n("unison_detune"), n("unison_spread")]),
                    _ => return,
                };
                self.synth.scope = Some(ScopeDrag { slot, handle, start: (x, y), norms });
            }
            1 => {
                let Some(sd) = self.synth.scope.clone().filter(|s| s.slot == slot) else { return };
                let (dx, dy) = (x - sd.start.0, y - sd.start.1);
                let w = match slot {
                    disp::AMP_ENV => DISP_W,
                    _ => WIDE_W,
                };
                let h = DISP_H - 30.0;
                let set = |k: usize, d: f32| -> (usize, f32) {
                    let (i, start) = sd.norms[k];
                    (i, pdef(i).from_normalized((start + d).clamp(0.0, 1.0)))
                };
                let changes = match (slot, sd.handle) {
                    (disp::FILTER, 0) => vec![set(0, dx / w), set(1, -dy / h)],
                    (disp::FILTER, _) => vec![set(0, dx / (w * 200f32.ln() / 1000f32.ln()))],
                    (disp::FILTER_MOD, _) => vec![set(0, -dy / h)],
                    (disp::AMP_ENV | disp::ENV2, 0) => vec![set(0, dx / w)],
                    (disp::AMP_ENV | disp::ENV2, 1) => vec![set(1, dx / w), set(2, -dy / h)],
                    (disp::AMP_ENV | disp::ENV2, _) => vec![set(3, dx / w)],
                    (disp::LFO1 | disp::LFO2, _) => vec![set(0, dx / (w * 1.5)), set(1, -dy / h)],
                    (disp::GLIDE, _) => vec![set(0, dx / (w * 0.6))],
                    _ => vec![set(0, dx / (w / 2.0)), set(1, -dy / (DISP_H / 2.0))],
                };
                for (i, x) in changes {
                    self.synth_live(device, i, x);
                }
            }
            _ => {
                self.synth.scope = None;
                self.synth_live_end();
            }
        }
    }
}
