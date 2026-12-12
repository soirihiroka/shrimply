pub(crate) mod clipboard;
mod preferences;
pub mod wallpaper;

pub use nori_ui::{Caption as Command, WindowButtons};
pub use nori_winit::{Outcome, WindowHost};
pub use preferences::Preferences;

use nori_winit::{ResizeBorder, WindowBuilder};
use winit::{error::OsError, event_loop::ActiveEventLoop};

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
        .application_id(
            if cfg!(debug_assertions) {
                "dev.shrimply.Shrimply.Nori.Devel"
            } else {
                "dev.shrimply.Shrimply.Nori"
            },
            "shrimply-nori",
        )
        // GtkWindow's resize band and corner extension in logical pixels.
        .client_decorations(ResizeBorder::new(12.0).corner_extent(24.0))
        .transparent(cfg!(any(target_os = "linux", target_os = "macos", windows)))
}
