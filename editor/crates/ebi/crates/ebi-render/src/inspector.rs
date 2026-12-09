//! Portable selection-independent text layer for the value inspector.
use ebi_core::{Font, math};
use ika::{draw, gpu::canvas::Canvas};
use panko::{Color, Vec2};

pub struct TextRun {
    pub text: String,
    /// Left edge and vertical center in device pixels.
    pub position: [f32; 2],
    pub size: f32,
    pub color: [u8; 4],
}

pub(crate) fn draw_text(canvas: &Canvas, runs: &[TextRun]) -> Result<Vec<u32>, String> {
    let font = Font::family("monospace", "sans-serif")?;
    let mut painted = Vec::with_capacity(runs.len());
    for (index, run) in runs.iter().enumerate() {
        let size = math::from_f64(f64::from(run.size))?;
        let Ok(shape) = ebi_data::font::cached_shape(&font, &run.text, size, false, false) else {
            continue;
        };
        if shape.missing_glyphs != 0 || shape.color_glyphs {
            continue;
        }
        let [left, center] = run.position;
        let bounds = shape.bounds;
        let baseline = center - ((bounds[1] + bounds[3]) / 2.) as f32;
        canvas.save();
        canvas.translate(Vec2::new(left, baseline));
        canvas.fill(
            &draw::outline(&shape.outline),
            Color::from(Color::<u8>::from(run.color)),
            draw::FillRule::NonZero,
        );
        canvas.restore();
        painted.push(index as u32);
    }
    Ok(painted)
}
