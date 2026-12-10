//! Native windows and client-side window geometry for Nori applications.

mod resize;
mod window;

pub use resize::ResizeBorder;
pub use window::{Command, DesktopWindow, Outcome, WindowBuilder};
