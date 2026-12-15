use super::*;
use nori_ui::canvas::ika_rect;

impl Editor {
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
        let painter = &ui.painter;
        let canvas = painter.canvas();
        let size = (bounds.size() * scale).ceil().as_uvec2().to_array();
        let viewport = scopes::Viewport {
            size,
            scale,
            dark: ui.theme.colors.dark,
            accent: ui.theme.colors.accent_bg,
        };
        #[cfg(not(target_arch = "wasm32"))]
        let frame = self.frame.as_ref();
        #[cfg(not(target_arch = "wasm32"))]
        self.media
            .sync_scope_selection(self.scopes_visible.then_some(&self.session.selection_state));
        let changed = self.scope.sync(
            &self.session.project.borrow(),
            &self.session.selection_state,
            player_state::snapshot(&self.session.player_state),
            #[cfg(not(target_arch = "wasm32"))]
            frame.map(|f| f.ebi_sources.as_ref()),
            #[cfg(target_arch = "wasm32")]
            |address| self.media.video.elements(address),
            #[cfg(target_arch = "wasm32")]
            |item, window| self.media.scope_samples(item, window),
        );
        let (context, selection) = self.scope.menu();
        let mode = selection.rgb();
        let key = (context == Some(scopes::Context::Audio) && mode.is_none())
            .then_some((viewport, selection));
        if !changed && key.is_some() && self.audio_plot == key {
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
                let source = frame.and_then(|f| f.scope_source(target.as_deref()));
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
            .render(&mut gpu.renderer, &recording, viewport.background())?;
        self.audio_plot = key;
        self.scope_surface
            .paint(canvas, bounds.min, Vec2::splat(scale));
        Ok(())
    }
}
