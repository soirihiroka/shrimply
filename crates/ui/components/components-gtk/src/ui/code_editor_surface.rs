use adw::prelude::*;
use gtk::{gdk, glib};
use ika::gpu::canvas::Canvas;
use panko::{Affine2, Color, Vec2};
use shrimply_code_editor_ffi::{Command, Editor, KeyInput, Modifiers, Pointer};
use shrimply_surface_gl::CanvasPresenter;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use shrimply_code_editor_ffi::copilot::{Inline, PropertyExpression};
use std::time::Duration;

fn modifiers(state: gdk::ModifierType) -> Modifiers {
    Modifiers {
        control: state.contains(gdk::ModifierType::CONTROL_MASK),
        shift: state.contains(gdk::ModifierType::SHIFT_MASK),
        alt: state.contains(gdk::ModifierType::ALT_MASK),
        meta: state.intersects(gdk::ModifierType::META_MASK | gdk::ModifierType::SUPER_MASK),
    }
}

fn pointer(controller: &impl IsA<gtk::EventController>, x: f64, y: f64) -> Pointer {
    Pointer {
        x: x as f32,
        y: y as f32,
        time: controller.current_event_time().into(),
        touch: controller
            .current_event_device()
            .is_some_and(|device| device.source() == gdk::InputSource::Touchscreen),
        modifiers: modifiers(controller.current_event_state()),
        ..Pointer::default()
    }
}

pub const EXPRESSION_FORMAT_ACTION: &str = "expression-editor.format";

pub fn activate_code_editor_history(
    widget: &impl IsA<gtk::Widget>,
    key: gdk::Key,
    modifiers: gdk::ModifierType,
) -> bool {
    let control = gdk::ModifierType::CONTROL_MASK;
    let shift = gdk::ModifierType::SHIFT_MASK;
    let modifiers = modifiers.intersection(gtk::accelerator_get_default_mod_mask());
    let action = match key {
        gdk::Key::z | gdk::Key::Z if modifiers == control => "expression-editor.undo",
        gdk::Key::z | gdk::Key::Z if modifiers == control | shift => "expression-editor.redo",
        gdk::Key::y | gdk::Key::Y if modifiers == control => "expression-editor.redo",
        _ => return false,
    };
    widget.activate_action(action, None).is_ok()
}

pub fn code_editor_surface(
    model: Rc<RefCell<Editor>>,
    changed: Rc<dyn Fn(String)>,
    committed: Rc<dyn Fn()>,
    height: i32,
    copilot: Option<PropertyExpression>,
) -> gtk::GLArea {
    editor_area(model, changed, committed, height, copilot, None)
}

pub fn script_editor_surface(
    model: Rc<RefCell<Editor>>,
    changed: Rc<dyn Fn(String)>,
    committed: Rc<dyn Fn()>,
) -> (gtk::Grid, gtk::GLArea) {
    model.borrow_mut().use_native_scrollbars();
    let scrollbars = [gtk::Orientation::Horizontal, gtk::Orientation::Vertical].map(|axis| {
        let bar = gtk::Scrollbar::new(axis, None::<&gtk::Adjustment>);
        bar.set_visible(false);
        bar.set_cursor_from_name(Some("default"));
        bar
    });
    let area = editor_area(
        model.clone(),
        changed,
        committed,
        -1,
        None,
        Some(scrollbars.each_ref().map(|bar| bar.downgrade())),
    );
    let grid = gtk::Grid::new();
    grid.attach(&area, 0, 0, 1, 1);
    grid.attach(&scrollbars[0], 0, 1, 1, 1);
    grid.attach(&scrollbars[1], 1, 0, 1, 1);
    for (axis, bar) in scrollbars.iter().enumerate() {
        bar.adjustment().connect_value_changed(glib::clone!(
            #[weak]
            area,
            #[strong]
            model,
            move |adjustment| {
                if model
                    .borrow_mut()
                    .set_scroll_offset(axis, adjustment.value() as f32)
                {
                    area.queue_render();
                }
            }
        ));
    }
    (grid, area)
}

fn editor_area(
    model: Rc<RefCell<Editor>>,
    changed: Rc<dyn Fn(String)>,
    committed: Rc<dyn Fn()>,
    height: i32,
    copilot: Option<PropertyExpression>,
    scrollbars: Option<[glib::WeakRef<gtk::Scrollbar>; 2]>,
) -> gtk::GLArea {
    let inline = copilot.map(|context| Rc::new(RefCell::new(Inline::new(context))));
    let area = gtk::GLArea::builder()
        .auto_render(false)
        .focusable(true)
        .hexpand(true)
        .vexpand(true)
        .height_request(height)
        .build();
    area.set_cursor_from_name(Some("text"));
    area.set_has_tooltip(true);
    area.connect_query_tooltip({
        let model = model.clone();
        move |_, x, y, keyboard, tooltip| {
            let text = (!keyboard)
                .then(|| model.borrow_mut().hover_text(x as f32, y as f32))
                .flatten();
            tooltip.set_text(text.as_deref());
            text.is_some()
        }
    });
    let renderer = Rc::new(RefCell::new(CanvasPresenter::default()));
    area.connect_render({
        let model = model.clone();
        let renderer = renderer.clone();
        let inline = inline.clone();
        let update_pending = Rc::new(Cell::new(false));
        move |area, _| {
            let scale = area.scale_factor().max(1) as f32;
            let width = area.width().max(1) as f32;
            let height = area.height().max(1) as f32;
            let dark = adw::StyleManager::for_display(&area.display()).is_dark();
            let canvas = Canvas::new([(width * scale) as u32, (height * scale) as u32]);
            canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
            let mut editor = model.borrow_mut();
            editor.viewport(width, height, dark);
            let mut inline = inline.as_ref().map(|inline| inline.borrow_mut());
            let ghost = inline.as_mut().and_then(|inline| inline.ghost(&mut editor));
            let result = editor.draw_with_inline(&canvas, ghost).and_then(|()| {
                renderer
                    .borrow_mut()
                    .present(canvas.size(), &canvas.read_rgba(Color::TRANSPARENT)?)
            });
            if let Err(error) = result {
                tracing::error!(%error, "Could not render expression editor");
            }
            if let Some(scrollbars) = &scrollbars
                && !update_pending.replace(true)
            {
                let update_pending = update_pending.clone();
                let model = model.clone();
                let scrollbars = scrollbars.clone();
                // Scrollbar visibility changes the grid allocation, outside the GTK snapshot.
                glib::idle_add_local_once(move || {
                    update_pending.set(false);
                    let metrics = model.borrow_mut().scroll_metrics();
                    for (bar, [offset, page, content]) in scrollbars.iter().zip(metrics) {
                        if let Some(bar) = bar.upgrade() {
                            bar.set_visible(content > page);
                            bar.adjustment().configure(
                                offset.into(),
                                0.0,
                                content.max(page).into(),
                                24.0,
                                (page * 0.9).into(),
                                page.into(),
                            );
                        }
                    }
                });
            }
            glib::Propagation::Stop
        }
    });
    area.connect_unrealize({
        let inline = inline.clone();
        move |area| {
            if let Some(inline) = &inline {
                inline.borrow_mut().close();
            }
            area.make_current();
            renderer.borrow_mut().destroy();
        }
    });
    let style = adw::StyleManager::for_display(&area.display());
    let style_signal = style.connect_dark_notify(glib::clone!(
        #[weak]
        area,
        move |_| area.queue_render()
    ));
    let style_signal = Cell::new(Some(style_signal));
    area.connect_destroy(move |_| {
        if let Some(signal) = style_signal.take() {
            style.disconnect(signal);
        }
    });
    let input = gtk::IMMulticontext::new();
    input.set_client_widget(Some(&area));
    let caret_input = input.downgrade();
    let update_model = model.clone();
    let update = Rc::new({
        let inline = inline.clone();
        move |area: &gtk::GLArea, action: &mut dyn FnMut(&mut Editor)| {
            let mut model = update_model.borrow_mut();
            let dark = adw::StyleManager::for_display(&area.display()).is_dark();
            model.viewport(area.width() as f32, area.height() as f32, dark);
            action(&mut model);
            let caret = model.focused().then(|| model.caret_rect());
            let source = model.changed().then(|| model.source().to_owned());
            if let Some(inline) = &inline {
                inline.borrow_mut().tick(&model);
            }
            drop(model);
            if let (Some(input), Some(rect)) = (caret_input.upgrade(), caret) {
                input.set_cursor_location(&gdk::Rectangle::new(
                    rect.left().round() as i32,
                    rect.top().round() as i32,
                    rect.width().ceil() as i32,
                    rect.height().ceil() as i32,
                ));
            }
            if let Some(source) = source {
                changed(source);
            }
            area.queue_render();
        }
    });
    let actions = gtk::gio::SimpleActionGroup::new();
    for (name, command) in [
        ("format", Command::Format),
        ("undo", Command::Undo),
        ("redo", Command::Redo),
    ] {
        let action = gtk::gio::SimpleAction::new(name, None);
        action.connect_activate(glib::clone!(
            #[weak]
            area,
            #[strong]
            update,
            move |_, _| update(&area, &mut |editor| {
                editor.command(command, false, false);
            })
        ));
        actions.add_action(&action);
    }
    area.insert_action_group("expression-editor", Some(&actions));

    input.connect_commit(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        move |_, text| {
            update(&area, &mut |editor| editor.type_text(text));
        }
    ));
    input.connect_preedit_end(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        move |_| {
            update(&area, &mut |editor| editor.cancel_composition());
        }
    ));
    input.connect_preedit_changed(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        move |input| {
            let (text, _, cursor) = input.preedit_string();
            let offset = text
                .chars()
                .take(cursor.max(0) as usize)
                .map(char::len_utf16)
                .sum();
            update(&area, &mut |editor| {
                editor.compose_utf16(None, &text, offset..offset)
            });
        }
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_im_context(Some(&input));
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        #[strong]
        inline,
        #[strong]
        model,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, flags| {
            if activate_code_editor_history(&area, key, flags) {
                return glib::Propagation::Stop;
            }
            let extend = flags.contains(gdk::ModifierType::SHIFT_MASK);
            let control = flags.contains(gdk::ModifierType::CONTROL_MASK);
            let key_modifiers = modifiers(flags);
            let inline_requested = key == gdk::Key::space
                && control
                && extend
                && !key_modifiers.alt
                && !key_modifiers.meta
                && inline
                    .as_ref()
                    .is_some_and(|inline| inline.borrow_mut().request(&model.borrow()));
            if inline_requested {
                update(&area, &mut |editor| {
                    editor.command(Command::Dismiss, false, false);
                });
                return glib::Propagation::Stop;
            }
            if control && key == gdk::Key::v {
                let clipboard = area.clipboard();
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    area,
                    #[strong]
                    update,
                    async move {
                        if let Ok(Some(text)) = clipboard.read_text_future().await {
                            update(&area, &mut |editor| editor.paste_clipboard(&text));
                        }
                    }
                ));
                return glib::Propagation::Stop;
            }
            if control && matches!(key, gdk::Key::c | gdk::Key::x) {
                update(&area, &mut |editor| {
                    let _ = editor.write_clipboard(key == gdk::Key::x, |text| {
                        area.clipboard().set_text(text);
                        Ok::<_, std::convert::Infallible>(())
                    });
                });
                return glib::Propagation::Stop;
            }
            let action = match key {
                gdk::Key::Left => Command::Left,
                gdk::Key::Right => Command::Right,
                gdk::Key::Up => Command::Up,
                gdk::Key::Down => Command::Down,
                gdk::Key::Home => Command::Home,
                gdk::Key::End => Command::End,
                gdk::Key::BackSpace => Command::Backspace,
                gdk::Key::Delete => Command::Delete,
                gdk::Key::Return | gdk::Key::KP_Enter => Command::Newline,
                gdk::Key::Tab => Command::Tab,
                gdk::Key::Escape => Command::Dismiss,
                gdk::Key::space if control => Command::Complete,
                gdk::Key::a if control => Command::SelectAll,
                gdk::Key::s
                    if control && !extend && !flags.contains(gdk::ModifierType::ALT_MASK) =>
                {
                    Command::Format
                }
                gdk::Key::z if flags.contains(gdk::ModifierType::ALT_MASK) && !control => {
                    Command::ToggleWordWrap
                }
                gdk::Key::slash if control => Command::ToggleComment,
                _ => {
                    let input = KeyInput {
                        key: key.to_unicode().map_or_else(
                            || key.name().map_or_else(String::new, |name| name.to_string()),
                            |character| character.to_string(),
                        ),
                        modifiers: modifiers(flags),
                    };
                    let mut handled = false;
                    update(&area, &mut |editor| {
                        handled = editor.shortcut(&input);
                    });
                    return handled.into();
                }
            };
            let mut handled = false;
            update(&area, &mut |editor| {
                if let Some(inline) = &inline {
                    let mut inline = inline.borrow_mut();
                    if key == gdk::Key::Tab
                        && !extend
                        && !control
                        && !key_modifiers.alt
                        && !key_modifiers.meta
                        && inline.accept(editor)
                    {
                        handled = true;
                        return;
                    }
                    if key == gdk::Key::Escape {
                        handled = inline.dismiss();
                    }
                }
                handled |= editor.command(action, extend, control);
            });
            handled.into()
        }
    ));
    keys.connect_modifiers(glib::clone!(
        #[weak]
        area,
        #[strong]
        model,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, flags| {
            if model
                .borrow_mut()
                .set_definition_control(flags.contains(gdk::ModifierType::CONTROL_MASK))
            {
                area.queue_render();
            }
            glib::Propagation::Proceed
        }
    ));
    area.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    let copilot_timer = Rc::new(Cell::new(None::<glib::SourceId>));
    if let Some(inline) = inline {
        focus.connect_enter({
            let timer = copilot_timer.clone();
            let area = area.downgrade();
            let model = model.clone();
            let inline = inline.clone();
            move |_| {
                let area = area.clone();
                let model = model.clone();
                let inline = inline.clone();
                timer.set(Some(glib::timeout_add_local(
                    Duration::from_millis(50),
                    move || {
                        let Some(area) = area.upgrade() else {
                            return glib::ControlFlow::Break;
                        };
                        if inline.borrow_mut().tick(&model.borrow()) {
                            area.queue_render();
                        }
                        glib::ControlFlow::Continue
                    },
                )));
            }
        });
        focus.connect_leave({
            let timer = copilot_timer.clone();
            move |_| {
                if let Some(timer) = timer.take() {
                    timer.remove();
                }
                inline.borrow_mut().close();
            }
        });
        area.connect_unrealize(move |_| {
            if let Some(timer) = copilot_timer.take() {
                timer.remove();
            }
        });
    }
    focus.connect_enter(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        #[strong]
        input,
        move |_| {
            input.focus_in();
            update(&area, &mut |editor| editor.focus(true));
        }
    ));
    focus.connect_leave(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        move |_| {
            input.focus_out();
            update(&area, &mut |editor| editor.focus(false));
            committed();
        }
    ));
    area.add_controller(focus);
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion(glib::clone!(
        #[weak]
        area,
        #[strong]
        model,
        move |controller, x, y| {
            if !controller
                .current_event_state()
                .contains(gdk::ModifierType::BUTTON1_MASK)
                && model.borrow_mut().pointer_move(pointer(controller, x, y))
            {
                area.queue_render();
            }
        }
    ));
    motion.connect_leave(glib::clone!(
        #[weak]
        area,
        #[strong]
        model,
        move |_| {
            if model.borrow_mut().pointer_leave() {
                area.queue_render();
            }
        }
    ));
    area.add_controller(motion);

    let click = gtk::GestureClick::new();
    click.connect_pressed(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        move |gesture, _, x, y| {
            let pointer = pointer(gesture, x, y);
            if !pointer.touch {
                area.grab_focus();
            }
            update(&area, &mut |editor| editor.pointer_down(pointer));
        }
    ));
    click.connect_released(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        move |gesture, _, x, y| {
            let mut selected = false;
            update(&area, &mut |editor| {
                selected = editor.pointer_up(pointer(gesture, x, y))
            });
            if selected {
                area.grab_focus();
            }
        }
    ));
    let drag = gtk::GestureDrag::new();
    area.add_controller(click.clone());
    drag.connect_drag_update(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        move |gesture, dx, dy| {
            if let Some((x, y)) = gesture.start_point() {
                update(&area, &mut |editor| {
                    editor.pointer_move(pointer(gesture, x + dx, y + dy));
                });
            }
        }
    ));
    drag.connect_cancel(glib::clone!(
        #[weak]
        area,
        #[strong]
        update,
        move |_, sequence| {
            update(&area, &mut |editor| {
                editor.pointer_cancel(Pointer {
                    touch: sequence.is_some(),
                    ..Pointer::default()
                });
            });
        }
    ));
    area.add_controller(drag.clone());
    click.group_with(&drag);
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    scroll.connect_scroll(glib::clone!(
        #[weak]
        area,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, dx, dy| {
            let mut scrolled = false;
            update(&area, &mut |editor| {
                scrolled = editor.scroll(dx as f32 * 24.0, dy as f32 * 24.0)
            });
            scrolled.into()
        }
    ));
    area.add_controller(scroll);
    area
}
