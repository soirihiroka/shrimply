pub mod bin_drag;
#[cfg(not(target_arch = "wasm32"))]
pub mod bridge;
pub mod commands;
pub mod ebi_files;
pub mod edit;
mod expression;
pub mod extra;
#[cfg(feature = "local")]
pub mod imports;
pub mod inspector;
pub mod preview;
mod property;
pub mod protocol;
pub mod query;
pub mod text;
mod text_files;

pub(crate) fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(crate) fn to_json(value: impl serde::Serialize) -> Result<serde_json::Value, String> {
    serde_json::to_value(value).map_err(text)
}
