//! JNI bindings for the MediaProjection worker and its encoder input surface.
use jni::{
    Env, EnvUnowned,
    errors::{Error, ThrowRuntimeExAndDefault},
    jni_str,
    objects::{JByteBuffer, JObject, JString},
    strings::JNIString,
    sys::{jboolean, jint, jlong},
};
use shrimply_export_core::android::recording::Recording;
use std::cell::RefCell;

thread_local! {
    static CAPTURE: RefCell<Option<Recording>> = RefCell::default();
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
pub extern "system" fn Java_dev_shrimply_app_NativeVideoRecordingPreview_isActive(
    _env: EnvUnowned<'_>,
    _this: JObject<'_>,
) -> jboolean {
    shrimply_video_recording::live_preview::is_capturing() as jboolean
}

fn direct_buffer_slice<'a>(env: &Env<'_>, buffer: &JByteBuffer<'_>) -> Option<&'a [u8]> {
    let address = env.get_direct_buffer_address(buffer).ok()?;
    let capacity = env.get_direct_buffer_capacity(buffer).ok()?;
    if address.is_null() || capacity == 0 {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(address, capacity) })
}

#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeVideoRecordingPreview_publishYuv420<'local>(
    mut raw: EnvUnowned<'local>,
    _this: JObject<'local>,
    width: jint,
    height: jint,
    display_width: jint,
    display_height: jint,
    rotation_degrees: jint,
    y_plane: JByteBuffer<'local>,
    y_stride: jint,
    u_plane: JByteBuffer<'local>,
    u_stride: jint,
    u_pixel_stride: jint,
    v_plane: JByteBuffer<'local>,
    v_stride: jint,
    v_pixel_stride: jint,
) {
    if !shrimply_video_recording::live_preview::is_capturing() {
        return;
    }
    let (
        Ok(width),
        Ok(height),
        Ok(display_width),
        Ok(display_height),
        Ok(y_stride),
        Ok(u_stride),
        Ok(u_pixel_stride),
        Ok(v_stride),
        Ok(v_pixel_stride),
    ) = (
        u32::try_from(width),
        u32::try_from(height),
        u32::try_from(display_width),
        u32::try_from(display_height),
        usize::try_from(y_stride),
        usize::try_from(u_stride),
        usize::try_from(u_pixel_stride),
        usize::try_from(v_stride),
        usize::try_from(v_pixel_stride),
    )
    else {
        return;
    };
    let _ = raw
        .with_env(|env| -> jni::errors::Result<()> {
            let (Some(y), Some(u), Some(v)) = (
                direct_buffer_slice(env, &y_plane),
                direct_buffer_slice(env, &u_plane),
                direct_buffer_slice(env, &v_plane),
            ) else {
                return Ok(());
            };
            use shrimply_video_recording::live_preview::{Yuv420Frame, Yuv420Plane};
            shrimply_video_recording::live_preview::publish_yuv420(Yuv420Frame {
                width,
                height,
                display_width,
                display_height,
                rotation_degrees,
                y: Yuv420Plane {
                    bytes: y,
                    row_stride: y_stride,
                    pixel_stride: 1,
                },
                u: Yuv420Plane {
                    bytes: u,
                    row_stride: u_stride,
                    pixel_stride: u_pixel_stride,
                },
                v: Yuv420Plane {
                    bytes: v,
                    row_stride: v_stride,
                    pixel_stride: v_pixel_stride,
                },
            });
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}
