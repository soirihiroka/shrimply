use super::*;

impl Editor {
    pub fn draw_scope(
        &mut self,
        gpu: &mut Gpu,
        canvas: &Canvas,
        bounds: Rect,
        scale: f32,
        _dark: bool,
    ) -> Result<(), String> {
        if bounds.size().min_element() <= 0.0 {
            return Ok(());
        }
        let size = (bounds.size() * scale).ceil().as_uvec2().to_array();
        #[cfg(not(target_arch = "wasm32"))]
        let viewport = scopes::Viewport {
            size,
            scale,
            dark: _dark,
        };
        #[cfg(not(target_arch = "wasm32"))]
        let frame = self.frame.as_ref();
        #[cfg(not(target_arch = "wasm32"))]
        self.media
            .sync_scope_selection(self.scopes_visible.then_some(&self.session.selection_state));
        #[cfg(not(target_arch = "wasm32"))]
        self.scope.sync(
            &self.session.project.borrow(),
            &self.session.selection_state,
            player_state::snapshot(&self.session.player_state),
            frame.map(|f| f.ebi_sources.as_ref()),
        );
        let device = gpu.renderer.device();
        let queue = gpu.renderer.queue();
        let (recording, clear) = if let Some(mode) = self.scope.menu().1.rgb() {
            #[cfg(not(target_arch = "wasm32"))]
            let target = self.media.scope_target();
            #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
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
                    .waveform_canvas(size, input, mode)?
            };
            #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
            let plot = {
                use ika::gpu::waveform;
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
                #[cfg(target_arch = "wasm32")]
                let view = self.media.video.composite.view();
                #[cfg(target_os = "macos")]
                let view = view.as_ref();
                let plot = self
                    .waveform
                    .get_or_insert_with(|| waveform::Waveform::new(device));
                plot.update(
                    device,
                    queue,
                    view,
                    waveform::Options {
                        mode,
                        #[cfg(target_arch = "wasm32")]
                        premultiplied: true,
                        ..Default::default()
                    },
                )?;
                let recording = Canvas::new(size);
                plot.draw(&recording);
                recording
            };
            (plot, ika::gpu::waveform::Waveform::BACKGROUND)
        } else {
            #[cfg(target_arch = "wasm32")]
            return Err("Select a video scope".into());
            #[cfg(not(target_arch = "wasm32"))]
            (
                self.scope
                    .canvas(viewport, &mut self.scope_audio, device, queue)?,
                viewport.background(),
            )
        };
        self.scope_surface
            .render(&mut gpu.renderer, &recording, clear)?;
        self.scope_surface
            .paint(canvas, bounds.min, Vec2::splat(scale));
        Ok(())
    }
}
