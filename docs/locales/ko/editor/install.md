# 편집기 설치

자동 업데이트를 받으려면 플랫폼의 패키지 관리자로 Shrimply를 설치하거나,
브라우저에서 실험적인 [웹 편집기](https://shrimply.pages.dev/editor/)를 체험해 보세요(실제 작업에는 권장하지 않음):

| 플랫폼 | 설치 또는 열기 | 요구 사항 | GPU 및 비디오 백엔드 |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | x86-64 Linux, PipeWire 또는 PulseAudio | Vulkan 1.3 (NVIDIA에서는 NVDEC/NVENC, AMD 및 Intel에서는 VA-API) |
| [macOS](macos.md) | Homebrew 또는 ZIP | macOS 15 이상, Apple Silicon 또는 Intel | Metal 및 VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 이상 (x86-64), NVIDIA GPU | Vulkan 및 NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 이상, 64비트 ARM (`arm64-v8a`) | Vulkan 1.1 및 MediaCodec |
| [웹 (실험적)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | WebGPU 및 WebCodecs 지원 브라우저 | WebGPU 및 WebCodecs |
