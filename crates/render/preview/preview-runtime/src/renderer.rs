use crate::{
    Frame, gl_loader,
    preferences::store::{PreviewDownsampleMethod, PreviewUpsampleMethod},
};
use ika::draw::Corners;
use ika_video_render::{
    opengl::Presenter,
    preview::{Composition, ImageSampling},
};
use panko::{Affine2, Color, IVec2, Vec2};
use shrimply_preview_interaction_nori::surface::{BackgroundAppearance, draw_background};
use shrimply_preview_provider_nori::{PreviewCanvas, Rect, drawing::path_rect};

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
        Ok(Self(Some((
            Composition::new()?,
            Presenter::new(gl_loader::context(), gl_loader::proc_address)?,
        ))))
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
        let texture = composition.compose(
            [surface.x.max(1) as u32, surface.y.max(1) as u32],
            frame.map(|frame| (&frame.rendered, [frame.width, frame.height])),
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
                if let Some((frame, texture)) = frame.zip(video) {
                    let smaller = appearance.content_rect.width() * scale < frame.width as f32
                        || appearance.content_rect.height() * scale < frame.height as f32;
                    let sampling = if smaller {
                        match appearance.downsample_method {
                            PreviewDownsampleMethod::Nearest => ImageSampling::Nearest,
                            PreviewDownsampleMethod::Bilinear => ImageSampling::Linear,
                            PreviewDownsampleMethod::Trilinear => ImageSampling::Trilinear,
                        }
                    } else {
                        match appearance.upsample_method {
                            PreviewUpsampleMethod::Nearest => ImageSampling::Nearest,
                            PreviewUpsampleMethod::Bilinear => ImageSampling::Linear,
                        }
                    };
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
}
