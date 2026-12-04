use lyon_path::{Event, Path};
use panko::Vec2;
use panko_geometry::{MorphContour, MorphFillType, MorphPath};

pub fn morph_path(path: &Path, fill_type: MorphFillType) -> MorphPath {
    let to = |point: lyon_path::math::Point| Vec2::new(point.x, point.y);
    let line = |from: Vec2, to: Vec2| [from, from.lerp(to, 1. / 3.), from.lerp(to, 2. / 3.), to];
    let mut result = MorphPath {
        fill_type,
        ..Default::default()
    };
    let mut curves = Vec::new();
    for segment in path.iter() {
        match segment {
            Event::Begin { .. } => {}
            Event::Line { from, to: end } => curves.push(line(to(from), to(end))),
            Event::Quadratic {
                from,
                ctrl,
                to: end,
            } => {
                let (from, control, end) = (to(from), to(ctrl), to(end));
                curves.push([
                    from,
                    from + (control - from) * (2. / 3.),
                    end + (control - end) * (2. / 3.),
                    end,
                ]);
            }
            Event::Cubic {
                from,
                ctrl1,
                ctrl2,
                to: end,
            } => {
                curves.push([to(from), to(ctrl1), to(ctrl2), to(end)]);
            }
            Event::End { last, first, close } => {
                if close && to(last).distance_squared(to(first)) > f32::EPSILON {
                    curves.push(line(to(last), to(first)));
                }
                if !curves.is_empty() {
                    result.contours.push(MorphContour {
                        curves: std::mem::take(&mut curves),
                        closed: close,
                    });
                }
            }
        }
    }
    result
}
