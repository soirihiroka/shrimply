use super::*;
use shrimply_components_gtk::tr;
use shrimply_preview_runtime::renderer::{ScopePresenter, WaveformMode};

const PANE_WIDTH: i32 = 320;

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
    let area = gtk::GLArea::builder()
        .allowed_apis(gdk::GLAPI::GL)
        .auto_render(false)
        .hexpand(true)
        .vexpand(true)
        .build();
    area.set_required_version(3, 3);
    area.update_property(&[gtk::accessible::Property::Label(
        tr!("RGB color scope").as_ref(),
    )]);

    let mode = gtk::DropDown::from_strings(&[tr!("Waveform").as_ref(), tr!("RGB Parade").as_ref()]);
    mode.set_halign(gtk::Align::End);
    let plot = area.downgrade();
    mode.connect_selected_notify(move |_| {
        if let Some(area) = plot.upgrade() {
            area.queue_render();
        }
    });

    let ticks = gtk::CenterBox::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    let [top, middle, bottom] = ["1023", "512", "0"].map(|level| {
        let label = gtk::Label::new(Some(level));
        label.set_halign(gtk::Align::End);
        label.add_css_class("numeric");
        label.add_css_class("dim-label");
        label
    });
    ticks.set_start_widget(Some(&top));
    ticks.set_center_widget(Some(&middle));
    ticks.set_end_widget(Some(&bottom));
    let plot_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    plot_row.append(&ticks);
    plot_row.append(&area);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_start(8);
    content.set_margin_end(8);
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    content.append(&mode);
    content.append(&plot_row);
    let pane = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    pane.set_width_request(PANE_WIDTH);
    pane.set_visible(false);
    pane.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    pane.append(&content);

    let state = preview.state.clone();
    state.borrow().scope_area.set(Some(&area));

    let presenter = Rc::new(RefCell::new(None::<ScopePresenter>));
    let draw_presenter = presenter.clone();
    let draw_state = state.clone();
    area.connect_render(move |area, _| {
        if let Some(error) = area.error() {
            tracing::error!(%error, "Could not initialize scopes surface");
            return glib::Propagation::Stop;
        }
        let mode = match mode.selected() {
            1 => WaveformMode::Parade,
            _ => WaveformMode::Waveform,
        };
        let scale = area.scale_factor().max(1) as u32;
        let size = [area.width(), area.height()].map(|side| side.max(1) as u32 * scale);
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
                *presenter = Some(ScopePresenter::new()?);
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
    let unmap_state = state.clone();
    area.connect_unmap(move |area| {
        let mut state = unmap_state.borrow_mut();
        if state.scope_target.take().is_some() {
            state.media.set_scope_target(None);
        }
        if let Some(renderer) = &mut state.renderer {
            renderer.release_scope();
        }
        if let Some(presenter) = presenter.borrow_mut().take() {
            area.make_current();
            presenter.destroy();
        }
    });

    pane
}
