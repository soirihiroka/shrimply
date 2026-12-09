use crate::{
    Frame, gl_loader,
    preferences::store::{PreviewDownsampleMethod, PreviewUpsampleMethod},
};
use ika::draw::Corners;
use ika_video_render::{
    opengl::Presenter,
    preview::{Composition, ImageSampling, WaveformInput},
};
use panko::{Affine2, Color, IVec2, Vec2};
use shrimply_preview_interaction_nori::surface::{
    BackgroundAppearance, draw_background, video_sampling,
};
use shrimply_preview_provider_nori::{PreviewCanvas, Rect, drawing::path_rect};
use shrimply_project_document::project::ItemAddress;

pub use ika_video_render::preview::WaveformMode;

fn presenter() -> Result<Presenter, String> {
    Presenter::new(gl_loader::context(), gl_loader::proc_address)
}

pub struct ScopePresenter(Presenter);

impl ScopePresenter {
    pub fn new() -> Result<Self, String> {
        presenter().map(Self)
    }

    pub fn destroy(self) {
        self.0.destroy();
    }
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

pub struct VideoRenderer(Option<(Composition, Presenter)>);

impl VideoRenderer {
    pub fn new() -> Result<Self, String> {
        Ok(Self(Some((Composition::new()?, presenter()?))))
    }

    pub fn render(
        &mut self,
        surface: IVec2,
        scale: f32,
        frame: Option<&Frame>,
        appearance: Appearance,
        draw_overlay: impl FnOnce(&PreviewCanvas),
    ) -> Result<(), String> {
        let (composition, presenter) = self.0.as_mut().ok_or("Preview display was closed")?;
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
        if let Some((_composition, presenter)) = self.0.take() {
            presenter.destroy();
        }
    }

    pub fn render_scope(
        &mut self,
        presenter: &mut ScopePresenter,
        size: [u32; 2],
        frame: Option<&Frame>,
        target: Option<&ItemAddress>,
        mode: WaveformMode,
    ) -> Result<(), String> {
        let (composition, _) = self.0.as_mut().ok_or("Preview display was closed")?;
        let input = match (frame, target) {
            (Some(frame), None) => {
                WaveformInput::Composite(&frame.rendered, [frame.width, frame.height])
            }
            (Some(frame), Some(target)) => frame
                .scope
                .as_ref()
                .filter(|scope| scope.target.as_ref() == target)
                .map_or(WaveformInput::Empty, |scope| {
                    WaveformInput::Clip(&scope.buffer, scope.size)
                }),
            (None, _) => WaveformInput::Empty,
        };
        presenter
            .0
            .present(&composition.waveform(size, input, mode)?)
    }

    pub fn release_scope(&mut self) {
        if let Some((composition, _)) = &mut self.0 {
            composition.release_waveform();
        }
    }
}
