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

/// Stream project settings into a cache key. Callers can add external asset revisions
/// before finishing the hash without allocating a serialized copy of the project.
pub fn settings_hasher(settings: &impl serde::Serialize) -> std::hash::DefaultHasher {
    use std::hash::{DefaultHasher, Hasher};
    use std::io::Write;
    struct HashWriter(DefaultHasher);
    impl Write for HashWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.write(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let mut writer = HashWriter(DefaultHasher::new());
    serde_json::to_writer(&mut writer, settings).expect("project settings must serialize");
    writer.0
}
