pub(crate) mod clipboard;
mod controls;
mod preferences;

pub use controls::Header;
pub use nori_desktop::{Command, DesktopWindow, Outcome};
pub use preferences::{Preferences, WindowButtons};

use nori_desktop::{ResizeBorder, WindowBuilder};
use winit::{error::OsError, event_loop::ActiveEventLoop};

pub const HEADER: f32 = 48.0;

pub fn create(event_loop: &ActiveEventLoop, editor: bool) -> Result<DesktopWindow, OsError> {
    let (initial, minimum) = if editor {
        ([1200, 800], [680, 510])
    } else {
        ([760, 560], [440, 350])
    };
    WindowBuilder::new("Shrimply")
        .application_id("dev.shrimply.Shrimply.Nori", "shrimply-nori")
        .size(initial)
        .minimum_size(minimum)
        // GtkWindow's resize band and corner extension in logical pixels.
        .borderless(ResizeBorder::new(12.0).corner_extent(24.0))
        .transparent(cfg!(target_os = "linux"))
        .build(event_loop)
}
