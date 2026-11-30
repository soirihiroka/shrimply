//! JNI bindings for the MediaProjection worker and its encoder input surface.
use jni::{
    Env, EnvUnowned,
    errors::{Error, ThrowRuntimeExAndDefault},
    jni_str,
    objects::{JObject, JString},
    strings::JNIString,
    sys::{jboolean, jint, jlong},
};
use ndk::media::image_reader::ImageFormat;
use shrimply_export_core::android::recording::Recording;
use shrimply_video_recording::{
    live_preview,
    live_stream::{STREAM_MAX_LONG_EDGE, stream_dimensions},
};
use shrimply_visual_frame::android::{AndroidCaptureReadback, AndroidImage, AndroidLiveSurface};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

thread_local! {
    static CAPTURE: RefCell<Option<Recording>> = RefCell::default();
}

struct LiveSurface {
    // Disconnect readback before releasing the reader and its acquired images.
    _frames: Option<Arc<mpsc::SyncSender<Arc<AndroidImage>>>>,
    _surface: Option<AndroidLiveSurface>,
    capture: Option<live_preview::ItemCapture>,
}

impl Drop for LiveSurface {
    fn drop(&mut self) {
        if let Some(capture) = self.capture {
            capture.finish();
        }
    }
}

fn live_surfaces() -> &'static Mutex<HashMap<String, LiveSurface>> {
    static SURFACES: OnceLock<Mutex<HashMap<String, LiveSurface>>> = OnceLock::new();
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
    format: jint,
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
            let format = ImageFormat::from(format);
            let mut live = LiveSurface {
                _frames: None,
                _surface: None,
                capture: item_id.map(live_preview::ItemCapture::start),
            };
            let capture = live.capture;
            live._frames = if let (Some(item_id), Some(capture)) = (item_id, capture)
                && format != ImageFormat::PRIVATE
            {
                let (send, receive) = mpsc::sync_channel::<Arc<AndroidImage>>(1);
                std::thread::Builder::new()
                    .name("live-capture-transfer".into())
                    .spawn(move || {
                        let dimensions = stream_dimensions(width, height, STREAM_MAX_LONG_EDGE);
                        let mut readback = None;
                        let mut pending = None;
                        let mut latest = None;
                        loop {
                            match receive.recv_timeout(Duration::from_millis(100)) {
                                Ok(image) => pending = Some(image),
                                Err(mpsc::RecvTimeoutError::Timeout) => (),
                                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            }
                            if !live_preview::has_item_taps(item_id) {
                                continue;
                            }
                            if let Some(image) = pending.take() {
                                if readback.is_none() {
                                    match AndroidCaptureReadback::new(format, (width, height), dimensions) {
                                        Ok(copy) => readback = Some(copy),
                                        Err(error) => {
                                            eprintln!("Could not relay Android capture for {item_id}: {error}");
                                            break;
                                        }
                                    }
                                }
                                match readback.as_mut().expect("initialized Android readback").rgba(&image, rotation_degrees) {
                                    Ok(frame) => latest = Some(frame),
                                    Err(error) => {
                                        eprintln!("Could not read Android capture for {item_id}: {error}");
                                        break;
                                    }
                                }
                            }
                            if let Some((width, height, rgba)) = &latest {
                                capture.tap_rgba(*width, *height, rgba);
                            }
                        }
                    })
                    .map_err(|error| error.to_string())?;
                Some(Arc::new(send))
            } else {
                None
            };
            let on_frame_relay = live._frames.as_ref().map(Arc::downgrade);
            let (reader, window) = AndroidLiveSurface::new(
                width,
                height,
                format,
                move || item_id.map_or_else(live_preview::is_capturing, live_preview::wants_item_frames),
                move |image| {
                    if let Some(capture) = capture {
                        if let Some(relay) = on_frame_relay.as_ref().and_then(std::sync::Weak::upgrade) {
                            let _ = relay.try_send(Arc::clone(&image));
                        }
                        capture.publish_native(
                            width,
                            height,
                            display_width,
                            display_height,
                            rotation_degrees,
                            image,
                        );
                        return;
                    }
                    live_preview::publish_native(
                        width,
                        height,
                        display_width,
                        display_height,
                        rotation_degrees,
                        image,
                    );
                },
            )?;
            live._surface = Some(reader);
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
pub extern "system" fn Java_dev_shrimply_app_NativeVideoRecordingPreview_isCapturing<'local>(
    mut raw: EnvUnowned<'local>,
    _this: JObject<'local>,
    item_id: JString<'local>,
) -> jboolean {
    raw.with_env(|env| -> jni::errors::Result<jboolean> {
        let capturing = if item_id.is_null() {
            live_preview::is_capturing()
        } else {
            uuid::Uuid::parse_str(&item_id.try_to_string(env)?)
                .is_ok_and(live_preview::wants_item_frames)
        };
        Ok(capturing)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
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
