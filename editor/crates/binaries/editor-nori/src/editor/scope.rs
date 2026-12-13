use super::*;

impl Editor {
    pub fn draw_scope(
        &mut self,
        gpu: &mut Gpu,
        canvas: &Canvas,
        bounds: Rect,
        scale: f32,
        dark: bool,
    ) -> Result<(), String> {
        if bounds.size().min_element() <= 0.0 {
            return Ok(());
        }
        let size = (bounds.size() * scale).ceil().as_uvec2().to_array();
        let viewport = scopes::Viewport { size, scale, dark };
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
        let device = gpu.renderer.device();
        let queue = gpu.renderer.queue();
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
            let target = self.media.scope_target();
            #[cfg(not(any(target_os = "macos", target_os = "android", target_arch = "wasm32")))]
            let plot = {
                use ika_video_render::preview::WaveformInput;
                let input = frame
                    .and_then(|f| f.scope_source(target.as_deref()))
                    .map_or(WaveformInput::Empty, |(buffer, extent)| {
                        if target.is_some() {
                            WaveformInput::Clip(buffer, extent)
                        } else {
                            WaveformInput::Composite(buffer, extent)
                        }
                    });
                gpu.video
                    .as_mut()
                    .expect("editor GPU")
                    .waveform_plot(input, mode)?
            };
            #[cfg(any(target_os = "macos", target_os = "android", target_arch = "wasm32"))]
            let plot = {
                #[cfg(target_os = "macos")]
                let texture = frame.and_then(|f| match target.as_deref() {
                    Some(item) => f.scope_texture(item),
                    None => Some(f.texture()),
                });
                // The preview worker publishes immutable completed textures.
                #[cfg(target_os = "macos")]
                let view = texture
                    .map(|t| unsafe { shrimply_surface_metal::import_rgba_texture(device, t) })
                    .transpose()?;
                let plot = self
                    .waveform
                    .get_or_insert_with(|| waveform::Waveform::new(device));
                #[cfg(target_os = "android")]
                let view = frame
                    .and_then(|f| f.scope_source(target.as_deref()))
                    .map(|(buffer, size)| crate::gpu::android_texture(&gpu.renderer, buffer, size))
                    .transpose()?;
                #[cfg(not(target_arch = "wasm32"))]
                plot.update(
                    device,
                    queue,
                    view.as_ref(),
                    waveform::Options {
                        mode,
                        ..Default::default()
                    },
                )?;
                #[cfg(target_arch = "wasm32")]
                self.media.video.plot(
                    &mut self.media.sources.borrow_mut(),
                    &self.session.project.borrow(),
                    &self.session.selection_state,
                    &mut gpu.renderer,
                    plot,
                    mode,
                )?;
                plot
            };
            // The compute output is already a sampleable premultiplied texture.
            canvas.rect(
                ika_rect(bounds),
                Corners::Round(0.),
                waveform::Waveform::BACKGROUND,
            );
            canvas.image_view_premultiplied(
                ika_rect(bounds),
                plot.view(),
                1.,
                ImageSampling::Linear,
            );
            return Ok(());
        }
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
