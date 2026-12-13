# Android Packaging

Android 13+ (`minSdk` 33) build for Shrimply. All Rust and Gradle builds run through the root `Makefile`.

## Prerequisites

- JDK 21+ (for Gradle 9.8)
- Android SDK 37, build-tools 37.0.0, and NDK `28.2.13676358` (override `ANDROID_SDK_ROOT` if needed)

## Commands

```sh
make android-build
make android-build ANDROID_ABI=x86_64
make android-install ANDROID_SERIAL=DEVICE_SERIAL
make android-check
```

- Default ABI is `arm64-v8a`; `x86_64` is for debug emulator builds only.
- `ANDROID_PROFILE=release` requires `arm64-v8a`; distribution signing is configured outside debug builds.
- `android-install` requires an explicit `ANDROID_SERIAL` (USB serial or wireless `IP:PORT`).
