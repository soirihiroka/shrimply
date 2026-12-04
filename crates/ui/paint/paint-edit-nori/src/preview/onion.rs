use super::*;

pub(super) fn draw_onion_skins(
    canvas: &PreviewCanvas,
    frames: &[Option<PaintOnionFrame>; 2],
    cache: &mut shrimply_paint_render::PaintCache,
    state: &PaintPreviewState,
) {
    for (frame, color) in [
        (
            state.onion_previous.then_some(&frames[0]),
            Color::<u8>::new(240, 71, 71, 148),
        ),
        (
            state.onion_next.then_some(&frames[1]),
            Color::<u8>::new(71, 143, 255, 148),
        ),
    ] {
        let Some(frame) = frame.and_then(Option::as_ref) else {
            continue;
        };
        let palette: Vec<_> = frame
            .palette
            .iter()
            .map(|entry| shrimply_paint_render::ResolvedPaintPaletteEntry {
                color,
                texture: entry.texture.clone(),
            })
            .collect();
        draw_preview_drawing(
            cache,
            canvas,
            &frame.drawing,
            frame.revision,
            PreviewPaintRenderer {
                mapping: frame.mapping,
                stroke_options: &frame.stroke_options,
                fill_options: frame.fill_options,
                path_offsets: &frame.path_offsets,
                shaky_paths: &frame.shaky_paths,
                canvas_operations: &frame.canvas_operations,
                opacity: frame.opacity,
                blend_mode: frame.blend_mode,
                palette: &palette,
            },
        );
    }
}
