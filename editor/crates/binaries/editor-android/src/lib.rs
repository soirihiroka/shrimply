#![cfg(target_os = "android")]

use ika_fonts::native::fontconfig;
use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    objects::{JObject, JString},
};

pub use shrimply_editor_nori::android_main;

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
) {
    shrimply_editor_nori::back_progress(progress, swipe_edge);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_backCancel(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
) {
    shrimply_editor_nori::back_cancel();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NoriActivity_setSafeInsets(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    shrimply_editor_nori::set_safe_insets([left as f32, top as f32, right as f32, bottom as f32]);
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
            ika_video_render::device::Device::set_pipeline_cache_path(
                cache_dir.join("vulkan-pipelines.bin"),
            )
            .expect("initialize shared Vulkan pipeline cache");
            let resources =
                serde_json::from_str(&fonts.try_to_string(env)?).expect("Android system fonts");
            fontconfig::initialize(&resources, &cache_dir.join("fontconfig"))
                .expect("initialize shared native font resources");
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}
