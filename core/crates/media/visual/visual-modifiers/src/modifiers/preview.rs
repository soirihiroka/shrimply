use panko::{Mat3, Vec2};
pub use shrimply_preview_provider_nori::{
    BoundsHandle as Handle, bounds_handle_cursor as resize_cursor,
    bounds_handle_position as handle_point, draw_anchor, draw_bounds_handles,
    draw_control_line as draw_line, draw_control_polyline as draw_polyline,
    draw_control_rect as draw_rect, draw_keypoint as draw_handle, draw_rotation_handle, editable,
    hit_keypoint as hit, rotation_handle_segment, selection_color,
};
use shrimply_preview_provider_nori::{
    Color, Cursor, DragPreview, DragProvider, Modifiers, PointerDrag, PointerInput, PreviewBuilder,
    PreviewCanvas, PreviewContext, PreviewEditSink, PreviewFacetKey, PreviewProvider,
    PreviewTarget, Rect, math::inverse_point, target_mut,
};
use shrimply_preview_provider_nori::{Gesture, Overlay, Resizable};
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, Time, TimelineCurveKeyframe, TimelineValue,
    TimelineValueType, edit_curve_value,
};
use std::{cell::Cell, rc::Rc};

pub const PRIMARY_COLOR: Color = Color::BLUE2;
pub const SECONDARY_COLOR: Color = Color::YELLOW3;
pub const TERTIARY_COLOR: Color = Color::PURPLE2;
pub const MODIFIER_PREVIEW_FACET: PreviewFacetKey = PreviewFacetKey::new("modifier-controls");
const ANGLE_HANDLE_DISTANCE: f32 = 48.0;

pub fn is_target(target: PreviewTarget) -> bool {
    target.facet() == MODIFIER_PREVIEW_FACET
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

pub fn normalized_point(map: Mat3, size: Vec2, screen: Vec2) -> Option<Vec2> {
    inverse_point(map, screen).map(|p| (p / size.max(Vec2::ONE)).clamp(Vec2::ZERO, Vec2::ONE))
}

pub fn item_contains(map: Mat3, size: Vec2, screen: Vec2) -> bool {
    inverse_point(map, screen)
        .is_some_and(|local| local.cmpge(Vec2::ZERO).all() && local.cmple(size).all())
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
    }
    Box::new(StaticRectPreview(map, size))
}

pub struct BoundsEdges<M, S> {
    pub state: S,
    pub get: fn(&M) -> [&TimelineValue<f32>; 4],
    pub get_mut: fn(&mut M) -> [&mut TimelineValue<f32>; 4],
    pub rect: fn(S, [f32; 4], Vec2) -> Rect,
    pub update: fn(S, Handle, [f32; 4], Rect, Vec2) -> [f32; 4],
}

pub fn bounds_edges<M: Clone + 'static, S: Copy + 'static>(
    modifier: &M,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    spec: BoundsEdges<M, S>,
) -> Option<Box<dyn PreviewProvider>> {
    let (map, size) = screen_map(target, builder)?;
    let fields = (spec.get)(modifier);
    let values = Rc::new(Cell::new(fields.map(|field| builder.resolve(field))));
    let edges = fields.map(editable);
    let current = values.clone();
    let get_mut = spec.get_mut;
    let mut overlay = Overlay::default();
    overlay.resizable(
        move || {
            let mut view = Resizable::new(map, (spec.rect)(spec.state, current.get(), size));
            view.edges = edges;
            Some(view)
        },
        selection_color,
        move |view, handle| {
            let start = values.get();
            let values = values.clone();
            Gesture::drag(move |modifier, time, _, screen| {
                let Some(local) = inverse_point(map, screen) else {
                    return false;
                };
                let bounds = view.resized(handle, local);
                let next = (spec.update)(spec.state, handle, start, bounds, size);
                let mut changed = false;
                for ((edge, value), previous) in
                    get_mut(modifier).into_iter().zip(next).zip(values.get())
                {
                    if value != previous {
                        changed |= set_scalar(edge, time, value);
                    }
                }
                if changed {
                    values.set(next);
                }
                changed
            })
        },
    );
    Some(Box::new(DragProvider::new(target, overlay)))
}

pub fn canvas_overlay<M: 'static>(
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    bind: impl Fn(Vec2, PointerInput, Mat3) -> Gesture<M> + 'static,
) -> Option<(Overlay<Gesture<M>>, Mat3)> {
    let (item, size) = screen_map(target, builder)?;
    let viewport = builder.viewport();
    let map = viewport.canvas_to_screen * Mat3::from_scale(viewport.canvas_size);
    let mut overlay = Overlay::default();
    overlay.layer(
        move |canvas| {
            draw_rect(
                canvas,
                item,
                Rect::from_min_size(Vec2::ZERO, size),
                selection_color(),
            )
        },
        move |input| {
            let screen = input.sample.position;
            if !item_contains(item, size, screen) {
                return None;
            }
            Some((normalized_point(map, Vec2::ONE, screen)?, Cursor::Crosshair))
        },
        move |origin, input| bind(origin, input, map),
    );
    Some((overlay, map))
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
    let mut overlay = Overlay::default();
    point_handle(
        &mut overlay,
        map * Mat3::from_scale(size),
        builder,
        field,
        selection_color,
        move |m| Some(get_mut(m)),
    );
    Some(Box::new(DragProvider::new(target, overlay)))
}

/// Bind a timeline position to a draggable handle. The model lookup is
/// captured by the control, so the UI has no knowledge of IDs or collections.
pub fn point_handle<M: 'static>(
    overlay: &mut Overlay<Gesture<M>>,
    map: Mat3,
    builder: &impl PreviewBuilder,
    value: &TimelineValue<Vec2>,
    color: impl Fn() -> Color + 'static,
    field: impl Fn(&mut M) -> Option<&mut TimelineValue<Vec2>> + Copy + 'static,
) {
    overlay.handle(
        map,
        builder.resolve(value),
        color,
        editable(value),
        move |position| {
            Gesture::drag(move |model, time, context, screen| {
                let Some(next) = normalized_point(map, Vec2::ONE, screen) else {
                    return false;
                };
                let Some(field) = field(model) else {
                    return false;
                };
                if !set_vec2(field, time, next) {
                    return false;
                }
                position.set(field.value_at(context.local_time()));
                true
            })
        },
    );
}

pub struct Spoke {
    pub offset: Vec2,
    pub color: Color,
    pub cursor: Cursor,
    pub editable: bool,
}

pub fn spokes_preview<M: Clone + 'static, S: 'static, const N: usize>(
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
    impl<M: Clone + 'static, S: 'static, const N: usize> DragPreview for SpokesCtrl<M, S, N> {
        type Target = M;
        type Drag = usize;
        fn draw(
            &mut self,
            painter: &PreviewCanvas,
            _context: &dyn PreviewContext,
            _drag: Option<&Self::Drag>,
        ) {
            let center = self.size * 0.5;
            let origin = self.map.transform_point2(center);
            for spoke in (self.spokes)(&self.state, self.size) {
                let tip = self.map.transform_point2(center + spoke.offset);
                draw_line(painter, origin, tip, spoke.color);
                draw_handle(painter, tip, spoke.color);
            }
        }
        fn hit(
            &self,
            input: PointerInput,
            _context: &dyn PreviewContext,
        ) -> Option<(usize, Cursor)> {
            let point = input.sample.position;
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
            drag: &PointerDrag<Self::Drag>,
            _modifiers: Modifiers,
            _context: &dyn PreviewContext,
            target: PreviewTarget,
            edits: &mut dyn PreviewEditSink,
        ) -> bool {
            let i = drag.state;
            let Some(local) = inverse_point(self.map, drag.position) else {
                return false;
            };
            let time = edits.keyframe_time();
            let modifier = target_mut::<M>(edits, target);
            (self.drag)(
                &mut self.state,
                i,
                local - self.size * 0.5,
                self.size,
                modifier,
                time,
            )
        }
    }
    Some(Box::new(DragProvider::new(
        target,
        SpokesCtrl {
            map,
            size,
            state,
            spokes,
            drag,
        },
    )))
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
    spokes_preview::<M, _, _>(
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
    spokes_preview::<M, _, _>(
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
    edit_curve_value(
        value,
        time,
        next,
        equal,
        CurveEditPolicy {
            unchanged_keyframe_is_noop: true,
            insert: CurveKeyframeInsert::InheritPreviousInterpolation,
        },
    )
}
