use crate::timeline_value::*;
use crate::{Color, Time, VideoSampleMethod};
use hashbrown::HashSet;
use panko::{Vec2, Vec3};
use uuid::Uuid;

pub type KeyframeSpan = Option<(Time, Time)>;

pub trait ModifierModel {
    fn display_name(&self) -> &'static str;
    fn keywords(&self) -> &'static [&'static str] {
        &[]
    }
    fn ensure_ids(&mut self, seen: &mut HashSet<Uuid>);
    fn keyframe_span(&self) -> KeyframeSpan;
    fn number(&self, _id: Uuid) -> Option<&TimelineValue<f32>> {
        None
    }
    fn number_mut(&mut self, _id: Uuid) -> Option<&mut TimelineValue<f32>> {
        None
    }
    fn number2(&self, _id: Uuid) -> Option<&TimelineValue<panko::Vec2>> {
        None
    }
    fn number2_mut(&mut self, _id: Uuid) -> Option<&mut TimelineValue<panko::Vec2>> {
        None
    }
    fn number3(&self, _id: Uuid) -> Option<&TimelineValue<panko::Vec3>> {
        None
    }
    fn number3_mut(&mut self, _id: Uuid) -> Option<&mut TimelineValue<panko::Vec3>> {
        None
    }
    fn color(&self, _id: Uuid) -> Option<&TimelineValue<Color<u8>>> {
        None
    }
    fn color_mut(&mut self, _id: Uuid) -> Option<&mut TimelineValue<Color<u8>>> {
        None
    }
    fn text(&self, _id: Uuid) -> Option<&TimelineValue<String>> {
        None
    }
    fn text_mut(&mut self, _id: Uuid) -> Option<&mut TimelineValue<String>> {
        None
    }
    fn integer(&self, _id: Uuid) -> Option<&TimelineValue<u32>> {
        None
    }
    fn integer_mut(&mut self, _id: Uuid) -> Option<&mut TimelineValue<u32>> {
        None
    }
    fn sample_method(&self, _id: Uuid) -> Option<&TimelineValue<VideoSampleMethod>> {
        None
    }
    fn sample_method_mut(&mut self, _id: Uuid) -> Option<&mut TimelineValue<VideoSampleMethod>> {
        None
    }
    fn params(&self) -> Vec<crate::Param<'_>> {
        Vec::new()
    }
}

impl<T: ModifierModel + ?Sized> ModifierModel for Box<T> {
    fn display_name(&self) -> &'static str {
        (**self).display_name()
    }

    fn keywords(&self) -> &'static [&'static str] {
        (**self).keywords()
    }

    fn ensure_ids(&mut self, seen: &mut HashSet<Uuid>) {
        (**self).ensure_ids(seen)
    }

    fn keyframe_span(&self) -> KeyframeSpan {
        (**self).keyframe_span()
    }

    fn number(&self, id: Uuid) -> Option<&TimelineValue<f32>> {
        (**self).number(id)
    }

    fn number_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<f32>> {
        (**self).number_mut(id)
    }

    fn number2(&self, id: Uuid) -> Option<&TimelineValue<Vec2>> {
        (**self).number2(id)
    }

    fn number2_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<Vec2>> {
        (**self).number2_mut(id)
    }

    fn number3(&self, id: Uuid) -> Option<&TimelineValue<Vec3>> {
        (**self).number3(id)
    }

    fn number3_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<Vec3>> {
        (**self).number3_mut(id)
    }

    fn color(&self, id: Uuid) -> Option<&TimelineValue<Color<u8>>> {
        (**self).color(id)
    }

    fn color_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<Color<u8>>> {
        (**self).color_mut(id)
    }

    fn text(&self, id: Uuid) -> Option<&TimelineValue<String>> {
        (**self).text(id)
    }

    fn text_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<String>> {
        (**self).text_mut(id)
    }

    fn integer(&self, id: Uuid) -> Option<&TimelineValue<u32>> {
        (**self).integer(id)
    }

    fn integer_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<u32>> {
        (**self).integer_mut(id)
    }

    fn sample_method(&self, id: Uuid) -> Option<&TimelineValue<VideoSampleMethod>> {
        (**self).sample_method(id)
    }

    fn sample_method_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<VideoSampleMethod>> {
        (**self).sample_method_mut(id)
    }

    fn params(&self) -> Vec<crate::Param<'_>> {
        (**self).params()
    }
}

pub trait TimelineValueModel<T: TimelineValueType> {
    fn timeline_value(&self, id: Uuid) -> Option<&TimelineValue<T>>;
    fn timeline_value_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<T>>;
}

macro_rules! model_access {
    ($ty:ty, $get:ident, $get_mut:ident) => {
        impl<M: ModifierModel> TimelineValueModel<$ty> for M {
            fn timeline_value(&self, id: Uuid) -> Option<&TimelineValue<$ty>> {
                self.$get(id)
            }

            fn timeline_value_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<$ty>> {
                self.$get_mut(id)
            }
        }
    };
}

model_access!(f32, number, number_mut);
model_access!(Vec2, number2, number2_mut);
model_access!(Vec3, number3, number3_mut);
model_access!(u32, integer, integer_mut);
model_access!(VideoSampleMethod, sample_method, sample_method_mut);
model_access!(String, text, text_mut);
model_access!(Color<u8>, color, color_mut);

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
    if let Some(value) = &mut value.expression {
        ensure_unique_id(&mut value.id, seen);
    }
    if let TimelineBase::Keyframes(values) = &mut value.base {
        for value in values {
            ensure_unique_id(value.id_mut(), seen);
        }
    }
}

pub fn timeline_value_span<T: TimelineValueType>(value: &TimelineValue<T>) -> KeyframeSpan {
    match &value.base {
        TimelineBase::Const(_) => None,
        TimelineBase::Keyframes(values) => endpoint_span(values.iter().map(TimelineKeyframe::time)),
    }
}
pub fn combine(spans: impl IntoIterator<Item = KeyframeSpan>) -> KeyframeSpan {
    endpoint_span(
        spans
            .into_iter()
            .flatten()
            .flat_map(|(start, end)| [start, end]),
    )
}
fn endpoint_span(times: impl IntoIterator<Item = Time>) -> KeyframeSpan {
    let mut times = times.into_iter();
    let first = times.next()?;
    Some(times.fold((first, first), |(start, end), time| {
        (start.min(time), end.max(time))
    }))
}

#[macro_export]
macro_rules! impl_modifier_model {
    (
        $ty:ty,
        $name:expr
        $(, keywords: [$($kw:expr),* $(,)?])?
        $(, number: [$($($f32_f:ident).+),* $(,)?])?
        $(, number2: [$($($v2_f:ident).+),* $(,)?])?
        $(, number3: [$($($v3_f:ident).+),* $(,)?])?
        $(, color: [$($($col_f:ident).+),* $(,)?])?
        $(, color_vec: [$($($colv_f:ident).+),* $(,)?])?
        $(, text: [$($($txt_f:ident).+),* $(,)?])?
        $(, integer: [$($($u32_f:ident).+),* $(,)?])?
        $(, sample_method: [$($($sm_f:ident).+),* $(,)?])?
        $(, other: [$($($oth_f:ident).+),* $(,)?])?
        $(,)?
    ) => {
        impl $crate::modifier_model::ModifierModel for $ty {
            fn display_name(&self) -> &'static str {
                $name
            }
            $(
                fn keywords(&self) -> &'static [&'static str] {
                    &[$($kw),*]
                }
            )?
            #[allow(unused_variables)]
            fn ensure_ids(&mut self, seen: &mut hashbrown::HashSet<uuid::Uuid>) {
                $($($crate::modifier_model::ensure_timeline_value_ids(&mut self.$($f32_f).+, seen);)*)?
                $($($crate::modifier_model::ensure_timeline_value_ids(&mut self.$($v2_f).+, seen);)*)?
                $($($crate::modifier_model::ensure_timeline_value_ids(&mut self.$($v3_f).+, seen);)*)?
                $($($crate::modifier_model::ensure_timeline_value_ids(&mut self.$($col_f).+, seen);)*)?
                $($(for v in &mut self.$($colv_f).+ { $crate::modifier_model::ensure_timeline_value_ids(v, seen); })*)?
                $($($crate::modifier_model::ensure_timeline_value_ids(&mut self.$($txt_f).+, seen);)*)?
                $($($crate::modifier_model::ensure_timeline_value_ids(&mut self.$($u32_f).+, seen);)*)?
                $($($crate::modifier_model::ensure_timeline_value_ids(&mut self.$($sm_f).+, seen);)*)?
                $($($crate::modifier_model::ensure_timeline_value_ids(&mut self.$($oth_f).+, seen);)*)?
            }
            fn keyframe_span(&self) -> $crate::modifier_model::KeyframeSpan {
                $crate::modifier_model::combine(
                    [
                        $($($crate::modifier_model::timeline_value_span(&self.$($f32_f).+),)*)?
                        $($($crate::modifier_model::timeline_value_span(&self.$($v2_f).+),)*)?
                        $($($crate::modifier_model::timeline_value_span(&self.$($v3_f).+),)*)?
                        $($($crate::modifier_model::timeline_value_span(&self.$($col_f).+),)*)?
                        $($($crate::modifier_model::timeline_value_span(&self.$($txt_f).+),)*)?
                        $($($crate::modifier_model::timeline_value_span(&self.$($u32_f).+),)*)?
                        $($($crate::modifier_model::timeline_value_span(&self.$($sm_f).+),)*)?
                        $($($crate::modifier_model::timeline_value_span(&self.$($oth_f).+),)*)?
                    ]
                    .into_iter()
                    $($(.chain(self.$($colv_f).+.iter().map($crate::modifier_model::timeline_value_span)))*)?,
                )
            }
            $(
                fn number(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<f32>> {
                    [$(&self.$($f32_f).+),*].into_iter().find(|v| v.id == id)
                }
                fn number_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<f32>> {
                    [$(&mut self.$($f32_f).+),*].into_iter().find(|v| v.id == id)
                }
            )?
            $(
                fn number2(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<panko::Vec2>> {
                    [$(&self.$($v2_f).+),*].into_iter().find(|v| v.id == id)
                }
                fn number2_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<panko::Vec2>> {
                    [$(&mut self.$($v2_f).+),*].into_iter().find(|v| v.id == id)
                }
            )?
            $(
                fn number3(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<panko::Vec3>> {
                    [$(&self.$($v3_f).+),*].into_iter().find(|v| v.id == id)
                }
                fn number3_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<panko::Vec3>> {
                    [$(&mut self.$($v3_f).+),*].into_iter().find(|v| v.id == id)
                }
            )?
            $(
                fn color(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<$crate::Color<u8>>> {
                    [$(&self.$($col_f).+),*].into_iter().find(|v| v.id == id)
                }
                fn color_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<$crate::Color<u8>>> {
                    [$(&mut self.$($col_f).+),*].into_iter().find(|v| v.id == id)
                }
            )?
            $(
                fn color(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<$crate::Color<u8>>> {
                    std::iter::empty()$(.chain(self.$($colv_f).+.iter()))*.find(|v| v.id == id)
                }
                fn color_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<$crate::Color<u8>>> {
                    std::iter::empty()$(.chain(self.$($colv_f).+.iter_mut()))*.find(|v| v.id == id)
                }
            )?
            $(
                fn text(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<String>> {
                    [$(&self.$($txt_f).+),*].into_iter().find(|v| v.id == id)
                }
                fn text_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<String>> {
                    [$(&mut self.$($txt_f).+),*].into_iter().find(|v| v.id == id)
                }
            )?
            $(
                fn integer(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<u32>> {
                    [$(&self.$($u32_f).+),*].into_iter().find(|v| v.id == id)
                }
                fn integer_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<u32>> {
                    [$(&mut self.$($u32_f).+),*].into_iter().find(|v| v.id == id)
                }
            )?
            $(
                fn sample_method(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<$crate::VideoSampleMethod>> {
                    [$(&self.$($sm_f).+),*].into_iter().find(|v| v.id == id)
                }
                fn sample_method_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<$crate::VideoSampleMethod>> {
                    [$(&mut self.$($sm_f).+),*].into_iter().find(|v| v.id == id)
                }
            )?
        }
    };
}

#[macro_export]
macro_rules! impl_modifier_model_enum {
    ($name:ty, $($variant:ident),+ $(,)?) => {
        impl $name {
            fn model(&self) -> &dyn $crate::modifier_model::ModifierModel {
                match self { $(Self::$variant(value) => value),+ }
            }

            fn model_mut(&mut self) -> &mut dyn $crate::modifier_model::ModifierModel {
                match self { $(Self::$variant(value) => value),+ }
            }
        }

        impl $crate::modifier_model::ModifierModel for $name {
            fn display_name(&self) -> &'static str {
                self.model().display_name()
            }
            fn keywords(&self) -> &'static [&'static str] {
                self.model().keywords()
            }
            #[allow(unused_variables)]
            fn ensure_ids(&mut self, seen: &mut hashbrown::HashSet<uuid::Uuid>) {
                self.model_mut().ensure_ids(seen)
            }
            fn keyframe_span(&self) -> $crate::modifier_model::KeyframeSpan {
                self.model().keyframe_span()
            }
            fn number(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<f32>> {
                self.model().number(id)
            }
            fn number_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<f32>> {
                self.model_mut().number_mut(id)
            }
            fn number2(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<panko::Vec2>> {
                self.model().number2(id)
            }
            fn number2_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<panko::Vec2>> {
                self.model_mut().number2_mut(id)
            }
            fn number3(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<panko::Vec3>> {
                self.model().number3(id)
            }
            fn number3_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<panko::Vec3>> {
                self.model_mut().number3_mut(id)
            }
            fn color(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<$crate::Color<u8>>> {
                self.model().color(id)
            }
            fn color_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<$crate::Color<u8>>> {
                self.model_mut().color_mut(id)
            }
            fn text(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<String>> {
                self.model().text(id)
            }
            fn text_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<String>> {
                self.model_mut().text_mut(id)
            }
            fn integer(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<u32>> {
                self.model().integer(id)
            }
            fn integer_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<u32>> {
                self.model_mut().integer_mut(id)
            }
            fn sample_method(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<$crate::VideoSampleMethod>> {
                self.model().sample_method(id)
            }
            fn sample_method_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<$crate::VideoSampleMethod>> {
                self.model_mut().sample_method_mut(id)
            }
            fn params(&self) -> Vec<$crate::Param<'_>> {
                self.model().params()
            }
        }
    };
}

/// Declare one or more modifier structs together with `Default` and `ModifierModel`
/// in a single concise definition.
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
                @nums [] @v2 [] @v3 [] @cols [] @txts [] @ints [] @sms [] @oths []
                @rest $($fields)*
            }
        )+
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __define_modifier_parse {
    // Base case: emit struct, Default, and ModifierModel.
    (
        @struct [$(#[$meta:meta])*] $name:ident ($display:expr, [$($kw:expr),*]) [$(($pself:ident) => $pbody:expr)?]
        @fields [$( ( [$(#[$fmeta:meta])*] $fname:ident : $fty:ty = $fdef:expr ) )*]
        @nums [$($num:ident)*]
        @v2 [$($v2:ident)*]
        @v3 [$($v3:ident)*]
        @cols [$($col:ident)*]
        @txts [$($txt:ident)*]
        @ints [$($int:ident)*]
        @sms [$($sm:ident)*]
        @oths [$($oth:ident)*]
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

        impl $crate::modifier_model::ModifierModel for $name {
            fn display_name(&self) -> &'static str {
                $display
            }
            fn keywords(&self) -> &'static [&'static str] {
                &[$($kw),*]
            }
            #[allow(unused_variables)]
            fn ensure_ids(&mut self, seen: &mut hashbrown::HashSet<uuid::Uuid>) {
                $($crate::modifier_model::ensure_timeline_value_ids(&mut self.$num, seen);)*
                $($crate::modifier_model::ensure_timeline_value_ids(&mut self.$v2, seen);)*
                $($crate::modifier_model::ensure_timeline_value_ids(&mut self.$v3, seen);)*
                $($crate::modifier_model::ensure_timeline_value_ids(&mut self.$col, seen);)*
                $($crate::modifier_model::ensure_timeline_value_ids(&mut self.$txt, seen);)*
                $($crate::modifier_model::ensure_timeline_value_ids(&mut self.$int, seen);)*
                $($crate::modifier_model::ensure_timeline_value_ids(&mut self.$sm, seen);)*
                $($crate::modifier_model::ensure_timeline_value_ids(&mut self.$oth, seen);)*
            }
            fn keyframe_span(&self) -> $crate::modifier_model::KeyframeSpan {
                $crate::modifier_model::combine([
                    $($crate::modifier_model::timeline_value_span(&self.$num),)*
                    $($crate::modifier_model::timeline_value_span(&self.$v2),)*
                    $($crate::modifier_model::timeline_value_span(&self.$v3),)*
                    $($crate::modifier_model::timeline_value_span(&self.$col),)*
                    $($crate::modifier_model::timeline_value_span(&self.$txt),)*
                    $($crate::modifier_model::timeline_value_span(&self.$int),)*
                    $($crate::modifier_model::timeline_value_span(&self.$sm),)*
                    $($crate::modifier_model::timeline_value_span(&self.$oth),)*
                ])
            }
            $crate::__define_modifier_lookup!(number, number_mut, f32, [$($num)*]);
            $crate::__define_modifier_lookup!(number2, number2_mut, panko::Vec2, [$($v2)*]);
            $crate::__define_modifier_lookup!(number3, number3_mut, panko::Vec3, [$($v3)*]);
            $crate::__define_modifier_lookup!(color, color_mut, $crate::Color<u8>, [$($col)*]);
            $crate::__define_modifier_lookup!(text, text_mut, String, [$($txt)*]);
            $crate::__define_modifier_lookup!(integer, integer_mut, u32, [$($int)*]);
            $crate::__define_modifier_lookup!(sample_method, sample_method_mut, $crate::VideoSampleMethod, [$($sm)*]);
            $(
                fn params(&$pself) -> Vec<$crate::Param<'_>> {
                    $pbody
                }
            )?
        }
    };

    // number field
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums [$($num:ident)*] @v2 $v2:tt @v3 $v3:tt @cols $cols:tt @txts $txts:tt @ints $ints:tt @sms $sms:tt @oths $oths:tt
        @rest $(#[$fmeta:meta])* number $fname:ident = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<f32> = $crate::timeline_value::TimelineValue::new_const($fdef) )]
            @nums [$($num)* $fname] @v2 $v2 @v3 $v3 @cols $cols @txts $txts @ints $ints @sms $sms @oths $oths
            @rest $($($rest)*)?
        }
    };
    // number2 field
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums $nums:tt @v2 [$($v2:ident)*] @v3 $v3:tt @cols $cols:tt @txts $txts:tt @ints $ints:tt @sms $sms:tt @oths $oths:tt
        @rest $(#[$fmeta:meta])* number2 $fname:ident = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<panko::Vec2> = $crate::timeline_value::TimelineValue::new_const($fdef) )]
            @nums $nums @v2 [$($v2)* $fname] @v3 $v3 @cols $cols @txts $txts @ints $ints @sms $sms @oths $oths
            @rest $($($rest)*)?
        }
    };
    // number3 field
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums $nums:tt @v2 $v2:tt @v3 [$($v3:ident)*] @cols $cols:tt @txts $txts:tt @ints $ints:tt @sms $sms:tt @oths $oths:tt
        @rest $(#[$fmeta:meta])* number3 $fname:ident = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<panko::Vec3> = $crate::timeline_value::TimelineValue::new_const($fdef) )]
            @nums $nums @v2 $v2 @v3 [$($v3)* $fname] @cols $cols @txts $txts @ints $ints @sms $sms @oths $oths
            @rest $($($rest)*)?
        }
    };
    // color field
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums $nums:tt @v2 $v2:tt @v3 $v3:tt @cols [$($col:ident)*] @txts $txts:tt @ints $ints:tt @sms $sms:tt @oths $oths:tt
        @rest $(#[$fmeta:meta])* color $fname:ident = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<$crate::Color<u8>> = $crate::timeline_value::TimelineValue::new_const($fdef) )]
            @nums $nums @v2 $v2 @v3 $v3 @cols [$($col)* $fname] @txts $txts @ints $ints @sms $sms @oths $oths
            @rest $($($rest)*)?
        }
    };
    // text field
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums $nums:tt @v2 $v2:tt @v3 $v3:tt @cols $cols:tt @txts [$($txt:ident)*] @ints $ints:tt @sms $sms:tt @oths $oths:tt
        @rest $(#[$fmeta:meta])* text $fname:ident = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<String> = $crate::timeline_value::TimelineValue::new_const($fdef) )]
            @nums $nums @v2 $v2 @v3 $v3 @cols $cols @txts [$($txt)* $fname] @ints $ints @sms $sms @oths $oths
            @rest $($($rest)*)?
        }
    };
    // integer field
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums $nums:tt @v2 $v2:tt @v3 $v3:tt @cols $cols:tt @txts $txts:tt @ints [$($int:ident)*] @sms $sms:tt @oths $oths:tt
        @rest $(#[$fmeta:meta])* integer $fname:ident = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<u32> = $crate::timeline_value::TimelineValue::new_const($fdef) )]
            @nums $nums @v2 $v2 @v3 $v3 @cols $cols @txts $txts @ints [$($int)* $fname] @sms $sms @oths $oths
            @rest $($($rest)*)?
        }
    };
    // sample_method field
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums $nums:tt @v2 $v2:tt @v3 $v3:tt @cols $cols:tt @txts $txts:tt @ints $ints:tt @sms [$($sm:ident)*] @oths $oths:tt
        @rest $(#[$fmeta:meta])* sample_method $fname:ident = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<$crate::VideoSampleMethod> = $crate::timeline_value::TimelineValue::new_const($fdef) )]
            @nums $nums @v2 $v2 @v3 $v3 @cols $cols @txts $txts @ints $ints @sms [$($sm)* $fname] @oths $oths
            @rest $($($rest)*)?
        }
    };
    // other timeline field (e.g. enum wrapped in TimelineValue<T>)
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums $nums:tt @v2 $v2:tt @v3 $v3:tt @cols $cols:tt @txts $txts:tt @ints $ints:tt @sms $sms:tt @oths [$($oth:ident)*]
        @rest $(#[$fmeta:meta])* other $fname:ident : $fty:ty = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $crate::timeline_value::TimelineValue<$fty> = $crate::timeline_value::TimelineValue::new_const($fdef) )]
            @nums $nums @v2 $v2 @v3 $v3 @cols $cols @txts $txts @ints $ints @sms $sms @oths [$($oth)* $fname]
            @rest $($($rest)*)?
        }
    };
    // plain non-timeline field
    (
        @struct $hdr:tt $name:ident $meta:tt $params:tt
        @fields [$($fields:tt)*]
        @nums $nums:tt @v2 $v2:tt @v3 $v3:tt @cols $cols:tt @txts $txts:tt @ints $ints:tt @sms $sms:tt @oths $oths:tt
        @rest $(#[$fmeta:meta])* plain $fname:ident : $fty:ty = $fdef:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__define_modifier_parse! {
            @struct $hdr $name $meta $params
            @fields [$($fields)* ( [$(#[$fmeta])*] $fname : $fty = $fdef )]
            @nums $nums @v2 $v2 @v3 $v3 @cols $cols @txts $txts @ints $ints @sms $sms @oths $oths
            @rest $($($rest)*)?
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __define_modifier_lookup {
    ($get:ident, $get_mut:ident, $ty:ty, []) => {};
    ($get:ident, $get_mut:ident, $ty:ty, [$($field:ident)+]) => {
        fn $get(&self, id: uuid::Uuid) -> Option<&$crate::timeline_value::TimelineValue<$ty>> {
            [$(&self.$field),+].into_iter().find(|v| v.id == id)
        }
        fn $get_mut(&mut self, id: uuid::Uuid) -> Option<&mut $crate::timeline_value::TimelineValue<$ty>> {
            [$(&mut self.$field),+].into_iter().find(|v| v.id == id)
        }
    };
}

/// Declare a modifier enum together with `CATALOG` and `ModifierModel` forwarding.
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
