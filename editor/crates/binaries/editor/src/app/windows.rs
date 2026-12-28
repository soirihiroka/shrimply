use super::*;

pub(super) struct Child {
    id: WindowId,
    pub(super) ui: Box<WindowState>,
    // A color picker edits its parent's screen. A revision owns its screen.
    screen: Option<Screen>,
}

impl WindowState {
    #[cfg(windows)]
    pub(super) fn touchpad_active(&self) -> bool {
        self.precision_touchpad
            .as_ref()
            .is_some_and(nori_winit::Trackpad::active)
    }

    pub(super) fn timed_animation(&self) -> bool {
        #[cfg(windows)]
        if self.touchpad_active() {
            return true;
        }
        self.controls.animating && !cfg!(target_os = "macos")
    }

    pub(super) fn is_picker(&self) -> bool {
        self.dialog
            .as_ref()
            .is_some_and(|dialog| dialog.picker.is_some())
    }
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.controls
            .next_redraw()
            .into_iter()
            .chain(self.gesture.step_deadline())
            .chain(self.touch_scroll.tap_deadline())
            .min()
    }
}

impl App {
    pub(super) fn window_closed(&self) -> bool {
        self.ui.closed || self.ui.presenter.is_some() && !self.ui.is_picker() && !self.is_revision()
    }

    pub(super) fn attach_window(
        &self,
        #[cfg_attr(target_arch = "wasm32", allow(unused_variables))] event_loop: &ActiveEventLoop,
        mut window: WindowHost,
        transparent: bool,
    ) -> Box<WindowState> {
        let redraw = window.surface_handle();
        let host = redraw.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let adapter =
            access::Adapter::with_event_loop_proxy(event_loop, window.native(), self.proxy.clone());
        #[cfg(target_os = "linux")]
        {
            let proxy = self.proxy.clone();
            nori_sys::clipboard::attach(event_loop.owned_display_handle(), move |drop| {
                let _ = proxy.send_event(Event::WaylandDrag(drop));
            });
        }
        window.show(transparent);
        let refresh_monitor = window.native().current_monitor();
        let refresh_interval = monitor_refresh_interval(refresh_monitor.as_ref());
        Box::new(WindowState {
            controls: Controls::mounted(nori_ui::Mount::new(&self.reactive, move || {
                host.request_redraw()
            })),
            #[cfg(windows)]
            precision_touchpad: nori_winit::Trackpad::attach(redraw.clone())
                .inspect_err(|error| tracing::warn!(%error, "Precision Touchpad unavailable"))
                .ok(),
            window: Some(window),
            refresh_monitor,
            refresh_interval,
            #[cfg(not(target_arch = "wasm32"))]
            access_adapter: Some(adapter),
            frame_reaction: Some(
                self.reactive
                    .create_reaction(move || redraw.request_redraw()),
            ),
            ..Default::default()
        })
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    pub(super) fn open_picker_window(
        &mut self,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        let dialog = self.ui.dialog.take().expect("picker");
        if dialog.settings_return.is_some() {
            self.ui.dialog = self.ui.modal_parents.pop();
        }
        // A normal toplevel keeps the editor usable during color sampling.
        let mut child =
            self.child_window(event_loop, &dialog.title, [960, 480], [320, 350], true)?;
        child.dialog = Some(dialog);
        self.show_child(child, None);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn open_revision(
        &mut self,
        event_loop: &ActiveEventLoop,
        workspace: crate::app::history::HistoryWorkspace,
        id: u64,
    ) -> Result<(), String> {
        if cfg!(target_os = "android") {
            return Err("Revision previews require a second window".into());
        }
        let title = crate::app::history::revision_title(id);
        let child = self.child_window(event_loop, &title, [800, 600], [320, 200], false)?;
        let proxy = self.proxy.clone();
        let task = self.reactive.task(
            move || {
                let _ = proxy.send_event(Event::Wake);
            },
            move || workspace.checkout_revision(id),
        );
        let revision = crate::editor::inspect::RevisionWindow::new(
            title,
            task,
            &self.reactive,
            self.app_settings.clone(),
            self.prefs.clone(),
            child.controls.mount().expect("mounted revision"),
        );
        self.show_child(child, Some(Screen::Revision(Box::new(revision))));
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn child_window(
        &self,
        event_loop: &ActiveEventLoop,
        title: &str,
        size: [u32; 2],
        minimum: [u32; 2],
        close_only: bool,
    ) -> Result<Box<WindowState>, String> {
        let mut window = window::builder(title)
            .size(size)
            .minimum_size(minimum)
            .close_only(close_only);
        if let (Ok(pos), size_px) = (self.window().outer_position(), self.window().outer_size()) {
            let scale = self.window().scale_factor();
            let pos = pos.to_logical::<f64>(scale);
            let parent = size_px.to_logical::<f64>(scale);
            let x = (pos.x + (parent.width - f64::from(size[0])) * 0.5).round() as i32;
            let y = (pos.y + (parent.height - f64::from(size[1])) * 0.5).round() as i32;
            window = window.position([x, y]);
        }
        #[cfg(windows)]
        let window = window.owned_by(self.window_host());
        let window = window.build(event_loop).map_err(|e| e.to_string())?;
        let gpu = self.gpu.as_ref().expect("active GPU");
        let presenter = gpu.presenter_for(window.surface_handle())?;
        let mut child = self.attach_window(event_loop, window, gpu.transparent_surface);
        child.presenter = Some(presenter);
        Ok(child)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn show_child(&mut self, child: Box<WindowState>, screen: Option<Screen>) {
        let native = child.window.as_ref().unwrap().native();
        native.request_redraw();
        self.children.push(Child {
            id: native.id(),
            ui: child,
            screen,
        });
    }

    pub(super) fn child_index(&self, id: WindowId) -> Option<usize> {
        self.children.iter().position(|child| child.id == id)
    }

    // Select the target of this event without rebuilding the parent tree.
    pub(super) fn in_child(&mut self, index: usize, dispatch: impl FnOnce(&mut Self)) {
        let swap = |app: &mut Self| {
            let child = &mut app.children[index];
            std::mem::swap(&mut app.ui, &mut child.ui);
            if let Some(screen) = &mut child.screen {
                std::mem::swap(&mut app.screen, screen);
            }
        };
        swap(self);
        dispatch(self);
        let closed = self.window_closed();
        swap(self);
        if closed {
            let mut child = self.children.remove(index).ui;
            if let Some(mut next) = child.dialog.take()
                && let Some(parent) = &mut self.ui.dialog
                && let (Some(new_page), Some(old_page)) = (&next.panel, &parent.panel)
                && old_page.same_page(new_page)
            {
                // Keep the user's live search, scroll, focus and animation.
                parent.panel = next.panel.take();
                parent.choices = next.choices;
            }
            self.window().request_redraw();
        }
    }
}
