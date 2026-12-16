use panko::{Mat3, Vec2};
use panko_geometry::snap::{
    rect_axis_feature, resolve_axis_snap, solve_parameter_correction, transformed_rect,
};
use shrimply_preview_provider_nori::{
    AxisFeatures, AxisGap, AxisSnapKind, BoundsHandle, Color, Cursor, CursorUpdate, Modifiers,
    PointerDrag, PointerInput, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewEditSink,
    PreviewItemGeometry, PreviewProvider, PreviewTarget, PreviewViewport, Rect, SnapAxis,
    SnapResult, TransformHandle, bounds_handle_position, draw_anchor, draw_bounds_handles,
    draw_control_line, draw_control_rect, draw_rotation_handle, hit_bounds_handle, hit_keypoint,
    math::{MIN_SCALE, resize_scale, uniform_factor},
    rotation_handle_segment, selection_color,
};

use super::super::{ResolvedTransform, VisualItem, VisualSource};
use super::{
    DragPreview, DragProvider, angle_delta_degrees, decorated_bounds, editable, inverse_point,
    screen_map, set_value, shadow_offset, target_mut,
};

pub const FACET: shrimply_preview_provider_nori::PreviewFacetKey =
    shrimply_preview_provider_nori::PreviewFacetKey::new("visual-item.transform");

const ROTATION_SNAP_STEP_DEGREES: f32 = 15.0;
const DIRECT_RESIZE_SNAP_PASSES: usize = 4;
const SNAP_MARK_CAP_HALF_LENGTH: f32 = 4.0;
const SNAP_SOLVER_STEP: f32 = 0.001;
const SNAP_RESIDUAL_TOLERANCE: f32 = 0.001;

pub fn geometry(item: &VisualItem, builder: &impl PreviewBuilder) -> Option<PreviewItemGeometry> {
    let transform = builder.resolve_transform(&item.transform);
    let rotation_degrees = transform.rotation_degrees;
    let source_bounds = builder.source_bounds(item.id);
    let source_size = match &item.content {
        VisualSource::Shape(shape) => builder.resolve(&shape.size).max(Vec2::ONE),
        VisualSource::Text(text) => source_bounds
            .map(Rect::size)
            .unwrap_or_else(|| super::text::size(text, builder)),
        _ => source_bounds?.size(),
    };
    let (bounds, decoration_size, anchor_offset) = match &item.content {
        VisualSource::Text(text) => {
            super::text::bounds(text, source_size, rotation_degrees, builder)
        }
        VisualSource::Shape(shape) => {
            let offset = shadow_offset(
                builder.resolve(&shape.shadow_direction_degrees),
                rotation_degrees,
                builder.resolve(&shape.shadow_distance),
            );
            let content = Rect::from_min_size(Vec2::ZERO, source_size);
            let bounds = decorated_bounds(
                content,
                builder.resolve(&shape.outline_width),
                offset,
                builder.resolve(&shape.shadow_width),
                builder.resolve(&shape.shadow_blur),
                Vec2::ZERO,
            );
            (bounds, bounds.size() - content.size(), Vec2::ZERO)
        }
        _ => (source_bounds?, Vec2::ZERO, Vec2::ZERO),
    };
    Some(PreviewItemGeometry {
        source_size,
        bounds,
        decoration_size,
        anchor_offset,
        transform,
        local_to_canvas: transform.matrix(),
    })
}

pub fn provider(
    item: &VisualItem,
    target: PreviewTarget,
    geometry: PreviewItemGeometry,
    builder: &impl PreviewBuilder,
) -> Box<dyn PreviewProvider> {
    let resize = match &item.content {
        VisualSource::Text(text) => ResizeTarget::Text {
            font_size: builder.resolve(&text.font_size).max(1.0),
            editable: editable(&text.font_size),
        },
        VisualSource::Shape(shape) => ResizeTarget::Shape {
            editable: editable(&shape.size),
        },
        _ => ResizeTarget::Transform,
    };
    Box::new(DragProvider::new(
        target,
        TransformHandler {
            geometry,
            resize,
            position_editable: editable(&item.transform.position),
            anchor_editable: editable(&item.transform.anchor),
            scale_editable: editable(&item.transform.scale),
            rotation_editable: editable(&item.transform.rotation_degrees),
            snap_feedback: SnapResult::default(),
        },
    ))
}

#[derive(Clone, Copy)]
enum ResizeTarget {
    Transform,
    Text { font_size: f32, editable: bool },
    Shape { editable: bool },
}

struct TransformHandler {
    geometry: PreviewItemGeometry,
    resize: ResizeTarget,
    position_editable: bool,
    anchor_editable: bool,
    scale_editable: bool,
    rotation_editable: bool,
    snap_feedback: SnapResult,
}

impl TransformHandler {
    fn rotation_segment(&self, context: &dyn PreviewContext) -> (Vec2, Vec2) {
        rotation_handle_segment(
            screen_map(self.geometry, context),
            self.geometry.bounds,
            context.viewport().surface_rect,
        )
    }

    fn anchor(&self, context: &dyn PreviewContext) -> Vec2 {
        context
            .viewport()
            .canvas_point_to_screen(self.geometry.transform.position)
    }

    fn resize_editable(&self, control: bool) -> bool {
        if !self.position_editable {
            return false;
        }
        if control {
            return self.scale_editable;
        }
        match self.resize {
            ResizeTarget::Transform => self.scale_editable,
            ResizeTarget::Text { editable, .. } | ResizeTarget::Shape { editable } => {
                editable && self.anchor_editable
            }
        }
    }
}

impl DragPreview for TransformHandler {
    type Target = VisualItem;
    type Drag = (TransformHandle, PreviewItemGeometry);

    fn draw(
        &mut self,
        painter: &PreviewCanvas,
        context: &dyn PreviewContext,
        _drag: Option<&Self::Drag>,
    ) {
        let color = selection_color();
        let viewport = context.viewport();
        for (axis, snap) in [
            (SnapAxis::Horizontal, self.snap_feedback.x),
            (SnapAxis::Vertical, self.snap_feedback.y),
        ] {
            let Some(snap) = snap else { continue };
            match snap.kind {
                AxisSnapKind::Align => {
                    draw_snap_axis_line(painter, viewport, axis, snap.target, color)
                }
                AxisSnapKind::EqualGap {
                    first,
                    second,
                    cross,
                } => {
                    draw_snap_gap(painter, viewport, axis, first, cross, color);
                    draw_snap_gap(painter, viewport, axis, second, cross, color);
                }
                AxisSnapKind::Mirror {
                    center,
                    peer,
                    cross,
                } => {
                    draw_snap_axis_line(painter, viewport, axis, center, color);
                    draw_snap_gap(
                        painter,
                        viewport,
                        axis,
                        AxisGap {
                            start: peer,
                            end: center,
                        },
                        cross,
                        color,
                    );
                    draw_snap_gap(
                        painter,
                        viewport,
                        axis,
                        AxisGap {
                            start: center,
                            end: snap.target,
                        },
                        cross,
                        color,
                    );
                }
            }
        }
        let map = screen_map(self.geometry, context);
        let rotation = self
            .rotation_editable
            .then(|| self.rotation_segment(context));
        draw_control_rect(painter, map, self.geometry.bounds, color);
        if let Some((stem, knob)) = rotation {
            draw_control_line(painter, stem, knob, color);
        }
        if self.resize_editable(false) || self.resize_editable(true) {
            draw_bounds_handles(painter, map, self.geometry.bounds, color);
        }
        if let Some((_, knob)) = rotation {
            draw_rotation_handle(painter, knob);
        }
        draw_anchor(painter, self.anchor(context));
    }

    fn hit(
        &self,
        input: PointerInput,
        context: &dyn PreviewContext,
    ) -> Option<(Self::Drag, Cursor)> {
        let point = input.sample.position;
        let map = screen_map(self.geometry, context);
        if self.position_editable
            && self.anchor_editable
            && hit_keypoint(point, self.anchor(context))
        {
            return Some(((TransformHandle::Anchor, self.geometry), Cursor::Grab));
        }
        if self.rotation_editable && hit_keypoint(point, self.rotation_segment(context).1) {
            return Some(((TransformHandle::Rotate, self.geometry), Cursor::Grab));
        }
        if self.resize_editable(input.modifiers.ctrl)
            && let Some(handle) = hit_bounds_handle(point, map, self.geometry.bounds)
        {
            return Some((
                (TransformHandle::Resize(handle), self.geometry),
                transformed_resize_cursor(handle, map),
            ));
        }
        if self.position_editable
            && inverse_point(map, point).is_some_and(|local| self.geometry.bounds.contains(local))
        {
            Some(((TransformHandle::Move, self.geometry), Cursor::Move))
        } else {
            None
        }
    }

    fn drag(
        &mut self,
        drag: &PointerDrag<Self::Drag>,
        modifiers: Modifiers,
        context: &dyn PreviewContext,
        target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let (kind, start) = drag.state;
        let point = drag.position;
        let viewport = context.viewport();
        let mut current_canvas = viewport.screen_point_to_canvas(point);
        let mut next = start.transform;
        let mut geometry = start;
        let mut direct_resize = None;
        self.snap_feedback = SnapResult::default();
        let snapping = context.snapping().filter(|_| !modifiers.ctrl);
        match kind {
            TransformHandle::Move => {
                next.position += current_canvas - viewport.screen_point_to_canvas(drag.origin);
                if let Some(snapping) = snapping {
                    let snap = snapping.snap_geometry(next.matrix(), start.bounds);
                    next.position += snap.delta;
                    self.snap_feedback = snap;
                }
            }
            TransformHandle::Anchor => {
                if let Some(snapping) = snapping {
                    let snap = snapping.snap_point_to_geometry(current_canvas, self.geometry);
                    current_canvas += snap.delta;
                    self.snap_feedback = snap;
                }
                let Some(inv) = panko_geometry::try_inverse(start.transform.matrix()) else {
                    return false;
                };
                next.position = current_canvas;
                next.anchor += inv.transform_vector2(current_canvas - start.transform.position);
            }
            TransformHandle::Rotate => {
                let anchor = viewport.canvas_point_to_screen(start.transform.position);
                next.rotation_degrees += angle_delta_degrees(anchor, drag.origin, point);
                if let Some(snapping) = snapping {
                    let radius_px = (point - anchor).length();
                    if let Some(rotation) = snapping.snap_angle(
                        next.rotation_degrees,
                        radius_px,
                        ROTATION_SNAP_STEP_DEGREES,
                    ) {
                        next.rotation_degrees = rotation;
                    }
                }
            }
            TransformHandle::Resize(handle) => {
                let (x, y) = handle.axes();
                let axes = Vec2::new(f32::from(x), f32::from(y));
                let fixed_local = if drag.modifiers.alt {
                    start.bounds.center()
                } else {
                    bounds_handle_position(handle.opposite(), start.bounds)
                };
                let handle_local = bounds_handle_position(handle, start.bounds);
                let fixed_canvas = start.transform.matrix().transform_point2(fixed_local);
                let proposed = resize_scale(
                    start.transform,
                    axes,
                    handle_local - fixed_local,
                    current_canvas - fixed_canvas,
                );
                let factor = uniform_factor(start.transform.scale, proposed, axes);
                if drag.modifiers.ctrl || matches!(self.resize, ResizeTarget::Transform) {
                    let scale = if drag.modifiers.ctrl {
                        proposed
                    } else {
                        start.transform.scale * factor
                    };
                    set_resize_transform(&mut next, scale, fixed_local, fixed_canvas);
                    if let Some(snapping) = snapping {
                        let scale = next.scale;
                        let rect = transformed_rect(next.matrix(), start.bounds);
                        let (x_features, y_features) = if drag.modifiers.ctrl {
                            let mut probes = [None; 2];
                            for index in 0..2 {
                                if axes[index] == 0.0 {
                                    continue;
                                }
                                let mut probe_scale = scale;
                                probe_scale[index] +=
                                    scale[index].abs().max(1.0) * SNAP_SOLVER_STEP;
                                let mut probe = next;
                                set_resize_transform(
                                    &mut probe,
                                    probe_scale,
                                    fixed_local,
                                    fixed_canvas,
                                );
                                probes[index] =
                                    Some(transformed_rect(probe.matrix(), start.bounds));
                            }
                            moving_rect_features(rect, probes)
                        } else {
                            rect_features_away_from_point(rect, fixed_canvas)
                        };
                        let constraints =
                            snapping.snap_rect_with_features(rect, x_features, y_features);
                        if constraints.x.is_some() || constraints.y.is_some() {
                            let anchor = ResizeAnchor {
                                fixed_local,
                                fixed_canvas,
                                bounds: start.bounds,
                            };
                            let mode = if drag.modifiers.ctrl {
                                ScaleSnapMode::Free { scale, axes }
                            } else {
                                ScaleSnapMode::Uniform {
                                    start_scale: start.transform.scale,
                                    factor,
                                }
                            };
                            let (solved_scale, solved_snap) =
                                solve_scale_snap(next, mode, anchor, constraints);
                            set_resize_transform(
                                &mut next,
                                solved_scale,
                                fixed_local,
                                fixed_canvas,
                            );
                            self.snap_feedback = resolved_snap(
                                solved_snap,
                                transformed_rect(next.matrix(), start.bounds),
                            );
                        }
                    }
                } else {
                    direct_resize = Some((handle, fixed_canvas, factor));
                }
            }
        }

        let time = edits.keyframe_time();
        let mut changed = false;
        if let Some((handle, fixed_canvas, mut factor)) = direct_resize {
            let mut constraints = None;
            let mut previous_sample = None;
            for snap_pass in 0..DIRECT_RESIZE_SNAP_PASSES {
                let item = target_mut::<VisualItem>(edits, target);
                changed |= match (self.resize, &mut item.content) {
                    (ResizeTarget::Text { font_size, .. }, VisualSource::Text(text)) => {
                        set_value(&mut text.font_size, time, (font_size * factor).max(1.0))
                    }
                    (ResizeTarget::Shape { .. }, VisualSource::Shape(shape)) => set_value(
                        &mut shape.size,
                        time,
                        (start.source_size * factor).max(Vec2::ONE),
                    ),
                    _ => unreachable!(),
                };
                geometry = edits
                    .updated_geometry(target)
                    .expect("resized visual item has no 2D geometry");
                next.anchor = (start.transform.anchor - start.anchor_offset) / start.source_size
                    * geometry.source_size
                    + geometry.anchor_offset;
                let next_fixed = if drag.modifiers.alt {
                    geometry.bounds.center()
                } else {
                    bounds_handle_position(handle.opposite(), geometry.bounds)
                };
                next.position =
                    fixed_canvas - next.matrix().transform_vector2(next_fixed - next.anchor);
                let Some(snapping) = snapping else {
                    break;
                };
                let rect = transformed_rect(next.matrix(), geometry.bounds);
                let (x_features, y_features) = rect_features_away_from_point(rect, fixed_canvas);
                let mut selected = *constraints.get_or_insert_with(|| {
                    snapping.snap_rect_with_features(rect, x_features, y_features)
                });
                if selected.x.is_none() && selected.y.is_none() {
                    break;
                }
                let sources = snap_sources(selected, rect);
                let residual = snap_residual(selected, sources);
                if residual.x.abs() <= SNAP_RESIDUAL_TOLERANCE
                    && residual.y.abs() <= SNAP_RESIDUAL_TOLERANCE
                {
                    self.snap_feedback = resolved_snap(selected, rect);
                    break;
                }
                let derivative = previous_sample
                    .filter(|(prev, _): &(f32, Vec2)| (factor - prev).abs() > f32::EPSILON)
                    .map(|(prev, prev_sources)| (sources - prev_sources) / (factor - prev))
                    .unwrap_or_else(|| {
                        Vec2::new(
                            selected
                                .x
                                .map_or(0.0, |_| (sources.x - fixed_canvas.x) / factor),
                            selected
                                .y
                                .map_or(0.0, |_| (sources.y - fixed_canvas.y) / factor),
                        )
                    });
                let step = scalar_snap_step(&mut selected, derivative, residual);
                constraints = Some(selected);
                self.snap_feedback = resolved_snap(selected, rect);
                if snap_pass + 1 == DIRECT_RESIZE_SNAP_PASSES {
                    break;
                }
                let Some(delta) = step else {
                    self.snap_feedback = SnapResult::default();
                    break;
                };
                previous_sample = Some((factor, sources));
                let corrected = factor + delta;
                if !corrected.is_finite() {
                    break;
                }
                factor = corrected.max(MIN_SCALE);
            }
        }
        let current = self.geometry.transform;
        let transform = &mut target_mut::<VisualItem>(edits, target).transform;
        if next.position != current.position {
            changed |= set_value(&mut transform.position, time, next.position);
        }
        if next.anchor != current.anchor {
            changed |= set_value(&mut transform.anchor, time, next.anchor);
        }
        if next.scale != current.scale {
            changed |= set_value(&mut transform.scale, time, next.scale);
        }
        if next.rotation_degrees != current.rotation_degrees {
            changed |= set_value(&mut transform.rotation_degrees, time, next.rotation_degrees);
        }
        if changed {
            self.geometry = PreviewItemGeometry {
                transform: next,
                local_to_canvas: next.matrix(),
                ..geometry
            };
        }
        changed
    }

    fn finish(
        &mut self,
        (_, geometry): Self::Drag,
        end: Option<Vec2>,
        _context: &dyn PreviewContext,
    ) -> CursorUpdate {
        if end.is_none() {
            self.geometry = geometry;
        }
        self.snap_feedback = SnapResult::default();
        CursorUpdate::Clear
    }
}

fn diff_axis_features(a: [f32; 3], b: [f32; 3]) -> AxisFeatures {
    let tol = a.into_iter().chain(b).map(f32::abs).fold(1.0, f32::max) * f32::EPSILON * 64.0;
    let mut features = AxisFeatures::NONE;
    for (i, f) in [
        (0, AxisFeatures::MINIMUM),
        (1, AxisFeatures::CENTER),
        (2, AxisFeatures::MAXIMUM),
    ] {
        if (a[i] - b[i]).abs() > tol {
            features = features | f;
        }
    }
    features
}

fn rect_features_away_from_point(rect: Rect, fixed: Vec2) -> (AxisFeatures, AxisFeatures) {
    (
        diff_axis_features(SnapAxis::Horizontal.values(rect), [fixed.x; 3]),
        diff_axis_features(SnapAxis::Vertical.values(rect), [fixed.y; 3]),
    )
}

fn moving_rect_features(current: Rect, probes: [Option<Rect>; 2]) -> (AxisFeatures, AxisFeatures) {
    let moving = |axis: SnapAxis| {
        let values = axis.values(current);
        probes
            .into_iter()
            .flatten()
            .fold(AxisFeatures::NONE, |features, probe| {
                features | diff_axis_features(values, axis.values(probe))
            })
    };
    (moving(SnapAxis::Horizontal), moving(SnapAxis::Vertical))
}

fn set_resize_transform(
    transform: &mut ResolvedTransform,
    scale: Vec2,
    fixed_local: Vec2,
    fixed_canvas: Vec2,
) {
    transform.scale = scale.max(Vec2::splat(MIN_SCALE));
    transform.position = fixed_canvas
        - transform
            .matrix()
            .transform_vector2(fixed_local - transform.anchor);
}

fn mask_axis_vec(constraints: SnapResult, value: &mut Vec2) {
    if constraints.x.is_none() {
        value.x = 0.0;
    }
    if constraints.y.is_none() {
        value.y = 0.0;
    }
}

fn scalar_snap_step(
    constraints: &mut SnapResult,
    mut derivative: Vec2,
    mut residual: Vec2,
) -> Option<f32> {
    *constraints = attainable_scalar_constraints(*constraints, derivative, residual);
    mask_axis_vec(*constraints, &mut derivative);
    mask_axis_vec(*constraints, &mut residual);
    let denominator = derivative.length_squared();
    (denominator.is_finite() && denominator > f32::EPSILON)
        .then(|| residual.dot(derivative) / denominator)
}

#[derive(Clone, Copy)]
struct ResizeAnchor {
    fixed_local: Vec2,
    fixed_canvas: Vec2,
    bounds: Rect,
}

#[derive(Clone, Copy)]
enum ScaleSnapMode {
    Uniform { start_scale: Vec2, factor: f32 },
    Free { scale: Vec2, axes: Vec2 },
}

fn solve_scale_snap(
    mut transform: ResolvedTransform,
    mut mode: ScaleSnapMode,
    anchor: ResizeAnchor,
    mut constraints: SnapResult,
) -> (Vec2, SnapResult) {
    let probe_sources = |base: ResolvedTransform, probe_scale: Vec2, c: SnapResult| {
        let mut probe = base;
        set_resize_transform(
            &mut probe,
            probe_scale,
            anchor.fixed_local,
            anchor.fixed_canvas,
        );
        snap_sources(c, transformed_rect(probe.matrix(), anchor.bounds))
    };
    for _ in 0..DIRECT_RESIZE_SNAP_PASSES {
        let current = snap_sources(
            constraints,
            transformed_rect(transform.matrix(), anchor.bounds),
        );
        let mut residual = snap_residual(constraints, current);
        if residual.length_squared() <= f32::EPSILON {
            break;
        }
        let next_scale = match &mut mode {
            ScaleSnapMode::Free { scale, axes } => {
                let mut derivatives = [Vec2::ZERO; 2];
                for index in 0..2 {
                    if axes[index] == 0.0 {
                        continue;
                    }
                    let step = scale[index].abs().max(1.0) * SNAP_SOLVER_STEP;
                    let mut probe_scale = *scale;
                    probe_scale[index] += step;
                    derivatives[index] =
                        (probe_sources(transform, probe_scale, constraints) - current) / step;
                }
                if (axes.x == 0.0) != (axes.y == 0.0) {
                    let derivative = derivatives[usize::from(axes.x == 0.0)];
                    constraints = attainable_scalar_constraints(constraints, derivative, residual);
                    mask_axis_vec(constraints, &mut derivatives[0]);
                    mask_axis_vec(constraints, &mut derivatives[1]);
                    mask_axis_vec(constraints, &mut residual);
                }
                let correction = solve_parameter_correction(
                    derivatives,
                    residual,
                    [axes.x != 0.0, axes.y != 0.0],
                );
                if !correction.is_finite() || correction.length_squared() <= f32::EPSILON {
                    break;
                }
                for index in 0..2 {
                    if axes[index] != 0.0 {
                        scale[index] = (scale[index] + correction[index]).max(MIN_SCALE);
                    }
                }
                *scale
            }
            ScaleSnapMode::Uniform {
                start_scale,
                factor,
            } => {
                let step = factor.abs().max(1.0) * SNAP_SOLVER_STEP;
                let derivative =
                    (probe_sources(transform, *start_scale * (*factor + step), constraints)
                        - current)
                        / step;
                let Some(delta) = scalar_snap_step(&mut constraints, derivative, residual) else {
                    constraints = SnapResult::default();
                    break;
                };
                *factor = (*factor + delta).max(MIN_SCALE);
                if !factor.is_finite() {
                    break;
                }
                (*start_scale * *factor).max(Vec2::splat(MIN_SCALE))
            }
        };
        set_resize_transform(
            &mut transform,
            next_scale,
            anchor.fixed_local,
            anchor.fixed_canvas,
        );
    }
    let scale = match mode {
        ScaleSnapMode::Free { scale, .. } => scale,
        ScaleSnapMode::Uniform {
            start_scale,
            factor,
        } => (start_scale * factor).max(Vec2::splat(MIN_SCALE)),
    };
    (scale, constraints)
}

fn snap_sources(constraints: SnapResult, rect: Rect) -> Vec2 {
    Vec2::new(
        constraints.x.map_or(0.0, |s| {
            rect_axis_feature(rect, SnapAxis::Horizontal, s.feature)
        }),
        constraints.y.map_or(0.0, |s| {
            rect_axis_feature(rect, SnapAxis::Vertical, s.feature)
        }),
    )
}

fn snap_residual(constraints: SnapResult, sources: Vec2) -> Vec2 {
    Vec2::new(
        constraints.x.map_or(0.0, |s| s.target - sources.x),
        constraints.y.map_or(0.0, |s| s.target - sources.y),
    )
}

fn attainable_scalar_constraints(
    mut constraints: SnapResult,
    derivative: Vec2,
    residual: Vec2,
) -> SnapResult {
    if !derivative.x.is_finite() || derivative.x.abs() <= f32::EPSILON {
        constraints.x = None;
    }
    if !derivative.y.is_finite() || derivative.y.abs() <= f32::EPSILON {
        constraints.y = None;
    }
    let (Some(x), Some(y)) = (constraints.x, constraints.y) else {
        return constraints;
    };
    let remaining =
        residual - derivative * (residual.dot(derivative) / derivative.length_squared());
    if remaining.x.abs() <= SNAP_RESIDUAL_TOLERANCE && remaining.y.abs() <= SNAP_RESIDUAL_TOLERANCE
    {
        return constraints;
    }
    let choose_x = match (residual.x / derivative.x)
        .abs()
        .total_cmp(&(residual.y / derivative.y).abs())
    {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Equal => x.priority <= y.priority,
        std::cmp::Ordering::Greater => false,
    };
    if choose_x {
        constraints.y = None;
    } else {
        constraints.x = None;
    }
    constraints
}

fn resolved_snap(mut constraints: SnapResult, rect: Rect) -> SnapResult {
    let residual = snap_residual(constraints, snap_sources(constraints, rect));
    if !residual.x.is_finite() || residual.x.abs() > SNAP_RESIDUAL_TOLERANCE {
        constraints.x = None;
    }
    if !residual.y.is_finite() || residual.y.abs() > SNAP_RESIDUAL_TOLERANCE {
        constraints.y = None;
    }
    let x = constraints
        .x
        .map(|s| resolve_axis_snap(s, rect, SnapAxis::Horizontal));
    let y = constraints
        .y
        .map(|s| resolve_axis_snap(s, rect, SnapAxis::Vertical));
    SnapResult {
        delta: Vec2::new(x.map_or(0.0, |s| s.delta), y.map_or(0.0, |s| s.delta)),
        x,
        y,
    }
}

fn transformed_resize_cursor(handle: BoundsHandle, map: Mat3) -> Cursor {
    let (x, y) = handle.axes();
    let direction = map.transform_vector2(Vec2::new(f32::from(x), f32::from(y)));
    if !direction.is_finite() || direction.length_squared() <= f32::EPSILON {
        return Cursor::Move;
    }
    match ((direction.y.atan2(direction.x).to_degrees() / 45.0).round() as i32).rem_euclid(4) {
        0 => Cursor::ResizeHorizontal,
        1 => Cursor::ResizeDiagonalDown,
        2 => Cursor::ResizeVertical,
        _ => Cursor::ResizeDiagonalUp,
    }
}

fn draw_snap_axis_line(
    painter: &PreviewCanvas,
    viewport: PreviewViewport,
    axis: SnapAxis,
    value: f32,
    color: Color,
) {
    let extent = axis.perp().coordinate(viewport.canvas_size);
    draw_control_line(
        painter,
        viewport.canvas_point_to_screen(axis.vector(value, 0.0)),
        viewport.canvas_point_to_screen(axis.vector(value, extent)),
        color,
    );
}

fn draw_snap_gap(
    painter: &PreviewCanvas,
    viewport: PreviewViewport,
    axis: SnapAxis,
    gap: AxisGap,
    cross: f32,
    color: Color,
) {
    let cap = axis.vector(0.0, SNAP_MARK_CAP_HALF_LENGTH);
    let start = viewport.canvas_point_to_screen(axis.vector(gap.start, cross));
    let end = viewport.canvas_point_to_screen(axis.vector(gap.end, cross));
    draw_control_line(painter, start, end, color);
    draw_control_line(painter, start - cap, start + cap, color);
    draw_control_line(painter, end - cap, end + cap, color);
}
