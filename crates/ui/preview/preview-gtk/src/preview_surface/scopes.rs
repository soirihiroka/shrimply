use super::*;
use gtk::gio;
use shrimply_components_gtk::tr;
use shrimply_preview_runtime::renderer::{self, Presenter, WaveformMode};

pub(crate) const DEFAULT_WIDTH: i32 = 320;
const WAVEFORM: &str = "waveform";
const PARADE: &str = "parade";

pub(super) fn sync_target(
    state: &mut VideoSurfaceState,
    project: &Project,
    selection: &SharedSelectionState,
) {
    let target = selection_state::focused_video_address(selection, project)
        .filter(|address| project.video_item(address).is_some())
        .or_else(|| {
            selection_state::selected_item_addresses(selection, project)
                .into_iter()
                .find(|address| project.video_item(address).is_some())
        });
    if state.scope_target.as_deref() != target.as_ref() {
        state.scope_target = target.map(Arc::new);
        state.media.set_scope_target(state.scope_target.clone());
    }
    state.queue_scope();
}

pub(crate) fn pane(preview: &PreviewController) -> gtk::Box {
    let area = gpu_area();
    area.update_property(&[gtk::accessible::Property::Label(
        tr!("RGB color scope").as_ref(),
    )]);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("view");
    content.append(&area);
    content.set_visible(false);
    let mode = attach_mode_menu(&content, &area);

    let state = preview.state.clone();
    state.borrow().scope_area.set(Some(&area));

    let presenter = Rc::new(RefCell::new(None::<Presenter>));
    let draw_presenter = presenter.clone();
    let draw_state = state.clone();
    area.connect_render(move |area, _| {
        if let Some(error) = area.error() {
            tracing::error!(%error, "Could not initialize scopes surface");
            return glib::Propagation::Stop;
        }
        let scale = area.scale_factor().max(1) as u32;
        let size = [area.width(), area.height()].map(|side| side.max(1) as u32 * scale);
        let mode = if mode.state().as_ref().and_then(glib::Variant::str) == Some(PARADE) {
            WaveformMode::Parade
        } else {
            WaveformMode::Waveform
        };
        let VideoSurfaceState {
            renderer,
            frame,
            scope_target,
            ..
        } = &mut *draw_state.borrow_mut();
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
                size,
                frame.as_ref().and_then(PresentedFrame::image),
                scope_target.as_deref(),
                mode,
            )
        })();
        if let Err(error) = result {
            tracing::error!(%error, "Could not render color scopes");
        }
        glib::Propagation::Stop
    });

    let map_state = state.clone();
    let project = preview.project.clone();
    let selection = preview.selection_state.clone();
    area.connect_map(move |_| {
        sync_target(&mut map_state.borrow_mut(), &project.borrow(), &selection)
    });
    area.connect_unmap(move |_| {
        let mut state = state.borrow_mut();
        if state.scope_target.take().is_some() {
            state.media.set_scope_target(None);
        }
    });
    area.connect_unrealize(move |area| {
        if let Some(presenter) = presenter.borrow_mut().take() {
            area.make_current();
            presenter.destroy();
        }
    });

    content
}

fn attach_mode_menu(content: &gtk::Box, area: &gtk::GLArea) -> gio::SimpleAction {
    let action = gio::SimpleAction::new_stateful(
        "mode",
        Some(glib::VariantTy::STRING),
        &WAVEFORM.to_variant(),
    );
    let plot = area.downgrade();
    action.connect_change_state(move |action, value| {
        if let Some(value) = value {
            action.set_state(value);
            if let Some(area) = plot.upgrade() {
                area.queue_render();
            }
        }
    });
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&action);
    content.insert_action_group("scopes", Some(&actions));

    let menu = gio::Menu::new();
    menu.append(
        Some(tr!("Waveform").as_ref()),
        Some("scopes.mode::waveform"),
    );
    menu.append(
        Some(tr!("RGB Parade").as_ref()),
        Some("scopes.mode::parade"),
    );
    let popup = move |gesture: &gtk::Gesture, x, y| {
        if let Some(area) = gesture.widget().and_downcast::<gtk::GLArea>() {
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
