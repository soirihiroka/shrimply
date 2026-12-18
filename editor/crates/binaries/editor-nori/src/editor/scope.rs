use super::*;
use nori_ui::canvas::{FontId, Painter, TextAnchor, ika_rect};

impl Editor {
    fn sync_scope(&mut self) -> bool {
        let project = self.session.project.borrow();
        self.scope.sync(
            &project,
            &self.session.selection_state,
            player_state::snapshot(&self.session.player_state),
            #[cfg(not(target_arch = "wasm32"))]
            self.frame.as_ref().map(|f| f.ebi_sources.as_ref()),
            #[cfg(target_arch = "wasm32")]
            |address| self.media.video.elements(address),
            #[cfg(target_arch = "wasm32")]
            |item, window| self.media.scope_samples(&project, item, window),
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
        let (_, selection) = self.scope.menu();
        let mode = selection.rgb();
        let key = selection.is_audio().then_some((viewport, selection));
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
            draw_video_scope(painter, bounds, plot.view(mode), mode);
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

const SCALE_TICKS: [&str; 9] = ["0", "128", "256", "384", "512", "640", "768", "896", "1023"];
const CIE_TICKS: [(f32, &str); 5] = [
    (0.0, "0.0"),
    (0.2, "0.2"),
    (0.4, "0.4"),
    (0.6, "0.6"),
    (0.8, "0.8"),
];

fn draw_video_scope(
    painter: &Painter<'_>,
    bounds: Rect,
    view: &ika::gpu::wgpu::TextureView,
    mode: ika::gpu::waveform::Mode,
) {
    use ika::gpu::waveform;

    // The compute output is already a sampleable premultiplied texture.
    painter.rect_filled(bounds, 0., waveform::Waveform::BACKGROUND);
    let font = FontId::proportional(10.0);
    let labeled = bounds.width() >= 180.0 && bounds.height() >= 120.0;
    let label_color = Color::LIGHT5.alpha_multiply(0.85);

    let plot_rect = match mode {
        waveform::Mode::Vectorscope => {
            let side = (bounds.width().min(bounds.height()) - 8.0).max(0.0);
            Rect::from_center_size(bounds.center(), Vec2::splat(side))
        }
        waveform::Mode::Cie => {
            let gutter_left = if labeled { 26.0 } else { 4.0 };
            let gutter_bottom = if labeled { 18.0 } else { 4.0 };
            let pad = if labeled { 8.0 } else { 4.0 };
            let available_w = (bounds.width() - gutter_left - pad).max(0.0);
            let available_h = (bounds.height() - gutter_bottom - pad).max(0.0);
            let side = available_w.min(available_h);
            let center = vec2(
                bounds.left() + gutter_left + available_w * 0.5,
                bounds.top() + pad + available_h * 0.5,
            );
            Rect::from_center_size(center, Vec2::splat(side))
        }
        waveform::Mode::Waveform | waveform::Mode::Parade => {
            if labeled {
                Rect::from_min_max(
                    vec2(bounds.left() + 34.0, bounds.top() + 8.0),
                    vec2(bounds.right(), bounds.bottom() - 8.0),
                )
            } else {
                bounds
            }
        }
        waveform::Mode::Histogram => {
            if labeled {
                Rect::from_min_max(
                    vec2(bounds.left() + 16.0, bounds.top() + 18.0),
                    vec2(bounds.right() - 16.0, bounds.bottom()),
                )
            } else {
                bounds
            }
        }
    };

    if plot_rect.size().min_element() <= 0.0 {
        return;
    }
    painter
        .canvas()
        .image_view_premultiplied(ika_rect(plot_rect), view, 1., ImageSampling::Linear);

    match mode {
        waveform::Mode::Vectorscope if plot_rect.width() >= 130.0 => {
            let half = plot_rect.width() * 0.5;
            let offset = waveform::VECTORSCOPE_BOX_HALF * half + 11.0;
            for target in waveform::VECTORSCOPE_TARGETS {
                let dir = vec2(target.ndc[0], -target.ndc[1]);
                let pos = plot_rect.center() + dir * half + dir.normalize_or_zero() * offset;
                painter.text(
                    pos,
                    TextAnchor::Center,
                    target.label,
                    font,
                    Color::LIGHT4.alpha_multiply(0.85),
                );
            }
        }
        waveform::Mode::Cie if labeled && plot_rect.width() >= 120.0 => {
            let side = plot_rect.width();
            for (value, label) in CIE_TICKS {
                let u = (value - waveform::CIE_MIN) / waveform::CIE_SPAN;
                let x = plot_rect.left() + u * side;
                let y = plot_rect.bottom() - u * side;
                painter.text(
                    vec2(x, plot_rect.bottom() + 9.0),
                    TextAnchor::Center,
                    label,
                    font,
                    label_color,
                );
                let lx = (plot_rect.left() - 4.0 - font.width(label)).max(bounds.left() + 2.0);
                painter.text(
                    vec2(lx, y),
                    TextAnchor::LeftCenter,
                    label,
                    font,
                    label_color,
                );
            }
            if side >= 160.0 {
                let rec_u = (0.64 - waveform::CIE_MIN) / waveform::CIE_SPAN;
                let rec_v = (0.62 - waveform::CIE_MIN) / waveform::CIE_SPAN;
                painter.text(
                    vec2(
                        plot_rect.left() + rec_u * side,
                        plot_rect.bottom() - rec_v * side,
                    ),
                    TextAnchor::Center,
                    "Rec. 709",
                    font,
                    Color::LIGHT3.alpha_multiply(0.82),
                );
            }
        }
        waveform::Mode::Waveform | waveform::Mode::Parade if labeled => {
            let step = if plot_rect.height() < 200.0 { 2 } else { 1 };
            for i in (0..SCALE_TICKS.len()).step_by(step) {
                let t = i as f32 / (SCALE_TICKS.len() - 1) as f32;
                let y = plot_rect.bottom() - t * plot_rect.height();
                let label = SCALE_TICKS[i];
                let x = (plot_rect.left() - 6.0 - font.width(label)).max(bounds.left() + 2.0);
                painter.text(vec2(x, y), TextAnchor::LeftCenter, label, font, label_color);
            }
        }
        waveform::Mode::Histogram if labeled => {
            let step = if plot_rect.width() < 340.0 { 2 } else { 1 };
            let y = bounds.top() + 9.0;
            for i in (0..SCALE_TICKS.len()).step_by(step) {
                let t = i as f32 / (SCALE_TICKS.len() - 1) as f32;
                let x = plot_rect.left() + t * plot_rect.width();
                painter.text(
                    vec2(x, y),
                    TextAnchor::Center,
                    SCALE_TICKS[i],
                    font,
                    label_color,
                );
            }
        }
        _ => {}
    }
}
