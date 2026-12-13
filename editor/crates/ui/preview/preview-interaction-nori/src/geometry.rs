use panko::{IVec2, UVec2, Vec2, vec2};
use shrimply_components_nori::Rect;
use shrimply_preview_provider_nori::PreviewViewport;
use shrimply_project_document::project::CanvasSize;

pub(crate) fn preview_viewport(
    surface: IVec2,
    canvas: CanvasSize,
    padding_px: u32,
) -> PreviewViewport {
    let content_rect = shrimply_preview_provider_nori::math::video_content_rect(
        surface,
        UVec2::new(canvas.width, canvas.height),
        padding_px,
    );
    PreviewViewport::new(
        vec2(canvas.width.max(1) as f32, canvas.height.max(1) as f32),
        content_rect,
    )
    .with_surface_rect(Rect::from_min_size(
        Vec2::ZERO,
        vec2(surface.x.max(1) as f32, surface.y.max(1) as f32),
    ))
}

pub(crate) use shrimply_preview_provider_nori::math::caption_preview_scale;
