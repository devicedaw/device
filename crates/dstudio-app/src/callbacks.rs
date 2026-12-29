//! Slint callbacks: every edit becomes a Command or a transport call.

use crate::controller::{BottomTab, content_size, gain_from_slider};
use crate::keys::{app_text_focused, pick_project_dir};
use crate::track_select::Switch;
use crate::{
    AppWindow, Ctl, Studio, clip_editor, controller, devices, dialogs, feedback, keys, midi_export, settings_search, tools,
    transport_fields, window_buttons, zoom,
};
use dstudio_core::{DeviceId, TrackId};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

thread_local! {
    /// The cursor the timeline lanes ask for, set on hover and pushed by the poll timer.
    pub(crate) static LANE_CURSOR: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// Connect the window's callbacks, all but its key presses (see `keys::connect`).
pub(crate) fn connect(app: &AppWindow, ctl: &Ctl, zoom: &Rc<RefCell<zoom::Zoom>>) {
    let studio = app.global::<Studio>();
    crate::song_rows::bind(app, ctl);

    macro_rules! on {
        ($setter:ident, |$c:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let ctl = ctl.clone();
            let aw = app.as_weak();
            studio.$setter(move |$($a: $t),*| {
                {
                    let mut guard = ctl.borrow_mut();
                    let $c = &mut *guard;
                    $body;
                }
                // Push view models now (outside the rendering notifier), so conditional
                // panels (`if` in Slint) are rebuilt for this state before the next frame.
                if let Some(a) = aw.upgrade() {
                    if let Ok(mut c) = ctl.try_borrow_mut() { c.update_ui(&a); }
                    a.window().request_redraw();
                }
            });
        }};
    }
    // Panels that show only at some sizes are pushed as the size changes, not as the next frame is
    // drawn: a clipped panel keeps its cached picture when its parts change during a frame.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_window_resized(move || {
            if let (Some(a), Ok(mut c)) = (aw.upgrade(), ctl.try_borrow_mut()) {
                c.update_ui(&a);
            }
        });
    }
    on!(on_play_toggle, |c| c.play_toggle());
    on!(on_stop_return, |c| c.stop_return());
    on!(on_toggle_loop, |c| c.toggle_loop());
    on!(on_render_cancel, |c| c.cancel_clip_render());
    on!(on_toggle_metronome, |c| c.toggle_metronome());
    on!(on_record, |c| c.record_toggle());
    on!(on_track_arm, |c, id: i32| c.switch_track(TrackId(id as u64), Switch::Arm));
    on!(on_track_monitor, |c, id: i32| c.switch_track(TrackId(id as u64), Switch::Monitor));
    on!(on_open_input_menu, |c| c.open_input_menu());
    // Return tracks, sends and Out (src/routing.rs).
    on!(on_toggle_returns, |c| c.toggle_returns());
    on!(on_toggle_master_row, |c| c.toggle_master_row());
    on!(on_toggle_sends_open, |c| c.toggle_sends_open());
    on!(on_sends_add_return, |c, id: i32| {
        c.sends_add_return(TrackId(id as u64));
    });
    on!(on_send_new_return, |c, id: i32| {
        c.new_return_with_send(TrackId(id as u64));
    });
    on!(on_open_send_options, |c, id: i32, target: i32, x: f32, y: f32| c.open_send_options(
        TrackId(id as u64),
        TrackId(target as u64),
        x,
        y
    ));
    on!(on_group_fold, |c, id: i32| c.toggle_group_folded(dstudio_core::TrackId(id as u64)));
    on!(on_open_out_menu, |c, x: f32, y: f32| c.open_out_menu(x, y));
    on!(on_open_add_track_menu, |c, x: f32, y: f32| c.open_add_track_menu(x, y));
    on!(on_route_menu_pick, |c, i: i32| c.route_menu_pick(i.max(0) as usize));
    on!(on_route_menu_dismiss, |c| c.route_menu_close());
    on!(on_send_pos, |c, id: i32, target: i32, p: f32| {
        c.set_send_pos(TrackId(id as u64), TrackId(target as u64), p);
    });
    on!(on_send_reset, |c, id: i32, target: i32| {
        c.set_send_level(TrackId(id as u64), TrackId(target as u64), 1.0);
        c.send_gesture_end();
    });
    on!(on_send_toggle_pre, |c, id: i32, target: i32| {
        c.toggle_send_pre(TrackId(id as u64), TrackId(target as u64));
    });
    on!(on_send_gesture_end, |c| c.send_gesture_end());
    on!(on_input_menu_pick, |c, i: i32| c.input_menu_pick(i.max(0) as usize));
    on!(on_input_menu_dismiss, |c| c.input_menu_close());
    on!(on_toggle_settings, |c| c.toggle_settings());
    on!(on_close_settings, |c| c.close_settings());
    on!(on_export_close, |c| c.dialogs_close());
    on!(on_export_run, |c| c.export_run());
    on!(on_export_bits, |c, b: bool| c.export_set_bits(b));
    on!(on_export_rate, |c, b: bool| c.export_set_rate(b));
    on!(on_export_format, |c, b: bool| c.export_set_mp3(b));
    on!(on_export_pick_recipe, |c, i: i32| c.export_pick_recipe(i));
    on!(on_export_toggle_menu, |c, menu: i32| if let Some(menu) = dialogs::ExportMenu::from_index(menu) {
        c.export_toggle_menu(menu)
    });
    on!(on_export_set_bar, |c, last: bool, t: slint::SharedString| c.export_set_bar(last, t.as_str()));
    on!(on_export_replace_answer, |c, answer: i32| c.export_replace_answer(answer));
    on!(on_smart_toggle, |c| c.smart_fill_toggle());
    on!(on_smart_close, |c| {
        c.smart_close();
    });
    on!(on_smart_pick_tab, |c, tab: i32| c.smart_tab(tab as u8));
    on!(on_smart_edited, |c, text: slint::SharedString| c.smart_text(&text));
    on!(on_smart_open_menu, |c, which: i32| c.smart_menu(crate::smart_fill::BoxMenu::from_index(which)));
    on!(on_smart_pick, |c, row: i32| c.smart_pick(row.max(0) as usize));
    on!(on_smart_query, |c, text: slint::SharedString| c.smart_genre_query(&text));
    on!(on_smart_switch, |c, which: i32| c.smart_switch(which as u8));
    on!(on_smart_create, |c| c.smart_create());
    on!(on_smart_control, |c, i: i32, op: i32, value: f32| c.smart_control(i.max(0) as usize, op, value));
    on!(on_smart_record, |c| c.smart_record());
    on!(on_smart_stop, |c| c.smart_stop());
    on!(on_export_pick, |c, row: i32| c.export_pick(row));
    on!(on_export_name_edited, |c, t: slint::SharedString| c.export_set_name(t.as_str()));
    on!(on_unsaved_cancel, |c| c.dialogs_close());
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_unsaved_dont_save(move || {
            let quit = {
                let mut c = ctl.borrow_mut();
                c.unsaved_continue();
                c.quit_confirmed
            };
            if quit {
                let _ = slint::quit_event_loop();
            } else if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
        });
    }
    // The window's close button, ⌘Q (appmenu.rs) and Alt-F4: ask first about unsaved changes.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        app.window().on_close_requested(move || {
            let Ok(mut c) = ctl.try_borrow_mut() else { return slint::CloseRequestResponse::KeepWindowShown };
            if c.close_request() {
                return slint::CloseRequestResponse::HideWindow;
            }
            drop(c);
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
    }
    // Missing media › Locate… (src/relink.rs): the folder picker runs with the controller NOT borrowed.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_relink_locate(move || {
            let start = ctl.borrow().project_dir.as_ref().and_then(|d| d.parent()).map(Path::to_path_buf);
            let mut dialog = rfd::FileDialog::new().set_title("Locate missing media in");
            if let Some(start) = start {
                dialog = dialog.set_directory(start);
            }
            if let Some(dir) = dialog.pick_folder() {
                ctl.borrow_mut().relink_locate(dir);
            }
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
        });
    }
    on!(on_relink_close, |c| c.relink_close());
    // Folder picker and Save run their native dialogs with the controller NOT borrowed.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_export_choose_dir(move || {
            let start = ctl.borrow().export.dir.clone();
            if let Some(dir) = rfd::FileDialog::new().set_title("Export to").set_directory(&start).pick_folder() {
                ctl.borrow_mut().export_set_dir(dir);
            }
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
        });
    }
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_unsaved_save(move || {
            let existing = ctl.borrow().project_dir.clone();
            let projects = ctl.borrow().files.projects_dir.clone();
            let name = ctl.borrow().project().name.clone();
            if let Some(dir) = existing.or_else(|| pick_project_dir(true, projects, &name)) {
                let mut c = ctl.borrow_mut();
                c.save_to(&dir);
                if !c.doc.is_dirty() {
                    c.unsaved_continue();
                }
                if c.quit_confirmed {
                    let _ = slint::quit_event_loop();
                    return;
                }
            }
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
        });
    }
    // Import Ableton Live Set… runs its file dialog with the controller NOT borrowed.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_menu_action(move |id| {
            if id == "file.import_ableton" {
                // Like every menu action, nothing while a dialog is open.
                if ctl.borrow().modal_open() {
                    return;
                }
                if let Some(file) =
                    rfd::FileDialog::new().set_title("Import Ableton Live Set").add_filter("Ableton Live Set", &["als"]).pick_file()
                {
                    ctl.borrow_mut().import_live_set_request(file);
                }
            } else if id == "file.collect" {
                if !ctl.borrow().modal_open() {
                    crate::keys::run_action(&ctl, &id);
                }
            } else {
                ctl.borrow_mut().menu_action(&id);
            }
            if let Some(a) = aw.upgrade() {
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(&a);
                }
                a.window().request_redraw();
            }
        });
    }
    on!(on_open_recent, |c, i: i32| c.open_recent(i as usize));
    on!(on_updates_close, |c| c.dialogs_close());
    on!(on_updates_download_clicked, |c| c.updates_download());
    on!(on_update_pill_clicked, |c| c.update_pill_clicked());
    on!(on_key_change_choose, |c, i: i32| c.key_change_choice(match i {
        2 => transport_fields::KeyChoice::Transpose,
        1 => transport_fields::KeyChoice::Keep,
        _ => transport_fields::KeyChoice::Cancel,
    }));
    on!(on_crash_answer, |c, restore: bool| c.crash_answer(restore));
    on!(on_general_toggle, |c, i: i32| c.general_toggle(i));
    on!(on_ai_apps_copy, |c| c.mcp_copied());
    on!(on_mcp_answer, |c, allow: bool| c.mcp_answer(allow));
    on!(on_privacy_toggle_crash_reports, |c| c.privacy_toggle_crash_reports());
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_general_choose_projects_folder(move || {
            let start = ctl.borrow().files.projects_dir.clone();
            let dialog = rfd::FileDialog::new().set_title("Choose projects folder");
            let dialog = match start.filter(|d| d.is_dir()) {
                Some(d) => dialog.set_directory(d),
                None => dialog,
            };
            if let Some(dir) = dialog.pick_folder() {
                let mut c = ctl.borrow_mut();
                c.set_projects_folder(dir);
                if let Some(a) = aw.upgrade() {
                    c.update_ui(&a);
                }
            }
        });
    }
    on!(on_ask_answer, |c, yes: bool| c.ask_answer(yes));
    on!(on_ask_toggle_remember, |c| c.ask_toggle_remember());
    on!(on_ask_dismiss, |c| c.ask_dismiss());
    on!(on_undo_history_close, |c| c.dialogs_close());
    on!(on_undo_history_travel, |c, row: i32| c.undo_history_travel(row));
    {
        // A menu item with a shortcut takes that keystroke away from the window (macOS key
        // equivalents), so replay it: a focused text field, the modal gating and the keymap
        // then handle it exactly as if the key had been pressed. Deferred, so the replay
        // runs outside the menu's own event.
        let aw = app.as_weak();
        studio.on_menu_key(move |text, primary, shift| {
            let aw = aw.clone();
            slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                use slint::platform::WindowEvent;
                let Some(a) = aw.upgrade() else { return };
                let s = a.global::<Studio>();
                s.set_menu_replay(true);
                keys::replay_shortcut(&text, primary, shift, |text, down| {
                    a.window().dispatch_event(if down { WindowEvent::KeyPressed { text } } else { WindowEvent::KeyReleased { text } });
                });
                s.set_menu_replay(false);
            });
        });
    }
    on!(on_settings_page_select, |c, i: i32| c.settings_page(i.max(0) as usize));
    on!(on_shortcut_record, |c, row: i32| c.shortcut_record(row.max(0) as usize));
    on!(on_shortcut_compare, |c, row: i32| c.shortcut_compare(row.max(0) as usize));
    on!(on_shortcut_clear, |c, row: i32| c.shortcut_clear(row.max(0) as usize));
    on!(on_shortcuts_reset, |c| c.shortcuts_reset());
    on!(on_shortcuts_search, |c, text: slint::SharedString| c.shortcuts_search(text.as_str()));
    on!(on_settings_search_edited, |c, text: slint::SharedString| c.settings_search(text.as_str()));
    studio.on_settings_row_hit(|query, label| settings_search::row_hit(&query, &label));
    studio.on_settings_help(|label| settings_search::help(&label).into());
    on!(on_settings_dropdown, |c, f: i32| c.settings_dropdown(f));
    on!(on_settings_menu_pick, |c, i: i32| c.settings_menu_pick(i.max(0) as usize));
    on!(on_settings_menu_dismiss, |c| c.settings_menu_dismiss());
    on!(on_settings_toggle_mute, |c| c.settings_toggle_mute());
    on!(on_settings_toggle_pdc, |c| c.settings_toggle_pdc());
    on!(on_settings_rec_offset_nudge, |c, d: i32| c.settings_rec_offset_nudge(d));
    on!(on_settings_rec_offset_typed, |c, t: slint::SharedString| c.settings_rec_offset_typed(&t));
    on!(on_settings_midi_toggle, |c, i: i32| c.midi_toggle_input(i.max(0) as usize));
    on!(on_settings_test, |c| c.settings_test());
    on!(on_add_track, |c| c.add_audio_track());
    on!(on_select_track, |c, id: i32| c.select_track(TrackId(id as u64)));
    on!(on_track_click, |c, id: i32, toggle: bool, range: bool| c.track_click(TrackId(id as u64), toggle, range));
    on!(on_track_menu, |c, id: i32, x: f32, y: f32| c.open_track_menu(TrackId(id as u64), x, y));
    on!(on_open_instrument, |c, id: i32| c.open_instrument(TrackId(id as u64)));
    on!(on_record_options_toggle, |c| c.record_options(!c.rec.options));
    on!(on_record_options_dismiss, |c| c.record_options(false));
    on!(on_count_in_pick, |c, bars: i32| c.set_count_in_bars(bars.max(0) as u8));
    on!(on_midi_record_pick, |c, replace: bool| c.set_midi_record_replace(replace));
    on!(on_track_drag, |c, id: i32, phase: i32, y: f32| c.track_drag(TrackId(id as u64), phase, y));
    on!(on_track_mute, |c, id: i32| c.switch_track(TrackId(id as u64), Switch::Mute));
    on!(on_track_solo, |c, id: i32| c.switch_track(TrackId(id as u64), Switch::Solo));
    on!(on_track_volume, |c, id: i32, p: f32| c.set_linked_gain(TrackId(id as u64), gain_from_slider(p)));
    on!(on_track_pan, |c, id: i32, p: f32| c.set_linked_pan(TrackId(id as u64), p));
    // A field opened in a project that has since been replaced renames nothing.
    on!(on_track_rename, |c, id: i32, t: slint::SharedString, epoch: i32| {
        if epoch == c.doc_epoch as i32 {
            c.rename_track(TrackId(id as u64), t.as_str());
        }
    });
    {
        // Typing in a name field only records the draft: no model push per keystroke.
        let ctl2 = ctl.clone();
        studio.on_track_rename_draft(move |id, t, epoch| {
            if let Ok(mut c) = ctl2.try_borrow_mut()
                && epoch == c.doc_epoch as i32
            {
                c.rename_draft = Some((TrackId(id as u64), t.to_string()));
            }
        });
        let ctl2 = ctl.clone();
        studio.on_track_rename_cancel(move || {
            if let Ok(mut c) = ctl2.try_borrow_mut() {
                c.rename_draft = None;
            }
        });
    }
    on!(on_track_pan_text, |c, id: i32, t: slint::SharedString| {
        if let Some(p) = controller::parse_pan_text(&t) {
            c.set_linked_pan(TrackId(id as u64), p);
        }
    });
    on!(on_strip_text, |c, id: i32, control: i32, t: slint::SharedString| c.strip_text(TrackId(id as u64), control, &t));
    on!(on_track_trim, |c, id: i32, db: f32| {
        c.set_track_trim(TrackId(id as u64), db);
    });
    on!(on_track_width, |c, id: i32, w: f32| {
        c.set_track_width(TrackId(id as u64), w);
    });
    on!(on_track_mono, |c, id: i32| {
        c.toggle_track_mono(TrackId(id as u64));
    });
    on!(on_strip_gesture_end, |c| c.strip_gesture_end());
    on!(on_master_volume, |c, p: f32| c.set_master_gain(gain_from_slider(p)));
    on!(on_sel_fader_moved, |c, f: f32| {
        if let Some(t) = c.selected_track {
            c.set_mixer_fader(t, f)
        }
    });
    on!(on_gesture_end, |c| {
        // Track / master control gesture end: finish write passes of those controls.
        c.auto_write_end(|w| matches!(w.target, dstudio_core::AutomationTarget::Volume | dstudio_core::AutomationTarget::Pan));
        c.linked_drag_end();
        c.ui_dirty = true
    });
    on!(on_chat_resize, |c, phase: i32, x: f32| c.chat_resize(phase, x));
    on!(on_chat_resize_reset, |c| c.chat_resize_reset());
    on!(on_bottom_resize, |c, phase: i32, y: f32| c.bottom_resize(phase, y));
    on!(on_track_resize, |c, id: i32, phase: i32, y: f32| c.track_resize_drag(id, phase, y));
    on!(on_auto_toggle_shown, |c| c.auto_toggle_shown());
    on!(on_auto_toggle_draw, |c| c.auto_toggle_draw());
    on!(on_auto_toggle_arm, |c| c.auto_toggle_arm());
    on!(on_auto_power, |c, id: i32, extra: i32| c
        .auto_power((id >= 0).then_some(TrackId(id as u64)), (extra >= 0).then_some(extra as usize)));
    on!(on_auto_expand, |c, id: i32| c.auto_toggle_expanded(TrackId(id as u64)));
    on!(on_auto_show_extra, |c, id: i32, i: i32| c.auto_show_extra(TrackId(id as u64), i.max(0) as usize));
    on!(on_auto_open_extra_picker, |c, id: i32, i: i32, x: f32, y: f32| c.auto_open_extra_picker(
        TrackId(id as u64),
        i.max(0) as usize,
        x,
        y
    ));
    on!(on_auto_add_extra, |c, id: i32, i: i32| c.auto_add_extra(TrackId(id as u64), i.max(0) as usize));
    on!(on_auto_close_extra, |c, id: i32, i: i32| c.auto_close_extra(TrackId(id as u64), i.max(0) as usize));
    on!(on_auto_lane_menu, |c, id: i32, i: i32, x: f32, y: f32| c.open_auto_lane_menu(TrackId(id as u64), i.max(0) as usize, x, y));
    on!(on_auto_open_picker, |c, id: i32, x: f32, y: f32| c.auto_open_picker((id >= 0).then_some(TrackId(id as u64)), x, y));
    on!(on_picker_edited, |c, t: slint::SharedString| c.auto_picker_query(t.as_str()));
    on!(on_picker_pick, |c, i: i32| c.auto_picker_pick(i.max(0) as usize));
    on!(on_picker_sub_pick, |c, i: i32| c.auto_picker_sub_pick(i.max(0) as usize));
    on!(on_picker_dismiss, |c| c.auto_picker_close());
    on!(on_toggle_mixer, |c| c.toggle_mixer());
    on!(on_toggle_assistant, |c| c.toggle_assistant());
    on!(on_mixer_fader, |c, id: i32, f: f32| c.set_mixer_fader(TrackId(id as u64), f));
    on!(on_strip_insert_open, |c, id: i32, device: i32| c.strip_insert_open(TrackId(id as u64), DeviceId(device as u64)));
    on!(on_strip_insert_menu, |c, id: i32, device: i32, x: f32, y: f32| {
        c.strip_insert_menu(TrackId(id as u64), (device > 0).then_some(DeviceId(device as u64)), x, y)
    });
    on!(on_master_fader_moved, |c, f: f32| c.set_master_fader(f));
    on!(on_master_mute_toggle, |c| c.toggle_master_mute());
    on!(on_bottom_collapse_toggle, |c| c.toggle_bottom_collapse());
    on!(on_panels_stack_toggle, |c| c.toggle_panels_stacked());
    on!(on_reset_peaks, |c| c.reset_peaks());
    on!(on_chat_send, |c, text: slint::SharedString| {
        c.assistant_send(text.as_str());
    });
    on!(on_chat_stop, |c| c.assistant_stop());
    on!(on_chat_unqueue, |c, i: i32| c.assistant_unqueue(i.max(0) as usize));
    on!(on_chat_offer, |c| c.assistant_offer());
    on!(on_chat_rate_open, |c, i: i32| c.rate_open(i.max(0) as usize));
    on!(on_chat_rate_pick, |c, good: bool| c.rate_pick(good));
    on!(on_chat_rate_pick_reason, |c, i: i32| c.rate_reason(i.max(0) as usize));
    on!(on_chat_rate_submit, |c, details: slint::SharedString| c.rate_submit(details.as_str()));
    on!(on_chat_rate_close, |c| c.rate_close());
    on!(on_chat_new, |c| c.assistant_new_chat());
    on!(on_chat_set_mode, |c, teach: bool| c.assistant_set_mode(teach));
    on!(on_chat_save_key, |c, key: slint::SharedString| {
        c.assistant_save_key(key.as_str());
    });
    on!(on_chat_remove_key, |c| c.assistant_remove_key());
    on!(on_chat_toggle_full, |c| c.assistant_toggle_full());
    on!(on_project_rename, |c, name: slint::SharedString| {
        c.rename_project(name.as_str());
    });
    on!(on_chat_dismiss_notice, |c| c.assistant_dismiss_notice());
    on!(on_walk_action, |c, a: slint::SharedString| c.walk_action(a.as_str()));
    on!(on_lesson_go_on, |c| c.lesson_go_on());
    on!(on_lesson_close, |c| c.lesson_close());
    on!(on_basics_start, |c, i: i32| c.basics_start(usize::try_from(i).ok()));
    on!(on_basics_close, |c| c.basics_close());
    on!(on_tour_action, |c, a: slint::SharedString| c.tour_action(a.as_str()));
    on!(on_chat_toggle_entry, |c, i: i32| c.assistant_toggle_entry(i.max(0) as usize));
    on!(on_chat_remove_context, |c| c.assistant_remove_context());
    on!(on_ac_resample, |c| c.resample_open_clip());
    // Voice input (spec 024): the mic and the talk key.
    on!(on_voice_mic, |c| c.voice_mic());
    on!(on_download_action, |c, i: i32| {
        if let Some(&what) = crate::downloads::Download::ALL.get(i as usize) {
            c.download_action(what);
        }
    });
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_voice_talk_key(move |text, pressed, ctrl, alt, meta| {
            let Ok(mut c) = ctl.try_borrow_mut() else { return false };
            let (was, state) = (c.voice.key_down, c.voice.ui_state());
            let used = c.voice_key(text.as_str(), pressed, ctrl, alt, meta);
            if (was != c.voice.key_down || state != c.voice.ui_state())
                && let Some(a) = aw.upgrade()
            {
                c.update_ui(&a);
                a.window().request_redraw();
            }
            used
        });
    }
    on!(on_lane_pointer, |c, kind: i32, x: f32, y: f32, shift: bool, cmd: bool, alt: bool| {
        // The Marquee tool and Scissors take lane presses before anything else (src/tools.rs).
        if kind == 0 {
            c.snap.bypass = cmd;
        }
        if c.song_rows_pointer(kind, x, y, shift) {
            // The keyboard comes back to the main area, unless the press opened the chord editor.
            if kind == 0 && c.song_rows.editor.is_none() {
                c.press_epoch = c.press_epoch.wrapping_add(1);
            }
            return;
        }
        if c.takes_pointer(kind, x, y) || c.tool_pointer(kind, x, y) {
            return;
        }
        // A second press that completes a double-click acts on its own, and so do its moves and
        // release (src/clip_editor/clipedit.rs). It leaves press_epoch alone: a bump moves keyboard focus back
        // to the main area, away from a rename field the double-click just opened.
        if kind == 0 {
            c.snap.bypass = cmd;
            c.lane_press_used = c.lane_press_double(x, y);
            if !c.lane_press_used {
                c.press_epoch = c.press_epoch.wrapping_add(1);
            }
        } else if kind == 2 {
            c.lane_release(x, y);
        }
        if !c.lane_press_used {
            c.pointer_mods(kind, x, y, shift, alt)
        }
        if kind == 2 {
            c.lane_press_used = false;
        }
    });
    on!(on_snap_toggle, |c| c.snap_toggle());
    on!(on_tool_menu_toggle, |c, x: f32, y: f32| c.tool_menu_toggle(x, y));
    on!(on_tool_menu_dismiss, |c| c.tool_menu_dismiss());
    on!(on_tool_pick, |c, i: i32| c.set_tool(tools::Tool::ALL.get(i.max(0) as usize).copied().unwrap_or_default()));
    on!(on_snap_menu_toggle, |c, x: f32, y: f32| c.snap_menu_toggle(x, y));
    on!(on_snap_menu_pick, |c, i: i32| c.snap_menu_pick(i.max(0) as usize));
    on!(on_snap_menu_dismiss, |c| {
        c.snap.menu = None;
        c.ui_dirty = true;
    });
    on!(on_tempo_drag, |c, phase: i32, dx: f32, dy: f32| c.tempo_drag(phase, dx, dy));
    on!(on_tempo_text, |c, t: slint::SharedString| c.tempo_text(t.as_str()));
    on!(on_tap_tempo, |c| c.tap_tempo());
    on!(on_tempo_step, |c, delta: i32| c.tempo_step(delta));
    on!(on_sig_menu_toggle, |c| c.sig_menu_toggle());
    on!(on_sig_menu_pick, |c, i: i32| c.sig_menu_pick(i.max(0) as usize));
    on!(on_key_menu_toggle, |c| c.key_menu_toggle());
    on!(on_key_pick, |c, i: i32| c.key_pick(i.clamp(0, 11) as u8));
    on!(on_key_mode, |c, minor: bool| c.key_mode(minor));
    on!(on_key_clear, |c| c.key_clear());
    on!(on_transport_menus_dismiss, |c| {
        c.transport_menus_dismiss();
    });
    on!(on_minimap_pointer, |c, kind: i32, x: f32, y: f32, w: f32, ox: f32, oy: f32| c.minimap_pointer(kind, x, y, w, ox, oy));
    on!(on_devmm_pointer, |c, kind: i32, x: f32, y: f32, ox: f32, oy: f32| c.devmm_pointer(kind, x, y, ox, oy));
    on!(on_devmm_scroll, |c, dx: f32, dy: f32| c.devmm_wheel(dx, dy));
    on!(on_minimap_double, |c| c.minimap_fit());
    on!(on_minimap_scroll, |c, dx: f32, dy: f32, x: f32, w: f32, zoom: bool| c.minimap_scroll(dx, dy, x, w, zoom));
    on!(on_lane_scroll, |c, dx: f32, dy: f32, x: f32, mode: i32| if mode == 2 {
        c.zoom_track_heights(dy)
    } else {
        c.scroll(dx, dy, x, mode == 1)
    });
    on!(on_set_bottom_tab, |c, t: i32| {
        // The mixer has the two tabs too: they lead back to the panel.
        c.mixer_open = false;
        c.set_bottom_tab(if t == 1 { BottomTab::Clip } else { BottomTab::Devices })
    });
    on!(on_synth_page_select, |c, i: i32| c.synth_page(i.max(0) as usize));
    on!(on_synth_param, |c, id: i32, norm: f32| c.synth_param(id.max(0) as usize, norm));
    on!(on_synth_param_end, |c, id: i32, moved: bool| c.synth_param_end(id.max(0) as usize, moved));
    on!(on_synth_param_reset, |c, id: i32| c.synth_param_reset(id.max(0) as usize));
    on!(on_synth_set, |c, id: i32, v: f32| c.synth_set(id.max(0) as usize, v));
    on!(on_synth_toggle, |c, id: i32| c.synth_toggle(id.max(0) as usize));
    on!(on_synth_pill, |c, action: i32, arg: i32, x: f32, y: f32, w: f32| c.synth_pill(action, arg.max(0) as usize, x, y, w));
    on!(on_synth_remove, |c, kind: i32, slot: i32| c.synth_remove(kind, slot.max(0) as usize));
    on!(on_synth_knob_menu, |c, id: i32, x: f32, y: f32| c.synth_knob_menu(id.max(0) as usize, x, y));
    on!(on_strip_menu, |c, track: i32, kind: i32, x: f32, y: f32| c.strip_menu(track, kind, x, y));
    on!(on_synth_pill_menu, |c, action: i32, arg: i32, x: f32, y: f32| c.synth_pill_menu(action, arg.max(0) as usize, x, y));
    on!(on_synth_rail, |c, src: i32, phase: i32, x: f32, y: f32| c.synth_rail(src.max(0) as usize, phase, x, y));
    on!(on_synth_scope_drag, |c, slot: i32, phase: i32, x: f32, y: f32| c.synth_scope_drag(slot.max(0) as usize, phase, x, y));
    on!(on_synth_macro_select, |c, m: i32| c.synth_macro_select(m.max(0) as usize));
    on!(on_synth_bypass, |c| c.synth_bypass());
    on!(on_synth_menu_pick, |c, i: i32| c.synth_menu_pick(i.max(0) as usize));
    on!(on_synth_menu_dismiss, |c| c.synth_menu_dismiss());
    on!(on_synth_preset_step, |c, dir: i32| c.synth_preset_step(dir));
    on!(on_toggle_clip_devices, |c| {
        let tab = if c.bottom_tab == BottomTab::Clip { BottomTab::Devices } else { BottomTab::Clip };
        c.set_bottom_tab(tab)
    });
    on!(on_pr_pointer, |c, kind: i32, x: f32, y: f32, shift: bool, alt: bool, command: bool| {
        if kind == 0 {
            c.press_epoch = c.press_epoch.wrapping_add(1);
        }
        c.pr_pointer(kind, x, y, shift, alt, command)
    });
    on!(on_pr_scroll, |c, dx: f32, dy: f32, x: f32, y: f32, shift: bool, alt: bool, ctrl: bool| c.pr_wheel(dx, dy, x, y, shift, alt, ctrl));
    on!(on_pr_pinch, |c, scale: f32, x: f32, y: f32| c.pr_zoom_at(scale as f64, 1.0, x, y));
    on!(on_typing_release, |c| c.typing_release_all());
    on!(on_toggle_typing, |c| c.typing_toggle());
    {
        let (ctl, aw) = (ctl.clone(), app.as_weak());
        studio.on_typing_key(move |text, down, repeat, modified| {
            let Ok(mut c) = ctl.try_borrow_mut() else { return false };
            if !down && !c.typing.is_holding() || app_text_focused(&aw) && down {
                return false;
            }
            let used = c.typing_key(text.as_str(), down, repeat, modified);
            if used && let Some(a) = aw.upgrade() {
                c.update_ui(&a);
                a.window().request_redraw();
            }
            used
        });
    }
    on!(on_pr_zoom, |c, axis: i32, z: f32| c.pr_zoom(axis, z));
    on!(on_pr_zoom_reset, |c, axis: i32| c.pr_zoom_reset(axis));
    on!(on_tl_zoom, |c, axis: i32, z: f32| c.timeline_zoom(axis, z));
    on!(on_tl_zoom_reset, |c, axis: i32| c.timeline_zoom_reset(axis));
    on!(on_pr_action, |c, a: slint::SharedString| c.pr_action(a.as_str()));
    on!(on_clip_menu_open, |c, m: i32| c.clip_menu_open(m));
    on!(on_pr_scale_step, |c, m: i32, s: i32| c.pr_scale_step(m, s));
    on!(on_clip_menu_pick, |c, i: i32| c.clip_menu_pick(i));
    on!(on_ac_bpm_drag, |c, phase: i32, dx: f32, dy: f32| c.ac_bpm_drag(phase, dx, dy));
    on!(on_ac_reverse_toggle, |c| c.ac_reverse_toggle());
    on!(on_ac_pitch_drag, |c, f: i32, phase: i32, dx: f32, dy: f32| c.ac_pitch_drag(
        clip_editor::warpedit::AcEdit::from_index(f),
        phase,
        dx,
        dy
    ));
    on!(on_ac_edit_start, |c, f: i32| c.ac_edit_start(clip_editor::warpedit::AcEdit::from_index(f)));
    on!(on_ac_edit_commit, |c, text: slint::SharedString| c.ac_edit_commit(&text));
    on!(on_ac_edit_cancel, |c| c.ac_edit_cancel());
    on!(on_pr_value, |c, f: i32, phase: i32, dy: f32| c.pr_value(f, phase, dy));
    on!(on_seq_tab, |c, piano: bool| c.seq_tab(piano));
    on!(on_seq_lane_pick, |c, i: i32| c.seq_lane(i));
    on!(on_seq_action, |c, a: slint::SharedString| c.seq_action(a.as_str()));
    on!(on_seq_pointer, |c, kind: i32, x: f32, y: f32| {
        if kind == 0 {
            c.press_epoch = c.press_epoch.wrapping_add(1);
        }
        c.seq_pointer(kind, x, y)
    });
    on!(on_seq_scroll, |c, dy: f32| c.seq_scroll(dy));
    on!(on_seq_swing, |c, phase: i32, dy: f32| c.seq_swing(phase, dy));
    on!(on_seq_page_pick, |c, i: i32| c.seq_page(i));
    on!(on_seq_follow_toggle, |c| c.seq_follow());
    on!(on_composer_create, |c| c.composer_create());
    on!(on_composer_text_edited, |c, text: slint::SharedString| c.composer_describe(&text));
    on!(on_composer_controls_toggle, |c| c.composer_controls_toggle());
    on!(on_composer_control, |c, i: i32, op: i32, value: f32| c.composer_control(i, op, value));
    on!(on_composer_load, |c, i: i32| c.composer_load(i.max(0) as usize));
    on!(on_composer_original_pick, |c| c.composer_original());
    on!(on_composer_keep, |c| c.composer_keep());
    // Export audio and Export MIDI ask for a file with the controller NOT borrowed.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_menu_activate(move |i: i32| {
            ctl.borrow_mut().menu_activate(i.max(0) as usize);
            let request = ctl.borrow_mut().clip_render.dialog_request.take();
            if let Some((id, name)) = request {
                let start = ctl.borrow().export.dir.clone();
                let picked = rfd::FileDialog::new()
                    .set_title("Export audio")
                    .add_filter("WAV", &["wav"])
                    .set_file_name(name)
                    .set_directory(&start)
                    .save_file();
                if let Some(path) = picked {
                    let is_wav = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"));
                    let path = if is_wav {
                        path
                    } else {
                        let mut name = path.into_os_string();
                        name.push(".wav");
                        name.into()
                    };
                    ctl.borrow_mut().export_clip(id, &path, true);
                }
            }
            let request = ctl.borrow_mut().midi_dialog_request.take();
            if let Some((id, name)) = request {
                let start = ctl.borrow().export.dir.clone();
                let picked = rfd::FileDialog::new()
                    .set_title("Export MIDI")
                    .add_filter("MIDI", &["mid", "midi"])
                    .set_file_name(name)
                    .set_directory(&start)
                    .save_file();
                if let Some(path) = picked {
                    ctl.borrow_mut().export_midi(id, &midi_export::with_mid_extension(path), true);
                }
            }
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
                a.window().request_redraw();
            }
        });
    }
    on!(on_composer_tab, |c, shape: bool| c.composer_tab(shape));
    on!(on_composer_shape, |c, row: i32, op: i32, value: f32| c.composer_shape(row, op, value));
    on!(on_shape_draw_toggle, |c| c.shape_draw_toggle());
    on!(on_shape_brush_pick, |c, brush: i32| c.shape_brush(brush));
    on!(on_shape_reset, |c| c.shape_reset());
    on!(on_sub_activate, |c, i: i32| c.submenu_activate(i.max(0) as usize));
    on!(on_menu_swatch_pick, |c, i: i32| c.menu_swatch_pick(i.max(0) as usize));
    on!(on_menu_dismiss, |c| c.menu_close());
    on!(on_rename_commit, |c, t: slint::SharedString| {
        if c.templates.naming {
            c.template_save(t.as_str());
        } else if let Some(id) = c.rename_section {
            c.rename_section(id, t.as_str());
        } else if let Some(id) = c.rename {
            c.rename_clip(id, t.as_str());
        }
    });
    on!(on_rename_cancel, |c| {
        c.rename = None;
        c.rename_section = None;
        c.templates.naming = false;
        c.ui_dirty = true;
    });
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_lane_context(move |x, y, wx, wy| {
            let Some(a) = aw.upgrade() else { return };
            ctl.borrow_mut().lane_context(x, y, wx, wy, content_size(&a));
            ctl.borrow_mut().update_ui(&a);
            a.window().request_redraw();
        });
    }
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_ac_context(move |x, y, wx, wy| {
            let Some(a) = aw.upgrade() else { return };
            ctl.borrow_mut().ac_context(x, y, wx, wy, content_size(&a));
            ctl.borrow_mut().update_ui(&a);
            a.window().request_redraw();
        });
    }
    // ---- plugin devices (src/devices.rs) ----
    on!(on_browser_tab_select, |c, i: i32| c.browser_tab(i.max(0) as usize));
    on!(on_browser_search_edited, |c, t: slint::SharedString| c.browser_search(t.as_str()));
    on!(on_tree_click, |c, i: i32, arrow: bool| c.tree_click(i.max(0) as usize, arrow));
    on!(on_tree_like, |c, i: i32| c.tree_like(i.max(0) as usize));
    on!(on_liked_toggle, |c| c.liked_toggle());
    on!(on_tree_activate, |c, i: i32| c.tree_activate(i.max(0) as usize));
    on!(on_tree_drag, |c, i: i32, phase: i32, x: f32, y: f32| c.tree_drag(i.max(0) as usize, phase, x, y));
    on!(on_tree_scroll_by, |c, dy: f32| c.tree_scroll_by(dy));
    // ---- browser sections, Back / Forward, Files (src/files.rs) ----
    on!(on_browser_section_select, |c, i: i32| c.browser_section(i.max(0) as usize));
    on!(on_browser_top_select, |c, i: i32| c.browser_top(i.max(0) as usize));
    on!(on_browser_back, |c| c.browser_back());
    on!(on_browser_forward, |c| c.browser_forward());
    on!(on_files_tab_select, |c, i: i32| c.files_tab(i.max(0) as usize));
    on!(on_files_sort_open_menu, |c, open: bool| c.files_sort_open_menu(open));
    on!(on_files_sort_pick, |c, i: i32| c.files_sort_pick(i.max(0) as usize));
    on!(on_files_click, |c, i: i32, chevron: bool| c.files_click(i.max(0) as usize, chevron));
    on!(on_files_activate, |c, i: i32| c.files_activate(i.max(0) as usize));
    on!(on_files_drag, |c, i: i32, phase: i32, x: f32, y: f32| c.files_drag(i.max(0) as usize, phase, x, y));
    on!(on_files_scroll_by, |c, dy: f32| c.files_scroll_by(dy));
    on!(on_preview_toggle, |c| c.audition_toggle());
    on!(on_preview_step, |c, dir: i32| c.audition_step(dir));
    on!(on_preview_volume_moved, |c, p: f32| c.audition_volume(p));
    on!(on_preview_volume_done, |c| c.save_prefs());
    on!(on_preview_solo_toggle, |c| c.audition_solo());
    on!(on_preview_reveal, |c| c.audition_reveal());
    {
        // The folder dialog runs with the controller NOT borrowed (its modal loop keeps rendering).
        let ctl = ctl.clone();
        studio.on_files_add_folder(move || {
            if let Some(dir) = rfd::FileDialog::new().set_title("Add folder").pick_folder() {
                ctl.borrow_mut().files_add_folder(&dir);
            }
        });
    }
    on!(on_device_power, |c, id: i32| c.device_power(dstudio_core::DeviceId(id as u64)));
    on!(on_device_edit, |c, id: i32| c.device_edit(dstudio_core::DeviceId(id as u64)));
    on!(on_device_remove, |c, id: i32| c.device_remove(dstudio_core::DeviceId(id as u64)));
    on!(on_device_use_synth, |c| c.device_use_synth());
    on!(on_device_select, |c, id: i32, extend: bool| c.effect_select(dstudio_core::DeviceId(id as u64), extend));
    on!(on_device_drag, |c, id: i32, phase: i32, x: f32, y: f32| c.device_drag(dstudio_core::DeviceId(id as u64), phase, x, y));
    on!(on_device_menu, |c, id: i32, x: f32, y: f32| c.card_menu(dstudio_core::DeviceId(id as u64), x, y));
    on!(on_panel_drag, |c, id: i32, p: i32, phase: i32, dy: f32, rate: f32, fine: bool| c.panel_drag(
        dstudio_core::DeviceId(id as u64),
        p,
        phase,
        dy,
        rate,
        fine
    ));
    on!(on_panel_drag_pair, |c, id: i32, p: i32, q: i32, phase: i32, dy: f32, rate: f32, fine: bool| c.panel_drag_pair(
        dstudio_core::DeviceId(id as u64),
        p,
        q,
        phase,
        dy,
        rate,
        fine
    ));
    on!(on_panel_reset, |c, id: i32, p: i32| c.panel_reset(dstudio_core::DeviceId(id as u64), p));
    on!(on_panel_reset_xy, |c, id: i32, px: i32, py: i32| c.panel_reset_xy(dstudio_core::DeviceId(id as u64), [px, py]));
    on!(on_panel_step, |c, id: i32, p: i32, delta: i32, fine: bool| c.panel_step(dstudio_core::DeviceId(id as u64), p, delta, fine));
    on!(on_panel_drag_xy, |c, id: i32, px: i32, py: i32, phase: i32, dx: f32, dy: f32, rx: f32, ry: f32, fine: bool| c.panel_drag_xy(
        dstudio_core::DeviceId(id as u64),
        [px, py],
        phase,
        [dx, dy],
        [rx, ry],
        fine
    ));
    on!(on_panel_choice, |c, id: i32, p: i32, i: i32| c.panel_choice(dstudio_core::DeviceId(id as u64), p, i));
    on!(on_panel_text, |c, id: i32, p: i32, text: slint::SharedString| c.panel_text(dstudio_core::DeviceId(id as u64), p, &text));
    on!(on_panel_field, |c, id: i32, phase: i32, dx: f32, dy: f32, fine: bool| c.panel_field_drag(
        dstudio_core::DeviceId(id as u64),
        phase,
        dx,
        dy,
        fine
    ));
    on!(on_panel_menu, |c, id: i32, which: i32, x: f32, y: f32| c.panel_menu(dstudio_core::DeviceId(id as u64), which, x, y));
    on!(on_panel_preset_step, |c, id: i32, dir: i32| c.panel_preset_step(dstudio_core::DeviceId(id as u64), dir));
    on!(on_panel_latch, |c, id: i32, p: i32, phase: i32| c.panel_latch(dstudio_core::DeviceId(id as u64), p, phase));
    on!(on_panel_editor, |c, id: i32, kind: i32, x: f32, y: f32, wx: f32, wy: f32, shift: bool, alt: bool, wheel: f32| c.panel_editor(
        dstudio_core::DeviceId(id as u64),
        crate::devices_ui::editors::CanvasEvent { kind, x, y, wx, wy, shift, alt, wheel }
    ));
    on!(on_panel_view, |c, id: i32, action: i32, v: f32| c.panel_view(dstudio_core::DeviceId(id as u64), action, v));
    {
        use dstudio_core::DeviceId as Id;
        let id = |i: i32| Id(i as u64);
        on!(on_device_fold, |c, d: i32| c.device_fold(id(d)));
        on!(on_device_ask, |c, d: i32| c.device_ask(id(d)));
        on!(on_device_window, |c, d: i32| c.device_window(id(d)));
        on!(on_device_window_moved, |c, d: i32, x: f32, y: f32| c.device_window_moved(id(d), x, y));
        on!(on_device_collapse, |c, d: i32| c.device_collapse(id(d)));
        on!(on_device_swap_menu, |c, d: i32, x: f32, y: f32| c.device_swap_menu(id(d), x, y));
        on!(on_device_rename, |c, d: i32, t: slint::SharedString| c.chain_rename_done(id(d), &t));
        on!(on_device_rename_cancel, |c| c.chain_rename_cancel());
        on!(on_device_rename_start, |c, d: i32| c.chain_pick(devices::MenuPick::ChainRename(id(d)), (0.0, 0.0)));
        on!(on_mod_menu, |c, d: i32, p: i32, x: f32, y: f32| c.mod_menu(id(d), p, x, y));
        on!(on_mod_map, |c, d: i32, slot: i32| c.mod_map(id(d), slot));
        on!(on_mod_add_menu, |c, d: i32, slot: i32, x: f32, y: f32| c.mod_add_menu(id(d), slot, x, y));
        on!(on_mod_amount_drag, |c, d: i32, i: i32, phase: i32, dy: f32, fine: bool| c.mod_amount_drag(
            id(d),
            i.max(0) as usize,
            phase,
            dy,
            fine
        ));
        on!(on_mod_amount_text, |c, d: i32, i: i32, t: slint::SharedString| c.mod_amount_text(id(d), i.max(0) as usize, &t));
        on!(on_mod_amount_step, |c, d: i32, i: i32, delta: i32, fine: bool| c.mod_amount_step(id(d), i.max(0) as usize, delta, fine));
        on!(on_mod_remove, |c, d: i32, i: i32| c.mod_remove(id(d), i.max(0) as usize));
        on!(on_macro_select, |c, d: i32, i: i32| c.macro_select(id(d), i));
        on!(on_macro_rename, |c, d: i32, i: i32, t: slint::SharedString| c.macro_rename(id(d), i, &t));
        on!(on_chain_add_effect, |c, d: i32, x: f32, y: f32| c.chain_add_effect(id(d), x, y));
        on!(on_chain_insert_menu, |c, g: i32, x: f32, y: f32| c.chain_insert_menu(g.max(0) as usize, x, y));
        on!(on_card_add_menu, |c, d: i32, x: f32, y: f32| c.card_add_menu(id(d), x, y));
        on!(on_card_page, |c, d: i32, dir: i32| c.card_page(id(d), dir));
    }
    on!(on_sampler_pad, |c, id: i32, which: i32, i: i32, down: bool| c.sampler_pad(dstudio_core::DeviceId(id as u64), which, i, down));
    on!(on_sampler_layer, |c, id: i32, dir: i32| c.sampler_layer(dstudio_core::DeviceId(id as u64), dir));
    on!(on_sampler_play, |c, id: i32, down: bool| c.sampler_play(dstudio_core::DeviceId(id as u64), down));
    on!(on_sampler_action, |c, id: i32, a: i32| c.sampler_action(dstudio_core::DeviceId(id as u64), a));
    on!(on_sampler_remove, |c, id: i32| c.sampler_remove(dstudio_core::DeviceId(id as u64)));
    on!(on_sampler_well, |c, id: i32, phase: i32, x: f32, tol: f32, alt: bool| c.sampler_well(
        dstudio_core::DeviceId(id as u64),
        phase,
        x,
        tol,
        alt
    ));
    on!(on_sampler_handle, |c, id: i32, i: i32, phase: i32, x: f32, y: f32| c.sampler_handle(
        dstudio_core::DeviceId(id as u64),
        i,
        phase,
        x,
        y
    ));
    {
        // The file dialog runs with the controller NOT borrowed (its modal loop keeps rendering).
        let ctl = ctl.clone();
        studio.on_sampler_load(move |id| {
            let target = ctl.borrow().sampler_load_target(dstudio_core::DeviceId(id as u64));
            let Some(target) = target else { return };
            if let Some(file) =
                rfd::FileDialog::new().set_title("Choose audio file").add_filter("Audio", &crate::files::dialog_exts()).pick_file()
            {
                ctl.borrow_mut().import_files(vec![file], target, None);
            }
        });
    }
    {
        // Files dropped from Finder: onto the selected track's sampler, else imported as clips.
        // AppKit lays the titlebar out again on resize, focus and display changes: put the
        // window buttons back on the header's title row.
        use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
        let ctl = ctl.clone();
        let zm = zoom.clone();
        app.window().on_winit_window_event(move |window, ev| {
            // For the menu shortcut replay (on_menu_key).
            keys::track_modifiers(window, ev);
            match ev {
                WindowEvent::DroppedFile(path) => {
                    if let Ok(mut c) = ctl.try_borrow_mut() {
                        // One event for each file: the poll timer takes them together.
                        c.dropped.push(path.clone());
                    }
                }
                WindowEvent::Resized(_) | WindowEvent::Focused(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    if let Ok(z) = zm.try_borrow() {
                        window_buttons::place(window, z.percent);
                    }
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }
    on!(on_panel_graph, |c, id: i32, phase: i32, x: f32, y: f32, fine: bool, alt: bool| {
        let id = dstudio_core::DeviceId(id as u64);
        if c.is_canvas_device(id) { c.panel_canvas(id, phase, x, y, alt, fine) } else { c.panel_graph(id, phase, x, y, fine, alt) }
    });
    on!(on_panel_graph_menu, |c, id: i32, x: f32, y: f32, wx: f32, wy: f32| {
        let id = dstudio_core::DeviceId(id as u64);
        if !c.is_canvas_device(id) {
            c.panel_graph_menu(id, x, y, wx, wy);
        }
    });
    on!(on_panel_eq, |c, id: i32, action: i32, value: i32| c.panel_eq(dstudio_core::DeviceId(id as u64), action, value));
    {
        // Which surface the next canvas event comes from: no view push, it is set before
        // every pointer event of a canvas.
        let ctl = ctl.clone();
        studio.on_canvas_surface(move |window: bool| {
            if let Ok(mut c) = ctl.try_borrow_mut() {
                c.devices.panel.canvas.window = window;
            }
        });
    }
    on!(on_win_choice, |c, id: i32, param: i32, choice: i32| c.win_choice(dstudio_core::DeviceId(id as u64), param, choice));
    on!(on_win_action, |c, id: i32, action: i32, value: i32| c.win_action(dstudio_core::DeviceId(id as u64), action, value));
    {
        // Canvas wheel / keys (EQ, Auto Filter) answer whether they used the event, so they cannot go through on!.
        let (ctl1, aw1) = (ctl.clone(), app.as_weak());
        studio.on_panel_graph_wheel(move |id, x, y, dy| {
            let used = ctl1.borrow_mut().panel_canvas_wheel(dstudio_core::DeviceId(id as u64), x, y, dy);
            if let Some(a) = aw1.upgrade() {
                if let Ok(mut c) = ctl1.try_borrow_mut() {
                    c.update_ui(&a);
                }
                a.window().request_redraw();
            }
            used
        });
        let (ctl3, aw3) = (ctl.clone(), app.as_weak());
        studio.on_panel_knob_wheel(move |id, param, dy| {
            let used = ctl3.borrow_mut().panel_knob_wheel(dstudio_core::DeviceId(id as u64), param, dy);
            if let Some(a) = aw3.upgrade() {
                if let Ok(mut c) = ctl3.try_borrow_mut() {
                    c.update_ui(&a);
                }
                a.window().request_redraw();
            }
            used
        });
        let (ctl2, aw2) = (ctl.clone(), app.as_weak());
        studio.on_panel_graph_key(move |id, key, shift, alt| {
            let used = ctl2.borrow_mut().panel_canvas_key(dstudio_core::DeviceId(id as u64), key.as_str(), shift, alt);
            if let Some(a) = aw2.upgrade() {
                if let Ok(mut c) = ctl2.try_borrow_mut() {
                    c.update_ui(&a);
                }
                a.window().request_redraw();
            }
            used
        });
    }
    on!(on_chain_scroll_by, |c, d: f32| c.chain_scroll_by(d));
    on!(on_add_search_edited, |c, t: slint::SharedString| c.add_panel_search(t.as_str()));
    on!(on_add_row_click, |c, i: i32| c.add_panel_click(i.max(0) as usize));
    on!(on_add_back_click, |c| c.add_panel_back());
    on!(on_add_chain_click, |c| c.add_panel_new_chain());
    on!(on_add_scroll_by, |c, dy: f32| c.add_panel_scroll(dy));
    on!(on_add_show, |c, shown: bool| c.add_panel_show(shown));
    on!(on_open_inst_menu, |c, x: f32, y: f32| c.open_inst_menu(x, y));
    on!(on_devmenu_pick, |c, list: i32, i: i32| c.devmenu_pick_in(list.max(0) as usize, i.max(0) as usize));
    on!(on_devmenu_hover, |c, list: i32, i: i32, y: f32| c.device_menu_hover(list.max(0) as usize, i.max(0) as usize, y));
    on!(on_devmenu_search_edited, |c, t: slint::SharedString| c.device_menu_search(t.as_str()));
    on!(on_devmenu_step, |c, by: i32| c.device_menu_step(by));
    on!(on_devmenu_accept, |c| c.device_menu_accept());
    on!(on_devmenu_dismiss, |c| c.devmenu_dismiss());
    on!(on_plugins_rescan, |c, rescan: bool| c.start_plugin_scan(rescan));
    on!(on_plugins_remove_folder, |c, dir: slint::SharedString| c.plugins_remove_folder(dir.as_str()));
    {
        // The folder dialog runs with the controller NOT borrowed (its modal loop keeps rendering).
        let ctl = ctl.clone();
        studio.on_plugins_add_folder(move || {
            if let Some(dir) = rfd::FileDialog::new().set_title("Add plugin folder").pick_folder() {
                ctl.borrow_mut().plugins_add_folder(&dir);
            }
        });
    }
    // "Report a bug" / "Share your feedback" (top bar): the feedback form (feedback.rs).
    on!(on_report_bug, |c| c.feedback_open(feedback::Kind::Bug));
    on!(on_feedback, |c| c.feedback_open(feedback::Kind::Feedback));
    on!(on_feedback_close, |c| c.feedback_close());
    on!(on_feedback_toggle_system, |c| c.feedback_toggle_system());
    on!(on_feedback_send, |c, message: slint::SharedString, email: slint::SharedString| c.feedback_send(message.as_str(), email.as_str()));
    {
        let ctl = ctl.clone();
        studio.on_lane_hover(move |x, y| {
            if let Ok(c) = ctl.try_borrow() {
                let cur = c.song_rows_cursor(x, y).unwrap_or_else(|| c.hover(x, y));
                drop(c);
                // Studio global is reachable through any component handle; avoid holding a strong ref.
                LANE_CURSOR.with(|lc| lc.set(cur));
            }
            if let Ok(mut c) = ctl.try_borrow_mut() {
                c.auto_hover(x, y);
                c.clip_hover(x, y);
                c.takes_hover(x, y);
                c.tool_hover(x, y);
                c.smart_hover(x, y);
            }
        });
    }
}
