use panko::{Mat3, Vec2};
pub use shrimply_preview_provider_nori::{
    BoundsHandle as Handle, CONTROL_LINE_WIDTH as LINE_WIDTH, bounds_handle_cursor as resize_cursor,
    bounds_handle_position as handle_point, draw_anchor, draw_bounds_handles,
    draw_control_line as draw_line, draw_control_rect as draw_rect, draw_keypoint as draw_handle,
    draw_rotation_handle, hit_bounds_handle, hit_keypoint as hit, rotation_handle_segment,
    selection_color,
};
use shrimply_preview_provider_nori::{
    BOUNDS_HANDLES, Color, Cursor, CursorUpdate, PointerEvent, PreviewBuilder, PreviewCanvas,
    PreviewContext, PreviewEditOutcome, PreviewEditSink, PreviewFacetKey, PreviewProvider,
    PreviewRefresh, PreviewResponse, PreviewTarget, Rect,
};
use shrimply_property_model::timeline_value::{
    Time, TimelineBase, TimelineCurveKeyframe, TimelineValue, TimelineValueType,
};
use uuid::Uuid;

pub const PRIMARY_COLOR: Color = Color::new(0.35, 0.82, 1.0, 1.0);
pub const SECONDARY_COLOR: Color = Color::new(1.0, 0.82, 0.24, 1.0);
pub const TERTIARY_COLOR: Color = Color::new(0.75, 0.45, 1.0, 1.0);
const ANGLE_HANDLE_DISTANCE: f32 = 48.0;

pub fn edit_response(changed: bool, commit: bool) -> PreviewResponse {
    if !changed {
        return PreviewResponse::handled();
    }
    let refresh = PreviewRefresh::PREVIEW | PreviewRefresh::INSPECTOR;
    PreviewResponse::edited(if commit {
        PreviewEditOutcome::committed(refresh)
    } else {
        PreviewEditOutcome::live(refresh)
    })
}

pub fn hover_cursor(cursor: Cursor) -> PreviewResponse {
    PreviewResponse {
        handled: true,
        redraw: false,
        cursor: CursorUpdate::Set(cursor),
        edit: PreviewEditOutcome::UNCHANGED,
    }
}

pub fn target_mut<'a, M: 'static>(
    edits: &'a mut dyn PreviewEditSink,
    target: PreviewTarget,
) -> &'a mut M {
    edits
        .target_mut(target)
        .downcast_mut::<M>()
        .expect("modifier preview target has wrong type")
}

pub fn cancel<M: Clone + 'static>(
    edits: &mut dyn PreviewEditSink,
    target: PreviewTarget,
    original: &M,
    changed: &mut bool,
) -> PreviewResponse {
    if *changed {
        *target_mut(edits, target) = original.clone();
    }
    edit_response(std::mem::take(changed), false)
}

pub fn normalized_point(map: Mat3, size: Vec2, screen: Vec2) -> Option<Vec2> {
    inverse_point(map, screen)
        .map(|point| (point / size.max(Vec2::ONE)).clamp(Vec2::ZERO, Vec2::ONE))
}

pub fn item_contains(map: Mat3, size: Vec2, screen: Vec2) -> bool {
    inverse_point(map, screen)
        .is_some_and(|local| local.cmpge(Vec2::ZERO).all() && local.cmple(size).all())
}

pub struct BoundsEdges<M, S> {
    pub state: S,
    pub get: fn(&M) -> [&TimelineValue<f32>; 4],
    pub get_mut: fn(&mut M) -> [&mut TimelineValue<f32>; 4],
    pub rect: fn(S, [f32; 4], Vec2) -> Rect,
    pub update: fn(S, Handle, [f32; 4], Vec2, Vec2) -> [f32; 4],
}

pub fn bounds_edges<M: Clone + 'static, S: Copy + 'static>(
    modifier: &M,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    spec: BoundsEdges<M, S>,
) -> Option<Box<dyn PreviewProvider>> {
    if !is_target(target) {
        return None;
    }
    let (map, size) = screen_map(target, builder)?;
    let fields = (spec.get)(modifier);
    Some(Box::new(BoundsEdgesPreview {
        target,
        original: modifier.clone(),
        map,
        size,
        values: fields.map(|field| builder.resolve(field)),
        editable: fields.map(editable),
        spec,
        active: None,
        changed: false,
    }))
}

struct BoundsEdgesPreview<M, S> {
    target: PreviewTarget,
    original: M,
    map: Mat3,
    size: Vec2,
    values: [f32; 4],
    editable: [bool; 4],
    spec: BoundsEdges<M, S>,
    active: Option<(Handle, [f32; 4])>,
    changed: bool,
}

impl<M, S: Copy> BoundsEdgesPreview<M, S> {
    fn rect(&self) -> Rect {
        (self.spec.rect)(self.spec.state, self.values, self.size)
    }

    fn hit(&self, point: Vec2) -> Option<Handle> {
        let rect = self.rect();
        BOUNDS_HANDLES.into_iter().find(|&handle| {
            let (x, y) = handle.axes();
            let editable = (x == 0 || self.editable[if x < 0 { 3 } else { 1 }])
                && (y == 0 || self.editable[if y < 0 { 0 } else { 2 }]);
            editable && hit(point, self.map.transform_point2(handle_point(handle, rect)))
        })
    }
}

impl<M: Clone + 'static, S: Copy + 'static> PreviewProvider for BoundsEdgesPreview<M, S> {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let color = selection_color();
        let rect = self.rect();
        draw_rect(painter, self.map, rect, color);
        draw_bounds_handles(painter, self.map, rect, color);
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        _context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        match event {
            PointerEvent::Hover(input) => self
                .hit(input.sample.position)
                .map_or(PreviewResponse::IGNORED, |handle| {
                    hover_cursor(resize_cursor(handle))
                }),
            PointerEvent::Begin(input) => {
                let Some(handle) = self.hit(input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                self.active = Some((handle, self.values));
                hover_cursor(resize_cursor(handle))
            }
            PointerEvent::Samples { input, .. } => {
                let Some((handle, start)) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let Some(local) = inverse_point(self.map, input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let values = (self.spec.update)(self.spec.state, handle, start, local, self.size);
                let edges = (self.spec.get_mut)(target_mut(edits, self.target));
                let mut changed = false;
                for (edge, value) in edges.into_iter().zip(values) {
                    changed |= set_scalar(edge, time, value);
                }
                if changed {
                    self.values = values;
                }
                self.changed |= changed;
                edit_response(changed, false)
            }
            PointerEvent::End(_) if self.active.take().is_some() => {
                edit_response(std::mem::take(&mut self.changed), true)
            }
            PointerEvent::Cancel => {
                self.active = None;
                cancel(edits, self.target, &self.original, &mut self.changed)
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}

pub fn center_point<M: Clone + 'static>(
    modifier: &M,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    get: fn(&M) -> &TimelineValue<Vec2>,
    get_mut: fn(&mut M) -> &mut TimelineValue<Vec2>,
) -> Option<Box<dyn PreviewProvider>> {
    let field = get(modifier);
    if !is_target(target) || !editable(field) {
        return None;
    }
    let (map, size) = screen_map(target, builder)?;
    Some(Box::new(CenterPointPreview {
        target,
        original: modifier.clone(),
        map,
        size,
        point: builder.resolve(field),
        get_mut,
        active: false,
        changed: false,
    }))
}

struct CenterPointPreview<M> {
    target: PreviewTarget,
    original: M,
    map: Mat3,
    size: Vec2,
    point: Vec2,
    get_mut: fn(&mut M) -> &mut TimelineValue<Vec2>,
    active: bool,
    changed: bool,
}

impl<M: Clone + 'static> PreviewProvider for CenterPointPreview<M> {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        draw_handle(
            painter,
            self.map.transform_point2(self.point * self.size),
            selection_color(),
        );
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        _context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        let handle = self.map.transform_point2(self.point * self.size);
        match event {
            PointerEvent::Hover(input) if hit(input.sample.position, handle) => {
                hover_cursor(Cursor::Move)
            }
            PointerEvent::Begin(input) if hit(input.sample.position, handle) => {
                self.active = true;
                PreviewResponse::handled()
            }
            PointerEvent::Samples { input, .. } if self.active => {
                let Some(point) = normalized_point(self.map, self.size, input.sample.position)
                else {
                    return PreviewResponse::IGNORED;
                };
                let owner = target_mut::<M>(edits, self.target);
                let changed = set_vec2((self.get_mut)(owner), time, point);
                if changed {
                    self.point = point;
                }
                self.changed |= changed;
                edit_response(changed, false)
            }
            PointerEvent::End(_) if self.active => {
                self.active = false;
                edit_response(std::mem::take(&mut self.changed), true)
            }
            PointerEvent::Cancel => {
                self.active = false;
                cancel(edits, self.target, &self.original, &mut self.changed)
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}

pub fn ray_angle<M: Clone + 'static>(
    modifier: &M,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    scale: f32,
    get: fn(&M) -> (&TimelineValue<f32>, &TimelineValue<f32>),
    get_mut: fn(&mut M) -> (&mut TimelineValue<f32>, &mut TimelineValue<f32>),
) -> Option<Box<dyn PreviewProvider>> {
    if !is_target(target) {
        return None;
    }
    let (mag, ang) = get(modifier);
    let editable = [editable(mag), editable(ang)];
    if !editable.iter().any(|v| *v) {
        return None;
    }
    let (map, size) = screen_map(target, builder)?;
    Some(Box::new(RayAnglePreview {
        target,
        original: modifier.clone(),
        map,
        size,
        scale,
        magnitude: builder.resolve(mag),
        angle: builder.resolve(ang),
        editable,
        get_mut,
        active: None,
        changed: false,
    }))
}

struct RayAnglePreview<M> {
    target: PreviewTarget,
    original: M,
    map: Mat3,
    size: Vec2,
    scale: f32,
    magnitude: f32,
    angle: f32,
    editable: [bool; 2],
    get_mut: fn(&mut M) -> (&mut TimelineValue<f32>, &mut TimelineValue<f32>),
    active: Option<usize>,
    changed: bool,
}

impl<M> RayAnglePreview<M> {
    fn points(&self) -> (Vec2, [Vec2; 2]) {
        let center = self.size * 0.5;
        let dir = Vec2::from_angle(self.angle.to_radians());
        (
            self.map.transform_point2(center),
            [
                self.map
                    .transform_point2(center + dir * self.magnitude * self.scale),
                self.map
                    .transform_point2(center + dir * ANGLE_HANDLE_DISTANCE),
            ],
        )
    }

    fn hit_handle(&self, point: Vec2) -> Option<usize> {
        let (_, handles) = self.points();
        (0..2).find(|&i| self.editable[i] && hit(point, handles[i]))
    }
}

impl<M: Clone + 'static> PreviewProvider for RayAnglePreview<M> {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let (center, handles) = self.points();
        let color = selection_color();
        for handle in handles {
            draw_line(painter, center, handle, color);
            draw_handle(painter, handle, color);
        }
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        _context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        match event {
            PointerEvent::Hover(input) if self.hit_handle(input.sample.position).is_some() => {
                hover_cursor(Cursor::Grab)
            }
            PointerEvent::Begin(input) => {
                self.active = self.hit_handle(input.sample.position);
                if self.active.is_some() {
                    PreviewResponse::handled()
                } else {
                    PreviewResponse::IGNORED
                }
            }
            PointerEvent::Samples { input, .. } => {
                let Some(index) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let Some(local) = inverse_point(self.map, input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let delta = local - self.size * 0.5;
                let owner = target_mut::<M>(edits, self.target);
                let (mag_field, ang_field) = (self.get_mut)(owner);
                let (value, changed) = if index == 0 {
                    let v = delta
                        .dot(Vec2::from_angle(self.angle.to_radians()))
                        .max(0.0)
                        / self.scale;
                    (v, set_scalar(mag_field, time, v))
                } else {
                    let v = delta.y.atan2(delta.x).to_degrees();
                    (v, set_scalar(ang_field, time, v))
                };
                if changed {
                    if index == 0 {
                        self.magnitude = value;
                    } else {
                        self.angle = value;
                    }
                }
                self.changed |= changed;
                edit_response(changed, false)
            }
            PointerEvent::End(_) if self.active.take().is_some() => {
                edit_response(std::mem::take(&mut self.changed), true)
            }
            PointerEvent::Cancel => {
                self.active = None;
                cancel(edits, self.target, &self.original, &mut self.changed)
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}

pub struct ScalarHandle<M> {
    pub color: Color,
    pub cursor: Cursor,
    pub get: fn(&M) -> &TimelineValue<f32>,
    pub get_mut: fn(&mut M) -> &mut TimelineValue<f32>,
    pub offset: fn(f32, Vec2) -> Vec2,
    pub from_delta: fn(Vec2, Vec2) -> f32,
}

pub fn scalar_handles<M: Clone + 'static, const N: usize>(
    modifier: &M,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    handles: [ScalarHandle<M>; N],
) -> Option<Box<dyn PreviewProvider>> {
    if !is_target(target) {
        return None;
    }
    let editable = std::array::from_fn(|i| editable((handles[i].get)(modifier)));
    if !editable.iter().any(|v| *v) {
        return None;
    }
    let (map, size) = screen_map(target, builder)?;
    let values = std::array::from_fn(|i| builder.resolve((handles[i].get)(modifier)));
    Some(Box::new(ScalarHandlesPreview {
        target,
        original: modifier.clone(),
        map,
        size,
        values,
        editable,
        handles,
        active: None,
        changed: false,
    }))
}

struct ScalarHandlesPreview<M, const N: usize> {
    target: PreviewTarget,
    original: M,
    map: Mat3,
    size: Vec2,
    values: [f32; N],
    editable: [bool; N],
    handles: [ScalarHandle<M>; N],
    active: Option<usize>,
    changed: bool,
}

impl<M, const N: usize> ScalarHandlesPreview<M, N> {
    fn points(&self) -> (Vec2, [Vec2; N]) {
        let center = self.size * 0.5;
        (
            self.map.transform_point2(center),
            std::array::from_fn(|i| {
                self.map
                    .transform_point2(center + (self.handles[i].offset)(self.values[i], self.size))
            }),
        )
    }

    fn hit_handle(&self, point: Vec2) -> Option<usize> {
        let (_, pts) = self.points();
        (0..N).find(|&i| self.editable[i] && hit(point, pts[i]))
    }
}

impl<M: Clone + 'static, const N: usize> PreviewProvider for ScalarHandlesPreview<M, N> {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let (center, pts) = self.points();
        for i in 0..N {
            draw_line(painter, center, pts[i], self.handles[i].color);
            draw_handle(painter, pts[i], self.handles[i].color);
        }
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        _context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        match event {
            PointerEvent::Hover(input) => self
                .hit_handle(input.sample.position)
                .map_or(PreviewResponse::IGNORED, |i| {
                    hover_cursor(self.handles[i].cursor)
                }),
            PointerEvent::Begin(input) => {
                self.active = self.hit_handle(input.sample.position);
                if self.active.is_some() {
                    PreviewResponse::handled()
                } else {
                    PreviewResponse::IGNORED
                }
            }
            PointerEvent::Samples { input, .. } => {
                let Some(i) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let Some(local) = inverse_point(self.map, input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let value = (self.handles[i].from_delta)(local - self.size * 0.5, self.size);
                let owner = target_mut::<M>(edits, self.target);
                let changed = set_scalar((self.handles[i].get_mut)(owner), time, value);
                if changed {
                    self.values[i] = value;
                }
                self.changed |= changed;
                edit_response(changed, false)
            }
            PointerEvent::End(_) if self.active.take().is_some() => {
                edit_response(std::mem::take(&mut self.changed), true)
            }
            PointerEvent::Cancel => {
                self.active = None;
                cancel(edits, self.target, &self.original, &mut self.changed)
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}

pub const MODIFIER_PREVIEW_FACET: PreviewFacetKey = PreviewFacetKey::new("modifier-controls");
pub fn is_target(target: PreviewTarget) -> bool {
    target.facet() == MODIFIER_PREVIEW_FACET
}

pub fn editable<T: TimelineValueType>(value: &TimelineValue<T>) -> bool {
    !value
        .expression
        .as_ref()
        .is_some_and(|expression| expression.enabled)
}

pub fn screen_map(target: PreviewTarget, context: &dyn PreviewContext) -> Option<(Mat3, Vec2)> {
    let geometry = context.target_geometry(target)?;
    Some((
        context.viewport().canvas_to_screen * geometry.local_to_canvas,
        geometry.source_size,
    ))
}

pub fn inverse_point(map: Mat3, point: Vec2) -> Option<Vec2> {
    let determinant = map.determinant();
    if !determinant.is_finite() || determinant.abs() <= f32::EPSILON {
        return None;
    }
    let point = map.inverse().transform_point2(point);
    point.is_finite().then_some(point)
}

pub fn set_scalar(value: &mut TimelineValue<f32>, time: Time, next: f32) -> bool {
    if !editable(value) || !next.is_finite() {
        return false;
    }
    set_curve(value, time, next, |left, right| {
        (left - right).abs() <= 0.000_001
    })
}

pub fn set_vec2(value: &mut TimelineValue<Vec2>, time: Time, next: Vec2) -> bool {
    if !editable(value) || !next.is_finite() {
        return false;
    }
    set_curve(value, time, next, |left, right| {
        left.distance_squared(*right) <= 0.000_001
    })
}

fn set_curve<T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>>>(
    value: &mut TimelineValue<T>,
    time: Time,
    next: T,
    equal: impl Fn(&T, &T) -> bool,
) -> bool {
    match &mut value.base {
        TimelineBase::Const(current) => {
            if equal(current, &next) {
                return false;
            }
            *current = next;
        }
        TimelineBase::Keyframes(keyframes) => {
            if let Some(keyframe) = keyframes
                .iter_mut()
                .find(|keyframe| keyframe.time.approx_eq(time))
            {
                if keyframe.time == time && equal(&keyframe.value, &next) {
                    return false;
                }
                keyframe.time = time;
                keyframe.value = next;
                keyframes.sort_by_key(|keyframe| keyframe.time);
            } else {
                let mut keyframe = TimelineCurveKeyframe {
                    id: Uuid::new_v4(),
                    time,
                    value: next,
                    interpolation_to_next: Default::default(),
                };
                if let Some(previous) = keyframes.iter().rev().find(|keyframe| keyframe.time < time)
                    && keyframes.iter().any(|keyframe| keyframe.time > time)
                {
                    keyframe.interpolation_to_next = previous.interpolation_to_next;
                }
                keyframes.push(keyframe);
                keyframes.sort_by_key(|keyframe| keyframe.time);
            }
        }
    }
    true
}
