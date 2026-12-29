//! Shared by the self-test sections: the step type, synthetic input events, live panel positions and the
//! helpers more than one area uses.

use crate::controller::Controller;
use crate::{AppWindow, Studio};
use dstudio_core::TrackKind;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, SharedString};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) type Ctl = Rc<RefCell<Controller>>;

pub(super) enum Step {
    Do(&'static str, Box<dyn Fn(&AppWindow)>),
    /// Like `Do`, but computes coordinates from the controller first (the closure must
    /// release its borrow before dispatching events).
    DoC(&'static str, Box<dyn Fn(&AppWindow, &Ctl)>),
    Check(&'static str, Box<dyn Fn(&Controller, &AppWindow) -> Result<(), String>>),
}

/// Height of the in-window menu bar (Linux draws the MenuBar inside the window above the content;
/// macOS and Windows use native ones, so 0). Layout anchors are in content coordinates and
/// pointer events in window coordinates, so every pointer event is moved down by this much.
pub(super) fn menu_bar_h() -> f32 {
    APP.with(|a| {
        let a = a.borrow().as_ref().and_then(|w| w.upgrade()).expect("self-test window");
        let full = a.window().size().to_logical(a.window().scale_factor()).height;
        (full - a.get_content_height()).max(0.0)
    })
}
/// Sends an event to the window, moving pointer positions from content to window coordinates.
/// Modifier keys are noted as held, as the window's real key events are (keys::track_modifiers).
pub(super) fn dispatch(w: &slint::Window, e: WindowEvent) {
    let dy = menu_bar_h();
    let at = |p: LogicalPosition| LogicalPosition::new(p.x, p.y + dy);
    let e = match e {
        WindowEvent::PointerPressed { position, button } => WindowEvent::PointerPressed { position: at(position), button },
        WindowEvent::PointerReleased { position, button } => WindowEvent::PointerReleased { position: at(position), button },
        WindowEvent::PointerMoved { position } => WindowEvent::PointerMoved { position: at(position) },
        WindowEvent::PointerScrolled { position, delta_x, delta_y } => {
            WindowEvent::PointerScrolled { position: at(position), delta_x, delta_y }
        }
        WindowEvent::KeyPressed { text } => {
            crate::keys::note_modifier(&text, true);
            WindowEvent::KeyPressed { text }
        }
        WindowEvent::KeyReleased { text } => {
            crate::keys::note_modifier(&text, false);
            WindowEvent::KeyReleased { text }
        }
        e => e,
    };
    w.dispatch_event(e);
}

pub(super) fn press(app: &AppWindow, x: f32, y: f32) {
    let w = app.window();
    let p = LogicalPosition::new(x, y);
    dispatch(w, WindowEvent::PointerMoved { position: p });
    dispatch(w, WindowEvent::PointerPressed { position: p, button: PointerEventButton::Left });
}
pub(super) fn release(app: &AppWindow, x: f32, y: f32) {
    dispatch(app.window(), WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
}
pub(super) fn click(app: &AppWindow, x: f32, y: f32) {
    press(app, x, y);
    release(app, x, y);
}
pub(super) fn drag(app: &AppWindow, x0: f32, y0: f32, x1: f32, y1: f32) {
    press(app, x0, y0);
    for i in 1..=12 {
        let t = i as f32 / 12.0;
        dispatch(app.window(), WindowEvent::PointerMoved { position: LogicalPosition::new(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t) });
    }
    release(app, x1, y1);
}
pub(super) fn key(app: &AppWindow, text: impl Into<SharedString> + Clone, primary: bool, shift: bool) {
    let w = app.window();
    if primary {
        dispatch(w, WindowEvent::KeyPressed { text: Key::Control.into() });
    }
    if shift {
        dispatch(w, WindowEvent::KeyPressed { text: Key::Shift.into() });
    }
    dispatch(w, WindowEvent::KeyPressed { text: text.clone().into() });
    dispatch(w, WindowEvent::KeyReleased { text: text.into() });
    if shift {
        dispatch(w, WindowEvent::KeyReleased { text: Key::Shift.into() });
    }
    if primary {
        dispatch(w, WindowEvent::KeyReleased { text: Key::Control.into() });
    }
}

/// Space reached the transport: it plays, or says that it can't in a run without an audio device.
pub(super) fn space_plays(c: &Controller) -> bool {
    if c.engine.device_running() {
        return c.engine.transport().playing;
    }
    c.status_message().is_some_and(|s| s.starts_with("No audio device"))
}

/// Press `text` with Alt (⌥) held, and the primary modifier too when `primary`.
pub(super) fn key_alt(app: &AppWindow, text: impl Into<SharedString> + Clone, primary: bool) {
    let w = app.window();
    if primary {
        dispatch(w, WindowEvent::KeyPressed { text: Key::Control.into() });
    }
    dispatch(w, WindowEvent::KeyPressed { text: Key::Alt.into() });
    dispatch(w, WindowEvent::KeyPressed { text: text.clone().into() });
    dispatch(w, WindowEvent::KeyReleased { text: text.into() });
    dispatch(w, WindowEvent::KeyReleased { text: Key::Alt.into() });
    if primary {
        dispatch(w, WindowEvent::KeyReleased { text: Key::Control.into() });
    }
}

pub(super) fn type_text(app: &AppWindow, s: &str) {
    let w = app.window();
    for ch in s.chars() {
        let t: SharedString = ch.to_string().into();
        dispatch(w, WindowEvent::KeyPressed { text: t.clone() });
        dispatch(w, WindowEvent::KeyReleased { text: t });
    }
}

pub(super) fn approx(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

thread_local! {
    /// The window under test, for the layout getters below.
    pub(super) static APP: RefCell<Option<slint::Weak<AppWindow>>> = const { RefCell::new(None) };
}

/// Where the panels are right now (AppWindow.anchors, window units). Every click target is an
/// offset from one of these or from a position the controller reports, never a fixed window
/// point, so a layout change in one panel does not move the targets in another.
pub(super) fn geo() -> crate::LayoutAnchors {
    APP.with(|a| a.borrow().as_ref().and_then(|w| w.upgrade()).map(|a| a.get_anchors())).expect("self-test window")
}
/// Size of the content area in window units (the window less any in-window menu bar), the space
/// the layout anchors are measured in.
pub(super) fn win() -> (f32, f32) {
    APP.with(|a| {
        let a = a.borrow().as_ref().and_then(|w| w.upgrade()).expect("self-test window");
        let s = a.window().size().to_logical(a.window().scale_factor());
        (s.width, a.get_content_height().min(s.height))
    })
}
/// Lanes origin (ruler top-left) and the top of track 0's row.
pub(super) fn lane_x() -> f32 {
    geo().lanes_x
}
pub(super) fn lane_y0() -> f32 {
    geo().lanes_y
}
pub(super) fn track0_y() -> f32 {
    geo().tracks_y
}
/// Top of the bottom panel (Devices or Clip tab, or the mixer).
pub(super) fn bottom_y() -> f32 {
    geo().bottom_y
}
/// Top of its part with the header row, the inspector and the devices: under the clip editor when
/// the two are stacked.
pub(super) fn devices_y() -> f32 {
    geo().devices_y
}
pub(super) fn bottom_x() -> f32 {
    geo().bottom_x
}
/// Left edge of the track header column.
pub(super) fn tracks_x() -> f32 {
    geo().tracks_x
}
/// Left edge of the 1440-unit transport block in the header.
pub(super) fn transport_x() -> f32 {
    geo().transport_x
}
/// Bottom edge of the bottom panel.
pub(super) fn bottom_end() -> f32 {
    win().1 - 5.0
}
/// A point over the lanes, and one over the track headers, for wheel events.
pub(super) fn lanes_point() -> LogicalPosition {
    LogicalPosition::new(lane_x() + 446.35, track0_y() + 155.5)
}
fn headers_point() -> LogicalPosition {
    LogicalPosition::new(tracks_x() + 37.35, track0_y() + 155.5)
}

pub(super) const PITCH: f32 = crate::timeline::TRACK_PITCH;

/// Piano-roll texture origin in the window.
pub(super) fn pr_origin() -> (f32, f32) {
    (bottom_x() + crate::clip_editor::pianoroll::PANEL_ORIGIN.0, bottom_y() + crate::clip_editor::pianoroll::PANEL_ORIGIN.1)
}

/// What the window shows: a fresh frame drawn through Slint's caches, the way the screen gets it
/// (not our own textures). Take it with the controller unborrowed, so the frame also renders the
/// timeline and piano roll.
pub(super) struct Shot {
    pub(super) buf: slint::SharedPixelBuffer<slint::Rgba8Pixel>,
    pub(super) scale: f32,
    dy: f32,
}

impl Shot {
    pub(super) fn take(app: &AppWindow) -> Option<Shot> {
        let buf = app.window().take_snapshot().inspect_err(|e| eprintln!("self-test: snapshot failed: {e}")).ok()?;
        Some(Shot { buf, scale: app.window().scale_factor(), dy: menu_bar_h() })
    }

    /// The colour at content point (x, y).
    pub(super) fn at(&self, x: f32, y: f32) -> Option<[u8; 3]> {
        let (px, py) = ((x * self.scale) as u32, ((y + self.dy) * self.scale) as u32);
        (px < self.buf.width() && py < self.buf.height()).then(|| {
            let p = self.buf.as_slice()[(py * self.buf.width() + px) as usize];
            [p.r, p.g, p.b]
        })
    }
}

/// Synth device card origin in the window (bottom panel 306 pt at y 509; card at panel 263.5, 34).
pub(super) fn synth() -> (f32, f32) {
    (bottom_x() + 263.5, bottom_y() + 34.0)
}

pub(super) fn double_click(app: &AppWindow, x: f32, y: f32) {
    click(app, x, y);
    click(app, x, y);
}

/// Window point inside row `i` of the open routing menu (Add track, add send, Out; src/routing.rs).
/// Labels of the open context menu's rows (track, lane, clip and Add track menus).
pub(super) fn menu_labels(a: &AppWindow) -> Vec<String> {
    let items = a.global::<Studio>().get_menu_items();
    (0..items.row_count()).filter_map(|i| items.row_data(i)).map(|m| m.label.to_string()).collect()
}

/// Window point of the open context menu's row `label`.
pub(super) fn menu_row_xy(a: &AppWindow, label: &str) -> Option<(f32, f32)> {
    let s = a.global::<Studio>();
    let items = s.get_menu_items();
    let m = (0..items.row_count()).filter_map(|i| items.row_data(i)).find(|m| m.label == label)?;
    Some((s.get_menu_x() + 40.0, s.get_menu_y() + m.y + crate::clip_editor::clipedit::MENU_ROW / 2.0))
}

/// Click `label` in the open submenu of the open context menu.
pub(super) fn click_submenu(a: &AppWindow, label: &str) {
    use crate::clip_editor::clipedit::{MENU_ROW, MENU_W};
    let s = a.global::<Studio>();
    let items = s.get_sub_items();
    let Some(m) = (0..items.row_count()).filter_map(|i| items.row_data(i)).find(|m| m.label == label) else {
        eprintln!("self-test: no {label} in the submenu");
        return;
    };
    click(a, s.get_menu_x() + MENU_W - 4.0 + 40.0, s.get_menu_y() + s.get_sub_y() + m.y + MENU_ROW / 2.0);
}

pub(super) fn insp_in() -> (f32, f32) {
    (bottom_x() + 80.0, bottom_y() + 37.0 + 9.5)
}

/// Settings panel origin (a 960 x 820 pt window at x 255, y 6.5, in 85 % units) and width.
pub(super) fn set_x() -> f32 {
    geo().settings_x
}
pub(super) fn set_y() -> f32 {
    geo().settings_y
}
pub(super) fn set_w() -> f32 {
    geo().settings_w
}
/// The Settings sidebar: pages start at its right edge.
pub(super) const SIDEBAR_W: f32 = 153.0;
/// Settings panel sidebar row centres.
pub(super) fn settings_row(i: usize) -> (f32, f32) {
    (set_x() + 10.2 + 65.0, set_y() + 95.2 + i as f32 * 27.2 + 12.75)
}

// ------------------------------------------------------------------ plugin devices

/// Index of the first track of `kind`.
pub(super) fn track_of(c: &Controller, kind: TrackKind) -> Option<usize> {
    c.project().tracks.iter().position(|t| t.kind == kind)
}

/// Put the lanes back at the top. A new track scrolls into view, so in a short window the steps
/// that aim at the first tracks need this after one was added.
pub(super) fn lanes_to_top() -> Step {
    Step::DoC(
        "the lanes back at the top",
        Box::new(|_, ctl| {
            let mut c = ctl.borrow_mut();
            c.view.scroll_y = 0.0;
            c.ui_dirty = true;
        }),
    )
}

/// Scroll the track list (wheel over the headers) so track `i` is fully visible, then click its header.
pub(super) fn click_track_header(a: &AppWindow, ctl: &Ctl, i: usize) {
    let (sy, lanes_h) = {
        let c = ctl.borrow();
        (c.view.scroll_y as f32, c.lanes_size.1)
    };
    let y = track0_y() + i as f32 * PITCH - sy;
    let bottom = lane_y0() + lanes_h - 30.5;
    if y < track0_y() || y + 74.0 > bottom {
        let target = i as f32 * PITCH;
        dispatch(a.window(), WindowEvent::PointerMoved { position: headers_point() });
        dispatch(a.window(), WindowEvent::PointerScrolled { position: headers_point(), delta_x: 0.0, delta_y: sy - target });
        if let Ok(mut c) = ctl.try_borrow_mut() {
            c.update_ui(a);
        }
    }
    let sy = ctl.borrow().view.scroll_y as f32;
    click(a, tracks_x() + 37.35, track0_y() + i as f32 * PITCH + 10.0 - sy);
}

/// Window centre of browser tree row `i`.
pub(super) fn tree_row_xy(a: &AppWindow, i: usize) -> (f32, f32) {
    let sc = a.global::<Studio>().get_tree_scroll();
    (geo().browser_x + 110.0, crate::devices::TREE_Y + crate::devices::TREE_TOP + i as f32 * crate::devices::TREE_ROW + 10.5 - sc)
}

pub(super) fn tree_labels(a: &AppWindow) -> Vec<(i32, String, String, bool)> {
    let m = a.global::<Studio>().get_tree();
    (0..slint::Model::row_count(&m))
        .filter_map(|i| slint::Model::row_data(&m, i))
        .map(|r| (r.depth, r.label.to_string(), r.place.to_string(), r.leaf))
        .collect()
}

pub(super) fn tree_row_of(a: &AppWindow, label: &str) -> Option<usize> {
    tree_labels(a).iter().position(|r| r.1 == label && r.3)
}

pub(super) fn cards(a: &AppWindow) -> Vec<crate::DeviceCard> {
    let m = a.global::<Studio>().get_device_cards();
    (0..slint::Model::row_count(&m)).filter_map(|i| slint::Model::row_data(&m, i)).collect()
}

pub(super) fn card_named(a: &AppWindow, name: &str) -> Option<crate::DeviceCard> {
    cards(a).into_iter().find(|c| c.name == name)
}

/// The named card after scrolling the chain until the whole card is on screen.
pub(super) fn card_in_view(a: &AppWindow, ctl: &Ctl, name: &str) -> Option<crate::DeviceCard> {
    let refresh = || {
        if let Ok(mut c) = ctl.try_borrow_mut() {
            c.update_ui(a);
        }
    };
    refresh();
    let cd = card_named(a, name)?;
    let left = crate::devices::CHAIN_AREA_X + 8.0 - cd.x;
    let over = cd.x + cd.width + 5.0 - geo().bottom_w;
    if left > 0.0 {
        ctl.borrow_mut().chain_scroll_by(left);
    } else if over > 0.0 {
        ctl.borrow_mut().chain_scroll_by(-over);
    }
    refresh();
    card_named(a, name)
}

/// Card-relative point -> window point.
pub(super) fn card_xy(c: &crate::DeviceCard, x: f32, y: f32) -> (f32, f32) {
    (5.0 + c.x + x, bottom_y() + 34.0 + y)
}

/// Centre of row `i` of the device popup list (same clamping as ui/app.slint), scrolled into view.
pub(super) fn devmenu_row(a: &AppWindow, i: usize) -> (f32, f32) {
    let s = a.global::<Studio>();
    let (w, h) = (s.get_devmenu_w(), s.get_devmenu_h());
    let x = s.get_devmenu_x().min(win().0 - 5.0 - w).max(5.0);
    let y = s.get_devmenu_y().min(win().1 - 5.0 - h).max(5.0);
    let row = s.get_devmenu_items().row_data(i).map_or(0.0, |m| m.y) + 10.25;
    let head = if s.get_devmenu_title().is_empty() { 0.0 } else { crate::devices_ui::device_menu::HEAD_H };
    let (y, h) = (y + head, h - head);
    // A list taller than the window scrolls: wheel a row that is out of view to the middle.
    let scroll = (row - h / 2.0).clamp(0.0, (s.get_devmenu_content_h() - h).max(0.0));
    if scroll > 0.0 {
        let p = LogicalPosition::new(x + w / 2.0, y + h / 2.0);
        dispatch(a.window(), WindowEvent::PointerMoved { position: p });
        dispatch(a.window(), WindowEvent::PointerScrolled { position: p, delta_x: 0.0, delta_y: -scroll });
    }
    (x + 40.0, y + row - scroll)
}

/// Moves the pointer over the folder `label` of the menu a device is chosen from.
pub(super) fn devmenu_open_folder(a: &AppWindow, ctl: &Ctl, label: &str) {
    ctl.borrow_mut().update_ui(a);
    if let Some(i) = devmenu_labels(a).iter().position(|r| r.0 == label) {
        let (x, y) = devmenu_row(a, i);
        dispatch(a.window(), WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
        ctl.borrow_mut().update_ui(a);
    }
}

/// Centre of the row `label` of a folder that is open beside the menu.
pub(super) fn devmenu_side_row(a: &AppWindow, label: &str) -> Option<(f32, f32)> {
    let sides = a.global::<Studio>().get_devmenu_sides();
    let mut sides = (0..sides.row_count()).filter_map(|k| sides.row_data(k));
    sides.find_map(|s| {
        let y = (0..s.items.row_count()).filter_map(|i| s.items.row_data(i)).find(|m| m.label == label)?.y;
        Some((s.x + 40.0, s.y + y + 10.25))
    })
}

pub(super) fn devmenu_labels(a: &AppWindow) -> Vec<(String, String, bool)> {
    let m = a.global::<Studio>().get_devmenu_items();
    (0..slint::Model::row_count(&m))
        .filter_map(|i| slint::Model::row_data(&m, i))
        .map(|r| (r.label.to_string(), r.shortcut.to_string(), r.enabled))
        .collect()
}

pub(super) fn lane_points(c: &Controller, track: usize, target: &dstudio_core::AutomationTarget) -> Vec<(i64, f32, f32)> {
    let Some(t) = c.project().tracks.get(track) else { return Vec::new() };
    c.model_lane(Some(t.id), target).map(|l| l.points.iter().map(|p| (p.time, p.value, p.curve)).collect()).unwrap_or_default()
}

pub(super) fn with_shift(a: &AppWindow, f: impl FnOnce()) {
    dispatch(a.window(), WindowEvent::KeyPressed { text: Key::Shift.into() });
    f();
    dispatch(a.window(), WindowEvent::KeyReleased { text: Key::Shift.into() });
}

/// The Add device card's x in the bottom panel, after scrolling the chain until the whole card
/// is on screen (a narrow window or a long chain can push it past the right edge).
pub(super) fn add_card_x(a: &AppWindow, ctl: &Ctl) -> f32 {
    let refresh = || {
        if let Ok(mut c) = ctl.try_borrow_mut() {
            c.update_ui(a);
        }
    };
    refresh();
    let over = a.global::<Studio>().get_add_device_x() + 182.5 + 5.0 - geo().bottom_w;
    if over > 0.0 {
        ctl.borrow_mut().chain_scroll_by(-over);
        refresh();
    }
    a.global::<Studio>().get_add_device_x()
}

/// Clicks through the Add device panel, a row's label at a time, scrolling to a row out of view.
pub(super) fn add_panel_pick(a: &AppWindow, ctl: &Ctl, path: &[&str]) {
    let refresh = || {
        if let Ok(mut c) = ctl.try_borrow_mut() {
            c.update_ui(a);
        }
    };
    let x = bottom_x() + add_card_x(a, ctl) + 60.0;
    for label in path {
        let s = a.global::<Studio>();
        // An effect can share its folder's name; it stands below it.
        let Some(r) = s.get_add_rows().iter().filter(|r| r.label == *label).last() else { return };
        s.invoke_add_scroll_by(s.get_add_scroll() + 100.0 - r.y);
        refresh();
        click(a, x, bottom_y() + 34.5 + 56.5 + r.y - s.get_add_scroll() + r.h / 2.0);
        refresh();
    }
}

/// Opens `page` of the Add device panel, from whatever page it stands on.
pub(super) fn add_panel_page(a: &AppWindow, ctl: &Ctl, page: &str) {
    let x = add_card_x(a, ctl);
    if a.global::<Studio>().get_add_back() {
        click(a, bottom_x() + x + 60.0, bottom_y() + 34.5 + 13.0);
    }
    add_panel_pick(a, ctl, &[page]);
}

/// Stands the Add device panel on the open folder `category` of the built-in devices.
pub(super) fn add_panel_folder(a: &AppWindow, ctl: &Ctl, category: &str) {
    add_panel_page(a, ctl, "Built-in");
    // The page keeps the folder that was open on it, and a click would close it.
    if !a.global::<Studio>().get_add_rows().iter().any(|r| r.label == category && r.open) {
        add_panel_pick(a, ctl, &[category]);
    }
}

/// Adds the effect `name` at the end of the chain through the Add device panel.
pub(super) fn add_effect(a: &AppWindow, ctl: &Ctl, name: &str) {
    let Some(def) = dstudio_core::builtin::all().iter().find(|d| d.name == name) else { return };
    add_panel_folder(a, ctl, def.category);
    add_panel_pick(a, ctl, &[name]);
}

pub(super) fn add_panel_labels(a: &AppWindow) -> Vec<String> {
    a.global::<Studio>().get_add_rows().iter().map(|r| r.label.to_string()).collect()
}

/// Window centre of Browser › Files row `i` (rows as pushed to the UI).
pub(super) fn files_row_xy(a: &AppWindow, i: usize) -> Option<(f32, f32)> {
    let s = a.global::<Studio>();
    let r = s.get_files().row_data(i)?;
    Some((geo().browser_x + 115.0, geo().browser_y + s.get_files_list_y() + 0.5 + r.y - s.get_files_scroll() + r.h / 2.0))
}

pub(super) fn files_row_of(a: &AppWindow, label: &str) -> Option<usize> {
    let m = a.global::<Studio>().get_files();
    (0..m.row_count()).find(|&i| m.row_data(i).is_some_and(|r| r.kind == 0 && r.label == label))
}
