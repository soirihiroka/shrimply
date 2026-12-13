use crate::timeline_value::*;
use crate::{Color, VideoSampleMethod};
use panko::{Vec2, Vec3};
use uuid::Uuid;

pub use shrimply_timeline_value::{
    KeyframeSpan, TimelineVisitor, TimelineVisitorMut, VisitTimelines, combine_spans as combine,
    ensure_timeline_value_ids, ensure_unique_id, impl_visit_timelines, timeline_value_span,
};

pub trait ModifierModel: VisitTimelines {
    fn display_name(&self) -> &'static str;
    fn keywords(&self) -> &'static [&'static str] {
        &[]
    }
    fn params(&self) -> Vec<crate::Param<'_>> {
        Vec::new()
    }
    fn number(&self, id: Uuid) -> Option<&TimelineValue<f32>> {
        self.timeline(id)
    }
    fn number_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<f32>> {
        self.timeline_mut(id)
    }
    fn number2(&self, id: Uuid) -> Option<&TimelineValue<Vec2>> {
        self.timeline(id)
    }
    fn number2_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<Vec2>> {
        self.timeline_mut(id)
    }
    fn number3(&self, id: Uuid) -> Option<&TimelineValue<Vec3>> {
        self.timeline(id)
    }
    fn number3_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<Vec3>> {
        self.timeline_mut(id)
    }
    fn color(&self, id: Uuid) -> Option<&TimelineValue<Color<u8>>> {
        self.timeline(id)
    }
    fn color_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<Color<u8>>> {
        self.timeline_mut(id)
    }
    fn text(&self, id: Uuid) -> Option<&TimelineValue<String>> {
        self.timeline(id)
    }
    fn text_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<String>> {
        self.timeline_mut(id)
    }
    fn integer(&self, id: Uuid) -> Option<&TimelineValue<u32>> {
        self.timeline(id)
    }
    fn integer_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<u32>> {
        self.timeline_mut(id)
    }
    fn sample_method(&self, id: Uuid) -> Option<&TimelineValue<VideoSampleMethod>> {
        self.timeline(id)
    }
    fn sample_method_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<VideoSampleMethod>> {
        self.timeline_mut(id)
    }
    fn boolean(&self, id: Uuid) -> Option<&TimelineValue<TimelineBool>> {
        self.timeline(id)
    }
    fn boolean_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<TimelineBool>> {
        self.timeline_mut(id)
    }
}

impl<T: ModifierModel + ?Sized> ModifierModel for Box<T> {
    fn display_name(&self) -> &'static str {
        (**self).display_name()
    }
    fn keywords(&self) -> &'static [&'static str] {
        (**self).keywords()
    }
    fn params(&self) -> Vec<crate::Param<'_>> {
        (**self).params()
    }
}

pub trait TimelineValueModel<T: TimelineValueType> {
    fn timeline_value(&self, id: Uuid) -> Option<&TimelineValue<T>>;
    fn timeline_value_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<T>>;
}

impl<M: VisitTimelines, T: TimelineValueType + 'static> TimelineValueModel<T> for M {
    fn timeline_value(&self, id: Uuid) -> Option<&TimelineValue<T>> {
        self.timeline(id)
    }
    fn timeline_value_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<T>> {
        self.timeline_mut(id)
    }
}

#[macro_export]
macro_rules! impl_modifier_model {
    (
        $ty:ty,
        $name:expr,
        keywords: [$($kw:expr),* $(,)?]
        $(, $bucket:ident : [$($($field:ident).+),* $(,)?])*
        $(,)?
    ) => {
        $crate::modifier_model::impl_visit_timelines!(
            $ty,
            fields: [$($($($field).+),*),*]
        );

        impl $crate::modifier_model::ModifierModel for $ty {
            fn display_name(&self) -> &'static str {
                $name
            }
            fn keywords(&self) -> &'static [&'static str] {
                &[$($kw),*]
            }
        }
    };
    (
        $ty:ty,
        $name:expr
        $(, $bucket:ident : [$($($field:ident).+),* $(,)?])*
        $(,)?
    ) => {
        $crate::modifier_model::impl_visit_timelines!(
            $ty,
            fields: [$($($($field).+),*),*]
        );

        impl $crate::modifier_model::ModifierModel for $ty {
            fn display_name(&self) -> &'static str {
                $name
            }
        }
    };
}

#[macro_export]
macro_rules! impl_modifier_model_enum {
    ($name:ty, $($variant:ident),+ $(,)?) => {
        impl $crate::modifier_model::VisitTimelines for $name {
            fn visit_timelines<'a, V: $crate::modifier_model::TimelineVisitor<'a>>(&'a self, v: &mut V) {
                match self { $(Self::$variant(value) => value.visit_timelines(v)),+ }
            }
            fn visit_timelines_mut<'a, V: $crate::modifier_model::TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
                match self { $(Self::$variant(value) => value.visit_timelines_mut(v)),+ }
            }
        }

        impl $crate::modifier_model::ModifierModel for $name {
            fn display_name(&self) -> &'static str {
                match self { $(Self::$variant(value) => $crate::modifier_model::ModifierModel::display_name(value)),+ }
            }
            fn keywords(&self) -> &'static [&'static str] {
                match self { $(Self::$variant(value) => $crate::modifier_model::ModifierModel::keywords(value)),+ }
            }
            fn params(&self) -> Vec<$crate::Param<'_>> {
                match self { $(Self::$variant(value) => $crate::modifier_model::ModifierModel::params(value)),+ }
            }
        }
    };
}

/// Declare one or more modifier structs together with `Default`, `VisitTimelines`,
/// and `ModifierModel` in a single concise definition.
#[macro_export]
macro_rules! define_modifier {
    ($(
        $(#[$meta:meta])*
        pub struct $name:ident ($display:expr $(, [$($kw:expr),* $(,)?])?) {
            $($fields:tt)*
        }
        $(params($pself:ident) => $pbody:expr;)?
    )+) => {
        $(
            $crate::__define_modifier_parse! {
                @struct [$(#[$meta])*] $name ($display, [$($($kw),*)?]) [$(($pself) => $pbody)?]
                @fields []
                @tl []
                @rest $($fields)*
            }
        )+
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __define_modifier_parse {
    (
        @struct [$(#[$meta:meta])*] $name:ident ($display:expr, [$($kw:expr),*]) [$(($pself:ident) => $pbody:expr)?]
        @fields [$( ( [$(#[$fmeta:meta])*] $fname:ident : $fty:ty = $fdef:expr ) )*]
        @tl [$($tl:ident)*]
        @rest
    ) => {
        #[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
        $(#[$meta])*
        pub struct $name {
            $(
                $(#[$fmeta])*
                pub $fname: $fty,
            )*
        }

        impl Default for $name {
            fn default() -> Self {
                Self {
                    $($fname: $fdef,)*
                }
            }
        }

        $crate::modifier_model::impl_visit_timelines!($name, fields: [$($tl),*]);

        impl $crate::modifier_model::ModifierModel for $name {
            fn display_name(&self) -> &'static str {
                $display
            }
            fn keywords(&self) -> &'static [&'static str] {
                &[$($kw),*]
            }
            $(
                fn params(&$pself) -> Vec<$crate::Param<'_>> {
                    $pbody
                }
            )?
        }
    };

    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* number $fname:ident = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<f32> = $crate::timeline_value::TimelineValue::new_const($fdef))]
            @tl [$($tl)* $fname] @rest $($($rest)*)?
        }
    };
    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* number2 $fname:ident = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<panko::Vec2> = $crate::timeline_value::TimelineValue::new_const($fdef))]
            @tl [$($tl)* $fname] @rest $($($rest)*)?
        }
    };
    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* number3 $fname:ident = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<panko::Vec3> = $crate::timeline_value::TimelineValue::new_const($fdef))]
            @tl [$($tl)* $fname] @rest $($($rest)*)?
        }
    };
    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* color $fname:ident = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<$crate::Color<u8>> = $crate::timeline_value::TimelineValue::new_const($fdef))]
            @tl [$($tl)* $fname] @rest $($($rest)*)?
        }
    };
    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* text $fname:ident = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<String> = $crate::timeline_value::TimelineValue::new_const($fdef))]
            @tl [$($tl)* $fname] @rest $($($rest)*)?
        }
    };
    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* integer $fname:ident = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<u32> = $crate::timeline_value::TimelineValue::new_const($fdef))]
            @tl [$($tl)* $fname] @rest $($($rest)*)?
        }
    };
    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* sample_method $fname:ident = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<$crate::VideoSampleMethod> = $crate::timeline_value::TimelineValue::new_const($fdef))]
            @tl [$($tl)* $fname] @rest $($($rest)*)?
        }
    };
    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* other $fname:ident : $fty:ty = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<$fty> = $crate::timeline_value::TimelineValue::new_const($fdef))]
            @tl [$($tl)* $fname] @rest $($($rest)*)?
        }
    };
    (@struct $hdr:tt $name:ident $meta:tt $params:tt @fields [$($fields:tt)*] @tl [$($tl:ident)*]
     @rest $(#[$fmeta:meta])* plain $fname:ident : $fty:ty = $fdef:expr $(, $($rest:tt)*)?) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ([$(#[$fmeta])*] $fname : $fty = $fdef)]
            @tl [$($tl)*] @rest $($($rest)*)?
        }
    };
}

/// Declare a modifier enum together with `CATALOG`, `VisitTimelines`, and `ModifierModel`.
/// Prefix variants omitted from `CATALOG` with `#[no_catalog]`.
#[macro_export]
macro_rules! define_modifier_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $($body:tt)*
        }
    ) => {
        $crate::__define_modifier_enum_parse! {
            @hdr [$(#[$meta])*] $name
            @variants []
            @catalog []
            @rest $($body)*
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __define_modifier_enum_parse {
    (
        @hdr [$(#[$meta:meta])*] $name:ident
        @variants [$( $var:ident ($ty:ty) )*]
        @catalog [$($cat:ident)*]
        @rest
    ) => {
        #[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
        $(#[$meta])*
        pub enum $name {
            $($var($ty),)*
        }

        impl $name {
            pub const CATALOG: &[fn() -> Self] = &[
                $(|| Self::$cat(Default::default()),)*
            ];

            pub fn default_same_kind(&self) -> Self {
                match self {
                    $(Self::$var(_) => Self::$var(Default::default()),)*
                }
            }
        }

        $crate::impl_modifier_model_enum!($name, $($var),*);
    };
    (
        @hdr $hdr:tt $name:ident
        @variants [$($vars:tt)*]
        @catalog [$($cat:ident)*]
        @rest #[no_catalog] $var:ident ($ty:ty) $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_enum_parse! {
            @hdr $hdr $name
            @variants [$($vars)* $var ($ty)]
            @catalog [$($cat)*]
            @rest $($($rest)*)?
        }
    };
    (
        @hdr $hdr:tt $name:ident
        @variants [$($vars:tt)*]
        @catalog [$($cat:ident)*]
        @rest $var:ident ($ty:ty) $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_enum_parse! {
            @hdr $hdr $name
            @variants [$($vars)* $var ($ty)]
            @catalog [$($cat)* $var]
            @rest $($($rest)*)?
        }
    };
}
