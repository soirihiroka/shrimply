/// Declarative string-backed choice enum with `VALUES`, `name`, `parse`, and `ty`.
/// Supports optional aliases per variant: `Variant => "canonical" | "alias1" | "alias2"`.
#[allow(unused_macros)]
macro_rules! define_string_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident ($label:expr) {
            $( $(#[$vmeta:meta])* $variant:ident => $str:literal $( | $alias:literal )* ),+ $(,)?
        }
    ) => {
        define_string_enum! {
            $(#[$meta])*
            pub enum $name ($label, VALUES) {
                $( $(#[$vmeta])* $variant => $str $( | $alias )* ),+
            }
        }
    };
    (
        $(#[$meta:meta])*
        pub enum $name:ident ($label:expr, $values:ident) {
            $( $(#[$vmeta:meta])* $variant:ident => $str:literal $( | $alias:literal )* ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        pub enum $name {
            $( $(#[$vmeta])* $variant ),+
        }
        impl $name {
            pub const $values: &'static [(&'static str, Self)] = &[$(($str, Self::$variant)),+];
            #[allow(dead_code)]
            pub const fn name(self) -> &'static str {
                match self {
                    $( Self::$variant => $str ),+
                }
            }
            pub fn ty() -> crate::Type {
                crate::Type::string_choices(Self::$values.iter().map(|(name, _)| *name))
            }
            pub fn parse(value: &str) -> Result<Self, String> {
                match value {
                    $( $str $( | $alias )* => Ok(Self::$variant), )+
                    _ => Err(format!(
                        "unknown {} {value:?}; use {}",
                        $label,
                        Self::$values.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
                    )),
                }
            }
        }
    };
}

/// Declarative native operation enum with `ALL`, `declaration`, `name`, `documentation`, `from_name`.
#[allow(unused_macros)]
macro_rules! define_native_ops {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $( $variant:ident => ($op_name:literal, $doc:literal) ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        pub enum $name {
            $( $variant ),+
        }
        impl $name {
            pub const ALL: [Self; [$( stringify!($variant) ),+].len()] = [$( Self::$variant ),+];
            pub const fn declaration(self) -> (&'static str, &'static str) {
                match self {
                    $( Self::$variant => ($op_name, $doc) ),+
                }
            }
            pub const fn name(self) -> &'static str {
                self.declaration().0
            }
            pub const fn documentation(self) -> &'static str {
                self.declaration().1
            }
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $( $op_name => Some(Self::$variant), )+
                    _ => None,
                }
            }
        }
    };
}

/// Shared `Type::Enum` registry, variant construction, and tag check for `define_native_ops!` enums.
#[allow(unused_macros)]
macro_rules! impl_variant_enum {
    ($op:ident, $name:literal, $prefix:literal, $vis:vis fn $fn_name:ident, $err:literal) => {
        $vis fn $fn_name() -> &'static std::sync::Arc<crate::Type> {
            static TY: std::sync::OnceLock<std::sync::Arc<crate::Type>> = std::sync::OnceLock::new();
            TY.get_or_init(|| {
                std::sync::Arc::new(crate::Type::Enum {
                    name: $name.into(),
                    variants: $op::ALL
                        .into_iter()
                        .map(|op| {
                            (
                                op.tag().into(),
                                op.parameters().into_iter().map(|(_, ty, _)| ty).collect(),
                            )
                        })
                        .collect(),
                })
            })
        }
        impl $op {
            fn tag(self) -> &'static str {
                self.name().strip_prefix($prefix).expect("qualified variant op")
            }
            fn value(self, fields: Vec<crate::Value>) -> crate::Value {
                crate::Value::Variant {
                    ty: $fn_name().clone(),
                    tag: self.tag().into(),
                    fields: fields.into(),
                }
            }
        }
        fn expect_variant(value: &crate::Value) -> Result<(&str, &[crate::Value]), String> {
            match value {
                crate::Value::Variant { ty, tag, fields } if ty.as_ref() == $fn_name().as_ref() => {
                    Ok((tag.as_str(), fields.as_ref()))
                }
                _ => Err($err.into()),
            }
        }
    };
}

#[allow(unused_macros)]
macro_rules! prop_meta {
    (@opt_name _) => { None };
    (@opt_name $s:literal) => { Some($s) };
    (@is_kind plot, plot) => { true };
    (@is_kind code, code) => { true };
    (@is_kind $a:ident, $b:ident) => { false };
    (@code_ty code, ty($t:expr)) => { Some($t) };
    (@code_ty code_input, ty($t:expr)) => { Some($t) };
    (@code_ty $k:ident, $c:ident($($a:tt)*)) => { None };
    (@accepts $p:ident, $ty:ident, ty($t:expr)) => { $t.accepts($ty) };
    (@accepts $p:ident, $ty:ident, exact($t:expr)) => { *$ty == $t };
    (@accepts $p:ident, $ty:ident, scalar($($u:pat_param)|+)) => {
        matches!(crate::math::operations::scalar_unit($ty), Some($($u)|+))
    };
    (@accepts $p:ident, $ty:ident, plot()) => {
        crate::math::projection::Plot::property_type($p).is_some_and(|e| e.accepts($ty))
    };
    (@accepts $p:ident, $ty:ident, reject()) => { false };
}

/// Single-source-of-truth declaration for `Property`: enum, `from_name`, `is_plot`,
/// `is_code`, `is_bounded`, `code_input_type`, and `check_type`.
#[allow(unused_macros)]
macro_rules! define_properties {
    ($( $variant:ident => ($kind:ident, $bounded:expr, $name:tt, $check:ident($($arg:tt)*)) ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        pub enum Property { $( $variant ),+ }
        impl Property {
            const ALL: &'static [Self] = &[$( Self::$variant ),+];
            pub const fn name(self) -> Option<&'static str> {
                match self { $( Self::$variant => prop_meta!(@opt_name $name), )+ }
            }
            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|p| p.name() == Some(name))
            }
            pub const fn is_plot(self) -> bool {
                match self { $( Self::$variant => prop_meta!(@is_kind $kind, plot), )+ }
            }
            pub const fn is_code(self) -> bool {
                match self { $( Self::$variant => prop_meta!(@is_kind $kind, code), )+ }
            }
            pub(crate) const fn is_bounded(self) -> bool {
                match self { $( Self::$variant => $bounded, )+ }
            }
            pub fn code_input_type(self) -> Option<crate::Type> {
                match self { $( Self::$variant => prop_meta!(@code_ty $kind, $check($($arg)*)), )+ }
            }
            pub(crate) fn check_type(self, ty: &crate::Type) -> Result<(), String> {
                if let crate::Type::Union(alts) = ty {
                    return alts.iter().try_for_each(|t| self.check_type(t));
                }
                if let Some(expected) = self.code_input_type() {
                    return if expected.accepts(ty) {
                        Ok(())
                    } else {
                        Err(format!("retained {self:?} requires {expected}, found {ty}"))
                    };
                }
                let valid = match self {
                    $( Self::$variant => prop_meta!(@accepts self, ty, $check($($arg)*)), )+
                };
                if valid { Ok(()) } else { Err(format!("retained {self:?} has incompatible type {ty}")) }
            }
        }
    };
}
