use panko::Vec2;
use shrimply_preview_provider_nori::{
    Color, Cursor, CursorUpdate, Modifiers, Paint, PointerButton, PointerEvent, PreviewBuilder,
    PreviewCanvas, PreviewContext, PreviewEditSink, PreviewFacetKey, PreviewItemGeometry,
    PreviewProvider, PreviewResponse, PreviewTarget, Rect, Stroke, draw_control_line,
    draw_control_rect, draw_keypoint, hit_keypoint, selection_color,
};

use super::super::{ShapeItem, ShapeKind};
use super::{
    DragPreview, apply_shadow_drag, dispatch_pointer, draw_shadow_control, edit_outcome, editable,
    screen_map, screen_to_local, set_scalar, shadow_offset, target_mut,
};

pub const CONTENT_FACET: PreviewFacetKey = PreviewFacetKey::new("shape.content");
pub const APPEARANCE_FACET: PreviewFacetKey = PreviewFacetKey::new("shape.appearance");

const MINIMUM_PERCENT: f32 = 5.0;
const MAXIMUM_PERCENT: f32 = 95.0;
const FULL_ELLIPSE_DEGREES: f32 = 360.0;
const GUIDE_WIDTH: f32 = 1.5;
const ELLIPSE_SEGMENTS: usize = 48;

pub fn provider(
    shape: &ShapeItem,
    target: PreviewTarget,
    geometry: PreviewItemGeometry,
    builder: &impl PreviewBuilder,
) -> Box<dyn PreviewProvider> {
    assert!(matches!(target.facet(), CONTENT_FACET | APPEARANCE_FACET));
    Box::new(ShapeHandler {
        target,
        geometry,
        controls: Controls::new(shape, geometry, builder),
        drag: None,
    })
}

#[derive(Clone, Copy)]
struct Controls {
    shape: ShapeKind,
    star_points: u32,
    star_inner_radius_percent: f32,
    star_inner_editable: bool,
    arrow_shaft_width_percent: f32,
    arrow_shaft_editable: bool,
    arrow_head_length_percent: f32,
    arrow_head_editable: bool,
    cross_arm_thickness_percent: f32,
    cross_arm_editable: bool,
    ellipse_inner_radius_percent: f32,
    ellipse_inner_editable: bool,
    ellipse_completion_degrees: f32,
    outline_width: f32,
    corner_radius: f32,
    corner_editable: bool,
    shadow_distance: f32,
    shadow_distance_editable: bool,
    shadow_direction_degrees: f32,
    shadow_direction_editable: bool,
    shadow_width: f32,
    shadow_blur: f32,
}

impl Controls {
    fn new(
        shape: &ShapeItem,
        geometry: PreviewItemGeometry,
        builder: &impl PreviewBuilder,
    ) -> Self {
        let pct = |v: &_| builder.resolve(v).clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT);
        let nonneg = |v: &_| builder.resolve(v).max(0.0);
        let size = geometry.bounds.size();
        Self {
            shape: builder.resolve(&shape.shape),
            star_points: builder.resolve(&shape.star_points).clamp(3, 32),
            star_inner_radius_percent: pct(&shape.star_inner_radius_percent),
            star_inner_editable: editable(&shape.star_inner_radius_percent),
            arrow_shaft_width_percent: pct(&shape.arrow_shaft_width_percent),
            arrow_shaft_editable: editable(&shape.arrow_shaft_width_percent),
            arrow_head_length_percent: pct(&shape.arrow_head_length_percent),
            arrow_head_editable: editable(&shape.arrow_head_length_percent),
            cross_arm_thickness_percent: pct(&shape.cross_arm_thickness_percent),
            cross_arm_editable: editable(&shape.cross_arm_thickness_percent),
            ellipse_inner_radius_percent: builder
                .resolve(&shape.ellipse_inner_radius_percent)
                .clamp(0.0, MAXIMUM_PERCENT),
            ellipse_inner_editable: editable(&shape.ellipse_inner_radius_percent),
            ellipse_completion_degrees: builder
                .resolve(&shape.ellipse_completion_degrees)
                .clamp(0.0, FULL_ELLIPSE_DEGREES),
            outline_width: nonneg(&shape.outline_width),
            corner_radius: nonneg(&shape.corner_radius).min(size.min_element().max(0.0) * 0.5),
            corner_editable: editable(&shape.corner_radius),
            shadow_distance: nonneg(&shape.shadow_distance),
            shadow_distance_editable: editable(&shape.shadow_distance),
            shadow_direction_degrees: builder.resolve(&shape.shadow_direction_degrees),
            shadow_direction_editable: editable(&shape.shadow_direction_degrees),
            shadow_width: nonneg(&shape.shadow_width),
            shadow_blur: nonneg(&shape.shadow_blur),
        }
    }
}

#[derive(Clone, Copy)]
enum Control {
    StarInnerRadius,
    ArrowShaftWidth,
    ArrowHeadLength,
    CrossArmThickness,
    EllipseInnerRadius,
    CornerRadius,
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

    fn shadow_offset(&self) -> Vec2 {
        shadow_offset(
            self.controls.shadow_direction_degrees,
            self.geometry.transform.rotation_degrees,
            self.controls.shadow_distance,
        )
    }

    fn hit(&self, point: Vec2, context: &dyn PreviewContext) -> Option<Control> {
        let hit = |local| hit_keypoint(point, self.local_to_screen(local, context));
        if self.target.facet() == CONTENT_FACET {
            return match self.controls.shape {
                ShapeKind::Star if self.controls.star_inner_editable => hit(self.center()
                    + Vec2::X
                        * self.size().min_element()
                        * 0.5
                        * self.controls.star_inner_radius_percent
                        / 100.0)
                .then_some(Control::StarInnerRadius),
                ShapeKind::Arrow => {
                    let head = Vec2::new(
                        self.origin().x
                            + self.size().x
                                * (1.0 - self.controls.arrow_head_length_percent / 100.0),
                        self.center().y,
                    );
                    let shaft = Vec2::new(
                        self.origin().x + self.size().x * 0.35,
                        self.center().y
                            - self.size().y * self.controls.arrow_shaft_width_percent / 200.0,
                    );
                    if self.controls.arrow_head_editable && hit(head) {
                        Some(Control::ArrowHeadLength)
                    } else {
                        (self.controls.arrow_shaft_editable && hit(shaft))
                            .then_some(Control::ArrowShaftWidth)
                    }
                }
                ShapeKind::Cross if self.controls.cross_arm_editable => hit(Vec2::new(
                    self.center().x
                        + self.size().x * self.controls.cross_arm_thickness_percent / 200.0,
                    self.center().y,
                ))
                .then_some(Control::CrossArmThickness),
                ShapeKind::Ellipse if self.controls.ellipse_inner_editable => self
                    .ellipse_inner_handle()
                    .is_some_and(hit)
                    .then_some(Control::EllipseInnerRadius),
                _ => None,
            };
        }
        let corner = Vec2::new(
            self.origin().x + self.controls.corner_radius,
            self.origin().y,
        );
        if self.controls.corner_editable && hit(corner) {
            return Some(Control::CornerRadius);
        }
        ((self.controls.shadow_distance_editable || self.controls.shadow_direction_editable)
            && hit(self.center() + self.shadow_offset()))
        .then_some(Control::Shadow)
    }

    fn ellipse_geometry(&self) -> Option<EllipseGeometry> {
        let ellipse = panko_geometry::ellipse_segment(
            self.size(),
            self.controls.ellipse_completion_degrees.max(f32::EPSILON),
        )?;
        Some(EllipseGeometry {
            center: self.origin() + ellipse.center,
            radius: ellipse.radius,
            start_radians: ellipse.start_radians,
            sweep_radians: ellipse.sweep_radians,
        })
    }

    fn ellipse_inner_handle(&self) -> Option<Vec2> {
        let ellipse = self.ellipse_geometry()?;
        let angle = ellipse.start_radians + ellipse.sweep_radians * 0.5;
        Some(
            ellipse.center
                + Vec2::new(angle.cos(), angle.sin())
                    * ellipse.radius
                    * (self.controls.ellipse_inner_radius_percent / 100.0),
        )
    }

    fn draw_content(&self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        let color = selection_color();
        let guide = Color::new(0.88, 0.88, 0.88, 0.6);
        match self.controls.shape {
            ShapeKind::Star => {
                let outer = self.size().min_element() * 0.5;
                let inner = outer * self.controls.star_inner_radius_percent / 100.0;
                self.draw_local_circle(painter, self.center(), outer, guide, context);
                self.draw_local_circle(painter, self.center(), inner, color, context);
                for index in 0..self.controls.star_points {
                    let angle = -core::f32::consts::FRAC_PI_2
                        + index as f32 * core::f32::consts::TAU / self.controls.star_points as f32;
                    self.draw_local_line(
                        painter,
                        self.center(),
                        self.center() + Vec2::from_angle(angle) * outer,
                        guide,
                        context,
                    );
                }
                draw_keypoint(
                    painter,
                    self.local_to_screen(self.center() + Vec2::X * inner, context),
                    color,
                );
            }
            ShapeKind::Arrow => {
                let head_x = self.origin().x
                    + self.size().x * (1.0 - self.controls.arrow_head_length_percent / 100.0);
                let half_shaft = self.size().y * self.controls.arrow_shaft_width_percent / 200.0;
                for y in [self.center().y - half_shaft, self.center().y + half_shaft] {
                    self.draw_local_line(
                        painter,
                        Vec2::new(self.origin().x, y),
                        Vec2::new(head_x, y),
                        guide,
                        context,
                    );
                }
                self.draw_local_line(
                    painter,
                    Vec2::new(head_x, self.origin().y),
                    Vec2::new(head_x, self.origin().y + self.size().y),
                    color,
                    context,
                );
                draw_keypoint(
                    painter,
                    self.local_to_screen(Vec2::new(head_x, self.center().y), context),
                    color,
                );
                draw_keypoint(
                    painter,
                    self.local_to_screen(
                        Vec2::new(self.origin().x + self.size().x * 0.35, self.center().y - half_shaft),
                        context,
                    ),
                    Color::new(1.0, 0.82, 0.24, 1.0),
                );
            }
            ShapeKind::Cross => {
                let half = self.size() * self.controls.cross_arm_thickness_percent / 200.0;
                for (start, end) in [
                    (Vec2::new(self.center().x - half.x, self.origin().y), Vec2::new(self.center().x - half.x, self.origin().y + self.size().y)),
                    (Vec2::new(self.center().x + half.x, self.origin().y), Vec2::new(self.center().x + half.x, self.origin().y + self.size().y)),
                    (Vec2::new(self.origin().x, self.center().y - half.y), Vec2::new(self.origin().x + self.size().x, self.center().y - half.y)),
                    (Vec2::new(self.origin().x, self.center().y + half.y), Vec2::new(self.origin().x + self.size().x, self.center().y + half.y)),
                ] {
                    self.draw_local_line(painter, start, end, guide, context);
                }
                draw_keypoint(
                    painter,
                    self.local_to_screen(Vec2::new(self.center().x + half.x, self.center().y), context),
                    color,
                );
            }
            ShapeKind::Ellipse => {
                if let Some(ellipse) = self.ellipse_geometry() {
                    let points = (0..=ELLIPSE_SEGMENTS)
                        .map(|index| {
                            let angle = ellipse.start_radians
                                + ellipse.sweep_radians * (index as f32 / ELLIPSE_SEGMENTS as f32);
                            self.local_to_screen(
                                ellipse.center + Vec2::new(angle.cos(), angle.sin()) * ellipse.radius,
                                context,
                            )
                        })
                        .collect::<Vec<_>>();
                    shrimply_preview_provider_nori::drawing::polyline(
                        painter,
                        &points,
                        ellipse.sweep_radians >= core::f32::consts::TAU - f32::EPSILON,
                        Paint::stroke(Stroke::new(guide, GUIDE_WIDTH)),
                    );
                    if let Some(handle) = self.ellipse_inner_handle() {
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
        let outline = Vec2::splat(self.controls.outline_width);
        draw_control_rect(
            painter,
            map,
            Rect {
                min: content_bounds.min - outline,
                max: content_bounds.max + outline,
            },
            selection_color(),
        );
        let corner_radius = self.controls.corner_radius;
        if corner_radius > 0.0 {
            self.draw_local_circle(
                painter,
                self.origin() + Vec2::splat(corner_radius),
                corner_radius,
                Color::new(1.0, 0.82, 0.24, 0.6),
                context,
            );
        }
        draw_keypoint(
            painter,
            self.local_to_screen(Vec2::new(self.origin().x + corner_radius, self.origin().y), context),
            Color::new(1.0, 0.82, 0.24, 1.0),
        );
        draw_shadow_control(
            painter,
            map,
            content_bounds,
            self.shadow_offset(),
            self.controls.shadow_width + self.controls.shadow_blur,
            Color::new(0.86, 0.31, 1.0, 0.43),
            true,
        );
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
        let ellipse = matches!(control, Control::EllipseInnerRadius)
            .then(|| self.ellipse_geometry())
            .flatten();
        let shape = target_mut::<ShapeItem>(edits, self.target);
        let update = |prop: &mut _, field: &mut f32, value: f32| {
            let changed = set_scalar(prop, time, value);
            *field = value;
            changed
        };
        let changed = match control {
            Control::StarInnerRadius => update(
                &mut shape.star_inner_radius_percent,
                &mut self.controls.star_inner_radius_percent,
                ((local - center).length() / (size.min_element() * 0.5).max(1.0) * 100.0)
                    .clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT),
            ),
            Control::ArrowShaftWidth => update(
                &mut shape.arrow_shaft_width_percent,
                &mut self.controls.arrow_shaft_width_percent,
                ((local.y - center.y).abs() / (size.y * 0.5).max(1.0) * 100.0)
                    .clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT),
            ),
            Control::ArrowHeadLength => update(
                &mut shape.arrow_head_length_percent,
                &mut self.controls.arrow_head_length_percent,
                ((1.0 - (local.x - origin.x) / size.x.max(1.0)) * 100.0)
                    .clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT),
            ),
            Control::CrossArmThickness => update(
                &mut shape.cross_arm_thickness_percent,
                &mut self.controls.cross_arm_thickness_percent,
                ((local.x - center.x).abs() / (size.x * 0.5).max(1.0) * 100.0)
                    .clamp(MINIMUM_PERCENT, MAXIMUM_PERCENT),
            ),
            Control::EllipseInnerRadius => {
                let Some(ellipse) = ellipse else {
                    return false;
                };
                let normalized = (local - ellipse.center) / ellipse.radius.max(Vec2::ONE);
                update(
                    &mut shape.ellipse_inner_radius_percent,
                    &mut self.controls.ellipse_inner_radius_percent,
                    (normalized.length() * 100.0).clamp(0.0, MAXIMUM_PERCENT),
                )
            }
            Control::CornerRadius => update(
                &mut shape.corner_radius,
                &mut self.controls.corner_radius,
                (local.x - origin.x).clamp(0.0, size.min_element() * 0.5),
            ),
            Control::Shadow => apply_shadow_drag(
                local - center,
                self.geometry.transform.rotation_degrees,
                self.controls.shadow_distance_editable,
                self.controls.shadow_direction_editable,
                &mut shape.shadow_distance,
                &mut shape.shadow_direction_degrees,
                &mut self.controls.shadow_distance,
                &mut self.controls.shadow_direction_degrees,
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
        PreviewResponse {
            handled: true,
            redraw: drag.changed,
            cursor: CursorUpdate::Clear,
            edit: edit_outcome(drag.changed, true),
        }
    }

    fn cancel(&mut self, edits: &mut dyn PreviewEditSink) -> PreviewResponse {
        let Some(drag) = self.drag.take() else {
            return PreviewResponse::IGNORED;
        };
        if drag.changed {
            *target_mut::<ShapeItem>(edits, self.target) = drag.snapshot;
            self.controls = drag.controls;
        }
        PreviewResponse {
            handled: true,
            redraw: drag.changed,
            cursor: CursorUpdate::Clear,
            edit: edit_outcome(drag.changed, false),
        }
    }
}

impl PreviewProvider for ShapeHandler {
    fn on_draw(&mut self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        if self.target.facet() == CONTENT_FACET {
            self.draw_content(painter, context);
        } else {
            self.draw_appearance(painter, context);
        }
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        dispatch_pointer(self, event, context, edits)
    }
}

#[derive(Clone, Copy)]
struct EllipseGeometry {
    center: Vec2,
    radius: Vec2,
    start_radians: f32,
    sweep_radians: f32,
}
