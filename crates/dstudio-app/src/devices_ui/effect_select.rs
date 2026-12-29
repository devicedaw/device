//! Selected effects in the device chain: a press on an effect card's header selects it (Shift or
//! Cmd adds it to the selection or takes it out), and the FX slot keys act on the selection:
//! Duplicate selected effects (⌘D), Create chain from selected effects (⌘G), Unpack selected
//! chain (⌘⇧G), copy, cut, paste and Delete. A right-click on a card's header has the same in a
//! menu, and dragging a card onto another track copies it there. Selecting a clip, a section or a
//! range, or pressing Escape, clears it.

use crate::controller::Controller;
use crate::devices::{DevMenu, MenuPick};
use crate::devices_ui::chain_gaps::InsertAt;
use dstudio_core::{Command, Device, DeviceId, PluginFormat, TrackId, TrackKind, builtin, effect_edit, modulation as modu};

/// The rows of a card's right-click menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardAction {
    /// Opens the list of what it can be replaced with.
    Replace,
    Window,
    Cut,
    Copy,
    Paste,
    Duplicate,
    /// A new chain with the effect in it.
    Group,
    Remove,
}

impl Controller {
    /// The selected track's effects that are selected, in chain order.
    pub fn selected_effects(&self) -> Vec<DeviceId> {
        let Some(t) = self.selected_track.and_then(|t| self.project().track(t)) else { return Vec::new() };
        t.devices.iter().map(|d| d.id).filter(|id| self.devices.fx_sel.contains(id)).collect()
    }

    /// Whether the FX slot keys apply: effects are selected and no clip, section or range is.
    pub fn fx_slot_selected(&self) -> bool {
        !self.selected_effects().is_empty()
            && self.selected_clips().is_empty()
            && self.selected_section.is_none()
            && self.tools.range.is_none()
    }

    /// Press on card `id`'s header: select it alone, or with `extend` add it to the selection
    /// (or take it out). A press on a card that is already selected keeps the selection.
    pub fn effect_select(&mut self, id: DeviceId, extend: bool) {
        let insert = self.project().find_device(id).is_some_and(|(_, s)| matches!(s, dstudio_core::model::DeviceSlot::Insert(_)));
        if !insert {
            return;
        }
        let mut sel = self.selected_effects();
        if extend {
            if let Some(i) = sel.iter().position(|d| *d == id) {
                sel.remove(i);
            } else {
                sel.push(id);
            }
        } else if !sel.contains(&id) {
            sel = vec![id];
        }
        self.devices.fx_sel = sel;
        self.select_clip(None);
        self.selected_section = None;
        self.range_clear();
        self.ui_dirty = true;
    }

    pub fn effect_select_clear(&mut self) -> bool {
        let had = !self.devices.fx_sel.is_empty();
        self.devices.fx_sel.clear();
        self.ui_dirty |= had;
        had
    }

    fn fx_track(&self) -> Option<TrackId> {
        self.selected_track.filter(|_| self.fx_slot_selected())
    }

    /// ⌘D: copies of the selected effects right after them; the copies end up selected.
    pub fn duplicate_selected_effects(&mut self) {
        let Some(t) = self.fx_track() else { return };
        let Some(cmd) = effect_edit::duplicate(self.project(), t, &self.selected_effects()) else { return };
        let before = self.device_ids(t);
        if self.execute(cmd) {
            self.devices.fx_sel = self.device_ids(t).into_iter().filter(|d| !before.contains(d)).collect();
        }
    }

    /// Puts `devices` on the clipboard for effects; ⌘V pastes them next.
    pub(crate) fn effects_copied(&mut self, devices: Vec<Device>) {
        let n = devices.len();
        self.effects_paste_next = n > 0;
        self.effects_clipboard = devices;
        self.set_status(format!("Copied {n} effect{}", if n == 1 { "" } else { "s" }), 3);
    }

    /// ⌘C with effects selected.
    pub fn copy_selected_effects(&mut self) {
        let Some(t) = self.fx_track().and_then(|t| self.project().track(t)) else { return };
        let devices = effect_edit::copied(&t.devices, &self.selected_effects());
        self.effects_copied(devices);
    }

    /// ⌘X with effects selected.
    pub fn cut_selected_effects(&mut self) {
        self.copy_selected_effects();
        self.delete_selected_effects();
    }

    /// Delete with effects selected: they go, a chain with what is in it.
    pub fn delete_selected_effects(&mut self) {
        let Some(t) = self.fx_track() else { return };
        let sel = self.selected_effects();
        let Some(cmd) = effect_edit::remove(self.project(), t, &sel) else { return };
        let gone = self.project().track(t).map(|t| effect_edit::copied(&t.devices, &sel)).unwrap_or_default();
        for d in gone {
            self.engine.close_plugin_editor(d.id);
            self.devices.editors.remove(&d.id);
            self.devices.windows.remove(&d.id);
        }
        if self.execute(cmd) {
            self.devices.fx_sel.clear();
        }
    }

    /// The copied effects at the end of `track`'s chain, or with None on the selected track after
    /// its selected effects. One undo step; the copies end up selected.
    pub fn paste_effects(&mut self, track: Option<TrackId>) {
        let after = if track.is_none() { self.selected_effects().last().copied() } else { None };
        let Some(t) = track.or(self.selected_track) else { return };
        let cmd = effect_edit::paste(self.project(), t, after, &self.effects_clipboard, self.paste_label());
        self.place_copies(t, cmd);
    }

    /// The same at slot `at`, from its menu.
    pub(crate) fn paste_effects_at(&mut self, at: InsertAt) {
        let cmd = effect_edit::paste_at(self.project(), at.track, at.index, at.chain, &self.effects_clipboard, self.paste_label());
        self.place_copies(at.track, cmd);
    }

    fn paste_label(&self) -> &'static str {
        if self.effects_clipboard.len() == 1 { "Paste Effect" } else { "Paste Effects" }
    }

    /// Runs `cmd`, which puts copies of effects on `track`. False when there is none: the track
    /// can't hold any of them.
    fn place_copies(&mut self, track: TrackId, cmd: Option<Command>) -> bool {
        let Some(cmd) = cmd else {
            self.set_status("MIDI effects work on notes: choose an instrument track", 4);
            return false;
        };
        let before = self.device_ids(track);
        let done = self.execute(cmd);
        if done && self.selected_track == Some(track) {
            self.devices.fx_sel = self.device_ids(track).into_iter().filter(|d| !before.contains(d)).collect();
        }
        done
    }

    /// The track that a drag of card `id` at window (x, y) would copy its device to: another one
    /// whose row is under the pointer, when it can hold the device.
    pub(crate) fn card_drop_track(&self, id: DeviceId, (x, y): (f32, f32)) -> Option<TrackId> {
        let t = self.track_under(x, y).filter(|&t| self.track_of(id).is_some_and(|from| from.id != t))?;
        let notes = self.project().device(id).is_some_and(builtin::is_note_effect);
        (!notes || self.project().track(t).is_some_and(|t| t.kind == TrackKind::Instrument)).then_some(t)
    }

    /// Release of card `id` on `track`: a copy of the device, a chain with its effects, at the end
    /// of that track's chain.
    pub(crate) fn copy_card_to(&mut self, id: DeviceId, track: TrackId) {
        let src = self.track_of(id).map(|t| effect_edit::copied(&t.devices, &[id])).unwrap_or_default();
        let cmd = effect_edit::paste(self.project(), track, None, &src, "Copy Effect to Track");
        if self.place_copies(track, cmd) {
            let name = src[0].display_name().to_string();
            let to = self.project().track(track).map(|t| t.name.clone()).unwrap_or_default();
            self.set_status(format!("{name} copied to {to}"), 3);
        }
    }

    /// Right-click on a card's header, at window (x, y).
    pub fn card_menu(&mut self, id: DeviceId, x: f32, y: f32) {
        let Some(d) = self.project().device(id) else { return };
        let plugin = d.plugin.format != PluginFormat::Builtin;
        let instrument = self.track_of(id).is_some_and(|t| t.instrument_plugin.as_ref().is_some_and(|i| i.id == id));
        let window = plugin || builtin::def_of(d).is_some_and(crate::devices_ui::window::has_window);
        let modulator = modu::outputs(d) > 0;
        if !instrument {
            self.effect_select(id, false);
        }
        let mut rows: Vec<(String, String, Option<MenuPick>, bool)> = Vec::new();
        let mut row = |label: &str, keys: String, action: CardAction, on: bool, line: bool| {
            rows.push((label.to_string(), keys, on.then_some(MenuPick::Card(id, action)), line));
        };
        if !modulator {
            row("Replace", "›".into(), CardAction::Replace, true, false);
        }
        if window {
            row("Open window", String::new(), CardAction::Window, true, false);
        }
        if !instrument {
            row("Cut", self.key_text("clip.cut", ""), CardAction::Cut, true, window || !modulator);
            row("Copy", self.key_text("edit.copy", ""), CardAction::Copy, true, false);
            row("Paste", self.key_text("edit.paste", ""), CardAction::Paste, !self.effects_clipboard.is_empty(), false);
            row("Duplicate", self.key_text("fx.duplicate", ""), CardAction::Duplicate, true, false);
        }
        if !instrument || plugin {
            row("Remove", if instrument { String::new() } else { self.key_text("clip.delete", "") }, CardAction::Remove, true, true);
        }
        if rows.is_empty() {
            return;
        }
        self.devices.menu = Some(DevMenu::list((x, y), 180.0, rows));
        self.ui_dirty = true;
    }

    /// A row of that menu, which stood at window point `at`.
    pub(crate) fn card_action(&mut self, id: DeviceId, action: CardAction, at: (f32, f32)) {
        let instrument = self.track_of(id).is_some_and(|t| t.instrument_plugin.as_ref().is_some_and(|i| i.id == id));
        match action {
            CardAction::Replace if instrument => self.open_inst_menu(at.0, at.1),
            CardAction::Replace if self.project().device(id).is_some_and(modu::is_rack) => {
                self.chain_pick(MenuPick::ChainFolders(Some(id)), at);
            }
            CardAction::Replace => self.device_swap_menu(id, at.0, at.1),
            CardAction::Window if self.project().device(id).is_some_and(|d| d.plugin.format != PluginFormat::Builtin) => {
                self.device_edit(id);
            }
            CardAction::Window => self.device_window(id),
            CardAction::Cut => self.cut_selected_effects(),
            CardAction::Copy => self.copy_selected_effects(),
            CardAction::Paste => self.paste_effects(None),
            CardAction::Duplicate => self.duplicate_selected_effects(),
            CardAction::Group => self.group_selected_effects(),
            CardAction::Remove if instrument => self.device_remove(id),
            CardAction::Remove => self.delete_selected_effects(),
        }
    }

    /// ⌘G: a new chain holding the selected effects; the chain ends up selected.
    pub fn group_selected_effects(&mut self) {
        let Some(t) = self.fx_track() else { return };
        let Some(cmd) = effect_edit::group(self.project(), t, &self.selected_effects()) else {
            self.set_status("Only effects outside a chain go in a new chain", 3);
            return;
        };
        let head = DeviceId(self.project().next_id);
        if self.execute(cmd) {
            self.devices.fx_sel = vec![head];
        }
    }

    /// ⌘⇧G: unpack the selected chains (or the chains of selected members); their effects end
    /// up selected.
    pub fn unpack_selected_chain(&mut self) {
        let Some(t) = self.fx_track() else { return };
        let Some(cmd) = effect_edit::unpack(self.project(), t, &self.selected_effects()) else { return };
        let members: Vec<DeviceId> = {
            let devs = self.project().track(t).map(|t| t.devices.as_slice()).unwrap_or_default();
            let heads = effect_edit::selected_heads(devs, &self.selected_effects());
            devs.iter().filter(|d| d.chain.is_some_and(|h| heads.contains(&h))).map(|d| d.id).collect()
        };
        if self.execute(cmd) {
            self.devices.fx_sel = members;
        }
    }

    fn device_ids(&self, t: TrackId) -> Vec<DeviceId> {
        self.project().track(t).map(|t| t.devices.iter().map(|d| d.id).collect()).unwrap_or_default()
    }
}
