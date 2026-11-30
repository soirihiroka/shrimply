//! JNI bindings for the MediaProjection worker and its encoder input surface.
use jni::{
    Env, EnvUnowned,
    errors::{Error, ThrowRuntimeExAndDefault},
    jni_str,
    objects::{JObject, JString},
    strings::JNIString,
    sys::{jboolean, jint, jlong},
};
use shrimply_export_core::android::recording::Recording;
use shrimply_visual_frame::android::AndroidLiveSurface;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

thread_local! {
    static CAPTURE: RefCell<Option<Recording>> = RefCell::default();
}

fn live_surfaces() -> &'static Mutex<HashMap<String, AndroidLiveSurface>> {
    static SURFACES: OnceLock<Mutex<HashMap<String, AndroidLiveSurface>>> = OnceLock::new();
    SURFACES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn checked<T>(env: &mut Env<'_>, result: Result<T, String>) -> jni::errors::Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            env.throw_new(
                jni_str!("java/lang/IllegalStateException"),
                JNIString::new(error),
            )?;
            Err(Error::JavaException)
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeScreenRecorder_open<'local>(
    mut raw: EnvUnowned<'local>,
    _this: JObject<'local>,
    config: JString<'local>,
) -> JObject<'local> {
    raw.with_env(|env| {
        let config = config.try_to_string(env)?;
        let result = (|| {
            if CAPTURE.with_borrow(Option::is_some) {
                return Err("Screen recording already open".into());
            }
            let settings = serde_json::from_str(&config)
                .map_err(|error| format!("Invalid screen recording: {error}"))?;
            let (recording, window) = Recording::open(settings)?;
            let surface = unsafe { window.to_surface(env.get_raw().cast()) };
            if surface.is_null() {
                return Err("Could not create the screen capture Surface".into());
            }
            CAPTURE.set(Some(recording));
            Ok(unsafe { JObject::from_raw(env, surface.cast()) })
        })();
        checked(env, result)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeScreenRecorder_poll<'local>(
    mut raw: EnvUnowned<'local>,
    _this: JObject<'local>,
) -> jboolean {
    raw.with_env(|env| {
        checked(
            env,
            CAPTURE.with_borrow_mut(|recording| {
                recording
                    .as_mut()
                    .ok_or("Screen recording is closed")?
                    .poll()?
                    .map(|packet| packet as jboolean)
                    .ok_or_else(|| "Screen encoder ended before capture stopped".into())
            }),
        )
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeScreenRecorder_finish<'local>(
    mut raw: EnvUnowned<'local>,
    _this: JObject<'local>,
    elapsed_us: jlong,
) -> jlong {
    raw.with_env(|env| {
        checked(
            env,
            CAPTURE
                .take()
                .ok_or_else(|| "Screen recording is closed".into())
                .and_then(|recording| recording.finish(elapsed_us)),
        )
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeScreenRecorder_close(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
) {
    CAPTURE.take();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeVideoRecordingPreview_openSurface<'local>(
    mut raw: EnvUnowned<'local>,
    _this: JObject<'local>,
    id: JString<'local>,
    width: jint,
    height: jint,
    display_width: jint,
    display_height: jint,
    rotation_degrees: jint,
    item_id: JString<'local>,
) -> JObject<'local> {
    raw.with_env(|env| {
        let id = id.try_to_string(env)?;
        let item_id = if item_id.is_null() {
            None
        } else {
            uuid::Uuid::parse_str(&item_id.try_to_string(env)?).ok()
        };
        let result = (|| {
            let width = u32::try_from(width).map_err(|_| "Invalid preview width")?;
            let height = u32::try_from(height).map_err(|_| "Invalid preview height")?;
            let display_width =
                u32::try_from(display_width).map_err(|_| "Invalid recording width")?;
            let display_height =
                u32::try_from(display_height).map_err(|_| "Invalid recording height")?;
            let (live, window) = AndroidLiveSurface::new(
                width,
                height,
                move || {
                    if item_id.is_some() {
                        shrimply_video_recording::live_preview::is_enabled()
                    } else {
                        shrimply_video_recording::live_preview::is_capturing()
                    }
                },
                move |image| {
                    if let Some(item_id) = item_id {
                        shrimply_video_recording::live_preview::publish_item_native(
                            item_id,
                            width,
                            height,
                            display_width,
                            display_height,
                            rotation_degrees,
                            image,
                        );
                        return;
                    }
                    shrimply_video_recording::live_preview::publish_native(
                        width,
                        height,
                        display_width,
                        display_height,
                        rotation_degrees,
                        image,
                    );
                },
            )?;
            let surface = unsafe { window.to_surface(env.get_raw().cast()) };
            if surface.is_null() {
                return Err("Could not create the video recording preview Surface".into());
            }
            let _replaced = live_surfaces()
                .lock()
                .expect("live preview surfaces poisoned")
                .insert(id, live);
            Ok(unsafe { JObject::from_raw(env, surface.cast()) })
        })();
        checked(env, result)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeVideoRecordingPreview_isCapturing(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
    live_clip: jboolean,
) -> jboolean {
    if live_clip != 0 {
        shrimply_video_recording::live_preview::is_enabled() as jboolean
    } else {
        shrimply_video_recording::live_preview::is_capturing() as jboolean
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeVideoRecordingPreview_closeSurface<'local>(
    mut raw: EnvUnowned<'local>,
    _this: JObject<'local>,
    id: JString<'local>,
) {
    raw.with_env(|env| -> jni::errors::Result<()> {
        let id = id.try_to_string(env)?;
        let _removed = live_surfaces()
            .lock()
            .expect("live preview surfaces poisoned")
            .remove(&id);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}
