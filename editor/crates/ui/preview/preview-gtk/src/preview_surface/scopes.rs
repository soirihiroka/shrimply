use super::*;
use gtk::gio;
use shrimply_components_gtk::tr;
use shrimply_components_nori::tree::ROW_HEIGHT;
use shrimply_preview_runtime::{
    renderer::{self, Presenter},
    scopes::{Mode, Pane, Viewport},
};
use std::time::Duration;

pub(crate) fn pane(preview: &PreviewController) -> gtk::Box {
    let area = gpu_area();
    area.update_property(&[gtk::accessible::Property::Label(
        tr!("RGB color scope").as_ref(),
    )]);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("preview-scopes");
    content.append(&area);
    content.set_visible(false);
    let scopes = Rc::new(RefCell::new(Pane::default()));
    let viewer = preview.widget().downgrade();
    let mode = attach_mode_menu(&content, &area, &scopes, viewer.clone());

    let state = preview.state.clone();
    state.borrow().scope_area.set(Some(&area));
    state.borrow_mut().scope_pane = Rc::downgrade(&scopes);

    let presenter = Rc::new(RefCell::new(None::<Presenter>));
    let draw_presenter = presenter.clone();
    let draw_state = state.clone();
    let draw_scopes = scopes.clone();
    let preview_project = preview.project.clone();
    let selection = preview.selection_state.clone();
    let player = preview.player_state.clone();
    let polling = Rc::new(Cell::new(false));
    let draw_viewer = viewer.clone();
    area.connect_render(move |area, _| {
        if let Some(error) = area.error() {
            tracing::error!(%error, "Could not initialize scopes surface");
            return glib::Propagation::Stop;
        }
        let scale = area.scale_factor().max(1) as u32;
        let size = [area.width(), area.height()].map(|side| side.max(1) as u32 * scale);
        let viewport = Viewport {
            size,
            scale: scale as f32,
            dark: adw::StyleManager::for_display(&area.display()).is_dark(),
        };
        let VideoSurfaceState {
            renderer,
            frame,
            media,
            ..
        } = &mut *draw_state.borrow_mut();
        let mut scopes = draw_scopes.borrow_mut();
        let sources = frame
            .as_ref()
            .and_then(PresentedFrame::image)
            .map(|frame| frame.ebi_sources.as_ref());
        let height = area.height() as f32;
        let before = scopes.highlight(sources, height);
        scopes.sync(
            &preview_project.borrow(),
            &selection,
            player_state::snapshot(&player),
            sources,
        );
        if before != scopes.highlight(sources, height)
            && let Some(viewer) = draw_viewer.upgrade()
        {
            viewer.queue_render();
        }
        let (context, active) = scopes.menu();
        let label = active.label(context).unwrap_or("RGB color scope");
        area.update_property(&[gtk::accessible::Property::Label(tr!(label).as_ref())]);
        let active = active as i32;
        if mode.state().and_then(|state| state.get::<i32>()) != Some(active) {
            mode.set_state(&active.to_variant());
        }
        if scopes.pending() && !polling.replace(true) {
            let area = area.downgrade();
            let polling = polling.clone();
            glib::timeout_add_local_once(Duration::from_millis(30), move || {
                polling.set(false);
                if let Some(area) = area.upgrade().filter(|area| area.is_mapped()) {
                    area.queue_render();
                }
            });
        }
        let Some(renderer) = renderer else {
            return glib::Propagation::Stop;
        };
        let mut presenter = draw_presenter.borrow_mut();
        let result = (|| {
            if presenter.is_none() {
                *presenter = Some(renderer::presenter()?);
            }
            renderer.render_scope(
                presenter.as_mut().expect("initialized scope presenter"),
                viewport,
                frame.as_ref().and_then(PresentedFrame::image),
                media.scope_target().as_deref(),
                &scopes,
            )
        })();
        if let Err(error) = result {
            tracing::error!(%error, "Could not render color scopes");
        }
        glib::Propagation::Stop
    });

    let map_state = state.clone();
    let selection = preview.selection_state.clone();
    area.connect_map(move |_| {
        let state = map_state.borrow();
        state.media.sync_scope_selection(Some(&selection));
        state.queue_scope();
    });
    area.connect_unmap({
        let scopes = scopes.clone();
        let viewer = viewer.clone();
        move |_| {
            scopes.borrow_mut().suspend();
            state.borrow().media.sync_scope_selection(None);
            if let Some(viewer) = viewer.upgrade() {
                viewer.queue_render();
            }
        }
    });
    area.connect_unrealize(move |area| {
        if let Some(presenter) = presenter.borrow_mut().take() {
            area.make_current();
            presenter.destroy();
        }
    });

    let weak = area.downgrade();
    let alive = weak.clone();
    player_state::connect_while_alive_named(
        &preview.player_state,
        "preview scopes",
        move || alive.upgrade().is_some(),
        move |event| {
            if (matches!(event, player_state::PlayerEvent::Project(_))
                || matches!(event, player_state::PlayerEvent::State(change) if change.position.is_some()))
                && let Some(area) = weak.upgrade().filter(|area| area.is_mapped())
            {
                area.queue_render();
            }
        },
    );
    let motion = gtk::EventControllerMotion::new();
    let hover = {
        let scopes = scopes.clone();
        let viewer = viewer.clone();
        move |motion: &gtk::EventControllerMotion, y| {
            if let Some(area) = motion.widget().and_downcast::<gtk::GLArea>()
                && scopes.borrow_mut().hover(y, area.height() as f32)
            {
                redraw(&area, &viewer);
            }
        }
    };
    let enter = hover.clone();
    let move_pointer = hover.clone();
    motion.connect_enter(move |motion, _, y| enter(motion, Some(y as f32)));
    motion.connect_motion(move |motion, _, y| move_pointer(motion, Some(y as f32)));
    motion.connect_leave(move |motion| hover(motion, None));
    area.add_controller(motion);
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    click.connect_released({
        let scopes = scopes.clone();
        let viewer = viewer.clone();
        move |click, _, _, y| {
            if let Some(area) = click.widget().and_downcast::<gtk::GLArea>()
                && scopes.borrow_mut().toggle(y as f32, area.height() as f32)
            {
                redraw(&area, &viewer);
            }
        }
    });
    area.add_controller(click);
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.connect_scroll(move |scroll, _, delta| {
        if let Some(area) = scroll.widget().and_downcast::<gtk::GLArea>()
            && scopes
                .borrow_mut()
                .scroll(delta as f32 * ROW_HEIGHT, area.height() as f32)
        {
            redraw(&area, &viewer);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    area.add_controller(scroll);

    content
}

fn attach_mode_menu(
    content: &gtk::Box,
    area: &gtk::GLArea,
    scopes: &Rc<RefCell<Pane>>,
    viewer: glib::WeakRef<gtk::GLArea>,
) -> gio::SimpleAction {
    let action = gio::SimpleAction::new_stateful(
        "mode",
        Some(glib::VariantTy::INT32),
        &(Mode::Waveform as i32).to_variant(),
    );
    let plot = area.downgrade();
    let selection = scopes.clone();
    action.connect_change_state(move |action, value| {
        if let Some(value) = value
            && let Some(active) = value.get::<i32>().and_then(Mode::from_tag)
        {
            selection.borrow_mut().select(active);
            action.set_state(value);
            if let Some(area) = plot.upgrade() {
                redraw(&area, &viewer);
            }
        }
    });
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&action);
    content.insert_action_group("scopes", Some(&actions));

    let scopes = scopes.clone();
    let popup = move |gesture: &gtk::Gesture, x, y| {
        if let Some(area) = gesture.widget().and_downcast::<gtk::GLArea>() {
            let menu = gio::Menu::new();
            let context = scopes.borrow().menu().0;
            for active in Mode::ALL {
                if let Some(label) = active.label(context) {
                    let item = gio::MenuItem::new(Some(tr!(label).as_ref()), None);
                    item.set_action_and_target_value(
                        Some("scopes.mode"),
                        Some(&(active as i32).to_variant()),
                    );
                    menu.append_item(&item);
                }
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            crate::preview_popover(&area, &menu, x, y).popup();
        }
    };
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_SECONDARY);
    let right_click = popup.clone();
    click.connect_pressed(move |gesture, _, x, y| right_click(gesture.upcast_ref(), x, y));
    area.add_controller(click);
    let press = gtk::GestureLongPress::new();
    press.set_button(gdk::BUTTON_PRIMARY);
    press.connect_pressed(move |gesture, x, y| popup(gesture.upcast_ref(), x, y));
    area.add_controller(press);
    action
}

fn redraw(area: &gtk::GLArea, viewer: &glib::WeakRef<gtk::GLArea>) {
    area.queue_render();
    if let Some(viewer) = viewer.upgrade() {
        viewer.queue_render();
    }
}
