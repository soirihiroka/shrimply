use super::*;

pub(super) fn draw_onion_skins(
    canvas: &PreviewCanvas,
    frames: &[Option<PaintOnionFrame>; 2],
    cache: &mut shrimply_paint_render::PaintCache,
    state: &PaintPreviewState,
) {
    let mut palette = Vec::new();
    for (enabled, frame, color) in [
        (
            state.onion_previous,
            &frames[0],
            Color::<u8>::new(240, 71, 71, 148),
        ),
        (
            state.onion_next,
            &frames[1],
            Color::<u8>::new(71, 143, 255, 148),
        ),
    ] {
        let Some(frame) = enabled.then_some(frame).and_then(Option::as_ref) else {
            continue;
        };
        palette.clear();
        palette.extend(frame.layer.palette.iter().map(|entry| {
            shrimply_paint_render::ResolvedPaintPaletteEntry {
                color,
                texture: entry.texture.clone(),
            }
        }));
        draw_preview_drawing(
            cache,
            canvas,
            &frame.drawing,
            frame.revision,
            PreviewPaintRenderer {
                palette: &palette,
                ..frame.layer.renderer()
            },
        );
    }
}
