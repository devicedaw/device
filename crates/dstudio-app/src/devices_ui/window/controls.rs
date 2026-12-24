//! The parts every window shares: knob cells, the gutter-row control card and the header's pill groups.

use super::{
    ACT_VIEW, BOX_CARD, BOX_HEADER_RULE, BOX_RULE, BOX_TRACK, Builder, INSET, Item, PILL_ACTION, PILL_CHOICE, PILL_MOMENTARY, PILL_PICKER,
    PILL_TOGGLE, Row, gutter, pill_w,
};
use crate::controller::Controller;
use crate::devices_ui::panel::{Z, s};
use crate::{PanelKnob, PanelText};
use dstudio_core::Device;
use dstudio_core::builtin::DeviceDef;
use slint::Color;

impl Controller {
    /// A window knob: cell [x, x + w], dial centred on the row's dial line.
    fn win_knob(
        &self,
        d: &Device,
        def: &'static DeviceDef,
        b: &mut Builder,
        row: Row,
        id: &str,
        name: &str,
        size: i32,
        x: f32,
        w: f32,
        inert: bool,
    ) {
        let Some(p) = def.param(id) else { return };
        let Some(index) = def.index_of(id) else { return };
        let v = self.panel_value(d, def, p);
        let n = p.to_normalized(v);
        let live = self.live_device_of(d, def);
        let mut value = def.text(live.as_ref(), p, v);
        // Auto Filter's DJ position reads as the shape and corner it resolves to.
        if p.id == "dj_position" {
            value = self.af_corner_text_of(d, def).1;
        }
        // Overshoot only acts on corners: on any other shape it reads as having none.
        if inert && name == "Overshoot" {
            value = "None".into();
        }
        let mut k = PanelKnob {
            param: index as i32,
            x: x * Z,
            y: (row.top() + row.dial) * Z,
            label: s(name),
            value: s(value),
            norm: if p.reversed { 1.0 - n } else { n },
            origin: p.origin(),
            cell: w * Z,
            ticks: s(crate::devices_ui::panel::detent_ticks(p, def.detents(live.as_ref(), p))),
            inert: inert || def.is_inert(d, id),
            size,
            label_y: (row.top() + row.value) * Z,
            ..Default::default()
        };
        if let Some((lo, hi, now, color)) = self.mod_reach_of(d.id, p.id, k.norm) {
            k.mod_on = true;
            k.mod_lo = lo;
            k.mod_hi = hi;
            k.mod_now = now;
            k.mod_color = color;
        }
        b.knobs.push(k);
    }

    /// A row of clusters in a card: places every item, the card and its rules.
    pub(super) fn win_card(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, row: Row, clusters: Vec<(Vec<Item>, f32)>) {
        b.rect(BOX_CARD, b.left, row.y, b.w - b.left - INSET, row.h);
        let widths: Vec<f32> = clusters
            .iter()
            .map(|(items, gap)| items.iter().map(Item::width).sum::<f32>() + gap * (items.len().saturating_sub(1)) as f32)
            .collect();
        let (xs, rules) = gutter(b.left, b.w - b.left - INSET, &widths);
        let rule_h = row.h - 24.0;
        for rx in rules {
            b.rect(BOX_RULE, rx, row.y + 12.0, 1.0, rule_h);
        }
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let top = row.top();
        for ((items, gap), cx) in clusters.into_iter().zip(xs) {
            let mut x = cx;
            for it in items {
                let w = it.width();
                let (it, inert) = match it {
                    Item::PillsDim(id, labels, name, w, inert) => (Item::Pills(id, labels, name, w), inert),
                    it => (it, false),
                };
                match it {
                    Item::Knob(id, name, size, w, inert) => self.win_knob(d, def, b, row, id, name, size, x, w, inert),
                    Item::Toggle(id, name, inert) => {
                        let on = val(id) >= 0.5;
                        let label = if on { "On" } else { "Off" };
                        let pw = pill_w(label);
                        b.rect(BOX_TRACK, x + (56.0 - pw - 4.0) / 2.0, top + row.pill - 2.0, pw + 4.0, 28.0);
                        let p = b.pill(PILL_TOGGLE, idx(id), 0, x + (56.0 - pw) / 2.0, top + row.pill, pw, label, on);
                        p.inert = inert;
                        b.name(x, 56.0, row.name_y(), name, inert);
                    }
                    Item::ToggleW(id, name, w) => {
                        let on = val(id) >= 0.5;
                        let label = if on { "On" } else { "Off" };
                        let pw = pill_w(label);
                        b.rect(BOX_TRACK, x + (w - pw - 4.0) / 2.0, top + row.pill - 2.0, pw + 4.0, 28.0);
                        b.pill(PILL_TOGGLE, idx(id), 0, x + (w - pw) / 2.0, top + row.pill, pw, label, on);
                        b.name(x, w, row.name_y(), name, false);
                    }
                    Item::Action(action, label, name, w) => {
                        let pw = pill_w(&label);
                        b.pill(PILL_ACTION, action, 1, x + (w - pw) / 2.0, top + row.pill, pw, &label, true);
                        b.name(x, w, row.name_y(), name, false);
                    }
                    Item::Button(action, label, name, w) => {
                        let pw = pill_w(label);
                        b.rect(BOX_TRACK, x + (w - pw - 4.0) / 2.0, top + row.pill - 2.0, pw + 4.0, 28.0);
                        b.pill(PILL_ACTION, action, 1, x + (w - pw) / 2.0, top + row.pill, pw, label, false);
                        b.name(x, w, row.name_y(), name, false);
                    }
                    Item::Picker(param, label, name, w, inert) => {
                        let p = b.pill(PILL_PICKER, param, 0, x + w / 2.0, top + row.pill, 0.0, &label, false);
                        p.inert = inert;
                        b.name(x, w, row.name_y(), name, inert);
                    }
                    Item::Pills(id, labels, name, w) => {
                        let cur = val(id);
                        let items: Vec<(String, bool, i32)> =
                            labels.iter().enumerate().map(|(i, (l, v))| (l.to_string(), (cur - v).abs() < 0.5, i as i32)).collect();
                        let rw = Builder::row_w(&labels.iter().map(|(l, _)| *l).collect::<Vec<_>>(), 2.0);
                        let from = b.pills.len();
                        b.pill_row(PILL_CHOICE, idx(id), x + (w - rw) / 2.0, top + row.pill - 2.0, &items, 2.0, true);
                        for p in &mut b.pills[from..] {
                            p.inert = inert;
                        }
                        b.name(x, w, row.name_y(), name, inert);
                    }
                    Item::ActionPills(action, labels, sel, name, w, inert) => {
                        let items: Vec<(String, bool, i32)> =
                            labels.iter().enumerate().map(|(i, l)| (l.to_string(), i == sel, i as i32)).collect();
                        let rw = Builder::row_w(&labels, 2.0);
                        let from = b.pills.len();
                        b.pill_row(PILL_ACTION, action, x + (w - rw) / 2.0, top + row.pill - 2.0, &items, 2.0, true);
                        for p in &mut b.pills[from..] {
                            p.inert = inert;
                        }
                        b.name(x, w, row.name_y(), name, inert);
                    }
                    Item::LatchPicker(param, latch, on, menu, label, name, w) => {
                        let pw = pill_w(&latch);
                        b.rect(BOX_TRACK, x + (w - pw - 4.0) / 2.0, top + 12.0, pw + 4.0, 28.0);
                        b.pill(PILL_TOGGLE, param, 0, x + (w - pw) / 2.0, top + 14.0, pw, &latch, on);
                        b.pill(PILL_PICKER, menu, 0, x + w / 2.0, top + 46.0, 0.0, &label, false);
                        b.name(x, w, row.name_y(), name, false);
                    }
                    Item::Momentary(id, label, name, w) => {
                        let held = def.index_of(id).is_some_and(|i| self.devices.panel.held == Some((d.id, i)));
                        let pw = pill_w(label);
                        b.rect(BOX_TRACK, x + (w - pw - 4.0) / 2.0, top + row.pill - 2.0, pw + 4.0, 28.0);
                        b.pill(PILL_MOMENTARY, idx(id), 0, x + (w - pw) / 2.0, top + row.pill, pw, label, held);
                        b.name(x, w, row.name_y(), name, false);
                    }
                    Item::Pickers2(pickers, name, w, inert) => {
                        for ((param, label), dy) in pickers.into_iter().zip([6.0, 36.0]) {
                            let p = b.pill(PILL_PICKER, param, 0, x + w / 2.0, top + dy, 0.0, &label, false);
                            p.inert = inert;
                        }
                        b.name(x, w, row.name_y(), name, inert);
                    }
                    Item::Latch(id, label, name, w, inert) => {
                        let pw = pill_w(label) + 12.0;
                        b.rect(BOX_TRACK, x + (w - pw - 4.0) / 2.0, top + row.pill - 2.0, pw + 4.0, 28.0);
                        let p = b.pill(PILL_TOGGLE, idx(id), 0, x + (w - pw) / 2.0, top + row.pill, pw, label, val(id) >= 0.5);
                        p.inert = inert;
                        b.name(x, w, row.name_y(), name, inert);
                    }
                    Item::Blank(_) | Item::PillsDim(..) => {}
                }
                x += w + gap;
            }
        }
    }

    /// Header pill groups, right-aligned in the top bar with a rule between groups.
    /// Each group: (kind, param, items (label, active, index), gap, on a track).
    pub(super) fn win_header(&self, b: &mut Builder, groups: Vec<(i32, i32, Vec<(String, bool, i32)>, f32, bool)>) {
        let widths: Vec<f32> = groups
            .iter()
            .map(|(_, _, items, gap, _)| Builder::row_w(&items.iter().map(|(l, _, _)| l.as_str()).collect::<Vec<_>>(), *gap))
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 34.0 * (groups.len().saturating_sub(1)) as f32;
        let mut x = b.w - INSET - total;
        for (i, ((kind, param, items, gap, track), w)) in groups.into_iter().zip(widths).enumerate() {
            if i > 0 {
                b.rect(BOX_HEADER_RULE, x - 17.0, 11.5, 1.0, 20.0);
            }
            b.pill_row(kind, param, x, 7.5, &items, gap, track);
            x += w + 34.0;
        }
    }

    /// A picker in the header after its name, right-aligned at `right`; returns the left.
    pub(super) fn header_picker(
        &self,
        d: &Device,
        def: &'static DeviceDef,
        b: &mut Builder,
        id: &str,
        name: &str,
        right: f32,
        inert: bool,
    ) -> f32 {
        let label = def.param(id).map_or_else(String::new, |p| p.format(self.panel_value(d, def, p)));
        Self::header_menu(b, def.index_of(id).map_or(-1, |i| i as i32), &label, name, right, inert)
    }

    /// A menu pill (a parameter's index, or a panel-menu code) in the header after its name,
    /// right-aligned at `right`; returns the left.
    pub(super) fn header_menu(b: &mut Builder, menu: i32, label: &str, name: &str, right: f32, inert: bool) -> f32 {
        let pw = pill_w(label) + 14.0;
        let p = b.pill(PILL_PICKER, menu, 0, right - pw / 2.0, 9.5, 0.0, label, false);
        p.inert = inert;
        Self::header_name(b, name, right - pw - 8.0, inert)
    }

    /// The name before a header control, right-aligned at `right`; returns its left.
    pub(super) fn header_name(b: &mut Builder, name: &str, right: f32, inert: bool) -> f32 {
        let w = crate::text_measure::value_width(name) * 1.15 + 6.0;
        let ink = if inert { 0x59 } else { 0xb3 };
        b.texts.push(PanelText {
            x: (right - w) * Z,
            y: 13.5 * Z,
            w: w * Z,
            h: 16.0 * Z,
            text: s(name),
            color: Color::from_argb_u8(ink, 0xe5, 0xe5, 0xe8),
            size: 12.0 * Z,
            weight: 600,
            align: 2,
        });
        right - w
    }

    /// A latch toggle on its own track in the header, right-aligned at `right`; returns its left.
    pub(super) fn header_latch(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, id: &str, right: f32) -> f32 {
        let Some(p) = def.param(id) else { return right };
        let on = self.panel_value(d, def, p) >= 0.5;
        let (off_text, on_text) = p.latch.unwrap_or(("Off", "On"));
        let label = if on { on_text } else { off_text };
        let pw = pill_w(label);
        let x = right - pw - 4.0;
        b.rect(BOX_TRACK, x, 7.5, pw + 4.0, 28.0);
        b.pill(PILL_TOGGLE, def.index_of(id).map_or(-1, |i| i as i32), 0, x + 2.0, 9.5, pw, label, on);
        x
    }

    /// An On / Off switch of a window action in the header, right-aligned at `right`; returns its left.
    pub(super) fn header_switch(b: &mut Builder, action: i32, on: bool, right: f32) -> f32 {
        let pw = pill_w("Off");
        let x = right - pw - 4.0;
        b.rect(BOX_TRACK, x, 7.5, pw + 4.0, 28.0);
        b.pill(PILL_ACTION, action, 0, x + 2.0, 9.5, pw, if on { "On" } else { "Off" }, on);
        x
    }

    /// A choice parameter's pills on a track in the header, right-aligned; returns the left.
    pub(super) fn header_choice(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, id: &str, right: f32) -> f32 {
        let Some(p) = def.param(id) else { return right };
        let cur = self.panel_value(d, def, p).round() as i32;
        let items: Vec<(String, bool, i32)> =
            p.choices.iter().enumerate().map(|(i, l)| (l.to_string(), cur == i as i32, i as i32)).collect();
        let w = Builder::row_w(p.choices, 8.0);
        b.pill_row(PILL_CHOICE, def.index_of(id).map_or(-1, |i| i as i32), right - w, 7.5, &items, 8.0, true);
        right - w
    }

    /// The card's views (Echoes / EQ, Tail / EQ) as header pills after a "View" label; returns the left.
    pub(super) fn header_views(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, right: f32) -> f32 {
        let views = def.layout.views;
        let cur = self.card_view(d.id);
        let items: Vec<(String, bool, i32)> = views.iter().enumerate().map(|(i, l)| (l.to_string(), cur == i, i as i32)).collect();
        let w = Builder::row_w(views, 2.0);
        let x = right - w;
        b.pill_row(PILL_ACTION, ACT_VIEW, x, 7.5, &items, 2.0, true);
        Self::header_name(b, "View", x - 8.0, false)
    }

    /// A rule between header groups left of `x`; returns where the next group ends.
    pub(super) fn header_rule(b: &mut Builder, x: f32) -> f32 {
        b.rect(BOX_HEADER_RULE, x - 17.0, 11.5, 1.0, 20.0);
        x - 34.0
    }
}
