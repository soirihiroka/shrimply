/// Declarative string-backed choice enum with `VALUES`, `name`, `parse`, and `ty`.
#[allow(unused_macros)]
macro_rules! define_string_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident ($label:expr) {
            $( $(#[$vmeta:meta])* $variant:ident => $str:literal ),+ $(,)?
        }
    ) => {
        define_string_enum! {
            $(#[$meta])*
            pub enum $name ($label, VALUES) {
                $( $(#[$vmeta])* $variant => $str ),+
            }
        }
    };
    (
        $(#[$meta:meta])*
        pub enum $name:ident ($label:expr, $values:ident) {
            $( $(#[$vmeta:meta])* $variant:ident => $str:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        pub enum $name {
            $( $(#[$vmeta])* $variant ),+
        }
        impl $name {
            pub const $values: &'static [(&'static str, Self)] = &[$(($str, Self::$variant)),+];
            pub fn name(self) -> &'static str {
                match self {
                    $( Self::$variant => $str ),+
                }
            }
            pub fn ty() -> crate::Type {
                crate::Type::string_choices(Self::$values.iter().map(|(name, _)| *name))
            }
            pub fn parse(value: &str) -> Result<Self, String> {
                match value {
                    $( $str => Ok(Self::$variant), )+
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
