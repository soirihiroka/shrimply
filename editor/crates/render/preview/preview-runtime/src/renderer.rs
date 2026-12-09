use crate::{
    Frame, gl_loader,
    preferences::store::{PreviewDownsampleMethod, PreviewUpsampleMethod},
    scopes::{Pane, Viewport},
};
use ika::draw::Corners;
use ika::gpu::audio_scope::AudioScope;
use ika_video_render::preview::{Composition, ImageSampling, WaveformInput};
use panko::{Affine2, Color, IVec2, Vec2};
use shrimply_preview_interaction_nori::surface::{
    BackgroundAppearance, draw_background, video_sampling,
};
use shrimply_preview_provider_nori::{PreviewCanvas, Rect, drawing::path_rect};
use shrimply_project_document::project::ItemAddress;

pub use ika_video_render::opengl::Presenter;

pub fn presenter() -> Result<Presenter, String> {
    Presenter::new(gl_loader::context(), gl_loader::proc_address)
}

#[derive(Clone, Copy)]
pub struct Appearance {
    pub content_rect: Rect,
    pub clip_rect: Rect,
    pub shadow_size_px: u32,
    pub background_color: Color,
    pub upsample_method: PreviewUpsampleMethod,
    pub downsample_method: PreviewDownsampleMethod,
}

pub struct VideoRenderer {
    video: Option<(Composition, Presenter)>,
    audio_scope: Option<AudioScope>,
}

impl VideoRenderer {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            video: Some((Composition::new()?, presenter()?)),
            audio_scope: None,
        })
    }

    pub fn render(
        &mut self,
        surface: IVec2,
        scale: f32,
        frame: Option<&Frame>,
        appearance: Appearance,
        draw_overlay: impl FnOnce(&PreviewCanvas),
    ) -> Result<(), String> {
        let (composition, presenter) = self.video.as_mut().ok_or("Preview display was closed")?;
        let sampling = frame.map(|frame| {
            video_sampling(
                appearance.content_rect.size(),
                scale,
                [frame.width, frame.height],
                appearance.upsample_method,
                appearance.downsample_method,
            )
        });
        let texture = composition.compose(
            [surface.x.max(1) as u32, surface.y.max(1) as u32],
            frame.map(|frame| (&frame.rendered, [frame.width, frame.height])),
            sampling == Some(ImageSampling::Trilinear),
            |canvas, video| {
                canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
                draw_background(
                    canvas,
                    BackgroundAppearance {
                        content_rect: appearance.content_rect,
                        clip_rect: appearance.clip_rect,
                        background: appearance.background_color,
                        shadow_size: appearance.shadow_size_px,
                        pixel_scale: scale,
                    },
                );
                if let Some((sampling, texture)) = sampling.zip(video) {
                    canvas.save();
                    canvas.clip_rect(path_rect(appearance.clip_rect), Corners::Round(0.0));
                    canvas.image_view_premultiplied(
                        path_rect(appearance.content_rect),
                        texture,
                        1.,
                        sampling,
                    );
                    canvas.restore();
                }
                draw_overlay(canvas);
            },
        )?;
        presenter.present(&texture)
    }

    pub fn destroy(&mut self) {
        self.audio_scope = None;
        if let Some((_composition, presenter)) = self.video.take() {
            presenter.destroy();
        }
    }

    pub fn render_scope(
        &mut self,
        presenter: &mut Presenter,
        viewport: Viewport,
        frame: Option<&Frame>,
        target: Option<&ItemAddress>,
        pane: &Pane,
    ) -> Result<(), String> {
        let (composition, _) = self.video.as_mut().ok_or("Preview display was closed")?;
        let Some(mode) = pane.menu().1.rgb() else {
            let (device, queue) = composition.gpu();
            let canvas = pane.canvas(viewport, &mut self.audio_scope, device, queue)?;
            return presenter
                .present(&composition.render_scope_canvas(&canvas, viewport.background())?);
        };
        let input = frame.and_then(|frame| frame.scope_source(target)).map_or(
            WaveformInput::Empty,
            |(buffer, size)| {
                if target.is_some() {
                    WaveformInput::Clip(buffer, size)
                } else {
                    WaveformInput::Composite(buffer, size)
                }
            },
        );
        presenter.present(&composition.waveform(viewport.size, input, mode)?)
    }
}
