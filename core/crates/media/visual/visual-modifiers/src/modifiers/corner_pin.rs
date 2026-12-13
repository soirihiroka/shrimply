#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Cursor, PointerInput, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewProvider,
    PreviewTarget,
};
#[cfg(feature = "preview")]
use shrimply_property_model::Time;

#[cfg(feature = "preview")]
use super::preview::{self, DragController};

shrimply_property_model::define_modifier! {
    pub struct CornerPinModifier(
        "Corner Pin",
        ["perspective", "keystone", "four point", "4 point"]
    ) {
        number2 top_left = panko::Vec2::ZERO,
        number2 top_right = panko::Vec2::X,
        number2 bottom_right = panko::Vec2::ONE,
        number2 bottom_left = panko::Vec2::Y,
        number perspective = 0.0,
    }
}

#[cfg(feature = "preview")]
struct CornerPinPreview {
    map: panko::Mat3,
    size: panko::Vec2,
    corners: [panko::Vec2; 4],
    corner_editable: [bool; 4],
    perspective_editable: bool,
    perspective: f32,
}

#[derive(Clone, Copy)]
#[cfg(feature = "preview")]
enum CornerPinDrag {
    Corner(usize),
    Perspective {
        start: panko::Vec2,
        value: f32,
        radius: f32,
    },
}

#[cfg(feature = "preview")]
impl CornerPinModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        if !preview::is_target(target) {
            return None;
        }
        let (map, size) = preview::screen_map(target, builder)?;
        let fields = [
            &self.top_left,
            &self.top_right,
            &self.bottom_right,
            &self.bottom_left,
        ];
        preview::drag_preview(
            self,
            target,
            CornerPinPreview {
                map,
                size,
                corners: fields.map(|f| builder.resolve(f)),
                corner_editable: fields.map(preview::editable),
                perspective_editable: preview::editable(&self.perspective),
                perspective: builder.resolve(&self.perspective),
            },
        )
    }
}

#[cfg(feature = "preview")]
impl CornerPinPreview {
    fn local_corners(&self) -> [panko::Vec2; 4] {
        self.corners.map(|corner| corner * self.size)
    }

    fn center(&self) -> panko::Vec2 {
        self.local_corners().into_iter().sum::<panko::Vec2>() * 0.25
    }
}

#[cfg(feature = "preview")]
impl DragController<CornerPinModifier> for CornerPinPreview {
    type Drag = CornerPinDrag;

    fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let color = preview::selection_color();
        let points = self
            .local_corners()
            .map(|point| self.map.transform_point2(point));
        preview::draw_polyline(painter, &points, true, color);
        for point in points {
            preview::draw_handle(painter, point, color);
        }
        preview::draw_handle(painter, self.map.transform_point2(self.center()), color);
    }

    fn hit(
        &self,
        point: panko::Vec2,
        _context: &dyn PreviewContext,
    ) -> Option<(CornerPinDrag, Cursor)> {
        for (index, position) in self.local_corners().into_iter().enumerate() {
            if self.corner_editable[index]
                && preview::hit(point, self.map.transform_point2(position))
            {
                return Some((CornerPinDrag::Corner(index), Cursor::Move));
            }
        }
        let center = self.map.transform_point2(self.center());
        (self.perspective_editable && preview::hit(point, center)).then(|| {
            (
                CornerPinDrag::Perspective {
                    start: preview::inverse_point(self.map, point)
                        .expect("corner pin map is singular"),
                    value: self.perspective,
                    radius: self.size.min_element().max(1.0) * 0.45,
                },
                Cursor::ResizeHorizontal,
            )
        })
    }

    fn drag(
        &mut self,
        drag: CornerPinDrag,
        input: &PointerInput,
        modifier: &mut CornerPinModifier,
        time: Time,
    ) -> Option<bool> {
        match drag {
            CornerPinDrag::Corner(index) => {
                let value = preview::normalized_point(self.map, self.size, input.sample.position)?;
                let fields = [
                    &mut modifier.top_left,
                    &mut modifier.top_right,
                    &mut modifier.bottom_right,
                    &mut modifier.bottom_left,
                ];
                let changed = preview::set_vec2(fields[index], time, value);
                if changed {
                    self.corners[index] = value;
                }
                Some(changed)
            }
            CornerPinDrag::Perspective {
                start,
                value,
                radius,
            } => {
                let local = preview::inverse_point(self.map, input.sample.position)?;
                let value = (value + (local.x - start.x) / radius).clamp(0.0, 1.0);
                let changed = preview::set_scalar(&mut modifier.perspective, time, value);
                if changed {
                    self.perspective = value;
                }
                Some(changed)
            }
        }
    }
}
