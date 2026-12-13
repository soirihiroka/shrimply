#[cfg(not(target_arch = "wasm32"))]
pub mod bridge;
#[cfg(target_arch = "wasm32")]
pub mod bridge {
    pub use shrimply_local_ipc::rpc::{Listener, MessagePort};
    pub type Bridge =
        shrimply_local_ipc::rpc::Channel<crate::protocol::BridgeCommand, serde_json::Value>;
}
pub mod bin_drag;
pub mod ebi_files;
pub mod edit;
mod expression;
#[cfg(feature = "local")]
pub mod imports;
pub mod inspector;
mod property;
pub mod protocol;
pub mod query;

pub mod commands;
pub mod extra;
pub mod preview;
pub mod text;
mod text_files;
