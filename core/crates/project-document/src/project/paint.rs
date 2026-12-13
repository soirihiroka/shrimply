use super::*;

pub(super) fn validate_item(item: &VisualItem) -> Result<(), String> {
    let VisualSource::Paint(paint) = &item.content else {
        return Ok(());
    };
    if paint.palette.is_empty() {
        return Err("paint palette must contain at least one color".into());
    }
    let drawings: Vec<_> = match &paint.drawing.base {
        TimelineBase::Const(drawing) => vec![drawing],
        TimelineBase::Keyframes(keyframes) => keyframes.iter().map(|kf| &kf.value).collect(),
    };
    for drawing in drawings {
        for stroke in &drawing.strokes {
            if !stroke.width_scale.is_finite() || stroke.width_scale < 0.0 {
                return Err("stroke width scale must be finite and nonnegative".into());
            }
            if stroke.color_index >= paint.palette.len() {
                return Err("stroke palette index is out of bounds".into());
            }
            for point in &stroke.points {
                if !point.position.is_finite() {
                    return Err("stroke point must be finite".into());
                }
                if point
                    .pressure
                    .is_some_and(|p| !p.is_finite() || !(0.0..=1.0).contains(&p))
                {
                    return Err("stroke pressure must be between 0 and 1".into());
                }
            }
        }
        for fill in &drawing.fills {
            if !fill.seed.is_finite() {
                return Err("fill seed must be finite".into());
            }
            if fill.color_index >= paint.palette.len() {
                return Err("fill palette index is out of bounds".into());
            }
            if fill
                .loops
                .iter()
                .any(|b| b.len() < 3 || b.iter().any(|p| !p.is_finite()))
            {
                return Err("fill boundaries must contain at least three finite points".into());
            }
        }
    }
    for (name, value) in [
        ("stroke width", &paint.stroke.width),
        ("stroke thinning", &paint.stroke.thinning),
        ("stroke smoothing", &paint.stroke.smoothing),
        ("stroke streamline", &paint.stroke.streamline),
        (
            "simplification tolerance",
            &paint.stroke.simplification_tolerance,
        ),
        (
            "maximum subdivision spacing",
            &paint.stroke.maximum_subdivision_spacing,
        ),
        ("fill closure tolerance", &paint.fill.closure_tolerance),
        ("start taper distance", &paint.stroke.start.taper_distance),
        ("end taper distance", &paint.stroke.end.taper_distance),
    ] {
        if !scalar_values_are(value, |v| v.is_finite() && v >= 0.0) {
            return Err(format!("{name} must be finite and nonnegative"));
        }
    }
    for texture in paint.palette.iter().filter_map(|e| e.texture.as_ref()) {
        if texture.image_path.as_os_str().is_empty() {
            return Err("texture image path must not be empty".into());
        }
        if !scalar_values_are(&texture.repeat_scale, |v| v.is_finite() && v > 0.0) {
            return Err("texture repeat scale must be finite and positive".into());
        }
        if !scalar_values_are(&texture.rotation_degrees, f32::is_finite) {
            return Err("texture rotation must be finite".into());
        }
    }
    Ok(())
}

fn scalar_values_are(value: &TimelineValue<f32>, predicate: impl Fn(f32) -> bool) -> bool {
    match &value.base {
        TimelineBase::Const(value) => predicate(*value),
        TimelineBase::Keyframes(keyframes) => {
            if keyframes.is_empty() {
                predicate(f32::default())
            } else {
                keyframes.iter().all(|kf| predicate(*kf.value()))
            }
        }
    }
}
