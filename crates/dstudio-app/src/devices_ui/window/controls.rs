//! The parts every window shares: knob cells, control cards and the header's groups.

use super::{
    ACT_VIEW, BOX_CARD, BOX_HEADER_RULE, BOX_RULE, BOX_TRACK, Builder, CARD_GAP, CARD_H, INSET, Item, Menu, PILL_ACTION, PILL_CHOICE,
    PILL_GHOST, PILL_MOMENTARY, PILL_PICKER, PILL_TOGGLE, TEXT, TEXT_DIM, gutter, pill_w, text_w,
};
use crate::PanelKnob;
use crate::PanelText;
use crate::controller::Controller;
use crate::devices_ui::panel::{Z, detent_ticks, pill_text, s};
use dstudio_core::Device;
use dstudio_core::builtin::DeviceDef;

/// Lines of a control card, from its top: dial centre, value, pill (its top) and name.
const DIAL_Y: f32 = 34.0;
const VALUE_Y: f32 = 58.0;
const PILL_Y: f32 = 32.0;
const NAME_Y: f32 = 74.0;
/// A picture in a card (a transfer square) starts here.
const PICTURE_Y: f32 = 14.0;
/// Space between a header group's end, its rule and the next group.
const HEAD_RULE: f32 = 17.0;

/// A control of the header; the name before it may be empty.
pub(super) enum Head {
    /// A choice parameter's pills.
    Choice(&'static str, &'static str),
    /// An on / off parameter.
    Switch(&'static str, &'static str),
    /// An on / off window action: action, whether it is on, name.
    ActSwitch(i32, bool, &'static str),
    /// Pills of a kind of their own: kind, parameter or action, (label, lit, index), name, gap.
    Pills(i32, i32, Vec<(String, bool, i32)>, &'static str, f32),
    /// A menu pill with its name inside: menu, name, least width, inert.
    Menu(Menu, &'static str, f32, bool),
    /// A menu pill after its name.
    NamedMenu(Menu, &'static str, bool),
    /// The card's views (Echoes / EQ).
    Views,
    /// An outlined button that runs a window action.
    Button(i32, &'static str),
}

pub(super) fn knob(id: &'static str, name: &'static str) -> Item {
    Item::Knob(id, name, false)
}

pub(super) fn switch(id: &'static str, name: &'static str) -> Item {
    Item::Switch(id, name, false)
}

/// Dials whose resting place is the middle of their range.
fn rests_in_the_middle(device: &str, param: &str) -> bool {
    matches!(
        (device, param),
        ("ring-mod", "rectify") | ("shaper", "output") | ("grains", "pitch" | "tone" | "octaves") | ("character-mod", "voice" | "trim")
    )
}

impl Controller {
    /// A window knob: cell [x, x + w], in the card row at `y`.
    fn win_knob(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, id: &str, name: &str, x: f32, y: f32, w: f32, inert: bool) {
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
        let centred = rests_in_the_middle(def.id, p.id);
        let mut k = PanelKnob {
            param: index as i32,
            x: x * Z,
            y: (y + DIAL_Y) * Z,
            label: s(name),
            value: s(value),
            norm: if p.reversed { 1.0 - n } else { n },
            // Arcs start at the minimum; a dial that rests in the middle has a mark there instead.
            origin: if centred { p.origin() } else { 0.0 },
            cell: w * Z,
            ticks: s(if centred { detent_ticks(p, &[p.from_normalized(0.5)]) } else { detent_ticks(p, def.detents(live.as_ref(), p)) }),
            inert: inert || def.is_inert(d, id),
            size: 1,
            label_y: (y + VALUE_Y) * Z,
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

    /// A menu over a choice parameter, as wide as its longest choice needs.
    pub(super) fn menu(&self, d: &Device, def: &'static DeviceDef, id: &str) -> Menu {
        let Some(p) = def.param(id) else { return Menu::new(-1, String::new()) };
        let mut m = Menu::new(def.index_of(id).map_or(-1, |i| i as i32), pill_text(&p.format(self.panel_value(d, def, p))).to_string());
        m.widest = p.choices.iter().map(|c| text_w(pill_text(c))).fold(m.widest, f32::max);
        m
    }

    /// The menu of the track a device listens to.
    pub(super) fn track_menu(&self, d: &Device) -> Menu {
        let source = d.sidechain.map_or("None", |t| self.project().track(t).map_or("Removed", |t| t.name.as_str()));
        Menu::new(-1, source.to_string())
    }

    /// A control card at the builder's next line: clusters of controls share the card's free
    /// width as equal gutters, with a rule in the middle of each. `gap` is the space between
    /// controls of a cluster. Returns the left edge of each picture's place.
    pub(super) fn win_card(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, gap: f32, clusters: Vec<Vec<Item>>) -> Vec<f32> {
        let y = b.y;
        b.rect(BOX_CARD, b.left, y, b.right - b.left, CARD_H);
        b.y += CARD_H + CARD_GAP;
        self.win_row(d, def, b, y, gap, clusters)
    }

    /// The controls of a card whose dial row starts at `y`.
    pub(super) fn win_row(
        &self,
        d: &Device,
        def: &'static DeviceDef,
        b: &mut Builder,
        y: f32,
        gap: f32,
        clusters: Vec<Vec<Item>>,
    ) -> Vec<f32> {
        let bare: Vec<f32> = clusters.iter().map(|items| items.iter().map(|i| i.width(b.pills_like)).sum()).collect();
        let gaps = |items: &Vec<Item>| items.len().saturating_sub(1) as f32;
        // A card with more controls than room for them closes them up.
        let room = b.right - b.left - 24.0 * clusters.len() as f32 - bare.iter().sum::<f32>();
        let gap = gap.min(room / clusters.iter().map(gaps).sum::<f32>().max(1.0)).max(0.0);
        let widths: Vec<f32> = bare.iter().zip(&clusters).map(|(w, items)| w + gap * gaps(items)).collect();
        let (xs, rules) = gutter(b.left, b.right - b.left, &widths);
        for rx in rules {
            b.rect(BOX_RULE, rx, y + 12.0, 1.0, CARD_H - 24.0);
        }
        let mut pictures = Vec::new();
        for (items, cx) in clusters.into_iter().zip(xs) {
            let mut x = cx;
            for it in items {
                let w = it.width(b.pills_like);
                if let Item::Picture(_) = it {
                    pictures.push(x);
                } else {
                    self.win_item(d, def, b, it, x, y, w);
                }
                x += w + gap;
            }
        }
        pictures
    }

    /// One control in its column [x, x + w].
    fn win_item(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, it: Item, x: f32, y: f32, w: f32) {
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let (name, inert) = match it {
            Item::Knob(id, name, inert) => return self.win_knob(d, def, b, id, name, x, y, w, inert),
            Item::Picture(_) => return,
            Item::Switch(id, name, inert) => {
                b.switch(PILL_TOGGLE, idx(id), val(id) >= 0.5, x + w / 2.0, y + PILL_Y, inert);
                (name, inert)
            }
            Item::ActSwitch(action, on, name) => {
                b.switch(PILL_ACTION, action, on, x + w / 2.0, y + PILL_Y, false);
                (name, false)
            }
            Item::Action(action, label, name) => {
                let pw = pill_w(&label);
                b.rect(BOX_TRACK, x + (w - pw) / 2.0 - 2.0, y + PILL_Y - 2.0, pw + 4.0, 28.0);
                b.pill(PILL_ACTION, action, 1, x + (w - pw) / 2.0, y + PILL_Y, pw, &label, true);
                (name, false)
            }
            Item::Momentary(id, name) => {
                let held = def.index_of(id).is_some_and(|i| self.devices.panel.held == Some((d.id, i)));
                b.switch(PILL_MOMENTARY, idx(id), held, x + w / 2.0, y + PILL_Y, false);
                (name, false)
            }
            Item::Picker(menu, name, inert) => {
                let pw = menu.width();
                let p = b.pill(PILL_PICKER, menu.code, 0, x + (w - pw) / 2.0, y + PILL_Y, pw, &menu.label, false);
                p.inert = inert;
                (name, inert)
            }
            Item::Pills(id, labels, name, inert) => {
                let cur = val(id);
                let items: Vec<(String, bool, i32)> =
                    labels.iter().enumerate().map(|(i, (l, v))| (l.to_string(), (cur - v).abs() < 0.5, i as i32)).collect();
                b.pills_centred(PILL_CHOICE, idx(id), &items, x + w / 2.0, y + PILL_Y - 2.0, inert);
                (name, inert)
            }
            Item::ActionPills(action, labels, sel, name, inert) => {
                let items: Vec<(String, bool, i32)> = labels.iter().enumerate().map(|(i, l)| (l.to_string(), i == sel, i as i32)).collect();
                b.pills_centred(PILL_ACTION, action, &items, x + w / 2.0, y + PILL_Y - 2.0, inert);
                (name, inert)
            }
        };
        b.name(x, w, y + NAME_Y, name, inert);
    }

    /// Places a picture in the card row at `y` (its left edge from `win_card`).
    pub(super) fn win_picture(b: &mut Builder, mut picture: crate::PanelCanvas, x: f32, y: f32) {
        picture.x = x * Z;
        picture.y = (y + PICTURE_Y) * Z;
        picture.well = true;
        b.square = picture;
    }

    /// The header's groups, ending at the right edge with a rule between groups.
    pub(super) fn win_header(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, groups: Vec<Vec<Head>>) {
        let mut right = b.w - INSET;
        for (i, group) in groups.into_iter().rev().enumerate() {
            if i > 0 {
                b.rect(BOX_HEADER_RULE, right - HEAD_RULE, 11.5, 1.0, 20.0);
                right -= 2.0 * HEAD_RULE;
            }
            for (j, h) in group.into_iter().rev().enumerate() {
                right = self.head_item(d, def, b, h, right - if j > 0 { 8.0 } else { 0.0 });
            }
        }
    }

    /// One control of the header, right-aligned at `right`; returns its left edge.
    fn head_item(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, h: Head, right: f32) -> f32 {
        const Y: f32 = 9.5;
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        // Pills without a name before them stand further apart.
        let (kind, param, items, name, gap) = match h {
            Head::Switch(id, name) => {
                let left = b.switch(PILL_TOGGLE, idx(id), val(id) >= 0.5, right - b.switch_w() / 2.0, Y, false);
                return b.header_name(name, left, false);
            }
            Head::ActSwitch(action, on, name) => {
                let left = b.switch(PILL_ACTION, action, on, right - b.switch_w() / 2.0, Y, false);
                return b.header_name(name, left, false);
            }
            Head::Menu(menu, name, least, inert) => {
                let w = (menu.width() + text_w(name) + 6.0).max(least);
                let p = b.pill(PILL_PICKER, menu.code, 0, right - w, Y, w, &menu.label, false);
                p.name = s(name);
                p.inert = inert;
                return right - w;
            }
            Head::NamedMenu(menu, name, inert) => {
                let w = menu.width();
                b.pill(PILL_PICKER, menu.code, 0, right - w, Y, w, &menu.label, false).inert = inert;
                return b.header_name(name, right - w, inert);
            }
            Head::Button(action, label) => {
                let w = pill_w(label);
                b.pill(PILL_GHOST, action, 0, right - w, Y + 1.0, w, label, false);
                return right - w;
            }
            Head::Choice(id, name) => {
                let cur = val(id).round() as i32;
                let labels = def.param(id).map_or(&[][..], |p| p.choices);
                let items = labels.iter().enumerate().map(|(i, l)| (l.to_string(), cur == i as i32, i as i32)).collect();
                // Free / Sync stands closer, except on Delay.
                let close = !name.is_empty() || (labels == dstudio_core::builtin::FREE_SYNC && def.id != "delay");
                (PILL_CHOICE, idx(id), items, name, if close { 2.0 } else { 8.0 })
            }
            Head::Views => {
                let cur = self.card_view(d.id);
                let items = def.layout.views.iter().enumerate().map(|(i, l)| (l.to_string(), cur == i, i as i32)).collect();
                (PILL_ACTION, ACT_VIEW, items, "View", 2.0)
            }
            Head::Pills(kind, param, items, name, gap) => (kind, param, items, name, gap),
        };
        let left = right - b.pills_like.row_w(&items, gap);
        b.pill_row(kind, param, left, Y - 2.0, &items, gap);
        b.header_name(name, left, false)
    }
}

impl Builder {
    /// An On / Off pill on its track, centred at `cx`; returns the track's left edge.
    fn switch(&mut self, kind: i32, param: i32, on: bool, cx: f32, y: f32, inert: bool) -> f32 {
        let pw = pill_w("Off");
        let left = cx - self.switch_w() / 2.0;
        self.rect(BOX_TRACK, left, y - 2.0, self.switch_w(), 28.0);
        self.pill(kind, param, 0, left + 2.0, y, pw, if on { "On" } else { "Off" }, on).inert = inert;
        left
    }

    fn switch_w(&self) -> f32 {
        pill_w("Off") + 4.0
    }

    /// Pills on a track centred at `cx`.
    fn pills_centred(&mut self, kind: i32, param: i32, items: &[(String, bool, i32)], cx: f32, y: f32, inert: bool) {
        let from = self.pills.len();
        self.pill_row(kind, param, cx - self.pills_like.row_w(items, 2.0) / 2.0, y, items, 2.0);
        for p in &mut self.pills[from..] {
            p.inert = inert;
        }
    }

    /// The name before a header control that starts at `left`; returns the name's left edge.
    fn header_name(&mut self, name: &str, left: f32, inert: bool) -> f32 {
        if name.is_empty() {
            return left;
        }
        let (w, right) = (text_w(name) + 4.0, left - 6.0);
        self.texts.push(PanelText {
            x: (right - w) * Z,
            y: 13.5 * Z,
            w: w * Z,
            h: 16.0 * Z,
            text: s(name),
            color: if inert { TEXT_DIM.with_alpha(0.3) } else { TEXT_DIM },
            size: 12.0 * Z,
            weight: 600,
            align: 2,
        });
        right - w
    }

    /// The name line of a control column.
    pub(super) fn name(&mut self, x: f32, w: f32, y: f32, text: &str, dim: bool) {
        self.texts.push(PanelText {
            x: (x - 8.0) * Z,
            y: y * Z,
            w: (w + 16.0) * Z,
            h: 16.0 * Z,
            text: s(text),
            color: if dim { TEXT.with_alpha(0.4) } else { TEXT },
            size: 12.0 * Z,
            weight: 600,
            align: 1,
        });
    }
}
