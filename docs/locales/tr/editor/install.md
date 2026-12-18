# Düzenleyici Kurulumu

Otomatik güncellemeler için Shrimply'yi platformunuzun paket yöneticisiyle
kurun veya tarayıcınızda deneysel [web düzenleyicisini](https://shrimply.pages.dev/editor/)
deneyin (gerçek çalışmalar için önerilmez):

| Platform | Kur veya aç | Gereksinimler | GPU ve video arka ucu |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | x86-64 Linux, PipeWire veya PulseAudio | Vulkan 1.3 (NVIDIA'da NVDEC/NVENC, AMD ve Intel'de VA-API) |
| [macOS](macos.md) | Homebrew veya ZIP | macOS 15 veya üzeri, Apple Silicon veya Intel | Metal ve VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 veya üzeri (x86-64), NVIDIA GPU | Vulkan ve NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 veya üzeri, 64-bit ARM (`arm64-v8a`) | Vulkan 1.1 ve MediaCodec |
| [Web (Deneysel)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | WebGPU ve WebCodecs destekli tarayıcı | WebGPU ve WebCodecs |
