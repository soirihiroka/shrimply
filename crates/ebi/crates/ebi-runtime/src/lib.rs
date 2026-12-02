//! Source-driven Ebi preparation and the desktop filesystem watcher.

#![recursion_limit = "256"]

pub use ebi_lang;
pub use ebi_lang::{
    Engine as SourceRuntime, Reload, Session, Sources,
    progress::{Phase, Progress, State},
};
pub use ebi_render;

#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(not(target_arch = "wasm32"))]
pub use desktop::{Observation, Runtime, Snapshot, Wake};
