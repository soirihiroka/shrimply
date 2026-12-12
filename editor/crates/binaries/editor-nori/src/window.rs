pub(crate) mod clipboard;
mod controls;
mod preferences;
pub mod wallpaper;

pub use controls::Header;
pub use nori_winit::{Command, Outcome, WindowHost};
pub use preferences::{Preferences, WindowButtons};

use nori_winit::{ResizeBorder, WindowBuilder};
use winit::{error::OsError, event_loop::ActiveEventLoop};

pub const HEADER: f32 = 48.0;

pub fn create(event_loop: &ActiveEventLoop, editor: bool) -> Result<WindowHost, OsError> {
    let (initial, minimum) = if editor {
        ([1800, 1100], [360, 440])
    } else {
        ([760, 560], [440, 350])
    };
    builder("Shrimply")
        .size(initial)
        .minimum_size(minimum)
        .build(event_loop)
}

pub fn builder(title: &str) -> WindowBuilder {
    WindowBuilder::new(title)
        .application_id("dev.shrimply.Shrimply.Nori", "shrimply-nori")
        // GtkWindow's resize band and corner extension in logical pixels.
        .client_decorations(ResizeBorder::new(12.0).corner_extent(24.0))
        .transparent(cfg!(any(target_os = "linux", target_os = "macos", windows)))
}
