//! Calls from the Nori event loop and file/clipboard workers to the active NativeActivity.
use crate::Selection;
use jni::{
    JavaVM, jni_sig, jni_str,
    objects::{JObject, JString},
};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};
use winit::platform::android::activity::AndroidApp;

static ACTIVITY: Mutex<Option<AndroidApp>> = Mutex::new(None);

pub fn attach(activity: AndroidApp) {
    *ACTIVITY.lock().unwrap() = Some(activity);
}

pub fn detach() {
    ACTIVITY.lock().unwrap().take();
}

pub fn call(action: &str, data: &str) -> Result<Option<String>, String> {
    let activity = ACTIVITY.lock().unwrap().clone().ok_or("Activity closed")?;
    // AndroidApp owns the VM and a global Activity reference for this call.
    let vm = unsafe { JavaVM::from_raw(activity.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<_> {
        let raw = activity.activity_as_ptr().cast();
        let host = unsafe { env.as_cast_raw::<jni::refs::Global<JObject>>(&raw)? };
        let action = env.new_string(action)?;
        let data = env.new_string(data)?;
        let result = env
            .call_method(
                host,
                jni_str!("nori"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                &[(&action).into(), (&data).into()],
            )
            .map_err(|error| env.exception_catch().err().unwrap_or(error))?
            .l()?;
        if result.is_null() {
            return Ok(None);
        }
        env.cast_local::<JString>(result)?
            .try_to_string(env)
            .map(Some)
    })
    .map_err(|error| error.to_string())
}

#[derive(Default)]
pub struct FileDialog {
    title: String,
    name: String,
    directory: PathBuf,
    extensions: Vec<String>,
}

impl FileDialog {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_title(mut self, title: impl AsRef<str>) -> Self {
        self.title = title.as_ref().to_owned();
        self
    }
    pub fn add_filter(mut self, _: impl AsRef<str>, extensions: &[&str]) -> Self {
        self.extensions
            .extend(extensions.iter().map(|s| s.to_string()));
        self
    }
    pub fn set_directory(mut self, directory: &Path) -> Self {
        self.directory = directory.to_owned();
        self
    }
    pub fn set_file_name(mut self, name: impl AsRef<str>) -> Self {
        self.name = name.as_ref().to_owned();
        self
    }
}

pub async fn choose_file(
    dialog: FileDialog,
    _parent: std::sync::Arc<winit::window::Window>,
    selection: Selection,
) -> Option<PathBuf> {
    nori_signals::run_blocking(move || {
        let action = match selection {
            Selection::Open => "open",
            Selection::Save => "save",
            Selection::Folder => "folder",
        };
        let options = serde_json::json!({
            "title": dialog.title,
            "name": dialog.name,
            "directory": dialog.directory,
            "extensions": dialog.extensions,
        });
        match call(action, &options.to_string()) {
            Ok(path) => path.map(PathBuf::from),
            Err(error) => {
                let _ = call("error", &error);
                None
            }
        }
    })
    .await
}

pub mod clipboard {
    use super::call;

    pub fn attach(_display: &impl raw_window_handle::HasDisplayHandle) {}

    pub fn copy(text: &str) -> Result<(), String> {
        call("copy", text).map(drop)
    }

    pub fn paste() -> Result<String, String> {
        call("paste", "")?.ok_or_else(|| "No clipboard text".into())
    }

    pub fn copy_png(png: Vec<u8>) -> Result<(), String> {
        let path = call("imagePath", "")?.ok_or("Missing image destination")?;
        std::fs::write(&path, png).map_err(|error| error.to_string())?;
        call("copyImage", &path).map(drop)
    }
}
