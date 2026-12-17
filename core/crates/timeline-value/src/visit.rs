use std::any::Any;

use hashbrown::HashSet;
use uuid::Uuid;

use crate::{Time, TimelineBase, TimelineKeyframe, TimelineValue, TimelineValueType};

pub type KeyframeSpan = Option<(Time, Time)>;

pub trait TimelineVisitor<'a> {
    fn visit<T: TimelineValueType + 'static>(&mut self, value: &'a TimelineValue<T>);
}

pub trait TimelineVisitorMut<'a> {
    fn visit_mut<T: TimelineValueType + 'static>(&mut self, value: &'a mut TimelineValue<T>);
    fn visit_id(&mut self, _id: &mut Uuid) {}
}

pub trait VisitTimelines {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, _v: &mut V) {}
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, _v: &mut V) {}

    fn ensure_ids(&mut self, seen: &mut HashSet<Uuid>) {
        struct EnsureIds<'s>(&'s mut HashSet<Uuid>);
        impl<'a> TimelineVisitorMut<'a> for EnsureIds<'_> {
            fn visit_mut<T: TimelineValueType + 'static>(
                &mut self,
                value: &'a mut TimelineValue<T>,
            ) {
                ensure_timeline_value_ids(value, self.0);
            }
            fn visit_id(&mut self, id: &mut Uuid) {
                ensure_unique_id(id, self.0);
            }
        }
        self.visit_timelines_mut(&mut EnsureIds(seen));
    }

    fn keyframe_span(&self) -> KeyframeSpan {
        struct SpanVisitor(KeyframeSpan);
        impl<'a> TimelineVisitor<'a> for SpanVisitor {
            fn visit<T: TimelineValueType + 'static>(&mut self, value: &'a TimelineValue<T>) {
                if let Some((start, end)) = timeline_value_span(value) {
                    self.0 = Some(match self.0 {
                        Some((s, e)) => (s.min(start), e.max(end)),
                        None => (start, end),
                    });
                }
            }
        }
        let mut visitor = SpanVisitor(None);
        self.visit_timelines(&mut visitor);
        visitor.0
    }

    fn has_keyframes(&self) -> bool {
        struct Has(bool);
        impl<'a> TimelineVisitor<'a> for Has {
            fn visit<T: TimelineValueType + 'static>(&mut self, value: &'a TimelineValue<T>) {
                if matches!(&value.base, TimelineBase::Keyframes(kfs) if !kfs.is_empty()) {
                    self.0 = true;
                }
            }
        }
        let mut v = Has(false);
        self.visit_timelines(&mut v);
        v.0
    }

    fn earliest_keyframe(&self) -> Option<Time> {
        struct Earliest(Option<Time>);
        impl<'a> TimelineVisitor<'a> for Earliest {
            fn visit<T: TimelineValueType + 'static>(&mut self, value: &'a TimelineValue<T>) {
                if let TimelineBase::Keyframes(kfs) = &value.base {
                    for kf in kfs {
                        let t = kf.time();
                        self.0 = Some(self.0.map_or(t, |cur| cur.min(t)));
                    }
                }
            }
        }
        let mut v = Earliest(None);
        self.visit_timelines(&mut v);
        v.0
    }

    fn clear_keyframes_at(&mut self, time: Time) -> bool {
        struct Clear {
            time: Time,
            changed: bool,
        }
        impl<'a> TimelineVisitorMut<'a> for Clear {
            fn visit_mut<T: TimelineValueType + 'static>(
                &mut self,
                value: &'a mut TimelineValue<T>,
            ) {
                if matches!(value.base, TimelineBase::Keyframes(_)) {
                    value.base = TimelineBase::Const(value.value_at(self.time));
                    self.changed = true;
                }
            }
        }
        let mut visitor = Clear {
            time,
            changed: false,
        };
        self.visit_timelines_mut(&mut visitor);
        visitor.changed
    }

    fn shift_keyframes(&mut self, delta: Time) {
        if delta == Time::ZERO {
            return;
        }
        struct Shift(Time);
        impl<'a> TimelineVisitorMut<'a> for Shift {
            fn visit_mut<T: TimelineValueType + 'static>(
                &mut self,
                value: &'a mut TimelineValue<T>,
            ) {
                if let TimelineBase::Keyframes(keyframes) = &mut value.base {
                    for kf in keyframes.iter_mut() {
                        *kf.time_mut() = kf.time().saturating_add(self.0).max(Time::ZERO);
                    }
                }
            }
        }
        self.visit_timelines_mut(&mut Shift(delta));
    }

    fn timeline<T: TimelineValueType + 'static>(&self, id: Uuid) -> Option<&TimelineValue<T>> {
        struct Find<'a, T: TimelineValueType + 'static> {
            id: Uuid,
            found: Option<&'a TimelineValue<T>>,
        }
        impl<'a, T: TimelineValueType + 'static> TimelineVisitor<'a> for Find<'a, T> {
            fn visit<U: TimelineValueType + 'static>(&mut self, value: &'a TimelineValue<U>) {
                if self.found.is_none() && value.id == self.id {
                    self.found = (value as &dyn Any).downcast_ref::<TimelineValue<T>>();
                }
            }
        }
        let mut finder = Find { id, found: None };
        self.visit_timelines(&mut finder);
        finder.found
    }

    fn expression_mut(&mut self, id: Uuid) -> Option<&mut crate::TimelineExpression> {
        struct Find<'a>(Uuid, Option<&'a mut crate::TimelineExpression>);
        impl<'a> TimelineVisitorMut<'a> for Find<'a> {
            fn visit_mut<T: TimelineValueType>(&mut self, value: &'a mut TimelineValue<T>) {
                if self.1.is_none()
                    && let Some(expression) = value.expression.as_mut().filter(|e| e.id == self.0)
                {
                    self.1 = Some(expression);
                }
            }
        }
        let mut find = Find(id, None);
        self.visit_timelines_mut(&mut find);
        find.1
    }

    fn timeline_mut<T: TimelineValueType + 'static>(
        &mut self,
        id: Uuid,
    ) -> Option<&mut TimelineValue<T>> {
        struct FindMut<'a, T: TimelineValueType + 'static> {
            id: Uuid,
            found: Option<&'a mut TimelineValue<T>>,
        }
        impl<'a, T: TimelineValueType + 'static> TimelineVisitorMut<'a> for FindMut<'a, T> {
            fn visit_mut<U: TimelineValueType + 'static>(
                &mut self,
                value: &'a mut TimelineValue<U>,
            ) {
                if self.found.is_none() && value.id == self.id {
                    self.found = (value as &mut dyn Any).downcast_mut::<TimelineValue<T>>();
                }
            }
        }
        let mut finder = FindMut { id, found: None };
        self.visit_timelines_mut(&mut finder);
        finder.found
    }
}

pub fn ensure_unique_id(id: &mut Uuid, seen: &mut HashSet<Uuid>) {
    while id.is_nil() || !seen.insert(*id) {
        *id = Uuid::new_v4();
    }
}

pub fn ensure_timeline_value_ids<T: TimelineValueType>(
    value: &mut TimelineValue<T>,
    seen: &mut HashSet<Uuid>,
) {
    ensure_unique_id(&mut value.id, seen);
    if let Some(expr) = &mut value.expression {
        ensure_unique_id(&mut expr.id, seen);
    }
    if let TimelineBase::Keyframes(values) = &mut value.base {
        for kf in values {
            ensure_unique_id(kf.id_mut(), seen);
        }
    }
}

pub fn timeline_value_span<T: TimelineValueType>(value: &TimelineValue<T>) -> KeyframeSpan {
    let TimelineBase::Keyframes(values) = &value.base else {
        return None;
    };
    let mut times = values.iter().map(TimelineKeyframe::time);
    let first = times.next()?;
    let (start, end) = times.fold((first, first), |(s, e), t| (s.min(t), e.max(t)));
    (end > start).then_some((start, end))
}

pub fn combine_spans(spans: impl IntoIterator<Item = KeyframeSpan>) -> KeyframeSpan {
    let mut result: KeyframeSpan = None;
    for (start, end) in spans.into_iter().flatten() {
        result = Some(match result {
            Some((s, e)) => (s.min(start), e.max(end)),
            None => (start, end),
        });
    }
    result
}

macro_rules! impl_noop_visit {
    ($($ty:ty),+ $(,)?) => {
        $(impl VisitTimelines for $ty {})+
    };
}

impl_noop_visit!(
    bool,
    u8,
    u16,
    u32,
    u64,
    usize,
    i8,
    i16,
    i32,
    i64,
    isize,
    f32,
    f64,
    String,
    std::path::PathBuf,
    panko::Vec2,
    panko::Vec3,
    panko::Color<u8>,
    Uuid,
    Time,
);

impl<T: TimelineValueType + 'static> VisitTimelines for TimelineValue<T> {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        v.visit(self);
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        v.visit_mut(self);
    }
}

impl<T: VisitTimelines + ?Sized> VisitTimelines for Box<T> {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        (**self).visit_timelines(v);
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        (**self).visit_timelines_mut(v);
    }
}

impl<T: VisitTimelines> VisitTimelines for Option<T> {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        if let Some(inner) = self {
            inner.visit_timelines(v);
        }
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        if let Some(inner) = self {
            inner.visit_timelines_mut(v);
        }
    }
}

impl<T: VisitTimelines> VisitTimelines for Vec<T> {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        for item in self {
            item.visit_timelines(v);
        }
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        for item in self {
            item.visit_timelines_mut(v);
        }
    }
}

impl<T: VisitTimelines, const N: usize> VisitTimelines for [T; N] {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        for item in self {
            item.visit_timelines(v);
        }
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        for item in self {
            item.visit_timelines_mut(v);
        }
    }
}

impl<V: VisitTimelines + Default, S: VisitTimelines> VisitTimelines
    for panko_geometry::Transform2D<V, S>
{
    fn visit_timelines<'a, Vis: TimelineVisitor<'a>>(&'a self, v: &mut Vis) {
        self.position.visit_timelines(v);
        self.anchor.visit_timelines(v);
        self.scale.visit_timelines(v);
        self.shear.visit_timelines(v);
        self.rotation_degrees.visit_timelines(v);
    }
    fn visit_timelines_mut<'a, Vis: TimelineVisitorMut<'a>>(&'a mut self, v: &mut Vis) {
        v.visit_id(&mut self.id);
        self.position.visit_timelines_mut(v);
        self.anchor.visit_timelines_mut(v);
        self.scale.visit_timelines_mut(v);
        self.shear.visit_timelines_mut(v);
        self.rotation_degrees.visit_timelines_mut(v);
    }
}

impl<V: VisitTimelines + Default, R: VisitTimelines + Default> VisitTimelines
    for shrimply_transform_3d::Transform3D<V, R>
{
    fn visit_timelines<'a, Vis: TimelineVisitor<'a>>(&'a self, v: &mut Vis) {
        self.position.visit_timelines(v);
        self.anchor.visit_timelines(v);
        self.rotation_degrees.visit_timelines(v);
        self.rotation_order.visit_timelines(v);
        self.scale.visit_timelines(v);
    }
    fn visit_timelines_mut<'a, Vis: TimelineVisitorMut<'a>>(&'a mut self, v: &mut Vis) {
        self.position.visit_timelines_mut(v);
        self.anchor.visit_timelines_mut(v);
        self.rotation_degrees.visit_timelines_mut(v);
        self.rotation_order.visit_timelines_mut(v);
        self.scale.visit_timelines_mut(v);
    }
}

impl<V: VisitTimelines + Default, S: VisitTimelines + shrimply_transform_3d::ScalarValue>
    VisitTimelines for shrimply_transform_3d::Camera3D<V, S>
{
    fn visit_timelines<'a, Vis: TimelineVisitor<'a>>(&'a self, v: &mut Vis) {
        self.position.visit_timelines(v);
        self.rotation_degrees.visit_timelines(v);
        self.vertical_fov_degrees.visit_timelines(v);
        self.orthographic_height.visit_timelines(v);
        self.focus_distance.visit_timelines(v);
        self.f_stop.visit_timelines(v);
        self.exposure_ev.visit_timelines(v);
    }
    fn visit_timelines_mut<'a, Vis: TimelineVisitorMut<'a>>(&'a mut self, v: &mut Vis) {
        self.position.visit_timelines_mut(v);
        self.rotation_degrees.visit_timelines_mut(v);
        self.vertical_fov_degrees.visit_timelines_mut(v);
        self.orthographic_height.visit_timelines_mut(v);
        self.focus_distance.visit_timelines_mut(v);
        self.f_stop.visit_timelines_mut(v);
        self.exposure_ev.visit_timelines_mut(v);
    }
}

#[macro_export]
macro_rules! impl_visit_timelines {
    ($ty:ty $(, ids: [$($($id:ident).+),* $(,)?])? $(, fields: [$($($f:ident).+),* $(,)?])? $(,)?) => {
        impl $crate::VisitTimelines for $ty {
            fn visit_timelines<'a, V: $crate::TimelineVisitor<'a>>(&'a self, _v: &mut V) {
                $($($crate::VisitTimelines::visit_timelines(&self.$($f).+, _v);)*)?
            }
            fn visit_timelines_mut<'a, V: $crate::TimelineVisitorMut<'a>>(&'a mut self, _v: &mut V) {
                $($(_v.visit_id(&mut self.$($id).+);)*)?
                $($($crate::VisitTimelines::visit_timelines_mut(&mut self.$($f).+, _v);)*)?
            }
        }
    };
}

#[macro_export]
macro_rules! timeline_struct {
    (
        $(#[$meta:meta])*
        pub struct $name:ident => $(#[$rmeta:meta])* pub struct $resolved:ident {
            $(
                $(#[$fmeta:meta])*
                $kind:ident $field:ident : $ty:ty $(=> $rty:ty)? = $default:expr
            ),* $(,)?
        }
    ) => {
        $crate::timeline_struct! {
            $(#[$meta])*
            pub struct $name {
                $(
                    $(#[$fmeta])*
                    $kind $field : $ty = $default
                ),*
            }
        }

        $(#[$rmeta])*
        pub struct $resolved {
            $(pub $field: $crate::timeline_struct!(@rty $ty $(=> $rty)?),)*
        }
    };
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $(
                $(#[$fmeta:meta])*
                $kind:ident $field:ident : $ty:ty = $default:expr
            ),* $(,)?
        }
    ) => {
        #[derive(Clone, Debug, ::serde::Serialize, ::serde::Deserialize)]
        $(#[$meta])*
        pub struct $name {
            $(
                $(#[$fmeta])*
                pub $field: $crate::timeline_struct!(@ty $kind $ty),
            )*
        }

        impl Default for $name {
            fn default() -> Self {
                Self {
                    $($field: $crate::timeline_struct!(@default $kind $default),)*
                }
            }
        }

        impl $crate::VisitTimelines for $name {
            fn visit_timelines<'a, V: $crate::TimelineVisitor<'a>>(&'a self, v: &mut V) {
                $($crate::timeline_struct!(@visit self, v, $kind, $field);)*
            }
            fn visit_timelines_mut<'a, V: $crate::TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
                $($crate::timeline_struct!(@visit_mut self, v, $kind, $field);)*
            }
        }
    };
    (@ty tl $ty:ty) => { $crate::TimelineValue<$ty> };
    (@ty sub $ty:ty) => { $ty };
    (@ty plain $ty:ty) => { $ty };
    (@default tl $e:expr) => { $crate::TimelineValue::new_const($e) };
    (@default sub $e:expr) => { $e };
    (@default plain $e:expr) => { $e };
    (@visit $self:ident, $v:ident, plain, $f:ident) => {};
    (@visit $self:ident, $v:ident, $kind:ident, $f:ident) => {
        $crate::VisitTimelines::visit_timelines(&$self.$f, $v);
    };
    (@visit_mut $self:ident, $v:ident, plain, $f:ident) => {};
    (@visit_mut $self:ident, $v:ident, $kind:ident, $f:ident) => {
        $crate::VisitTimelines::visit_timelines_mut(&mut $self.$f, $v);
    };
    (@rty $ty:ty => $rty:ty) => { $rty };
    (@rty $ty:ty) => { $ty };
}
