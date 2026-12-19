# Instalasi Editor

Pasang Shrimply dengan pengelola paket platform Anda untuk pembaruan otomatis,
atau coba [editor web](https://shrimply.pages.dev/editor/) eksperimental di
peramban Anda (tidak disarankan untuk pekerjaan nyata):

| Platform | Pasang atau buka | Persyaratan | Backend GPU dan video |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | Linux x86-64, PipeWire atau PulseAudio | Vulkan 1.3 (NVDEC/NVENC di NVIDIA, VA-API di AMD dan Intel) |
| [macOS](macos.md) | Homebrew atau ZIP | macOS 15 atau lebih baru, Apple Silicon atau Intel | Metal dan VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 atau lebih baru (x86-64), GPU NVIDIA | Vulkan dan NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 atau lebih baru, ARM 64-bit (`arm64-v8a`) | Vulkan 1.1 dan MediaCodec |
| [Web (Eksperimental)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | Peramban WebGPU dan WebCodecs | WebGPU dan WebCodecs |
