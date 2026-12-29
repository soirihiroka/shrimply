//! Platform-independent values, exact arithmetic, scene tracks and verification.
#[macro_use]
mod macros;
pub mod args;
pub mod audio;
pub mod cache;
pub mod code;
mod collection;
pub mod curve;
pub use collection::{List, ListEdit, ListEditResult, Values};
pub mod dataframe;
pub mod font;
pub use font::Font;
pub mod layout;
pub mod list_views;
pub mod math;
pub use panko_core::events::{Cue, Index as EventIndex};
pub mod effect;
pub mod material;
pub mod media;
pub mod paint;
pub use material::{CornerStyle, Material};
pub mod plan;
pub use paint::{GradientStop, Paint};
pub mod reactive;
pub mod reflection;
pub mod ripple;
pub mod scene;
pub mod scrolling;
pub mod time_map;
pub mod timeline_diff;
pub use time_map::{TimeMap, TimeMapEntry};
pub use timeline_diff::{SampleTimes, TimeRange, TimelineDiff};
pub mod type_budget;
pub mod types;
pub mod validation;
pub mod value_budget;
pub mod value_key;
pub use validation::validate_value;
pub mod verify;

pub use fraction::Fraction;
pub use math::{Number, Unit};
pub use scene::*;
pub use types::*;

use serde::{Deserialize, Serialize};
pub use shrimply_resource_pipeline::fingerprint::{digest, digest_bytes};

pub const SEMANTICS_VERSION: &str = "ebi-0.2";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

impl Span {
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(self) -> bool {
        self.end <= self.start
    }

    pub const fn contains(self, offset: usize) -> bool {
        self.start <= offset && offset < self.end
    }

    pub const fn contains_end(self, offset: usize) -> bool {
        self.start <= offset && offset <= self.end
    }
}

/// Source identity shared by visual and temporal layout metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLocation {
    pub source: std::sync::Arc<str>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub source: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn new(code: &str, message: impl Into<String>, source: &str, span: Span) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            source: source.into(),
            span,
        }
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}:{}: {}: {}",
            self.source, self.span.line, self.span.column, self.code, self.message
        )
    }
}
impl std::error::Error for Diagnostic {}

pub mod template;
pub mod text;
pub use template::{Template, TemplatePart};
pub mod sql;

/// Stream a fingerprint without materializing the complete encoded value.
pub fn digest_with<E>(
    write: impl FnOnce(
        &mut std::io::BufWriter<shrimply_resource_pipeline::fingerprint::Writer>,
    ) -> Result<(), E>,
) -> Result<String, E> {
    let mut out =
        std::io::BufWriter::new(shrimply_resource_pipeline::fingerprint::Writer::default());
    write(&mut out)?;
    Ok(out
        .into_inner()
        .unwrap_or_else(|_| unreachable!("in-memory digest"))
        .finish())
}

pub fn digest_json(value: &impl Serialize) -> Result<String, String> {
    digest_with(|out| serde_json::to_writer(out, value))
        .map_err(|error| format!("serialization digest failed: {error}"))
}

pub fn earlier(a: Option<Fraction>, b: Option<Fraction>) -> Option<Fraction> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

pub(crate) fn next_revision(counter: &std::sync::atomic::AtomicU64) -> u64 {
    use std::sync::atomic::Ordering;
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            Some(n.wrapping_add(1).max(1))
        })
        .expect("monotonic revision")
        .wrapping_add(1)
        .max(1)
}

pub(crate) fn bounded_arc_seq<'de, D, T>(
    deserializer: D,
    max: usize,
    label: &'static str,
) -> Result<std::sync::Arc<[T]>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    struct Visitor<T>(usize, &'static str, std::marker::PhantomData<T>);
    impl<'de, T: serde::Deserialize<'de>> serde::de::Visitor<'de> for Visitor<T> {
        type Value = std::sync::Arc<[T]>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "up to {} {}", self.0, self.1)
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|n| n > self.0) {
                return Err(serde::de::Error::custom(format!(
                    "{} exceed maximum length {}",
                    self.1, self.0
                )));
            }
            let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(self.0));
            while let Some(item) = seq.next_element()? {
                if items.len() >= self.0 {
                    return Err(serde::de::Error::custom(format!(
                        "{} exceed maximum length {}",
                        self.1, self.0
                    )));
                }
                items.push(item);
            }
            Ok(items.into())
        }
    }
    deserializer.deserialize_seq(Visitor(max, label, std::marker::PhantomData))
}
