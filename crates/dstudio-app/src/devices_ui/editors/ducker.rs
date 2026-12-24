//! The Ducker's card and window: the volume curve with its ready shapes, Length, Band and Split,
//! the Trigger and the dials. The curve itself is edited like a Shaper lane (see the parent module).

use super::*;

/// The card's curve, and the box its pills' row and the Trigger stand in.
pub(super) const CARD: ShGeo = ShGeo {
    strip_y: 38.5,
    well: (8.0, 67.0, 484.0, 146.0),
    plot: (48.0, 75.0, 483.0, 206.0),
    trigger: (191.0, 246.0, 119.0, 19.0),
    ..SH_CARD
};
/// The window's, from the display's corner; the ready shapes stand in a row under the display.
pub(super) const WIN: ShGeo = ShGeo { well: (0.0, 0.0, 742.0, 253.0), plot: (60.0, 37.0, 728.0, 242.0), ..SH_CARD };

/// Mix, Shift, Threshold and Output: parameter and dial centre.
const DIALS: [(usize, f32); 4] = [(dk::MIX, 39.0), (dk::SHIFT, 130.5), (dk::THRESHOLD, 370.0), (dk::OUTPUT, 461.5)];

/// The row of ready shapes: its top and height, each bank tab (left edge, width), the first
/// picture's left edge, their spacing and size.
pub(crate) const SHAPES_H: f32 = 41.0;
const ROW_Y: f32 = 268.0;
const ROW_H: f32 = 24.0;
const TABS: [(f32, f32); 2] = [(8.0, 28.0), (45.0, 22.0)];
const PICTURES: (f32, f32) = (78.0, 41.0);
const PICTURE: (f32, f32) = (35.0, 13.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum DuckHit {
    Shapes,
    Length,
    /// A bank of ready shapes, and one of the shown bank's shapes.
    Bank(usize),
    Shape(usize),
}

impl Controller {
    /// The bank of ready shapes the window shows: the one picked, else the curve's own.
    fn duck_bank(&self, d: &Device, def: &DeviceDef) -> usize {
        let own = || dk::matching_shape(&dk::points(&self.values(d, def))).map_or(0, |(bank, _)| bank);
        self.devices.panel.editors.lane.get(&d.id).copied().unwrap_or_else(own).min(dk::BANKS.len() - 1)
    }

    /// The card's pills, left to right.
    fn duck_pills(&self, d: &Device, def: &DeviceDef) -> Vec<(StripPill, String)> {
        let values = self.values(d, def);
        let shape = dk::matching_shape(&dk::points(&values));
        let shape = shape.map_or_else(|| "Custom".to_string(), |(b, i)| format!("{} \u{b7} {}", dk::BANKS[b], dk::SHAPES[b][i].name));
        let mut row = Vec::with_capacity(4);
        let mut x = 8.0;
        let mut push = |hit: Hit, name: &'static str, value: String, longest: &str, menu: bool, joined: bool| {
            let value_x = if name.is_empty() { x + 8.0 } else { x + 13.0 + value_width(name) };
            let w = (value_x - x + value_width(longest) + if menu { 22.0 } else { 8.0 }).ceil();
            row.push((StripPill { hit, x, w, name, value_x, menu }, value));
            x += w + if joined { 0.0 } else { STRIP_GAP };
        };
        let text = |i: usize| def.params[i].format(values[i]);
        let banded = values[dk::BAND] >= 0.5;
        push(Hit::Duck(DuckHit::Shapes), "Curve", shape, "Duck \u{b7} Quickstep", true, false);
        push(Hit::Duck(DuckHit::Length), "Length", text(dk::LENGTH), "1/8", true, false);
        push(Hit::Band, "Band", text(dk::BAND), "Lows", true, banded);
        if banded {
            push(Hit::Split, "", text(dk::SPLIT), "8.88 kHz", false, false);
        }
        row
    }

    pub(super) fn ducker_card(&self, d: &Device, def: &'static DeviceDef, card: &mut DeviceCard) {
        let _g = ShScope::on_card(CARD);
        let (hit, _) = self.hover_of(d.id);
        let values = self.values(d, def);
        let mut c = Canvas::default();
        for (pill, value) in self.duck_pills(d, def) {
            draw_pill(&pill, CARD.strip_y, &value, card.accent, hit == pill.hit, 1.0, &mut c);
        }
        let pts = self.duck_curve(d, def, &values, card.accent, &mut c);
        self.draw_trigger(d, def, &mut c);
        let synced = values[dk::TRIGGER] < 0.5;
        let knobs: Vec<PanelKnob> =
            DIALS.iter().map(|&(i, x)| PanelKnob { dim: i == dk::THRESHOLD && synced, ..knob(def, values[i], i, x) }).collect();
        card.knobs = ModelRc::from(Rc::new(VecModel::from(knobs)));
        let cursor = match hit {
            Hit::Duck(_) | Hit::Band | Hit::Trigger => CURSOR_POINTER,
            Hit::Split => CURSOR_NS,
            _ => curve_cursor(hit, &pts),
        };
        card.canvas = c.into_canvas(def.layout.fixed_width, cursor);
    }

    /// The curve in the current geometry, its rulers and, while sound runs through it, where in the
    /// cycle it is.
    fn duck_curve(&self, d: &Device, def: &DeviceDef, values: &[f32], accent: Color, c: &mut Canvas) -> Vec<Point> {
        let g = sh_geo();
        let pts = dk::points(values);
        c.fill(PathData::default().rrect(g.well.0, g.well.1, g.well.2, g.well.3, 6.0), WELL);
        self.curve_grid(d.id, c);
        for (y, text) in [(1.0, "100%"), (0.5, "50%"), (0.0, "0%")] {
            let r = ruler_box(y);
            c.text(r.0, r.1, r.2, r.3, text, ink(0.5), 10.0, 600, 0);
            c.stroke(PathData::default().m(g.plot.0, sh_py(y)).l(g.plot.2, sh_py(y)), ink(0.05), 1.0);
        }
        self.curve_draw(d.id, CurveOf::Ducker, &pts, accent, true, c);
        let phase = self.devices.panel.canvas.readouts.get(&d.id).and_then(|r| r.get(dk::READ_PHASE));
        if let Some(phase) = phase.filter(|_| self.engine.transport().playing) {
            let at = phase - values[dk::SHIFT] / 100.0;
            let at = if values[dk::TRIGGER] < 0.5 { at.rem_euclid(1.0) } else { at };
            if (0.0..1.0).contains(&at) {
                let (x, y) = (sh_px(at), sh_py(sh::eval(&pts, at)));
                c.stroke(PathData::default().m(x, g.plot.1).l(x, g.plot.3), alpha(accent, 0.45), 1.0);
                c.fill(PathData::default().circle(x, y, 3.0), accent);
            }
        }
        if let Some((x, y)) = self.curve_readout(d.id, &pts) {
            let left = 1.0 - values[dk::MIX] / 100.0 * (1.0 - y);
            self.curve_bubble(x, y, def.params[dk::MIX].format(100.0 * left), c);
        }
        pts
    }

    /// The window's picture: the curve across the display (`w` pt wide) and the ready shapes below.
    pub(crate) fn ducker_window_canvas(&self, d: &Device, def: &'static DeviceDef, accent: Color, w: f32, h: f32) -> PanelCanvas {
        let _g = ShScope::new(WIN);
        let (hit, _) = self.hover_of(d.id);
        let mut c = Canvas::default();
        let pts = self.duck_curve(d, def, &self.values(d, def), accent, &mut c);
        let own = dk::matching_shape(&pts);
        c.text(WIN.plot.0, 11.0, 40.0, 16.0, "Curve", ink(0.45), 12.0, 600, 0);
        let name = own.map_or("Custom", |(b, i)| dk::SHAPES[b][i].name);
        c.text(WIN.plot.0 + 38.0, 11.0, 120.0, 16.0, name, accent, 12.0, 600, 0);

        let bank = self.duck_bank(d, def);
        for (i, (x, w)) in TABS.into_iter().enumerate() {
            let on = if i == bank { 1.0 } else { 0.45 };
            c.text(x, ROW_Y, w + 4.0, ROW_H, dk::BANKS[i], ink(if hit == Hit::Duck(DuckHit::Bank(i)) { 1.0 } else { on }), 12.0, 600, 0);
        }
        let (x0, step) = PICTURES;
        c.fill(PathData::default().rrect(x0 - 2.0, ROW_Y - 1.0, step * dk::SHAPES[bank].len() as f32 + 2.0, ROW_H + 2.0, 8.0), ink(0.02));
        for (i, s) in dk::SHAPES[bank].iter().enumerate() {
            let left = x0 + step * i as f32 + 2.0;
            let at = |p: (f32, f32)| (left + p.0 * PICTURE.0, ROW_Y + 5.5 + (1.0 - p.1) * PICTURE.1);
            let line: Vec<(f32, f32)> = curve_line(&sh::shape_points(s), 40).into_iter().map(at).collect();
            let color = if own == Some((bank, i)) { accent } else { ink(if hit == Hit::Duck(DuckHit::Shape(i)) { 0.9 } else { 0.4 }) };
            c.stroke(PathData::default().poly(&line), color, 1.0);
        }
        PanelCanvas {
            visible: true,
            w: w * Z,
            h: h * Z,
            paths: ModelRc::from(Rc::new(VecModel::from(c.paths))),
            texts: ModelRc::from(Rc::new(VecModel::from(c.texts))),
            interactive: true,
            cursor: if matches!(hit, Hit::Duck(_)) { CURSOR_POINTER } else { curve_cursor(hit, &pts) },
            ..Default::default()
        }
    }

    pub(super) fn ducker_hit(&self, d: &Device, def: &DeviceDef, p: (f32, f32), window: bool) -> Hit {
        if window {
            if let Some(i) = TABS.iter().position(|t| in_rect(p, t.0 - 3.0, ROW_Y, t.1 + 6.0, ROW_H)) {
                return Hit::Duck(DuckHit::Bank(i));
            }
            if in_rect(p, PICTURES.0, ROW_Y, PICTURES.1 * dk::SHAPES[0].len() as f32 - 0.1, ROW_H) {
                return Hit::Duck(DuckHit::Shape(((p.0 - PICTURES.0) / PICTURES.1) as usize));
            }
        } else {
            if let Some((pill, _)) = self.duck_pills(d, def).iter().find(|(r, _)| in_rect(p, r.x, CARD.strip_y, r.w, STRIP_H)) {
                return pill.hit;
            }
            let (x, y, w, h) = CARD.trigger;
            if in_rect(p, x, y, w, h) {
                return Hit::Trigger;
            }
        }
        let w = sh_geo().well;
        if in_rect(p, w.0, w.1, w.2, w.3) { curve_hit(p, &dk::points(&self.values(d, def))) } else { Hit::None }
    }

    pub(super) fn ducker_event(&mut self, device: DeviceId, def: &'static DeviceDef, e: CanvasEvent, hit: Hit) {
        let p = e.pt();
        let step = |w: f32| if w > 0.0 { 1 } else { -1 };
        match (e.kind, hit) {
            (DOWN, Hit::Duck(DuckHit::Shapes)) => self.editor_menu(device, def, MENU_DUCK, e.wx, e.wy),
            (DOWN, Hit::Trigger) => self.editor_menu(device, def, MENU_TRIGGER, e.wx, e.wy),
            (DOWN, Hit::Duck(DuckHit::Length)) => self.begin_param(device, dk::LENGTH, hit, p, e, Some(MENU_CHOICE + dk::LENGTH as i32)),
            (DOWN, Hit::Band) => self.begin_param(device, dk::BAND, hit, p, e, Some(MENU_CHOICE + dk::BAND as i32)),
            (DOWN, Hit::Split) => self.begin_param(device, dk::SPLIT, hit, p, e, None),
            (DOUBLE, Hit::Split) => self.panel_reset(device, dk::SPLIT as i32),
            (WHEEL, Hit::Split) => self.panel_step(device, dk::SPLIT as i32, step(e.wheel), e.shift),
            (DOWN, Hit::Duck(DuckHit::Bank(i))) => {
                self.devices.panel.editors.lane.insert(device, i);
                self.ui_dirty = true;
            }
            (DOWN, Hit::Duck(DuckHit::Shape(i))) => {
                let Some((d, _)) = self.panel_def(device) else { return };
                let bank = self.duck_bank(d, def);
                self.set_many(device, "Edit Shape", dk::shape_writes(bank, i));
            }
            _ => self.curve_event(device, def, CurveOf::Ducker, e, hit),
        }
    }

    /// The Trigger's menu, opened from the window's header.
    pub(crate) fn ducker_trigger_menu(&mut self, device: DeviceId, x: f32, y: f32) {
        if let Some((_, def)) = self.panel_def(device) {
            self.editor_menu(device, def, MENU_TRIGGER, x, y);
        }
    }

    /// Rows of the ready shapes' menu: both banks, a rule between them.
    pub(super) fn duck_shape_rows(&self, d: &Device, def: &DeviceDef) -> Vec<(String, String, Option<MenuPick>, bool)> {
        let own = dk::matching_shape(&dk::points(&self.values(d, def)));
        let all = dk::SHAPES.iter().enumerate().flat_map(|(b, shapes)| (0..shapes.len()).map(move |i| (b, i)));
        all.enumerate()
            .map(|(n, (b, i))| {
                let check = if own == Some((b, i)) { "\u{2713}" } else { "" };
                let pick = MenuPick::View(d.id, SH_SHAPE + n as i32);
                (format!("{} \u{b7} {}", dk::BANKS[b], dk::SHAPES[b][i].name), check.to_string(), Some(pick), b > 0 && i == 0)
            })
            .collect()
    }
}
