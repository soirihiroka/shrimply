//! Calls from the Nori event loop and file/clipboard workers to the active NativeActivity.
use crate::Selection;
use jni::{
    JavaVM, jni_sig, jni_str,
    objects::{JObject, JString},
};
use panko::{Color, perceptual::material::Expressive};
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

fn with_activity<T>(
    f: impl FnOnce(&mut jni::Env, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let activity = ACTIVITY.lock().unwrap().clone().ok_or("Activity closed")?;
    // AndroidApp owns the VM and a global Activity reference for this call.
    let vm = unsafe { JavaVM::from_raw(activity.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<_> {
        let raw = activity.activity_as_ptr().cast();
        let host = unsafe { env.as_cast_raw::<jni::refs::Global<JObject>>(&raw)? };
        f(env, &host)
    })
    .map_err(|error| error.to_string())
}

pub fn request_frame() {
    with_activity(|env, host| {
        env.call_method(host, jni_str!("requestFrame"), jni_sig!("()V"), &[])?
            .v()
    })
    .expect("Android Choreographer")
}

// Keep high-frequency input and animation samples out of the string bridge.
fn with_motion<T>(f: impl FnOnce(&mut jni::Env, &JObject) -> jni::errors::Result<T>) -> T {
    with_activity(|env, host| {
        let motion = env
            .call_method(
                host,
                jni_str!("getMotion"),
                jni_sig!("()Ldev/shrimply/app/NoriMotion;"),
                &[],
            )?
            .l()?;
        f(env, &motion)
    })
    .expect("Android motion API")
}

pub fn sample_motion(down: bool, up: bool, nanos: i64, y: f32) -> f32 {
    with_motion(|env, motion| {
        env.call_method(
            motion,
            jni_str!("sample"),
            jni_sig!("(ZZJF)F"),
            &[down.into(), up.into(), nanos.into(), y.into()],
        )?
        .f()
    })
}

pub fn fling() {
    with_motion(|env, motion| {
        env.call_method(motion, jni_str!("fling"), jni_sig!("()V"), &[])?
            .v()
    })
}

pub fn fling_delta() -> Option<f32> {
    with_motion(|env, motion| {
        if !env
            .call_method(motion, jni_str!("advance"), jni_sig!("()Z"), &[])?
            .z()?
        {
            return Ok(None);
        }
        env.call_method(motion, jni_str!("getDelta"), jni_sig!("()F"), &[])?
            .f()
            .map(Some)
    })
}

pub fn fling_speed() -> f32 {
    with_motion(|env, motion| {
        env.call_method(motion, jni_str!("getSpeed"), jni_sig!("()F"), &[])?
            .f()
    })
}

pub fn call(action: &str, data: &str) -> Result<Option<String>, String> {
    with_activity(|env, host| {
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
}

pub struct Preferences {
    pub slop: f32,
    pub tap_timeout: std::time::Duration,
    pub long_press: std::time::Duration,
    pub dark: bool,
    pub accent: Color<u8>,
    pub material: Option<[Expressive; 2]>,
}

pub fn preferences() -> Preferences {
    let get = |name| {
        call(name, "")
            .expect("Android preferences")
            .expect("missing Android resource")
    };
    let (slop, timeout, long_press) =
        serde_json::from_str(&get("touchSettings")).expect("Android touch settings");
    Preferences {
        slop,
        tap_timeout: std::time::Duration::from_millis(timeout),
        long_press: std::time::Duration::from_millis(long_press),
        dark: get("dark") == "true",
        accent: panko::parse_css_color(&get("accent")).expect("Android system accent"),
        material: call("materialPalette", "")
            .expect("Android palette")
            .map(|json| parse_android_material(&json).expect("Android system colors")),
    }
}

fn parse_android_material(json: &str) -> Option<[Expressive; 2]> {
    const ROLES: usize = 16;
    let schemes: [[String; ROLES]; 2] = serde_json::from_str(json).ok()?;
    let parse_scheme = |values: &[String; ROLES]| -> Option<Expressive> {
        let mut parsed = [Color::TRANSPARENT; ROLES];
        for (dst, raw) in parsed.iter_mut().zip(values.iter()) {
            let color = panko::parse_css_color(raw).filter(|c| c.a == 255)?;
            *dst = Color::from(color);
        }
        Some(Expressive {
            surface: parsed[0],
            surface_bright: parsed[1],
            surface_container_highest: parsed[2],
            outline: parsed[3],
            surface_container: parsed[4],
            surface_container_low: parsed[5],
            on_surface: parsed[6],
            on_surface_variant: parsed[7],
            outline_variant: parsed[8],
            primary: parsed[9],
            on_primary: parsed[10],
            secondary_container: parsed[11],
            on_secondary_container: parsed[12],
            primary_container: parsed[13],
            on_primary_container: parsed[14],
            surface_container_high: parsed[15],
        })
    };
    Some([parse_scheme(&schemes[0])?, parse_scheme(&schemes[1])?])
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
            Selection::LocalProject => "localProject",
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
