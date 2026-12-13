use panko::{Mat3, Vec2};
use shrimply_preview_provider_nori::{
    BOUNDS_HANDLES, Color, Cursor, CursorUpdate, PointerEvent, PointerInput, PreviewBuilder,
    PreviewCanvas, PreviewContext, PreviewEditOutcome, PreviewEditSink, PreviewFacetKey,
    PreviewProvider, PreviewRefresh, PreviewResponse, PreviewTarget, Rect,
};
pub use shrimply_preview_provider_nori::{
    BoundsHandle as Handle, bounds_handle_cursor as resize_cursor,
    bounds_handle_position as handle_point, draw_anchor, draw_bounds_handles,
    draw_control_line as draw_line, draw_control_polyline as draw_polyline,
    draw_control_rect as draw_rect, draw_keypoint as draw_handle, draw_rotation_handle,
    hit_bounds_handle, hit_keypoint as hit, rotation_handle_segment, selection_color,
};
use shrimply_property_model::timeline_value::{
    Time, TimelineBase, TimelineCurveKeyframe, TimelineValue, TimelineValueType,
};
use uuid::Uuid;

pub const PRIMARY_COLOR: Color = Color::new(0.35, 0.82, 1.0, 1.0);
pub const SECONDARY_COLOR: Color = Color::new(1.0, 0.82, 0.24, 1.0);
pub const TERTIARY_COLOR: Color = Color::new(0.75, 0.45, 1.0, 1.0);
pub const MODIFIER_PREVIEW_FACET: PreviewFacetKey = PreviewFacetKey::new("modifier-controls");
const ANGLE_HANDLE_DISTANCE: f32 = 48.0;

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

pub fn normalized_point(map: Mat3, size: Vec2, screen: Vec2) -> Option<Vec2> {
    inverse_point(map, screen)
        .map(|point| (point / size.max(Vec2::ONE)).clamp(Vec2::ZERO, Vec2::ONE))
}

pub fn item_contains(map: Mat3, size: Vec2, screen: Vec2) -> bool {
    inverse_point(map, screen)
        .is_some_and(|local| local.cmpge(Vec2::ZERO).all() && local.cmple(size).all())
}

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

pub fn draw_spoke(painter: &PreviewCanvas, origin: Vec2, tip: Vec2, color: Color) {
    draw_line(painter, origin, tip, color);
    draw_handle(painter, tip, color);
}

pub trait DragController<M>: 'static {
    type Drag: Copy;

    fn draw(&self, painter: &PreviewCanvas, context: &dyn PreviewContext);
    fn hit(&self, point: Vec2, context: &dyn PreviewContext) -> Option<(Self::Drag, Cursor)>;
    fn drag(
        &mut self,
        drag: Self::Drag,
        input: &PointerInput,
        modifier: &mut M,
        time: Time,
    ) -> Option<bool>;

    fn begin_response(&self, _cursor: Cursor) -> PreviewResponse {
        PreviewResponse::handled()
    }
}

struct DragPreview<M, C: DragController<M>> {
    target: PreviewTarget,
    snapshot: M,
    controller: C,
    active: Option<C::Drag>,
    changed: bool,
}

pub fn drag_preview<M: Clone + 'static, C: DragController<M>>(
    modifier: &M,
    target: PreviewTarget,
    controller: C,
) -> Option<Box<dyn PreviewProvider>> {
    Some(Box::new(DragPreview {
        target,
        snapshot: modifier.clone(),
        controller,
        active: None,
        changed: false,
    }))
}

impl<M: Clone + 'static, C: DragController<M>> PreviewProvider for DragPreview<M, C> {
    fn on_draw(&mut self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        self.controller.draw(painter, context);
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        match event {
            PointerEvent::Hover(input) => self
                .controller
                .hit(input.sample.position, context)
                .map_or(PreviewResponse::IGNORED, |(_, cursor)| hover_cursor(cursor)),
            PointerEvent::Begin(input) => {
                let Some((drag, cursor)) = self.controller.hit(input.sample.position, context)
                else {
                    return PreviewResponse::IGNORED;
                };
                self.active = Some(drag);
                self.controller.begin_response(cursor)
            }
            PointerEvent::Samples { input, .. } => {
                let Some(drag) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let Some(changed) = self.controller.drag(
                    drag,
                    &input,
                    target_mut::<M>(edits, self.target),
                    time,
                ) else {
                    return PreviewResponse::IGNORED;
                };
                self.changed |= changed;
                edit_response(changed, false)
            }
            PointerEvent::End(_) if self.active.take().is_some() => {
                edit_response(std::mem::take(&mut self.changed), true)
            }
            PointerEvent::Cancel => {
                self.active = None;
                cancel(edits, self.target, &self.snapshot, &mut self.changed)
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}

pub fn static_rect(map: Mat3, size: Vec2) -> Box<dyn PreviewProvider> {
    struct StaticRectPreview(Mat3, Vec2);
    impl PreviewProvider for StaticRectPreview {
        fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
            draw_rect(
                painter,
                self.0,
                Rect::from_min_size(Vec2::ZERO, self.1),
                selection_color(),
            );
        }
        fn on_pointer(
            &mut self,
            _event: PointerEvent<'_>,
            _context: &dyn PreviewContext,
            _edits: &mut dyn PreviewEditSink,
        ) -> PreviewResponse {
            PreviewResponse::IGNORED
        }
    }
    Box::new(StaticRectPreview(map, size))
}

#[derive(Clone, Copy)]
pub struct CanvasPromptSurface {
    pub item_map: Mat3,
    pub item_size: Vec2,
    pub canvas_map: Mat3,
    pub canvas_size: Vec2,
}

impl CanvasPromptSurface {
    pub fn from_builder(target: PreviewTarget, builder: &impl PreviewBuilder) -> Option<Self> {
        if !is_target(target) {
            return None;
        }
        let (item_map, item_size) = screen_map(target, builder)?;
        let viewport = builder.viewport();
        Some(Self {
            item_map,
            item_size,
            canvas_map: viewport.canvas_to_screen,
            canvas_size: viewport.canvas_size,
        })
    }

    pub fn draw_bounds(&self, painter: &PreviewCanvas) {
        draw_rect(
            painter,
            self.item_map,
            Rect::from_min_size(Vec2::ZERO, self.item_size),
            selection_color(),
        );
    }

    pub fn to_screen(&self, normalized: Vec2) -> Vec2 {
        self.canvas_map
            .transform_point2(normalized * self.canvas_size)
    }

    pub fn clamped_point(&self, screen: Vec2) -> Option<Vec2> {
        normalized_point(self.canvas_map, self.canvas_size, screen)
    }

    pub fn prompt_point(&self, screen: Vec2) -> Option<Vec2> {
        item_contains(self.item_map, self.item_size, screen)
            .then(|| self.clamped_point(screen))
            .flatten()
    }

    pub fn hit_point(&self, screen: Vec2, normalized: Vec2) -> bool {
        hit(screen, self.to_screen(normalized))
    }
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
    drag_preview(
        modifier,
        target,
        BoundsEdgesController {
            map,
            size,
            values: fields.map(|field| builder.resolve(field)),
            editable: fields.map(editable),
            spec,
        },
    )
}

struct BoundsEdgesController<M, S> {
    map: Mat3,
    size: Vec2,
    values: [f32; 4],
    editable: [bool; 4],
    spec: BoundsEdges<M, S>,
}

impl<M: 'static, S: Copy + 'static> DragController<M> for BoundsEdgesController<M, S> {
    type Drag = (Handle, [f32; 4]);

    fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let color = selection_color();
        let rect = (self.spec.rect)(self.spec.state, self.values, self.size);
        draw_rect(painter, self.map, rect, color);
        draw_bounds_handles(painter, self.map, rect, color);
    }

    fn hit(&self, point: Vec2, _context: &dyn PreviewContext) -> Option<(Self::Drag, Cursor)> {
        let rect = (self.spec.rect)(self.spec.state, self.values, self.size);
        BOUNDS_HANDLES.into_iter().find_map(|handle| {
            let (x, y) = handle.axes();
            let editable = (x == 0 || self.editable[if x < 0 { 3 } else { 1 }])
                && (y == 0 || self.editable[if y < 0 { 0 } else { 2 }]);
            (editable && hit(point, self.map.transform_point2(handle_point(handle, rect))))
                .then_some(((handle, self.values), resize_cursor(handle)))
        })
    }

    fn begin_response(&self, cursor: Cursor) -> PreviewResponse {
        hover_cursor(cursor)
    }

    fn drag(
        &mut self,
        (handle, start): Self::Drag,
        input: &PointerInput,
        modifier: &mut M,
        time: Time,
    ) -> Option<bool> {
        let local = inverse_point(self.map, input.sample.position)?;
        let values = (self.spec.update)(self.spec.state, handle, start, local, self.size);
        let mut changed = false;
        for (edge, value) in (self.spec.get_mut)(modifier).into_iter().zip(values) {
            changed |= set_scalar(edge, time, value);
        }
        if changed {
            self.values = values;
        }
        Some(changed)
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
    drag_preview(
        modifier,
        target,
        CenterPointController {
            map,
            size,
            point: builder.resolve(field),
            get_mut,
        },
    )
}

struct CenterPointController<M> {
    map: Mat3,
    size: Vec2,
    point: Vec2,
    get_mut: fn(&mut M) -> &mut TimelineValue<Vec2>,
}

impl<M: 'static> DragController<M> for CenterPointController<M> {
    type Drag = ();

    fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        draw_handle(
            painter,
            self.map.transform_point2(self.point * self.size),
            selection_color(),
        );
    }

    fn hit(&self, point: Vec2, _context: &dyn PreviewContext) -> Option<((), Cursor)> {
        hit(point, self.map.transform_point2(self.point * self.size)).then_some(((), Cursor::Move))
    }

    fn drag(
        &mut self,
        (): (),
        input: &PointerInput,
        modifier: &mut M,
        time: Time,
    ) -> Option<bool> {
        let point = normalized_point(self.map, self.size, input.sample.position)?;
        let changed = set_vec2((self.get_mut)(modifier), time, point);
        if changed {
            self.point = point;
        }
        Some(changed)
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
    drag_preview(
        modifier,
        target,
        RayAngleController {
            map,
            size,
            scale,
            magnitude: builder.resolve(mag),
            angle: builder.resolve(ang),
            editable,
            get_mut,
        },
    )
}

struct RayAngleController<M> {
    map: Mat3,
    size: Vec2,
    scale: f32,
    magnitude: f32,
    angle: f32,
    editable: [bool; 2],
    get_mut: fn(&mut M) -> (&mut TimelineValue<f32>, &mut TimelineValue<f32>),
}

impl<M> RayAngleController<M> {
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
}

impl<M: 'static> DragController<M> for RayAngleController<M> {
    type Drag = usize;

    fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let (center, handles) = self.points();
        let color = selection_color();
        for handle in handles {
            draw_spoke(painter, center, handle, color);
        }
    }

    fn hit(&self, point: Vec2, _context: &dyn PreviewContext) -> Option<(usize, Cursor)> {
        let (_, handles) = self.points();
        (0..2)
            .find(|&i| self.editable[i] && hit(point, handles[i]))
            .map(|i| (i, Cursor::Grab))
    }

    fn drag(
        &mut self,
        index: usize,
        input: &PointerInput,
        modifier: &mut M,
        time: Time,
    ) -> Option<bool> {
        let delta = inverse_point(self.map, input.sample.position)? - self.size * 0.5;
        let (mag_field, ang_field) = (self.get_mut)(modifier);
        let changed = if index == 0 {
            let v = delta
                .dot(Vec2::from_angle(self.angle.to_radians()))
                .max(0.0)
                / self.scale;
            let changed = set_scalar(mag_field, time, v);
            if changed {
                self.magnitude = v;
            }
            changed
        } else {
            let v = delta.y.atan2(delta.x).to_degrees();
            let changed = set_scalar(ang_field, time, v);
            if changed {
                self.angle = v;
            }
            changed
        };
        Some(changed)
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

impl<M> ScalarHandle<M> {
    pub fn x_axis(
        color: Color,
        get: fn(&M) -> &TimelineValue<f32>,
        get_mut: fn(&mut M) -> &mut TimelineValue<f32>,
    ) -> Self {
        Self {
            color,
            cursor: Cursor::ResizeHorizontal,
            get,
            get_mut,
            offset: |v, _| Vec2::X * v,
            from_delta: |d, _| d.x,
        }
    }

    pub fn x_min_one(
        color: Color,
        get: fn(&M) -> &TimelineValue<f32>,
        get_mut: fn(&mut M) -> &mut TimelineValue<f32>,
    ) -> Self {
        Self {
            color,
            cursor: Cursor::ResizeHorizontal,
            get,
            get_mut,
            offset: |v, _| Vec2::X * v.max(1.0),
            from_delta: |d, _| d.x.max(1.0),
        }
    }

    pub fn y_min_one(
        color: Color,
        get: fn(&M) -> &TimelineValue<f32>,
        get_mut: fn(&mut M) -> &mut TimelineValue<f32>,
    ) -> Self {
        Self {
            color,
            cursor: Cursor::ResizeVertical,
            get,
            get_mut,
            offset: |v, _| Vec2::Y * v.max(1.0),
            from_delta: |d, _| d.y.max(1.0),
        }
    }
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
    drag_preview(
        modifier,
        target,
        ScalarHandlesController {
            map,
            size,
            values,
            editable,
            handles,
        },
    )
}

struct ScalarHandlesController<M, const N: usize> {
    map: Mat3,
    size: Vec2,
    values: [f32; N],
    editable: [bool; N],
    handles: [ScalarHandle<M>; N],
}

impl<M, const N: usize> ScalarHandlesController<M, N> {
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
}

impl<M: 'static, const N: usize> DragController<M> for ScalarHandlesController<M, N> {
    type Drag = usize;

    fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let (center, pts) = self.points();
        for i in 0..N {
            draw_spoke(painter, center, pts[i], self.handles[i].color);
        }
    }

    fn hit(&self, point: Vec2, _context: &dyn PreviewContext) -> Option<(usize, Cursor)> {
        let (_, pts) = self.points();
        (0..N)
            .find(|&i| self.editable[i] && hit(point, pts[i]))
            .map(|i| (i, self.handles[i].cursor))
    }

    fn drag(
        &mut self,
        i: usize,
        input: &PointerInput,
        modifier: &mut M,
        time: Time,
    ) -> Option<bool> {
        let local = inverse_point(self.map, input.sample.position)?;
        let value = (self.handles[i].from_delta)(local - self.size * 0.5, self.size);
        let changed = set_scalar((self.handles[i].get_mut)(modifier), time, value);
        if changed {
            self.values[i] = value;
        }
        Some(changed)
    }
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
