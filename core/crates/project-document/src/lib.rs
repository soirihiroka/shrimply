macro_rules! default_struct {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $($(#[$fmeta:meta])* $vis:vis $field:ident : $ty:ty $(= $val:expr)?),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[serde(default)]
        pub struct $name {
            $($(#[$fmeta])* $vis $field: $ty,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self {
                    $($field: default_struct!(@val $($val)?),)*
                }
            }
        }
    };
    (@val $val:expr) => { $val };
    (@val) => { Default::default() };
}

macro_rules! snake_enum {
    ($(#[$meta:meta])* pub enum $name:ident { $($body:tt)* }) => {
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "snake_case")]
        $(#[$meta])*
        pub enum $name {
            $($body)*
        }
    };
}

pub mod caption;
pub mod project;
pub mod source_events;
pub mod svg_color;
pub mod time_format;
pub mod timeline_search;

pub use project::*;
