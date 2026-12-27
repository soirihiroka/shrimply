#![cfg(target_os = "android")]

use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    objects::{JByteArray, JObject, JString},
};

pub use shrimply_editor_nori::android_main;

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_frameReady(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
) {
    shrimply_editor_nori::frame_ready();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_loginEdit<'local>(
    mut unowned: EnvUnowned<'local>,
    _: JObject<'local>,
    data: JString<'local>,
) {
    unowned
        .with_env(|env| -> jni::errors::Result<()> {
            shrimply_editor_nori::login_edit(&data.try_to_string(env)?);
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_requestBack(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
) {
    shrimply_editor_nori::request_back();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_backProgress(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
    progress: f32,
    swipe_edge: i32,
    touch_y: f32,
) {
    shrimply_editor_nori::back_progress(progress, swipe_edge, touch_y);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_backCancel(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
) {
    shrimply_editor_nori::back_cancel();
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_setWindowInsets(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    caption_leading: i32,
    caption_trailing: i32,
    caption_height: i32,
) {
    shrimply_editor_nori::set_window_insets(
        [left as f32, top as f32, right as f32, bottom as f32],
        [
            caption_leading as f32,
            caption_trailing as f32,
            caption_height as f32,
        ],
    );
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_themeChanged(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
) {
    shrimply_editor_nori::theme_changed();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_initialize<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    application: JObject<'caller>,
    config: JString<'caller>,
    cache: JString<'caller>,
    fonts: JString<'caller>,
    video_encoder_names: JString<'caller>,
) {
    unowned
        .with_env(|env| -> jni::errors::Result<()> {
            rustls_platform_verifier::android::init_with_env(env, application)?;
            shrimply_export_core::android::set_encoder_names(
                serde_json::from_str(&video_encoder_names.try_to_string(env)?)
                    .expect("Android video encoder names"),
            );
            let vm = env.get_java_vm()?.get_raw().cast();
            unsafe {
                shrimply_video_decoder::initialize_java_vm(vm)
                    .expect("initialize Android media Java VM");
            }
            let config = config.try_to_string(env)?;
            let cache = cache.try_to_string(env)?;
            shrimply_path_core::initialize_android_directories(config.into(), cache.into())
                .expect("initialize Android application directories");
            let cache_dir = shrimply_path_core::cache_directory().expect("Android cache directory");
            shrimply_asset::remote::set_disk_cache_directory(cache_dir.join("google-fonts-ebi"));
            let resources: ika_fonts::HostFontResources =
                serde_json::from_str(&fonts.try_to_string(env)?).expect("Android system fonts");
            ika_fonts::initialize_host_fonts(&resources)
                .expect("initialize shared host font resources");
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_cameraEvent<'local>(
    mut unowned: EnvUnowned<'local>,
    _: JObject<'local>,
    token: i64,
    message: JString<'local>,
    value: i64,
) {
    unowned
        .with_env(|env| -> jni::errors::Result<()> {
            shrimply_editor_nori::camera::event(token as u64, &message.try_to_string(env)?, value);
            shrimply_editor_nori::frame_ready();
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_cameraPacket<'local>(
    mut unowned: EnvUnowned<'local>,
    _: JObject<'local>,
    token: i64,
    pts_us: i64,
    rotation: i32,
    keyframe: bool,
    data: JByteArray<'local>,
) -> bool {
    unowned
        .with_env(|env| -> jni::errors::Result<bool> {
            Ok(shrimply_editor_nori::camera::packet(
                token as u64,
                pts_us as u64,
                rotation as u32,
                keyframe,
                env.convert_byte_array(data)?,
            ))
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}
