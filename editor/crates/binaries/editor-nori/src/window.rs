#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod clipboard;
mod preferences;
#[cfg(not(target_arch = "wasm32"))]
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
    let builder = builder("Shrimply");
    #[cfg(target_arch = "wasm32")]
    let builder = builder.canvas(crate::canvas());
    builder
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
#[cfg(target_arch = "wasm32")]

pub(crate) mod clipboard {
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    thread_local! {pub static TEXT:std::cell::RefCell<Option<String>>=const{std::cell::RefCell::new(None)};}
    pub fn copy(text: &str) -> Result<(), String> {
        let write = web_sys::window()
            .unwrap()
            .navigator()
            .clipboard()
            .write_text(text);
        spawn_local(async move {
            if let Err(error) = JsFuture::from(write).await {
                web_sys::console::error_1(&error)
            }
        });
        Ok(())
    }
    pub fn paste() -> Result<String, String> {
        TEXT.take()
            .ok_or_else(|| "Paste from the system clipboard with Ctrl+V".into())
    }
}
