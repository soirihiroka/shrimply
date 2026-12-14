use panko::Vec2;
use panko_geometry::EllipseSegment;
use shrimply_preview_provider_nori::{
    Color, Cursor, Modifiers, Paint, PointerButton, PreviewBuilder, PreviewCanvas, PreviewContext,
    PreviewEditSink, PreviewFacetKey, PreviewItemGeometry, PreviewProvider, PreviewResponse,
    PreviewTarget, Rect, Stroke, draw_control_line, draw_keypoint, hit_keypoint, selection_color,
};

use super::super::{ShapeItem, ShapeKind};
use super::{
    AppearanceControls, DragPreview, DragProvider, editable, finish_drag_response, screen_map,
    screen_to_local, set_value, target_mut,
};

pub const CONTENT_FACET: PreviewFacetKey = PreviewFacetKey::new("shape.content");
pub const APPEARANCE_FACET: PreviewFacetKey = PreviewFacetKey::new("shape.appearance");

const MINIMUM_PERCENT: f32 = 5.0;
const MAXIMUM_PERCENT: f32 = 95.0;
const FULL_ELLIPSE_DEGREES: f32 = 360.0;
const GUIDE_WIDTH: f32 = 1.5;
const ELLIPSE_SEGMENTS: usize = 48;
const ACCENT_YELLOW: Color = Color::new(1.0, 0.82, 0.24, 1.0);

pub fn provider(
    shape: &ShapeItem,
    target: PreviewTarget,
    geometry: PreviewItemGeometry,
    builder: &impl PreviewBuilder,
) -> Box<dyn PreviewProvider> {
    assert!(matches!(target.facet(), CONTENT_FACET | APPEARANCE_FACET));
    Box::new(DragProvider(ShapeHandler {
        target,
        geometry,
        controls: Controls::new(shape, geometry, builder),
        drag: None,
    }))
}

#[derive(Clone, Copy)]
struct ScalarControl {
    value: f32,
    editable: bool,
}

#[repr(usize)]
#[derive(Clone, Copy)]
enum ScalarParam {
    StarInner = 0,
    ArrowShaft = 1,
    ArrowHead = 2,
    CrossArm = 3,
    EllipseInner = 4,
    Corner = 5,
}

impl ScalarParam {
    fn field(self, shape: &ShapeItem) -> &crate::project::TimelineValue<f32> {
        match self {
            Self::StarInner => &shape.star_inner_radius_percent,
            Self::ArrowShaft => &shape.arrow_shaft_width_percent,
            Self::ArrowHead => &shape.arrow_head_length_percent,
            Self::CrossArm => &shape.cross_arm_thickness_percent,
            Self::EllipseInner => &shape.ellipse_inner_radius_percent,
            Self::Corner => &shape.corner_radius,
        }
    }

    fn field_mut(self, shape: &mut ShapeItem) -> &mut crate::project::TimelineValue<f32> {
        match self {
            Self::StarInner => &mut shape.star_inner_radius_percent,
            Self::ArrowShaft => &mut shape.arrow_shaft_width_percent,
            Self::ArrowHead => &mut shape.arrow_head_length_percent,
            Self::CrossArm => &mut shape.cross_arm_thickness_percent,
            Self::EllipseInner => &mut shape.ellipse_inner_radius_percent,
            Self::Corner => &mut shape.corner_radius,
        }
    }
}

#[derive(Clone, Copy)]
struct Controls {
    shape: ShapeKind,
    star_points: u32,
    scalars: [ScalarControl; 6],
    ellipse_completion_degrees: f32,
    appearance: AppearanceControls,
}

impl Controls {
    fn new(
        shape: &ShapeItem,
        geometry: PreviewItemGeometry,
        builder: &impl PreviewBuilder,
    ) -> Self {
        let max_corner = geometry.bounds.size().min_element().max(0.0) * 0.5;
        let specs = [
            (ScalarParam::StarInner, MINIMUM_PERCENT, MAXIMUM_PERCENT),
            (ScalarParam::ArrowShaft, MINIMUM_PERCENT, MAXIMUM_PERCENT),
            (ScalarParam::ArrowHead, MINIMUM_PERCENT, MAXIMUM_PERCENT),
            (ScalarParam::CrossArm, MINIMUM_PERCENT, MAXIMUM_PERCENT),
            (ScalarParam::EllipseInner, 0.0, MAXIMUM_PERCENT),
            (ScalarParam::Corner, 0.0, max_corner),
        ];
        Self {
            shape: builder.resolve(&shape.shape),
            star_points: builder.resolve(&shape.star_points).clamp(3, 32),
            scalars: specs.map(|(param, min, max)| {
                let prop = param.field(shape);
                ScalarControl {
                    value: builder.resolve(prop).clamp(min, max),
                    editable: editable(prop),
                }
            }),
            ellipse_completion_degrees: builder
                .resolve(&shape.ellipse_completion_degrees)
                .clamp(0.0, FULL_ELLIPSE_DEGREES),
            appearance: AppearanceControls::resolve(
                &shape.outline_width,
                &shape.shadow_distance,
                &shape.shadow_direction_degrees,
                &shape.shadow_width,
                &shape.shadow_blur,
                builder,
            ),
        }
    }

    fn get(&self, param: ScalarParam) -> f32 {
        self.scalars[param as usize].value
    }
}

#[derive(Clone, Copy)]
enum Control {
    Scalar(ScalarParam),
    Shadow,
}

struct DragState {
    control: Control,
    changed: bool,
    snapshot: ShapeItem,
    controls: Controls,
}

struct ShapeHandler {
    target: PreviewTarget,
    geometry: PreviewItemGeometry,
    controls: Controls,
    drag: Option<DragState>,
}

impl ShapeHandler {
    fn local_to_screen(&self, point: Vec2, context: &dyn PreviewContext) -> Vec2 {
        screen_map(self.geometry, context).transform_point2(point)
    }

    fn origin(&self) -> Vec2 {
        self.geometry.bounds.min
    }

    fn size(&self) -> Vec2 {
        self.geometry.bounds.size().max(Vec2::ONE)
    }

    fn center(&self) -> Vec2 {
        self.origin() + self.size() * 0.5
    }

    fn ellipse_geometry(&self) -> Option<EllipseSegment> {
        let mut ellipse = panko_geometry::ellipse_segment(
            self.size(),
            self.controls.ellipse_completion_degrees.max(f32::EPSILON),
        )?;
        ellipse.center += self.origin();
        Some(ellipse)
    }

    fn handle_pos(&self, control: Control) -> Option<Vec2> {
        let (origin, size, center) = (self.origin(), self.size(), self.center());
        match control {
            Control::Scalar(ScalarParam::StarInner) => Some(
                center
                    + Vec2::X
                        * size.min_element()
                        * 0.5
                        * self.controls.get(ScalarParam::StarInner)
                        / 100.0,
            ),
            Control::Scalar(ScalarParam::ArrowHead) => Some(Vec2::new(
                origin.x + size.x * (1.0 - self.controls.get(ScalarParam::ArrowHead) / 100.0),
                center.y,
            )),
            Control::Scalar(ScalarParam::ArrowShaft) => Some(Vec2::new(
                origin.x + size.x * 0.35,
                center.y - size.y * self.controls.get(ScalarParam::ArrowShaft) / 200.0,
            )),
            Control::Scalar(ScalarParam::CrossArm) => Some(Vec2::new(
                center.x + size.x * self.controls.get(ScalarParam::CrossArm) / 200.0,
                center.y,
            )),
            Control::Scalar(ScalarParam::EllipseInner) => {
                let ellipse = self.ellipse_geometry()?;
                let angle = ellipse.start_radians + ellipse.sweep_radians * 0.5;
                Some(
                    ellipse.center
                        + Vec2::from_angle(angle)
                            * ellipse.radius
                            * (self.controls.get(ScalarParam::EllipseInner) / 100.0),
                )
            }
            Control::Scalar(ScalarParam::Corner) => Some(Vec2::new(
                origin.x + self.controls.get(ScalarParam::Corner),
                origin.y,
            )),
            Control::Shadow => Some(
                center
                    + self
                        .controls
                        .appearance
                        .shadow_offset(self.geometry.transform.rotation_degrees),
            ),
        }
    }

    fn control_editable(&self, control: Control) -> bool {
        match control {
            Control::Scalar(param) => self.controls.scalars[param as usize].editable,
            Control::Shadow => self.controls.appearance.shadow_editable(),
        }
    }

    fn hit(&self, point: Vec2, context: &dyn PreviewContext) -> Option<Control> {
        let candidates: &[Control] = if self.target.facet() == CONTENT_FACET {
            match self.controls.shape {
                ShapeKind::Star => &[Control::Scalar(ScalarParam::StarInner)],
                ShapeKind::Arrow => &[
                    Control::Scalar(ScalarParam::ArrowHead),
                    Control::Scalar(ScalarParam::ArrowShaft),
                ],
                ShapeKind::Cross => &[Control::Scalar(ScalarParam::CrossArm)],
                ShapeKind::Ellipse => &[Control::Scalar(ScalarParam::EllipseInner)],
                _ => &[],
            }
        } else {
            &[Control::Scalar(ScalarParam::Corner), Control::Shadow]
        };
        candidates.iter().copied().find(|&control| {
            self.control_editable(control)
                && self
                    .handle_pos(control)
                    .is_some_and(|local| hit_keypoint(point, self.local_to_screen(local, context)))
        })
    }

    fn draw_content(&self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        let color = selection_color();
        let guide = Color::new(0.88, 0.88, 0.88, 0.6);
        let (origin, size, center) = (self.origin(), self.size(), self.center());
        match self.controls.shape {
            ShapeKind::Star => {
                let outer = size.min_element() * 0.5;
                let inner = outer * self.controls.get(ScalarParam::StarInner) / 100.0;
                self.draw_local_circle(painter, center, outer, guide, context);
                self.draw_local_circle(painter, center, inner, color, context);
                for index in 0..self.controls.star_points {
                    let angle = -core::f32::consts::FRAC_PI_2
                        + index as f32 * core::f32::consts::TAU / self.controls.star_points as f32;
                    self.draw_local_line(
                        painter,
                        center,
                        center + Vec2::from_angle(angle) * outer,
                        guide,
                        context,
                    );
                }
                self.draw_handle(
                    painter,
                    Control::Scalar(ScalarParam::StarInner),
                    color,
                    context,
                );
            }
            ShapeKind::Arrow => {
                let head_x = self
                    .handle_pos(Control::Scalar(ScalarParam::ArrowHead))
                    .unwrap()
                    .x;
                let half_shaft = size.y * self.controls.get(ScalarParam::ArrowShaft) / 200.0;
                for y in [center.y - half_shaft, center.y + half_shaft] {
                    self.draw_local_line(
                        painter,
                        Vec2::new(origin.x, y),
                        Vec2::new(head_x, y),
                        guide,
                        context,
                    );
                }
                self.draw_local_line(
                    painter,
                    Vec2::new(head_x, origin.y),
                    Vec2::new(head_x, origin.y + size.y),
                    color,
                    context,
                );
                self.draw_handle(
                    painter,
                    Control::Scalar(ScalarParam::ArrowHead),
                    color,
                    context,
                );
                self.draw_handle(
                    painter,
                    Control::Scalar(ScalarParam::ArrowShaft),
                    ACCENT_YELLOW,
                    context,
                );
            }
            ShapeKind::Cross => {
                let half = size * self.controls.get(ScalarParam::CrossArm) / 200.0;
                for x in [center.x - half.x, center.x + half.x] {
                    self.draw_local_line(
                        painter,
                        Vec2::new(x, origin.y),
                        Vec2::new(x, origin.y + size.y),
                        guide,
                        context,
                    );
                }
                for y in [center.y - half.y, center.y + half.y] {
                    self.draw_local_line(
                        painter,
                        Vec2::new(origin.x, y),
                        Vec2::new(origin.x + size.x, y),
                        guide,
                        context,
                    );
                }
                self.draw_handle(
                    painter,
                    Control::Scalar(ScalarParam::CrossArm),
                    color,
                    context,
                );
            }
            ShapeKind::Ellipse => {
                if let Some(ellipse) = self.ellipse_geometry() {
                    let points: Vec<_> = (0..=ELLIPSE_SEGMENTS)
                        .map(|index| {
                            let angle = ellipse.start_radians
                                + ellipse.sweep_radians * (index as f32 / ELLIPSE_SEGMENTS as f32);
                            self.local_to_screen(
                                ellipse.center + Vec2::from_angle(angle) * ellipse.radius,
                                context,
                            )
                        })
                        .collect();
                    shrimply_preview_provider_nori::drawing::polyline(
                        painter,
                        &points,
                        ellipse.sweep_radians >= core::f32::consts::TAU - f32::EPSILON,
                        Paint::stroke(Stroke::new(guide, GUIDE_WIDTH)),
                    );
                    if let Some(handle) =
                        self.handle_pos(Control::Scalar(ScalarParam::EllipseInner))
                    {
                        self.draw_local_line(painter, ellipse.center, handle, guide, context);
                        draw_keypoint(painter, self.local_to_screen(handle, context), color);
                    }
                }
            }
            _ => {}
        }
    }

    fn draw_appearance(&self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        let map = screen_map(self.geometry, context);
        let content_bounds = Rect::from_min_size(self.origin(), self.size());
        self.controls.appearance.draw(
            painter,
            map,
            content_bounds,
            self.geometry.transform.rotation_degrees,
            Color::new(0.86, 0.31, 1.0, 0.43),
            true,
        );
        let corner_radius = self.controls.get(ScalarParam::Corner);
        if corner_radius > 0.0 {
            self.draw_local_circle(
                painter,
                self.origin() + Vec2::splat(corner_radius),
                corner_radius,
                ACCENT_YELLOW.with_alpha(0.6),
                context,
            );
        }
        self.draw_handle(
            painter,
            Control::Scalar(ScalarParam::Corner),
            ACCENT_YELLOW,
            context,
        );
    }

    fn draw_handle(
        &self,
        painter: &PreviewCanvas,
        control: Control,
        color: Color,
        context: &dyn PreviewContext,
    ) {
        if let Some(pos) = self.handle_pos(control) {
            draw_keypoint(painter, self.local_to_screen(pos, context), color);
        }
    }

    fn draw_local_line(
        &self,
        painter: &PreviewCanvas,
        start: Vec2,
        end: Vec2,
        color: Color,
        context: &dyn PreviewContext,
    ) {
        draw_control_line(
            painter,
            self.local_to_screen(start, context),
            self.local_to_screen(end, context),
            color,
        );
    }

    fn draw_local_circle(
        &self,
        painter: &PreviewCanvas,
        center: Vec2,
        radius: f32,
        color: Color,
        context: &dyn PreviewContext,
    ) {
        let edge = self.local_to_screen(center + Vec2::X * radius, context);
        let center = self.local_to_screen(center, context);
        shrimply_preview_provider_nori::drawing::circle(
            painter,
            center,
            center.distance(edge),
            Paint::stroke(Stroke::new(color, GUIDE_WIDTH)),
        );
    }
}

impl DragPreview for ShapeHandler {
    fn draw(&mut self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        if self.target.facet() == CONTENT_FACET {
            self.draw_content(painter, context);
        } else {
            self.draw_appearance(painter, context);
        }
    }

    fn hover(
        &mut self,
        point: Vec2,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
    ) -> (Option<Cursor>, bool) {
        (self.hit(point, context).map(|_| Cursor::Grab), false)
    }

    fn begin(
        &mut self,
        point: Vec2,
        _button: PointerButton,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> Option<(Cursor, bool)> {
        let control = self.hit(point, context)?;
        let snapshot = target_mut::<ShapeItem>(edits, self.target).clone();
        self.drag = Some(DragState {
            control,
            changed: false,
            snapshot,
            controls: self.controls,
        });
        Some((Cursor::Grabbing, false))
    }

    fn drag(
        &mut self,
        point: Vec2,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let Some(control) = self.drag.as_ref().map(|drag| drag.control) else {
            return false;
        };
        let Some(local) = screen_to_local(self.geometry, context, point) else {
            return false;
        };
        let time = edits.keyframe_time();
        let (origin, size, center) = (self.origin(), self.size(), self.center());
        let ellipse = matches!(control, Control::Scalar(ScalarParam::EllipseInner))
            .then(|| self.ellipse_geometry())
            .flatten();
        let shape = target_mut::<ShapeItem>(edits, self.target);
        let changed = match control {
            Control::Scalar(param) => {
                let value = match param {
                    ScalarParam::StarInner => {
                        ((local - center).length() / (size.min_element() * 0.5).max(1.0) * 100.0)
                            .clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT)
                    }
                    ScalarParam::ArrowShaft => {
                        ((local.y - center.y).abs() / (size.y * 0.5).max(1.0) * 100.0)
                            .clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT)
                    }
                    ScalarParam::ArrowHead => ((1.0 - (local.x - origin.x) / size.x.max(1.0))
                        * 100.0)
                        .clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT),
                    ScalarParam::CrossArm => ((local.x - center.x).abs() / (size.x * 0.5).max(1.0)
                        * 100.0)
                        .clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT),
                    ScalarParam::EllipseInner => {
                        let Some(ellipse) = ellipse else {
                            return false;
                        };
                        (((local - ellipse.center) / ellipse.radius.max(Vec2::ONE)).length()
                            * 100.0)
                            .clamp(0.0, MAXIMUM_PERCENT)
                    }
                    ScalarParam::Corner => {
                        (local.x - origin.x).clamp(0.0, size.min_element() * 0.5)
                    }
                };
                self.controls.scalars[param as usize].value = value;
                set_value(param.field_mut(shape), time, value)
            }
            Control::Shadow => self.controls.appearance.drag_shadow(
                local - center,
                self.geometry.transform.rotation_degrees,
                &mut shape.shadow_distance,
                &mut shape.shadow_direction_degrees,
                time,
                true,
            ),
        };
        if changed {
            self.drag.as_mut().expect("shape drag disappeared").changed = true;
        }
        changed
    }

    fn end(&mut self, _point: Vec2, _context: &dyn PreviewContext) -> PreviewResponse {
        let Some(drag) = self.drag.take() else {
            return PreviewResponse::IGNORED;
        };
        finish_drag_response(drag.changed, true, drag.changed)
    }

    fn cancel(&mut self, edits: &mut dyn PreviewEditSink) -> PreviewResponse {
        let Some(drag) = self.drag.take() else {
            return PreviewResponse::IGNORED;
        };
        if drag.changed {
            *target_mut::<ShapeItem>(edits, self.target) = drag.snapshot;
            self.controls = drag.controls;
        }
        finish_drag_response(drag.changed, false, drag.changed)
    }
}
