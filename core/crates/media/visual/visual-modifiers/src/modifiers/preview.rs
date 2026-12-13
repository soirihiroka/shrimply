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
    if !is_target(target) {
        return None;
    }
    let geometry = context.target_geometry(target)?;
    Some((
        context.viewport().canvas_to_screen * geometry.local_to_canvas,
        geometry.source_size,
    ))
}

pub fn inverse_point(map: Mat3, point: Vec2) -> Option<Vec2> {
    let det = map.determinant();
    if !det.is_finite() || det.abs() <= f32::EPSILON {
        return None;
    }
    let point = map.inverse().transform_point2(point);
    point.is_finite().then_some(point)
}

pub fn normalized_point(map: Mat3, size: Vec2, screen: Vec2) -> Option<Vec2> {
    inverse_point(map, screen).map(|p| (p / size.max(Vec2::ONE)).clamp(Vec2::ZERO, Vec2::ONE))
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
                let Some(changed) =
                    self.controller
                        .drag(drag, &input, target_mut::<M>(edits, self.target), time)
                else {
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

pub struct PromptPoint<L> {
    pub id: Uuid,
    pub pos: Vec2,
    pub meta: L,
    pub editable: bool,
}

impl<L> PromptPoint<L> {
    pub fn from_items<T>(
        items: &[T],
        mut extract: impl FnMut(&T) -> (Uuid, &TimelineValue<Vec2>, L),
        mut resolve: impl FnMut(&TimelineValue<Vec2>) -> Vec2,
    ) -> Vec<Self> {
        items
            .iter()
            .map(|item| {
                let (id, pos, meta) = extract(item);
                Self {
                    id,
                    pos: resolve(pos),
                    meta,
                    editable: editable(pos),
                }
            })
            .collect()
    }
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

    pub fn draw_points<L>(
        &self,
        painter: &PreviewCanvas,
        points: &[PromptPoint<L>],
        color: impl Fn(&L) -> Color,
    ) {
        for p in points {
            draw_handle(painter, self.to_screen(p.pos), color(&p.meta));
        }
    }

    pub fn hit_points<L>(&self, screen: Vec2, points: &[PromptPoint<L>]) -> Option<Uuid> {
        points
            .iter()
            .find_map(|p| (p.editable && self.hit_point(screen, p.pos)).then_some(p.id))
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

    pub fn hover(&self, screen: Vec2, hit_existing: bool) -> PreviewResponse {
        if hit_existing {
            hover_cursor(Cursor::Move)
        } else if self.prompt_point(screen).is_some() {
            hover_cursor(Cursor::Crosshair)
        } else {
            PreviewResponse::IGNORED
        }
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
    let (map, size) = screen_map(target, builder)?;
    let fields = (spec.get)(modifier);
    struct BoundsCtrl<M, S> {
        map: Mat3,
        size: Vec2,
        values: [f32; 4],
        editable: [bool; 4],
        spec: BoundsEdges<M, S>,
    }
    impl<M: 'static, S: Copy + 'static> DragController<M> for BoundsCtrl<M, S> {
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
    drag_preview(
        modifier,
        target,
        BoundsCtrl {
            map,
            size,
            values: fields.map(|field| builder.resolve(field)),
            editable: fields.map(editable),
            spec,
        },
    )
}

pub fn center_point<M: Clone + 'static>(
    modifier: &M,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    get: fn(&M) -> &TimelineValue<Vec2>,
    get_mut: fn(&mut M) -> &mut TimelineValue<Vec2>,
) -> Option<Box<dyn PreviewProvider>> {
    let field = get(modifier);
    if !editable(field) {
        return None;
    }
    let (map, size) = screen_map(target, builder)?;
    struct CenterCtrl<M> {
        map: Mat3,
        size: Vec2,
        point: Vec2,
        get_mut: fn(&mut M) -> &mut TimelineValue<Vec2>,
    }
    impl<M: 'static> DragController<M> for CenterCtrl<M> {
        type Drag = ();
        fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
            draw_handle(
                painter,
                self.map.transform_point2(self.point * self.size),
                selection_color(),
            );
        }
        fn hit(&self, point: Vec2, _context: &dyn PreviewContext) -> Option<((), Cursor)> {
            hit(point, self.map.transform_point2(self.point * self.size))
                .then_some(((), Cursor::Move))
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
    drag_preview(
        modifier,
        target,
        CenterCtrl {
            map,
            size,
            point: builder.resolve(field),
            get_mut,
        },
    )
}

pub struct Spoke {
    pub offset: Vec2,
    pub color: Color,
    pub cursor: Cursor,
    pub editable: bool,
}

pub fn spokes_preview<M: Clone + 'static, S: 'static, const N: usize>(
    modifier: &M,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    state: S,
    spokes: fn(&S, Vec2) -> [Spoke; N],
    drag: fn(&mut S, usize, Vec2, Vec2, &mut M, Time) -> bool,
) -> Option<Box<dyn PreviewProvider>> {
    let (map, size) = screen_map(target, builder)?;
    struct SpokesCtrl<M, S, const N: usize> {
        map: Mat3,
        size: Vec2,
        state: S,
        spokes: fn(&S, Vec2) -> [Spoke; N],
        drag: fn(&mut S, usize, Vec2, Vec2, &mut M, Time) -> bool,
    }
    impl<M: 'static, S: 'static, const N: usize> DragController<M> for SpokesCtrl<M, S, N> {
        type Drag = usize;
        fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
            let center = self.size * 0.5;
            let origin = self.map.transform_point2(center);
            for spoke in (self.spokes)(&self.state, self.size) {
                let tip = self.map.transform_point2(center + spoke.offset);
                draw_line(painter, origin, tip, spoke.color);
                draw_handle(painter, tip, spoke.color);
            }
        }
        fn hit(&self, point: Vec2, _context: &dyn PreviewContext) -> Option<(usize, Cursor)> {
            let center = self.size * 0.5;
            (self.spokes)(&self.state, self.size)
                .into_iter()
                .enumerate()
                .find(|(_, s)| {
                    s.editable && hit(point, self.map.transform_point2(center + s.offset))
                })
                .map(|(i, s)| (i, s.cursor))
        }
        fn drag(
            &mut self,
            i: usize,
            input: &PointerInput,
            modifier: &mut M,
            time: Time,
        ) -> Option<bool> {
            let delta = inverse_point(self.map, input.sample.position)? - self.size * 0.5;
            Some((self.drag)(
                &mut self.state,
                i,
                delta,
                self.size,
                modifier,
                time,
            ))
        }
    }
    drag_preview(
        modifier,
        target,
        SpokesCtrl {
            map,
            size,
            state,
            spokes,
            drag,
        },
    )
}

pub fn ray_angle<M: Clone + 'static>(
    modifier: &M,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    scale: f32,
    get: fn(&M) -> (&TimelineValue<f32>, &TimelineValue<f32>),
    get_mut: fn(&mut M) -> (&mut TimelineValue<f32>, &mut TimelineValue<f32>),
) -> Option<Box<dyn PreviewProvider>> {
    let (mag, ang) = get(modifier);
    let editable = [editable(mag), editable(ang)];
    if !editable.iter().any(|v| *v) {
        return None;
    }
    spokes_preview(
        modifier,
        target,
        builder,
        (
            scale,
            builder.resolve(mag),
            builder.resolve(ang),
            editable,
            get_mut,
        ),
        |&(scale, mag, ang, editable, _), _| {
            let dir = Vec2::from_angle(ang.to_radians());
            let color = selection_color();
            [
                Spoke {
                    offset: dir * mag * scale,
                    color,
                    cursor: Cursor::Grab,
                    editable: editable[0],
                },
                Spoke {
                    offset: dir * ANGLE_HANDLE_DISTANCE,
                    color,
                    cursor: Cursor::Grab,
                    editable: editable[1],
                },
            ]
        },
        |(scale, mag, ang, _, get_mut), i, delta, _, modifier, time| {
            let (mag_field, ang_field) = get_mut(modifier);
            if i == 0 {
                let v = delta.dot(Vec2::from_angle(ang.to_radians())).max(0.0) / *scale;
                let changed = set_scalar(mag_field, time, v);
                if changed {
                    *mag = v;
                }
                changed
            } else {
                let v = delta.y.atan2(delta.x).to_degrees();
                let changed = set_scalar(ang_field, time, v);
                if changed {
                    *ang = v;
                }
                changed
            }
        },
    )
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
    let editable: [bool; N] = std::array::from_fn(|i| editable((handles[i].get)(modifier)));
    if !editable.iter().any(|v| *v) {
        return None;
    }
    let values: [f32; N] = std::array::from_fn(|i| builder.resolve((handles[i].get)(modifier)));
    spokes_preview(
        modifier,
        target,
        builder,
        (values, editable, handles),
        |(values, editable, handles), size| -> [Spoke; N] {
            std::array::from_fn(|i| Spoke {
                offset: (handles[i].offset)(values[i], size),
                color: handles[i].color,
                cursor: handles[i].cursor,
                editable: editable[i],
            })
        },
        |(values, _, handles), i, delta, size, modifier, time| {
            let value = (handles[i].from_delta)(delta, size);
            let changed = set_scalar((handles[i].get_mut)(modifier), time, value);
            if changed {
                values[i] = value;
            }
            changed
        },
    )
}

pub fn set_scalar(value: &mut TimelineValue<f32>, time: Time, next: f32) -> bool {
    editable(value)
        && next.is_finite()
        && set_curve(value, time, next, |l, r| (l - r).abs() <= 0.000_001)
}

pub fn set_vec2(value: &mut TimelineValue<Vec2>, time: Time, next: Vec2) -> bool {
    editable(value)
        && next.is_finite()
        && set_curve(value, time, next, |l, r| {
            l.distance_squared(*r) <= 0.000_001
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
            if let Some(kf) = keyframes.iter_mut().find(|kf| kf.time.approx_eq(time)) {
                if kf.time == time && equal(&kf.value, &next) {
                    return false;
                }
                kf.time = time;
                kf.value = next;
            } else {
                let mut kf = TimelineCurveKeyframe {
                    id: Uuid::new_v4(),
                    time,
                    value: next,
                    interpolation_to_next: Default::default(),
                };
                if let Some(prev) = keyframes.iter().rev().find(|kf| kf.time < time)
                    && keyframes.iter().any(|kf| kf.time > time)
                {
                    kf.interpolation_to_next = prev.interpolation_to_next;
                }
                keyframes.push(kf);
            }
            keyframes.sort_by_key(|kf| kf.time);
        }
    }
    true
}
