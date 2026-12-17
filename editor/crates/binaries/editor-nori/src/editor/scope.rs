use super::*;
use nori_ui::canvas::ika_rect;

impl Editor {
    fn sync_scope(&mut self) -> bool {
        self.scope.sync(
            &self.session.project.borrow(),
            &self.session.selection_state,
            player_state::snapshot(&self.session.player_state),
            #[cfg(not(target_arch = "wasm32"))]
            self.frame.as_ref().map(|f| f.ebi_sources.as_ref()),
            #[cfg(target_arch = "wasm32")]
            |address| self.media.video.elements(address),
            #[cfg(target_arch = "wasm32")]
            |item, window| self.media.scope_samples(item, window),
        )
    }

    pub fn sync_scope_target(&mut self) {
        let visible = self.scopes_visible && !self.fullscreen;
        let rgb = visible && self.scope.menu().1.rgb().is_some();
        #[cfg(not(target_arch = "wasm32"))]
        self.media
            .sync_scope_selection(visible.then_some(&self.session.selection_state), rgb);
        #[cfg(target_arch = "wasm32")]
        {
            self.media.video.rgb_scope = rgb;
        }
    }

    pub fn element_layout(&self, bounds: Rect) -> surface::Layout {
        self.surface.layout(
            &self.session.project.borrow(),
            self.input_config(bounds.size()).1,
        )
    }

    pub fn pick_element(&mut self, bounds: Rect, point: Vec2, commit: bool) -> Result<(), String> {
        let layout = self.element_layout(bounds);
        let point = point - bounds.min;
        if !layout.clip_rect.contains(point) || !layout.viewport.content_rect.contains(point) {
            self.scope.tree.hover = None;
            return Ok(());
        }
        self.scope
            .tree
            .pick(layout.viewport.screen_point_to_canvas(point), commit)
    }

    pub fn draw_scope(
        &mut self,
        gpu: &mut Gpu,
        ui: &crate::view::Ui<'_>,
        bounds: Rect,
        scale: f32,
    ) -> Result<(), String> {
        if bounds.size().min_element() <= 0.0 {
            return Ok(());
        }
        if self.sync_scope() {
            self.audio_plot = None;
        }
        if self.scope.is_console() || self.scope.is_ebi() {
            return Ok(());
        }
        let painter = &ui.painter;
        let canvas = painter.canvas();
        let size = (bounds.size() * scale).ceil().as_uvec2().to_array();
        let viewport = scopes::Viewport {
            size,
            scale,
            foreground: ui.theme.colors.view_fg,
            background: ui.theme.colors.view_bg,
            accent: ui.theme.colors.accent_bg,
        };
        let (context, selection) = self.scope.menu();
        let mode = selection.rgb();
        let key = (context == Some(scopes::Context::Audio) && mode.is_none())
            .then_some((viewport, selection));
        if key.is_some() && self.audio_plot == key {
            self.scope_surface
                .paint(canvas, bounds.min, Vec2::splat(scale));
            return Ok(());
        }
        self.audio_plot = None;
        if let Some(mode) = mode {
            use ika::gpu::waveform;
            #[cfg(not(target_arch = "wasm32"))]
            {
                let target = self.media.scope_target();
                let source = self
                    .frame
                    .as_ref()
                    .and_then(|f| f.scope_source(target.as_deref()));
                let options = waveform::Options {
                    mode,
                    ..Default::default()
                };
                let rgb_key = (
                    source.map(|(buffer, _)| buffer.id()),
                    options.mode,
                    options.premultiplied,
                );
                let needs_update = self.waveform.is_none() || self.rgb_plot != Some(rgb_key);
                let view = if needs_update {
                    source
                        .map(|(buffer, size)| gpu.buffer_view(buffer, size, false))
                        .transpose()?
                } else {
                    None
                };
                let device = gpu.renderer.device();
                let queue = gpu.renderer.queue();
                let plot = self
                    .waveform
                    .get_or_insert_with(|| waveform::Waveform::new(device));
                if needs_update {
                    plot.update(device, queue, view.as_ref(), options)?;
                    self.rgb_plot = Some(rgb_key);
                }
            }
            #[cfg(target_arch = "wasm32")]
            {
                let plot = self
                    .waveform
                    .get_or_insert_with(|| waveform::Waveform::new(gpu.renderer.device()));
                self.media.video.plot(
                    &mut self.media.sources.borrow_mut(),
                    &self.session.project.borrow(),
                    &self.session.selection_state,
                    &mut gpu.renderer,
                    plot,
                    mode,
                )?;
            }
            let plot = self.waveform.as_ref().expect("initialized RGB waveform");
            // The compute output is already a sampleable premultiplied texture.
            painter.rect_filled(bounds, 0., waveform::Waveform::BACKGROUND);
            canvas.image_view_premultiplied(
                ika_rect(bounds),
                plot.view(),
                1.,
                ImageSampling::Linear,
            );
            return Ok(());
        }
        let device = gpu.renderer.device();
        let queue = gpu.renderer.queue();
        let recording = self
            .scope
            .canvas(viewport, &mut self.scope_audio, device, queue)?;
        self.scope_surface
            .render(&mut gpu.renderer, &recording, viewport.background)?;
        self.audio_plot = key;
        self.scope_surface
            .paint(canvas, bounds.min, Vec2::splat(scale));
        Ok(())
    }
}
