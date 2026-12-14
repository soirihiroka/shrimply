use super::*;
use ebi_core::{Animation, Color, Element, Font, Fraction, Geometry, Unit, Vec2, math::to_f64};
use ebi_runtime::{Progress, State};

pub(super) const REFRESH_INTERVAL: Duration = Duration::from_millis(200);

pub(super) struct Feedback {
    pub generation: u64,
    pub canvas: CanvasSize,
    pub base: Option<Arc<Recording>>,
    pub error: Option<String>,
    pub failed: bool,
    pub preparing_scene: bool,
    pub phase: ebi_runtime::Phase,
    pub completed: Option<u64>,
    pub total: Option<u64>,
    pub resource: Option<String>,
    pub elapsed_tenths: u64,
    pub recorded_at: Instant,
    pub recording: Arc<Recording>,
}

pub(super) fn record(
    canvas: CanvasSize,
    progress: &Progress,
    error: Option<&str>,
    preparing_scene: bool,
    base: Option<Arc<Recording>>,
) -> Result<Arc<Recording>, String> {
    let (width, height) = (f64::from(canvas.width), f64::from(canvas.height));
    let overlay = base.is_some();
    let size = if overlay {
        (width.min(height) * 0.02).clamp(8., 18.)
    } else {
        (width.min(height) * 0.033).clamp(12., 32.)
    };
    let margin = if overlay { size * 0.5 } else { size };
    let font = Font::default();
    let text_size = Fraction::from(size);
    let failed = error.is_some() || (!preparing_scene && progress.state == State::Failed);
    let title = match (failed, overlay) {
        (true, true) => "Ebi reload failed — showing last valid animation",
        (true, false) => "Ebi could not load",
        (false, true) => "Reloading Ebi — showing last valid animation",
        (false, false) => "Preparing Ebi",
    };
    let mut lines = vec![title.to_owned()];
    if let Some(error) = error {
        lines.extend(error.lines().map(str::to_owned));
    } else if preparing_scene {
        lines.push("Preparing scene".into());
    } else {
        lines.push(progress.phase.label().into());
        if let Some(resource) = &progress.resource {
            lines.extend(resource.lines().map(str::to_owned));
        }
        if let (Some(done), Some(total)) = (progress.completed, progress.total) {
            lines.push(format!("{done} / {total} completed in this phase"));
        }
        let seconds = Fraction::new(progress.elapsed_micros, 1_000_000u64);
        lines.push(format!("Elapsed: {:.1}s", to_f64(seconds)?));
    }
    let line_height = size * 1.45;
    let max_height = if overlay { height * 0.25 } else { height };
    let available = ((max_height - margin * 2.) / line_height).floor().max(1.) as usize;
    if lines.len() > available {
        lines.truncate(available);
        if let Some(last) = lines.last_mut() {
            last.push_str(" …");
        }
    }
    let panel_height = (lines.len() as f64 * line_height + margin * 2.).min(max_height);
    let top = if overlay { height - panel_height } else { 0. };
    let mut animation = Animation::for_viewport(&Viewport {
        width: canvas.width,
        height: canvas.height,
        dpi: 72,
        ..Default::default()
    });
    animation.duration = 1.into();
    animation.background = Color::parse("transparent")?;
    let pt = |values| Vec2 {
        values,
        unit: Unit::Length,
    };
    let make = |id, geometry, values, color, layout| -> Result<Element, String> {
        Ok(Element {
            id,
            geometry: Arc::new(geometry),
            position: pt(values),
            rotation: 0.into(),
            scale: 1.into(),
            opacity: 1.into(),
            fill: Color::parse(color)?.into(),
            stroke: None,
            reveal: Default::default(),
            horizontal: Default::default(),
            layout,
        })
    };
    let rectangle = Geometry::Polygon {
        points: Arc::new(
            [[0., top], [width, top], [width, height], [0., height]]
                .map(pt)
                .to_vec(),
        ),
    };
    animation.add(
        make(
            "status_panel".into(),
            rectangle,
            [0., top * 0.5],
            "#222226",
            Default::default(),
        )?,
        0.into(),
    )?;
    let start = if overlay {
        top
    } else {
        (height - panel_height) * 0.5
    };
    for (index, line) in lines.iter().enumerate() {
        let mut layout = ebi_core::Layout::default();
        let (text, _) = ebi_data::font::geometry(
            &font,
            line.as_str().into(),
            text_size,
            ebi_core::text::NORMAL_FONT_WEIGHT.into(),
            false,
        )?;
        let Geometry::Text { bounds, .. } = &text else {
            unreachable!("font geometry returns text")
        };
        layout.text.resolved = Some(layout.text.recipe(false));
        let position = [
            margin - width / 2. + (bounds.min.values[0] + bounds.max.values[0]) * 0.5,
            start + margin + size + index as f64 * line_height - height / 2.
                + (bounds.min.values[1] + bounds.max.values[1]) * 0.5,
        ];
        let color = if index == 0 && failed {
            "red1"
        } else {
            "light1"
        };
        animation.add(
            make(
                format!("status_line_{index}"),
                text,
                position,
                color,
                layout,
            )?,
            0.into(),
        )?;
    }
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(animation)?;
    let recording =
        renderer.record(&scene, 0.into(), &Options::for_animation(scene.animation()))?;
    match base {
        Some(base) => Recording::overlay(base, recording).map(Arc::new),
        None => Ok(recording),
    }
}
